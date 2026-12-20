//! Safe, bounded synchronous child process execution backing `node:child_process`.
//!
//! * Never invokes a shell (`sh -c` or `cmd.exe /c`): executes `program`
//!   directly. On Windows, `.bat`/`.cmd` batch files are refused outright
//!   (Node CVE-2024-27980 hardening) instead of being handed to `cmd.exe`
//!   by the std runtime's batch-file detection.
//! * Drains `stdout` and `stderr` concurrently on scoped reader threads capped at
//!   [`SpawnOptions::max_buffer`] so noisy children cannot OOM the host or deadlock pipes.
//! * Writes optional `stdin` concurrently on a scoped writer thread.
//! * Enforces [`SpawnOptions::timeout_ms`] via `try_wait` with a bounded
//!   fast-exit spin then 1 ms sleeps, terminating and
//!   reaping timed-out children so no zombie processes are left behind.

#[cfg(any(windows, test))]
use std::ffi::OsStr;
use std::io;
#[cfg(unix)]
use std::io::{Read as _, Write as _};
#[cfg(any(windows, test))]
use std::path::Path;
use std::path::PathBuf;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use crate::error::{NodeCoreError, map_io_error};

/// Default capture cap per output stream (`10 MiB`).
pub const DEFAULT_MAX_BUFFER: usize = 10 * 1024 * 1024;

/// Hard upper bound accepted for [`SpawnOptions::max_buffer`] (`64 MiB`).
pub const MAX_MAX_BUFFER: usize = 64 * 1024 * 1024;

/// Maximum simultaneously active streaming children per isolate.
pub const MAX_STREAMING_CHILDREN: usize = 256;

/// Aggregate streaming-output budget per isolate (NCP-10): the sum of bytes
/// currently buffered in every streaming child's pipes. Exceeding it fails
/// the offending child's streams with `ERR_CHILD_PROCESS_STDIO_MAXBUFFER`
/// instead of letting 256 children each retain a full `max_buffer`.
pub const MAX_TOTAL_CHILD_BUFFER: usize = 64 * 1024 * 1024;

/// How one of a child's standard streams is connected.
///
/// [`StdioMode::Pipe`] is the default so existing [`spawn_sync`] callers keep
/// capturing output. `inherit` is the parent's stdio and is not captured.
/// `ignore` discards the stream. Streaming `spawn` pipes are capped at
/// [`DEFAULT_MAX_BUFFER`] unless the mode is [`StdioMode::Inherit`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StdioMode {
    /// Capture (sync) or stream (async) the pipe.
    #[default]
    Pipe,
    /// Share the parent's corresponding stream. Not captured.
    Inherit,
    /// Discard the stream. Not captured.
    Ignore,
}

impl StdioMode {
    /// Parses a Node `stdio` token (`"pipe"`, `"inherit"`, or `"ignore"`).
    ///
    /// # Example
    ///
    /// ```
    /// use vaeljs_node_core::child_process::StdioMode;
    ///
    /// assert_eq!(StdioMode::parse("ignore"), Some(StdioMode::Ignore));
    /// assert_eq!(StdioMode::parse("ipc"), None);
    /// ```
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "pipe" => Some(Self::Pipe),
            "inherit" => Some(Self::Inherit),
            "ignore" => Some(Self::Ignore),
            _ => None,
        }
    }

    /// Converts this mode into a [`std::process::Stdio`] value.
    ///
    /// # Example
    ///
    /// ```
    /// use std::process::Stdio;
    /// use vaeljs_node_core::child_process::StdioMode;
    ///
    /// let _stdio: Stdio = StdioMode::Ignore.to_std();
    /// ```
    #[must_use]
    pub fn to_std(self) -> Stdio {
        match self {
            Self::Pipe => Stdio::piped(),
            Self::Inherit => Stdio::inherit(),
            Self::Ignore => Stdio::null(),
        }
    }
}

const PIPE_DRAIN_GRACE: Duration = Duration::from_millis(75);
#[cfg(unix)]
const STREAM_POLL_INTERVAL: Duration = Duration::from_millis(25);

/// Configuration for [`spawn_sync`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpawnOptions {
    /// Working directory for the child process. Inherited when `None`.
    pub cwd: Option<PathBuf>,
    /// Environment variables to set on the child process.
    pub env: Option<Vec<(String, String)>>,
    /// When `true`, clears inherited environment variables before applying `env`.
    pub clear_env: bool,
    /// Optional bytes written to the child's standard input before closing EOF.
    pub stdin: Option<Vec<u8>>,
    /// Optional timeout in milliseconds after which the child is killed and reaped.
    pub timeout_ms: Option<u64>,
    /// Maximum bytes retained per output stream (`stdout` and `stderr`).
    pub max_buffer: usize,
    /// How the child's standard input is connected. Defaults to [`StdioMode::Pipe`].
    pub stdin_mode: StdioMode,
    /// How the child's standard output is connected. Defaults to [`StdioMode::Pipe`].
    pub stdout_mode: StdioMode,
    /// How the child's standard error is connected. Defaults to [`StdioMode::Pipe`].
    pub stderr_mode: StdioMode,
    /// Real user ID to run the child as (Unix only; `None` inherits).
    ///
    /// Forwarded to `Command` via `CommandExt::uid` — never silently
    /// dropped (NCP-01). A privilege drop the OS refuses surfaces as a
    /// spawn failure (`EPERM`/`EACCES`), matching Node.
    pub uid: Option<u32>,
    /// Real group ID to run the child as (Unix only; `None` inherits).
    pub gid: Option<u32>,
    /// Supplementary group IDs for the child. Any `Some(..)` value
    /// (including an empty list) is rejected by
    /// [`validate_spawn_inputs`] (std cannot apply them without libc;
    /// accepting `[]` would silently inherit parent groups).
    pub groups: Option<Vec<u32>>,
    /// `argv[0]` for the child (Unix only; `None` uses the program path).
    pub argv0: Option<String>,
    /// Pre-resolved executable recorded by the permission authorizer
    /// path: when set, this exact path is executed instead of
    /// resolving `program` again, so the authorized executable and
    /// the executed executable can never diverge. `None` in normal
    /// (unfiltered) spawns, which resolve via
    /// [`resolve_program_for_spawn`].
    pub pre_resolved_program: Option<PathBuf>,
}

impl Default for SpawnOptions {
    fn default() -> Self {
        Self {
            cwd: None,
            env: None,
            clear_env: false,
            stdin: None,
            timeout_ms: None,
            max_buffer: DEFAULT_MAX_BUFFER,
            stdin_mode: StdioMode::Pipe,
            stdout_mode: StdioMode::Pipe,
            stderr_mode: StdioMode::Pipe,
            uid: None,
            gid: None,
            groups: None,
            argv0: None,
            pre_resolved_program: None,
        }
    }
}

/// Captured result returned by [`spawn_sync`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SpawnOutput {
    /// Process exit code, or `None` if terminated by a signal.
    pub status: Option<i32>,
    /// POSIX termination signal name (such as `"SIGKILL"`), when terminated by signal on Unix.
    pub signal: Option<String>,
    /// Captured standard output bytes (bounded by `max_buffer`).
    pub stdout: Vec<u8>,
    /// Captured standard error bytes (bounded by `max_buffer`).
    pub stderr: Vec<u8>,
    /// `true` when the child exceeded `timeout_ms` and was terminated.
    pub timed_out: bool,
    /// `true` when `stdout` or `stderr` exceeded `max_buffer` and excess bytes were discarded.
    pub truncated: bool,
    /// OS process ID of the spawned child (`0` when unavailable).
    ///
    /// Surfaced to JS as `spawnSync`'s `pid` (NCP-22).
    pub pid: u32,
    /// `true` when retained output would have exceeded the shared
    /// isolate-wide [`MAX_TOTAL_CHILD_BUFFER`] budget and the child was
    /// killed. Hosts surface this as `ERR_CHILD_PROCESS_STDIO_MAXBUFFER`.
    pub budget_exceeded: bool,
}

/// RAII charge against the shared isolate-wide child-output budget
/// ([`MAX_TOTAL_CHILD_BUFFER`]).
///
/// Bytes are charged incrementally as readers retain output; dropping the
/// reservation releases every charged byte exactly once. Async `execFile`
/// hosts keep the reservation alive until the captured output has been
/// converted for JS, so completed outputs queued for delivery cannot pile
/// up uncounted against the budget.
#[derive(Debug, Default)]
pub struct ChildBufferReservation {
    counter: Option<Arc<AtomicUsize>>,
    bytes: usize,
}

impl ChildBufferReservation {
    /// An empty reservation that charges nothing (plain [`spawn_sync`]).
    #[must_use]
    pub fn empty() -> Self {
        Self::default()
    }

    /// Creates an empty reservation charging `counter` (hosts use this to
    /// charge individual streaming chunks against the shared budget).
    pub fn with_counter(counter: Option<Arc<AtomicUsize>>) -> Self {
        Self { counter, bytes: 0 }
    }

    /// Bytes currently charged by this reservation.
    #[must_use]
    pub const fn bytes(&self) -> usize {
        self.bytes
    }

    /// Charges `additional` bytes against the shared budget; returns
    /// `false` (charging nothing) when the budget would be exceeded.
    pub fn try_grow(&mut self, additional: usize) -> bool {
        if additional == 0 {
            return true;
        }
        let Some(counter) = &self.counter else {
            self.bytes = self.bytes.saturating_add(additional);
            return true;
        };
        let mut current = counter.load(Ordering::Acquire);
        loop {
            if current.saturating_add(additional) > MAX_TOTAL_CHILD_BUFFER {
                return false;
            }
            match counter.compare_exchange_weak(
                current,
                current + additional,
                Ordering::AcqRel,
                Ordering::Acquire,
            ) {
                Ok(_) => {
                    self.bytes += additional;
                    return true;
                }
                Err(observed) => current = observed,
            }
        }
    }

    fn absorb(&mut self, mut other: Self) {
        let other_bytes = other.bytes;
        other.bytes = 0;
        if self.counter.is_none() {
            self.counter = other.counter.take();
        }
        self.bytes = self.bytes.saturating_add(other_bytes);
    }
}

impl Drop for ChildBufferReservation {
    fn drop(&mut self) {
        let Some(counter) = &self.counter else {
            return;
        };
        let amount = self.bytes;
        let mut current = counter.load(Ordering::Acquire);
        if amount > 0 {
            loop {
                let next = current.saturating_sub(amount);
                match counter.compare_exchange_weak(
                    current,
                    next,
                    Ordering::AcqRel,
                    Ordering::Acquire,
                ) {
                    Ok(_) => return,
                    Err(observed) => current = observed,
                }
            }
        }
    }
}

/// Resolved spawn plan handed to a [`ChildProcessPermissionAuthorizer`].
#[derive(Clone, Debug)]
pub struct ChildSpawnPlan {
    /// Program spelling as supplied by the caller.
    pub program: String,
    /// Resolved absolute executable path, when resolution succeeded.
    pub resolved: Option<PathBuf>,
    /// Number of literal arguments.
    pub argc: u32,
    /// Child working directory, when configured.
    pub cwd: Option<PathBuf>,
    /// Whether a shell interpreter would interpret the command.
    pub shell: bool,
    /// Whether the child inherits ambient environment variables.
    pub inherited_env: bool,
}

/// Synchronous permission hook for `node:child_process` spawning.
///
/// Implementations return the canonical denied `domain:verb` name;
/// it is carried as the [`NodeCoreError::PermissionDenied`] source
/// message so engine adapters can surface `ERR_ACCESS_DENIED`
/// without echoing target values.
pub trait ChildProcessPermissionAuthorizer: Send + Sync {
    /// Authorizes one spawn plan before any process is created.
    ///
    /// # Errors
    ///
    /// Returns the denied `domain:verb` name when the spawn must not
    /// proceed.
    fn authorize_spawn(&self, plan: &ChildSpawnPlan) -> Result<(), String>;

    /// Authorizes one guest-requested signal delivery.
    ///
    /// # Errors
    ///
    /// Returns the denied verb name (normally `"run:kill"`).
    fn authorize_kill(&self, pid: u32, signal: &str) -> Result<(), String>;

    /// Whether ambient variable `key` may be inherited by a child.
    fn inherit_env_allowed(&self, key: &str) -> bool {
        let _ = key;
        true
    }
}

fn policy_denied_error(verb: &str) -> NodeCoreError {
    NodeCoreError::PermissionDenied {
        source: io::Error::new(io::ErrorKind::PermissionDenied, verb.to_owned()),
    }
}

fn canonical_absolute(path: PathBuf) -> PathBuf {
    if let Ok(canonical) = std::fs::canonicalize(&path) {
        let text = canonical.to_string_lossy();
        for (verbatim, unc) in [(r"\\?\UNC\", r"\\"), ("//?/UNC/", "//")] {
            if let Some(rest) = text.strip_prefix(verbatim) {
                return PathBuf::from(format!("{unc}{rest}"));
            }
        }
        for verbatim in [r"\\?\", "//?/"] {
            if let Some(rest) = text.strip_prefix(verbatim) {
                if rest.len() >= 3
                    && rest.as_bytes()[0].is_ascii_alphabetic()
                    && rest.as_bytes()[1] == b':'
                    && matches!(rest.as_bytes()[2], b'\\' | b'/')
                {
                    return PathBuf::from(rest);
                }
                return canonical;
            }
        }
        return canonical;
    }
    path
}

/// Resolves `program` to the absolute path an authorizer should check.
///
/// Uses the exact single resolution rule as spawning
/// ([`resolve_program_for_spawn`]) against the supplied options'
/// final environment and cwd, then canonicalizes for selector
/// matching. On Unix the `PATH` lookup is case-sensitive, treats
/// empty segments as the child cwd, resolves relative entries
/// against the child cwd, requires a regular file with an execute
/// bit, and never falls back to a default PATH when the effective
/// environment has no `PATH`.
#[must_use]
pub fn resolved_program_for_authorizer(program: &str, opts: &SpawnOptions) -> Option<PathBuf> {
    let resolved = resolve_program_for_spawn(program, opts).ok()?;
    Some(canonical_resolved_for_authorizer(resolved, opts))
}

fn canonical_resolved_for_authorizer(resolved: PathBuf, opts: &SpawnOptions) -> PathBuf {
    let absolute = if resolved.is_absolute() {
        resolved
    } else {
        let base = opts
            .cwd
            .clone()
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        base.join(resolved)
    };
    canonical_absolute(absolute)
}

/// Builds the authorization plan for one `spawn_sync` call.
#[must_use]
pub fn child_spawn_plan(program: &str, args: &[String], opts: &SpawnOptions) -> ChildSpawnPlan {
    child_spawn_plan_with_resolution(program, args, opts).0
}

/// Builds the authorization plan and returns the single resolution it
/// was derived from.
///
/// The program is resolved exactly ONCE against the supplied options'
/// final environment and cwd: the returned plan carries the
/// canonicalized form of that result for selector matching, and the
/// returned [`Result`] carries the raw resolved path the spawner must
/// execute verbatim (recorded as
/// [`SpawnOptions::pre_resolved_program`]) so the authorized
/// executable and the executed executable can never diverge. Callers
/// must authorize the plan first and then propagate a resolution
/// error (`?`) instead of substituting `None`, which would trigger a
/// fresh resolution at spawn time.
pub fn child_spawn_plan_with_resolution(
    program: &str,
    args: &[String],
    opts: &SpawnOptions,
) -> (ChildSpawnPlan, Result<PathBuf, NodeCoreError>) {
    let resolved = resolve_program_for_spawn(program, opts);
    let plan = ChildSpawnPlan {
        program: program.to_owned(),
        resolved: resolved
            .as_ref()
            .ok()
            .map(|path| canonical_resolved_for_authorizer(path.clone(), opts)),
        argc: u32::try_from(args.len()).unwrap_or(u32::MAX),
        cwd: opts.cwd.clone(),
        shell: false,
        inherited_env: !opts.clear_env,
    };
    (plan, resolved)
}

/// Returns a sanitized copy of `opts`: when the environment is
/// inherited (`clear_env == false`), the ambient block (explicit
/// `env` list or the host environment) is filtered through
/// `auth::inherit_env_allowed`.
#[must_use]
pub fn sanitize_child_env(
    opts: &SpawnOptions,
    auth: &dyn ChildProcessPermissionAuthorizer,
) -> SpawnOptions {
    if opts.clear_env {
        return opts.clone();
    }
    let mut sanitized = opts.clone();
    sanitized.clear_env = true;
    sanitized.env = Some(match &opts.env {
        Some(env) => env
            .iter()
            .filter(|(key, _)| auth.inherit_env_allowed(key))
            .cloned()
            .collect(),
        None => std::env::vars_os()
            .filter_map(|(key, value)| {
                let key = key.to_str()?.to_owned();
                if !auth.inherit_env_allowed(&key) {
                    return None;
                }
                Some((key, value.to_str()?.to_owned()))
            })
            .collect(),
    });
    sanitized
}

/// Spawns `program` directly with `args` (never via a shell) and waits for completion.
///
/// Rejects empty or NUL-containing `program`, `args`, `cwd`, or `env` keys/values
/// before spawning. Concurrently drains `stdout` and `stderr` up to `opts.max_buffer`
/// bytes per stream, feeds `opts.stdin` if provided, and kills + reaps the child
/// if `opts.timeout_ms` elapses.
///
/// # Example
///
/// ```no_run
/// use vaeljs_node_core::child_process::{SpawnOptions, spawn_sync};
///
/// let out = spawn_sync("echo", &["hello".to_owned()], &SpawnOptions::default()).unwrap();
/// assert_eq!(out.status, Some(0));
/// ```
pub fn spawn_sync(
    program: &str,
    args: &[String],
    opts: &SpawnOptions,
) -> Result<SpawnOutput, NodeCoreError> {
    Ok(spawn_sync_with_budget(program, args, opts, None)?.0)
}

/// Like [`spawn_sync`], but charges retained stdout/stderr bytes against a
/// shared isolate-wide budget (ceiling [`MAX_TOTAL_CHILD_BUFFER`]) when
/// `budget` is present.
///
/// Reader threads charge actual retained bytes incrementally via CAS; when
/// the shared budget would be exceeded the child is killed immediately,
/// retained output is truncated, and [`SpawnOutput::budget_exceeded`] is
/// set. The returned [`ChildBufferReservation`] keeps the retained bytes
/// charged until the caller has converted the output (for example the
/// JS completion callback); dropping it releases the charge.
///
/// # Example
///
/// ```no_run
/// use std::sync::{Arc, atomic::AtomicUsize};
/// use vaeljs_node_core::child_process::{SpawnOptions, spawn_sync_with_budget};
///
/// let budget = Arc::new(AtomicUsize::new(0));
/// let (out, _reservation) =
///     spawn_sync_with_budget("echo", &["hello".to_owned()], &SpawnOptions::default(), Some(&budget))
///         .unwrap();
/// assert_eq!(out.status, Some(0));
/// ```
pub fn spawn_sync_with_budget(
    program: &str,
    args: &[String],
    opts: &SpawnOptions,
    budget: Option<&Arc<AtomicUsize>>,
) -> Result<(SpawnOutput, ChildBufferReservation), NodeCoreError> {
    validate_spawn_inputs(program, args, opts)?;

    let resolved_program = resolve_program_for_spawn(program, opts)?;
    let mut cmd = Command::new(&resolved_program);
    cmd.args(args);

    if let Some(cwd) = &opts.cwd {
        cmd.current_dir(cwd);
    }
    if opts.clear_env {
        cmd.env_clear();
    }
    if let Some(env) = &opts.env {
        for (key, val) in env {
            cmd.env(key, val);
        }
    }
    // NCP-01: apply privilege-drop/identity options on Unix. On other
    // platforms `validate_spawn_inputs` has already rejected them loudly.
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        if let Some(uid) = opts.uid {
            cmd.uid(uid);
        }
        if let Some(gid) = opts.gid {
            cmd.gid(gid);
        }
        if let Some(argv0) = &opts.argv0 {
            cmd.arg0(argv0);
        }
    }

    let max_buf = opts.max_buffer;
    let truncated = Arc::new(AtomicBool::new(false));
    let budget_exceeded = Arc::new(AtomicBool::new(false));
    let stdin_cancel = Arc::new(AtomicBool::new(false));
    let cancel = Arc::new(AtomicBool::new(false));

    #[cfg(unix)]
    let (mut child, stdin_handle, stdout_handle, stderr_handle) = {
        use std::os::fd::OwnedFd;
        use std::os::unix::net::UnixStream;

        let stdin_pair = if opts.stdin.is_some() && opts.stdin_mode == StdioMode::Pipe {
            let (parent_in, child_in) =
                UnixStream::pair().map_err(|err| map_io_error("create stdin pipe", err))?;
            cmd.stdin(Stdio::from(OwnedFd::from(child_in)));
            Some(parent_in)
        } else {
            cmd.stdin(if opts.stdin_mode == StdioMode::Inherit {
                Stdio::inherit()
            } else {
                Stdio::null()
            });
            None
        };

        let parent_out = if opts.stdout_mode == StdioMode::Pipe {
            let (parent_out, child_out) =
                UnixStream::pair().map_err(|err| map_io_error("create stdout pipe", err))?;
            cmd.stdout(Stdio::from(OwnedFd::from(child_out)));
            Some(parent_out)
        } else {
            cmd.stdout(opts.stdout_mode.to_std());
            None
        };

        let parent_err = if opts.stderr_mode == StdioMode::Pipe {
            let (parent_err, child_err) =
                UnixStream::pair().map_err(|err| map_io_error("create stderr pipe", err))?;
            cmd.stderr(Stdio::from(OwnedFd::from(child_err)));
            Some(parent_err)
        } else {
            cmd.stderr(opts.stderr_mode.to_std());
            None
        };

        let child = cmd
            .spawn()
            .map_err(|err| map_io_error("spawn child process", err))?;
        // Drop `cmd` immediately so parent never retains child-side FDs.
        drop(cmd);

        let stdin_handle = stdin_pair
            .zip(opts.stdin.as_deref())
            .map(|(pipe, data)| spawn_unix_writer(pipe, data.to_vec(), Arc::clone(&stdin_cancel)));
        let stdout_handle = parent_out.map(|stream| {
            spawn_unix_reader(
                stream,
                max_buf,
                Arc::clone(&truncated),
                Arc::clone(&cancel),
                budget.cloned(),
                Arc::clone(&budget_exceeded),
            )
        });
        let stderr_handle = parent_err.map(|stream| {
            spawn_unix_reader(
                stream,
                max_buf,
                Arc::clone(&truncated),
                Arc::clone(&cancel),
                budget.cloned(),
                Arc::clone(&budget_exceeded),
            )
        });

        (child, stdin_handle, stdout_handle, stderr_handle)
    };

    #[cfg(not(unix))]
    let (mut child, stdin_handle, stdout_handle, stderr_handle) = {
        if opts.stdin.is_some() && opts.stdin_mode == StdioMode::Pipe {
            cmd.stdin(Stdio::piped());
        } else if opts.stdin_mode == StdioMode::Inherit {
            cmd.stdin(Stdio::inherit());
        } else {
            cmd.stdin(Stdio::null());
        }
        cmd.stdout(if opts.stdout_mode == StdioMode::Pipe {
            Stdio::piped()
        } else {
            opts.stdout_mode.to_std()
        });
        cmd.stderr(if opts.stderr_mode == StdioMode::Pipe {
            Stdio::piped()
        } else {
            opts.stderr_mode.to_std()
        });

        let mut child = cmd
            .spawn()
            .map_err(|err| map_io_error("spawn child process", err))?;
        drop(cmd);

        let stdin_pipe = child.stdin.take();
        let stdout_pipe = child.stdout.take();
        let stderr_pipe = child.stderr.take();

        let stdin_handle = stdin_pipe
            .zip(opts.stdin.as_deref())
            .map(|(pipe, data)| spawn_writer(pipe, data.to_vec(), Arc::clone(&stdin_cancel)));
        let stdout_handle = if opts.stdout_mode == StdioMode::Pipe {
            stdout_pipe.map(|pipe| {
                spawn_reader(
                    pipe,
                    max_buf,
                    Arc::clone(&truncated),
                    Arc::clone(&cancel),
                    budget.cloned(),
                    Arc::clone(&budget_exceeded),
                )
            })
        } else {
            None
        };
        let stderr_handle = if opts.stderr_mode == StdioMode::Pipe {
            stderr_pipe.map(|pipe| {
                spawn_reader(
                    pipe,
                    max_buf,
                    Arc::clone(&truncated),
                    Arc::clone(&cancel),
                    budget.cloned(),
                    Arc::clone(&budget_exceeded),
                )
            })
        } else {
            None
        };
        (child, stdin_handle, stdout_handle, stderr_handle)
    };

    let pid = child.id();
    let mut timed_out = false;
    let mut exit_status: Option<ExitStatus> = None;
    let mut wait_error: Option<io::Error> = None;

    // Sec L2 (sync): `killed_by_host` is set ONLY when `child.kill()`
    // actually succeeded on a live child inside `wait_with_timeout`;
    // the Windows signal synthesis below keys off this flag (captured
    // here, never re-reading `budget_exceeded` after stream collect).
    let mut killed_by_host = false;
    match wait_with_timeout(&mut child, opts.timeout_ms, &budget_exceeded) {
        Ok((status, did_timeout, did_kill)) => {
            exit_status = Some(status);
            timed_out = did_timeout;
            killed_by_host = did_kill;
        }
        Err(err) => {
            let _ = child.kill();
            let _ = child.wait();
            wait_error = Some(err);
        }
    }

    let grace_deadline =
        if timed_out || wait_error.is_some() || budget_exceeded.load(Ordering::Acquire) {
            Instant::now().checked_add(PIPE_DRAIN_GRACE)
        } else {
            None
        };

    if let Some(ref handle) = stdin_handle {
        let stdin_deadline = Instant::now().checked_add(PIPE_DRAIN_GRACE);
        wait_for_done(&handle.signal, stdin_deadline);
    }

    // R3-L2: signal cancellation BEFORE collecting the streams on
    // timeout/wait-error/budget-overflow, so a still-running reader
    // observes `cancel` at its next loop iteration and cannot refill
    // `state.buf` uncounted after `collect_stream` detached the
    // buffered bytes (see `collect_stream`).
    if grace_deadline.is_some() {
        cancel.store(true, Ordering::Release);
    }

    let mut read_error: Option<io::Error> = None;
    let mut reservation = ChildBufferReservation::empty();
    let stdout = if let Some(ref handle) = stdout_handle {
        let (buf, err, stream_reservation) = collect_stream(&handle.signal, grace_deadline);
        if read_error.is_none() {
            read_error = err;
        }
        reservation.absorb(stream_reservation);
        buf
    } else {
        Vec::new()
    };
    let stderr = if let Some(ref handle) = stderr_handle {
        let (buf, err, stream_reservation) = collect_stream(&handle.signal, grace_deadline);
        if read_error.is_none() {
            read_error = err;
        }
        reservation.absorb(stream_reservation);
        buf
    } else {
        Vec::new()
    };

    // On timeout/wait failure, unblock and join Unix stdio worker threads so
    // grandchildren holding inherited FDs never leak background threads.
    if grace_deadline.is_some() {
        cancel.store(true, Ordering::Release);
    }
    if let Some(handle) = stdin_handle {
        handle.finish(true);
    }
    if let Some(handle) = stdout_handle {
        handle.finish(grace_deadline.is_some());
    }
    if let Some(handle) = stderr_handle {
        handle.finish(grace_deadline.is_some());
    }

    if let Some(err) = wait_error {
        return Err(NodeCoreError::ProcessError {
            context: "wait for child process",
            reason: "failed while waiting for child".to_owned(),
            source: Some(err),
        });
    }
    if let Some(err) = read_error
        && !timed_out
    {
        return Err(NodeCoreError::ProcessError {
            context: "read child process output",
            reason: "failed while reading child output".to_owned(),
            source: Some(err),
        });
    }

    let exit_status = exit_status.ok_or_else(|| NodeCoreError::ProcessError {
        context: "wait for child process",
        reason: "child exit status unavailable".to_owned(),
        source: None,
    })?;

    // Windows: a host kill (timeout / shared-budget overflow) is
    // `TerminateProcess(handle, 1)`, whose status carries exit code 1
    // and no OS signal. Only a kill that actually succeeded on a live
    // child (`killed_by_host`) with exit code 1 is reported as
    // `status: null` with SIGTERM; a natural exit is never masked.
    #[cfg(windows)]
    let (sync_status, sync_signal) = if killed_by_host && exit_status.code() == Some(1) {
        (None, Some("SIGTERM".to_owned()))
    } else {
        (exit_status.code(), extract_signal(&exit_status))
    };
    #[cfg(not(windows))]
    let (sync_status, sync_signal) = (exit_status.code(), extract_signal(&exit_status));
    #[cfg(not(windows))]
    let _ = killed_by_host;

    Ok((
        SpawnOutput {
            status: sync_status,
            signal: sync_signal,
            stdout,
            stderr,
            timed_out,
            truncated: truncated.load(Ordering::Relaxed),
            pid,
            budget_exceeded: budget_exceeded.load(Ordering::Acquire),
        },
        reservation,
    ))
}

/// Like [`spawn_sync`], but authorizes the spawn plan and sanitizes
/// the inherited environment through `auth` before any process is
/// created.
///
/// # Errors
///
/// Returns [`NodeCoreError::PermissionDenied`] (source message is the
/// denied verb) when the authorizer vetoes the spawn, plus every
/// error [`spawn_sync`] can return.
pub fn spawn_sync_with_authorizer(
    program: &str,
    args: &[String],
    opts: &SpawnOptions,
    auth: &dyn ChildProcessPermissionAuthorizer,
) -> Result<SpawnOutput, NodeCoreError> {
    Ok(spawn_sync_with_budget_and_authorizer(program, args, opts, None, auth)?.0)
}

/// Like [`spawn_sync_with_budget`], but authorizes the spawn plan
/// and sanitizes the inherited environment through `auth` first.
///
/// # Errors
///
/// Returns [`NodeCoreError::PermissionDenied`] (source message is the
/// denied verb) when the authorizer vetoes the spawn, plus every
/// error [`spawn_sync_with_budget`] can return.
pub fn spawn_sync_with_budget_and_authorizer(
    program: &str,
    args: &[String],
    opts: &SpawnOptions,
    budget: Option<&Arc<AtomicUsize>>,
    auth: &dyn ChildProcessPermissionAuthorizer,
) -> Result<(SpawnOutput, ChildBufferReservation), NodeCoreError> {
    validate_spawn_inputs(program, args, opts)?;
    // Single-pass resolution: filter the environment FIRST, resolve
    // the program once against that final environment and the child
    // cwd, authorize that exact executable, and record the resolved
    // path so the spawner executes precisely what was authorized.
    let mut sanitized = sanitize_child_env(opts, auth);
    let (plan, resolved) = child_spawn_plan_with_resolution(program, args, &sanitized);
    auth.authorize_spawn(&plan)
        .map_err(|verb| policy_denied_error(&verb))?;
    sanitized.pre_resolved_program = Some(resolved?);
    spawn_sync_with_budget(program, args, &sanitized, budget)
}

/// Rejects empty or NUL-containing program names, arguments, working directories,
/// and environment keys before a child is spawned.
///
/// Also rejects [`SpawnOptions::max_buffer`] above [`MAX_MAX_BUFFER`] and a
/// `timeout_ms` that overflows the monotonic clock.
///
/// # Example
///
/// ```
/// use vaeljs_node_core::child_process::{SpawnOptions, validate_spawn_inputs};
///
/// assert!(validate_spawn_inputs("echo", &[], &SpawnOptions::default()).is_ok());
/// assert!(validate_spawn_inputs("", &[], &SpawnOptions::default()).is_err());
/// ```
pub fn validate_spawn_inputs(
    program: &str,
    args: &[String],
    opts: &SpawnOptions,
) -> Result<(), NodeCoreError> {
    if program.is_empty() {
        return Err(NodeCoreError::InvalidInput {
            reason: "program name must not be empty",
        });
    }
    if program.contains('\0') {
        return Err(NodeCoreError::InvalidInput {
            reason: "program name must not contain a NUL byte",
        });
    }
    for arg in args {
        if arg.contains('\0') {
            return Err(NodeCoreError::InvalidInput {
                reason: "process argument must not contain a NUL byte",
            });
        }
    }
    if let Some(cwd) = &opts.cwd {
        let bytes = cwd.as_os_str().as_encoded_bytes();
        if bytes.is_empty() {
            return Err(NodeCoreError::InvalidPath {
                reason: "child working directory must not be empty",
            });
        }
        if bytes.contains(&0) {
            return Err(NodeCoreError::InvalidPath {
                reason: "child working directory must not contain a NUL byte",
            });
        }
    }
    if let Some(env) = &opts.env {
        for (key, val) in env {
            if key.is_empty() || key.contains('\0') || key.contains('=') {
                return Err(NodeCoreError::InvalidInput {
                    reason: "environment variable key must be non-empty and contain neither '=' nor NUL",
                });
            }
            if val.contains('\0') {
                return Err(NodeCoreError::InvalidInput {
                    reason: "environment variable value must not contain a NUL byte",
                });
            }
        }
    }
    if opts.max_buffer > MAX_MAX_BUFFER {
        return Err(NodeCoreError::InputTooLarge {
            limit: MAX_MAX_BUFFER,
            actual: Some(opts.max_buffer),
        });
    }
    if let Some(ms) = opts.timeout_ms {
        deadline_from_duration(Instant::now(), Duration::from_millis(ms))?;
    }
    if let Some(argv0) = &opts.argv0
        && (argv0.is_empty() || argv0.contains('\0'))
    {
        return Err(NodeCoreError::InvalidInput {
            reason: "argv0 must be non-empty and must not contain a NUL byte",
        });
    }
    // NCP-01: `uid`/`gid`/`argv0` exist only on Unix; refuse them loudly
    // elsewhere instead of silently inheriting credentials. `groups`
    // cannot be applied with std alone (`CommandExt::groups` is unstable
    // and no libc dependency is available), so a non-empty list is
    // rejected loudly on every platform rather than silently dropped.
    #[cfg(not(unix))]
    if opts.uid.is_some() || opts.gid.is_some() || opts.argv0.is_some() {
        return Err(NodeCoreError::InvalidInput {
            reason: "uid/gid/argv0 options are not supported on this platform",
        });
    }
    // SEC-H2: reject ANY `groups` value (even `[]`) — accepting an empty
    // list would silently inherit the parent's supplementary groups.
    if opts.groups.is_some() {
        return Err(NodeCoreError::InvalidInput {
            reason: "options.groups is not supported on this platform",
        });
    }
    Ok(())
}

#[cfg(any(windows, test))]
fn is_bare_program_name(program: &str) -> bool {
    let bytes = program.as_bytes();
    let has_drive = bytes.get(1) == Some(&b':');
    !program.contains('/') && !program.contains('\\') && !has_drive
}

/// SEC-H3: Windows strips trailing spaces/dots from file names, so
/// `evil.cmd.`, `evil.bat ` and `PATHEXT=".BAT ;.CMD."` must be treated
/// Effective environment value for `target` on Unix: explicit `env`
/// entries win (exact case-sensitive key); a cleared environment has
/// no value; otherwise the host environment supplies it (matching
/// child inheritance when neither is configured).
#[cfg(not(windows))]
fn effective_env_value_unix(opts: &SpawnOptions, target: &str) -> Option<String> {
    if let Some(env) = &opts.env {
        let mut found = None;
        for (key, value) in env {
            if key == target {
                found = Some(value.clone());
            }
        }
        if found.is_some() {
            return found;
        }
    }
    if opts.clear_env {
        None
    } else {
        std::env::var(target).ok()
    }
}

/// True iff `path` is a regular file with at least one execute bit.
#[cfg(not(windows))]
fn is_executable_unix_file(path: &std::path::Path) -> bool {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::metadata(path)
            .is_ok_and(|meta| meta.is_file() && (meta.permissions().mode() & 0o111) != 0)
    }
    #[cfg(not(unix))]
    {
        std::fs::metadata(path).is_ok_and(|meta| meta.is_file())
    }
}

/// as batch files exactly like `evil.cmd` / `.BAT` / `.CMD`.
#[cfg(any(windows, test))]
fn strip_trailing_space_dot(value: &str) -> &str {
    value.trim_end_matches([' ', '.'])
}

#[cfg(any(windows, test))]
fn has_batch_extension(name: &str) -> bool {
    let stripped = strip_trailing_space_dot(name);
    Path::new(stripped)
        .extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("bat") || ext.eq_ignore_ascii_case("cmd"))
}

#[cfg(any(windows, test))]
fn path_has_batch_extension(path: &Path) -> bool {
    path.file_name()
        .and_then(|name| name.to_str())
        .is_some_and(has_batch_extension)
}

#[cfg(any(windows, test))]
fn resolve_bare_program_in_path(
    program: &str,
    path_var: Option<&OsStr>,
    pathext_var: Option<&OsStr>,
    path_sep: char,
) -> Option<PathBuf> {
    let path_str = path_var?.to_str()?;
    // NCP-02: `.bat`/`.cmd` targets make Rust's Windows backend invoke
    // `cmd.exe` implicitly, contradicting the no-shell policy (Node
    // CVE-2024-27980 hardening refuses batch files without `shell`).
    // Exclude batch extensions from probing entirely and refuse a bare
    // batch program name outright.
    fn is_batch_ext(ext: &str) -> bool {
        let stripped = strip_trailing_space_dot(ext);
        stripped.eq_ignore_ascii_case(".bat") || stripped.eq_ignore_ascii_case(".cmd")
    }
    // SEC-H3: strip trailing spaces/dots before every batch check and
    // before probing the filesystem, mirroring Windows name resolution.
    let program_stripped = strip_trailing_space_dot(program);
    if has_batch_extension(program_stripped) {
        return None;
    }
    let raw_pathext = pathext_var.and_then(|v| v.to_str()).unwrap_or(".COM;.EXE");
    let parsed_pathext: Vec<&str> = raw_pathext
        .split(';')
        .map(strip_trailing_space_dot)
        .filter(|s| !s.is_empty() && !is_batch_ext(s))
        .collect();
    let pathext_list: Vec<&str> = if parsed_pathext.is_empty() {
        vec![".COM", ".EXE"]
    } else {
        parsed_pathext
    };

    let program_ext = Path::new(program_stripped)
        .extension()
        .and_then(|e| e.to_str());
    let has_pathext = program_ext.is_some_and(|ext| {
        pathext_list.iter().any(|candidate| {
            let trimmed = candidate.strip_prefix('.').unwrap_or(candidate);
            trimmed.eq_ignore_ascii_case(ext)
        })
    });

    for dir_raw in path_str.split(path_sep) {
        let dir_trimmed = dir_raw
            .strip_prefix('"')
            .and_then(|s| s.strip_suffix('"'))
            .unwrap_or(dir_raw);
        if dir_trimmed.is_empty() {
            continue;
        }
        let dir = Path::new(dir_trimmed);
        if !dir.is_absolute() {
            continue;
        }
        if program_ext.is_some() {
            let exact = dir.join(program_stripped);
            // SEC-H3: re-check the final resolved path before returning.
            if exact.is_file() && !path_has_batch_extension(&exact) {
                return Some(exact);
            }
            if has_pathext {
                continue;
            }
        }
        for ext in &pathext_list {
            let candidate = dir.join(format!("{program_stripped}{ext}"));
            if candidate.is_file() && !path_has_batch_extension(&candidate) {
                return Some(candidate);
            }
        }
    }
    None
}

/// Resolves `program` for spawning.
///
/// On Windows, a bare name is looked up in absolute `PATH` entries. When
/// [`SpawnOptions::clear_env`] is set, `PATH` and `PATHEXT` come only from
/// [`SpawnOptions::env`] and are not inherited from the host. On Unix the
/// name is resolved against the effective `PATH` only (case-sensitive
/// `PATH` key): empty segments mean the child cwd, relative entries
/// resolve against the child cwd, and only regular files with an execute
/// bit match. When the effective environment has no `PATH`, resolution
/// fails closed with `NotFound` instead of falling back to a host default
/// PATH. A pre-resolved program recorded by the permission authorizer
/// ([`SpawnOptions::pre_resolved_program`]) is returned verbatim.
///
/// # Example
///
/// ```
/// use vaeljs_node_core::child_process::{SpawnOptions, resolve_program_for_spawn};
///
/// let resolved = resolve_program_for_spawn("./echo", &SpawnOptions::default()).unwrap();
/// assert!(resolved.ends_with("echo"));
/// ```
pub fn resolve_program_for_spawn(
    program: &str,
    opts: &SpawnOptions,
) -> Result<PathBuf, NodeCoreError> {
    #[cfg(windows)]
    {
        // NCP-02 / SEC-H3: a direct `.bat`/`.cmd` path would make std build
        // a `cmd.exe /c` command line; refuse it like Node (no shell option
        // exists in vaeljs to opt in). Trailing spaces/dots are stripped
        // first, mirroring Windows name resolution (`evil.cmd.`/`evil.bat `).
        if has_batch_extension(program) {
            return Err(NodeCoreError::InvalidInput {
                reason: "batch files (.bat/.cmd) are not supported without a shell",
            });
        }
        if let Some(pre_resolved) = &opts.pre_resolved_program {
            return Ok(pre_resolved.clone());
        }
        if !is_bare_program_name(program) {
            let resolved = PathBuf::from(program);
            if path_has_batch_extension(&resolved) {
                return Err(NodeCoreError::InvalidInput {
                    reason: "batch files (.bat/.cmd) are not supported without a shell",
                });
            }
            return Ok(resolved);
        }
        let env_lookup = |target: &str| -> Option<std::ffi::OsString> {
            if let Some(env) = &opts.env {
                let mut found = None;
                for (k, v) in env {
                    if k.eq_ignore_ascii_case(target) {
                        found = Some(std::ffi::OsString::from(v));
                    }
                }
                if found.is_some() {
                    return found;
                }
            }
            if opts.clear_env {
                None
            } else {
                std::env::var_os(target)
            }
        };
        let path_var = env_lookup("PATH");
        let pathext_var = env_lookup("PATHEXT");
        let resolved_bare =
            resolve_bare_program_in_path(program, path_var.as_deref(), pathext_var.as_deref(), ';');
        // SEC-H3: re-check the final resolved `PathBuf` (trailing
        // spaces/dots stripped) before returning it to the spawner.
        if let Some(resolved) = &resolved_bare
            && path_has_batch_extension(resolved)
        {
            return Err(NodeCoreError::InvalidInput {
                reason: "batch files (.bat/.cmd) are not supported without a shell",
            });
        }
        resolved_bare.ok_or_else(|| NodeCoreError::NotFound {
            source: io::Error::new(
                io::ErrorKind::NotFound,
                "executable not found on absolute PATH entries",
            ),
        })
    }
    #[cfg(not(windows))]
    {
        if let Some(pre_resolved) = &opts.pre_resolved_program {
            return Ok(pre_resolved.clone());
        }
        let cwd_base = opts
            .cwd
            .clone()
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        let cwd_abs = if cwd_base.is_absolute() {
            cwd_base
        } else {
            std::env::current_dir()
                .map(|base| base.join(&cwd_base))
                .unwrap_or(cwd_base)
        };
        if program.contains('/') {
            let path = PathBuf::from(program);
            return Ok(if path.is_absolute() {
                path
            } else {
                cwd_abs.join(path)
            });
        }
        // Bare name: case-sensitive `PATH` lookup in the effective
        // environment only. No host-default PATH fallback.
        let path_var = effective_env_value_unix(opts, "PATH");
        let Some(path_var) = path_var else {
            return Err(NodeCoreError::NotFound {
                source: io::Error::new(
                    io::ErrorKind::NotFound,
                    "executable not found on configured PATH",
                ),
            });
        };
        for dir_str in path_var.split(':') {
            // POSIX: an empty segment means the child cwd; relative
            // entries resolve against the child cwd.
            let dir = if dir_str.is_empty() {
                cwd_abs.clone()
            } else {
                let dir = PathBuf::from(dir_str);
                if dir.is_absolute() {
                    dir
                } else {
                    cwd_abs.join(dir)
                }
            };
            let candidate = dir.join(program);
            if is_executable_unix_file(&candidate) {
                return Ok(candidate);
            }
        }
        Err(NodeCoreError::NotFound {
            source: io::Error::new(
                io::ErrorKind::NotFound,
                "executable not found on configured PATH",
            ),
        })
    }
}

fn deadline_from_duration(now: Instant, duration: Duration) -> Result<Instant, NodeCoreError> {
    now.checked_add(duration)
        .ok_or(NodeCoreError::InvalidInput {
            reason: "timeout_ms overflows monotonic clock",
        })
}

#[derive(Default)]
struct StreamState {
    buf: Vec<u8>,
    done: bool,
    err: Option<io::Error>,
    /// Live charge for `buf` against the shared budget; transferred to
    /// the caller by `collect_stream` and released on drop otherwise.
    reservation: ChildBufferReservation,
}

struct WorkerHandle<T> {
    signal: Arc<(Mutex<T>, Condvar)>,
    cancel: Arc<AtomicBool>,
    join: Option<JoinHandle<()>>,
}

impl<T> WorkerHandle<T> {
    fn finish(self, force_stop: bool) {
        if force_stop {
            self.cancel.store(true, Ordering::Release);
        }
        if let Some(join) = self.join {
            #[cfg(unix)]
            {
                let _ = join.join();
            }
            #[cfg(not(unix))]
            if !force_stop {
                let _ = join.join();
            }
        }
    }
}

#[cfg(unix)]
fn spawn_unix_writer(
    mut stream: std::os::unix::net::UnixStream,
    payload: Vec<u8>,
    cancel: Arc<AtomicBool>,
) -> WorkerHandle<bool> {
    let signal = Arc::new((Mutex::new(false), Condvar::new()));
    let worker_signal = Arc::clone(&signal);
    let worker_cancel = Arc::clone(&cancel);
    let _ = stream.set_write_timeout(Some(STREAM_POLL_INTERVAL));
    let join = std::thread::spawn(move || {
        let mut offset = 0;
        while offset < payload.len() && !worker_cancel.load(Ordering::Acquire) {
            match stream.write(&payload[offset..]) {
                Ok(0) => break,
                Ok(n) => offset += n,
                Err(err)
                    if matches!(
                        err.kind(),
                        io::ErrorKind::Interrupted
                            | io::ErrorKind::WouldBlock
                            | io::ErrorKind::TimedOut
                    ) =>
                {
                    continue;
                }
                Err(_) => break,
            }
        }
        let _ = stream.shutdown(std::net::Shutdown::Write);
        drop(stream);
        let (lock, cvar) = &*worker_signal;
        let mut done = lock.lock().unwrap_or_else(|e| e.into_inner());
        *done = true;
        cvar.notify_all();
    });
    WorkerHandle {
        signal,
        cancel,
        join: Some(join),
    }
}

#[cfg(not(unix))]
fn spawn_writer(
    mut pipe: impl io::Write + Send + 'static,
    payload: Vec<u8>,
    cancel: Arc<AtomicBool>,
) -> WorkerHandle<bool> {
    let signal = Arc::new((Mutex::new(false), Condvar::new()));
    let worker_signal = Arc::clone(&signal);
    let join = std::thread::spawn(move || {
        let _ = pipe.write_all(&payload);
        drop(pipe);
        let (lock, cvar) = &*worker_signal;
        let mut done = lock.lock().unwrap_or_else(|e| e.into_inner());
        *done = true;
        cvar.notify_all();
    });
    WorkerHandle {
        signal,
        cancel,
        join: Some(join),
    }
}

#[cfg(unix)]
fn spawn_unix_reader(
    mut stream: std::os::unix::net::UnixStream,
    max_buffer: usize,
    truncated: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
    budget: Option<Arc<AtomicUsize>>,
    budget_exceeded: Arc<AtomicBool>,
) -> WorkerHandle<StreamState> {
    let signal = Arc::new((
        Mutex::new(StreamState {
            reservation: ChildBufferReservation::with_counter(budget),
            ..StreamState::default()
        }),
        Condvar::new(),
    ));
    let worker_signal = Arc::clone(&signal);
    let worker_cancel = Arc::clone(&cancel);
    let _ = stream.set_read_timeout(Some(STREAM_POLL_INTERVAL));
    let join = std::thread::spawn(move || {
        let mut chunk = [0u8; 8192];
        loop {
            if worker_cancel.load(Ordering::Acquire) {
                let (lock, cvar) = &*worker_signal;
                let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
                state.done = true;
                cvar.notify_all();
                break;
            }
            match stream.read(&mut chunk) {
                Ok(0) => {
                    let (lock, cvar) = &*worker_signal;
                    let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
                    state.done = true;
                    cvar.notify_all();
                    break;
                }
                Ok(n) => {
                    let (lock, _) = &*worker_signal;
                    let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
                    let remaining = max_buffer.saturating_sub(state.buf.len());
                    if remaining > 0 {
                        let take = n.min(remaining);
                        if state.reservation.try_grow(take) {
                            state.buf.extend_from_slice(&chunk[..take]);
                        } else {
                            // Shared budget exhausted: flag the waiter to
                            // kill the child immediately and stop retaining.
                            budget_exceeded.store(true, Ordering::Release);
                            truncated.store(true, Ordering::Relaxed);
                            worker_cancel.store(true, Ordering::Release);
                        }
                        if take < n {
                            truncated.store(true, Ordering::Relaxed);
                        }
                    } else {
                        truncated.store(true, Ordering::Relaxed);
                    }
                }
                Err(err)
                    if matches!(
                        err.kind(),
                        io::ErrorKind::Interrupted
                            | io::ErrorKind::WouldBlock
                            | io::ErrorKind::TimedOut
                    ) =>
                {
                    continue;
                }
                Err(err) => {
                    let (lock, cvar) = &*worker_signal;
                    let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
                    state.err = Some(err);
                    state.done = true;
                    cvar.notify_all();
                    drop(state);
                    drop(stream);
                    break;
                }
            }
        }
    });
    WorkerHandle {
        signal,
        cancel,
        join: Some(join),
    }
}

#[cfg(not(unix))]
fn spawn_reader(
    mut reader: impl io::Read + Send + 'static,
    max_buffer: usize,
    truncated: Arc<AtomicBool>,
    cancel: Arc<AtomicBool>,
    budget: Option<Arc<AtomicUsize>>,
    budget_exceeded: Arc<AtomicBool>,
) -> WorkerHandle<StreamState> {
    let signal = Arc::new((
        Mutex::new(StreamState {
            reservation: ChildBufferReservation::with_counter(budget),
            ..StreamState::default()
        }),
        Condvar::new(),
    ));
    let worker_signal = Arc::clone(&signal);
    let worker_cancel = Arc::clone(&cancel);
    let join = std::thread::spawn(move || {
        let mut chunk = [0u8; 8192];
        loop {
            // NCP-14 (partial): non-Unix pipes have no read timeout, so the
            // reader can only observe cancellation between chunks; a reader
            // blocked in `read` behind a surviving grandchild still leaks
            // until the pipe drains. `finish(force_stop)` therefore does
            // not join such readers (unchanged), but flowing pipes drain
            // promptly after cancellation instead of buffering forever.
            if worker_cancel.load(Ordering::Acquire) {
                let (lock, cvar) = &*worker_signal;
                let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
                state.done = true;
                cvar.notify_all();
                break;
            }
            match reader.read(&mut chunk) {
                Ok(0) => {
                    let (lock, cvar) = &*worker_signal;
                    let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
                    state.done = true;
                    cvar.notify_all();
                    break;
                }
                Ok(n) => {
                    let (lock, _) = &*worker_signal;
                    let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
                    let remaining = max_buffer.saturating_sub(state.buf.len());
                    if remaining > 0 {
                        let take = n.min(remaining);
                        if state.reservation.try_grow(take) {
                            state.buf.extend_from_slice(&chunk[..take]);
                        } else {
                            // Shared budget exhausted: flag the waiter to
                            // kill the child immediately and stop retaining.
                            budget_exceeded.store(true, Ordering::Release);
                            truncated.store(true, Ordering::Relaxed);
                            worker_cancel.store(true, Ordering::Release);
                        }
                        if take < n {
                            truncated.store(true, Ordering::Relaxed);
                        }
                    } else {
                        truncated.store(true, Ordering::Relaxed);
                    }
                }
                Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
                Err(err) => {
                    let (lock, cvar) = &*worker_signal;
                    let mut state = lock.lock().unwrap_or_else(|e| e.into_inner());
                    state.err = Some(err);
                    state.done = true;
                    cvar.notify_all();
                    break;
                }
            }
        }
    });
    WorkerHandle {
        signal,
        cancel,
        join: Some(join),
    }
}

fn wait_for_done(signal: &(Mutex<bool>, Condvar), deadline: Option<Instant>) {
    let (lock, cvar) = signal;
    let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    match deadline {
        None => {
            let _guard = cvar.wait_while(guard, |done| !*done);
        }
        Some(dl) => {
            let remaining = dl.saturating_duration_since(Instant::now());
            if !*guard && !remaining.is_zero() {
                let _guard = cvar.wait_timeout_while(guard, remaining, |done| !*done);
            }
        }
    }
}

fn collect_stream(
    shared: &(Mutex<StreamState>, Condvar),
    deadline: Option<Instant>,
) -> (Vec<u8>, Option<io::Error>, ChildBufferReservation) {
    let (lock, cvar) = shared;
    let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    let mut state = match deadline {
        None => cvar
            .wait_while(guard, |s| !s.done)
            .unwrap_or_else(|e| e.into_inner()),
        Some(dl) => {
            let remaining = dl.saturating_duration_since(Instant::now());
            if !s_done(&guard) && !remaining.is_zero() {
                cvar.wait_timeout_while(guard, remaining, |s| !s.done)
                    .map(|(g, _)| g)
                    .unwrap_or_else(|e| e.into_inner().0)
            } else {
                guard
            }
        }
    };
    // R3-L2: detach ONLY the currently buffered bytes' charge. The
    // returned reservation keeps the same counter, while
    // `state.reservation` keeps its counter (with `bytes` zeroed) so a
    // reader that is still running charges any refill against the
    // shared budget instead of growing an uncounted (counter-less)
    // reservation; its charge is released when the worker's
    // `StreamState` drops.
    let detached = ChildBufferReservation {
        counter: state.reservation.counter.clone(),
        bytes: state.reservation.bytes,
    };
    state.reservation.bytes = 0;
    (std::mem::take(&mut state.buf), state.err.take(), detached)
}

fn s_done(state: &StreamState) -> bool {
    state.done
}

fn wait_with_timeout(
    child: &mut Child,
    timeout_ms: Option<u64>,
    kill_flag: &AtomicBool,
) -> io::Result<(ExitStatus, bool, bool)> {
    // NCP-15 defence in depth: `Some(0)` means "no timeout" (Node treats
    // `timeout <= 0` as unset), never an already-expired deadline.
    let deadline = match timeout_ms.filter(|ms| *ms > 0) {
        Some(ms) => Some(
            Instant::now()
                .checked_add(Duration::from_millis(ms))
                .ok_or_else(|| {
                    io::Error::new(
                        io::ErrorKind::InvalidInput,
                        "timeout_ms overflows monotonic clock",
                    )
                })?,
        ),
        None => None,
    };
    // EX-1/EX-2: fast children (`/bin/true`, `/bin/echo hi`) exit within
    // ~1 ms of spawn. A bounded 2 ms spin (`try_wait` + `yield_now`)
    // catches them at exit instead of after a 1→10 ms sleep tick; longer
    // children then park in 1 ms sleeps (still 10× finer than the old
    // doubling backoff, at negligible wakeup cost for a blocking call).
    let spin_until = Instant::now() + Duration::from_millis(2);

    loop {
        if let Some(status) = child.try_wait()? {
            return Ok((status, false, false));
        }

        // Shared-budget exhaustion kills the child immediately instead of
        // letting it keep producing unretained output.
        if kill_flag.load(Ordering::Acquire) {
            let killed_by_host = child.kill().is_ok();
            let status = child.wait()?;
            return Ok((status, false, killed_by_host));
        }

        let now = Instant::now();
        if deadline.is_some_and(|at| now >= at) {
            let killed_by_host = child.kill().is_ok();
            let status = child.wait()?;
            return Ok((status, true, killed_by_host));
        }

        if now < spin_until {
            std::thread::yield_now();
            continue;
        }
        let sleep = match deadline {
            Some(at) => Duration::from_millis(1).min(at.saturating_duration_since(now)),
            None => Duration::from_millis(1),
        };
        std::thread::sleep(sleep);
    }
}

/// Returns the POSIX signal name when `status` was a signal termination.
///
/// Always `None` on non-Unix targets. [`std::process::Child::kill`] is
/// `SIGKILL` on Unix, so a killed child reports `"SIGKILL"` here.
///
/// # Example
///
/// ```
/// use vaeljs_node_core::child_process::extract_signal;
///
/// fn _uses(status: &std::process::ExitStatus) {
///     let _ = extract_signal(status);
/// }
/// ```
#[cfg(unix)]
pub fn extract_signal(status: &ExitStatus) -> Option<String> {
    use std::os::unix::process::ExitStatusExt as _;

    status.signal().map(signal_name)
}

/// Returns the POSIX signal name when `status` was a signal termination.
///
/// Always `None` on non-Unix targets.
///
/// # Example
///
/// ```
/// use vaeljs_node_core::child_process::extract_signal;
///
/// fn _uses(status: &std::process::ExitStatus) {
///     let _ = extract_signal(status);
/// }
/// ```
#[cfg(not(unix))]
pub fn extract_signal(_status: &ExitStatus) -> Option<String> {
    None
}

#[cfg(unix)]
fn signal_name(sig: i32) -> String {
    match sig {
        1 => "SIGHUP".to_owned(),
        2 => "SIGINT".to_owned(),
        3 => "SIGQUIT".to_owned(),
        4 => "SIGILL".to_owned(),
        5 => "SIGTRAP".to_owned(),
        6 => "SIGABRT".to_owned(),
        8 => "SIGFPE".to_owned(),
        9 => "SIGKILL".to_owned(),
        11 => "SIGSEGV".to_owned(),
        13 => "SIGPIPE".to_owned(),
        14 => "SIGALRM".to_owned(),
        15 => "SIGTERM".to_owned(),
        #[cfg(target_os = "linux")]
        10 => "SIGUSR1".to_owned(),
        #[cfg(target_os = "linux")]
        12 => "SIGUSR2".to_owned(),
        #[cfg(target_os = "macos")]
        30 => "SIGUSR1".to_owned(),
        #[cfg(target_os = "macos")]
        31 => "SIGUSR2".to_owned(),
        other => format!("SIG{other}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::error::NodeCoreErrorCode;

    #[test]
    fn validates_program_args_and_env() {
        assert_eq!(
            spawn_sync("", &[], &SpawnOptions::default())
                .unwrap_err()
                .code(),
            NodeCoreErrorCode::InvalidInput
        );
        assert_eq!(
            spawn_sync("echo\0bad", &[], &SpawnOptions::default())
                .unwrap_err()
                .code(),
            NodeCoreErrorCode::InvalidInput
        );
        assert_eq!(
            spawn_sync("echo", &["a\0b".to_owned()], &SpawnOptions::default())
                .unwrap_err()
                .code(),
            NodeCoreErrorCode::InvalidInput
        );
        let opts = SpawnOptions {
            env: Some(vec![("BAD=KEY".to_owned(), "v".to_owned())]),
            ..SpawnOptions::default()
        };
        assert_eq!(
            spawn_sync("echo", &[], &opts).unwrap_err().code(),
            NodeCoreErrorCode::InvalidInput
        );
    }

    #[test]
    fn missing_executable_returns_not_found() {
        let err = spawn_sync(
            "vaeljs_nonexistent_binary_999999",
            &[],
            &SpawnOptions::default(),
        )
        .unwrap_err();
        assert_eq!(err.code(), NodeCoreErrorCode::NotFound);
    }

    #[test]
    fn huge_timeout_ms_returns_invalid_input_instead_of_panicking() {
        let err = deadline_from_duration(Instant::now(), Duration::MAX).unwrap_err();
        assert_eq!(err.code(), NodeCoreErrorCode::InvalidInput);

        let opts = SpawnOptions {
            timeout_ms: Some(u64::MAX),
            ..SpawnOptions::default()
        };
        if let Err(err) = spawn_sync("vaeljs_nonexistent_binary_999999", &[], &opts) {
            assert!(matches!(
                err.code(),
                NodeCoreErrorCode::InvalidInput | NodeCoreErrorCode::NotFound
            ));
        }
    }

    #[test]
    fn max_buffer_above_cap_is_rejected() {
        let opts = SpawnOptions {
            max_buffer: MAX_MAX_BUFFER + 1,
            ..SpawnOptions::default()
        };
        let err = spawn_sync("echo", &[], &opts).expect_err("oversized max_buffer must fail");
        assert_eq!(err.code(), NodeCoreErrorCode::InputTooLarge);
    }

    #[test]
    fn resolve_bare_program_in_path_skips_relative_and_cwd_entries() {
        let tmp = tempfile::tempdir().unwrap();
        let abs_bin = tmp.path().join("bin");
        std::fs::create_dir_all(&abs_bin).unwrap();
        let tool_exe = abs_bin.join("mytool.exe");
        std::fs::write(&tool_exe, b"stub").unwrap();

        let pathext = OsStr::new(".com;.exe");
        let rel_path = OsStr::new(".;relative_dir");
        assert_eq!(
            resolve_bare_program_in_path("mytool", Some(rel_path), Some(pathext), ';'),
            None
        );

        let mixed = format!(".;{};{}", "relative_dir", abs_bin.display());
        let resolved =
            resolve_bare_program_in_path("mytool", Some(OsStr::new(&mixed)), Some(pathext), ';')
                .expect("should resolve from absolute PATH entry");
        assert_eq!(resolved, tool_exe);

        let with_ext = resolve_bare_program_in_path(
            "mytool.exe",
            Some(OsStr::new(&mixed)),
            Some(pathext),
            ';',
        )
        .expect("should resolve bare name with explicit extension");
        assert_eq!(with_ext, tool_exe);
        assert!(is_bare_program_name("mytool.exe"));
        assert!(!is_bare_program_name("./mytool.exe"));
        assert!(!is_bare_program_name(r"C:\bin\mytool.exe"));
    }

    #[test]
    fn resolve_bare_program_in_path_handles_quoted_dirs_and_dotted_names() {
        let tmp = tempfile::tempdir().unwrap();
        let quoted_bin = tmp.path().join("quoted dir");
        std::fs::create_dir_all(&quoted_bin).unwrap();
        let dotted_exe = quoted_bin.join("my.tool.exe");
        std::fs::write(&dotted_exe, b"stub").unwrap();
        let exact_dotted = quoted_bin.join("exact.bin");
        std::fs::write(&exact_dotted, b"stub").unwrap();

        let pathext = OsStr::new(".com;.exe");
        let quoted_path = format!("\"relative\";\"{}\";\"\"", quoted_bin.display());
        let resolved_dotted = resolve_bare_program_in_path(
            "my.tool",
            Some(OsStr::new(&quoted_path)),
            Some(pathext),
            ';',
        )
        .expect("dotted bare command name should resolve with PATHEXT from quoted PATH entry");
        assert_eq!(resolved_dotted, dotted_exe);

        let resolved_exact = resolve_bare_program_in_path(
            "exact.bin",
            Some(OsStr::new(&quoted_path)),
            Some(pathext),
            ';',
        )
        .expect("exact dotted command name should resolve when present without PATHEXT suffix");
        assert_eq!(resolved_exact, exact_dotted);

        assert_eq!(
            resolve_bare_program_in_path(
                "missing.exe",
                Some(OsStr::new(&quoted_path)),
                Some(pathext),
                ';',
            ),
            None
        );
    }

    #[test]
    fn resolve_bare_program_in_path_refuses_batch_files() {
        // NCP-02: `.cmd`/`.bat` matches must never resolve (std would run
        // them through `cmd.exe`); `.exe` in the same dir still resolves.
        let tmp = tempfile::tempdir().unwrap();
        let abs_bin = tmp.path().join("bin");
        std::fs::create_dir_all(&abs_bin).unwrap();
        std::fs::write(abs_bin.join("mytool.cmd"), b"stub").unwrap();
        std::fs::write(abs_bin.join("mytool.bat"), b"stub").unwrap();
        let mixed = abs_bin.display().to_string();
        let pathext = OsStr::new(".com;.exe;.bat;.cmd");
        assert_eq!(
            resolve_bare_program_in_path("mytool", Some(OsStr::new(&mixed)), Some(pathext), ';'),
            None
        );
        assert_eq!(
            resolve_bare_program_in_path(
                "mytool.cmd",
                Some(OsStr::new(&mixed)),
                Some(pathext),
                ';'
            ),
            None
        );
        std::fs::write(abs_bin.join("mytool.exe"), b"stub").unwrap();
        assert_eq!(
            resolve_bare_program_in_path("mytool", Some(OsStr::new(&mixed)), Some(pathext), ';'),
            Some(abs_bin.join("mytool.exe"))
        );
    }

    #[test]
    fn batch_detection_strips_trailing_spaces_and_dots() {
        // SEC-H3: Windows strips trailing spaces/dots, so these spellings
        // are batch files and must never resolve or spawn.
        assert!(has_batch_extension(r"C:\dir\evil.cmd."));
        assert!(has_batch_extension(r"C:\dir\evil.bat "));
        assert!(has_batch_extension("evil.cmd."));
        assert!(has_batch_extension("evil.BAT "));
        assert!(has_batch_extension("evil.cmd...  "));
        assert!(!has_batch_extension("evil.exe."));
        assert!(!has_batch_extension("evil.txt "));
        assert!(path_has_batch_extension(Path::new(r"C:\dir\evil.cmd.")));
        assert!(!path_has_batch_extension(Path::new(r"C:\dir\evil.exe.")));

        let tmp = tempfile::tempdir().unwrap();
        let abs_bin = tmp.path().join("bin");
        std::fs::create_dir_all(&abs_bin).unwrap();
        std::fs::write(abs_bin.join("mytool.cmd"), b"stub").unwrap();
        std::fs::write(abs_bin.join("mytool.exe"), b"stub").unwrap();
        // REV-3 (R3): the ".BAT ;.CMD." -> None assertion needs a dir
        // with NO mytool.exe: filtering batch PATHEXT entries falls back
        // to .COM/.EXE probing, which finds mytool.exe in `mixed` on
        // every platform (incl. Windows CI).
        let batch_only = tmp.path().join("batch_only");
        std::fs::create_dir_all(&batch_only).unwrap();
        std::fs::write(batch_only.join("mytool.bat"), b"stub").unwrap();
        std::fs::write(batch_only.join("mytool.cmd"), b"stub").unwrap();
        let mixed = abs_bin.display().to_string();
        // Trailing-space/dot spellings of the batch name refuse outright.
        assert_eq!(
            resolve_bare_program_in_path(
                "mytool.cmd.",
                Some(OsStr::new(&mixed)),
                Some(OsStr::new(".COM;.EXE")),
                ';'
            ),
            None
        );
        assert_eq!(
            resolve_bare_program_in_path(
                "mytool.bat ",
                Some(OsStr::new(&mixed)),
                Some(OsStr::new(".COM;.EXE")),
                ';'
            ),
            None
        );
        // PATHEXT entries with trailing spaces/dots are still batch-filtered.
        let batch_only_path = batch_only.display().to_string();
        assert_eq!(
            resolve_bare_program_in_path(
                "mytool",
                Some(OsStr::new(&batch_only_path)),
                Some(OsStr::new(".BAT ;.CMD.")),
                ';'
            ),
            None
        );
        assert_eq!(
            resolve_bare_program_in_path(
                "mytool",
                Some(OsStr::new(&mixed)),
                Some(OsStr::new(".BAT;.exe.")),
                ';'
            ),
            Some(abs_bin.join("mytool.exe"))
        );
    }

    #[cfg(unix)]
    #[test]
    fn timeout_zero_means_no_timeout() {
        // NCP-15: `Some(0)` must not become an expired deadline.
        let opts = SpawnOptions {
            timeout_ms: Some(0),
            ..SpawnOptions::default()
        };
        let out = spawn_sync("true", &[], &opts).expect("true should spawn");
        assert_eq!(out.status, Some(0));
        assert!(!out.timed_out);
        assert!(out.pid > 0);
    }

    #[test]
    fn stdio_mode_parse_rejects_ipc_and_defaults_to_pipe() {
        assert_eq!(StdioMode::parse("pipe"), Some(StdioMode::Pipe));
        assert_eq!(StdioMode::parse("inherit"), Some(StdioMode::Inherit));
        assert_eq!(StdioMode::parse("ignore"), Some(StdioMode::Ignore));
        assert_eq!(StdioMode::parse("ipc"), None);
        assert_eq!(StdioMode::default(), StdioMode::Pipe);
        assert_eq!(SpawnOptions::default().stdout_mode, StdioMode::Pipe);
    }

    #[cfg(unix)]
    #[test]
    fn shared_budget_exceeded_truncates_and_reservation_releases() {
        // Pre-charge the shared budget to within 10 bytes of the ceiling;
        // echoing 101 bytes must trip budget_exceeded instead of retaining.
        let counter = Arc::new(AtomicUsize::new(0));
        let mut precharge = ChildBufferReservation::with_counter(Some(Arc::clone(&counter)));
        assert!(precharge.try_grow(MAX_TOTAL_CHILD_BUFFER - 10));
        let arg = "x".repeat(100);
        let (out, reservation) =
            spawn_sync_with_budget("echo", &[arg], &SpawnOptions::default(), Some(&counter))
                .expect("echo should spawn");
        assert!(out.budget_exceeded, "shared budget must flag exceedance");
        assert!(out.truncated);
        assert_eq!(
            counter.load(Ordering::Acquire),
            MAX_TOTAL_CHILD_BUFFER - 10 + reservation.bytes(),
            "retained bytes stay charged until the reservation drops"
        );
        drop(reservation);
        assert_eq!(
            counter.load(Ordering::Acquire),
            MAX_TOTAL_CHILD_BUFFER - 10,
            "dropping the reservation releases every charged byte"
        );
        // Small output under a fresh budget succeeds and charges exactly
        // the retained bytes.
        let counter2 = Arc::new(AtomicUsize::new(0));
        let (out2, reservation2) = spawn_sync_with_budget(
            "echo",
            &["hi".to_owned()],
            &SpawnOptions {
                max_buffer: MAX_MAX_BUFFER,
                ..SpawnOptions::default()
            },
            Some(&counter2),
        )
        .expect("small echo should succeed");
        assert!(!out2.budget_exceeded);
        assert_eq!(out2.stdout, b"hi\n");
        assert_eq!(reservation2.bytes(), out2.stdout.len() + out2.stderr.len());
    }

    #[cfg(unix)]
    #[test]
    fn ignore_stdio_does_not_capture_output() {
        let opts = SpawnOptions {
            stdout_mode: StdioMode::Ignore,
            stderr_mode: StdioMode::Ignore,
            ..SpawnOptions::default()
        };
        let out = spawn_sync("true", &[], &opts).expect("true should spawn");
        assert_eq!(out.status, Some(0));
        assert!(out.stdout.is_empty());
        assert!(out.stderr.is_empty());
    }
}
