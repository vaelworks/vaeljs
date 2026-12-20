//! Runtime `net` permission enforcement on the V8 engine: paired
//! `vael:fetch` / global `fetch`, `node:dns`, `node:net`, `node:http`,
//! `WebSocket`, `node:http2`, `node:dgram`, `node:quic`, and
//! `vael:http` checks against local ephemeral servers with atomic hit
//! counters proving that a denied effect never reaches the peer.
//!
//! The Lite twin of this suite is
//! `vaeljs-lite-core/tests/permissions_net.rs` (minus `vael:http`,
//! which is V8-only). Tests are feature-gated on the exact features
//! their guest imports need so the file still compiles under
//! `--no-default-features`.

#![cfg(any(feature = "node-compat", feature = "vael-http"))]

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, UdpSocket};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;
#[cfg(feature = "vael-http")]
use std::time::Instant;

use vaeljs_core::permissions::{PermissionEngine, PermissionPolicy, parse_cli_permission_flag};
use vaeljs_core::{Runtime, RuntimeOptions};

fn scoped_engine(flags: &[String]) -> PermissionEngine {
    let base = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("/"));
    let mut policy = PermissionPolicy::deny_all();
    for flag in flags {
        let rule = parse_cli_permission_flag(flag, &base).expect("valid permission flag");
        policy = policy.with_rule(rule).expect("rule within bounds");
    }
    PermissionEngine::builder(policy)
        .with_revocation(true)
        .build()
}

fn run_scoped(source: &str, flags: &[String]) {
    let engine = scoped_engine(flags);
    let runtime = Runtime::with_options(RuntimeOptions::new().with_permissions(engine));
    runtime
        .expect("runtime with scoped permissions")
        .run_source("permissions-net-test.js", source)
        .expect("permission script succeeds");
}

fn flags(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

/// Canonical temp root with any Windows verbatim (`\\?\`) prefix
/// stripped, matching the paths permission selectors are built
/// from on every platform (reviewer R1 #5).
fn canonical_temp_root(path: &std::path::Path) -> PathBuf {
    let canonical = std::fs::canonicalize(path).expect("canonical temp dir");
    let text = canonical.to_string_lossy();
    for (verbatim, replacement) in [
        (r"\\?\UNC\", r"\\"),
        ("//?/UNC/", "//"),
        (r"\\?\", ""),
        ("//?/", ""),
    ] {
        if let Some(rest) = text.strip_prefix(verbatim) {
            return PathBuf::from(format!("{replacement}{rest}"));
        }
    }
    canonical
}

/// Polling TCP server counting accepted connections; answers HTTP
/// itself when `respond` is set (optionally with a redirect).
struct CountingServer {
    addr: SocketAddr,
    hits: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl CountingServer {
    fn start(respond: Option<u16>) -> Self {
        // `respond = Some(status)`: answer every request with that
        // status and body "hello". `None`: redirect to /elsewhere
        // is handled by the caller via Redirect mode below.
        Self::start_mode(respond.map(Mode::Status).unwrap_or(Mode::Status(200)))
    }

    #[cfg(feature = "vael-fetch")]
    fn start_redirect(target: String) -> Self {
        Self::start_mode(Mode::Redirect(target))
    }

    fn start_mode(mode: Mode) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind counting server");
        listener.set_nonblocking(true).expect("nonblocking");
        let addr = listener.local_addr().expect("local addr");
        let hits = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let hits_c = Arc::clone(&hits);
        let stop_c = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            while !stop_c.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        hits_c.fetch_add(1, Ordering::Relaxed);
                        // Per-connection thread: the bounded drain
                        // below must never head-of-line block the
                        // accept loop (a following sequential fetch
                        // would otherwise stall behind it).
                        let mode_c = mode.clone();
                        std::thread::spawn(move || {
                            // Accepted sockets on Windows inherit the
                            // listener's non-blocking mode: reads would
                            // return `WouldBlock` instantly, leaving the
                            // request unread and the close a TCP RST the
                            // client sees as a network I/O error. Force
                            // blocking mode explicitly on every platform.
                            let _ = stream.set_nonblocking(false);
                            let _ = stream.set_nodelay(true);
                            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
                            // Read until the full header block arrives:
                            // a single read may return partial headers,
                            // and closing with unread data still queued
                            // makes Windows send a TCP RST that the
                            // client sees as a network I/O error.
                            let mut request = Vec::new();
                            let mut buf = [0u8; 4096];
                            loop {
                                match stream.read(&mut buf) {
                                    Ok(0) => break,
                                    Ok(n) => {
                                        request.extend_from_slice(&buf[..n]);
                                        if request.windows(4).any(|w| w == b"\r\n\r\n".as_slice())
                                            || request.windows(2).any(|w| w == b"\n\n".as_slice())
                                            || request.len() > 64 * 1024
                                        {
                                            break;
                                        }
                                    }
                                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {
                                        continue;
                                    }
                                    Err(_) => break,
                                }
                            }
                            let response = match &mode_c {
                                Mode::Status(status) => format!(
                                    "HTTP/1.1 {status} OK\r\nContent-Length: 5\r\nConnection: close\r\n\r\nhello"
                                ),
                                #[cfg(feature = "vael-fetch")]
                                Mode::Redirect(target) => format!(
                                    "HTTP/1.1 302 Found\r\nLocation: {target}\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                                ),
                            };
                            let _ = stream.write_all(response.as_bytes());
                            let _ = stream.flush();
                            let _ = stream.shutdown(std::net::Shutdown::Write);
                            // Drain until peer EOF (bounded) so the
                            // close cannot RST away the response on
                            // Windows when the client sent trailing
                            // bytes we have not consumed.
                            let _ = stream.set_read_timeout(Some(Duration::from_millis(250)));
                            loop {
                                match stream.read(&mut buf) {
                                    Ok(0) => break,
                                    Ok(_) => continue,
                                    Err(_) => break,
                                }
                            }
                        });
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        });
        Self {
            addr,
            hits,
            stop,
            handle: Some(handle),
        }
    }

    fn hits(&self) -> usize {
        self.hits.load(Ordering::Relaxed)
    }

    #[cfg(feature = "vael-fetch")]
    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.addr.port())
    }
}

#[derive(Clone)]
enum Mode {
    Status(u16),
    #[cfg(feature = "vael-fetch")]
    Redirect(String),
}

impl Drop for CountingServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

/// UDP socket counting received datagrams on a background thread.
struct UdpCounter {
    addr: SocketAddr,
    packets: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

impl UdpCounter {
    fn start() -> Self {
        let socket = UdpSocket::bind("127.0.0.1:0").expect("bind udp counter");
        socket
            .set_read_timeout(Some(Duration::from_millis(50)))
            .expect("read timeout");
        let addr = socket.local_addr().expect("local addr");
        let packets = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let packets_c = Arc::clone(&packets);
        let stop_c = Arc::clone(&stop);
        let handle = std::thread::spawn(move || {
            let mut buf = [0u8; 2048];
            while !stop_c.load(Ordering::Relaxed) {
                if socket.recv_from(&mut buf).is_ok() {
                    packets_c.fetch_add(1, Ordering::Relaxed);
                }
            }
        });
        Self {
            addr,
            packets,
            stop,
            handle: Some(handle),
        }
    }

    fn packets(&self) -> usize {
        self.packets.load(Ordering::Relaxed)
    }
}

impl Drop for UdpCounter {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(feature = "vael-http")]
fn wait_until(timeout: Duration, condition: impl Fn() -> bool) {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if condition() {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(condition(), "condition not met within {timeout:?}");
}

// ---------------------------------------------------------------------------
// vael:fetch + global fetch
// ---------------------------------------------------------------------------

#[cfg(all(feature = "vael-fetch", feature = "node-compat"))]
#[test]
fn fetch_host_cidr_and_redirect_enforcement() {
    let server = CountingServer::start(Some(200));
    let other = CountingServer::start(Some(200));
    let url = server.url("/hello");

    // Allowed: literal-IP connect grant (all ports), SSRF relaxed by
    // the guest option exactly as production callers do for loopback
    // test servers; the permission layer is what gates here.
    run_scoped(
        &format!(
            r#"
import {{ fetchSync, fetch }} from "vael:fetch";
function assert(cond, msg) {{ if (!cond) throw new Error("assertion failed: " + msg); }}
const r1 = fetchSync({url:?}, {{ allowPrivateIps: true }});
assert(r1.status === 200 && r1.text() === "hello", "vael fetchSync allowed");
const r2 = await fetch({url:?}, {{ allowPrivateIps: true }});
assert(r2.status === 200 && (await r2.text()) === "hello", "vael fetch allowed");
const r3 = await globalThis.fetch({url:?});
assert(r3.status === 200 && (await r3.text()) === "hello", "global fetch allowed");
"#
        ),
        &flags(&["--allow-net=connect@host:127.0.0.1"]),
    );
    let after_allowed = server.hits();
    assert!(
        after_allowed >= 2,
        "allowed fetches reached server: {after_allowed}"
    );

    // Denied by missing connect grant (dns-only policy): zero hits.
    run_scoped(
        &format!(
            r#"
import {{ fetchSync }} from "vael:fetch";
function assert(cond, msg) {{ if (!cond) throw new Error("assertion failed: " + msg); }}
let code1 = null;
try {{ fetchSync({url:?}, {{ allowPrivateIps: true }}); }} catch (e) {{ code1 = e.code; }}
assert(code1 === "VAEL_PERMISSION_DENIED", "vael fetchSync denied code, got " + code1);
let code2 = null;
try {{ await globalThis.fetch({url:?}); }} catch (e) {{ code2 = e.code; assert(e instanceof TypeError, "global fetch denial is TypeError"); }}
assert(code2 === "VAEL_PERMISSION_DENIED", "global fetch denied code, got " + code2);
"#
        ),
        &flags(&["--allow-net=dns@name:localhost"]),
    );
    assert_eq!(
        server.hits(),
        after_allowed,
        "denied fetches must not connect"
    );

    // Denied by CIDR veto overriding the host allow.
    run_scoped(
        &format!(
            r#"
import {{ fetchSync }} from "vael:fetch";
function assert(cond, msg) {{ if (!cond) throw new Error("assertion failed: " + msg); }}
let code = null;
try {{ fetchSync({url:?}, {{ allowPrivateIps: true }}); }} catch (e) {{ code = e.code; }}
assert(code === "VAEL_PERMISSION_DENIED", "cidr deny wins, got " + code);
"#
        ),
        &flags(&[
            "--allow-net=connect@host:127.0.0.1",
            "--deny-net=connect@cidr:127.0.0.0/8",
        ]),
    );
    assert_eq!(
        server.hits(),
        after_allowed,
        "cidr-denied fetch must not connect"
    );

    // Redirect: first hop granted by exact port, redirect target not.
    let redirector = CountingServer::start_redirect(other.url("/target"));
    let before_other = other.hits();
    run_scoped(
        &format!(
            r#"
import {{ fetchSync }} from "vael:fetch";
function assert(cond, msg) {{ if (!cond) throw new Error("assertion failed: " + msg); }}
let code = null;
try {{ fetchSync({:?}, {{ allowPrivateIps: true }}); }} catch (e) {{ code = e.code; }}
assert(code === "VAEL_PERMISSION_DENIED", "redirect target denied, got " + code);
"#,
            redirector.url("/redir")
        ),
        &flags(&[&format!(
            "--allow-net=connect@host:127.0.0.1:{}",
            redirector.addr.port()
        )]),
    );
    assert_eq!(
        other.hits(),
        before_other,
        "redirect target must receive 0 requests"
    );
    assert!(redirector.hits() >= 1, "first hop was served");
}

#[cfg(all(feature = "vael-fetch", feature = "node-compat"))]
#[test]
fn fetch_download_destination_check() {
    use std::fs;
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(dir.path());
    let out = root.join("out");
    let secret = root.join("secret");
    fs::create_dir_all(&out).expect("out dir");
    fs::create_dir_all(&secret).expect("secret dir");
    // Re-canonicalize the leaf dirs (macOS TMPDIR may sit behind
    // /var -> /private/var) so grant selectors and the guest
    // destination path spell the same canonical tree.
    let out = canonical_temp_root(&out);
    let secret = canonical_temp_root(&secret);
    let server = CountingServer::start(Some(200));
    let url = server.url("/file");
    let dest_ok = out.join("file.txt");
    let dest_bad = secret.join("file.txt");

    // Windows checked mode fails closed for every fs effect
    // (Phase 3 contract): the download is denied up front.
    if cfg!(windows) {
        run_scoped(
            &format!(
                r#"
import {{ downloadSync }} from "vael:fetch";
function assert(cond, msg) {{ if (!cond) throw new Error("assertion failed: " + msg); }}
let code = null;
try {{ downloadSync({url:?}, {dest:?}, {{ allowPrivateIps: true }}); }} catch (e) {{ code = e.code; }}
assert(code === "VAEL_PERMISSION_DENIED", "windows checked download denied, got " + code);
"#,
                dest = dest_ok.to_string_lossy()
            ),
            &flags(&[
                "--allow-net=connect@host:127.0.0.1",
                &format!("--allow-fs=write@tree:{}", out.display()),
            ]),
        );
        assert!(!dest_ok.exists(), "windows denied download must not write");
        return;
    }

    run_scoped(
        &format!(
            r#"
import {{ downloadSync }} from "vael:fetch";
function assert(cond, msg) {{ if (!cond) throw new Error("assertion failed: " + msg); }}
const res = downloadSync({url:?}, {dest:?}, {{ allowPrivateIps: true }});
assert(res.bytesWritten === 5, "download wrote body");
"#,
            dest = dest_ok.to_string_lossy()
        ),
        &flags(&[
            "--allow-net=connect@host:127.0.0.1",
            &format!("--allow-fs=write@tree:{}", out.display()),
        ]),
    );
    assert_eq!(
        fs::read_to_string(&dest_ok).expect("downloaded file"),
        "hello"
    );
    let hits_after_ok = server.hits();

    run_scoped(
        &format!(
            r#"
import {{ downloadSync }} from "vael:fetch";
function assert(cond, msg) {{ if (!cond) throw new Error("assertion failed: " + msg); }}
let code = null;
try {{ downloadSync({url:?}, {dest:?}, {{ allowPrivateIps: true }}); }} catch (e) {{ code = e.code; }}
assert(code === "VAEL_PERMISSION_DENIED", "download dest denied, got " + code);
"#,
            dest = dest_bad.to_string_lossy()
        ),
        &flags(&[
            "--allow-net=connect@host:127.0.0.1",
            &format!("--allow-fs=write@tree:{}", out.display()),
        ]),
    );
    assert!(!dest_bad.exists(), "denied download must not write");
    assert_eq!(
        server.hits(),
        hits_after_ok,
        "denied download must not fetch"
    );
}

// ---------------------------------------------------------------------------
// node:dns
// ---------------------------------------------------------------------------

#[cfg(feature = "node-compat")]
#[test]
fn dns_lookup_enforcement() {
    run_scoped(
        r#"
import dns from "node:dns/promises";
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
const rows = await dns.lookup("localhost");
assert(rows.address === "127.0.0.1" || rows.address === "::1", "localhost resolved: " + JSON.stringify(rows));
const svc = await dns.lookupService("127.0.0.1", 80);
assert(typeof svc.hostname === "string" && svc.hostname.length > 0, "lookupService allowed: " + JSON.stringify(svc));
"#,
        &flags(&[
            "--allow-net=dns@name:localhost",
            "--allow-net=dns@name:127.0.0.1",
        ]),
    );

    run_scoped(
        r#"
import dns from "node:dns/promises";
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
let code = null;
try { await dns.lookup("localhost"); } catch (e) { code = e.code; }
assert(code === "ERR_ACCESS_DENIED", "dns lookup denied, got " + code);
let code2 = null;
try { await dns.lookupService("127.0.0.1", 80); } catch (e) { code2 = e.code; }
assert(code2 === "ERR_ACCESS_DENIED", "lookupService denied, got " + code2);
"#,
        &flags(&[]),
    );
}

// ---------------------------------------------------------------------------
// node:net (TCP client/server, accept, revoke, Unix IPC)
// ---------------------------------------------------------------------------

#[cfg(feature = "node-compat")]
#[test]
fn net_tcp_listen_connect_accept_enforcement() {
    // Allowed end-to-end echo.
    run_scoped(
        r#"
import net from "node:net";
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
const server = net.createServer((sock) => {
  sock.on("data", (d) => sock.write(d));
});
await new Promise((res, rej) => { server.once("error", rej); server.listen(0, "127.0.0.1", res); });
const port = server.address().port;
const client = net.connect(port, "127.0.0.1", () => client.write("ping"));
const received = await new Promise((res, rej) => {
  client.once("error", rej);
  client.on("data", (d) => res(d.toString()));
});
assert(received === "ping", "echo round trip");
client.destroy();
await new Promise((res) => server.close(res));
"#,
        &flags(&[
            "--allow-net=listen,accept@host:127.0.0.1",
            "--allow-net=connect@host:127.0.0.1",
        ]),
    );

    // Denied listen: no listen grant.
    run_scoped(
        r#"
import net from "node:net";
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
const server = net.createServer(() => {});
const err = await new Promise((res) => {
  server.once("error", res);
  server.listen(0, "127.0.0.1", () => res(null));
});
assert(err && err.code === "ERR_ACCESS_DENIED", "listen denied, got " + (err && err.code));
"#,
        &flags(&["--allow-net=connect@host:127.0.0.1"]),
    );

    // Denied connect: no connect grant; server must see zero hits.
    let server = CountingServer::start(Some(200));
    run_scoped(
        &format!(
            r#"
import net from "node:net";
function assert(cond, msg) {{ if (!cond) throw new Error("assertion failed: " + msg); }}
const err = await new Promise((res) => {{
  const c = net.connect({}, "127.0.0.1");
  c.once("error", res);
  c.once("connect", () => res(null));
}});
assert(err && err.code === "ERR_ACCESS_DENIED", "connect denied, got " + (err && err.code));
"#,
            server.addr.port()
        ),
        &flags(&[]),
    );
    assert_eq!(server.hits(), 0, "denied connect must not reach server");

    // Denied accept: listen+connect granted, accept withheld. The
    // client connects at TCP level but the server never admits it.
    run_scoped(
        r#"
import net from "node:net";
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
let connections = 0;
const server = net.createServer(() => { connections++; });
await new Promise((res, rej) => { server.once("error", rej); server.listen(0, "127.0.0.1", res); });
const port = server.address().port;
const client = net.connect(port, "127.0.0.1");
client.on("error", () => {});
await new Promise((res) => setTimeout(res, 600));
assert(connections === 0, "denied accept must not admit, got " + connections);
client.destroy();
await new Promise((res) => server.close(res));
"#,
        &flags(&[
            "--allow-net=listen@host:127.0.0.1",
            "--allow-net=connect@host:127.0.0.1",
        ]),
    );

    // Post-revoke denial of new accepts.
    run_scoped(
        r#"
import net from "node:net";
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
let connections = 0;
const server = net.createServer((s) => { connections++; s.on("error", () => {}); });
await new Promise((res, rej) => { server.once("error", rej); server.listen(0, "127.0.0.1", res); });
const port = server.address().port;
async function connectOnce() {
  const c = net.connect(port, "127.0.0.1");
  c.on("error", () => {});
  await new Promise((res) => setTimeout(res, 300));
  c.destroy();
}
await connectOnce();
assert(connections === 1, "first accept admitted, got " + connections);
Vael.permissions.revokeSync({ domain: "net", verb: "accept" });
await connectOnce();
assert(connections === 1, "post-revoke accept denied, got " + connections);
await new Promise((res) => server.close(res));
"#,
        &flags(&[
            "--allow-net=listen,accept@host:127.0.0.1",
            "--allow-net=connect@host:127.0.0.1",
        ]),
    );
}

#[cfg(all(unix, feature = "node-compat"))]
#[test]
fn net_unix_ipc_enforcement() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(dir.path());
    let sock_path = root.join("test.sock");
    let sock = sock_path.to_string_lossy().into_owned();

    run_scoped(
        &format!(
            r#"
import net from "node:net";
function assert(cond, msg) {{ if (!cond) throw new Error("assertion failed: " + msg); }}
const server = net.createServer((s) => {{ s.on("data", (d) => s.write(d)); s.on("error", () => {{}}); }});
await new Promise((res, rej) => {{ server.once("error", rej); server.listen({sock:?}, res); }});
const uclient = net.connect({sock:?}, () => uclient.write("ipc-ping"));
const received = await new Promise((res, rej) => {{
  uclient.once("error", rej);
  uclient.on("data", (d) => res(d.toString()));
}});
assert(received === "ipc-ping", "unix echo");
uclient.destroy();
await new Promise((res) => server.close(res));
"#
        ),
        &flags(&[
            &format!("--allow-net=ipc@ipc:{sock}"),
            &format!("--allow-fs=read,write@path:{sock}"),
        ]),
    );

    run_scoped(
        &format!(
            r#"
import net from "node:net";
function assert(cond, msg) {{ if (!cond) throw new Error("assertion failed: " + msg); }}
const server = net.createServer(() => {{}});
const err = await new Promise((res) => {{
  server.once("error", res);
  server.listen({sock:?}, () => res(null));
}});
assert(err && err.code === "ERR_ACCESS_DENIED", "unix listen denied, got " + (err && err.code));
"#
        ),
        &flags(&[]),
    );
    assert!(
        !sock_path.exists(),
        "denied unix listen must not create socket file"
    );
}

// ---------------------------------------------------------------------------
// node:http client + server
// ---------------------------------------------------------------------------

#[cfg(feature = "node-compat")]
#[test]
fn http_client_server_enforcement() {
    run_scoped(
        r#"
import http from "node:http";
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
const server = http.createServer((req, res) => { res.end("http-ok"); });
await new Promise((res, rej) => { server.once("error", rej); server.listen(0, "127.0.0.1", res); });
const port = server.address().port;
const body = await new Promise((res, rej) => {
  http.get({ host: "127.0.0.1", port, path: "/" }, (r) => {
    let data = "";
    r.on("data", (d) => { data += d; });
    r.on("end", () => res(data));
  }).once("error", rej);
});
assert(body === "http-ok", "http round trip: " + body);
await new Promise((res) => server.close(res));
"#,
        &flags(&[
            "--allow-net=listen,accept@host:127.0.0.1",
            "--allow-net=connect@host:127.0.0.1",
        ]),
    );

    // Denied client: zero hits on the Rust HTTP server.
    let server = CountingServer::start(Some(200));
    run_scoped(
        &format!(
            r#"
import http from "node:http";
function assert(cond, msg) {{ if (!cond) throw new Error("assertion failed: " + msg); }}
const err = await new Promise((res) => {{
  http.get({{ host: "127.0.0.1", port: {}, path: "/" }}, () => res(null)).once("error", res);
}});
assert(err && err.code === "ERR_ACCESS_DENIED", "http client denied, got " + (err && err.code));
"#,
            server.addr.port()
        ),
        &flags(&[]),
    );
    assert_eq!(server.hits(), 0, "denied http client must not connect");

    // Denied server listen.
    run_scoped(
        r#"
import http from "node:http";
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
const server = http.createServer(() => {});
const err = await new Promise((res) => {
  server.once("error", res);
  server.listen(0, "127.0.0.1", () => res(null));
});
assert(err && err.code === "ERR_ACCESS_DENIED", "http listen denied, got " + (err && err.code));
"#,
        &flags(&[]),
    );
}

// ---------------------------------------------------------------------------
// WebSocket global
// ---------------------------------------------------------------------------

#[cfg(feature = "node-compat")]
#[test]
fn websocket_enforcement() {
    // The counting server never completes a handshake; the allowed
    // case is proven by the connection reaching it, the denied case
    // by zero hits.
    let server = CountingServer::start(Some(200));
    let url = format!("ws://127.0.0.1:{}", server.addr.port());
    let script = format!(
        r#"
function assert(cond, msg) {{ if (!cond) throw new Error("assertion failed: " + msg); }}
const outcome = await new Promise((resolve) => {{
  const ws = new WebSocket({url:?});
  const timer = setTimeout(() => resolve("timeout"), 3000);
  ws.addEventListener("open", () => {{ clearTimeout(timer); resolve("open"); }});
  ws.addEventListener("error", () => {{ clearTimeout(timer); resolve("error"); }});
}});
assert(outcome === "error" || outcome === "open", "ws settled: " + outcome);
try {{ }} catch {{}}
"#
    );

    run_scoped(&script, &flags(&["--allow-net=connect@host:127.0.0.1"]));
    let after_allowed = server.hits();
    assert!(after_allowed >= 1, "allowed websocket reached server");

    run_scoped(&script, &flags(&[]));
    assert_eq!(
        server.hits(),
        after_allowed,
        "denied websocket must not connect"
    );
}

// ---------------------------------------------------------------------------
// node:http2
// ---------------------------------------------------------------------------

#[cfg(all(feature = "node-http2", feature = "node-compat"))]
#[test]
fn http2_connect_listen_enforcement() {
    run_scoped(
        r#"
import http2 from "node:http2";
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
const server = http2.createServer((req, res) => { res.end("h2-ok"); });
await new Promise((res, rej) => { server.once("error", rej); server.listen(0, "127.0.0.1", res); });
const port = server.address().port;
const client = http2.connect("http://127.0.0.1:" + port);
client.on("error", () => {});
const body = await new Promise((res, rej) => {
  const req = client.request({ ":path": "/" });
  let data = "";
  req.on("response", () => {});
  req.on("data", (d) => { data += d; });
  req.on("end", () => res(data));
  req.on("error", rej);
  req.end();
});
assert(body === "h2-ok", "http2 round trip: " + body);
client.close();
await new Promise((res) => server.close(res));
"#,
        &flags(&[
            "--allow-net=listen,accept@host:127.0.0.1",
            "--allow-net=connect@host:127.0.0.1",
        ]),
    );

    // Denied connect: zero hits.
    let server2 = CountingServer::start(Some(200));
    run_scoped(
        &format!(
            r#"
import http2 from "node:http2";
function assert(cond, msg) {{ if (!cond) throw new Error("assertion failed: " + msg); }}
const outcome = await new Promise((resolve) => {{
  const client = http2.connect("http://127.0.0.1:{}");
  const timer = setTimeout(() => resolve("timeout"), 3000);
  client.once("error", (e) => {{ clearTimeout(timer); resolve(e); }});
  client.once("connect", () => {{ clearTimeout(timer); resolve(null); }});
}});
assert(outcome && outcome.code === "ERR_ACCESS_DENIED", "http2 connect denied, got " + (outcome && outcome.code));
"#,
            server2.addr.port()
        ),
        &flags(&[]),
    );
    assert_eq!(server2.hits(), 0, "denied http2 connect must not connect");

    // Denied listen.
    run_scoped(
        r#"
import http2 from "node:http2";
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
const server = http2.createServer(() => {});
const err = await new Promise((res) => {
  server.once("error", res);
  server.listen(0, "127.0.0.1", () => res(null));
});
assert(err && err.code === "ERR_ACCESS_DENIED", "http2 listen denied, got " + (err && err.code));
"#,
        &flags(&[]),
    );
}

// ---------------------------------------------------------------------------
// node:dgram
// ---------------------------------------------------------------------------

#[cfg(feature = "node-compat")]
#[test]
fn dgram_bind_send_receive_enforcement() {
    // Allowed round trip.
    run_scoped(
        r#"
import dgram from "node:dgram";
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
const server = dgram.createSocket("udp4");
await new Promise((res, rej) => { server.once("error", rej); server.bind(0, "127.0.0.1", res); });
const sport = server.address().port;
server.on("message", (msg, rinfo) => { server.send(msg, rinfo.port, rinfo.address); });
const client = dgram.createSocket("udp4");
await new Promise((res, rej) => { client.once("error", rej); client.bind(0, "127.0.0.1", res); });
const reply = await new Promise((res, rej) => {
  const timer = setTimeout(() => rej(new Error("timeout waiting for reply")), 3000);
  client.once("message", (msg) => { clearTimeout(timer); res(new TextDecoder().decode(msg)); });
  client.send(new TextEncoder().encode("dgram-ping"), sport, "127.0.0.1", (e) => { if (e) { clearTimeout(timer); rej(e); } });
});
assert(reply === "dgram-ping", "dgram round trip: " + reply);
client.close(); server.close();
"#,
        &flags(&[
            "--allow-net=listen@host:127.0.0.1",
            "--allow-net=send,receive@host:127.0.0.1",
        ]),
    );

    // Denied send: zero packets reach the Rust counter.
    let counter = UdpCounter::start();
    run_scoped(
        &format!(
            r#"
import dgram from "node:dgram";
function assert(cond, msg) {{ if (!cond) throw new Error("assertion failed: " + msg); }}
const sock = dgram.createSocket("udp4");
await new Promise((res, rej) => {{ sock.once("error", rej); sock.bind(0, "127.0.0.1", res); }});
const err = await new Promise((res) => {{
  try {{
    sock.send(new TextEncoder().encode("nope"), {}, "127.0.0.1", (e) => res(e || null));
  }} catch (e) {{ res(e); }}
}});
assert(err && err.code === "ERR_ACCESS_DENIED", "dgram send denied, got " + (err && err.code));
sock.close();
"#,
            counter.addr.port()
        ),
        &flags(&["--allow-net=listen@host:127.0.0.1"]),
    );
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(counter.packets(), 0, "denied datagram must not be sent");

    // Denied receive: listen+send granted, receive withheld. The
    // sender socket proves delivery happened at the OS level, but
    // the receiver's message handler never fires.
    run_scoped(
        r#"
import dgram from "node:dgram";
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
const receiver = dgram.createSocket("udp4");
let messages = 0;
receiver.on("message", () => { messages++; });
await new Promise((res, rej) => { receiver.once("error", rej); receiver.bind(0, "127.0.0.1", res); });
const rport = receiver.address().port;
const sender = dgram.createSocket("udp4");
await new Promise((res, rej) => { sender.once("error", rej); sender.bind(0, "127.0.0.1", res); });
await new Promise((res, rej) => { sender.send(new TextEncoder().encode("x"), rport, "127.0.0.1", (e) => (e ? rej(e) : res())); });
await new Promise((res) => setTimeout(res, 700));
assert(messages === 0, "denied datagram must be dropped, got " + messages);
sender.close(); receiver.close();
"#,
        &flags(&[
            "--allow-net=listen@host:127.0.0.1",
            "--allow-net=send@host:127.0.0.1",
        ]),
    );

    // Denied bind.
    run_scoped(
        r#"
import dgram from "node:dgram";
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
const sock = dgram.createSocket("udp4");
const err = await new Promise((res) => {
  sock.once("error", res);
  try { sock.bind(0, "127.0.0.1", () => res(null)); } catch (e) { res(e); }
});
assert(err && err.code === "ERR_ACCESS_DENIED", "dgram bind denied, got " + (err && err.code));
try { sock.close(); } catch {}
"#,
        &flags(&[]),
    );
}

// ---------------------------------------------------------------------------
// node:quic
// ---------------------------------------------------------------------------

#[cfg(all(feature = "node-quic", feature = "node-compat"))]
mod quic_tests {
    use super::*;

    const CERT_PEM: &str = include_str!("../../tests/js/shared/fixtures/quic/server.pem");
    const KEY_PEM: &str = include_str!("../../tests/js/shared/fixtures/quic/server.key");
    const CA_PEM: &str = include_str!("../../tests/js/shared/fixtures/quic/ca.pem");

    fn material() -> (String, String, String) {
        (
            serde_json::to_string(CERT_PEM).unwrap(),
            serde_json::to_string(KEY_PEM).unwrap(),
            serde_json::to_string(CA_PEM).unwrap(),
        )
    }

    #[test]
    fn quic_listen_connect_enforcement() {
        let (cert, key, ca) = material();
        // Allowed loopback echo.
        run_scoped(
            &format!(
                r#"
import assert from "node:assert/strict";
import {{ listen, connect }} from "node:quic";
const decoder = new TextDecoder();
let resolveSession;
const sessionPromise = new Promise((resolve) => {{ resolveSession = resolve; }});
const endpoint = await listen((session) => {{
    session.on("error", () => {{}});
    session.on("stream", (stream) => {{
        stream.on("error", () => {{}});
        void (async () => {{
            for await (const chunk of stream) {{
                if (stream.direction === "uni") continue;
                await stream.write(chunk);
            }}
            if (stream.direction !== "uni") await stream.end();
        }})().catch(() => {{}});
    }});
    resolveSession(session);
}}, {{
    address: "127.0.0.1:0",
    alpn: "vael-perm-test",
    certs: [{cert}],
    keys: [{key}],
}});
const session = await connect(endpoint.address, {{
    alpn: "vael-perm-test",
    ca: [{ca}],
    servername: "localhost",
}});
session.on("error", () => {{}});
await session.opened;
const serverSession = await sessionPromise;
await serverSession.opened;
const stream = await session.createBidirectionalStream();
await stream.write("hello quic");
await stream.end();
let echoed = "";
for await (const chunk of stream) echoed += decoder.decode(chunk);
assert.equal(echoed, "hello quic");
await session.close(0, "done");
await endpoint.close();
"#
            ),
            &flags(&[
                "--allow-net=listen@host:127.0.0.1",
                "--allow-net=accept@host:127.0.0.1",
                "--allow-net=connect@host:127.0.0.1",
            ]),
        );

        // Denied connect: endpoint listens (granted) but the client
        // connect is vetoed before any QUIC Initial is sent.
        run_scoped(
            &format!(
                r#"
import assert from "node:assert/strict";
import {{ listen, connect }} from "node:quic";
let serverSessions = 0;
const endpoint = await listen(() => {{ serverSessions++; }}, {{
    address: "127.0.0.1:0",
    alpn: "vael-perm-test",
    certs: [{cert}],
    keys: [{key}],
}});
let err = null;
try {{
    await connect(endpoint.address, {{
        alpn: "vael-perm-test",
        ca: [{ca}],
        servername: "localhost",
    }});
}} catch (e) {{ err = e; }}
assert.ok(err && err.code === "ERR_ACCESS_DENIED", "quic connect denied, got " + (err && err.code));
assert.equal(serverSessions, 0);
await endpoint.close();
"#
            ),
            &flags(&[
                "--allow-net=listen@host:127.0.0.1",
                "--allow-net=accept@host:127.0.0.1",
            ]),
        );

        // Denied listen.
        run_scoped(
            &format!(
                r#"
import assert from "node:assert/strict";
import {{ listen }} from "node:quic";
let err = null;
try {{
    await listen(() => {{}}, {{
        address: "127.0.0.1:0",
        alpn: "vael-perm-test",
        certs: [{cert}],
        keys: [{key}],
    }});
}} catch (e) {{ err = e; }}
assert.ok(err && err.code === "ERR_ACCESS_DENIED", "quic listen denied, got " + (err && err.code));
"#
            ),
            &flags(&[]),
        );
    }
}

// ---------------------------------------------------------------------------
// vael:http serve + static
// ---------------------------------------------------------------------------

#[cfg(feature = "vael-http")]
#[test]
fn vael_http_serve_and_static_enforcement() {
    use std::fs;
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(dir.path());
    let public = root.join("public");
    fs::create_dir_all(&public).expect("public dir");
    fs::write(public.join("hello.txt"), "static-hello").expect("static file");

    // Static via mux.fetch (no socket): allowed with fs tree grant,
    // denied without.
    let static_script = format!(
        r#"
import {{ createRouter }} from "vael:http";
function assert(cond, msg) {{ if (!cond) throw new Error("assertion failed: " + msg); }}
const mux = createRouter();
mux.static("/assets", {pub:?});
const res = await mux.fetch("/assets/hello.txt");
globalThis.__staticStatus = res.status;
globalThis.__staticText = res.text();
"#, pub = public.to_string_lossy()
    );
    // Windows checked mode fails closed even for a granted tree.
    if cfg!(windows) {
        run_scoped(
            &format!(
                r#"
import {{ createRouter }} from "vael:http";
function assert(cond, msg) {{ if (!cond) throw new Error("assertion failed: " + msg); }}
const mux = createRouter();
let code = null;
try {{ mux.static("/assets", {pub:?}); }} catch (e) {{ code = e.code; }}
assert(code === "VAEL_PERMISSION_DENIED", "windows static fail-closed, got " + code);
"#, pub = public.to_string_lossy()),
            &flags(&[&format!("--allow-fs=read@tree:{}", public.display())]),
        );
    } else {
        run_scoped(
            &format!(
                "{static_script}\nassert(globalThis.__staticStatus === 200 && globalThis.__staticText === \"static-hello\", \"static allowed: \" + globalThis.__staticStatus);"
            ),
            &flags(&[&format!("--allow-fs=read@tree:{}", public.display())]),
        );
    }
    // Denied: registration itself is refused in checked mode.
    run_scoped(
        &format!(
            r#"
import {{ createRouter }} from "vael:http";
function assert(cond, msg) {{ if (!cond) throw new Error("assertion failed: " + msg); }}
const mux = createRouter();
let code = null;
try {{ mux.static("/assets", {pub:?}); }} catch (e) {{ code = e.code; }}
assert(code === "VAEL_PERMISSION_DENIED", "static registration denied, got " + code);
"#, pub = public.to_string_lossy()
        ),
        &flags(&[]),
    );

    // Live serve(): allowed end-to-end over a real socket. On
    // Windows checked-mode host fs fails closed (ready-file
    // write/entry read included), so the ready file would never
    // appear and the wait below times out; the live socket
    // round-trip is Unix-shaped here, like the static-index test.
    if cfg!(windows) {
        // Skip live serve on Windows; denied-listen below still runs.
    } else {
        let ready = root.join("server.addr");
        let entry = root.join("server.js");
        let allowed_flags = vec![
            "--allow-net=listen,accept@host:127.0.0.1".to_string(),
            format!("--allow-fs=read,write@tree:{}", root.display()),
        ];
        fs::write(
            &entry,
            format!(
                r#"
import {{ writeTextFileSync }} from "vael:fs";
import {{ createRouter, text, serve }} from "vael:http";
let server;
const mux = createRouter()
    .get("/hi", () => text("vael-http-ok"))
    .get("/shutdown", () => {{
        Promise.resolve().then(() => server.close());
        return text("bye");
    }});
server = serve({{ host: "127.0.0.1", port: 0 }}, mux);
writeTextFileSync({ready:?}, server.addr);
await server.finished;
"#,
                ready = ready.to_string_lossy()
            ),
        )
        .expect("write server entry");
        let entry_c = entry.clone();
        let serve_flags = allowed_flags.clone();
        let handle = std::thread::spawn(move || {
            let engine = scoped_engine(&serve_flags);
            let mut runtime = Runtime::with_options(RuntimeOptions::new().with_permissions(engine))
                .expect("runtime");
            runtime.run_file(&entry_c).expect("vael:http live server");
        });
        wait_until(Duration::from_secs(10), || {
            fs::read_to_string(&ready)
                .map(|s| !s.trim().is_empty())
                .unwrap_or(false)
        });
        let addr = fs::read_to_string(&ready).expect("ready file");
        let mut stream = std::net::TcpStream::connect(addr.trim()).expect("connect to vael:http");
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("read timeout");
        stream
            .write_all(b"GET /hi HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
            .expect("write request");
        let mut body = String::new();
        stream.read_to_string(&mut body).expect("read response");
        assert!(body.contains("200"), "status line: {body}");
        assert!(body.contains("vael-http-ok"), "handler body: {body}");
        drop(stream);
        // Shut the live server down through its route and join the thread.
        let mut stream = std::net::TcpStream::connect(addr.trim()).expect("shutdown connect");
        stream
            .set_read_timeout(Some(Duration::from_secs(5)))
            .expect("read timeout");
        stream
            .write_all(b"GET /shutdown HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: close\r\n\r\n")
            .expect("write shutdown request");
        let mut ignored = String::new();
        let _ = stream.read_to_string(&mut ignored);
        drop(stream);
        handle.join().expect("server thread finishes");
    }

    // Denied listen: serve() throws VAEL_PERMISSION_DENIED synchronously.
    run_scoped(
        r#"
import { serve } from "vael:http";
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
let code = null;
try { serve({ host: "127.0.0.1", port: 0 }, () => ({ status: 200 })); } catch (e) { code = e.code; }
assert(code === "VAEL_PERMISSION_DENIED", "vael:http listen denied, got " + code);
"#,
        &flags(&[]),
    );
}

/// (e) H3 regression: `.static()` index files are `fs:read`
/// checked for `GET /`, `GET /assets` (no trailing slash), and
/// `GET /assets/sub` (no trailing slash) alike.
#[cfg(feature = "vael-http")]
#[test]
fn vael_http_static_index_file_enforcement() {
    use std::fs;
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(dir.path());
    let public = root.join("public");
    let sub = public.join("sub");
    fs::create_dir_all(&sub).expect("sub dir");
    fs::write(public.join("hello.txt"), "static-hello").expect("static file");
    fs::write(public.join("index.html"), "root-index").expect("root index");
    fs::write(sub.join("index.html"), "sub-index").expect("sub index");

    // Windows checked mode fails closed at registration, which the
    // sibling test covers; this index matrix is Unix-shaped.
    if cfg!(windows) {
        return;
    }
    run_scoped(
        &format!(
            r#"
import {{ createRouter }} from "vael:http";
function assert(cond, msg) {{ if (!cond) throw new Error("assertion failed: " + msg); }}
const mux = createRouter();
mux.static("/assets", {pub:?});
const plain = await mux.fetch("/assets/hello.txt");
assert(plain.status === 200 && plain.text() === "static-hello", "plain file allowed: " + plain.status);
for (const path of ["/assets/", "/assets", "/assets/sub", "/assets/sub/"]) {{
  const res = await mux.fetch(path);
  assert(res.status === 403, "index denied for " + path + ", got " + res.status);
}}
"#, pub = public.to_string_lossy()
        ),
        &flags(&[
            &format!("--allow-fs=read@tree:{}", public.display()),
            &format!(
                "--deny-fs=read@path:{}",
                public.join("index.html").display()
            ),
            &format!("--deny-fs=read@path:{}", sub.join("index.html").display()),
        ]),
    );
}

// ---------------------------------------------------------------------------
// Sealed fast path sanity (explicit allow_all runtime unchanged)
// ---------------------------------------------------------------------------

#[cfg(all(feature = "vael-fetch", feature = "node-compat"))]
#[test]
fn fast_path_default_runtime_unchanged() {
    let server = CountingServer::start(Some(200));
    let url = server.url("/hello");
    let mut runtime =
        Runtime::with_options(RuntimeOptions::allow_all()).expect("allow-all runtime");
    runtime
        .run_source(
            "fast-path-test.js",
            &format!(
                r#"
const res = await fetch({url:?});
if (res.status !== 200) throw new Error("fast path fetch failed: " + res.status);
"#
            ),
        )
        .expect("fast path fetch succeeds");
    assert!(server.hits() >= 1);
}

// ---------------------------------------------------------------------------
// Round-1 regression tests (H1/H2/M5 + reviewer #5/#6)
// ---------------------------------------------------------------------------

/// (a) A hostname resolving to a denied CIDR is rejected even
/// though the hostname itself is granted.
#[cfg(all(feature = "vael-fetch", feature = "node-compat"))]
#[test]
fn hostname_resolved_to_denied_cidr_rejected() {
    let server = CountingServer::start(Some(200));
    let url = format!("http://localhost:{}/hello", server.addr.port());
    run_scoped(
        &format!(
            r#"
import {{ fetchSync }} from "vael:fetch";
function assert(cond, msg) {{ if (!cond) throw new Error("assertion failed: " + msg); }}
let code = null;
try {{ fetchSync({url:?}, {{ allowPrivateIps: true }}); }} catch (e) {{ code = e.code; }}
assert(code === "VAEL_PERMISSION_DENIED", "hostname-to-denied-CIDR denied, got " + code);
"#
        ),
        &flags(&[
            "--allow-net=dns@name:localhost",
            "--allow-net=connect@host:localhost",
            "--deny-net=connect@cidr:127.0.0.0/8",
            "--deny-net=connect@cidr:::1/128",
        ]),
    );
    assert_eq!(server.hits(), 0, "denied resolved IP must not be dialed");
}

/// (b) The SSRF guard still blocks loopback on the sealed
/// `allow_all` fast path when the guest did not opt in.
#[cfg(all(feature = "vael-fetch", feature = "node-compat"))]
#[test]
fn fetch_ssrf_guard_holds_on_fast_path() {
    let server = CountingServer::start(Some(200));
    let url = server.url("/hello");
    let mut runtime = Runtime::new().expect("default runtime");
    runtime
        .run_source(
            "ssrf-fast-path-test.js",
            &format!(
                r#"
import {{ fetchSync }} from "vael:fetch";
let code = null;
try {{ fetchSync({url:?}); }} catch (e) {{ code = e.code; }}
if (code !== "VAEL_FETCH_SSRF_BLOCKED") throw new Error("expected SSRF block, got " + code);
"#
            ),
        )
        .expect("script succeeds with SSRF denial captured");
    assert_eq!(server.hits(), 0, "SSRF-blocked fetch must not connect");
}

/// (c) H1 regression: `proxy` + `allowPrivateIps: true` still
/// authorizes the origin destination; a forbidden origin is
/// denied before the proxy is ever dialed (0 proxy hits).
#[cfg(all(feature = "vael-fetch", feature = "node-compat"))]
#[test]
fn fetch_proxy_allow_private_still_authorizes_origin() {
    let proxy = CountingServer::start(Some(200));
    let origin = CountingServer::start(Some(200));
    let origin_url = origin.url("/hello");
    run_scoped(
        &format!(
            r#"
import {{ fetchSync }} from "vael:fetch";
function assert(cond, msg) {{ if (!cond) throw new Error("assertion failed: " + msg); }}
let code = null;
try {{
  fetchSync({origin_url:?}, {{ allowPrivateIps: true, proxy: {proxy_url:?} }});
}} catch (e) {{ code = e.code; }}
assert(code === "VAEL_PERMISSION_DENIED", "proxied forbidden origin denied, got " + code);
"#,
            proxy_url = format!("http://127.0.0.1:{}", proxy.addr.port())
        ),
        &flags(&[&format!(
            "--allow-net=connect@host:127.0.0.1:{}",
            proxy.addr.port()
        )]),
    );
    assert_eq!(
        proxy.hits(),
        0,
        "proxy must not be dialed for a denied origin"
    );
    assert_eq!(origin.hits(), 0, "origin must not be reached");
}

/// (d) H2 regression: a denied `tlsCaPemPath` fails closed with
/// `VAEL_PERMISSION_DENIED` before the file is opened (its
/// deliberately invalid PEM content must never be parsed).
#[cfg(all(feature = "vael-fetch", feature = "node-compat"))]
#[test]
fn fetch_tls_ca_pem_path_denied_fails_closed() {
    use std::fs;
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(dir.path());
    let pem = root.join("ca.pem");
    fs::write(&pem, "this is not a pem file").expect("pem fixture");
    let server = CountingServer::start(Some(200));
    let url = server.url("/hello");
    run_scoped(
        &format!(
            r#"
import {{ fetchSync }} from "vael:fetch";
function assert(cond, msg) {{ if (!cond) throw new Error("assertion failed: " + msg); }}
let code = null;
try {{ fetchSync({url:?}, {{ allowPrivateIps: true, tlsCaPemPath: {pem:?} }}); }} catch (e) {{ code = e.code; }}
assert(code === "VAEL_PERMISSION_DENIED", "denied tlsCaPemPath denied, got " + code);
"#,
            pem = pem.to_string_lossy()
        ),
        &flags(&["--allow-net=connect@host:127.0.0.1"]),
    );
    assert_eq!(server.hits(), 0, "denied PEM fetch must not connect");
}

/// R2-M1 regression: `tls.connect({ socket })` (TLS upgrade of an
/// already-connected plain TCP socket) re-authorizes
/// `net:connect` (Tls) against the resolved peer endpoint; after
/// `revokeSync` on `net:connect` it must fail closed with
/// `ERR_ACCESS_DENIED` instead of silently skipping the check
/// (the peer IP string was parsed as a `SocketAddr`, which always
/// failed without the port).
#[cfg(feature = "node-compat")]
#[test]
fn tls_upgrade_after_revoke_denied() {
    run_scoped(
        r#"
import net from "node:net";
import tls from "node:tls";
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
let peer = null;
const server = net.createServer((s) => { peer = s; s.on("error", () => {}); });
await new Promise((res, rej) => { server.once("error", rej); server.listen(0, "127.0.0.1", res); });
const port = server.address().port;
const base = net.connect(port, "127.0.0.1");
base.on("error", () => {});
await new Promise((res, rej) => { base.once("connect", res); base.once("error", rej); });
Vael.permissions.revokeSync({ domain: "net", verb: "connect" });
let upgraded = null;
let err = null;
try {
  upgraded = tls.connect({ socket: base, servername: "localhost", rejectUnauthorized: false });
} catch (e) { err = e; }
if (!err && upgraded) {
  err = await new Promise((resolve) => {
    const timer = setTimeout(() => resolve(new Error("timeout waiting for TLS upgrade denial")), 3000);
    upgraded.once("error", (e) => { clearTimeout(timer); resolve(e); });
    upgraded.once("secureConnect", () => { clearTimeout(timer); resolve(null); });
  });
}
assert(err && err.code === "ERR_ACCESS_DENIED", "tls upgrade after revoke denied, got " + (err && err.code) + " " + (err && err.message));
try { if (upgraded) upgraded.destroy(); } catch {}
try { base.destroy(); } catch {}
try { if (peer) peer.destroy(); } catch {}
await new Promise((res) => server.close(res));
"#,
        &flags(&[
            "--allow-net=listen,accept@host:127.0.0.1",
            "--allow-net=connect@host:127.0.0.1",
        ]),
    );
}
