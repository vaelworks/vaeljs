//! Host ops and pure-Rust HTTP/1.1 transport for `vael:http`.
//!
//! All deterministic HTTP routing, static-file resolution, cookie
//! parsing/formatting, and RFC 9110 header validation live in
//! [`vaeljs_std::http`]. This module wires `vaeljs-std (http)`, `hyper 1`, and
//! `tokio::net::TcpListener` into `vaeljs-core` behind the `vael-http` feature.

#![forbid(unsafe_code)]

use std::cell::RefCell;
use std::collections::HashSet;
use std::convert::Infallible;
use std::fs::File;
use std::io::{Read as _, Seek as _, SeekFrom};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Mutex as StdMutex;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Weak};
use std::task::{Context, Poll};
use std::time::Duration;

use deno_core::OpState;
use deno_core::Resource;
use deno_core::ResourceId;
use deno_core::ToV8;
use deno_core::op2;
use deno_core::v8;
use deno_error::JsErrorBox;
use http::header::{HeaderName, HeaderValue};
use http::{Response as HttpLibResponse, StatusCode};
use http_body_util::{BodyExt as _, Full, LengthLimitError, Limited};
use hyper::body::{Body, Bytes, Frame, Incoming, SizeHint};
use hyper::server::conn::http1;
use hyper::service::service_fn;
use hyper_util::rt::{TokioExecutor, TokioIo, TokioTimer};
use sha2::{Digest, Sha256};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt as _, ReadBuf};
use tokio::net::TcpListener;
use tokio::sync::{Mutex as AsyncMutex, Notify, Semaphore, mpsc, oneshot, watch};
use tokio::task::JoinHandle;
use vaeljs_std::http::{
    DEFAULT_MAX_BODY_BYTES, DEFAULT_MAX_HEADER_BYTES, HttpCoreError, RouteMatch, Router, SameSite,
    SetCookie, StaticRoot, format_http_date, format_set_cookie, parse_cookies, parse_http_date,
    validate_header_name, validate_header_value,
};

/// Maximum concurrent `ServeMux` router instances per isolate.
const MAX_ROUTERS: usize = 1024;

/// Maximum concurrent live HTTP servers per isolate.
const MAX_SERVERS: usize = 64;

/// Maximum concurrent TCP connections accepted per server.
const MAX_CONCURRENT_CONNECTIONS: usize = 1024;

/// Bounded HTTP/2 (h2c) limits enabled only when `ServeOptions.http2` is
/// `true`: at most 128 multiplexed streams per connection, with explicit
/// Rapid-Reset (CVE-2023-44487) reset-stream budgets and flow-control /
/// header / frame caps. See `serve_connection`.
const HTTP2_MAX_CONCURRENT_STREAMS: u32 = 128;
const HTTP2_MAX_PENDING_ACCEPT_RESET_STREAMS: usize = 20;
const HTTP2_MAX_LOCAL_ERROR_RESET_STREAMS: usize = 64;
const HTTP2_MAX_FRAME_SIZE: u32 = 16_384;
const HTTP2_INITIAL_STREAM_WINDOW_SIZE: u32 = 65_535;
const HTTP2_INITIAL_CONNECTION_WINDOW_SIZE: u32 = 1024 * 1024;
const HTTP2_MAX_SEND_BUF_SIZE: usize = 64 * 1024;
const HTTP2_KEEP_ALIVE_INTERVAL: Duration = Duration::from_secs(30);
const HTTP2_KEEP_ALIVE_TIMEOUT: Duration = Duration::from_secs(10);

/// Maximum concurrent live `IncomingRequestResource` slots across an isolate.
const MAX_PENDING_REQUESTS: usize = 1024;

/// Bounded queue depth between Hyper connection tasks and the JS accept loop.
const REQUEST_CHANNEL_CAPACITY: usize = 256;

/// Maximum number of response headers accepted for one HTTP response.
const MAX_RESPONSE_HEADERS: usize = 256;

/// Maximum static file size read into memory for one response (64 MiB).
const MAX_STATIC_FILE_BYTES: u64 = 64 * 1024 * 1024;

/// Maximum number of static-file open/hash/read operations in flight at once.
const MAX_CONCURRENT_STATIC_IO: usize = 16;

/// Maximum total response header name/value bytes for one response.
const MAX_RESPONSE_HEADER_BYTES: usize = 64 * 1024;

/// Maximum number of query/form parameters decoded in one call.
const MAX_QUERY_PARAMS: usize = 1024;

/// Hard upper bound for configurable `maxBodyBytes` (256 MiB).
const MAX_ALLOWED_BODY_BYTES: usize = 256 * 1024 * 1024;

/// Default aggregate in-flight request-body budget (64 MiB).
const DEFAULT_AGGREGATE_BODY_BYTES: usize = 64 * 1024 * 1024;

/// Hard upper bound for `maxAggregateBodyBytes` (256 MiB).
const MAX_AGGREGATE_BODY_BYTES: usize = 256 * 1024 * 1024;

/// Per-server response-byte budget charged while Hyper still holds a body (64 MiB).
const DEFAULT_RESPONSE_BUDGET_BYTES: usize = 64 * 1024 * 1024;

/// Per-connection share of the server response budget (enforced only
/// when HTTP/2 is enabled): strictly at most half of the server-wide
/// limit, enforced with no oversized bypass. One peer that stalls its
/// HTTP/2 flow-control windows can therefore pin at most half of the
/// server-wide `response_budget` in `BudgetedBytes` — a single
/// response larger than the cap degrades to 503 instead of reserving
/// the whole budget — leaving the other half for independent clients.
/// On the default 64 MiB server budget the cap is 32 MiB, so every
/// single HTTP/2 response up to 32 MiB still works; HTTP/1.1-only
/// servers never apply this cap.
fn per_connection_response_budget_limit(server_limit: usize) -> usize {
    (server_limit / 2).max(1)
}

/// Monotonic millisecond clock (process-lifetime epoch) stamping the
/// last connection write progress for the stall watchdog.
fn write_progress_now_ms() -> u64 {
    static EPOCH: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let elapsed = EPOCH.get_or_init(std::time::Instant::now).elapsed();
    u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX)
}

/// Record fresh write progress on a connection at the current instant.
fn bump_write_progress(progress: &AtomicU64) {
    progress.store(write_progress_now_ms(), Ordering::Release);
}

/// Default stall deadline for a response write that makes no progress.
const DEFAULT_WRITE_TIMEOUT: Duration = Duration::from_secs(30);

/// Hard upper bound for `writeTimeoutMs` (10 minutes).
const MAX_WRITE_TIMEOUT_MS: u64 = 600_000;

const _: () = assert!(DEFAULT_AGGREGATE_BODY_BYTES <= MAX_AGGREGATE_BODY_BYTES);
const _: () = assert!(DEFAULT_RESPONSE_BUDGET_BYTES <= MAX_AGGREGATE_BODY_BYTES);
const _: () = assert!(DEFAULT_WRITE_TIMEOUT.as_secs() * 1000 <= MAX_WRITE_TIMEOUT_MS);

/// Timeout for receiving HTTP/1.1 request headers on a connection.
const HEADER_READ_TIMEOUT: Duration = Duration::from_secs(30);

/// Timeout for reading an incoming HTTP/1.1 request body.
const DEFAULT_BODY_READ_TIMEOUT: Duration = Duration::from_secs(30);

/// Graceful shutdown drain window for active HTTP/1.1 connections.
const GRACEFUL_SHUTDOWN_TIMEOUT: Duration = Duration::from_secs(5);

/// Brief flush grace past the JS shutdown deadline, so the `503`
/// response the JS deadline abort sends for an in-flight handler is
/// actually written to the socket before the connection is dropped
/// instead of racing the abort and resetting the socket.
const SHUTDOWN_FLUSH_GRACE: Duration = Duration::from_millis(100);

/// Default body size limit exposed to `vael:http` (`DEFAULT_MAX_BODY_BYTES`).
const DEFAULT_BODY_LIMIT: usize = DEFAULT_MAX_BODY_BYTES;

#[derive(Default)]
struct ResourceCounts {
    routers: AtomicUsize,
    servers: AtomicUsize,
    pending_requests: AtomicUsize,
}

/// Per-isolate HTTP host state stored in `OpState`.
pub(crate) struct HttpState {
    driver: Option<tokio::runtime::Handle>,
    counts: Arc<ResourceCounts>,
    header_read_timeout: Duration,
    body_read_timeout: Duration,
    response_budget: Arc<HttpBodyBudget>,
}

impl HttpState {
    fn capture() -> Self {
        Self {
            driver: tokio::runtime::Handle::try_current().ok(),
            counts: Arc::new(ResourceCounts::default()),
            header_read_timeout: HEADER_READ_TIMEOUT,
            body_read_timeout: DEFAULT_BODY_READ_TIMEOUT,
            response_budget: HttpBodyBudget::new(DEFAULT_RESPONSE_BUDGET_BYTES),
        }
    }
}

/// Isolate/server byte budget enforced with a compare-and-swap reservation.
struct HttpBodyBudget {
    limit: usize,
    used: AtomicUsize,
}

/// RAII reservation against an [`HttpBodyBudget`]. Released on drop.
struct HttpBudgetGuard {
    budget: Arc<HttpBodyBudget>,
    bytes: usize,
}

impl HttpBodyBudget {
    fn new(limit: usize) -> Arc<Self> {
        Arc::new(Self {
            limit,
            used: AtomicUsize::new(0),
        })
    }

    fn try_acquire(self: &Arc<Self>, bytes: usize) -> Option<HttpBudgetGuard> {
        if bytes > self.limit {
            return None;
        }
        let mut current = self.used.load(Ordering::Acquire);
        loop {
            let next = current.checked_add(bytes)?;
            if next > self.limit {
                return None;
            }
            match self.used.compare_exchange_weak(
                current,
                next,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => {
                    return Some(HttpBudgetGuard {
                        budget: Arc::clone(self),
                        bytes,
                    });
                }
                Err(observed) => current = observed,
            }
        }
    }
}

impl HttpBudgetGuard {
    fn bytes(&self) -> usize {
        self.bytes
    }

    fn shrink_to(&mut self, bytes: usize) {
        if bytes >= self.bytes {
            return;
        }
        let release = self.bytes - bytes;
        self.budget.used.fetch_sub(release, Ordering::Release);
        self.bytes = bytes;
    }

    fn try_reserve_additional(&mut self, extra: usize) -> bool {
        if extra == 0 {
            return true;
        }
        let Some(next_held) = self.bytes.checked_add(extra) else {
            return false;
        };
        let mut current = self.budget.used.load(Ordering::Acquire);
        loop {
            let Some(next_used) = current.checked_add(extra) else {
                return false;
            };
            if next_used > self.budget.limit {
                return false;
            }
            match self.budget.used.compare_exchange_weak(
                current,
                next_used,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => {
                    self.bytes = next_held;
                    return true;
                }
                Err(observed) => current = observed,
            }
        }
    }
}

impl Drop for HttpBudgetGuard {
    fn drop(&mut self) {
        if self.bytes > 0 {
            self.budget.used.fetch_sub(self.bytes, Ordering::Release);
        }
    }
}

/// Async semaphore bounding concurrent blocking static-file I/O.
///
/// The permit is acquired asynchronously (`acquire_owned().await`) BEFORE
/// `tokio::task::spawn_blocking` in `op_vael_http_static_resolve`, so waiting
/// for one of the `MAX_CONCURRENT_STATIC_IO` permits never ties up a blocking
/// worker. The owned permit is moved into the blocking closure and releases
/// automatically when static I/O completes.
static STATIC_IO_SEMAPHORE: std::sync::OnceLock<Arc<Semaphore>> = std::sync::OnceLock::new();

fn static_io_semaphore() -> Arc<Semaphore> {
    Arc::clone(
        STATIC_IO_SEMAPHORE.get_or_init(|| Arc::new(Semaphore::new(MAX_CONCURRENT_STATIC_IO))),
    )
}

/// Liveness marker for one budgeted response body: alive while the
/// `BudgetedBytes` owner lives (including while h2 has already popped
/// the frame into its buffered data), dropped — and waiters woken —
/// when the last `Bytes` clone goes away. The stall watchdog races this
/// against a true inactivity deadline (see `OutgoingResponseLimiter`).
struct ResponseStallState {
    done: AtomicBool,
    notify: Notify,
}

/// Per-connection outgoing-response limiter: a capped share of the
/// server response budget plus a stall watchdog. The watchdog is armed
/// only for HTTP/2, where a stalled flow-control window can pin bytes
/// in h2's send buffer indefinitely (`WriteDeadlineIo` never sees a
/// socket write to time out on); HTTP/1.1 writes go straight to the
/// socket, where `WriteDeadlineIo` enforces the same `write_timeout`
/// as an inactivity deadline on the write itself.
///
/// The deadline is an *inactivity* deadline, not an absolute
/// body-lifetime cap: `progress` stamps the last connection write
/// progress (bumped by `WriteDeadlineIo::poll_write` /
/// `poll_write_vectored` whenever >0 bytes reach the socket and by
/// `BudgetedBody::poll_frame` whenever a frame is yielded), and the
/// watchdog fires disconnect/abort only when the body's bytes are
/// still held AND no write progress has occurred for a full
/// `write_timeout`. A slow-but-steadily-progressing transfer therefore
/// never trips it, however long it runs in total. The watchdog exits
/// as soon as the bytes are released, so completed responses cost one
/// short-lived task each.
struct OutgoingResponseLimiter {
    budget: Arc<HttpBodyBudget>,
    write_timeout: Duration,
    stall_abort_tx: watch::Sender<bool>,
    connection: Arc<ConnectionDisconnect>,
    /// Last connection write progress, in `write_progress_now_ms` units.
    progress: Arc<AtomicU64>,
    /// Only HTTP/2 arms the watchdog (see struct docs).
    watchdog_enabled: bool,
}

impl OutgoingResponseLimiter {
    fn arm(&self, state: Arc<ResponseStallState>) {
        if !self.watchdog_enabled {
            return;
        }
        let Ok(handle) = tokio::runtime::Handle::try_current() else {
            return;
        };
        let stall_abort_tx = self.stall_abort_tx.clone();
        let connection = Arc::clone(&self.connection);
        let progress = Arc::clone(&self.progress);
        let timeout = self.write_timeout;
        handle.spawn(async move {
            let mut deadline = tokio::time::Instant::now() + timeout;
            loop {
                if state.done.load(Ordering::Acquire) {
                    return;
                }
                let notified = state.notify.notified();
                tokio::pin!(notified);
                if notified.as_mut().enable() {
                    continue;
                }
                if state.done.load(Ordering::Acquire) {
                    return;
                }
                match tokio::time::timeout_at(deadline, notified).await {
                    Ok(()) => continue,
                    Err(_) => {
                        if state.done.load(Ordering::Acquire) {
                            return;
                        }
                        // Fire only on a full `write_timeout` with NO
                        // write progress. If progress is recent, push
                        // the deadline to `last_progress + timeout`.
                        let idle = Duration::from_millis(
                            write_progress_now_ms()
                                .saturating_sub(progress.load(Ordering::Acquire)),
                        );
                        if idle < timeout {
                            deadline = tokio::time::Instant::now() + (timeout - idle);
                            continue;
                        }
                        connection.signal_all();
                        let _ = stall_abort_tx.send(true);
                        return;
                    }
                }
            }
        });
    }
}

/// Resolves once the stall watchdog aborts this connection.
async fn wait_for_stall(stall_rx: &mut watch::Receiver<bool>) {
    while !*stall_rx.borrow() {
        if stall_rx.changed().await.is_err() {
            return;
        }
    }
}

/// Response body bytes whose budget reservation lives inside the `Bytes`
/// backing owner, so Hyper keeping a frame alive also keeps the charge alive.
struct BudgetedBytes {
    data: Vec<u8>,
    _guard: Option<HttpBudgetGuard>,
    _connection_guard: Option<HttpBudgetGuard>,
    stall: Option<Arc<ResponseStallState>>,
}

impl Drop for BudgetedBytes {
    fn drop(&mut self) {
        if let Some(state) = &self.stall {
            state.done.store(true, Ordering::Release);
            state.notify.notify_waiters();
        }
    }
}

impl AsRef<[u8]> for BudgetedBytes {
    fn as_ref(&self) -> &[u8] {
        &self.data
    }
}

/// Response body that releases a byte-budget reservation when Hyper drops it.
struct BudgetedBody {
    inner: Full<Bytes>,
    /// Connection write-progress stamp (`write_progress_now_ms` units),
    /// bumped on every yielded frame so the stall watchdog sees the
    /// transfer advancing even while h2 buffers the frame internally.
    progress: Option<Arc<AtomicU64>>,
}

impl BudgetedBody {
    fn plain(text: &'static str) -> Self {
        Self {
            inner: Full::new(Bytes::from_static(text.as_bytes())),
            progress: None,
        }
    }

    fn from_bytes(
        body: Vec<u8>,
        guard: Option<HttpBudgetGuard>,
        connection_guard: Option<HttpBudgetGuard>,
        limiter: Option<Arc<OutgoingResponseLimiter>>,
    ) -> Self {
        let has_guard = guard.is_some() || connection_guard.is_some();
        let stall = match (has_guard, &limiter) {
            (true, Some(limiter)) if !body.is_empty() => {
                let state = Arc::new(ResponseStallState {
                    done: AtomicBool::new(false),
                    notify: Notify::new(),
                });
                limiter.arm(Arc::clone(&state));
                Some(state)
            }
            _ => None,
        };
        let bytes = if has_guard {
            Bytes::from_owner(BudgetedBytes {
                data: body,
                _guard: guard,
                _connection_guard: connection_guard,
                stall,
            })
        } else {
            Bytes::from(body)
        };
        Self {
            inner: Full::new(bytes),
            progress: limiter.map(|limiter| Arc::clone(&limiter.progress)),
        }
    }
}

impl Body for BudgetedBody {
    type Data = Bytes;
    type Error = Infallible;

    fn poll_frame(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
    ) -> Poll<Option<Result<Frame<Self::Data>, Self::Error>>> {
        let this = self.get_mut();
        let poll = Pin::new(&mut this.inner).poll_frame(cx);
        if let Poll::Ready(Some(Ok(_frame))) = &poll
            && let Some(progress) = &this.progress
        {
            bump_write_progress(progress);
        }
        poll
    }

    fn is_end_stream(&self) -> bool {
        self.inner.is_end_stream()
    }

    fn size_hint(&self) -> SizeHint {
        self.inner.size_hint()
    }
}

/// Aborts a connection when one response write stalls past the deadline.
///
/// The timer is an inactivity deadline: it is armed when a response write
/// stalls (`Pending` or a partial write), reset whenever a write makes
/// progress (>0 bytes), and disarmed as soon as the response flush completes.
/// A slow-but-steadily-progressing transfer therefore never trips it, however
/// long it runs in total. It never runs during keep-alive idle reads and
/// never bleeds across pipelined requests. The sleep is boxed so this wrapper
/// stays [`Unpin`].
///
/// Generic over the inner stream (production: `TcpStream`) so tests can
/// substitute a deterministic stalled sink — a real loopback socket's
/// buffer sizes vary too much by OS (notably Windows) to stall reliably
/// at any fixed payload size.
struct WriteDeadlineIo<T = tokio::net::TcpStream> {
    inner: T,
    timeout: Duration,
    sleep: Option<Pin<Box<tokio::time::Sleep>>>,
    // Connection-level disconnect state (the same broadcast the peek
    // watcher drives): ANY transport error Hyper encounters on ANY OS
    // through this wrapper (BrokenPipe / ConnectionReset /
    // ConnectionAborted from the inner socket, and this wrapper's own
    // write-deadline `ConnectionAborted`) signals the whole connection
    // immediately, so every multiplexed HTTP/2 stream — not just the
    // most recently installed request — wakes instead of waiting for a
    // separate watcher observation.
    connection: Arc<ConnectionDisconnect>,
    // Connection write-progress stamp shared with the HTTP/2 stall
    // watchdog, bumped whenever a write here moves >0 bytes.
    progress: Option<Arc<AtomicU64>>,
}

impl<T> WriteDeadlineIo<T> {
    fn new(
        inner: T,
        timeout: Duration,
        connection: Arc<ConnectionDisconnect>,
        progress: Option<Arc<AtomicU64>>,
    ) -> Self {
        Self {
            inner,
            timeout,
            sleep: None,
            connection,
            progress,
        }
    }

    fn note_progress(&self) {
        if let Some(progress) = &self.progress {
            bump_write_progress(progress);
        }
    }

    fn note_transport_error(&self, err: &std::io::Error) {
        if matches!(
            err.kind(),
            std::io::ErrorKind::BrokenPipe
                | std::io::ErrorKind::ConnectionReset
                | std::io::ErrorKind::ConnectionAborted
        ) {
            self.connection.signal_all();
        }
    }

    fn clear_deadline(&mut self) {
        self.sleep = None;
    }

    fn arm_deadline(&mut self, cx: &mut Context<'_>) -> std::io::Result<()> {
        if self.sleep.is_none() {
            self.sleep = Some(Box::pin(tokio::time::sleep(self.timeout)));
        }
        let sleep = self.sleep.as_mut().expect("write deadline sleep is armed");
        if sleep.as_mut().poll(cx).is_ready() {
            self.clear_deadline();
            let err = std::io::Error::new(
                std::io::ErrorKind::ConnectionAborted,
                "response write deadline exceeded",
            );
            self.note_transport_error(&err);
            Err(err)
        } else {
            Ok(())
        }
    }

    fn poll_armed_deadline(&mut self, cx: &mut Context<'_>) -> std::io::Result<()> {
        if self.sleep.is_none() {
            return Ok(());
        }
        let sleep = self.sleep.as_mut().expect("write deadline sleep is armed");
        if sleep.as_mut().poll(cx).is_ready() {
            self.clear_deadline();
            let err = std::io::Error::new(
                std::io::ErrorKind::ConnectionAborted,
                "response write deadline exceeded",
            );
            self.note_transport_error(&err);
            return Err(err);
        }
        Ok(())
    }
}

impl<T: AsyncRead + Unpin> AsyncRead for WriteDeadlineIo<T> {
    fn poll_read(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<std::io::Result<()>> {
        // Pipelined input arriving on the socket must NOT reset or disarm an
        // in-progress response's write deadline. The deadline is disarmed
        // only by a successful `poll_flush` (or `poll_shutdown`) below, once
        // the response bytes have actually drained to the socket.
        let this = self.get_mut();
        match Pin::new(&mut this.inner).poll_read(cx, buf) {
            Poll::Ready(Err(err)) => {
                this.note_transport_error(&err);
                Poll::Ready(Err(err))
            }
            other => other,
        }
    }
}

impl<T: AsyncWrite + Unpin> AsyncWrite for WriteDeadlineIo<T> {
    fn poll_write(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &[u8],
    ) -> Poll<std::io::Result<usize>> {
        let this = self.get_mut();
        if let Err(err) = this.poll_armed_deadline(cx) {
            return Poll::Ready(Err(err));
        }
        let want = buf.len();
        let poll = Pin::new(&mut this.inner).poll_write(cx, buf);
        match poll {
            Poll::Pending => {
                if let Err(err) = this.arm_deadline(cx) {
                    return Poll::Ready(Err(err));
                }
                Poll::Pending
            }
            Poll::Ready(Ok(written)) => {
                if written > 0 {
                    // Progress: stamp the connection clock and reset the
                    // inactivity deadline, so a steadily-progressing
                    // transfer is never aborted for its total duration.
                    this.note_progress();
                    this.clear_deadline();
                }
                if written < want
                    && let Err(err) = this.arm_deadline(cx)
                {
                    return Poll::Ready(Err(err));
                }
                Poll::Ready(Ok(written))
            }
            Poll::Ready(Err(err)) => {
                this.note_transport_error(&err);
                Poll::Ready(Err(err))
            }
        }
    }

    fn is_write_vectored(&self) -> bool {
        AsyncWrite::is_write_vectored(&self.inner)
    }

    fn poll_write_vectored(
        self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        bufs: &[std::io::IoSlice<'_>],
    ) -> Poll<std::io::Result<usize>> {
        let this = self.get_mut();
        if let Err(err) = this.poll_armed_deadline(cx) {
            return Poll::Ready(Err(err));
        }
        let want: usize = bufs.iter().map(|buf| buf.len()).sum();
        if want == 0 {
            return Poll::Ready(Ok(0));
        }
        let poll = Pin::new(&mut this.inner).poll_write_vectored(cx, bufs);
        match poll {
            Poll::Pending => {
                if let Err(err) = this.arm_deadline(cx) {
                    return Poll::Ready(Err(err));
                }
                Poll::Pending
            }
            Poll::Ready(Ok(written)) => {
                if written > 0 {
                    this.note_progress();
                    this.clear_deadline();
                }
                if written < want
                    && let Err(err) = this.arm_deadline(cx)
                {
                    return Poll::Ready(Err(err));
                }
                Poll::Ready(Ok(written))
            }
            Poll::Ready(Err(err)) => {
                this.note_transport_error(&err);
                Poll::Ready(Err(err))
            }
        }
    }

    fn poll_flush(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        let this = self.get_mut();
        if let Err(err) = this.poll_armed_deadline(cx) {
            return Poll::Ready(Err(err));
        }
        match Pin::new(&mut this.inner).poll_flush(cx) {
            Poll::Ready(Ok(())) => {
                this.clear_deadline();
                Poll::Ready(Ok(()))
            }
            Poll::Ready(Err(err)) => {
                this.note_transport_error(&err);
                this.clear_deadline();
                Poll::Ready(Err(err))
            }
            Poll::Pending => Poll::Pending,
        }
    }

    fn poll_shutdown(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
        let this = self.get_mut();
        if let Err(err) = this.poll_armed_deadline(cx) {
            return Poll::Ready(Err(err));
        }
        match Pin::new(&mut this.inner).poll_shutdown(cx) {
            Poll::Ready(Ok(())) => {
                this.clear_deadline();
                Poll::Ready(Ok(()))
            }
            Poll::Ready(Err(err)) => {
                this.note_transport_error(&err);
                this.clear_deadline();
                Poll::Ready(Err(err))
            }
            Poll::Pending => Poll::Pending,
        }
    }
}

struct RouterResource {
    router: RefCell<Router>,
    counts: Arc<ResourceCounts>,
}

impl Drop for RouterResource {
    fn drop(&mut self) {
        self.counts.routers.fetch_sub(1, Ordering::Relaxed);
    }
}

impl Resource for RouterResource {
    fn name(&self) -> std::borrow::Cow<'_, str> {
        "vael::http::Router".into()
    }
}

/// Connection-level client-disconnect broadcast shared by every
/// request/stream on one TCP connection.
///
/// HTTP/1.1 keep-alive serves requests serially, so a single
/// "current request" disconnect slot sufficed there. Multiplexed
/// HTTP/2 (h2c) streams must not share that slot: installing stream
/// #2 would overwrite stream #1's signal and a peer hangup would
/// only wake the latest stream. Instead each request registers a
/// [`Weak`] handle to its per-request [`ClientDisconnect`] here, and
/// [`ConnectionDisconnect::signal_all`] both sets the sticky
/// peer-closed flag, broadcasts on the connection-level [`Notify`],
/// and signals every still-live registered request. Dead weak
/// handles are pruned on registration/signal, so the registry stays
/// bounded by the live stream count (itself capped by
/// `HTTP2_MAX_CONCURRENT_STREAMS`).
struct ConnectionDisconnect {
    peer_closed: AtomicBool,
    notify: Notify,
    active: StdMutex<Vec<Weak<ClientDisconnect>>>,
}

impl ConnectionDisconnect {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            peer_closed: AtomicBool::new(false),
            notify: Notify::new(),
            active: StdMutex::new(Vec::new()),
        })
    }

    fn is_closed(&self) -> bool {
        self.peer_closed.load(Ordering::Acquire)
    }

    /// Register one request's disconnect handle for broadcast.
    /// Registration and the closed check are atomic under the lock
    /// (paired with `signal_all` storing the flag before taking the
    /// lock), so a hangup racing registration is never missed: either
    /// `signal_all` sees the pushed handle, or registration observes
    /// the stored flag and signals the new request itself.
    fn register(&self, disconnect: &Arc<ClientDisconnect>) {
        let closed = {
            let Ok(mut active) = self.active.lock() else {
                return;
            };
            let closed = self.is_closed();
            if !closed {
                active.retain(|weak| weak.strong_count() > 0);
                active.push(Arc::downgrade(disconnect));
            }
            closed
        };
        if closed {
            disconnect.signal();
        }
    }

    /// Signal peer hangup to every in-flight stream on this connection.
    fn signal_all(&self) {
        self.peer_closed.store(true, Ordering::Release);
        self.notify.notify_waiters();
        if let Ok(mut active) = self.active.lock() {
            active.retain(|weak| match weak.upgrade() {
                Some(disconnect) => {
                    disconnect.signal();
                    true
                }
                None => false,
            });
        }
    }

    /// Resolves once the peer has hung up on this connection.
    async fn wait_closed(&self) {
        loop {
            if self.is_closed() {
                return;
            }
            let notified = self.notify.notified();
            tokio::pin!(notified);
            if notified.as_mut().enable() {
                continue;
            }
            if self.is_closed() {
                continue;
            }
            notified.await;
        }
    }
}

/// Per-request client-disconnect signal shared between the Hyper
/// connection task and the JS streaming read loop. Signalled when
/// the peer's socket reaches EOF/errors (observed by a peek watcher
/// on a cloned socket handle) or when the Hyper request future is
/// dropped; JS races `op_vael_http_wait_disconnect` against
/// `reader.read()` so a stalled stream is cancelled promptly.
struct ClientDisconnect {
    disconnected: AtomicBool,
    notify: Notify,
    // Active `wait_disconnect` waiter IDs (one per in-flight JS
    // body drain) and the subset explicitly cancelled by JS when
    // its drain finished. A cancelled waiter wakes, unregisters,
    // and resolves `false` immediately instead of lingering in the
    // request's waiter list until disconnect/shutdown.
    active_waiters: StdMutex<HashSet<u64>>,
    cancelled_waiters: StdMutex<HashSet<u64>>,
}

impl ClientDisconnect {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            disconnected: AtomicBool::new(false),
            notify: Notify::new(),
            active_waiters: StdMutex::new(HashSet::new()),
            cancelled_waiters: StdMutex::new(HashSet::new()),
        })
    }

    /// Cancel one registered waiter (no-op if it already finished).
    fn cancel_wait(&self, waiter_id: u64) {
        let was_active = self
            .active_waiters
            .lock()
            .map(|mut set| set.remove(&waiter_id))
            .unwrap_or(false);
        if was_active {
            if let Ok(mut set) = self.cancelled_waiters.lock() {
                set.insert(waiter_id);
            }
            self.notify.notify_waiters();
        }
    }

    fn wait_is_cancelled(&self, waiter_id: u64) -> bool {
        self.cancelled_waiters
            .lock()
            .map(|set| set.contains(&waiter_id))
            .unwrap_or(false)
    }

    fn finish_wait(&self, waiter_id: u64) {
        if let Ok(mut set) = self.active_waiters.lock() {
            set.remove(&waiter_id);
        }
        if let Ok(mut set) = self.cancelled_waiters.lock() {
            set.remove(&waiter_id);
        }
    }

    fn signal(&self) {
        if !self.disconnected.swap(true, Ordering::AcqRel) {
            self.notify.notify_waiters();
        }
    }

    fn is_disconnected(&self) -> bool {
        self.disconnected.load(Ordering::Acquire)
    }

    /// Wait for disconnect under a caller-supplied waiter ID.
    /// Returns `true` on disconnect, `false` when JS cancelled this
    /// waiter (its drain finished normally). The ID is unregistered
    /// on every exit, so finished waits never accumulate.
    async fn wait_cancellable(&self, waiter_id: u64) -> bool {
        if let Ok(mut set) = self.active_waiters.lock() {
            set.insert(waiter_id);
        }
        loop {
            if self.is_disconnected() {
                self.finish_wait(waiter_id);
                return true;
            }
            if self.wait_is_cancelled(waiter_id) {
                self.finish_wait(waiter_id);
                return false;
            }
            let notified = self.notify.notified();
            tokio::pin!(notified);
            if notified.as_mut().enable() {
                continue;
            }
            if self.is_disconnected() || self.wait_is_cancelled(waiter_id) {
                continue;
            }
            notified.await;
        }
    }
}

/// Signals disconnect when the Hyper request future is dropped
/// (client gone mid-request, or the response already completed, in
/// which case JS no longer waits on the signal).
struct DisconnectGuard(Arc<ClientDisconnect>);

impl Drop for DisconnectGuard {
    fn drop(&mut self) {
        self.0.signal();
    }
}

struct IncomingRequest {
    method: String,
    is_head: bool,
    url: String,
    path: String,
    remote_addr: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    request_guard: Option<HttpBudgetGuard>,
    resp_tx: oneshot::Sender<HttpResponseData>,
    disconnect: Arc<ClientDisconnect>,
    // Connection-level disconnect broadcast (see `serve_connection`):
    // set once the peek watcher observes EOF/error on this
    // connection, so a request installed after that moment still
    // sees the disconnect instead of losing the event, and every
    // multiplexed HTTP/2 stream on the connection wakes together.
    connection: Arc<ConnectionDisconnect>,
}

struct HttpResponseData {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
    guard: Option<HttpBudgetGuard>,
}

struct IncomingRequestResource {
    is_head: bool,
    data: RefCell<Option<IncomingRequestData>>,
    resp_tx: RefCell<Option<oneshot::Sender<HttpResponseData>>>,
    counts: Arc<ResourceCounts>,
    // Held until the request resource is dropped (or the response is admitted)
    // so in-flight bodies stay charged.
    _request_guard: RefCell<Option<HttpBudgetGuard>>,
    response_budget: Arc<HttpBodyBudget>,
    // Response-budget reservation made before a static file was read.
    preset_response_guard: RefCell<Option<HttpBudgetGuard>>,
    disconnect: Arc<ClientDisconnect>,
    connection: Arc<ConnectionDisconnect>,
}

impl Drop for IncomingRequestResource {
    fn drop(&mut self) {
        self.counts.pending_requests.fetch_sub(1, Ordering::Relaxed);
    }
}

struct IncomingRequestData {
    method: String,
    url: String,
    path: String,
    remote_addr: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Resource for IncomingRequestResource {
    fn name(&self) -> std::borrow::Cow<'_, str> {
        "vael::http::Request".into()
    }
}

struct ActiveConnGuard {
    active_conns: Arc<AtomicUsize>,
    conns_drained: Arc<Notify>,
}

impl ActiveConnGuard {
    fn new(active_conns: Arc<AtomicUsize>, conns_drained: Arc<Notify>) -> Self {
        active_conns.fetch_add(1, Ordering::AcqRel);
        Self {
            active_conns,
            conns_drained,
        }
    }
}

impl Drop for ActiveConnGuard {
    fn drop(&mut self) {
        if self.active_conns.fetch_sub(1, Ordering::AcqRel) == 1 {
            self.conns_drained.notify_waiters();
        }
    }
}

struct ServerInner {
    rx: AsyncMutex<mpsc::Receiver<IncomingRequest>>,
    shutdown_tx: watch::Sender<bool>,
    shutdown_rx: watch::Receiver<bool>,
    accept_task: StdMutex<Option<JoinHandle<()>>>,
    active_conns: Arc<AtomicUsize>,
    conns_drained: Arc<Notify>,
    counts: Arc<ResourceCounts>,
    response_budget: Arc<HttpBodyBudget>,
    /// Earliest absolute drain deadline recorded by stop-accept/drain, so
    /// per-connection graceful shutdown obeys the caller's configured
    /// `shutdownTimeoutMs` instead of a separate hardcoded native window.
    drain_deadline: Arc<StdMutex<Option<tokio::time::Instant>>>,
}

/// Records (keeping the earliest) the absolute drain deadline for `inner`
/// and returns it. Called BEFORE signalling shutdown so connections racing
/// the signal observe the deadline.
fn record_drain_deadline(inner: &ServerInner, timeout: Duration) -> tokio::time::Instant {
    let deadline = tokio::time::Instant::now() + timeout;
    if let Ok(mut slot) = inner.drain_deadline.lock() {
        let entry = slot.get_or_insert(deadline);
        if deadline < *entry {
            *entry = deadline;
        }
        *entry
    } else {
        deadline
    }
}

/// Converts a caller-supplied remaining-ms budget to a `Duration` honoring
/// it exactly (no separate hardcoded native timeout, and no upper clamp
/// that could cut short a longer configured `shutdownTimeoutMs`). A
/// non-finite/negative value falls back to the graceful default.
fn drain_timeout_from_ms(timeout_ms: f64) -> Duration {
    if timeout_ms.is_finite() && timeout_ms >= 0.0 {
        Duration::from_millis(timeout_ms as u64)
    } else {
        GRACEFUL_SHUTDOWN_TIMEOUT
    }
}

struct HttpServerResource {
    inner: Arc<ServerInner>,
}

impl Drop for HttpServerResource {
    fn drop(&mut self) {
        let _ = self.inner.shutdown_tx.send(true);
        if let Ok(mut guard) = self.inner.accept_task.lock()
            && let Some(handle) = guard.take()
        {
            handle.abort();
        }
        self.inner.counts.servers.fetch_sub(1, Ordering::Relaxed);
    }
}

impl Resource for HttpServerResource {
    fn name(&self) -> std::borrow::Cow<'_, str> {
        "vael::http::Server".into()
    }
}

// ---------------------------------------------------------------------------
// V8 response helpers
// ---------------------------------------------------------------------------

fn response_obj<'s>(scope: &mut v8::PinScope<'s, '_>) -> v8::Local<'s, v8::Object> {
    let prototype = v8::null(scope);
    v8::Object::with_prototype_and_properties(scope, prototype.into(), &[], &[])
}

fn set<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    object: v8::Local<'s, v8::Object>,
    name: &str,
    value: v8::Local<'s, v8::Value>,
) {
    let Some(key) = v8::String::new(scope, name) else {
        return;
    };
    object.create_data_property(scope, key.into(), value);
}

fn set_string<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    object: v8::Local<'s, v8::Object>,
    name: &str,
    value: &str,
) {
    let Some(value) = v8::String::new(scope, value) else {
        return;
    };
    set(scope, object, name, value.into());
}

fn set_number<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    object: v8::Local<'s, v8::Object>,
    name: &str,
    value: f64,
) {
    set(scope, object, name, v8::Number::new(scope, value).into());
}

fn set_bool<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    object: v8::Local<'s, v8::Object>,
    name: &str,
    value: bool,
) {
    set(scope, object, name, v8::Boolean::new(scope, value).into());
}

fn failure<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    name: &str,
    code: Option<&str>,
    message: &str,
) -> v8::Local<'s, v8::Value> {
    let obj = response_obj(scope);
    set_bool(scope, obj, "ok", false);
    set_string(scope, obj, "name", name);
    if let Some(code) = code {
        set_string(scope, obj, "code", code);
    }
    set_string(scope, obj, "message", message);
    obj.into()
}

fn core_failure<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    err: &HttpCoreError,
) -> v8::Local<'s, v8::Value> {
    failure(scope, "Error", Some(err.code().as_str()), &err.to_string())
}

fn ok_unit<'s>(scope: &mut v8::PinScope<'s, '_>) -> v8::Local<'s, v8::Value> {
    let obj = response_obj(scope);
    set_bool(scope, obj, "ok", true);
    obj.into()
}

fn bytes_to_v8<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    bytes: Vec<u8>,
) -> Option<v8::Local<'s, v8::Value>> {
    let length = bytes.len();
    let array = if length == 0 {
        let buffer = v8::ArrayBuffer::new(scope, 0);
        v8::Uint8Array::new(scope, buffer, 0, 0)
    } else {
        let store = v8::ArrayBuffer::new_backing_store_from_bytes(bytes.into_boxed_slice());
        let store = store.make_shared();
        let buffer = v8::ArrayBuffer::with_backing_store(scope, &store);
        v8::Uint8Array::new(scope, buffer, 0, length)
    };
    array.map(Into::into)
}

fn set_index_own<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    arr: v8::Local<'s, v8::Array>,
    index: u32,
    value: v8::Local<'s, v8::Value>,
) {
    let Some(key) = v8::Integer::new_from_unsigned(scope, index).to_string(scope) else {
        return;
    };
    let obj: v8::Local<'s, v8::Object> = arr.into();
    obj.create_data_property(scope, key.into(), value);
}

fn pairs_to_v8_array<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    pairs: &[(String, String)],
) -> v8::Local<'s, v8::Array> {
    let arr = v8::Array::new(scope, pairs.len() as i32);
    for (idx, (k, v)) in pairs.iter().enumerate() {
        let pair = v8::Array::new(scope, 2);
        if let Some(ks) = v8::String::new(scope, k) {
            set_index_own(scope, pair, 0, ks.into());
        }
        if let Some(vs) = v8::String::new(scope, v) {
            set_index_own(scope, pair, 1, vs.into());
        }
        set_index_own(scope, arr, idx as u32, pair.into());
    }
    arr
}

fn copy_strict_string(
    scope: &v8::PinScope<'_, '_>,
    value: v8::Local<'_, v8::Value>,
    type_msg: &'static str,
) -> Result<String, (&'static str, &'static str)> {
    let Ok(string) = v8::Local::<v8::String>::try_from(value) else {
        return Err(("TypeError", type_msg));
    };
    let length = string.utf8_length(scope);
    let capacity = length
        .checked_add(4)
        .ok_or(("RangeError", "string length overflow"))?;
    let mut buffer = Vec::new();
    buffer
        .try_reserve_exact(capacity)
        .map_err(|_| ("RangeError", "failed to allocate string buffer"))?;
    buffer.resize(capacity, 0);
    let written = string.write_utf8_v2(scope, &mut buffer, v8::WriteFlags::default(), None);
    buffer.truncate(written);
    String::from_utf8(buffer)
        .map_err(|_| ("TypeError", "string contains an unpaired UTF-16 surrogate"))
}

fn read_uint8_array(
    scope: &v8::PinScope<'_, '_>,
    value: v8::Local<'_, v8::Value>,
    type_msg: &'static str,
) -> Result<Vec<u8>, (&'static str, &'static str)> {
    let Ok(view) = v8::Local::<v8::Uint8Array>::try_from(value) else {
        return Err(("TypeError", type_msg));
    };
    let Some(buffer) = view.buffer(scope) else {
        return Err(("TypeError", "Uint8Array buffer is detached"));
    };
    if buffer.was_detached() {
        return Err(("TypeError", "Uint8Array buffer is detached"));
    }
    let length = view.byte_length();
    let offset = view.byte_offset();
    let Some(end) = offset.checked_add(length) else {
        return Err((
            "TypeError",
            "Uint8Array buffer is detached or out of bounds",
        ));
    };
    if end > buffer.byte_length() {
        return Err((
            "TypeError",
            "Uint8Array buffer is detached or out of bounds",
        ));
    }
    let mut bytes = Vec::new();
    bytes
        .try_reserve_exact(length)
        .map_err(|_| ("RangeError", "failed to allocate byte buffer"))?;
    bytes.resize(length, 0);
    if length <= i32::MAX as usize {
        if view.copy_contents(&mut bytes) != length {
            return Err((
                "TypeError",
                "Uint8Array buffer is detached or out of bounds",
            ));
        }
    } else {
        let store = buffer.get_backing_store();
        let slice = store.get(offset..end).ok_or((
            "TypeError",
            "Uint8Array buffer is detached or out of bounds",
        ))?;
        for (dst, src) in bytes.iter_mut().zip(slice.iter()) {
            *dst = src.get();
        }
    }
    Ok(bytes)
}

/// Validates a `Uint8Array` view and returns its byte length without copying
/// any bytes out of V8, so the response budget can be reserved first.
fn uint8_array_byte_len(
    scope: &v8::PinScope<'_, '_>,
    value: v8::Local<'_, v8::Value>,
    type_msg: &'static str,
) -> Result<usize, (&'static str, &'static str)> {
    let Ok(view) = v8::Local::<v8::Uint8Array>::try_from(value) else {
        return Err(("TypeError", type_msg));
    };
    let Some(buffer) = view.buffer(scope) else {
        return Err(("TypeError", "Uint8Array buffer is detached"));
    };
    if buffer.was_detached() {
        return Err(("TypeError", "Uint8Array buffer is detached"));
    }
    let length = view.byte_length();
    let offset = view.byte_offset();
    let Some(end) = offset.checked_add(length) else {
        return Err((
            "TypeError",
            "Uint8Array buffer is detached or out of bounds",
        ));
    };
    if end > buffer.byte_length() {
        return Err((
            "TypeError",
            "Uint8Array buffer is detached or out of bounds",
        ));
    }
    Ok(length)
}

/// Sends the budget-exhausted 503 response for `req_rid` and returns `ok`.
/// Used when the response budget cannot admit a body *before* it is copied.
fn respond_budget_exhausted<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    state: &mut OpState,
    req_rid: ResourceId,
) -> v8::Local<'s, v8::Value> {
    let Ok(res) = state
        .resource_table
        .take::<IncomingRequestResource>(req_rid)
    else {
        return failure(
            scope,
            "Error",
            Some("VAEL_HTTP_CLOSED"),
            "request already responded or closed",
        );
    };
    drop(res._request_guard.borrow_mut().take());
    drop(res.preset_response_guard.borrow_mut().take());
    if let Some(resp_tx) = res.resp_tx.borrow_mut().take() {
        let _ = resp_tx.send(HttpResponseData {
            status: 503,
            headers: vec![(
                "content-type".to_owned(),
                "text/plain; charset=utf-8".to_owned(),
            )],
            body: b"Service Unavailable".to_vec(),
            guard: None,
        });
    }
    ok_unit(scope)
}

// ---------------------------------------------------------------------------
// Router & Policy Ops
// ---------------------------------------------------------------------------

#[op2(fast)]
fn op_vael_http_default_max_body_bytes() -> f64 {
    DEFAULT_BODY_LIMIT as f64
}

/// Monotonic millisecond clock (from a process-lifetime `Instant` epoch)
/// for shutdown-deadline arithmetic in `http.js`; never wall-clock time,
/// which can jump backward and corrupt `deadlineAt`/`remainingMs`.
#[op2(fast)]
fn op_vael_http_monotonic_ms() -> f64 {
    static EPOCH: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let epoch = EPOCH.get_or_init(std::time::Instant::now);
    epoch.elapsed().as_secs_f64() * 1000.0
}

#[op2]
fn op_vael_http_random_id<'s>(scope: &mut v8::PinScope<'s, '_>) -> v8::Local<'s, v8::Value> {
    let mut bytes = [0u8; 16];
    if getrandom::fill(&mut bytes).is_err() {
        return failure(
            scope,
            "Error",
            Some("VAEL_HTTP_RANDOM"),
            "OS entropy source failed",
        );
    }
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let id = format!(
        "{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        bytes[0],
        bytes[1],
        bytes[2],
        bytes[3],
        bytes[4],
        bytes[5],
        bytes[6],
        bytes[7],
        bytes[8],
        bytes[9],
        bytes[10],
        bytes[11],
        bytes[12],
        bytes[13],
        bytes[14],
        bytes[15]
    );
    let obj = response_obj(scope);
    set_bool(scope, obj, "ok", true);
    set_string(scope, obj, "id", &id);
    obj.into()
}

#[op2]
fn op_vael_http_router_create<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    state: &mut OpState,
) -> v8::Local<'s, v8::Value> {
    let counts = {
        let Some(http_state) = state.try_borrow::<HttpState>() else {
            return failure(
                scope,
                "Error",
                Some("VAEL_HTTP_INTERNAL"),
                "HTTP state unavailable",
            );
        };
        Arc::clone(&http_state.counts)
    };
    let prev = counts.routers.fetch_add(1, Ordering::Relaxed);
    if prev >= MAX_ROUTERS {
        counts.routers.fetch_sub(1, Ordering::Relaxed);
        return failure(
            scope,
            "RangeError",
            Some("VAEL_HTTP_LIMIT"),
            "maximum number of ServeMux routers exceeded",
        );
    }
    let rid = state.resource_table.add(RouterResource {
        router: RefCell::new(Router::new()),
        counts,
    });
    let obj = response_obj(scope);
    set_bool(scope, obj, "ok", true);
    set_number(scope, obj, "rid", f64::from(rid));
    obj.into()
}

#[op2(fast)]
fn op_vael_http_router_close(state: &mut OpState, #[smi] router_rid: ResourceId) -> bool {
    state
        .resource_table
        .take::<RouterResource>(router_rid)
        .is_ok()
}

#[op2]
fn op_vael_http_router_add<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    state: &mut OpState,
    #[smi] router_rid: ResourceId,
    #[string] pattern: String,
    #[smi] handler_id: u32,
) -> v8::Local<'s, v8::Value> {
    let Ok(resource) = state.resource_table.get::<RouterResource>(router_rid) else {
        return failure(scope, "Error", Some("VAEL_HTTP_CLOSED"), "router is closed");
    };
    let mut router = resource.router.borrow_mut();
    match router.add(&pattern, handler_id as usize) {
        Ok(()) => ok_unit(scope),
        Err(err) => core_failure(scope, &err),
    }
}

fn percent_decoded_is_dot_segment(raw: &str) -> bool {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return false;
            }
            let (Some(hi), Some(lo)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2])) else {
                return false;
            };
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    out == b"." || out == b".."
}

fn path_has_dot_segment(path: &str) -> bool {
    let Some(rest) = path.strip_prefix('/') else {
        return false;
    };
    rest.split('/').any(percent_decoded_is_dot_segment)
}

#[op2]
fn op_vael_http_router_match<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    state: &mut OpState,
    #[smi] router_rid: ResourceId,
    #[string] method: String,
    #[string] path: String,
) -> v8::Local<'s, v8::Value> {
    let Ok(resource) = state.resource_table.get::<RouterResource>(router_rid) else {
        return failure(scope, "Error", Some("VAEL_HTTP_CLOSED"), "router is closed");
    };
    let router = resource.router.borrow();
    let obj = response_obj(scope);
    match router.match_route(&method, &path) {
        RouteMatch::Matched { handler_id, params } => {
            set_number(scope, obj, "status", 200.0);
            set_number(scope, obj, "handlerId", handler_id as f64);
            let params_arr = pairs_to_v8_array(scope, &params);
            set(scope, obj, "params", params_arr.into());
        }
        RouteMatch::MethodNotAllowed { allow } => {
            set_number(scope, obj, "status", 405.0);
            let allow_arr = v8::Array::new(scope, allow.len() as i32);
            for (idx, method_name) in allow.iter().enumerate() {
                if let Some(ms) = v8::String::new(scope, method_name) {
                    set_index_own(scope, allow_arr, idx as u32, ms.into());
                }
            }
            set(scope, obj, "allow", allow_arr.into());
        }
        RouteMatch::NotFound => {
            if path_has_dot_segment(&path) {
                set_number(scope, obj, "status", 400.0);
                set_string(scope, obj, "code", "VAEL_HTTP_INVALID_PATH");
            } else {
                set_number(scope, obj, "status", 404.0);
            }
        }
    }
    obj.into()
}

struct StaticRootResource {
    root: Arc<StaticRoot>,
    /// Anchored root path used for per-file `fs:read` checks in
    /// checked mode (the raw guest string on the fast path).
    root_path: PathBuf,
}

impl Resource for StaticRootResource {
    fn name(&self) -> std::borrow::Cow<'_, str> {
        "vael::http::StaticRoot".into()
    }
}

/// Static-file roots are mediated through the checked filesystem:
/// the root and every served file need `fs:read` in checked mode
/// (missing permission state fails closed via the fallback engine).
#[op2]
fn op_vael_http_static_open<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    state: &mut OpState,
    #[string] root_dir: String,
) -> v8::Local<'s, v8::Value> {
    if root_dir.is_empty() || root_dir.as_bytes().contains(&0) {
        return failure(
            scope,
            "TypeError",
            None,
            "static rootDir must be a non-empty string",
        );
    }
    let snap = crate::perm_state::NetPermSnapshot::from_state(state);
    let root_path = if snap.fast_path {
        PathBuf::from(&root_dir)
    } else {
        match crate::perm_state::check_fs_host_checked(
            &snap.engine,
            snap.cwd_path(),
            vaeljs_module_policy::permissions::FsVerb::Read,
            &root_dir,
            false,
            "vael:http",
            "static",
        ) {
            Ok(path) => path,
            Err(denied) => {
                return failure(
                    scope,
                    "PermissionDenied",
                    Some("VAEL_PERMISSION_DENIED"),
                    &format!("Permission denied: {}", denied.verb.name()),
                );
            }
        }
    };
    match StaticRoot::open(&root_path) {
        Ok(root) => {
            let rid = state.resource_table.add(StaticRootResource {
                root: Arc::new(root),
                root_path,
            });
            let obj = response_obj(scope);
            set_bool(scope, obj, "ok", true);
            set_number(scope, obj, "rid", f64::from(rid));
            obj.into()
        }
        Err(_) => failure(
            scope,
            "Error",
            Some("VAEL_HTTP_INVALID_PATH"),
            "static root is not a directory",
        ),
    }
}

#[op2(fast)]
fn op_vael_http_static_close(state: &mut OpState, #[smi] root_rid: ResourceId) -> bool {
    state
        .resource_table
        .take::<StaticRootResource>(root_rid)
        .is_ok()
}

enum StaticResolveResult {
    File {
        status: u16,
        mime_type: &'static str,
        size: u64,
        body: Vec<u8>,
        etag: String,
        last_modified: Option<String>,
        content_range: Option<String>,
        guard: Option<HttpBudgetGuard>,
        /// Whether the bytes came from the directory index file
        /// actually opened by `StaticRoot::open_file` (see
        /// `OpenedStaticFile::served_index`); the async caller
        /// authorizes that exact path after the blocking open.
        served_index: bool,
    },
    NotModified {
        etag: String,
        last_modified: Option<String>,
        served_index: bool,
    },
    RangeNotSatisfiable {
        total_size: u64,
        etag: String,
        last_modified: Option<String>,
        served_index: bool,
    },
    Miss {
        status: u16,
        code: Option<&'static str>,
        message: &'static str,
    },
}

fn static_miss(
    status: u16,
    code: Option<&'static str>,
    message: &'static str,
) -> StaticResolveResult {
    StaticResolveResult::Miss {
        status,
        code,
        message,
    }
}

fn sha256_etag(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(34);
    out.push('"');
    {
        use std::fmt::Write as _;
        for byte in &digest[..16] {
            let _ = write!(out, "{byte:02x}");
        }
    }
    out.push('"');
    out
}

/// Streams the already-opened `file` through SHA-256 with a fixed 64 KiB
/// scratch buffer. Used for `HEAD` only, where no body snapshot is taken.
fn compute_static_etag(file: &mut File, size: u64) -> std::io::Result<String> {
    file.seek(SeekFrom::Start(0))?;
    let mut hasher = Sha256::new();
    let mut remaining = size;
    let mut buf = [0_u8; 64 * 1024];
    while remaining > 0 {
        let want = usize::try_from(remaining.min(buf.len() as u64)).unwrap_or(buf.len());
        let read = file.read(&mut buf[..want])?;
        if read == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::UnexpectedEof,
                "static file changed while hashing",
            ));
        }
        hasher.update(&buf[..read]);
        remaining -= read as u64;
    }
    let digest = hasher.finalize();
    let mut out = String::with_capacity(34);
    out.push('"');
    {
        use std::fmt::Write as _;
        for byte in &digest[..16] {
            let _ = write!(out, "{byte:02x}");
        }
    }
    out.push('"');
    Ok(out)
}

fn entity_tag_list_matches(header: &str, current: &str) -> bool {
    // RFC 9110 §13.1.2: `*` is accepted ONLY when the trimmed entire
    // header is exactly `"*"` — never as a list element (`", *"` or
    // `"*, "` with empty elements around it are invalid, matching nothing).
    let trimmed_header = header.trim_matches(|c| c == ' ' || c == '\t');
    if trimmed_header == "*" {
        return true;
    }
    // NOTE: no naive `split(',')` pre-check for `*` here — commas and `*`
    // inside quoted entity-tags (`"a,*"`, `"*"`) are data, not list
    // syntax. The quote-aware parser below handles them; any *unquoted*
    // `*` reaching the parser is a non-standalone star (standalone was
    // handled above) and never matches.
    let current_opaque = current.strip_prefix("W/").unwrap_or(current);
    let bytes = header.as_bytes();
    // Parse and validate the ENTIRE entity-tag list before reporting a
    // match, so a valid prefix cannot mask a malformed tail.
    let mut tags: Vec<&str> = Vec::new();
    let mut star = false;
    let mut star_count: usize = 0;
    let mut i = 0;
    while i < bytes.len() {
        while i < bytes.len() && matches!(bytes[i], b' ' | b'\t') {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        if bytes[i] == b',' {
            // Empty list elements are ignored per RFC 9110 list rules.
            i += 1;
            continue;
        }
        if bytes[i] == b'*' {
            star = true;
            star_count += 1;
            i += 1;
        } else {
            // RFC 9110 §8.8.3: `weak = %s"W/"` is case-sensitive; a lowercase
            // `w/` is not a weak prefix and makes the entity-tag invalid.
            if i + 1 < bytes.len() && bytes[i] == b'W' && bytes[i + 1] == b'/' {
                i += 2;
            }
            if i >= bytes.len() || bytes[i] != b'"' {
                return false;
            }
            let start = i;
            i += 1;
            let mut closed = false;
            while i < bytes.len() {
                let byte = bytes[i];
                if byte == b'"' {
                    closed = true;
                    break;
                }
                // etagc = %x21 / %x23-7E / obs-text %x80-FF (RFC 9110 §8.8.3).
                if !(byte == 0x21 || (0x23..=0x7E).contains(&byte) || byte >= 0x80) {
                    return false;
                }
                i += 1;
            }
            if !closed {
                return false;
            }
            i += 1;
            tags.push(&header[start..i]);
        }
        while i < bytes.len() && matches!(bytes[i], b' ' | b'\t') {
            i += 1;
        }
        if i < bytes.len() {
            if bytes[i] == b',' {
                i += 1;
            } else {
                return false;
            }
        }
    }
    if star {
        // RFC 9110 §13.1.2: `If-None-Match` is EITHER a standalone `*` OR a
        // comma-separated list of entity-tags, never mixed. The standalone
        // case returned above, so any unquoted `*` here (mixed with tags,
        // repeated, or surrounded by empty list elements) matches nothing.
        let _ = star_count;
        return false;
    }
    tags.contains(&current_opaque)
}

fn unix_seconds(time: std::time::SystemTime) -> Option<u64> {
    time.duration_since(std::time::UNIX_EPOCH)
        .ok()
        .map(|dur| dur.as_secs())
}

enum ParsedRange {
    Ignore,
    Unsatisfiable,
    Satisfiable { start: u64, end: u64 },
}

fn all_ascii_digits(value: &str) -> bool {
    !value.is_empty() && value.bytes().all(|byte| byte.is_ascii_digit())
}

/// Parses an all-digit decimal with saturating `u128` arithmetic, so huge
/// (but syntactically valid) offsets/suffixes clamp instead of overflowing.
fn parse_decimal_saturating_u128(value: &str) -> u128 {
    let mut out: u128 = 0;
    for byte in value.bytes() {
        let digit = u128::from(byte - b'0');
        out = out.saturating_mul(10).saturating_add(digit);
    }
    out
}

fn parse_single_range(header: &str, total: u64) -> ParsedRange {
    // ASCII OWS only (see `if_range_matches`): header values are
    // preserved Latin-1 strings, never Unicode-trimmed.
    let trimmed = header.trim_matches(|c| c == ' ' || c == '\t');
    let Some(spec) = trimmed.strip_prefix("bytes=") else {
        return ParsedRange::Ignore;
    };
    if spec.contains(',') {
        return ParsedRange::Ignore;
    }
    let Some((start_raw, end_raw)) = spec.split_once('-') else {
        return ParsedRange::Unsatisfiable;
    };
    let total128 = u128::from(total);
    if start_raw.is_empty() {
        if !all_ascii_digits(end_raw) {
            return ParsedRange::Unsatisfiable;
        }
        let suffix = parse_decimal_saturating_u128(end_raw);
        if suffix == 0 || total == 0 {
            return ParsedRange::Unsatisfiable;
        }
        let start = if suffix >= total128 {
            0
        } else {
            total - (suffix as u64)
        };
        return ParsedRange::Satisfiable {
            start,
            end: total - 1,
        };
    }
    if !all_ascii_digits(start_raw) {
        return ParsedRange::Unsatisfiable;
    }
    let start128 = parse_decimal_saturating_u128(start_raw);
    let end128 = if end_raw.is_empty() {
        if total == 0 {
            return ParsedRange::Unsatisfiable;
        }
        total128 - 1
    } else {
        if !all_ascii_digits(end_raw) {
            return ParsedRange::Unsatisfiable;
        }
        parse_decimal_saturating_u128(end_raw)
    };
    if total == 0 || start128 >= total128 || end128 < start128 {
        return ParsedRange::Unsatisfiable;
    }
    ParsedRange::Satisfiable {
        start: start128 as u64,
        end: end128.min(total128 - 1) as u64,
    }
}

fn if_range_matches(value: &str, etag: &str, _modified: Option<std::time::SystemTime>) -> bool {
    // ASCII OWS-only trimming (RFC 9110 §5.5): values are preserved Latin-1
    // strings, so a Unicode-aware `trim()` would also strip obs-text bytes
    // such as U+0085 (NEL) or U+00A0 (NBSP) and could spuriously turn them
    // into a matching validator.
    let trimmed = value.trim_matches(|c| c == ' ' || c == '\t');
    if trimmed.starts_with('"') {
        // Strong comparison only (RFC 9110 §13.1.5): a strong ETag
        // that exactly equals the current representation's ETag.
        return trimmed == etag;
    }
    // Everything else NEVER matches — in particular HTTP-date
    // validators. Per RFC 9110 §8.8.2.2 an HTTP-date is only a strong
    // validator if the origin can prove the representation did not
    // change more than once within that second; static file serving
    // cannot know whether a file was written twice within the same
    // second (and filesystems may have only second-resolution mtimes),
    // so a date `If-Range` can never guarantee strong uniqueness.
    // The safe RFC 9110 §13.1.5 fallback is a full `200 OK` response.
    // Weak tags (`W/"..."`), empty values, and garbage likewise never
    // match.
    false
}

#[allow(clippy::too_many_arguments)]
fn resolve_static_blocking(
    root: &StaticRoot,
    rel_path: &str,
    index_file: Option<&str>,
    allow_dotfiles: bool,
    is_head: bool,
    if_none_match: &str,
    if_modified_since: &str,
    range_header: &str,
    if_range: Option<&str>,
    response_budget: &Arc<HttpBodyBudget>,
    // Acquired asynchronously by the caller BEFORE `spawn_blocking`; held
    // for the whole blocking resolution so concurrent static I/O stays
    // bounded without occupying a blocking worker while waiting.
    _io_permit: tokio::sync::OwnedSemaphorePermit,
) -> StaticResolveResult {
    let mut opened =
        match root.open_file(rel_path, index_file, allow_dotfiles, MAX_STATIC_FILE_BYTES) {
            Ok(opened) => opened,
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                return static_miss(404, None, "Not Found");
            }
            Err(err) if err.kind() == std::io::ErrorKind::InvalidInput => {
                return static_miss(400, Some("VAEL_HTTP_INVALID_PATH"), "Bad Request");
            }
            Err(err) if err.kind() == std::io::ErrorKind::InvalidData => {
                return static_miss(413, None, "Payload Too Large");
            }
            Err(_) => return static_miss(500, Some("VAEL_HTTP_INTERNAL"), "Internal Server Error"),
        };
    let total = opened.size;
    let served_index = opened.served_index();
    let modified = opened.modified;
    let mime_type = opened.mime_type;
    let max_response_body_bytes = response_budget.limit as u64;
    // Reject oversize files against the response budget before reading a
    // single byte (the open above only consulted metadata).
    if total > max_response_body_bytes {
        return static_miss(413, None, "Payload Too Large");
    }
    let last_modified = modified.and_then(format_http_date);

    if is_head {
        // HEAD: stream-hash the opened file with a fixed scratch buffer;
        // never materialize the full representation.
        let etag = match compute_static_etag(&mut opened.file, total) {
            Ok(etag) => etag,
            Err(_) => return static_miss(500, Some("VAEL_HTTP_INTERNAL"), "Internal Server Error"),
        };
        if !if_none_match.is_empty() {
            if entity_tag_list_matches(if_none_match, &etag) {
                return StaticResolveResult::NotModified {
                    etag,
                    last_modified,
                    served_index,
                };
            }
        } else if !if_modified_since.is_empty()
            && let (Some(ims), Some(file_modified)) = (parse_http_date(if_modified_since), modified)
            && let (Some(ims_secs), Some(file_secs)) =
                (unix_seconds(ims), unix_seconds(file_modified))
            && file_secs <= ims_secs
        {
            return StaticResolveResult::NotModified {
                etag,
                last_modified,
                served_index,
            };
        }
        return StaticResolveResult::File {
            status: 200,
            mime_type,
            size: total,
            body: Vec::new(),
            etag,
            last_modified,
            content_range: None,
            guard: None,
            served_index,
        };
    }

    // GET: reserve the full file length against the response budget BEFORE
    // reading, then take exactly one snapshot of the opened descriptor.
    // The strong ETag is computed over those exact bytes and every terminal
    // outcome (304/416/200/206) is served from the same snapshot.
    let total_usize = match usize::try_from(total) {
        Ok(len) => len,
        Err(_) => return static_miss(500, Some("VAEL_HTTP_INTERNAL"), "Internal Server Error"),
    };
    let mut guard = match response_budget.try_acquire(total_usize) {
        Some(guard) => Some(guard),
        None if total_usize == 0 => None,
        None => return static_miss(503, Some("VAEL_HTTP_BUDGET"), "Service Unavailable"),
    };
    let mut snapshot = Vec::new();
    if total_usize > 0 {
        if snapshot.try_reserve_exact(total_usize).is_err() {
            return static_miss(500, Some("VAEL_HTTP_INTERNAL"), "Internal Server Error");
        }
        if opened.file.seek(SeekFrom::Start(0)).is_err() {
            return static_miss(500, Some("VAEL_HTTP_INTERNAL"), "Internal Server Error");
        }
        if (&mut opened.file)
            .take(total)
            .read_to_end(&mut snapshot)
            .is_err()
            || snapshot.len() as u64 != total
        {
            return static_miss(500, Some("VAEL_HTTP_INTERNAL"), "Internal Server Error");
        }
    }
    let etag = sha256_etag(&snapshot);

    if !if_none_match.is_empty() {
        if entity_tag_list_matches(if_none_match, &etag) {
            drop(snapshot);
            drop(guard.take());
            return StaticResolveResult::NotModified {
                etag,
                last_modified,
                served_index,
            };
        }
    } else if !if_modified_since.is_empty()
        && let (Some(ims), Some(file_modified)) = (parse_http_date(if_modified_since), modified)
        && let (Some(ims_secs), Some(file_secs)) = (unix_seconds(ims), unix_seconds(file_modified))
        && file_secs <= ims_secs
    {
        drop(snapshot);
        drop(guard.take());
        return StaticResolveResult::NotModified {
            etag,
            last_modified,
            served_index,
        };
    }

    // Evaluate If-Range BEFORE Range: a stale validator makes the Range
    // header irrelevant (even when unsatisfiable) and yields a full 200.
    let mut start = 0_u64;
    let mut end = total.saturating_sub(1);
    let mut want_range = false;
    if !range_header.is_empty() {
        // `None` = header absent (range proceeds); `Some("")` =
        // present-but-empty/whitespace (invalid validator -> full 200).
        let if_range_ok = if_range.is_none_or(|value| if_range_matches(value, &etag, modified));
        if if_range_ok {
            match parse_single_range(range_header, total) {
                ParsedRange::Ignore => {}
                ParsedRange::Unsatisfiable => {
                    drop(snapshot);
                    drop(guard.take());
                    return StaticResolveResult::RangeNotSatisfiable {
                        total_size: total,
                        etag,
                        last_modified,
                        served_index,
                    };
                }
                ParsedRange::Satisfiable {
                    start: range_start,
                    end: range_end,
                } => {
                    start = range_start;
                    end = range_end;
                    want_range = true;
                }
            }
        }
    }

    let (body, response_size) = if want_range {
        let read_len = (end - start + 1) as usize;
        let mut sliced = snapshot;
        if start > 0 {
            sliced.drain(..start as usize);
        }
        sliced.truncate(read_len);
        sliced.shrink_to_fit();
        if let Some(reservation) = guard.as_mut() {
            reservation.shrink_to(sliced.len());
        }
        (sliced, read_len as u64)
    } else {
        (snapshot, total)
    };

    StaticResolveResult::File {
        status: if want_range { 206 } else { 200 },
        mime_type,
        size: response_size,
        body,
        etag,
        last_modified,
        content_range: want_range.then(|| format!("bytes {start}-{end}/{total}")),
        guard,
        served_index,
    }
}

struct StaticResolveOutcome {
    result: StaticResolveResult,
}

impl<'a> ToV8<'a> for StaticResolveOutcome {
    type Error = JsErrorBox;

    fn to_v8<'i>(
        self,
        scope: &mut v8::PinScope<'a, 'i>,
    ) -> Result<v8::Local<'a, v8::Value>, Self::Error> {
        let obj = response_obj(scope);
        match self.result {
            StaticResolveResult::File {
                status,
                mime_type,
                size,
                body,
                etag,
                last_modified,
                content_range,
                guard,
                served_index: _,
            } => {
                let Some(v8_bytes) = bytes_to_v8(scope, body) else {
                    set_bool(scope, obj, "ok", false);
                    set_string(scope, obj, "name", "Error");
                    set_string(scope, obj, "code", "VAEL_HTTP_INTERNAL");
                    set_string(scope, obj, "message", "failed to allocate buffer");
                    return Ok(obj.into());
                };
                set_bool(scope, obj, "ok", true);
                set_number(scope, obj, "status", f64::from(status));
                set_string(scope, obj, "mimeType", mime_type);
                set_number(scope, obj, "size", size as f64);
                set_string(scope, obj, "etag", &etag);
                if let Some(last_modified) = &last_modified {
                    set_string(scope, obj, "lastModified", last_modified);
                }
                if let Some(content_range) = &content_range {
                    set_string(scope, obj, "contentRange", content_range);
                }
                set(scope, obj, "body", v8_bytes);
                drop(guard);
            }
            StaticResolveResult::NotModified {
                etag,
                last_modified,
                served_index: _,
            } => {
                set_bool(scope, obj, "ok", true);
                set_number(scope, obj, "status", 304.0);
                set_string(scope, obj, "etag", &etag);
                if let Some(last_modified) = &last_modified {
                    set_string(scope, obj, "lastModified", last_modified);
                }
            }
            StaticResolveResult::RangeNotSatisfiable {
                total_size,
                etag,
                last_modified,
                served_index: _,
            } => {
                set_bool(scope, obj, "ok", true);
                set_number(scope, obj, "status", 416.0);
                set_string(scope, obj, "contentRange", &format!("bytes */{total_size}"));
                set_string(scope, obj, "etag", &etag);
                if let Some(last_modified) = &last_modified {
                    set_string(scope, obj, "lastModified", last_modified);
                }
            }
            StaticResolveResult::Miss {
                status,
                code,
                message,
            } => {
                set_bool(scope, obj, "ok", false);
                set_number(scope, obj, "status", f64::from(status));
                if let Some(code) = code {
                    set_string(scope, obj, "code", code);
                }
                set_string(scope, obj, "message", message);
            }
        }
        Ok(obj.into())
    }
}

#[op2]
#[allow(clippy::too_many_arguments)]
async fn op_vael_http_static_resolve(
    state: Rc<RefCell<OpState>>,
    #[smi] root_rid: ResourceId,
    #[string] rel_path: String,
    #[string] index_file: String,
    flags: u32,
    #[string] headers_packed: String,
    #[smi] request_rid: i32,
) -> StaticResolveOutcome {
    let snap = crate::perm_state::NetPermSnapshot::from_state(&state.borrow());
    let has_index = (flags & 1) != 0;
    let allow_dotfiles = (flags & 2) != 0;
    let is_head = (flags & 4) != 0;
    let mut header_parts = headers_packed.splitn(5, '\0');
    let if_none_match = header_parts.next().unwrap_or("").to_owned();
    let if_modified_since = header_parts.next().unwrap_or("").to_owned();
    let range_header = header_parts.next().unwrap_or("").to_owned();
    let if_range_value = header_parts.next().unwrap_or("").to_owned();
    // Fifth segment distinguishes absent `If-Range` (`None`, range
    // proceeds) from present-but-empty (`Some("")`, full 200).
    let if_range_present = header_parts.next() == Some("1");
    let if_range = if_range_present.then_some(if_range_value);
    let (root, root_path, response_budget, driver) = {
        let borrowed = state.borrow();
        let (root, root_path) = match borrowed.resource_table.get::<StaticRootResource>(root_rid) {
            Ok(resource) => (Arc::clone(&resource.root), resource.root_path.clone()),
            Err(_) => {
                return StaticResolveOutcome {
                    result: static_miss(500, Some("VAEL_HTTP_CLOSED"), "Internal Server Error"),
                };
            }
        };
        let response_budget = if request_rid >= 0 {
            match borrowed
                .resource_table
                .get::<IncomingRequestResource>(request_rid as u32)
            {
                Ok(request) => Arc::clone(&request.response_budget),
                Err(_) => borrowed
                    .try_borrow::<HttpState>()
                    .map(|http_state| Arc::clone(&http_state.response_budget))
                    .unwrap_or_else(|| HttpBodyBudget::new(DEFAULT_RESPONSE_BUDGET_BYTES)),
            }
        } else {
            borrowed
                .try_borrow::<HttpState>()
                .map(|http_state| Arc::clone(&http_state.response_budget))
                .unwrap_or_else(|| HttpBodyBudget::new(DEFAULT_RESPONSE_BUDGET_BYTES))
        };
        let driver = borrowed
            .try_borrow::<HttpState>()
            .and_then(|http_state| http_state.driver.clone());
        (root, root_path, response_budget, driver)
    };
    let Some(driver) = driver else {
        return StaticResolveOutcome {
            result: static_miss(500, Some("VAEL_HTTP_NO_EXECUTOR"), "Internal Server Error"),
        };
    };

    // Per-file `fs:read` mediation: the candidate under the anchored
    // root (plus the index file for directory requests) must pass
    // before the confined static opener sees it. The index candidate
    // is checked whenever the opener could serve it: empty rel_path
    // (`GET /`), trailing-slash directory requests, AND any request
    // whose candidate is an existing directory with no trailing
    // slash (`GET /sub`) — the confined opener serves `indexFile`
    // for all of those (H3). Re-run right after the blocking I/O
    // below so a `revokeSync` landing during the await still wins.
    let static_candidate = {
        let mut candidate = root_path.clone();
        for segment in rel_path.split('/') {
            if !segment.is_empty() && segment != "." {
                candidate.push(segment);
            }
        }
        candidate
    };
    let rel_path_check = rel_path.clone();
    let index_file_check = index_file.clone();
    let check_static_candidates = |snap: &crate::perm_state::NetPermSnapshot| -> bool {
        if snap.fast_path {
            return true;
        }
        let candidate_is_dir =
            std::fs::symlink_metadata(&static_candidate).is_ok_and(|meta| meta.is_dir());
        let mut candidates = vec![static_candidate.clone()];
        if has_index
            && (rel_path_check.is_empty() || rel_path_check.ends_with('/') || candidate_is_dir)
        {
            candidates.push(static_candidate.join(&index_file_check));
        }
        candidates.iter().all(|path| {
            crate::perm_state::check_fs_host_checked(
                &snap.engine,
                snap.cwd_path(),
                vaeljs_module_policy::permissions::FsVerb::Read,
                &path.to_string_lossy(),
                false,
                "vael:http",
                "static",
            )
            .is_ok()
        })
    };
    // Exact-path check used after the blocking open: authorizes the
    // one path `StaticRoot::open_file` actually opened (reported via
    // `served_index`), never a fresh filesystem probe. Re-probing
    // `candidate_is_dir` after `spawn_blocking` would lose a
    // directory-swap race (candidate a file before the open, a
    // directory during it — the index bytes would sail through with
    // only the candidate path authorized).
    let check_static_exact =
        |snap: &crate::perm_state::NetPermSnapshot, served_index: bool| -> bool {
            if snap.fast_path {
                return true;
            }
            let path = if served_index {
                static_candidate.join(&index_file_check)
            } else {
                static_candidate.clone()
            };
            crate::perm_state::check_fs_host_checked(
                &snap.engine,
                snap.cwd_path(),
                vaeljs_module_policy::permissions::FsVerb::Read,
                &path.to_string_lossy(),
                false,
                "vael:http",
                "static",
            )
            .is_ok()
        };
    if !check_static_candidates(&snap) {
        return StaticResolveOutcome {
            result: static_miss(403, Some("VAEL_PERMISSION_DENIED"), "Permission Denied"),
        };
    }

    let index_owned = if has_index { Some(index_file) } else { None };
    // Acquire the static-I/O permit asynchronously BEFORE `spawn_blocking`
    // so waiting never occupies a shared blocking worker; the owned permit
    // moves into the closure and releases when static I/O completes.
    let io_permit = match static_io_semaphore().acquire_owned().await {
        Ok(permit) => permit,
        Err(_) => {
            return StaticResolveOutcome {
                result: static_miss(500, Some("VAEL_HTTP_INTERNAL"), "Internal Server Error"),
            };
        }
    };
    let join = driver.spawn_blocking(move || {
        resolve_static_blocking(
            &root,
            &rel_path,
            index_owned.as_deref(),
            allow_dotfiles,
            is_head,
            &if_none_match,
            &if_modified_since,
            &range_header,
            if_range.as_deref(),
            &response_budget,
            io_permit,
        )
    });
    let mut result = match join.await {
        Ok(result) => result,
        Err(_) => static_miss(500, Some("VAEL_HTTP_INTERNAL"), "Internal Server Error"),
    };
    // Post-blocking re-check (H3 race): bytes already read from disk
    // are only handed to JS if the live engine still grants the
    // exact path the blocking open actually opened (`served_index`
    // from `OpenedStaticFile`), after the await.
    let served_index = match &result {
        StaticResolveResult::File { served_index, .. }
        | StaticResolveResult::NotModified { served_index, .. }
        | StaticResolveResult::RangeNotSatisfiable { served_index, .. } => Some(*served_index),
        StaticResolveResult::Miss { .. } => None,
    };
    if let Some(served_index) = served_index
        && !check_static_exact(&snap, served_index)
    {
        return StaticResolveOutcome {
            result: static_miss(403, Some("VAEL_PERMISSION_DENIED"), "Permission Denied"),
        };
    }
    if request_rid >= 0
        && let StaticResolveResult::File {
            guard: guard @ Some(_),
            ..
        } = &mut result
    {
        let borrowed = state.borrow();
        if let Ok(request) = borrowed
            .resource_table
            .get::<IncomingRequestResource>(request_rid as u32)
            && let Some(guard) = guard.take()
        {
            *request.preset_response_guard.borrow_mut() = Some(guard);
        }
    }
    StaticResolveOutcome { result }
}

#[op2]
fn op_vael_http_parse_cookies<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    header: v8::Local<'s, v8::Value>,
) -> v8::Local<'s, v8::Value> {
    let raw = match copy_strict_string(scope, header, "cookie header must be a string") {
        Ok(s) => s,
        Err((name, msg)) => return failure(scope, name, None, msg),
    };
    match parse_cookies(&raw) {
        Ok(pairs) => {
            let obj = response_obj(scope);
            set_bool(scope, obj, "ok", true);
            let arr = pairs_to_v8_array(scope, &pairs);
            set(scope, obj, "cookies", arr.into());
            obj.into()
        }
        Err(err) => core_failure(scope, &err),
    }
}

#[op2]
#[allow(clippy::too_many_arguments)]
fn op_vael_http_format_set_cookie<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    name: v8::Local<'s, v8::Value>,
    value: v8::Local<'s, v8::Value>,
    path: v8::Local<'s, v8::Value>,
    domain: v8::Local<'s, v8::Value>,
    max_age: v8::Local<'s, v8::Value>,
    http_only: v8::Local<'s, v8::Value>,
    secure: v8::Local<'s, v8::Value>,
    same_site: v8::Local<'s, v8::Value>,
) -> v8::Local<'s, v8::Value> {
    let cookie_name = match copy_strict_string(scope, name, "cookie.name must be a string") {
        Ok(s) => s,
        Err((err_name, msg)) => return failure(scope, err_name, None, msg),
    };
    let cookie_value = match copy_strict_string(scope, value, "cookie.value must be a string") {
        Ok(s) => s,
        Err((err_name, msg)) => return failure(scope, err_name, None, msg),
    };

    let mut cookie = SetCookie::new(cookie_name, cookie_value);

    if !path.is_undefined() {
        match copy_strict_string(scope, path, "cookie.path must be a string") {
            Ok(s) => cookie = cookie.path(s),
            Err((err_name, msg)) => return failure(scope, err_name, None, msg),
        }
    }
    if !domain.is_undefined() {
        match copy_strict_string(scope, domain, "cookie.domain must be a string") {
            Ok(s) => cookie = cookie.domain(s),
            Err((err_name, msg)) => return failure(scope, err_name, None, msg),
        }
    }
    if !max_age.is_undefined() {
        let Ok(num) = v8::Local::<v8::Number>::try_from(max_age) else {
            return failure(scope, "TypeError", None, "cookie.maxAge must be an integer");
        };
        let n = num.value();
        if !n.is_finite() || n.fract() != 0.0 || n < (i64::MIN as f64) || n > (i64::MAX as f64) {
            return failure(
                scope,
                "RangeError",
                None,
                "cookie.maxAge must be a finite integer",
            );
        }
        cookie = cookie.max_age(n as i64);
    }
    if !http_only.is_undefined() {
        let Ok(flag) = v8::Local::<v8::Boolean>::try_from(http_only) else {
            return failure(
                scope,
                "TypeError",
                None,
                "cookie.httpOnly must be a boolean",
            );
        };
        cookie = cookie.http_only(flag.is_true());
    }
    if !secure.is_undefined() {
        let Ok(flag) = v8::Local::<v8::Boolean>::try_from(secure) else {
            return failure(scope, "TypeError", None, "cookie.secure must be a boolean");
        };
        cookie = cookie.secure(flag.is_true());
    }
    if !same_site.is_undefined() {
        let s = match copy_strict_string(scope, same_site, "cookie.sameSite must be a string") {
            Ok(s) => s,
            Err((err_name, msg)) => return failure(scope, err_name, None, msg),
        };
        let parsed = if s.eq_ignore_ascii_case("lax") {
            SameSite::Lax
        } else if s.eq_ignore_ascii_case("strict") {
            SameSite::Strict
        } else if s.eq_ignore_ascii_case("none") {
            SameSite::None
        } else {
            return failure(
                scope,
                "TypeError",
                None,
                "cookie.sameSite must be \"Lax\", \"Strict\", or \"None\"",
            );
        };
        cookie = cookie.same_site(parsed);
    }

    match format_set_cookie(&cookie) {
        Ok(formatted) => {
            let obj = response_obj(scope);
            set_bool(scope, obj, "ok", true);
            set_string(scope, obj, "value", &formatted);
            obj.into()
        }
        Err(err) => core_failure(scope, &err),
    }
}

#[op2]
fn op_vael_http_validate_header<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    name: v8::Local<'s, v8::Value>,
    value: v8::Local<'s, v8::Value>,
) -> v8::Local<'s, v8::Value> {
    // Pre-copy byte cap (same `MAX_RESPONSE_HEADER_BYTES` as the final
    // respond op): measure the V8 string lengths BEFORE copying either
    // string into a Rust allocation, so public `HttpResponse` construction
    // rejects an oversized header without materializing it in Rust.
    if let (Ok(name_str), Ok(value_str)) = (
        v8::Local::<v8::String>::try_from(name),
        v8::Local::<v8::String>::try_from(value),
    ) && name_str
        .utf8_length(scope)
        .saturating_add(value_str.utf8_length(scope))
        > MAX_RESPONSE_HEADER_BYTES
    {
        return failure(
            scope,
            "RangeError",
            Some("VAEL_HTTP_LIMIT"),
            "response header bytes exceed limit",
        );
    }
    let header_name = match copy_strict_string(scope, name, "header name must be a string") {
        Ok(s) => s,
        Err((err_name, msg)) => return failure(scope, err_name, None, msg),
    };
    let header_value = match copy_strict_string(scope, value, "header value must be a string") {
        Ok(s) => s,
        Err((err_name, msg)) => return failure(scope, err_name, None, msg),
    };
    if let Err(err) = validate_header_name(&header_name) {
        return core_failure(scope, &err);
    }
    if let Err(err) = validate_header_value(&header_value) {
        return core_failure(scope, &err);
    }
    ok_unit(scope)
}

#[op2]
fn op_vael_http_encode_utf8<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    value: v8::Local<'s, v8::Value>,
) -> v8::Local<'s, v8::Value> {
    let text = match copy_strict_string(scope, value, "body must be a string") {
        Ok(s) => s,
        Err((err_name, msg)) => return failure(scope, err_name, None, msg),
    };
    let Some(bytes) = bytes_to_v8(scope, text.into_bytes()) else {
        return failure(
            scope,
            "Error",
            Some("VAEL_HTTP_INTERNAL"),
            "failed to allocate buffer",
        );
    };
    let obj = response_obj(scope);
    set_bool(scope, obj, "ok", true);
    set(scope, obj, "bytes", bytes);
    obj.into()
}

#[op2]
fn op_vael_http_decode_utf8<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    value: v8::Local<'s, v8::Value>,
) -> v8::Local<'s, v8::Value> {
    match crate::utf8_view::string_from_uint8_utf8(scope, value) {
        Ok(Some(text)) => {
            let obj = response_obj(scope);
            set_bool(scope, obj, "ok", true);
            set(scope, obj, "text", text.into());
            return obj.into();
        }
        Err(()) => {
            return failure(
                scope,
                "Error",
                Some("VAEL_HTTP_INVALID_UTF8"),
                "bytes are not valid UTF-8",
            );
        }
        Ok(None) => {}
    }
    let bytes = match read_uint8_array(scope, value, "bytes must be a Uint8Array") {
        Ok(b) => b,
        Err((err_name, msg)) => return failure(scope, err_name, None, msg),
    };
    let Ok(text) = std::str::from_utf8(&bytes) else {
        return failure(
            scope,
            "Error",
            Some("VAEL_HTTP_INVALID_UTF8"),
            "bytes are not valid UTF-8",
        );
    };
    let obj = response_obj(scope);
    set_bool(scope, obj, "ok", true);
    set_string(scope, obj, "text", text);
    obj.into()
}

#[op2]
fn op_vael_http_parse_query<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    #[string] raw: String,
) -> v8::Local<'s, v8::Value> {
    let trimmed = raw.strip_prefix('?').unwrap_or(&raw);
    let mut pairs = Vec::new();
    if !trimmed.is_empty() {
        for part in trimmed.split('&') {
            if part.is_empty() {
                continue;
            }
            if pairs.len() >= MAX_QUERY_PARAMS {
                return failure(
                    scope,
                    "RangeError",
                    Some("VAEL_HTTP_LIMIT"),
                    "query parameter count exceeds limit",
                );
            }
            let (raw_k, raw_v) = match part.split_once('=') {
                Some((k, v)) => (k, v),
                None => (part, ""),
            };
            pairs.push((decode_form_component(raw_k), decode_form_component(raw_v)));
        }
    }
    let obj = response_obj(scope);
    set_bool(scope, obj, "ok", true);
    let arr = pairs_to_v8_array(scope, &pairs);
    set(scope, obj, "params", arr.into());
    obj.into()
}

fn decode_form_component(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                if let (Some(hi), Some(lo)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2])) {
                    out.push((hi << 4) | lo);
                    i += 3;
                } else {
                    out.push(b'%');
                    i += 1;
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

const fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Live HTTP/1.1 Server Ops (hyper 1 + tokio::net::TcpListener)
// ---------------------------------------------------------------------------

#[op2]
fn op_vael_http_listen<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    state: &mut OpState,
    host: v8::Local<'s, v8::Value>,
    port: v8::Local<'s, v8::Value>,
    max_body_bytes: v8::Local<'s, v8::Value>,
    max_aggregate_body_bytes: v8::Local<'s, v8::Value>,
    write_timeout_ms: v8::Local<'s, v8::Value>,
    http2: v8::Local<'s, v8::Value>,
) -> v8::Local<'s, v8::Value> {
    let host = match copy_strict_string(scope, host, "options.host must be a string") {
        Ok(h) => h,
        Err((name, msg)) => return failure(scope, name, None, msg),
    };
    if host.is_empty() || host.bytes().any(|b| b < 0x20 || b == 0x7F) {
        return failure(scope, "TypeError", None, "options.host is invalid");
    }

    let Ok(port_num) = v8::Local::<v8::Number>::try_from(port) else {
        return failure(scope, "TypeError", None, "options.port must be an integer");
    };
    let port_val = port_num.value();
    if !port_val.is_finite() || port_val.fract() != 0.0 || !(0.0..=65535.0).contains(&port_val) {
        return failure(
            scope,
            "RangeError",
            None,
            "options.port must be an integer between 0 and 65535",
        );
    }
    let port_u16 = port_val as u16;

    let Ok(max_body_num) = v8::Local::<v8::Number>::try_from(max_body_bytes) else {
        return failure(
            scope,
            "TypeError",
            None,
            "options.maxBodyBytes must be a positive integer",
        );
    };
    let max_body_val = max_body_num.value();
    if !max_body_val.is_finite()
        || max_body_val.fract() != 0.0
        || max_body_val < 1.0
        || max_body_val > (MAX_ALLOWED_BODY_BYTES as f64)
    {
        return failure(
            scope,
            "RangeError",
            None,
            "options.maxBodyBytes is out of range",
        );
    }
    let max_body = max_body_val as usize;

    let Ok(aggregate_num) = v8::Local::<v8::Number>::try_from(max_aggregate_body_bytes) else {
        return failure(
            scope,
            "TypeError",
            None,
            "options.maxAggregateBodyBytes must be a positive integer",
        );
    };
    let aggregate_val = aggregate_num.value();
    if !aggregate_val.is_finite()
        || aggregate_val.fract() != 0.0
        || aggregate_val < 1.0
        || aggregate_val > (MAX_AGGREGATE_BODY_BYTES as f64)
    {
        return failure(
            scope,
            "RangeError",
            None,
            "options.maxAggregateBodyBytes is out of range",
        );
    }
    let aggregate_body = aggregate_val as usize;

    let Ok(write_num) = v8::Local::<v8::Number>::try_from(write_timeout_ms) else {
        return failure(
            scope,
            "TypeError",
            None,
            "options.writeTimeoutMs must be a positive integer",
        );
    };
    let write_val = write_num.value();
    if !write_val.is_finite()
        || write_val.fract() != 0.0
        || !(1.0..=(MAX_WRITE_TIMEOUT_MS as f64)).contains(&write_val)
    {
        return failure(
            scope,
            "RangeError",
            None,
            "options.writeTimeoutMs must be an integer between 1 and 600000",
        );
    }
    let write_timeout = Duration::from_millis(write_val as u64);

    let Ok(http2_bool) = v8::Local::<v8::Boolean>::try_from(http2) else {
        return failure(scope, "TypeError", None, "options.http2 must be a boolean");
    };
    let enable_http2 = http2_bool.value();

    let (driver_opt, counts, header_read_timeout, body_read_timeout) = {
        let Some(http_state) = state.try_borrow::<HttpState>() else {
            return failure(
                scope,
                "Error",
                Some("VAEL_HTTP_INTERNAL"),
                "HTTP state unavailable",
            );
        };
        (
            http_state.driver.clone(),
            Arc::clone(&http_state.counts),
            http_state.header_read_timeout,
            http_state.body_read_timeout,
        )
    };

    let Some(driver) = driver_opt else {
        return failure(
            scope,
            "Error",
            Some("VAEL_HTTP_NO_EXECUTOR"),
            "Tokio runtime driver is unavailable",
        );
    };

    let prev = counts.servers.fetch_add(1, Ordering::Relaxed);
    if prev >= MAX_SERVERS {
        counts.servers.fetch_sub(1, Ordering::Relaxed);
        return failure(
            scope,
            "RangeError",
            Some("VAEL_HTTP_LIMIT"),
            "maximum number of live HTTP servers exceeded",
        );
    }

    // Permission: `net:listen` on the bind endpoint before binding.
    // M1: hostname binds are DNS-checked, resolved ONCE, checked on
    // every resolved IP, and the first vetted addr is bound directly.
    let snap = crate::perm_state::NetPermSnapshot::from_state(state);
    let mut vetted_bind_addr: Option<std::net::SocketAddr> = None;
    if !snap.fast_path {
        let literal_ip = host.parse::<std::net::IpAddr>().ok();
        macro_rules! deny_return {
            ($denied:expr) => {{
                counts.servers.fetch_sub(1, Ordering::Relaxed);
                return failure(
                    scope,
                    "PermissionDenied",
                    Some("VAEL_PERMISSION_DENIED"),
                    &format!("Permission denied: {}", $denied.verb.name()),
                );
            }};
        }
        if let Err(denied) = crate::perm_state::check_net_listen(
            &snap.engine,
            vaeljs_module_policy::permissions::Transport::Tcp,
            Some(&host),
            Some(port_u16),
            literal_ip,
            "vael:http",
            "listen",
        ) {
            deny_return!(&denied);
        }
        if literal_ip.is_none() {
            if let Err(denied) =
                crate::perm_state::check_net_dns(&snap.engine, &host, None, "vael:http", "listen")
            {
                deny_return!(&denied);
            }
            use std::net::ToSocketAddrs as _;
            let resolved: Vec<std::net::SocketAddr> =
                match (host.as_str(), port_u16).to_socket_addrs() {
                    Ok(addrs) => addrs.collect(),
                    Err(err) => {
                        counts.servers.fetch_sub(1, Ordering::Relaxed);
                        return failure(
                            scope,
                            "Error",
                            Some("VAEL_HTTP_BIND"),
                            &format!("failed to bind listener: {err}"),
                        );
                    }
                };
            if resolved.is_empty() {
                counts.servers.fetch_sub(1, Ordering::Relaxed);
                return failure(
                    scope,
                    "Error",
                    Some("VAEL_HTTP_BIND"),
                    "failed to bind listener: no addresses resolved",
                );
            }
            for addr in &resolved {
                if let Err(denied) = crate::perm_state::check_net_listen(
                    &snap.engine,
                    vaeljs_module_policy::permissions::Transport::Tcp,
                    Some(&host),
                    Some(addr.port()),
                    Some(addr.ip()),
                    "vael:http",
                    "listen",
                ) {
                    deny_return!(&denied);
                }
            }
            vetted_bind_addr = resolved.first().copied();
        }
    }

    let std_listener = match match vetted_bind_addr {
        Some(addr) => std::net::TcpListener::bind(addr),
        None => std::net::TcpListener::bind((host.as_str(), port_u16)),
    } {
        Ok(l) => l,
        Err(err) => {
            counts.servers.fetch_sub(1, Ordering::Relaxed);
            return failure(
                scope,
                "Error",
                Some("VAEL_HTTP_BIND"),
                &format!("failed to bind listener: {err}"),
            );
        }
    };
    if let Err(err) = std_listener.set_nonblocking(true) {
        counts.servers.fetch_sub(1, Ordering::Relaxed);
        return failure(
            scope,
            "Error",
            Some("VAEL_HTTP_BIND"),
            &format!("failed to configure non-blocking listener: {err}"),
        );
    }

    let (listener, local_addr) = {
        let _guard = driver.enter();
        let listener = match TcpListener::from_std(std_listener) {
            Ok(l) => l,
            Err(err) => {
                counts.servers.fetch_sub(1, Ordering::Relaxed);
                return failure(
                    scope,
                    "Error",
                    Some("VAEL_HTTP_BIND"),
                    &format!("failed to register listener with Tokio: {err}"),
                );
            }
        };
        let local_addr = match listener.local_addr() {
            Ok(addr) => addr,
            Err(err) => {
                counts.servers.fetch_sub(1, Ordering::Relaxed);
                return failure(
                    scope,
                    "Error",
                    Some("VAEL_HTTP_BIND"),
                    &format!("failed to query listener address: {err}"),
                );
            }
        };
        (listener, local_addr)
    };

    if port_u16 == 0
        && !snap.fast_path
        && let Err(denied) = crate::perm_state::check_net_listen_assigned_denied_for_host(
            &snap.engine,
            snap.cwd_path(),
            &local_addr.ip().to_string(),
            local_addr.port(),
            "vael:http",
            "listen",
            vaeljs_module_policy::permissions::Transport::Tcp,
            Some(&host),
        )
    {
        counts.servers.fetch_sub(1, Ordering::Relaxed);
        return failure(
            scope,
            "PermissionDenied",
            Some("VAEL_PERMISSION_DENIED"),
            &format!("Permission denied: {}", denied.verb.name()),
        );
    }

    let (req_tx, req_rx) = mpsc::channel::<IncomingRequest>(REQUEST_CHANNEL_CAPACITY);
    let (shutdown_tx, shutdown_rx) = watch::channel(false);
    let conn_semaphore = Arc::new(Semaphore::new(MAX_CONCURRENT_CONNECTIONS));
    let active_conns = Arc::new(AtomicUsize::new(0));
    let conns_drained = Arc::new(Notify::new());

    let accept_driver = driver.clone();
    let accept_shutdown = shutdown_rx.clone();
    let accept_active_conns = Arc::clone(&active_conns);
    let accept_conns_drained = Arc::clone(&conns_drained);
    let request_budget = HttpBodyBudget::new(aggregate_body);
    let response_budget = HttpBodyBudget::new(DEFAULT_RESPONSE_BUDGET_BYTES);
    let drain_deadline: Arc<StdMutex<Option<tokio::time::Instant>>> = Arc::new(StdMutex::new(None));
    let accept_task = driver.spawn(run_accept_loop(
        listener,
        req_tx,
        accept_shutdown,
        accept_driver,
        max_body,
        header_read_timeout,
        body_read_timeout,
        write_timeout,
        request_budget,
        conn_semaphore,
        accept_active_conns,
        accept_conns_drained,
        Arc::clone(&drain_deadline),
        snap,
        enable_http2,
        Arc::clone(&response_budget),
    ));

    let inner = Arc::new(ServerInner {
        rx: AsyncMutex::new(req_rx),
        shutdown_tx,
        shutdown_rx,
        accept_task: StdMutex::new(Some(accept_task)),
        active_conns,
        conns_drained,
        counts,
        response_budget,
        drain_deadline,
    });

    let server_rid = state.resource_table.add(HttpServerResource { inner });

    let bound_host = local_addr.ip().to_string();
    let bound_port = local_addr.port();
    let addr_str = local_addr.to_string();
    let url_str = format!("http://{local_addr}");

    let obj = response_obj(scope);
    set_bool(scope, obj, "ok", true);
    set_number(scope, obj, "serverRid", f64::from(server_rid));
    set_string(scope, obj, "host", &bound_host);
    set_number(scope, obj, "port", f64::from(bound_port));
    set_string(scope, obj, "addr", &addr_str);
    set_string(scope, obj, "url", &url_str);
    obj.into()
}

#[allow(clippy::too_many_arguments)]
async fn run_accept_loop(
    listener: TcpListener,
    req_tx: mpsc::Sender<IncomingRequest>,
    mut shutdown_rx: watch::Receiver<bool>,
    driver: tokio::runtime::Handle,
    max_body_bytes: usize,
    header_read_timeout: Duration,
    body_read_timeout: Duration,
    write_timeout: Duration,
    request_budget: Arc<HttpBodyBudget>,
    conn_semaphore: Arc<Semaphore>,
    active_conns: Arc<AtomicUsize>,
    conns_drained: Arc<Notify>,
    drain_deadline: Arc<StdMutex<Option<tokio::time::Instant>>>,
    perm: crate::perm_state::NetPermSnapshot,
    http2: bool,
    response_budget: Arc<HttpBodyBudget>,
) {
    let local_addr = listener.local_addr().ok();
    loop {
        if *shutdown_rx.borrow() {
            break;
        }
        let permit = tokio::select! {
            biased;
            res = shutdown_rx.changed() => {
                if res.is_err() || *shutdown_rx.borrow() {
                    break;
                }
                continue;
            }
            res = Arc::clone(&conn_semaphore).acquire_owned() => match res {
                Ok(permit) => permit,
                Err(_) => break,
            },
        };

        let accepted = tokio::select! {
            biased;
            res = shutdown_rx.changed() => {
                if res.is_err() || *shutdown_rx.borrow() {
                    break;
                }
                continue;
            }
            res = listener.accept() => res,
        };

        let (stream, remote_addr) = match accepted {
            Ok(pair) => pair,
            Err(_) => {
                drop(permit);
                if *shutdown_rx.borrow() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
                continue;
            }
        };

        // Admission (`net:accept`) before the connection is served:
        // denied peers are closed here and never reach a handler.
        if !perm.fast_path {
            let admitted = match local_addr {
                Some(local) => crate::perm_state::check_net_accept(
                    &perm.engine,
                    vaeljs_module_policy::permissions::Transport::Tcp,
                    Some(&local.ip().to_string()),
                    local.port(),
                    remote_addr.ip(),
                    remote_addr.port(),
                    "vael:http",
                    "accept",
                )
                .is_ok(),
                None => false,
            };
            if !admitted {
                drop(stream);
                drop(permit);
                continue;
            }
        }

        let conn_guard =
            ActiveConnGuard::new(Arc::clone(&active_conns), Arc::clone(&conns_drained));
        let conn_tx = req_tx.clone();
        let conn_shutdown = shutdown_rx.clone();
        let conn_budget = Arc::clone(&request_budget);
        let conn_drain_deadline = Arc::clone(&drain_deadline);
        let conn_response_budget = Arc::clone(&response_budget);
        driver.spawn(async move {
            let _conn_guard = conn_guard;
            let _permit = permit;
            serve_connection(
                stream,
                remote_addr,
                conn_tx,
                conn_shutdown,
                max_body_bytes,
                header_read_timeout,
                body_read_timeout,
                write_timeout,
                conn_budget,
                conn_drain_deadline,
                http2,
                conn_response_budget,
            )
            .await;
        });
    }
    drop(listener);
}

/// Duplicate a connected socket via safe owned-handle APIs, for the
/// disconnect peek watcher. `None` on platforms without a safe
/// handle-duplication path (the drop-guard signal still applies).
fn clone_tcp_stream(stream: &tokio::net::TcpStream) -> Option<tokio::net::TcpStream> {
    #[cfg(unix)]
    {
        use std::os::fd::AsFd as _;
        let owned = stream.as_fd().try_clone_to_owned().ok()?;
        let std_stream = std::net::TcpStream::from(owned);
        tokio::net::TcpStream::from_std(std_stream).ok()
    }
    #[cfg(windows)]
    {
        use std::os::windows::io::AsSocket as _;
        let owned = stream.as_socket().try_clone_to_owned().ok()?;
        let std_stream = std::net::TcpStream::from(owned);
        tokio::net::TcpStream::from_std(std_stream).ok()
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = stream;
        None
    }
}

#[allow(clippy::too_many_arguments)]
async fn serve_connection(
    stream: tokio::net::TcpStream,
    remote_addr: SocketAddr,
    req_tx: mpsc::Sender<IncomingRequest>,
    mut shutdown_rx: watch::Receiver<bool>,
    max_body_bytes: usize,
    header_read_timeout: Duration,
    body_read_timeout: Duration,
    write_timeout: Duration,
    request_budget: Arc<HttpBodyBudget>,
    drain_deadline: Arc<StdMutex<Option<tokio::time::Instant>>>,
    http2: bool,
    server_response_budget: Arc<HttpBodyBudget>,
) {
    let _ = stream.set_nodelay(true);
    // Client-disconnect watcher: Hyper does not poll the socket for
    // EOF while the JS handler future is pending on the response
    // oneshot, so a stalled streaming body needs an independent
    // signal. A cloned socket handle awaits hangup readiness (never
    // consumed): EOF/error means the peer went away and broadcasts
    // on the connection-level disconnect state, waking every
    // in-flight request/stream on this connection (HTTP/1.1 serial
    // keep-alive has one; multiplexed HTTP/2 may have many).
    //
    // The connection-level flag is set the moment the peek watcher
    // observes a socket error/RST or full hangup (never a mere
    // read-half FIN — see the watcher below). A hangup that arrives
    // before the next request registers is therefore never lost:
    // `op_vael_http_is_disconnected` and
    // `op_vael_http_wait_disconnect` consult the connection state
    // directly, and registration re-checks the flag under the lock.
    // It is never cleared for the life of the connection — once
    // the peer fully hangs up, every later request on this
    // connection is on a dead peer.
    let connection = ConnectionDisconnect::new();
    let disconnect_watcher = clone_tcp_stream(&stream).map(|peek_stream| {
        let watcher_connection = Arc::clone(&connection);
        tokio::spawn(async move {
            // Safe readiness wait (this module forbids `unsafe`).
            // In Tokio 1.54, `Ready::from_interest(Interest::ERROR)`
            // masks ONLY `Ready::ERROR` — never `Ready::WRITE_CLOSED`
            // — so the branches below differ by OS (mio 1.2.6):
            //
            // * Unix (epoll/kqueue): a TCP RST sets `EPOLLERR` /
            //   `EV_EOF` with `fflags != 0`, both surfacing as
            //   `Ready::ERROR`. Waiting purely on
            //   `ready(Interest::ERROR)` + `is_error()` therefore
            //   catches every RST with zero polling. A read-half FIN
            //   (`shutdown(Shutdown::Write)`) surfaces alone as
            //   `READ_CLOSED`/RDHUP, never `ERROR`, so it can never
            //   false-positive here (and `half_close(true)` below
            //   keeps Hyper's write side open across it). The old
            //   `|| ready.is_write_closed()` arm was unreachable
            //   under the ERROR interest and is removed.
            // * Windows (mio AFD): `POLL_ABORT` (TCP RST) maps to
            //   `WRITE_CLOSED_FLAGS` (`Ready::WRITE_CLOSED`), NOT
            //   `ERROR_FLAGS` (`POLL_CONNECT_FAIL` only). So the
            //   Windows branch races an `Interest::ERROR` wait
            //   (connect-fail) against a bounded 100ms check of
            //   `ready(Interest::WRITABLE)` whose `is_write_closed()`
            //   matches ONLY `POLL_ABORT | POLL_CONNECT_FAIL` —
            //   never `POLL_DISCONNECT` half-close FIN — plus
            //   `take_error()`.
            //
            // Hyper additionally surfaces real disconnects as
            // BrokenPipe/ConnectionReset from `WriteDeadlineIo`
            // writes on every OS; a clean FIN-only full close is
            // indistinguishable from a half-close at the receiver
            // and is detected via the RST Hyper elicits on its
            // next write attempt instead.
            let signal_peer_closed = |conn: &Arc<ConnectionDisconnect>| conn.signal_all();
            #[cfg(windows)]
            {
                loop {
                    match tokio::time::timeout(
                        Duration::from_millis(100),
                        peek_stream.ready(tokio::io::Interest::ERROR),
                    )
                    .await
                    {
                        Ok(Ok(ready)) if ready.is_error() => {
                            signal_peer_closed(&watcher_connection);
                            break;
                        }
                        Ok(Ok(_)) => {
                            if matches!(peek_stream.take_error(), Ok(Some(_))) {
                                signal_peer_closed(&watcher_connection);
                                break;
                            }
                            continue;
                        }
                        Ok(Err(_)) => {
                            signal_peer_closed(&watcher_connection);
                            break;
                        }
                        Err(_) => {
                            match tokio::time::timeout(
                                Duration::from_millis(100),
                                peek_stream.ready(tokio::io::Interest::WRITABLE),
                            )
                            .await
                            {
                                Ok(Ok(ready)) if ready.is_write_closed() => {
                                    signal_peer_closed(&watcher_connection);
                                    break;
                                }
                                Ok(Ok(_)) => {
                                    if matches!(peek_stream.take_error(), Ok(Some(_))) {
                                        signal_peer_closed(&watcher_connection);
                                        break;
                                    }
                                    continue;
                                }
                                Ok(Err(_)) => {
                                    signal_peer_closed(&watcher_connection);
                                    break;
                                }
                                Err(_) => continue,
                            }
                        }
                    }
                }
            }
            #[cfg(not(windows))]
            {
                loop {
                    match peek_stream.ready(tokio::io::Interest::ERROR).await {
                        Ok(ready) if ready.is_error() => {
                            signal_peer_closed(&watcher_connection);
                            break;
                        }
                        Ok(_) => {
                            // Spurious ERROR readiness without the
                            // error bit: wait again (the ERROR
                            // interest pends until a real error, so
                            // this cannot busy-spin).
                            continue;
                        }
                        Err(_) => {
                            signal_peer_closed(&watcher_connection);
                            break;
                        }
                    }
                }
            }
        })
    });
    let service_connection = Arc::clone(&connection);
    // Per-connection share of the server response budget + stall
    // watchdog (see `OutgoingResponseLimiter`): a peer stalling HTTP/2
    // flow control pins at most this share, and only until a full
    // `write_timeout` passes with no write progress, which fires the
    // abort watch below. Both the budget cap (enforced in
    // `build_hyper_response` via `watchdog_enabled`) and the watchdog
    // arm only when HTTP/2 is enabled; HTTP/1.1-only servers keep
    // pre-HTTP/2 behaviour (server-wide budget only, up to its full
    // 64 MiB), and their socket writes are bounded directly by
    // `WriteDeadlineIo`.
    let (stall_abort_tx, mut stall_abort_rx) = watch::channel(false);
    let write_progress = Arc::new(AtomicU64::new(write_progress_now_ms()));
    let limiter = Arc::new(OutgoingResponseLimiter {
        budget: HttpBodyBudget::new(per_connection_response_budget_limit(
            server_response_budget.limit,
        )),
        write_timeout,
        stall_abort_tx,
        connection: Arc::clone(&connection),
        progress: Arc::clone(&write_progress),
        watchdog_enabled: http2,
    });
    let io = TokioIo::new(WriteDeadlineIo::new(
        stream,
        write_timeout,
        Arc::clone(&connection),
        Some(write_progress),
    ));
    let service = service_fn(move |req: hyper::Request<Incoming>| {
        let tx = req_tx.clone();
        let budget = Arc::clone(&request_budget);
        let disconnect = ClientDisconnect::new();
        let conn_connection = Arc::clone(&service_connection);
        let conn_limiter = Arc::clone(&limiter);
        // Register (never overwrite a previous stream's slot): on
        // HTTP/2 multiplexed streams each stream keeps its own
        // handle in the connection registry, and `register` itself
        // re-checks the closed flag under the registry lock, so a
        // hangup racing installation can never be missed. (A
        // read-half FIN alone never sets the flag, so a half-closed
        // client awaiting its response is unaffected.)
        conn_connection.register(&disconnect);
        Box::pin(handle_hyper_request(
            req,
            remote_addr,
            tx,
            max_body_bytes,
            body_read_timeout,
            budget,
            disconnect,
            conn_connection,
            conn_limiter,
        ))
    });

    if http2 {
        // Opt-in cleartext HTTP/2 prior-knowledge (h2c) plus HTTP/1.1
        // auto-detection on the same port. `http2: false` (the
        // default) never reaches here and keeps the HTTP/1-only
        // builder below with zero sniffing / h2c exposure.
        let mut auto_builder = hyper_util::server::conn::auto::Builder::new(TokioExecutor::new());
        auto_builder
            .http1()
            .timer(TokioTimer::new())
            .half_close(true)
            .writev(true)
            .header_read_timeout(header_read_timeout)
            .max_buf_size(DEFAULT_MAX_HEADER_BYTES.max(16 * 1024));
        auto_builder
            .http2()
            .timer(TokioTimer::new())
            .max_concurrent_streams(HTTP2_MAX_CONCURRENT_STREAMS)
            .max_pending_accept_reset_streams(Some(HTTP2_MAX_PENDING_ACCEPT_RESET_STREAMS))
            .max_local_error_reset_streams(Some(HTTP2_MAX_LOCAL_ERROR_RESET_STREAMS))
            .max_header_list_size(
                u32::try_from(DEFAULT_MAX_HEADER_BYTES.max(64 * 1024)).unwrap_or(u32::MAX),
            )
            .max_frame_size(HTTP2_MAX_FRAME_SIZE)
            .initial_stream_window_size(HTTP2_INITIAL_STREAM_WINDOW_SIZE)
            .initial_connection_window_size(HTTP2_INITIAL_CONNECTION_WINDOW_SIZE)
            .max_send_buf_size(HTTP2_MAX_SEND_BUF_SIZE)
            .keep_alive_interval(Some(HTTP2_KEEP_ALIVE_INTERVAL))
            .keep_alive_timeout(HTTP2_KEEP_ALIVE_TIMEOUT);
        // `auto::Connection` is `!Unpin`; box-pin it so the select /
        // timeout / graceful-shutdown polling below works through
        // `Pin<&mut _>`.
        let mut conn = Box::pin(auto_builder.serve_connection(io, service));
        let _res = tokio::select! {
            res = conn.as_mut() => Some(res),
            _ = wait_for_shutdown(&mut shutdown_rx) => {
                conn.as_mut().graceful_shutdown();
                let deadline = drain_deadline
                    .lock()
                    .ok()
                    .and_then(|slot| *slot)
                    .unwrap_or_else(|| tokio::time::Instant::now() + GRACEFUL_SHUTDOWN_TIMEOUT);
                let flush_deadline = deadline + SHUTDOWN_FLUSH_GRACE;
                let _ = tokio::time::timeout_at(flush_deadline, conn.as_mut()).await;
                None
            }
            _ = wait_for_stall(&mut stall_abort_rx) => {
                // A budgeted response stayed held with no write progress
                // for a full `write_timeout` (e.g. peer flow-control window
                // stuck at zero): stop gracefully, then drop the connection
                // so the pinned response bytes — and their budget — are
                // released.
                conn.as_mut().graceful_shutdown();
                let _ = tokio::time::timeout(SHUTDOWN_FLUSH_GRACE, conn.as_mut()).await;
                None
            }
        };
        if let Some(watcher) = disconnect_watcher {
            watcher.abort();
        }
        connection.signal_all();
        return;
    }

    let mut builder = http1::Builder::new();
    builder
        .timer(TokioTimer::new())
        // A read-half FIN (`shutdown(Shutdown::Write)` after a
        // complete request) must not make Hyper close the write
        // side before the (possibly streaming) response is fully
        // written: `half_close(true)` keeps the connection's write
        // half open after read EOF.
        .half_close(true)
        // Vectored writes keep Hyper from flattening `BudgetedBytes` body
        // frames into its own flat buffer, which would drop the budgeting
        // owner (and release its reservation) before the OS socket drains.
        .writev(true)
        .header_read_timeout(header_read_timeout)
        .max_buf_size(DEFAULT_MAX_HEADER_BYTES.max(16 * 1024));

    let mut conn = builder.serve_connection(io, service);

    let res = tokio::select! {
        res = &mut conn => Some(res),
        _ = wait_for_shutdown(&mut shutdown_rx) => {
            Pin::new(&mut conn).graceful_shutdown();
            // Obey the absolute deadline recorded by stop-accept/drain
            // (the caller's configured `shutdownTimeoutMs`), plus a
            // brief flush grace: the JS shutdown deadline aborts
            // in-flight handlers with a `503` AT that deadline, and
            // Hyper needs a moment to write that response out.
            // Dropping the connection exactly at the deadline would
            // reset the socket before the `503` flushes.
            let deadline = drain_deadline
                .lock()
                .ok()
                .and_then(|slot| *slot)
                .unwrap_or_else(|| tokio::time::Instant::now() + GRACEFUL_SHUTDOWN_TIMEOUT);
            let flush_deadline = deadline + SHUTDOWN_FLUSH_GRACE;
            let _ = tokio::time::timeout_at(flush_deadline, &mut conn).await;
            None
        }
        _ = wait_for_stall(&mut stall_abort_rx) => {
            Pin::new(&mut conn).graceful_shutdown();
            let _ = tokio::time::timeout(SHUTDOWN_FLUSH_GRACE, &mut conn).await;
            None
        }
    };

    if let Some(watcher) = disconnect_watcher {
        watcher.abort();
    }
    connection.signal_all();

    if let Some(Err(err)) = res
        && err.is_timeout()
    {
        let parts = conn.into_parts();
        let mut stream = parts.io.into_inner();
        // Bound the raw 408 write by the effective deadline: the earlier
        // of (now + write_timeout) and any recorded drain deadline, so a
        // backpressured client can never outlive `close()`. The drain
        // deadline is published by `close()` possibly AFTER this write
        // starts, so race the write against the shutdown watch too: if
        // shutdown fires mid-write, switch to the newly published drain
        // deadline (still bounded by `write_timeout`) instead of the
        // snapshot taken here.
        let write_deadline = tokio::time::Instant::now() + write_timeout;
        let current_effective = |deadline_slot: &std::sync::Mutex<Option<tokio::time::Instant>>| {
            deadline_slot
                .lock()
                .ok()
                .and_then(|slot| *slot)
                .map_or(write_deadline, |drain| drain.min(write_deadline))
        };
        let mut write_fut = Box::pin(async move {
            let _ = stream
                .write_all(
                    b"HTTP/1.1 408 Request Timeout\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: 15\r\nConnection: close\r\n\r\nRequest Timeout",
                )
                .await;
            let _ = stream.shutdown().await;
        });
        let effective_deadline = current_effective(&drain_deadline);
        tokio::select! {
            biased;
            // Covers both write completion and the effective deadline.
            _ = tokio::time::timeout_at(effective_deadline, &mut write_fut) => {}
            _ = wait_for_shutdown(&mut shutdown_rx) => {
                // `close()` arrived mid-write: re-read the drain deadline
                // it just published and bound the remainder of the write
                // by it (still capped by `write_deadline`).
                let new_effective = current_effective(&drain_deadline);
                let _ = tokio::time::timeout_at(new_effective, &mut write_fut).await;
            }
        }
    }
    connection.signal_all();
}

async fn wait_for_shutdown(shutdown_rx: &mut watch::Receiver<bool>) {
    while !*shutdown_rx.borrow() {
        if shutdown_rx.changed().await.is_err() {
            return;
        }
    }
}

enum BodyReadFail {
    TooLarge,
    Budget,
    Bad,
}

fn append_chunk_budgeted(
    out: &mut Vec<u8>,
    data: &[u8],
    guard: &mut HttpBudgetGuard,
    max_body_bytes: usize,
) -> Result<(), BodyReadFail> {
    let Some(new_len) = out.len().checked_add(data.len()) else {
        return Err(BodyReadFail::TooLarge);
    };
    if new_len > max_body_bytes {
        return Err(BodyReadFail::TooLarge);
    }
    if new_len <= out.capacity() {
        out.extend_from_slice(data);
        return Ok(());
    }
    let old_cap = out.capacity();
    let mut target = old_cap.saturating_mul(2).max(64).max(new_len);
    if target > max_body_bytes {
        target = new_len;
    }
    let mut extra_needed = target.saturating_sub(old_cap);
    if !guard.try_reserve_additional(extra_needed) {
        extra_needed = new_len.saturating_sub(old_cap);
        if !guard.try_reserve_additional(extra_needed) {
            return Err(BodyReadFail::Budget);
        }
        target = new_len;
    }
    if out.try_reserve_exact(target - out.len()).is_err() {
        return Err(BodyReadFail::Bad);
    }
    let actual_growth = out.capacity().saturating_sub(old_cap);
    if actual_growth > extra_needed && !guard.try_reserve_additional(actual_growth - extra_needed) {
        return Err(BodyReadFail::Budget);
    }
    out.extend_from_slice(data);
    Ok(())
}

async fn read_request_body(
    body: Incoming,
    max_body_bytes: usize,
    budget: &Arc<HttpBodyBudget>,
    declared_len: Option<u64>,
) -> Result<(Vec<u8>, HttpBudgetGuard), BodyReadFail> {
    if let Some(declared) = declared_len {
        if declared > max_body_bytes as u64 {
            return Err(BodyReadFail::TooLarge);
        }
        let Ok(declared_usize) = usize::try_from(declared) else {
            return Err(BodyReadFail::TooLarge);
        };
        let Some(mut guard) = budget.try_acquire(declared_usize) else {
            return Err(BodyReadFail::Budget);
        };
        let mut out = Vec::new();
        if declared_usize > 0 && out.try_reserve_exact(declared_usize).is_err() {
            return Err(BodyReadFail::Bad);
        }
        let mut limited = std::pin::pin!(Limited::new(body, max_body_bytes));
        loop {
            match limited.as_mut().frame().await {
                Some(Ok(frame)) => {
                    let Ok(data) = frame.into_data() else {
                        continue;
                    };
                    if out
                        .len()
                        .checked_add(data.len())
                        .is_none_or(|len| len > declared_usize)
                    {
                        return Err(BodyReadFail::Bad);
                    }
                    out.extend_from_slice(&data);
                }
                Some(Err(err)) => {
                    return Err(if err.downcast_ref::<LengthLimitError>().is_some() {
                        BodyReadFail::TooLarge
                    } else {
                        BodyReadFail::Bad
                    });
                }
                None => break,
            }
        }
        out.shrink_to_fit();
        guard.shrink_to(out.capacity());
        return Ok((out, guard));
    }

    let mut limited = std::pin::pin!(Limited::new(body, max_body_bytes));
    let mut out = Vec::new();
    let mut guard = budget.try_acquire(0).expect("zero-byte budget acquire");
    loop {
        match limited.as_mut().frame().await {
            Some(Ok(frame)) => {
                let Ok(data) = frame.into_data() else {
                    continue;
                };
                append_chunk_budgeted(&mut out, &data, &mut guard, max_body_bytes)?;
            }
            Some(Err(err)) => {
                return Err(if err.downcast_ref::<LengthLimitError>().is_some() {
                    BodyReadFail::TooLarge
                } else {
                    BodyReadFail::Bad
                });
            }
            None => break,
        }
    }
    out.shrink_to_fit();
    guard.shrink_to(out.capacity());
    Ok((out, guard))
}

/// Accumulates request-header size against `DEFAULT_MAX_HEADER_BYTES` in
/// WIRE bytes: `name_len` plus the raw on-the-wire value length (1 byte per
/// obs-text byte), never the Latin-1-decoded string length (2 UTF-8 bytes
/// per obs-text byte).
fn accumulate_header_bytes(total: usize, name_len: usize, raw_value_len: usize) -> usize {
    total.saturating_add(name_len).saturating_add(raw_value_len)
}

/// RFC 9113 §8.3.1 authority syntax for `Host` / `:authority` values:
/// non-empty ASCII `host [":" port]` (reg-name or bracketed IP literal)
/// with a digit-only port. Rejects SP / HTAB, controls, DEL, obs-text
/// (any non-ASCII byte — callers pass the Latin-1-decoded header string,
/// whose chars map 1:1 from wire bytes), userinfo (`@`), and every
/// other character outside the reg-name / IP-literal allowlist.
fn is_valid_authority_syntax(value: &str) -> bool {
    if value.is_empty() || !value.is_ascii() {
        return false;
    }
    if value.bytes().any(|b| b <= 0x20 || b == 0x7f || b >= 0x80) {
        return false;
    }
    if let Some(rest) = value.strip_prefix('[') {
        let Some(end) = rest.find(']') else {
            return false;
        };
        let inside = &rest[..end];
        if inside.is_empty()
            || !inside
                .bytes()
                .all(|b| b.is_ascii_hexdigit() || matches!(b, b':' | b'.' | b'%'))
        {
            return false;
        }
        let after = &rest[end + 1..];
        return after.is_empty()
            || (after.len() > 1
                && after.as_bytes()[0] == b':'
                && after[1..].bytes().all(|b| b.is_ascii_digit()));
    }
    if value.contains(['[', ']']) {
        return false;
    }
    let mut parts = value.split(':');
    let Some(host) = parts.next() else {
        return false;
    };
    if parts.next().is_some_and(|port| {
        port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) || parts.next().is_some()
    }) {
        return false;
    }
    !host.is_empty()
        && host.bytes().all(|b| {
            b.is_ascii_alphanumeric()
                || matches!(
                    b,
                    b'-' | b'.'
                        | b'_'
                        | b'~'
                        | b'%'
                        | b'!'
                        | b'$'
                        | b'&'
                        | b'\''
                        | b'('
                        | b')'
                        | b'*'
                        | b'+'
                        | b','
                        | b';'
                        | b'='
                )
        })
}

#[allow(clippy::too_many_arguments)]
async fn handle_hyper_request(
    req: hyper::Request<Incoming>,
    remote_addr: SocketAddr,
    req_tx: mpsc::Sender<IncomingRequest>,
    max_body_bytes: usize,
    body_read_timeout: Duration,
    request_budget: Arc<HttpBodyBudget>,
    disconnect: Arc<ClientDisconnect>,
    connection: Arc<ConnectionDisconnect>,
    limiter: Arc<OutgoingResponseLimiter>,
) -> Result<HttpLibResponse<BudgetedBody>, Infallible> {
    // Dropping this future (Hyper cancels it once the client is
    // gone) signals disconnect to any JS stream read still racing it.
    let _disconnect_guard = DisconnectGuard(Arc::clone(&disconnect));
    let is_http2 = req.version() == http::Version::HTTP_2;
    let method = req.method().as_str().to_owned();
    let is_head = *req.method() == hyper::Method::HEAD;
    // HTTP/2 carries authority in the `:authority` pseudo-header,
    // which Hyper surfaces as the URI authority rather than a
    // `host` header; captured here and materialized below when no
    // explicit `Host` header is present so handlers see the same
    // header shape on both protocols.
    let authority = req
        .uri()
        .authority()
        .map(|authority| authority.as_str().to_owned());
    let url = req
        .uri()
        .path_and_query()
        .map_or_else(|| "/".to_owned(), |pq| pq.as_str().to_owned());
    let path = req.uri().path().to_owned();

    let mut total_header_bytes: usize = 0;
    // First parseable Content-Length, captured during the scan below so
    // the body reader does not need a second iteration over `headers`.
    let mut declared_len: Option<u64> = None;
    let mut headers = Vec::with_capacity(req.headers().len());
    for (name, value) in req.headers() {
        // Raw-byte validation: accept HTAB / VCHAR / obs-text
        // (`0x09 | 0x20..=0x7E | 0x80..=0xFF`), reject CTLs. Valid
        // obs-text is decoded losslessly as Latin-1 (`b as char`) so
        // e.g. an `If-None-Match` etag containing obs-text reaches the
        // matcher intact instead of failing `to_str()` with a 400.
        // (The UTF-8 `validate_header_value` must NOT be applied to the
        // Latin-1-decoded string: its bytes would be >= 0x80.)
        let raw_bytes = value.as_bytes();
        if raw_bytes
            .iter()
            .any(|&b| !(b == 0x09 || (0x20..=0x7E).contains(&b) || b >= 0x80))
        {
            return Ok(plain_response(
                StatusCode::BAD_REQUEST,
                "invalid header control bytes",
            ));
        }
        // Fast path: pure-ASCII values (the overwhelmingly common case)
        // ARE their Latin-1 decoding, so one memcpy replaces the
        // per-byte `b as char` collect. Obs-text keeps the exact
        // byte-to-char Latin-1 mapping.
        let value_owned: String = if raw_bytes.is_ascii() {
            // ASCII is always valid UTF-8.
            String::from_utf8(raw_bytes.to_vec()).unwrap_or_default()
        } else {
            raw_bytes.iter().map(|&b| b as char).collect()
        };
        let value_str = value_owned.as_str();
        let name_str = name.as_str().to_ascii_lowercase();
        // Account by WIRE bytes: `value_str` is Latin-1 decoded, so each
        // obs-text byte (>= 0x80) inflates to 2 UTF-8 bytes and would
        // spuriously trip the 64 KiB limit at half the true wire size.
        total_header_bytes =
            accumulate_header_bytes(total_header_bytes, name_str.len(), raw_bytes.len());
        if total_header_bytes > DEFAULT_MAX_HEADER_BYTES {
            return Ok(plain_response(
                StatusCode::REQUEST_HEADER_FIELDS_TOO_LARGE,
                "Request Header Fields Too Large",
            ));
        }
        if name_str == "content-length"
            && let Ok(parsed_len) = value_str
                .trim_matches(|c| c == ' ' || c == '\t')
                .parse::<u64>()
        {
            if declared_len.is_none() {
                declared_len = Some(parsed_len);
            }
            if parsed_len > max_body_bytes as u64 {
                return Ok(plain_response(
                    StatusCode::PAYLOAD_TOO_LARGE,
                    "Payload Too Large",
                ));
            }
            if request_budget.try_acquire(parsed_len as usize).is_none() {
                return Ok(plain_response(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "Service Unavailable",
                ));
            }
        }
        headers.push((name_str, value_str.to_owned()));
    }
    // RFC 9113 §8.3.1 (HTTP/2) / RFC 9110 §7.2: a server MUST reject a
    // request whose `:authority` and `Host` disagree, carrying more
    // than one `Host`, or with an invalid authority/host value
    // (userinfo, whitespace/HTAB, obs-text, other invalid authority
    // characters). Only synthesize `host` from `:authority` on HTTP/2.
    if is_http2 {
        if authority.as_deref().is_some_and(|a| a.contains('@')) {
            return Ok(plain_response(StatusCode::BAD_REQUEST, "Bad Request"));
        }
        let mut hosts = headers.iter().filter(|(name, _)| name == "host");
        let host = hosts.next().map(|(_, value)| value.as_str());
        if hosts.next().is_some() {
            return Ok(plain_response(StatusCode::BAD_REQUEST, "Bad Request"));
        }
        if let Some(host) = host
            && !is_valid_authority_syntax(host)
        {
            return Ok(plain_response(StatusCode::BAD_REQUEST, "Bad Request"));
        }
        if let Some(authority) = authority.as_deref().filter(|a| !a.is_empty()) {
            if !is_valid_authority_syntax(authority) {
                return Ok(plain_response(StatusCode::BAD_REQUEST, "Bad Request"));
            }
            if let Some(host) = host
                && !host.eq_ignore_ascii_case(authority)
            {
                return Ok(plain_response(StatusCode::BAD_REQUEST, "Bad Request"));
            }
        }
    }
    if is_http2
        && !headers.iter().any(|(name, _)| name == "host")
        && let Some(authority) = authority
        && !authority.is_empty()
    {
        headers.push(("host".to_owned(), authority));
    }

    // The header scan above only probes whether the declared length fits. The
    // reservation that is retained lives in `read_request_body`.
    let collected = match tokio::time::timeout(
        body_read_timeout,
        read_request_body(
            req.into_body(),
            max_body_bytes,
            &request_budget,
            declared_len,
        ),
    )
    .await
    {
        Ok(Ok(collected)) => collected,
        Ok(Err(BodyReadFail::TooLarge)) => {
            return Ok(plain_response(
                StatusCode::PAYLOAD_TOO_LARGE,
                "Payload Too Large",
            ));
        }
        Ok(Err(BodyReadFail::Budget)) => {
            return Ok(plain_response(
                StatusCode::SERVICE_UNAVAILABLE,
                "Service Unavailable",
            ));
        }
        Ok(Err(BodyReadFail::Bad)) => {
            return Ok(plain_response(StatusCode::BAD_REQUEST, "Bad Request"));
        }
        Err(_) => {
            return Ok(plain_response(
                StatusCode::REQUEST_TIMEOUT,
                "Request Timeout",
            ));
        }
    };
    let (body, request_guard) = collected;

    let (resp_tx, resp_rx) = oneshot::channel::<HttpResponseData>();
    let incoming = IncomingRequest {
        method,
        is_head,
        url,
        path,
        remote_addr: remote_addr.to_string(),
        headers,
        body,
        request_guard: Some(request_guard),
        resp_tx,
        disconnect,
        connection,
    };

    if req_tx.send(incoming).await.is_err() {
        return Ok(plain_response(
            StatusCode::SERVICE_UNAVAILABLE,
            "Service Unavailable",
        ));
    }

    match resp_rx.await {
        Ok(data) => Ok(build_hyper_response(data, &limiter)),
        Err(_) => Ok(plain_response(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Internal Server Error",
        )),
    }
}

fn plain_response(status: StatusCode, text: &'static str) -> HttpLibResponse<BudgetedBody> {
    let mut resp = HttpLibResponse::new(BudgetedBody::plain(text));
    *resp.status_mut() = status;
    resp.headers_mut().insert(
        http::header::CONTENT_TYPE,
        HeaderValue::from_static("text/plain; charset=utf-8"),
    );
    if status == StatusCode::SERVICE_UNAVAILABLE {
        resp.headers_mut()
            .insert(http::header::CONNECTION, HeaderValue::from_static("close"));
    }
    resp
}

fn sanitize_response_headers(
    headers: Vec<(String, String)>,
    status: u16,
    body_len: usize,
    is_head: bool,
) -> Vec<(String, String)> {
    let allow_custom_head_cl =
        is_head && body_len == 0 && status >= 200 && !matches!(status, 204 | 205 | 304);
    // RFC 9110 §8.6: a 304 may carry the selected representation's
    // Content-Length (not this response's zero body length), so a
    // valid digit-only declaration is kept rather than stripped.
    let allow_custom_304_cl = status == 304 && body_len == 0;
    let forbid_cl = status < 200 || matches!(status, 204 | 205);
    let mut out = Vec::with_capacity(headers.len());
    let mut kept_cl = false;

    for (name, value) in headers {
        if name.eq_ignore_ascii_case("transfer-encoding") {
            continue;
        }
        if name.eq_ignore_ascii_case("content-length") {
            if forbid_cl || kept_cl {
                continue;
            }
            let trimmed = value.trim_matches(|c| c == ' ' || c == '\t');
            if !trimmed.is_empty()
                && trimmed.bytes().all(|b| b.is_ascii_digit())
                && let Ok(parsed) = trimmed.parse::<u64>()
                && (allow_custom_head_cl || allow_custom_304_cl || parsed == body_len as u64)
            {
                kept_cl = true;
                out.push((name, trimmed.to_owned()));
            }
            continue;
        }
        out.push((name, value));
    }
    out
}

fn build_hyper_response(
    data: HttpResponseData,
    limiter: &Arc<OutgoingResponseLimiter>,
) -> HttpLibResponse<BudgetedBody> {
    let Ok(status) = StatusCode::from_u16(data.status) else {
        return plain_response(StatusCode::INTERNAL_SERVER_ERROR, "Internal Server Error");
    };
    // Per-connection response-budget share (HTTP/2 only, gated on
    // `watchdog_enabled` which mirrors `enable_http2`): once this
    // connection holds its capped share of in-flight response bytes,
    // further responses degrade to a small unbudgeted 503 instead of
    // stacking in h2 behind a stalled flow-control window and pinning
    // the server-wide budget. Dropping `data` releases its
    // server-budget guard. Skipping the guard when HTTP/2 is disabled
    // keeps HTTP/1.1-only servers unchanged for 32-64 MiB responses.
    let connection_guard = if data.body.is_empty() || !limiter.watchdog_enabled {
        None
    } else {
        match limiter.budget.try_acquire(data.body.len()) {
            Some(guard) => Some(guard),
            None => {
                return plain_response(StatusCode::SERVICE_UNAVAILABLE, "Service Unavailable");
            }
        }
    };
    // User headers were already sanitized once in `op_vael_http_respond`
    // (and the internal fallbacks carry only static safe headers), so
    // do not re-sanitize/re-validate here: `HeaderName::from_bytes` /
    // `HeaderValue::from_str` are themselves the final validation, and
    // any failure still degrades to the same plain 500.
    let mut resp = HttpLibResponse::new(BudgetedBody::from_bytes(
        data.body,
        data.guard,
        connection_guard,
        // No limiter when HTTP/2 is disabled: no per-connection cap
        // and no stall watchdog to arm or feed write progress into.
        limiter.watchdog_enabled.then(|| Arc::clone(limiter)),
    ));
    *resp.status_mut() = status;
    for (name, value) in data.headers {
        let Ok(header_name) = HeaderName::from_bytes(name.as_bytes()) else {
            return plain_response(StatusCode::INTERNAL_SERVER_ERROR, "Internal Server Error");
        };
        let Ok(header_value) = HeaderValue::from_str(&value) else {
            return plain_response(StatusCode::INTERNAL_SERVER_ERROR, "Internal Server Error");
        };
        resp.headers_mut().append(header_name, header_value);
    }
    resp
}

/// Claims the next incoming request, registers its resource (response
/// channel + guards only), and returns `(rid, data)`. The merged
/// `op_vael_http_next_request_data` hands the payload straight to JS;
/// the legacy rid-only op puts it back into the resource for
/// `op_vael_http_take_request`.
async fn claim_next_request(
    state: &Rc<RefCell<OpState>>,
    inner: &Arc<ServerInner>,
) -> Option<(f64, IncomingRequestData)> {
    let mut shutdown_rx = inner.shutdown_rx.clone();
    loop {
        let incoming = {
            let mut rx = inner.rx.lock().await;
            tokio::select! {
                biased;
                _ = wait_for_shutdown(&mut shutdown_rx) => None,
                req = rx.recv() => req,
            }
        };

        let req = incoming?;

        let prev = inner
            .counts
            .pending_requests
            .fetch_add(1, Ordering::Relaxed);
        if prev >= MAX_PENDING_REQUESTS {
            inner
                .counts
                .pending_requests
                .fetch_sub(1, Ordering::Relaxed);
            let _ = req.resp_tx.send(HttpResponseData {
                status: 503,
                headers: vec![(
                    "content-type".to_owned(),
                    "text/plain; charset=utf-8".to_owned(),
                )],
                body: b"Service Unavailable".to_vec(),
                guard: None,
            });
            continue;
        }

        let data = IncomingRequestData {
            method: req.method,
            url: req.url,
            path: req.path,
            remote_addr: req.remote_addr,
            headers: req.headers,
            body: req.body,
        };
        let res = IncomingRequestResource {
            is_head: req.is_head,
            data: RefCell::new(None),
            resp_tx: RefCell::new(Some(req.resp_tx)),
            counts: Arc::clone(&inner.counts),
            _request_guard: RefCell::new(req.request_guard),
            response_budget: Arc::clone(&inner.response_budget),
            preset_response_guard: RefCell::new(None),
            disconnect: req.disconnect,
            connection: req.connection,
        };
        let mut state = state.borrow_mut();
        let rid = state.resource_table.add(res);
        return Some((f64::from(rid), data));
    }
}

fn server_inner(state: &Rc<RefCell<OpState>>, server_rid: ResourceId) -> Option<Arc<ServerInner>> {
    let state = state.borrow();
    let res = state
        .resource_table
        .get::<HttpServerResource>(server_rid)
        .ok()?;
    Some(Arc::clone(&res.inner))
}

#[op2]
async fn op_vael_http_next_request(
    state: Rc<RefCell<OpState>>,
    #[smi] server_rid: ResourceId,
) -> f64 {
    let Some(inner) = server_inner(&state, server_rid) else {
        return -1.0;
    };
    match claim_next_request(&state, &inner).await {
        Some((rid, data)) => {
            // Legacy split path: stash the payload back into the
            // resource so `op_vael_http_take_request` can hand it out.
            let state = state.borrow();
            if let Ok(res) = state
                .resource_table
                .get::<IncomingRequestResource>(rid as ResourceId)
            {
                *res.data.borrow_mut() = Some(data);
            }
            rid
        }
        None => -1.0,
    }
}

/// RAII cleanup for a claimed request RID: `claim_next_request` has
/// already registered the resource (pending count + request budget
/// guard held, response channel open) by the time the merged op's
/// payload is converted to V8. If that conversion fails, the RID must
/// not leak — `cleanup` takes the resource out of the table, whose
/// drop releases the pending count and budget guard. The guard is
/// disarmed only once conversion has fully succeeded.
struct NextRequestRidGuard {
    state: Rc<RefCell<OpState>>,
    rid: Option<ResourceId>,
}

impl NextRequestRidGuard {
    fn new(state: Rc<RefCell<OpState>>, rid: ResourceId) -> Self {
        Self {
            state,
            rid: Some(rid),
        }
    }

    fn rid(&self) -> ResourceId {
        self.rid.expect("guard rid present until disarm/cleanup")
    }

    /// Hands the RID to JS: stop cleaning up on drop.
    fn disarm(&mut self) {
        self.rid = None;
    }

    /// Removes the claimed request resource (if still registered),
    /// releasing its pending-request slot and budget guard.
    fn cleanup(&mut self) {
        if let Some(rid) = self.rid.take() {
            let _ = self
                .state
                .borrow_mut()
                .resource_table
                .take::<IncomingRequestResource>(rid);
        }
    }
}

impl Drop for NextRequestRidGuard {
    fn drop(&mut self) {
        self.cleanup();
    }
}

/// Outcome of the merged next+take op: the request resource id plus the
/// full request payload, so JS needs one Rust crossing instead of two.
enum NextRequestOutcome {
    Closed,
    Request {
        guard: NextRequestRidGuard,
        data: IncomingRequestData,
    },
}

impl<'a> ToV8<'a> for NextRequestOutcome {
    type Error = JsErrorBox;

    fn to_v8<'i>(
        self,
        scope: &mut v8::PinScope<'a, 'i>,
    ) -> Result<v8::Local<'a, v8::Value>, Self::Error> {
        match self {
            Self::Closed => Ok(v8::null(scope).into()),
            Self::Request { mut guard, data } => {
                let Some(body_v8) = bytes_to_v8(scope, data.body) else {
                    // Conversion failed after the RID was registered:
                    // remove the resource instead of leaking it (and
                    // its budget guard / pending slot) to JS-less limbo.
                    guard.cleanup();
                    return Err(JsErrorBox::type_error("failed to allocate body"));
                };
                let rid = f64::from(guard.rid());
                let headers_v8 = pairs_to_v8_array(scope, &data.headers);
                let obj = response_obj(scope);
                set_bool(scope, obj, "ok", true);
                set(scope, obj, "rid", v8::Number::new(scope, rid).into());
                set_string(scope, obj, "method", &data.method);
                set_string(scope, obj, "url", &data.url);
                set_string(scope, obj, "path", &data.path);
                set_string(scope, obj, "remoteAddr", &data.remote_addr);
                set(scope, obj, "headers", headers_v8.into());
                set(scope, obj, "body", body_v8);
                guard.disarm();
                Ok(obj.into())
            }
        }
    }
}

#[op2]
async fn op_vael_http_next_request_data(
    state: Rc<RefCell<OpState>>,
    #[smi] server_rid: ResourceId,
) -> NextRequestOutcome {
    let Some(inner) = server_inner(&state, server_rid) else {
        return NextRequestOutcome::Closed;
    };
    match claim_next_request(&state, &inner).await {
        Some((rid, data)) => NextRequestOutcome::Request {
            guard: NextRequestRidGuard::new(Rc::clone(&state), rid as ResourceId),
            data,
        },
        None => NextRequestOutcome::Closed,
    }
}

#[op2]
fn op_vael_http_take_request<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    state: &mut OpState,
    #[smi] req_rid: ResourceId,
) -> v8::Local<'s, v8::Value> {
    let Ok(res) = state.resource_table.get::<IncomingRequestResource>(req_rid) else {
        return failure(
            scope,
            "Error",
            Some("VAEL_HTTP_CLOSED"),
            "request resource missing",
        );
    };
    let Some(data) = res.data.borrow_mut().take() else {
        return failure(
            scope,
            "Error",
            Some("VAEL_HTTP_CONSUMED"),
            "request already taken",
        );
    };

    let Some(body_v8) = bytes_to_v8(scope, data.body) else {
        return failure(
            scope,
            "Error",
            Some("VAEL_HTTP_INTERNAL"),
            "failed to allocate body",
        );
    };
    let headers_v8 = pairs_to_v8_array(scope, &data.headers);

    let obj = response_obj(scope);
    set_bool(scope, obj, "ok", true);
    set_string(scope, obj, "method", &data.method);
    set_string(scope, obj, "url", &data.url);
    set_string(scope, obj, "path", &data.path);
    set_string(scope, obj, "remoteAddr", &data.remote_addr);
    set(scope, obj, "headers", headers_v8.into());
    set(scope, obj, "body", body_v8);
    obj.into()
}

#[op2]
fn op_vael_http_respond<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    state: &mut OpState,
    #[smi] req_rid: ResourceId,
    status: v8::Local<'s, v8::Value>,
    headers: v8::Local<'s, v8::Value>,
    body: v8::Local<'s, v8::Value>,
) -> v8::Local<'s, v8::Value> {
    let (is_head, response_budget) = {
        let Ok(res) = state.resource_table.get::<IncomingRequestResource>(req_rid) else {
            return failure(
                scope,
                "Error",
                Some("VAEL_HTTP_CLOSED"),
                "request already responded or closed",
            );
        };
        (res.is_head, Arc::clone(&res.response_budget))
    };

    let Ok(status_num) = v8::Local::<v8::Number>::try_from(status) else {
        return failure(
            scope,
            "TypeError",
            None,
            "response status must be an integer",
        );
    };
    let status_val = status_num.value();
    if !status_val.is_finite()
        || status_val.fract() != 0.0
        || !(100.0..=599.0).contains(&status_val)
    {
        return failure(
            scope,
            "RangeError",
            None,
            "response status must be between 100 and 599",
        );
    }
    let status_u16 = status_val as u16;
    if (100..200).contains(&status_u16) {
        return failure(
            scope,
            "RangeError",
            None,
            "informational 1xx statuses cannot be used as a final response",
        );
    }

    let Ok(headers_arr) = v8::Local::<v8::Array>::try_from(headers) else {
        return failure(
            scope,
            "TypeError",
            None,
            "response headers must be an array",
        );
    };
    let header_len = headers_arr.length() as usize;
    if header_len > MAX_RESPONSE_HEADERS {
        return failure(
            scope,
            "RangeError",
            Some("VAEL_HTTP_LIMIT"),
            "response header count exceeds limit",
        );
    }
    // Single pass over the header pairs: enforce the total header byte
    // cap from V8 string lengths BEFORE copying each name/value out of
    // V8, then copy + validate it in the same iteration. (Previously
    // this walked `headers_arr` twice.)
    let mut parsed_headers = Vec::with_capacity(header_len);
    let mut total_header_bytes: usize = 0;
    for idx in 0..header_len {
        let Some(entry_val) = headers_arr.get_index(scope, idx as u32) else {
            return failure(scope, "TypeError", None, "invalid header entry");
        };
        let Ok(pair) = v8::Local::<v8::Array>::try_from(entry_val) else {
            return failure(
                scope,
                "TypeError",
                None,
                "header entry must be a [name, value] pair",
            );
        };
        if pair.length() != 2 {
            return failure(
                scope,
                "TypeError",
                None,
                "header entry must be a [name, value] pair",
            );
        }
        let Some(k_val) = pair.get_index(scope, 0) else {
            return failure(scope, "TypeError", None, "header name missing");
        };
        let Some(v_val) = pair.get_index(scope, 1) else {
            return failure(scope, "TypeError", None, "header value missing");
        };
        let Ok(k_str) = v8::Local::<v8::String>::try_from(k_val) else {
            return failure(scope, "TypeError", None, "header name must be a string");
        };
        let Ok(v_str) = v8::Local::<v8::String>::try_from(v_val) else {
            return failure(scope, "TypeError", None, "header value must be a string");
        };
        total_header_bytes = total_header_bytes
            .saturating_add(k_str.utf8_length(scope))
            .saturating_add(v_str.utf8_length(scope));
        if total_header_bytes > MAX_RESPONSE_HEADER_BYTES {
            return failure(
                scope,
                "RangeError",
                Some("VAEL_HTTP_LIMIT"),
                "response header bytes exceed limit",
            );
        }
        let k = match copy_strict_string(scope, k_val, "header name must be a string") {
            Ok(s) => s,
            Err((err_name, msg)) => return failure(scope, err_name, None, msg),
        };
        let v = match copy_strict_string(scope, v_val, "header value must be a string") {
            Ok(s) => s,
            Err((err_name, msg)) => return failure(scope, err_name, None, msg),
        };
        if let Err(err) = validate_header_name(&k) {
            return core_failure(scope, &err);
        }
        if let Err(err) = validate_header_value(&v) {
            return core_failure(scope, &err);
        }
        parsed_headers.push((k, v));
    }

    // Determine the body byte length WITHOUT copying out of V8, reserve the
    // response budget for that length FIRST, and only then copy the bytes.
    // A preset guard from static resolution already holds a reservation made
    // before its bytes were read; reuse it when it covers this body.
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum BodyKind {
        Empty,
        Text,
        Bytes,
    }
    let (body_kind, byte_len) = if body.is_null() || body.is_undefined() {
        (BodyKind::Empty, 0)
    } else if body.is_string() {
        let Ok(text) = v8::Local::<v8::String>::try_from(body) else {
            return failure(
                scope,
                "TypeError",
                None,
                "body must be a string or Uint8Array",
            );
        };
        (BodyKind::Text, text.utf8_length(scope))
    } else {
        match uint8_array_byte_len(scope, body, "body must be a string or Uint8Array") {
            Ok(len) => (BodyKind::Bytes, len),
            Err((err_name, msg)) => return failure(scope, err_name, None, msg),
        }
    };

    if matches!(status_u16, 204 | 205 | 304) && byte_len > 0 {
        return failure(
            scope,
            "RangeError",
            None,
            "204, 205, and 304 responses must not include a body",
        );
    }

    let preset_bytes = {
        let Ok(res) = state.resource_table.get::<IncomingRequestResource>(req_rid) else {
            return failure(
                scope,
                "Error",
                Some("VAEL_HTTP_CLOSED"),
                "request already responded or closed",
            );
        };
        res.preset_response_guard
            .borrow()
            .as_ref()
            .map(HttpBudgetGuard::bytes)
    };
    let use_preset = preset_bytes.is_some_and(|preset| preset >= byte_len && byte_len > 0);
    let mut pre_guard: Option<HttpBudgetGuard> = None;
    if byte_len > 0 && !use_preset {
        // An undersized preset reservation is released before acquiring the
        // exact reservation the (not yet copied) body needs.
        if preset_bytes.is_some() {
            let Ok(res) = state.resource_table.get::<IncomingRequestResource>(req_rid) else {
                return failure(
                    scope,
                    "Error",
                    Some("VAEL_HTTP_CLOSED"),
                    "request already responded or closed",
                );
            };
            drop(res.preset_response_guard.borrow_mut().take());
        }
        match response_budget.try_acquire(byte_len) {
            Some(guard) => pre_guard = Some(guard),
            None => return respond_budget_exhausted(scope, state, req_rid),
        }
    }

    let body_bytes = match body_kind {
        BodyKind::Empty => Vec::new(),
        BodyKind::Text => {
            match copy_strict_string(scope, body, "body must be a string or Uint8Array") {
                Ok(s) => s.into_bytes(),
                Err((err_name, msg)) => return failure(scope, err_name, None, msg),
            }
        }
        BodyKind::Bytes => {
            match read_uint8_array(scope, body, "body must be a string or Uint8Array") {
                Ok(b) => b,
                Err((err_name, msg)) => return failure(scope, err_name, None, msg),
            }
        }
    };

    let response_guard = if body_bytes.is_empty() {
        let Ok(res) = state.resource_table.get::<IncomingRequestResource>(req_rid) else {
            return failure(
                scope,
                "Error",
                Some("VAEL_HTTP_CLOSED"),
                "request already responded or closed",
            );
        };
        drop(res.preset_response_guard.borrow_mut().take());
        None
    } else if use_preset {
        let preset_guard = {
            let Ok(res) = state.resource_table.get::<IncomingRequestResource>(req_rid) else {
                return failure(
                    scope,
                    "Error",
                    Some("VAEL_HTTP_CLOSED"),
                    "request already responded or closed",
                );
            };
            res.preset_response_guard.borrow_mut().take()
        };
        match preset_guard {
            Some(mut guard) => {
                guard.shrink_to(body_bytes.len());
                Some(guard)
            }
            None => None,
        }
    } else if let Some(mut guard) = pre_guard.take() {
        if body_bytes.len() > guard.bytes()
            && !guard.try_reserve_additional(body_bytes.len() - guard.bytes())
        {
            return respond_budget_exhausted(scope, state, req_rid);
        }
        guard.shrink_to(body_bytes.len());
        Some(guard)
    } else {
        None
    };

    let sanitized_headers =
        sanitize_response_headers(parsed_headers, status_u16, body_bytes.len(), is_head);

    let Ok(res) = state
        .resource_table
        .take::<IncomingRequestResource>(req_rid)
    else {
        return failure(
            scope,
            "Error",
            Some("VAEL_HTTP_CLOSED"),
            "request already responded or closed",
        );
    };
    // The request body is no longer needed once the response is admitted;
    // release its budget before waking Hyper to write the response.
    drop(res._request_guard.borrow_mut().take());
    drop(res.preset_response_guard.borrow_mut().take());

    if let Some(resp_tx) = res.resp_tx.borrow_mut().take() {
        let _ = resp_tx.send(HttpResponseData {
            status: status_u16,
            headers: sanitized_headers,
            body: body_bytes,
            guard: response_guard,
        });
    }
    ok_unit(scope)
}

#[cfg(feature = "test-support")]
#[op2]
fn op_vael_http_set_test_timeouts<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    state: &mut OpState,
    header_timeout_ms: v8::Local<'s, v8::Value>,
    body_timeout_ms: v8::Local<'s, v8::Value>,
) -> v8::Local<'s, v8::Value> {
    let parse_ms =
        |val: v8::Local<'s, v8::Value>, name: &str| -> Result<Duration, (&'static str, String)> {
            let Ok(num) = v8::Local::<v8::Number>::try_from(val) else {
                return Err(("TypeError", format!("{name} must be a positive integer")));
            };
            let ms = num.value();
            if !ms.is_finite() || ms.fract() != 0.0 || !(1.0..=600_000.0).contains(&ms) {
                return Err((
                    "RangeError",
                    format!("{name} must be an integer between 1 and 600000"),
                ));
            }
            Ok(Duration::from_millis(ms as u64))
        };

    let header_timeout = match parse_ms(header_timeout_ms, "headerTimeoutMs") {
        Ok(d) => d,
        Err((kind, msg)) => return failure(scope, kind, None, &msg),
    };
    let body_timeout = match parse_ms(body_timeout_ms, "bodyTimeoutMs") {
        Ok(d) => d,
        Err((kind, msg)) => return failure(scope, kind, None, &msg),
    };

    let Some(http_state) = state.try_borrow_mut::<HttpState>() else {
        return failure(
            scope,
            "Error",
            Some("VAEL_HTTP_INTERNAL"),
            "HTTP state unavailable",
        );
    };
    http_state.header_read_timeout = header_timeout;
    http_state.body_read_timeout = body_timeout;
    ok_unit(scope)
}

#[op2]
async fn op_vael_http_stop_accept(
    state: Rc<RefCell<OpState>>,
    #[smi] server_rid: ResourceId,
    timeout_ms: f64,
) -> bool {
    let inner = {
        let state = state.borrow();
        let Ok(res) = state.resource_table.get::<HttpServerResource>(server_rid) else {
            return false;
        };
        Arc::clone(&res.inner)
    };

    // Record the shared absolute drain deadline BEFORE signalling shutdown,
    // under the caller's remaining `shutdownTimeoutMs` budget.
    let _ = record_drain_deadline(&inner, drain_timeout_from_ms(timeout_ms));
    let _ = inner.shutdown_tx.send(true);
    let accept_handle = inner
        .accept_task
        .lock()
        .ok()
        .and_then(|mut guard| guard.take());
    if let Some(handle) = accept_handle {
        let _ = handle.await;
    }

    let mut rx = inner.rx.lock().await;
    rx.close();
    while let Ok(req) = rx.try_recv() {
        let _ = req.resp_tx.send(HttpResponseData {
            status: 503,
            headers: vec![(
                "content-type".to_owned(),
                "text/plain; charset=utf-8".to_owned(),
            )],
            body: b"Service Unavailable".to_vec(),
            guard: None,
        });
    }
    true
}

#[op2]
async fn op_vael_http_drain(
    state: Rc<RefCell<OpState>>,
    #[smi] server_rid: ResourceId,
    timeout_ms: f64,
) -> bool {
    let server = {
        let mut state = state.borrow_mut();
        let Ok(res) = state.resource_table.take::<HttpServerResource>(server_rid) else {
            return false;
        };
        res
    };

    // Honor the caller's remaining budget exactly (recorded as the shared
    // absolute deadline) instead of a hardcoded native drain window.
    let deadline = record_drain_deadline(&server.inner, drain_timeout_from_ms(timeout_ms));
    let _ = server.inner.shutdown_tx.send(true);
    let accept_handle = server
        .inner
        .accept_task
        .lock()
        .ok()
        .and_then(|mut guard| guard.take());
    if let Some(handle) = accept_handle {
        handle.abort();
    }
    {
        let mut rx = server.inner.rx.lock().await;
        rx.close();
        while let Ok(req) = rx.try_recv() {
            let _ = req.resp_tx.send(HttpResponseData {
                status: 503,
                headers: vec![(
                    "content-type".to_owned(),
                    "text/plain; charset=utf-8".to_owned(),
                )],
                body: b"Service Unavailable".to_vec(),
                guard: None,
            });
        }
    }

    loop {
        let notified = server.inner.conns_drained.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        if server.inner.active_conns.load(Ordering::Acquire) == 0 {
            break;
        }
        if tokio::time::timeout_at(deadline, notified).await.is_err() {
            break;
        }
    }
    true
}

#[op2(fast)]
fn op_vael_http_abort_request(state: &mut OpState, #[smi] req_rid: ResourceId) -> bool {
    let Ok(res) = state
        .resource_table
        .take::<IncomingRequestResource>(req_rid)
    else {
        return false;
    };
    drop(res._request_guard.borrow_mut().take());
    drop(res.preset_response_guard.borrow_mut().take());
    if let Some(resp_tx) = res.resp_tx.borrow_mut().take() {
        let _ = resp_tx.send(HttpResponseData {
            status: 503,
            headers: vec![(
                "content-type".to_owned(),
                "text/plain; charset=utf-8".to_owned(),
            )],
            body: b"Service Unavailable".to_vec(),
            guard: None,
        });
    }
    true
}

#[op2(fast)]
fn op_vael_http_is_disconnected(state: &mut OpState, #[smi] req_rid: ResourceId) -> bool {
    match state.resource_table.get::<IncomingRequestResource>(req_rid) {
        // The connection-level peer-closed flag is authoritative
        // even when this request's own disconnect signal raced its
        // registration (EOF before the stream was installed).
        Ok(res) => res.disconnect.is_disconnected() || res.connection.is_closed(),
        // Missing/taken resource: the request is over either way.
        Err(_) => true,
    }
}

#[op2]
async fn op_vael_http_wait_disconnect(
    state: Rc<RefCell<OpState>>,
    #[smi] req_rid: ResourceId,
    #[smi] waiter_id: u32,
) -> bool {
    let (disconnect, connection) = {
        let state = state.borrow();
        match state.resource_table.get::<IncomingRequestResource>(req_rid) {
            Ok(res) => (
                Some(Arc::clone(&res.disconnect)),
                Arc::clone(&res.connection),
            ),
            Err(_) => {
                let connection = ConnectionDisconnect::new();
                connection.signal_all();
                (None, connection)
            }
        }
    };
    match disconnect {
        Some(disconnect) => {
            // Already-closed peer: resolve immediately without
            // registering a waiter that would linger.
            if connection.is_closed() {
                return true;
            }
            // Race the per-request signal (stream dropped / JS
            // cancel) against the connection-level broadcast, so a
            // peer hangup wakes every multiplexed HTTP/2 stream on
            // the connection — not only the latest installed one.
            let waiter_id = u64::from(waiter_id);
            tokio::select! {
                biased;
                result = disconnect.wait_cancellable(waiter_id) => result,
                _ = connection.wait_closed() => {
                    disconnect.finish_wait(waiter_id);
                    true
                }
            }
        }
        None => true,
    }
}

/// Unregister one `op_vael_http_wait_disconnect` waiter whose JS
/// body drain finished normally, so completed drains leave zero
/// waiters behind on the request. Returns false only when the
/// request resource is already gone.
#[op2(fast)]
fn op_vael_http_cancel_disconnect_wait(
    state: &mut OpState,
    #[smi] req_rid: ResourceId,
    #[smi] waiter_id: u32,
) -> bool {
    match state.resource_table.get::<IncomingRequestResource>(req_rid) {
        Ok(res) => {
            res.disconnect.cancel_wait(u64::from(waiter_id));
            true
        }
        Err(_) => false,
    }
}

#[op2]
async fn op_vael_http_close(state: Rc<RefCell<OpState>>, #[smi] server_rid: ResourceId) -> bool {
    let server = {
        let mut state = state.borrow_mut();
        let Ok(res) = state.resource_table.take::<HttpServerResource>(server_rid) else {
            return false;
        };
        res
    };

    let deadline = record_drain_deadline(&server.inner, GRACEFUL_SHUTDOWN_TIMEOUT);
    let _ = server.inner.shutdown_tx.send(true);
    let accept_handle = server
        .inner
        .accept_task
        .lock()
        .ok()
        .and_then(|mut guard| guard.take());
    if let Some(handle) = accept_handle {
        let _ = handle.await;
    }

    {
        let mut rx = server.inner.rx.lock().await;
        rx.close();
        while let Ok(req) = rx.try_recv() {
            let _ = req.resp_tx.send(HttpResponseData {
                status: 503,
                headers: vec![(
                    "content-type".to_owned(),
                    "text/plain; charset=utf-8".to_owned(),
                )],
                body: b"Service Unavailable".to_vec(),
                guard: None,
            });
        }
    }

    loop {
        let notified = server.inner.conns_drained.notified();
        tokio::pin!(notified);
        notified.as_mut().enable();
        if server.inner.active_conns.load(Ordering::Acquire) == 0 {
            break;
        }
        if tokio::time::timeout_at(deadline, notified).await.is_err() {
            break;
        }
    }

    true
}

deno_core::extension!(
    vaeljs_http,
    ops = [
        op_vael_http_default_max_body_bytes,
        op_vael_http_monotonic_ms,
        op_vael_http_random_id,
        op_vael_http_router_create,
        op_vael_http_router_add,
        op_vael_http_router_match,
        op_vael_http_router_close,
        op_vael_http_static_open,
        op_vael_http_static_close,
        op_vael_http_static_resolve,
        op_vael_http_parse_cookies,
        op_vael_http_format_set_cookie,
        op_vael_http_validate_header,
        op_vael_http_encode_utf8,
        op_vael_http_decode_utf8,
        op_vael_http_parse_query,
        op_vael_http_listen,
        op_vael_http_next_request,
        op_vael_http_next_request_data,
        op_vael_http_take_request,
        op_vael_http_respond,
        op_vael_http_close,
        op_vael_http_stop_accept,
        op_vael_http_drain,
        op_vael_http_abort_request,
        op_vael_http_is_disconnected,
        op_vael_http_wait_disconnect,
        op_vael_http_cancel_disconnect_wait,
    ],
    state = |state| {
        state.put(HttpState::capture());
    },
    docs = "HTTP/1.1 server, Go-style ServeMux router, static files, and cookies behind `Vael.getBuiltInModule(\"vael:http\")`."
);

#[cfg(feature = "test-support")]
deno_core::extension!(
    vaeljs_http_test,
    ops = [op_vael_http_set_test_timeouts],
    docs = "Test-only timeout override for `vael:http`, compiled only with `test-support`."
);

/// The test-only `vael:http` extension.
#[cfg(feature = "test-support")]
pub(crate) fn test_support_extension() -> deno_core::Extension {
    vaeljs_http_test::init()
}

/// Bootstrap capture script for `vael:http`, executed by the runtime
/// assembly after web globals are installed and before any user code runs
/// (the same point as the fs intrinsics capture). Web globals such as
/// `Response` are installed after the `vael.js` shim evaluates, so the
/// shim alone cannot capture them in node-compat mode; this sealed,
/// non-writable/non-configurable carrier is what the lazy http factory
/// reads instead of mutable realm globals at first import.
pub(crate) fn configure_js() -> &'static str {
    static SCRIPT: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();
    SCRIPT.get_or_init(|| {
        Box::leak(
            r#"(() => {
    const ctor = (name) => {
        try {
            const value = globalThis[name];
            return typeof value === "function" ? value : null;
        } catch {
            return null;
        }
    };
    const uncurry = (fn) => Function.prototype.call.bind(fn);
    const getter = (proto, name) => {
        if (!proto) return undefined;
        const descriptor = Object.getOwnPropertyDescriptor(proto, name);
        return descriptor && typeof descriptor.get === "function" ? uncurry(descriptor.get) : undefined;
    };
    const method = (proto, name) =>
        proto && typeof proto[name] === "function" ? uncurry(proto[name]) : undefined;
    const responseCtor = ctor("Response");
    const readableStreamCtor = ctor("ReadableStream");
    const headersCtor = ctor("Headers");
    const readerCtor = ctor("ReadableStreamDefaultReader");
    const boot = Object.create(null);
    boot.Response = responseCtor;
    boot.ReadableStream = readableStreamCtor;
    boot.Headers = headersCtor;
    boot.Reader = readerCtor;
    boot.responseStatusGet = getter(responseCtor && responseCtor.prototype, "status");
    boot.isWebResponse = (value) => {
        // Genuine brand check via the bootstrap-captured status getter:
        // throws for any non-Response receiver, never consults mutable
        // globals or an invokeable `[Symbol.hasInstance]`.
        try {
            if (!boot.responseStatusGet) return false;
            boot.responseStatusGet(value);
            return true;
        } catch {
            return false;
        }
    };
    boot.responseHeadersGet = getter(responseCtor && responseCtor.prototype, "headers");
    boot.responseBodyGet = getter(responseCtor && responseCtor.prototype, "body");
    // NOTE: the private buffered-Response inspector
    // (`inspectWebResponseBody`, from web_fetch.js internals) is
    // deliberately NOT read here and NEVER becomes a property of this
    // boot object or of any global: the web-globals installer hands
    // it to the vael.js bootstrap's private slot, and the lazy
    // `vael:http` factory receives it directly as a private argument.
    boot.responseArrayBuffer = method(responseCtor && responseCtor.prototype, "arrayBuffer");
    boot.headersGet = method(headersCtor && headersCtor.prototype, "get");
    boot.headersForEach = method(headersCtor && headersCtor.prototype, "forEach");
    boot.readableStreamGetReader = method(readableStreamCtor && readableStreamCtor.prototype, "getReader");
    boot.readableStreamCancel = method(readableStreamCtor && readableStreamCtor.prototype, "cancel");
    boot.readerRead = method(readerCtor && readerCtor.prototype, "read");
    boot.readerCancel = method(readerCtor && readerCtor.prototype, "cancel");
    boot.readerReleaseLock = method(readerCtor && readerCtor.prototype, "releaseLock");
    boot.arrayBufferByteLengthGet = getter(ArrayBuffer.prototype, "byteLength");
    boot.setTimeoutFn = typeof setTimeout === "function" ? setTimeout : null;
    boot.clearTimeoutFn = typeof clearTimeout === "function" ? clearTimeout : null;
    // Seal every bootstrap property (the same
    // non-writable/non-configurable shape `Object.freeze` would give
    // assignments). The boot object NEVER carries
    // `inspectWebResponseBody` — not even transiently before the
    // first `vael:http` import.
    for (const bootName of Object.keys(boot)) {
        Object.defineProperty(boot, bootName, {
            value: boot[bootName],
            writable: false,
            configurable: false,
            enumerable: true,
        });
    }
    Object.defineProperty(globalThis, "__vaelHttpBootstrap", {
        value: boot,
        writable: false,
        configurable: false,
        enumerable: false,
    });
})()"#
            .to_owned()
            .into_boxed_str(),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::{
        BudgetedBytes, Bytes, ClientDisconnect, ConnectionDisconnect, DEFAULT_MAX_HEADER_BYTES,
        DEFAULT_RESPONSE_BUDGET_BYTES, HttpBodyBudget, IncomingRequestResource,
        NextRequestRidGuard, OutgoingResponseLimiter, ParsedRange, ResourceCounts,
        ResponseStallState, StaticResolveResult, StaticRoot, WriteDeadlineIo,
        accumulate_header_bytes, bump_write_progress, entity_tag_list_matches, format_http_date,
        if_range_matches, parse_single_range, per_connection_response_budget_limit,
        resolve_static_blocking, sha256_etag, wait_for_stall, write_progress_now_ms,
    };
    use std::io::IoSlice;
    use std::pin::Pin;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::task::{Context, Poll, Waker};
    use std::time::{Duration, UNIX_EPOCH};
    use tokio::io::{AsyncWrite as _, AsyncWriteExt as _};
    use tokio::sync::{Notify, watch};

    /// Deterministic vectored-write sink for the budget-under-stall
    /// test: accepts exactly `allowance` bytes in total, then returns
    /// `Pending` forever until the test reopens the allowance.
    ///
    /// A real loopback `TcpStream` cannot stall deterministically —
    /// Windows loopback buffers absorb far more than Linux's, so a
    /// fixed payload either stalls (Linux) or drains entirely into
    /// kernel buffers (Windows) depending on the OS. This sink stalls
    /// at the same byte count on every OS while exercising the exact
    /// same `WriteDeadlineIo` vectored-write delegation and
    /// `BudgetedBytes` lifetime accounting as the socket version.
    struct StallAfterSink {
        allowance: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    }

    impl StallAfterSink {
        fn take(&self, want: usize) -> usize {
            let left = self.allowance.load(std::sync::atomic::Ordering::SeqCst);
            let n = left.min(want);
            self.allowance
                .store(left - n, std::sync::atomic::Ordering::SeqCst);
            n
        }
    }

    impl tokio::io::AsyncRead for StallAfterSink {
        fn poll_read(
            self: Pin<&mut Self>,
            _cx: &mut Context<'_>,
            _buf: &mut tokio::io::ReadBuf<'_>,
        ) -> Poll<std::io::Result<()>> {
            Poll::Pending
        }
    }

    impl tokio::io::AsyncWrite for StallAfterSink {
        fn poll_write(
            self: Pin<&mut Self>,
            _cx: &mut Context<'_>,
            buf: &[u8],
        ) -> Poll<std::io::Result<usize>> {
            let n = self.take(buf.len());
            if n == 0 {
                Poll::Pending
            } else {
                Poll::Ready(Ok(n))
            }
        }

        fn is_write_vectored(&self) -> bool {
            true
        }

        fn poll_write_vectored(
            self: Pin<&mut Self>,
            _cx: &mut Context<'_>,
            bufs: &[IoSlice<'_>],
        ) -> Poll<std::io::Result<usize>> {
            let want: usize = bufs.iter().map(|buf| buf.len()).sum();
            if want == 0 {
                return Poll::Ready(Ok(0));
            }
            let n = self.take(want);
            if n == 0 {
                Poll::Pending
            } else {
                Poll::Ready(Ok(n))
            }
        }

        fn poll_flush(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
            Poll::Ready(Ok(()))
        }

        fn poll_shutdown(self: Pin<&mut Self>, _cx: &mut Context<'_>) -> Poll<std::io::Result<()>> {
            Poll::Ready(Ok(()))
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn budgeted_bytes_stays_charged_while_vectored_write_is_stalled() {
        let payload_len = 16 * 1024 * 1024;
        let budget = HttpBodyBudget::new(64 * 1024 * 1024);
        let guard = budget.try_acquire(payload_len).expect("budget reservation");
        assert_eq!(
            budget.used.load(std::sync::atomic::Ordering::Acquire),
            payload_len
        );
        let bytes = Bytes::from_owner(BudgetedBytes {
            data: vec![b'x'; payload_len],
            _guard: Some(guard),
            _connection_guard: None,
            stall: None,
        });

        // The sink accepts 64 KiB, then stalls deterministically —
        // no reader, no socket buffers, same behaviour on every OS.
        let allowance = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(64 * 1024));
        let sink = StallAfterSink {
            allowance: std::sync::Arc::clone(&allowance),
        };
        let mut io = WriteDeadlineIo::new(
            sink,
            Duration::from_secs(30),
            ConnectionDisconnect::new(),
            None,
        );
        assert!(
            tokio::io::AsyncWrite::is_write_vectored(&io),
            "vectored writes must delegate to the inner stream"
        );

        // Drive vectored writes (holding the BudgetedBytes owner, exactly as
        // Hyper does with writev enabled) until the sink stalls.
        let mut cx = Context::from_waker(Waker::noop());
        let mut written = 0usize;
        let mut stalled = false;
        loop {
            match Pin::new(&mut io).poll_write_vectored(&mut cx, &[IoSlice::new(&bytes[written..])])
            {
                Poll::Pending => {
                    stalled = true;
                    break;
                }
                Poll::Ready(Ok(0)) => break,
                Poll::Ready(Ok(n)) => {
                    written += n;
                    if written >= payload_len {
                        break;
                    }
                }
                Poll::Ready(Err(err)) => panic!("vectored write failed: {err}"),
            }
        }
        assert!(stalled, "expected the sink to stall at its allowance");
        assert_eq!(written, 64 * 1024, "sink accepted exactly its allowance");
        assert_eq!(
            budget.used.load(std::sync::atomic::Ordering::Acquire),
            payload_len,
            "BudgetedBytes must stay charged while the write is stalled"
        );

        // Reopen the sink, finish the write, then drop the owner: the
        // reservation must be released exactly once.
        allowance.store(usize::MAX, std::sync::atomic::Ordering::SeqCst);
        let mut rest = written;
        while rest < payload_len {
            let n = io.write(&bytes[rest..]).await.expect("draining write");
            assert!(n > 0, "draining write made no progress");
            rest += n;
        }
        io.flush().await.expect("flush after drain");
        drop(bytes);
        assert_eq!(
            budget.used.load(std::sync::atomic::Ordering::Acquire),
            0,
            "reservation must be released once drained and dropped"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn stalled_write_fails_with_connection_aborted_at_write_deadline() {
        // Deterministic stalled-write deadline expiry: the sink
        // accepts nothing and pends forever, so the write can only
        // complete via the 25ms write deadline in `WriteDeadlineIo`.
        // The deadline failure must surface as `ConnectionAborted`
        // and, like any transport error through the wrapper, set the
        // connection-level peer-closed flag and signal the current
        // request's disconnect.
        let allowance = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
        let sink = StallAfterSink { allowance };
        let connection = ConnectionDisconnect::new();
        let disconnect = ClientDisconnect::new();
        connection.register(&disconnect);
        let mut io = WriteDeadlineIo::new(
            sink,
            Duration::from_millis(25),
            std::sync::Arc::clone(&connection),
            None,
        );
        let started = tokio::time::Instant::now();
        let result = tokio::time::timeout(Duration::from_secs(5), io.write(&[b'x'; 1024]))
            .await
            .expect("stalled write must fail at the write deadline, not hang");
        let err = result.expect_err("stalled write past the deadline must fail");
        assert_eq!(
            err.kind(),
            std::io::ErrorKind::ConnectionAborted,
            "write-deadline expiry must be ConnectionAborted, got {err:?}"
        );
        assert!(
            started.elapsed() >= Duration::from_millis(25),
            "write must stall until the 25ms deadline, elapsed: {:?}",
            started.elapsed()
        );
        assert!(
            connection.is_closed(),
            "deadline abort must set the peer-closed flag"
        );
        assert!(
            disconnect.is_disconnected(),
            "deadline abort must signal the current request disconnect"
        );
    }

    #[test]
    fn per_connection_budget_strictly_caps_at_half_the_server_limit() {
        // No oversized bypass: a single response over the cap is rejected
        // even on an otherwise idle connection, so one stalled client can
        // never reserve the whole server budget and starve the others.
        assert_eq!(
            per_connection_response_budget_limit(DEFAULT_RESPONSE_BUDGET_BYTES),
            DEFAULT_RESPONSE_BUDGET_BYTES / 2
        );
        let budget = HttpBodyBudget::new(per_connection_response_budget_limit(
            DEFAULT_RESPONSE_BUDGET_BYTES,
        ));
        let cap = DEFAULT_RESPONSE_BUDGET_BYTES / 2;
        assert!(
            budget.try_acquire(cap + 1).is_none(),
            "oversized single acquire must be rejected even when empty"
        );
        let guard = budget.try_acquire(cap).expect("acquire exactly at the cap");
        assert!(
            budget.try_acquire(1).is_none(),
            "cap reached: nothing more fits"
        );
        drop(guard);
        assert!(
            budget.try_acquire(cap).is_some(),
            "cap-sized acquire fits again after release"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn stall_watchdog_is_an_inactivity_deadline_not_a_lifetime_cap() {
        // Progressing steadily for several `write_timeout`s must NOT abort;
        // only a full timeout with no progress may fire.
        let (stall_abort_tx, mut stall_abort_rx) = watch::channel(false);
        let progress = Arc::new(AtomicU64::new(write_progress_now_ms()));
        let limiter = Arc::new(OutgoingResponseLimiter {
            budget: HttpBodyBudget::new(1024),
            write_timeout: Duration::from_millis(120),
            stall_abort_tx,
            connection: ConnectionDisconnect::new(),
            progress: Arc::clone(&progress),
            watchdog_enabled: true,
        });
        let state = Arc::new(ResponseStallState {
            done: AtomicBool::new(false),
            notify: Notify::new(),
        });
        limiter.arm(Arc::clone(&state));

        let started = tokio::time::Instant::now();
        while started.elapsed() < Duration::from_millis(400) {
            bump_write_progress(&progress);
            tokio::time::sleep(Duration::from_millis(30)).await;
            assert!(
                !*stall_abort_rx.borrow(),
                "steadily-progressing transfer must not be aborted"
            );
            assert!(!state.done.load(Ordering::Acquire));
        }

        // Progress stops: the watchdog fires within a full timeout (plus slack).
        tokio::time::timeout(Duration::from_secs(2), wait_for_stall(&mut stall_abort_rx))
            .await
            .expect("watchdog must fire after a full inactivity timeout");
        assert!(*stall_abort_rx.borrow());
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn connection_disconnect_broadcasts_to_all_multiplexed_streams() {
        // Regression for HTTP/2 multiplexing: registering stream #2
        // must not clobber stream #1's disconnect signal. One peer
        // hangup wakes every registered stream, and a stream
        // registered after the hangup is signalled immediately.
        let connection = ConnectionDisconnect::new();
        let first = ClientDisconnect::new();
        let second = ClientDisconnect::new();
        connection.register(&first);
        connection.register(&second);
        assert!(!first.is_disconnected());
        assert!(!second.is_disconnected());

        let wait_first = tokio::spawn({
            let first = std::sync::Arc::clone(&first);
            async move { first.wait_cancellable(1).await }
        });
        let wait_second = tokio::spawn({
            let second = std::sync::Arc::clone(&second);
            async move { second.wait_cancellable(2).await }
        });
        // Let both waiters register before the broadcast.
        tokio::time::sleep(Duration::from_millis(20)).await;
        connection.signal_all();

        assert!(
            tokio::time::timeout(Duration::from_secs(5), wait_first)
                .await
                .expect("first stream wait must not hang")
                .expect("first stream task")
        );
        assert!(
            tokio::time::timeout(Duration::from_secs(5), wait_second)
                .await
                .expect("second stream wait must not hang")
                .expect("second stream task")
        );
        assert!(first.is_disconnected());
        assert!(second.is_disconnected());
        assert!(connection.is_closed());

        let late = ClientDisconnect::new();
        connection.register(&late);
        assert!(
            late.is_disconnected(),
            "stream registered after hangup must be signalled immediately"
        );
        tokio::time::timeout(
            Duration::from_secs(5),
            std::sync::Arc::clone(&connection).wait_closed(),
        )
        .await
        .expect("wait_closed must resolve on a closed connection");
    }

    #[test]
    fn range_parsing_clamps_huge_offsets_without_u64_overflow() {
        match parse_single_range("bytes=-99999999999999999999", 10) {
            ParsedRange::Satisfiable { start, end } => {
                assert_eq!((start, end), (0, 9));
            }
            _ => panic!("huge suffix must clamp to the full representation"),
        }
        match parse_single_range("bytes=0-99999999999999999999", 10) {
            ParsedRange::Satisfiable { start, end } => {
                assert_eq!((start, end), (0, 9));
            }
            _ => panic!("huge end must clamp to the last byte"),
        }
        match parse_single_range("bytes=5-99999999999999999999", 10) {
            ParsedRange::Satisfiable { start, end } => {
                assert_eq!((start, end), (5, 9));
            }
            _ => panic!("huge end must clamp to the last byte"),
        }
        assert!(matches!(
            parse_single_range("bytes=99999999999999999999-", 10),
            ParsedRange::Unsatisfiable
        ));
        assert!(matches!(
            parse_single_range("bytes=-0", 10),
            ParsedRange::Unsatisfiable
        ));
    }

    #[test]
    fn entity_tag_list_validates_the_entire_list_before_matching() {
        assert!(entity_tag_list_matches("\"abc\"", "\"abc\""));
        assert!(entity_tag_list_matches("\"x\", \"abc\"", "\"abc\""));
        assert!(entity_tag_list_matches("*", "\"abc\""));
        assert!(!entity_tag_list_matches("\"abc\", garbage", "\"abc\""));
        assert!(!entity_tag_list_matches(
            "\"abc\", \"unterminated",
            "\"abc\""
        ));
        assert!(!entity_tag_list_matches("\"abc\" junk", "\"abc\""));
        assert!(!entity_tag_list_matches("\"abc\", *junk", "\"abc\""));
        // RFC 9110 §13.1.2: `*` must be standalone, never mixed with tags.
        assert!(!entity_tag_list_matches("*, \"abc\"", "\"abc\""));
        assert!(!entity_tag_list_matches("\"abc\", *", "\"abc\""));
        assert!(!entity_tag_list_matches("*, *", "\"abc\""));
        // `*` only when the trimmed entire header is exactly "*".
        assert!(entity_tag_list_matches("  *\t", "\"abc\""));
        assert!(!entity_tag_list_matches("*, ", "\"abc\""));
        assert!(!entity_tag_list_matches(", *", "\"abc\""));
        assert!(!entity_tag_list_matches(",*", "\"abc\""));
        assert!(!entity_tag_list_matches("* , \"abc\"", "\"abc\""));
        // obs-text bytes (%x80-FF) are legitimate etagc (RFC 9110 §8.8.3).
        assert!(entity_tag_list_matches(
            "\"\u{85}\u{f0}\"",
            "\"\u{85}\u{f0}\""
        ));
        assert!(entity_tag_list_matches(
            "\"\u{80}abc\u{ff}\"",
            "\"\u{80}abc\u{ff}\""
        ));
        // RFC 9110 §8.8.3: weak prefix is case-sensitive uppercase `W/`.
        assert!(entity_tag_list_matches("W/\"abc\"", "\"abc\""));
        assert!(!entity_tag_list_matches("w/\"abc\"", "\"abc\""));
        // Quoted `*`/`,` are data, not list syntax.
        assert!(entity_tag_list_matches("\"a,*\"", "\"a,*\""));
        assert!(entity_tag_list_matches("\"x\", \"a,*\"", "\"a,*\""));
        assert!(!entity_tag_list_matches("*, \"a\"", "\"a\""));
        assert!(entity_tag_list_matches("\"*\"", "\"*\""));
        assert!(entity_tag_list_matches("\"x\", \"*\"", "\"*\""));
        assert!(!entity_tag_list_matches("\"*\", *", "\"*\""));
    }

    #[test]
    fn if_range_http_date_matches_only_on_exact_last_modified() {
        let modified = UNIX_EPOCH + Duration::from_secs(1_700_000_000);
        let exact = format_http_date(modified).expect("date");
        let one_later = format_http_date(modified + Duration::from_secs(1)).expect("date");
        let ten_later = format_http_date(modified + Duration::from_secs(10)).expect("date");
        let one_earlier = format_http_date(modified - Duration::from_secs(1)).expect("date");
        // HTTP-date validators NEVER match (RFC 9110 §8.8.2.2 strong
        // comparison cannot be proven from a second-resolution date):
        // even an exact Last-Modified date safely falls back to a
        // full 200. Only a strong ETag matches.
        assert!(!if_range_matches(&exact, "\"etag\"", Some(modified)));
        let recent = std::time::SystemTime::now() - Duration::from_secs(10);
        let recent_exact = format_http_date(recent).expect("date");
        assert!(!if_range_matches(&recent_exact, "\"etag\"", Some(recent)));
        assert!(!if_range_matches(&one_later, "\"etag\"", Some(modified)));
        assert!(!if_range_matches(&ten_later, "\"etag\"", Some(modified)));
        assert!(!if_range_matches(&one_earlier, "\"etag\"", Some(modified)));
        assert!(if_range_matches("\"etag\"", "\"etag\"", Some(modified)));
        assert!(!if_range_matches("\"stale\"", "\"etag\"", Some(modified)));
        assert!(!if_range_matches("W/\"etag\"", "\"etag\"", Some(modified)));
        // Present-but-empty If-Range never matches (serves full 200).
        assert!(!if_range_matches("", "\"etag\"", Some(modified)));
        assert!(!if_range_matches("  \t ", "\"etag\"", Some(modified)));
        // ASCII OWS-only trimming: preserved Latin-1 obs-text (U+00A0 NBSP,
        // U+0085 NEL) must NOT be stripped into a matching validator.
        assert!(!if_range_matches(
            "\u{00a0}\"etag\"",
            "\"etag\"",
            Some(modified)
        ));
        assert!(!if_range_matches(
            "\"etag\"\u{0085}",
            "\"etag\"",
            Some(modified)
        ));
        assert!(if_range_matches(
            " \t\"etag\"\t ",
            "\"etag\"",
            Some(modified)
        ));
        // Sub-second age: 59.5s old is NOT >= 60s even when whole-second
        // truncation would say otherwise.
        let now = std::time::SystemTime::now();
        let almost = now - Duration::from_millis(59_500);
        let almost_date = format_http_date(almost).expect("date");
        // Date truncated to the file's second matches exactly, but age < 60s.
        assert!(!if_range_matches(&almost_date, "\"etag\"", Some(almost)));
    }

    #[test]
    fn header_size_accounting_uses_wire_bytes_for_obs_text() {
        // A header whose wire size (name + raw value bytes) sits just under
        // the 64 KiB ceiling must NOT trip 431: each obs-text byte counts
        // once, even though its Latin-1 decoding is 2 UTF-8 bytes.
        let name = "x-obs-text";
        let raw_len = DEFAULT_MAX_HEADER_BYTES - name.len() - 16;
        let raw_bytes = vec![0xE9u8; raw_len];
        let latin1: String = raw_bytes.iter().map(|&b| b as char).collect();
        assert_eq!(latin1.len(), raw_len * 2);
        let total = accumulate_header_bytes(0, name.len(), raw_bytes.len());
        assert_eq!(total, name.len() + raw_len);
        assert!(total <= DEFAULT_MAX_HEADER_BYTES);
        // The old (buggy) Latin-1-length accounting would have exceeded the
        // ceiling at half this wire size.
        let buggy_total = name.len() + latin1.len();
        assert!(buggy_total > DEFAULT_MAX_HEADER_BYTES);
        // One wire byte past the ceiling still trips the limit.
        let over = accumulate_header_bytes(total, 0, 17);
        assert!(over > DEFAULT_MAX_HEADER_BYTES);
    }

    #[test]
    fn static_if_range_stale_validator_ignores_unsatisfiable_range() {
        let dir = tempfile::tempdir().expect("temp dir");
        std::fs::write(dir.path().join("f.txt"), b"hello world").expect("write static file");
        let root = StaticRoot::open(dir.path()).expect("open root");
        let budget = HttpBodyBudget::new(DEFAULT_RESPONSE_BUDGET_BYTES);
        let permit = || {
            std::sync::Arc::new(tokio::sync::Semaphore::new(16))
                .try_acquire_owned()
                .expect("static I/O permit")
        };

        // Stale If-Range + unsatisfiable Range -> full 200 (RFC 9110 13.1.5),
        // and the served ETag is the SHA-256 of the exact served bytes.
        let result = resolve_static_blocking(
            &root,
            "f.txt",
            None,
            false,
            false,
            "",
            "",
            "bytes=9999-10000",
            Some("\"stale-etag\""),
            &budget,
            permit(),
        );
        match result {
            StaticResolveResult::File {
                status, body, etag, ..
            } => {
                assert_eq!(status, 200);
                assert_eq!(body, b"hello world");
                assert_eq!(etag, sha256_etag(b"hello world"));
            }
            _ => panic!("stale If-Range must yield a full 200 response"),
        }

        // An HTTP-date If-Range exactly equal to Last-Modified NEVER
        // applies the Range (RFC 9110 §8.8.2.2: a second-resolution
        // date cannot prove strong uniqueness — the file may have
        // been written twice within that second): the safe fallback
        // is a full 200. A LATER date (mtime + 10s) likewise yields a
        // full 200. Only a strong ETag If-Range serves 206.
        let modified = std::fs::metadata(dir.path().join("f.txt"))
            .expect("metadata")
            .modified()
            .expect("modified");
        let same_second = format_http_date(modified).expect("date");
        let ten_later = format_http_date(modified + Duration::from_secs(10)).expect("date");

        let result = resolve_static_blocking(
            &root,
            "f.txt",
            None,
            false,
            false,
            "",
            "",
            "bytes=0-4",
            Some(same_second.as_str()),
            &budget,
            permit(),
        );
        match result {
            StaticResolveResult::File { status, body, .. } => {
                assert_eq!(status, 200, "date If-Range must fall back to full 200");
                assert_eq!(body, b"hello world");
            }
            _ => panic!("exact If-Range date must resolve as full 200"),
        }

        // Strong-ETag If-Range exactly matching the current ETag
        // applies the Range -> 206.
        let result = resolve_static_blocking(
            &root,
            "f.txt",
            None,
            false,
            false,
            "",
            "",
            "bytes=0-4",
            Some(sha256_etag(b"hello world").as_str()),
            &budget,
            permit(),
        );
        match result {
            StaticResolveResult::File { status, body, .. } => {
                assert_eq!(status, 206, "strong ETag If-Range must serve 206");
                assert_eq!(body, b"hello");
            }
            _ => panic!("strong ETag If-Range must resolve as 206"),
        }

        // Later If-Range date (mtime + 10s) NEVER matches: full 200, not 206.
        let result = resolve_static_blocking(
            &root,
            "f.txt",
            None,
            false,
            false,
            "",
            "",
            "bytes=0-4",
            Some(ten_later.as_str()),
            &budget,
            permit(),
        );
        match result {
            StaticResolveResult::File { status, body, .. } => {
                assert_eq!(status, 200);
                assert_eq!(body, b"hello world");
            }
            _ => panic!("later If-Range date must serve the full 200"),
        }
    }

    #[test]
    fn static_empty_if_range_serves_full_200_not_206() {
        let dir = tempfile::tempdir().expect("temp dir");
        std::fs::write(dir.path().join("f.txt"), b"hello world").expect("write static file");
        let root = StaticRoot::open(dir.path()).expect("open root");
        let budget = HttpBodyBudget::new(DEFAULT_RESPONSE_BUDGET_BYTES);
        let permit = || {
            std::sync::Arc::new(tokio::sync::Semaphore::new(16))
                .try_acquire_owned()
                .expect("static I/O permit")
        };
        // Present-but-empty If-Range -> invalid validator -> full 200.
        let result = resolve_static_blocking(
            &root,
            "f.txt",
            None,
            false,
            false,
            "",
            "",
            "bytes=0-4",
            Some(""),
            &budget,
            permit(),
        );
        match result {
            StaticResolveResult::File { status, body, .. } => {
                assert_eq!(status, 200);
                assert_eq!(body, b"hello world");
            }
            _ => panic!("empty If-Range must serve full 200"),
        }
        // Absent If-Range (None) -> range applies -> 206.
        let result = resolve_static_blocking(
            &root,
            "f.txt",
            None,
            false,
            false,
            "",
            "",
            "bytes=0-4",
            None,
            &budget,
            permit(),
        );
        match result {
            StaticResolveResult::File { status, body, .. } => {
                assert_eq!(status, 206);
                assert_eq!(body, b"hello");
            }
            _ => panic!("absent If-Range must apply the range"),
        }
    }

    #[test]
    fn static_root_rejects_symlink_and_fifo_components() {
        let dir = tempfile::tempdir().expect("temp dir");
        let real = dir.path().join("real.txt");
        std::fs::write(&real, b"hello").expect("write real");

        let root = StaticRoot::open(dir.path()).expect("open root");
        assert_eq!(
            root.open_file("real.txt", None, false, 1024)
                .expect("file")
                .size,
            5
        );

        #[cfg(unix)]
        {
            let link = dir.path().join("link.txt");
            std::os::unix::fs::symlink(&real, &link).expect("symlink");
            let err = root
                .open_file("link.txt", None, false, 1024)
                .expect_err("symlink must be rejected");
            assert_eq!(err.kind(), std::io::ErrorKind::InvalidInput);
        }
    }

    /// Regression: when converting a claimed request to V8 fails, its
    /// registered RID (pending-request slot + request budget guard)
    /// must be removed instead of leaking. Both the explicit cleanup
    /// path and the drop path (early-return unwind) must release it;
    /// a disarmed guard (successful conversion) must leave it alone.
    #[test]
    fn next_request_rid_guard_cleans_up_on_conversion_failure() {
        use std::cell::RefCell;
        use std::rc::Rc;
        use std::sync::Arc;

        fn register_claimed_request(
            state: &Rc<RefCell<deno_core::OpState>>,
            counts: &Arc<ResourceCounts>,
            budget: &Arc<HttpBodyBudget>,
        ) -> (
            deno_core::ResourceId,
            tokio::sync::oneshot::Receiver<super::HttpResponseData>,
        ) {
            let (resp_tx, resp_rx) = tokio::sync::oneshot::channel();
            counts
                .pending_requests
                .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let rid = state
                .borrow_mut()
                .resource_table
                .add(IncomingRequestResource {
                    is_head: false,
                    data: RefCell::new(None),
                    resp_tx: RefCell::new(Some(resp_tx)),
                    counts: Arc::clone(counts),
                    _request_guard: RefCell::new(budget.try_acquire(10)),
                    response_budget: Arc::clone(budget),
                    preset_response_guard: RefCell::new(None),
                    disconnect: ClientDisconnect::new(),
                    connection: ConnectionDisconnect::new(),
                });
            (rid, resp_rx)
        }

        let state = Rc::new(RefCell::new(deno_core::OpState::new(None)));
        let counts = Arc::new(ResourceCounts {
            routers: std::sync::atomic::AtomicUsize::new(0),
            servers: std::sync::atomic::AtomicUsize::new(0),
            pending_requests: std::sync::atomic::AtomicUsize::new(0),
        });
        let budget = HttpBodyBudget::new(1024);

        // Explicit cleanup (the `bytes_to_v8` failure branch).
        let (rid, mut resp_rx) = register_claimed_request(&state, &counts, &budget);
        assert_eq!(budget.used.load(std::sync::atomic::Ordering::SeqCst), 10);
        let mut guard = NextRequestRidGuard::new(Rc::clone(&state), rid);
        guard.cleanup();
        assert!(
            state
                .borrow()
                .resource_table
                .get::<IncomingRequestResource>(rid)
                .is_err(),
            "cleanup must remove the claimed request resource"
        );
        assert_eq!(
            counts
                .pending_requests
                .load(std::sync::atomic::Ordering::SeqCst),
            0,
            "cleanup must release the pending-request slot"
        );
        assert_eq!(
            budget.used.load(std::sync::atomic::Ordering::SeqCst),
            0,
            "cleanup must release the request budget guard"
        );
        assert!(
            matches!(
                resp_rx.try_recv(),
                Err(tokio::sync::oneshot::error::TryRecvError::Closed)
            ),
            "cleanup must drop the response channel"
        );

        // Drop without disarm (any other early error return) cleans up too.
        let (rid, _resp_rx) = register_claimed_request(&state, &counts, &budget);
        drop(NextRequestRidGuard::new(Rc::clone(&state), rid));
        assert!(
            state
                .borrow()
                .resource_table
                .get::<IncomingRequestResource>(rid)
                .is_err(),
            "dropping an armed guard must remove the resource"
        );
        assert_eq!(
            counts
                .pending_requests
                .load(std::sync::atomic::Ordering::SeqCst),
            0
        );
        assert_eq!(budget.used.load(std::sync::atomic::Ordering::SeqCst), 0);

        // Disarmed (successful conversion): the resource stays for JS.
        let (rid, _resp_rx) = register_claimed_request(&state, &counts, &budget);
        let mut guard = NextRequestRidGuard::new(Rc::clone(&state), rid);
        guard.disarm();
        drop(guard);
        assert!(
            state
                .borrow()
                .resource_table
                .get::<IncomingRequestResource>(rid)
                .is_ok(),
            "disarmed guard must leave the resource registered"
        );
        let _ = state
            .borrow_mut()
            .resource_table
            .take::<IncomingRequestResource>(rid);
        assert_eq!(
            counts
                .pending_requests
                .load(std::sync::atomic::Ordering::SeqCst),
            0
        );
    }
}
