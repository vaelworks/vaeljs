//! Phase 4B runtime `net` permission enforcement on the V8 engine:
//! `vael:s3`, `vael:ssh`, `vael:redis`/`vael:nats`/`vael:amqp`,
//! `vael:otel`, and runtime remote (`https:`) module imports,
//! checked against local ephemeral servers with atomic hit
//! counters proving that a denied effect never reaches the peer.
//!
//! The Lite twin of this suite is
//! `vaeljs-lite-core/tests/permissions_net_services.rs` (minus
//! messaging, which is V8-only). Each test is feature-gated on the
//! exact feature its guest import needs (`vael-s3`, `vael-otel`,
//! `vael-redis`/`vael-nats`/`vael-amqp`); `vael:ssh` and runtime
//! remote imports are unconditional in this crate, so their tests
//! always run. The file therefore still compiles (and covers
//! ssh/remote) under `--no-default-features`.

#![cfg(not(target_arch = "wasm32"))]

use std::collections::HashMap;
#[cfg(any(feature = "vael-s3", feature = "vael-otel", feature = "vael-redis"))]
use std::io::BufRead;
#[cfg(any(feature = "vael-s3", feature = "vael-otel", feature = "vael-redis"))]
use std::io::BufReader;
use std::io::Read;
#[cfg(any(feature = "vael-s3", feature = "vael-otel", feature = "vael-redis"))]
use std::io::Write;
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};

use vaeljs_core::permissions::{PermissionEngine, PermissionPolicy, parse_cli_permission_flag};
use vaeljs_core::{RemoteOptions, Runtime, RuntimeOptions};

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
        .run_source("permissions-net-services-test.js", source)
        .expect("permission script succeeds");
}

fn flags(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

fn wait_until(timeout: Duration, condition: impl Fn() -> bool) {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if condition() {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
    assert!(condition(), "condition not met within {timeout:?}");
}

// ---------------------------------------------------------------------------
// Counting TCP server: counts accepted connections, optionally
// answers HTTP itself (S3 mock / OTLP collector), or just closes
// (SSH / messaging / TLS-import peers).
// ---------------------------------------------------------------------------

#[derive(Default)]
#[allow(dead_code)] // `objects` is only touched by the vael-s3 mock.
struct MockState {
    objects: HashMap<String, Vec<u8>>,
}

struct CountingEcho {
    addr: SocketAddr,
    hits: Arc<AtomicUsize>,
    stop: Arc<AtomicBool>,
    handle: Option<thread::JoinHandle<()>>,
}

impl CountingEcho {
    fn start(
        handler: impl Fn(&mut TcpStream, &Arc<Mutex<MockState>>) + Send + Sync + 'static,
    ) -> Self {
        Self::start_shared(handler, Arc::new(Mutex::new(MockState::default())))
    }

    fn start_shared(
        handler: impl Fn(&mut TcpStream, &Arc<Mutex<MockState>>) + Send + Sync + 'static,
        state: Arc<Mutex<MockState>>,
    ) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind counting server");
        let addr = listener.local_addr().expect("local addr");
        let hits = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let hits_c = Arc::clone(&hits);
        let stop_c = Arc::clone(&stop);
        let handler = Arc::new(handler);
        let handle = thread::spawn(move || {
            for stream in listener.incoming() {
                if stop_c.load(Ordering::Relaxed) {
                    break;
                }
                let Ok(mut stream) = stream else { continue };
                hits_c.fetch_add(1, Ordering::Relaxed);
                let handler = Arc::clone(&handler);
                let state = Arc::clone(&state);
                thread::spawn(move || handler(&mut stream, &state));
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

    fn port(&self) -> u16 {
        self.addr.port()
    }

    #[cfg(any(feature = "vael-s3", feature = "vael-otel"))]
    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.addr.port())
    }
}

impl Drop for CountingEcho {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        // Wake the accept loop so the thread can exit.
        let _ = TcpStream::connect(self.addr);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

/// Minimal path-style S3 mock (GET/PUT/HEAD) with hit counting.
#[cfg(feature = "vael-s3")]
fn start_s3_mock() -> CountingEcho {
    CountingEcho::start(|stream, state| {
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut request_line = String::new();
        if reader.read_line(&mut request_line).is_err() {
            return;
        }
        let mut headers: HashMap<String, String> = HashMap::new();
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).is_err() {
                return;
            }
            let trimmed = line.trim_end_matches(['\r', '\n']);
            if trimmed.is_empty() {
                break;
            }
            if let Some((name, value)) = trimmed.split_once(':') {
                headers.insert(name.trim().to_ascii_lowercase(), value.trim().to_owned());
            }
        }
        let len: usize = headers
            .get("content-length")
            .and_then(|v| v.parse().ok())
            .unwrap_or(0);
        let mut body = vec![0u8; len];
        let _ = reader.read_exact(&mut body);
        let parts: Vec<&str> = request_line.split_whitespace().collect();
        if parts.len() < 2 {
            return;
        }
        let (method, raw) = (parts[0], parts[1]);
        let path = raw.split('?').next().unwrap_or(raw);
        let mut st = state.lock().unwrap();
        let (status, resp_body, extra): (u16, Vec<u8>, Vec<(String, String)>) = match method {
            "PUT" => {
                st.objects.insert(path.to_owned(), body);
                (200, Vec::new(), vec![("etag".into(), "\"put\"".into())])
            }
            "HEAD" => match st.objects.get(path) {
                Some(bytes) => (
                    200,
                    Vec::new(),
                    vec![
                        ("content-length".into(), bytes.len().to_string()),
                        ("etag".into(), "\"etag\"".into()),
                    ],
                ),
                None => (404, Vec::new(), vec![]),
            },
            "GET" => match st.objects.get(path) {
                Some(bytes) => (200, bytes.clone(), vec![("etag".into(), "\"etag\"".into())]),
                None => (
                    404,
                    b"<Error><Code>NoSuchKey</Code><Message>missing</Message></Error>".to_vec(),
                    vec![],
                ),
            },
            _ => (501, Vec::new(), vec![]),
        };
        let reason = if status == 200 { "OK" } else { "Error" };
        let mut response = format!("HTTP/1.1 {status} {reason}\r\n");
        if !extra.iter().any(|(n, _)| n == "content-length") {
            response.push_str(&format!("content-length: {}\r\n", resp_body.len()));
        }
        for (name, value) in &extra {
            response.push_str(&format!("{name}: {value}\r\n"));
        }
        response.push_str("connection: close\r\n\r\n");
        let _ = stream.write_all(response.as_bytes());
        let _ = stream.write_all(&resp_body);
        let _ = stream.flush();
    })
}

#[cfg(feature = "vael-s3")]
#[test]
fn s3_endpoint_and_revoke_enforcement() {
    let server = start_s3_mock();
    let endpoint = server.url("");
    let cfg = format!(
        r#"{{ bucket: "testbucket", endpoint: {endpoint:?}, region: "us-east-1", accessKeyId: "AKIDEXAMPLE", secretAccessKey: "test-secret", allowInsecureHttp: true, allowPrivateIps: true }}"#
    );

    // Allowed: explicit credentials + connect grant reach the mock.
    run_scoped(
        &format!(
            r#"
import {{ S3Client }} from "vael:s3";
const client = new S3Client({cfg});
client.writeSync("a.txt", "hello-s3");
if (client.textSync("a.txt") !== "hello-s3") throw new Error("s3 allowed roundtrip");
{{
    const reader = client.file("a.txt").stream().getReader();
    let streamed = "";
    const dec = new TextDecoder();
    for (;;) {{
        const part = await reader.read();
        if (part.done) break;
        streamed += dec.decode(part.value, {{ stream: true }});
    }}
    if (streamed !== "hello-s3") throw new Error("s3 allowed stream roundtrip: " + streamed);
}}
const presigned = client.presign("a.txt", {{ expiresIn: 600 }});
if (!presigned.includes("testbucket/a.txt")) throw new Error("presign shape");
"#
        ),
        &flags(&[
            "--allow-net=connect@host:127.0.0.1",
            "--allow-net=dns@name:localhost",
        ]),
    );
    let after_allowed = server.hits();
    assert!(
        after_allowed >= 2,
        "allowed s3 reached server: {after_allowed}"
    );

    // Denied endpoint (no connect grant): zero further hits, stable code.
    run_scoped(
        &format!(
            r#"
import {{ S3Client }} from "vael:s3";
const client = new S3Client({cfg});
let code = null;
try {{ client.writeSync("b.txt", "denied"); }} catch (e) {{ code = e.code; }}
if (code !== "VAEL_PERMISSION_DENIED") throw new Error("s3 denied code, got " + code);
let code2 = null;
try {{ await client.text("a.txt"); }} catch (e) {{ code2 = e.code; }}
if (code2 !== "VAEL_PERMISSION_DENIED") throw new Error("s3 async denied code, got " + code2);
"#
        ),
        &flags(&["--allow-net=dns@name:localhost"]),
    );
    assert_eq!(server.hits(), after_allowed, "denied s3 must not connect");

    // Presign stays pure even with no net grant at all.
    run_scoped(
        &format!(
            r#"
import {{ S3Client }} from "vael:s3";
const client = new S3Client({cfg});
const url = client.presign("a.txt", {{ expiresIn: 60 }});
if (!url.includes("X-Amz-Signature=")) throw new Error("presign under deny-all");
"#
        ),
        &flags(&[]),
    );
    assert_eq!(server.hits(), after_allowed, "presign must not connect");

    // Post-revoke: a previously allowed client is denied on the
    // next request (sync and async), with no new connection. The
    // stream chunk recheck lives in the std stream reader; at the
    // JS facade layer a mid-stream denial surfaces through the
    // stream pull machinery, so this section asserts the
    // deterministic post-revoke request denial.
    let hits_before_revoke = server.hits();
    run_scoped(
        &format!(
            r#"
import {{ S3Client }} from "vael:s3";
const client = new S3Client({cfg});
client.writeSync("big.txt", "x".repeat(4096));
Vael.permissions.revokeSync({{ domain: "net", verb: "connect" }});
let code = null;
try {{ client.textSync("a.txt"); }} catch (e) {{ code = e.code; }}
if (code !== "VAEL_PERMISSION_DENIED") throw new Error("post-revoke code, got " + code);
let code2 = null;
try {{ await client.text("a.txt"); }} catch (e) {{ code2 = e.code; }}
if (code2 !== "VAEL_PERMISSION_DENIED") throw new Error("async post-revoke code, got " + code2);
"#
        ),
        &flags(&["--allow-net=connect@host:127.0.0.1"]),
    );
    assert_eq!(
        server.hits(),
        hits_before_revoke + 1,
        "only the pre-revoke write may reach the server"
    );
}

#[cfg(all(feature = "vael-s3", feature = "node-compat"))]
#[test]
fn s3_env_key_enforcement_in_worker() {
    let server = start_s3_mock();
    let endpoint = server.url("");
    // Seed the object with explicit credentials.
    run_scoped(
        &format!(
            r#"
import {{ S3Client }} from "vael:s3";
const c = new S3Client({{ bucket: "testbucket", endpoint: {endpoint:?}, region: "us-east-1", accessKeyId: "AKIDEXAMPLE", secretAccessKey: "test-secret", allowInsecureHttp: true, allowPrivateIps: true }});
c.writeSync("env.txt", "from-store");
c.close();
"#
        ),
        &flags(&["--allow-net=connect@host:127.0.0.1"]),
    );
    for (key, value) in [
        ("S3_ACCESS_KEY_ID", "AKIDEXAMPLE"),
        ("S3_SECRET_ACCESS_KEY", "test-secret"),
        ("S3_REGION", "us-east-1"),
        ("S3_ENDPOINT", endpoint.as_str()),
        ("S3_BUCKET", "testbucket"),
    ] {
        // SAFETY: test-local vars, restored below.
        unsafe { std::env::set_var(key, value) }
    }
    let worker_script = |expect_ok: bool| {
        format!(
            r#"
import {{ Worker }} from "node:worker_threads";
const w = new Worker(`
    import * as wt from "node:worker_threads";
    import {{ S3Client }} from "vael:s3";
    const {{ parentPort }} = wt;
    try {{
        const fromEnv = S3Client.fromEnv({{ allowInsecureHttp: true, allowPrivateIps: true }});
        const text = fromEnv.textSync("env.txt");
        parentPort.postMessage({{ ok: true, text }});
    }} catch (e) {{
        parentPort.postMessage({{ ok: false, code: e.code || null, message: String(e && e.message || e) }});
    }}
    parentPort.close();
`, {{ eval: true }});
const exited = new Promise((resolve) => w.once("exit", resolve));
const report = await new Promise((resolve, reject) => {{
    w.once("message", resolve);
    w.once("error", reject);
}});
await exited;
if ({expect_ok}) {{
    if (!report || report.ok !== true || report.text !== "from-store") {{
        throw new Error("allowed worker fromEnv failed: " + JSON.stringify(report));
    }}
}} else {{
    if (!report || report.ok !== false) {{
        throw new Error("env-denied worker fromEnv unexpectedly succeeded: " + JSON.stringify(report));
    }}
}}
"#
        )
    };
    let run_worker = |extra_flags: &[&str], expect_ok: bool| {
        let mut all = vec![
            "--allow-net=connect@host:127.0.0.1",
            "--allow-env=read@glob:S3_*",
            "--allow-run=worker@entry:eval",
        ];
        all.extend_from_slice(extra_flags);
        let engine = scoped_engine(&flags(&all));
        let mut runtime =
            Runtime::with_options(RuntimeOptions::new().with_permissions(engine)).expect("runtime");
        runtime
            .run_source("s3-env-worker-test.js", &worker_script(expect_ok))
            .expect("worker env script");
    };
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // Allowed env reads: the worker store supplies credentials.
        run_worker(&[], true);
        let after_allowed = server.hits();
        assert!(after_allowed >= 1, "allowed worker fromEnv reached server");
        // Denied access-key read: use fails closed and no request
        // is made.
        run_worker(&["--deny-env=read@key:S3_ACCESS_KEY_ID"], false);
        assert_eq!(
            server.hits(),
            after_allowed,
            "env-denied s3 must not connect"
        );
    }));
    for key in [
        "S3_ACCESS_KEY_ID",
        "S3_SECRET_ACCESS_KEY",
        "S3_REGION",
        "S3_ENDPOINT",
        "S3_BUCKET",
    ] {
        // SAFETY: test-local cleanup of the vars set above.
        unsafe { std::env::remove_var(key) }
    }
    if let Err(payload) = result {
        std::panic::resume_unwind(payload);
    }
}

// ---------------------------------------------------------------------------
// vael:ssh
// ---------------------------------------------------------------------------

/// Builds a valid pinned Ed25519 host-key wire blob as JS numbers
/// (derived from a fixed seed via neotales-ssh, like the ssh suite).
#[cfg(not(target_arch = "wasm32"))]
fn ssh_hostkey_js_array() -> String {
    use neotales_ssh::hostkey::Ed25519Signer;
    let mut seed = [7u8; 32];
    let blob = Ed25519Signer::from_seed(&mut seed)
        .public_key_blob()
        .expect("host key blob");
    let nums: Vec<String> = blob.iter().map(|b| b.to_string()).collect();
    format!("Uint8Array.from([{}])", nums.join(","))
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn ssh_connect_and_agent_enforcement() {
    // Counting peer: accepts then closes, so an allowed dial fails
    // the handshake but still proves reachability.
    let server = CountingEcho::start(|stream, _| {
        let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
        let mut buf = [0u8; 1024];
        let _ = stream.read(&mut buf);
    });
    let port = server.port();
    let host_key = ssh_hostkey_js_array();

    // Denied: no net grant at all -> permission error, zero hits.
    run_scoped(
        &format!(
            r#"
import {{ connectSync }} from "vael:ssh";
let code = null;
try {{
    connectSync({{ host: "127.0.0.1", port: {port}, username: "u", password: "p", hostKey: {host_key}, connectTimeoutMs: 2000 }});
}} catch (e) {{ code = e.code; }}
if (code !== "VAEL_PERMISSION_DENIED") throw new Error("ssh denied code, got " + code);
"#
        ),
        &flags(&[]),
    );
    assert_eq!(server.hits(), 0, "denied ssh must not dial");

    // Allowed: dial reaches the peer (then handshake fails, which
    // is fine — the error must not be a permission denial).
    run_scoped(
        &format!(
            r#"
import {{ connectSync }} from "vael:ssh";
let code = null;
try {{
    connectSync({{ host: "127.0.0.1", port: {port}, username: "u", password: "p", hostKey: {host_key}, connectTimeoutMs: 3000 }});
}} catch (e) {{ code = e.code; }}
if (code === "VAEL_PERMISSION_DENIED") throw new Error("ssh allowed must not be permission-denied");
if (!code) throw new Error("ssh allowed dial should fail handshake against the counting peer");
"#
        ),
        &flags(&["--allow-net=connect@host:127.0.0.1"]),
    );
    wait_until(Duration::from_secs(3), || server.hits() >= 1);
    let _after_allowed = server.hits();

    // Agent denied (no sys:control agent / ipc grant): fails
    // before dialing the SSH host or contacting any agent.
    #[cfg(unix)]
    run_scoped(
        &format!(
            r#"
import {{ connectSync }} from "vael:ssh";
let code = null;
try {{
    connectSync({{ host: "127.0.0.1", port: {port}, username: "u", agentSocket: "/nonexistent-vael-test/agent.sock", hostKey: {host_key}, connectTimeoutMs: 2000 }});
}} catch (e) {{ code = e.code; }}
if (code !== "VAEL_PERMISSION_DENIED") throw new Error("ssh agent denied code, got " + code);
"#
        ),
        &flags(&["--allow-net=connect@host:127.0.0.1"]),
    );
    #[cfg(unix)]
    assert_eq!(
        server.hits(),
        _after_allowed,
        "agent-denied ssh must not dial"
    );
}

// ---------------------------------------------------------------------------
// vael:otel
// ---------------------------------------------------------------------------

#[cfg(all(feature = "vael-otel", not(target_arch = "wasm32")))]
fn start_otlp_collector() -> CountingEcho {
    CountingEcho::start(|stream, _| {
        let mut reader = BufReader::new(stream.try_clone().unwrap());
        let mut request_line = String::new();
        if reader.read_line(&mut request_line).is_err() {
            return;
        }
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line).is_err() {
                return;
            }
            if line.trim().is_empty() {
                break;
            }
        }
        // Protobuf success: 200 with an empty body.
        let _ =
            stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\nConnection: close\r\n\r\n");
        let _ = stream.flush();
    })
}

#[cfg(all(feature = "vael-otel", not(target_arch = "wasm32")))]
#[test]
fn otel_telemetry_and_endpoint_enforcement() {
    let server = start_otlp_collector();
    let endpoint = server.url("");
    let exporter_js = format!(
        r#"createOtlpExporter({{ endpoint: {endpoint:?}, allowLoopback: true, allowInsecureLoopback: true, timeoutMs: 3000 }})"#
    );
    let emit_js = r#"
{
    const provider = new OtlpLogProvider(exp);
    provider.emit({ timestamp: new Date().toISOString(), level: "info", target: "test", logger: "test", message: "hello", fields: {} });
}
"#;

    // Sys telemetry denied: creation itself is refused.
    run_scoped(
        &format!(
            r#"
import {{ createOtlpExporter, OtlpLogProvider }} from "vael:otel";
let code = null;
try {{ const exp = {exporter_js}; }} catch (e) {{ code = e.code; }}
if (code !== "VAEL_PERMISSION_DENIED") throw new Error("otel sys-denied code, got " + code);
"#
        ),
        &flags(&["--allow-net=connect@host:127.0.0.1"]),
    );
    assert_eq!(server.hits(), 0, "sys-denied otel must not export");

    // Endpoint denied (sys allowed, net not): flush rejects, 0 hits.
    run_scoped(
        &format!(
            r#"
import {{ createOtlpExporter, OtlpLogProvider }} from "vael:otel";
const exp = {exporter_js};
{emit_js}
let code = null;
try {{ await exp.flush(3000); }} catch (e) {{ code = e.code; }}
if (code !== "VAEL_PERMISSION_DENIED") throw new Error("otel net-denied flush code, got " + code);
try {{ exp[Symbol.dispose](); }} catch {{}}
"#
        ),
        &flags(&["--allow-sys=control@resource:telemetry"]),
    );
    assert_eq!(server.hits(), 0, "net-denied otlp flush must not connect");

    // Allowed: flush delivers to the collector; after revokeSync
    // the next flush is denied with no new connection.
    run_scoped(
        &format!(
            r#"
import {{ createOtlpExporter, OtlpLogProvider }} from "vael:otel";
const exp = {exporter_js};
{emit_js}
await exp.flush(3000);
Vael.permissions.revokeSync({{ domain: "net", verb: "connect" }});
{emit_js}
let code = null;
try {{ await exp.flush(3000); }} catch (e) {{ code = e.code; }}
if (code !== "VAEL_PERMISSION_DENIED") throw new Error("otel post-revoke flush code, got " + code);
try {{ exp[Symbol.dispose](); }} catch {{}}
"#
        ),
        &flags(&[
            "--allow-sys=control@resource:telemetry",
            "--allow-net=connect@host:127.0.0.1",
        ]),
    );
    wait_until(Duration::from_secs(3), || server.hits() >= 1);
    assert_eq!(
        server.hits(),
        1,
        "exactly the allowed flush reached the collector"
    );
}

// ---------------------------------------------------------------------------
// vael:redis / vael:nats / vael:amqp (one counting peer each)
// ---------------------------------------------------------------------------

#[cfg(not(target_arch = "wasm32"))]
fn counting_close_peer() -> CountingEcho {
    CountingEcho::start(|stream, _| {
        let _ = stream.set_read_timeout(Some(Duration::from_millis(200)));
        let mut buf = [0u8; 4096];
        let _ = stream.read(&mut buf);
    })
}

#[cfg(all(feature = "vael-redis", not(target_arch = "wasm32")))]
#[test]
fn redis_connect_enforcement() {
    let server = counting_close_peer();
    let port = server.port();
    run_scoped(
        &format!(
            r#"
import {{ connect }} from "vael:redis";
let code = null;
try {{ await connect({{ host: "127.0.0.1", port: {port}, connectTimeoutMs: 2000, commandTimeoutMs: 2000 }}); }}
catch (e) {{ code = e.code; }}
if (code !== "VAEL_PERMISSION_DENIED") throw new Error("redis denied code, got " + code);
"#
        ),
        &flags(&[]),
    );
    assert_eq!(server.hits(), 0, "denied redis must not dial");
    run_scoped(
        &format!(
            r#"
import {{ connect }} from "vael:redis";
let code = null;
try {{ await connect({{ host: "127.0.0.1", port: {port}, connectTimeoutMs: 3000, commandTimeoutMs: 3000 }}); }}
catch (e) {{ code = e.code; }}
if (code === "VAEL_PERMISSION_DENIED") throw new Error("redis allowed must not be permission-denied");
if (!code) throw new Error("redis allowed dial should fail handshake against the counting peer");
"#
        ),
        &flags(&["--allow-net=connect@host:127.0.0.1"]),
    );
    wait_until(Duration::from_secs(3), || server.hits() >= 1);
}

/// Minimal synchronous RESP fake for the established-session
/// revoke test: answers `HELLO` with a RESP3 map and `PING` with
/// `+PONG` on each accepted connection until the peer goes away.
#[cfg(all(feature = "vael-redis", not(target_arch = "wasm32")))]
fn start_fake_redis() -> CountingEcho {
    CountingEcho::start(|stream, _| {
        let Ok(mut reader) = stream.try_clone().map(BufReader::new) else {
            return;
        };
        let _ = stream.set_read_timeout(Some(Duration::from_secs(10)));
        loop {
            // Read one RESP array command.
            let mut header = String::new();
            match reader.read_line(&mut header) {
                Ok(0) | Err(_) => return,
                Ok(_) => {}
            }
            let Some(count) = header
                .trim()
                .strip_prefix('*')
                .and_then(|n| n.parse::<usize>().ok())
            else {
                return;
            };
            let mut args: Vec<Vec<u8>> = Vec::new();
            let mut ok = true;
            for _ in 0..count {
                let mut len_line = String::new();
                if reader.read_line(&mut len_line).is_err() {
                    ok = false;
                    break;
                }
                let Some(len) = len_line
                    .trim()
                    .strip_prefix('$')
                    .and_then(|n| n.parse::<usize>().ok())
                else {
                    ok = false;
                    break;
                };
                let mut buf = vec![0u8; len];
                if reader.read_exact(&mut buf).is_err() {
                    ok = false;
                    break;
                }
                let mut crlf = [0u8; 2];
                let _ = reader.read_exact(&mut crlf);
                args.push(buf);
            }
            if !ok || args.is_empty() {
                return;
            }
            let cmd = String::from_utf8_lossy(&args[0]).to_ascii_uppercase();
            let reply: &[u8] = match cmd.as_str() {
                "HELLO" => b"%1\r\n+proto\r\n:3\r\n",
                "PING" => b"+PONG\r\n",
                _ => b"+OK\r\n",
            };
            if stream.write_all(reply).is_err() || stream.flush().is_err() {
                return;
            }
        }
    })
}

/// An established Redis session must stop serving commands after
/// `net:connect` is revoked: the pooled idle connection is
/// re-authorized on checkout and dropped on veto.
#[cfg(all(feature = "vael-redis", not(target_arch = "wasm32")))]
#[test]
fn redis_established_session_denied_after_revoke() {
    let server = start_fake_redis();
    let port = server.port();
    run_scoped(
        &format!(
            r#"
import {{ connect }} from "vael:redis";
const client = await connect({{ host: "127.0.0.1", port: {port}, connectTimeoutMs: 3000, commandTimeoutMs: 3000 }});
if (await client.ping() !== "PONG") throw new Error("pre-revoke ping failed");
Vael.permissions.revokeSync({{ domain: "net", verb: "connect" }});
let code = null;
try {{ await client.ping(); }} catch (e) {{ code = e.code; }}
if (code !== "VAEL_PERMISSION_DENIED") throw new Error("post-revoke ping code, got " + code);
try {{ client.close(); }} catch {{}}
"#
        ),
        &flags(&["--allow-net=connect@host:127.0.0.1"]),
    );
    wait_until(Duration::from_secs(3), || server.hits() >= 1);
}

#[cfg(all(feature = "vael-nats", not(target_arch = "wasm32")))]
#[test]
fn nats_connect_enforcement() {
    let server = counting_close_peer();
    let port = server.port();
    run_scoped(
        &format!(
            r#"
import {{ connect }} from "vael:nats";
let code = null;
try {{ await connect({{ host: "127.0.0.1", port: {port}, connectTimeoutMs: 2000 }}); }}
catch (e) {{ code = e.code; }}
if (code !== "VAEL_PERMISSION_DENIED") throw new Error("nats denied code, got " + code);
"#
        ),
        &flags(&[]),
    );
    assert_eq!(server.hits(), 0, "denied nats must not dial");
    run_scoped(
        &format!(
            r#"
import {{ connect }} from "vael:nats";
let code = null;
try {{ await connect({{ host: "127.0.0.1", port: {port}, connectTimeoutMs: 3000 }}); }}
catch (e) {{ code = e.code; }}
if (code === "VAEL_PERMISSION_DENIED") throw new Error("nats allowed must not be permission-denied");
if (!code) throw new Error("nats allowed dial should fail handshake against the counting peer");
"#
        ),
        &flags(&["--allow-net=connect@host:127.0.0.1"]),
    );
    wait_until(Duration::from_secs(3), || server.hits() >= 1);
}

#[cfg(all(feature = "vael-amqp", not(target_arch = "wasm32")))]
#[test]
fn amqp_connect_enforcement() {
    let server = counting_close_peer();
    let port = server.port();
    run_scoped(
        &format!(
            r#"
import {{ connect }} from "vael:amqp";
let code = null;
try {{ await connect({{ host: "127.0.0.1", port: {port}, connectTimeoutMs: 2000, commandTimeoutMs: 2000 }}); }}
catch (e) {{ code = e.code; }}
if (code !== "VAEL_PERMISSION_DENIED") throw new Error("amqp denied code, got " + code);
"#
        ),
        &flags(&[]),
    );
    assert_eq!(server.hits(), 0, "denied amqp must not dial");
    run_scoped(
        &format!(
            r#"
import {{ connect }} from "vael:amqp";
let code = null;
try {{ await connect({{ host: "127.0.0.1", port: {port}, connectTimeoutMs: 3000, commandTimeoutMs: 3000 }}); }}
catch (e) {{ code = e.code; }}
if (code === "VAEL_PERMISSION_DENIED") throw new Error("amqp allowed must not be permission-denied");
if (!code) throw new Error("amqp allowed dial should fail handshake against the counting peer");
"#
        ),
        &flags(&["--allow-net=connect@host:127.0.0.1"]),
    );
    wait_until(Duration::from_secs(3), || server.hits() >= 1);
}

// ---------------------------------------------------------------------------
// Runtime remote https: import
// ---------------------------------------------------------------------------

#[cfg(not(target_arch = "wasm32"))]
fn run_remote_scoped(source: &str, flag_list: &[String]) -> Result<(), String> {
    let engine = scoped_engine(flag_list);
    let remote = RemoteOptions::new()
        .without_cache()
        .with_allow_private_ips(true)
        .with_timeout(Duration::from_secs(5));
    let mut runtime = Runtime::with_options(
        RuntimeOptions::new()
            .with_permissions(engine)
            .with_remote(remote),
    )
    .map_err(|e| e.to_string())?;
    runtime
        .run_source("permissions-net-services-remote-test.js", source)
        .map_err(|e| e.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn remote_https_import_enforcement() {
    let server = counting_close_peer();
    let url = format!("https://127.0.0.1:{}/mod.js", server.port());
    let script = |expect_permission_denied: bool| {
        format!(
            r#"
let err = null;
try {{ await import({url:?}); }} catch (e) {{ err = e; }}
if (!err) throw new Error("remote import unexpectedly succeeded");
const text = String(err && err.message || err);
if ({expect_permission_denied}) {{
    if (err.code !== "VAEL_PERMISSION_DENIED") throw new Error("remote denied code, got " + err.code + " / " + text);
    if (!text.includes("Permission denied: net:")) throw new Error("remote denied message: " + text);
}} else {{
    if (err.code === "VAEL_PERMISSION_DENIED" || text.includes("Permission denied")) throw new Error("remote allowed must not be permission-denied: " + text);
}}
"#
        )
    };
    // Denied: no connect grant -> permission error, zero hits.
    run_remote_scoped(&script(true), &flags(&[])).expect("denied remote script runs");
    assert_eq!(server.hits(), 0, "denied remote import must not connect");

    // Allowed: the dial reaches the peer (TLS then fails against
    // the plain counting server, which is not a permission error).
    run_remote_scoped(
        &script(false),
        &flags(&["--allow-net=connect@host:127.0.0.1"]),
    )
    .expect("allowed remote script runs");
    wait_until(Duration::from_secs(3), || server.hits() >= 1);
}
