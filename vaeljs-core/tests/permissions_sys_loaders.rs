//! Phase 5B permission wiring on the V8 engine: `sys` resources
//! (`node:vm`, `node:process`, `node:os`, `vael:os/*`, stdio/ansi),
//! `HostModule` (`sys:host`) and local module loader `fs:read`.
//!
//! The Lite twin is `vaeljs-lite-core/tests/permissions_sys_loaders.rs`.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use vaeljs_core::HostModule;
use vaeljs_core::HostValue;
use vaeljs_core::permissions::{PermissionEngine, PermissionPolicy, parse_cli_permission_flag};
use vaeljs_core::{Runtime, RuntimeOptions};

fn canonical_temp_root(dir: &tempfile::TempDir) -> PathBuf {
    let canonical = std::fs::canonicalize(dir.path()).expect("canonical temp dir");
    let Some(text) = canonical.to_str() else {
        return canonical;
    };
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
    canonical
}

fn scoped_engine(flags: &[String], base: &Path) -> PermissionEngine {
    let mut policy = PermissionPolicy::deny_all();
    for flag in flags {
        let rule = parse_cli_permission_flag(flag, base).expect("valid permission flag");
        policy = policy.with_rule(rule).expect("rule within bounds");
    }
    PermissionEngine::builder(policy)
        .with_revocation(true)
        .build()
}

#[allow(dead_code)] // only feature-gated tests call it in no-default builds
fn run_scoped(source: &str, flags: &[String], base: &Path) {
    let engine = scoped_engine(flags, base);
    let runtime = Runtime::with_options(RuntimeOptions::new().with_permissions(engine));
    runtime
        .expect("runtime with scoped permissions")
        .run_source("perm5b-test.js", source)
        .expect("permission script succeeds");
}

fn run_scoped_with_host(source: &str, flags: &[String], base: &Path, module: HostModule) {
    let engine = scoped_engine(flags, base);
    let runtime = Runtime::with_options(
        RuntimeOptions::new()
            .with_permissions(engine)
            .with_host_module(module),
    );
    runtime
        .expect("runtime with scoped permissions")
        .run_source("perm5b-host-test.js", source)
        .expect("permission script succeeds");
}

/// Env marker distinguishing the isolated child process (see
/// [`run_isolated_child`]) from a normal test run.
#[allow(dead_code)] // only isolated-child tests (feature-gated below) read it
const CHILD_ENV: &str = "VAEL_PERM_P5B_CHILD";

/// Runs the calling test's body in a subprocess when not already the
/// child: tests that mutate process-wide state (umask, cwd, env vars)
/// must not race sibling tests running in parallel threads. Returns
/// `true` in the child (caller should run its body), `false` in the
/// parent after spawning (caller should return immediately).
#[allow(dead_code)] // only feature-gated isolated tests call it in solo builds
fn run_isolated_child(test_name: &str, extra_env: &[(&str, &str)]) -> bool {
    if std::env::var_os(CHILD_ENV).is_some() {
        return true;
    }
    let exe = std::env::current_exe().expect("current test exe");
    let mut cmd = std::process::Command::new(exe);
    cmd.arg("--exact")
        .arg(test_name)
        .arg("--nocapture")
        .env(CHILD_ENV, "1");
    for (key, value) in extra_env {
        cmd.env(key, value);
    }
    let status = cmd.status().expect("spawn isolated child test");
    assert!(
        status.success(),
        "isolated child test {test_name} failed: {status}"
    );
    false
}

#[allow(dead_code)] // only the node-compat-gated local-loaders test calls it
fn run_scoped_file(entry: &Path, flags: &[String], base: &Path) {
    let engine = scoped_engine(flags, base);
    let runtime = Runtime::with_options(
        RuntimeOptions::new()
            .with_permissions(engine)
            .with_local_cjs_root(base.to_path_buf()),
    );
    runtime
        .expect("runtime with scoped permissions")
        .run_file(entry)
        .expect("permission entry script succeeds");
}

const ASSERT_HELPERS: &str = r#"
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
function throwsCode(fn, code, msg) {
  try { fn(); } catch (e) { assert(e.code === code, msg + " (got " + e.code + ": " + e.message + ")"); return; }
  throw new Error("expected throw: " + msg);
}
async function rejectsCode(fn, code, msg) {
  try { await fn(); } catch (e) { assert(e.code === code, msg + " (got " + e.code + ": " + e.message + ")"); return; }
  throw new Error("expected rejection: " + msg);
}
"#;

#[cfg(feature = "node-compat")]
#[test]
fn vm_deny_and_allow() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(&dir);
    // Denied: every VM entry point throws ERR_ACCESS_DENIED, while
    // pure constants stay available.
    let deny = r#"
import vm from "node:vm";
__ASSERT_HELPERS__
assert(typeof vm.constants.DONT_CONTEXTIFY === "symbol", "vm constants exempt");
throwsCode(() => vm.runInThisContext("1 + 1"), "ERR_ACCESS_DENIED", "vm run denied");
throwsCode(() => new vm.Script("1 + 1"), "ERR_ACCESS_DENIED", "vm Script compile denied");
throwsCode(() => vm.compileFunction("return 1;"), "ERR_ACCESS_DENIED", "vm compileFunction denied");
"#
    .replace("__ASSERT_HELPERS__", ASSERT_HELPERS);
    run_scoped(&deny, &[], &root);
    // Allowed: sys:vm@covers eval.
    let allow = r#"
import vm from "node:vm";
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
assert(vm.runInThisContext("1 + 1") === 2, "vm run allowed");
const script = new vm.Script("40 + 2");
assert(script.runInThisContext() === 42, "vm Script run allowed");
const fn = vm.compileFunction("return a + b;", ["a", "b"]);
assert(fn(20, 22) === 42, "vm compileFunction allowed");
"#;
    run_scoped(allow, &["--allow-sys=vm".to_owned()], &root);
}

#[cfg(feature = "node-compat")]
#[test]
fn process_and_os_deny_and_allow() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(&dir);
    let deny = r#"
import process from "node:process";
import os from "node:os";
__ASSERT_HELPERS__
// Safe compile-time constants stay exempt under deny-all.
assert(typeof process.platform === "string" && process.platform.length > 0, "platform exempt");
assert(typeof process.arch === "string" && process.arch.length > 0, "arch exempt");
assert(typeof process.version === "string" && process.version.startsWith("v"), "version exempt");
assert(typeof process.versions === "object" && process.versions !== null, "versions exempt");
assert(typeof os.EOL === "string", "os EOL exempt");
assert(typeof os.arch() === "string", "os arch exempt");
assert(typeof os.platform() === "string", "os platform exempt");
assert(typeof os.endianness() === "string", "os endianness exempt");
assert(typeof os.constants === "object" && os.constants !== null, "os constants exempt");
assert(typeof os.devNull === "string", "os devNull exempt");
// Dynamic process probes are gated on sys:read / sys:control.
throwsCode(() => process.cwd(), "ERR_ACCESS_DENIED", "cwd denied");
throwsCode(() => process.chdir("/tmp"), "ERR_ACCESS_DENIED", "chdir denied");
throwsCode(() => process.pid, "ERR_ACCESS_DENIED", "pid denied");
throwsCode(() => process.ppid, "ERR_ACCESS_DENIED", "ppid denied");
throwsCode(() => process.execPath, "ERR_ACCESS_DENIED", "execPath denied");
throwsCode(() => process.argv, "ERR_ACCESS_DENIED", "argv denied");
throwsCode(() => process.umask(), "ERR_ACCESS_DENIED", "umask read denied");
throwsCode(() => process.umask(0o022), "ERR_ACCESS_DENIED", "umask set denied");
throwsCode(() => process.memoryUsage(), "ERR_ACCESS_DENIED", "memoryUsage denied");
throwsCode(() => process.cpuUsage(), "ERR_ACCESS_DENIED", "cpuUsage denied");
throwsCode(() => process.resourceUsage(), "ERR_ACCESS_DENIED", "resourceUsage denied");
if (typeof process.getuid === "function") {
  throwsCode(() => process.getuid(), "ERR_ACCESS_DENIED", "getuid denied");
  throwsCode(() => process.getgid(), "ERR_ACCESS_DENIED", "getgid denied");
  throwsCode(() => process.getgroups(), "ERR_ACCESS_DENIED", "getgroups denied");
}
// Dynamic os probes are gated on the matching sys:read resource.
throwsCode(() => os.hostname(), "ERR_ACCESS_DENIED", "hostname denied");
throwsCode(() => os.homedir(), "ERR_ACCESS_DENIED", "homedir denied");
throwsCode(() => os.tmpdir(), "ERR_ACCESS_DENIED", "tmpdir denied");
throwsCode(() => os.userInfo(), "ERR_ACCESS_DENIED", "userInfo denied");
throwsCode(() => os.networkInterfaces(), "ERR_ACCESS_DENIED", "networkInterfaces denied");
throwsCode(() => os.cpus(), "ERR_ACCESS_DENIED", "cpus denied");
throwsCode(() => os.loadavg(), "ERR_ACCESS_DENIED", "loadavg denied");
throwsCode(() => os.totalmem(), "ERR_ACCESS_DENIED", "totalmem denied");
throwsCode(() => os.freemem(), "ERR_ACCESS_DENIED", "freemem denied");
throwsCode(() => os.uptime(), "ERR_ACCESS_DENIED", "uptime denied");
throwsCode(() => os.release(), "ERR_ACCESS_DENIED", "release denied");
throwsCode(() => os.version(), "ERR_ACCESS_DENIED", "version denied");
throwsCode(() => os.machine(), "ERR_ACCESS_DENIED", "machine denied");
throwsCode(() => os.type(), "ERR_ACCESS_DENIED", "type denied");
"#
    .replace("__ASSERT_HELPERS__", ASSERT_HELPERS);
    run_scoped(&deny, &[], &root);

    let allow = format!(
        r#"
import process from "node:process";
import os from "node:os";
const ROOT = {ROOT};
function assert(cond, msg) {{ if (!cond) throw new Error("assertion failed: " + msg); }}
const origCwd = process.cwd();
assert(typeof origCwd === "string" && origCwd.length > 0, "cwd allowed");
const origUmask = process.umask();
assert(typeof origUmask === "number", "umask read allowed");
// Umask/cwd mutations run in the isolated subprocess test below.
assert(typeof process.pid === "number" && process.pid > 0, "pid allowed");
assert(typeof process.ppid === "number", "ppid allowed");
assert(typeof process.execPath === "string" && process.execPath.length > 0, "execPath allowed");
assert(Array.isArray(process.argv), "argv allowed");
assert(typeof process.memoryUsage().rss === "number", "memoryUsage allowed");
assert(typeof process.cpuUsage().user === "number", "cpuUsage allowed");
assert(typeof process.resourceUsage().userCPUTime === "number", "resourceUsage allowed");
if (typeof process.getuid === "function") {{
  assert(typeof process.getuid() === "number", "getuid allowed");
  assert(Array.isArray(process.getgroups()), "getgroups allowed");
}}
assert(typeof os.hostname() === "string", "hostname allowed");
assert(typeof os.homedir() === "string" && os.homedir().length > 0, "homedir allowed");
assert(typeof os.tmpdir() === "string" && os.tmpdir().length > 0, "tmpdir allowed");
assert(typeof os.userInfo().username === "string", "userInfo allowed");
assert(typeof os.networkInterfaces() === "object", "networkInterfaces allowed");
assert(Array.isArray(os.cpus()) && os.cpus().length >= 1, "cpus allowed");
assert(Array.isArray(os.loadavg()) && os.loadavg().length === 3, "loadavg allowed");
assert(os.totalmem() > 0, "totalmem allowed");
assert(typeof os.freemem() === "number", "freemem allowed");
assert(typeof os.uptime() === "number", "uptime allowed");
assert(typeof os.release() === "string", "release allowed");
assert(typeof os.version() === "string", "os version allowed");
assert(typeof os.machine() === "string" && os.machine().length > 0, "machine allowed");
"#,
        ROOT = serde_json::to_string(root.to_str().expect("utf8 temp path")).expect("path json")
    );
    run_scoped(
        &allow,
        &[
            "--allow-sys=read,control".to_owned(),
            "--allow-env=read".to_owned(),
        ],
        &root,
    );
}

#[cfg(any(
    feature = "vael-env",
    feature = "node-compat",
    feature = "vael-config",
    feature = "vael-ansi",
    feature = "vael-fmt",
    feature = "vael-log",
    feature = "vael-trace",
    feature = "vael-metrics",
    feature = "vael-s3",
    all(feature = "vael-otel", not(target_arch = "wasm32"))
))]
#[test]
fn vael_os_deny_and_allow() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(&dir);
    let deny = r#"
import { homeDir, tempDir } from "vael:os/dirs";
import { hostname, cpus } from "vael:os/sysinfo";
import { current } from "vael:os/user";
import { current as procCurrent } from "vael:os/proc";
import { release, parseOsRelease } from "vael:os/release";
__ASSERT_HELPERS__
// Pure in-memory parsing stays exempt.
assert(parseOsRelease("ID=perm-test\n").id === "perm-test", "parseOsRelease exempt");
throwsCode(() => homeDir(), "VAEL_PERMISSION_DENIED", "dirs home denied");
throwsCode(() => tempDir(), "VAEL_PERMISSION_DENIED", "dirs temp denied");
throwsCode(() => hostname(), "VAEL_PERMISSION_DENIED", "sysinfo hostname denied");
throwsCode(() => cpus(), "VAEL_PERMISSION_DENIED", "sysinfo cpus denied");
throwsCode(() => current(), "VAEL_PERMISSION_DENIED", "user current denied");
throwsCode(() => procCurrent(), "VAEL_PERMISSION_DENIED", "proc current denied");
throwsCode(() => release(), "VAEL_PERMISSION_DENIED", "release denied");
"#
    .replace("__ASSERT_HELPERS__", ASSERT_HELPERS);
    run_scoped(&deny, &[], &root);

    let allow = r#"
import { homeDir, tempDir } from "vael:os/dirs";
import { hostname, cpus } from "vael:os/sysinfo";
import { current } from "vael:os/user";
import { current as procCurrent } from "vael:os/proc";
import { release } from "vael:os/release";
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
assert(typeof homeDir() === "string" && homeDir().length > 0, "homeDir allowed: " + homeDir());
assert(typeof tempDir() === "string" && tempDir().length > 0, "tempDir allowed");
assert(typeof hostname() === "string", "hostname allowed");
assert(Array.isArray(cpus()) && cpus().length >= 1, "cpus allowed");
assert(typeof current().username === "string", "user allowed");
assert(typeof procCurrent().pid === "number" && procCurrent().pid > 0, "proc allowed");
assert(typeof release().kernelVersion === "string" || typeof release().id === "string", "release allowed");
"#;
    run_scoped(
        allow,
        &[
            "--allow-sys=read,control".to_owned(),
            "--allow-env=read".to_owned(),
        ],
        &root,
    );
}

#[cfg(feature = "vael-ansi")]
#[test]
fn stdio_and_ansi_deny_and_allow() {
    // The child process inherits FORCE_COLOR=3 (no in-process env
    // mutation races sibling tests).
    if !run_isolated_child("stdio_and_ansi_deny_and_allow", &[("FORCE_COLOR", "3")]) {
        return;
    }
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(&dir);
    // Denied sys:stdout blocks the stdio writer; denied env:read
    // makes color detection fall back to neutral (no leak of the
    // host FORCE_COLOR value).
    let deny = r#"
import { stdout, stderr } from "vael:stdio";
import { detectColorLevel, ColorLevel } from "vael:ansi";
__ASSERT_HELPERS__
throwsCode(() => stdout.writeSync("hello"), "VAEL_PERMISSION_DENIED", "stdio stdout denied");
throwsCode(() => stderr.writeSync("hello"), "VAEL_PERMISSION_DENIED", "stdio stderr denied");
assert(detectColorLevel() === ColorLevel.NONE, "ansi neutral without env:read, got " + detectColorLevel());
"#
    .replace("__ASSERT_HELPERS__", ASSERT_HELPERS);
    run_scoped(
        &deny,
        &[
            "--allow-env=write@key:FORCE_COLOR".to_owned(),
            "--deny-env=read@key:FORCE_COLOR".to_owned(),
        ],
        &root,
    );
    let allow = r#"
import { stdout } from "vael:stdio";
import { detectColorLevel, ColorLevel } from "vael:ansi";
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
assert(stdout.writeSync("x") === 1, "stdio write allowed");
assert(detectColorLevel() > ColorLevel.NONE, "ansi color level allowed, got " + detectColorLevel());
"#;
    run_scoped(
        allow,
        &[
            "--allow-sys=stdout,stderr".to_owned(),
            "--allow-env=read".to_owned(),
        ],
        &root,
    );
}

fn host_test_module(counter: Arc<AtomicUsize>) -> HostModule {
    let sync_counter = Arc::clone(&counter);
    let async_counter = Arc::clone(&counter);
    HostModule::new("vael:hosttest")
        .with_sync_fn("ping", move |_ctx, _args| {
            sync_counter.fetch_add(1, Ordering::SeqCst);
            Ok(HostValue::String("pong".to_owned()))
        })
        .with_async_fn("pingAsync", move |_ctx, _args| {
            let counter = Arc::clone(&async_counter);
            async move {
                counter.fetch_add(1, Ordering::SeqCst);
                Ok(HostValue::String("pong".to_owned()))
            }
        })
        .with_esm_wrapper(
            r#"
            export const ANSWER = 42;
            export { ping, pingAsync } from "vael-host-native:vael:hosttest";
            "#,
        )
}

#[test]
fn host_module_allow_deny_and_revoke() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(&dir);

    // Denied: constant filtered from the snapshot, callables throw,
    // and the Rust handlers never run.
    let counter = Arc::new(AtomicUsize::new(0));
    let deny = format!(
        r#"
const m = Vael.getBuiltInModule("vael:hosttest");
{ASSERT_HELPERS}
assert(m !== undefined, "host module present");
assert(!("ANSWER" in m), "denied constant filtered from snapshot");
throwsCode(() => m.ping(), "VAEL_PERMISSION_DENIED", "sync op denied");
await rejectsCode(() => m.pingAsync(), "VAEL_PERMISSION_DENIED", "async op denied");
"#,
        ASSERT_HELPERS = ASSERT_HELPERS
    );
    run_scoped_with_host(&deny, &[], &root, host_test_module(Arc::clone(&counter)));
    assert_eq!(
        counter.load(Ordering::SeqCst),
        0,
        "host handler invoked despite sys:host denial"
    );

    // Allowed, then revoked mid-flight.
    let counter = Arc::new(AtomicUsize::new(0));
    let allow = format!(
        r#"
const m = Vael.getBuiltInModule("vael:hosttest");
{ASSERT_HELPERS}
assert(m.ANSWER === 42, "constant allowed");
assert(m.ping() === "pong", "sync op allowed");
assert(await m.pingAsync() === "pong", "async op allowed");
Vael.permissions.revokeSync({{ domain: "sys", verb: "host", target: "op:vael:hosttest#ping" }});
throwsCode(() => m.ping(), "VAEL_PERMISSION_DENIED", "sync op denied after revoke");
"#,
        ASSERT_HELPERS = ASSERT_HELPERS
    );
    run_scoped_with_host(
        &allow,
        &[
            "--allow-sys=host@op:vael:hosttest#ping".to_owned(),
            "--allow-sys=host@op:vael:hosttest#pingAsync".to_owned(),
            "--allow-sys=host@op:vael:hosttest#ANSWER".to_owned(),
        ],
        &root,
        host_test_module(Arc::clone(&counter)),
    );
    assert_eq!(
        counter.load(Ordering::SeqCst),
        2,
        "exactly the two allowed calls reached the handler"
    );
}

#[cfg(all(not(windows), feature = "node-compat"))]
#[test]
fn local_loaders_deny_and_allow() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(&dir);
    std::fs::write(root.join("mod.js"), "export const value = 41;\n").unwrap();
    std::fs::write(root.join("data.json"), "{\"value\": 42}\n").unwrap();
    std::fs::write(root.join("cjs.js"), "module.exports = { value: 43 };\n").unwrap();
    let root_json =
        serde_json::to_string(root.to_str().expect("utf8 temp path")).expect("path json");

    // Denied fs:read blocks dynamic import() of local files.
    let deny = r#"
const ROOT = __ROOT__;
__ASSERT_HELPERS__
await rejectsCode(() => import("file://" + ROOT + "/mod.js"), "VAEL_PERMISSION_DENIED", "dynamic import denied");
await rejectsCode(
  () => import("file://" + ROOT + "/data.json", { with: { type: "json" } }),
  "VAEL_PERMISSION_DENIED",
  "json import denied",
);
"#
    .replace("__ASSERT_HELPERS__", ASSERT_HELPERS)
    .replace("__ROOT__", &root_json);
    run_scoped(&deny, &[], &root);

    // Granted fs:read on the tree allows import() and require() from a
    // local file entry under the CJS root.
    let main = root.join("main.mjs");
    std::fs::write(
        &main,
        format!(
            r#"
const ROOT = {root_json};
function assert(cond, msg) {{ if (!cond) throw new Error("assertion failed: " + msg); }}
const mod = await import("file://" + ROOT + "/mod.js");
assert(mod.value === 41, "dynamic import allowed");
const data = await import("file://" + ROOT + "/data.json", {{ with: {{ type: "json" }} }});
assert(data.default.value === 42, "json import allowed");
const {{ createRequire }} = await import("node:module");
const require2 = createRequire(import.meta.url);
assert(require2("./data.json").value === 42, "require json allowed");
assert(require2("./cjs.js").value === 43, "require cjs allowed");
"#
        ),
    )
    .unwrap();
    run_scoped_file(
        &main,
        &[format!("--allow-fs=read@tree:{}", root.display())],
        &root,
    );

    // The entry itself is readable (exact path grant) but require()
    // of a sibling JSON file is denied.
    let main_deny = root.join("main-deny.mjs");
    std::fs::write(
        &main_deny,
        r#"
import { createRequire } from "node:module";
const require2 = createRequire(import.meta.url);
let code = null;
try { require2("./data.json"); } catch (e) { code = e.code; }
if (code !== "ERR_ACCESS_DENIED" && code !== "VAEL_PERMISSION_DENIED") {
  throw new Error("require json denied, got " + code);
}
"#,
    )
    .unwrap();
    run_scoped_file(
        &main_deny,
        &[format!("--allow-fs=read@path:{}", main_deny.display())],
        &root,
    );
}

/// Regression: a STATIC named import denied by `fs:read` must fail
/// with `Permission denied: fs:read`, not V8's missing-export
/// `SyntaxError` from linking against the zero-export synthetic
/// throwing module. Dynamic `import()` keeps that module so the
/// rejection carries `VAEL_PERMISSION_DENIED`.
#[cfg(all(not(windows), feature = "node-compat"))]
#[test]
fn static_import_fs_read_denied_reports_permission_not_missing_export() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(&dir);
    std::fs::write(root.join("dep.js"), "export const x = 1;\n").unwrap();
    let entry = root.join("static.mjs");
    std::fs::write(
        &entry,
        "import { x } from \"./dep.js\";\nthrow new Error(\"entry ran: \" + x);\n",
    )
    .unwrap();

    let engine = scoped_engine(
        &[format!("--allow-fs=read@path:{}", entry.display())],
        &root,
    );
    let mut runtime = Runtime::with_options(
        RuntimeOptions::new()
            .with_permissions(engine)
            .with_local_cjs_root(root.clone()),
    )
    .expect("runtime with scoped permissions");
    let error = runtime
        .run_file(&entry)
        .expect_err("static import denied by fs:read");
    let text = format!("{error}");
    assert!(text.contains("Permission denied: fs:read"), "{text}");
    assert!(!text.contains("does not provide an export"), "{text}");
    assert!(!text.contains("SyntaxError"), "{text}");
    assert!(!text.contains("entry ran"), "{text}");

    // Dynamic import() of the same denied file still rejects with
    // the typed code.
    let root_json =
        serde_json::to_string(root.to_str().expect("utf8 temp path")).expect("path json");
    let deny = r#"
const ROOT = __ROOT__;
__ASSERT_HELPERS__
await rejectsCode(() => import("file://" + ROOT + "/dep.js"), "VAEL_PERMISSION_DENIED", "dynamic import denied");
"#
    .replace("__ASSERT_HELPERS__", ASSERT_HELPERS)
    .replace("__ROOT__", &root_json);
    run_scoped(&deny, &[], &root);
}

/// Regression: `options.is_dynamic_import` is `true` for the entire
/// transitive graph of a dynamic `import()` (the `vjs test` pattern),
/// so a STATIC named import inside a dynamically imported module must
/// still fail with `Permission denied: fs:read`, not the synthetic
/// module's missing-export `SyntaxError`; a DIRECT dynamic import of
/// the denied file still rejects with `VAEL_PERMISSION_DENIED`.
#[cfg(all(not(windows), feature = "node-compat"))]
#[test]
fn dynamic_graph_static_import_reports_permission_not_missing_export() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(&dir);
    std::fs::write(
        root.join("denied.js"),
        "export const secret = \"hunter2\";\n",
    )
    .unwrap();
    std::fs::write(
        root.join("mid.js"),
        "import { secret } from \"./denied.js\";\nexport const value = secret;\n",
    )
    .unwrap();
    let entry = root.join("entry.mjs");
    std::fs::write(
        &entry,
        "const m = await import(\"./mid.js\");\nthrow new Error(\"entry ran: \" + m.value);\n",
    )
    .unwrap();

    let engine = scoped_engine(
        &[
            format!("--allow-fs=read@path:{}", entry.display()),
            format!("--allow-fs=read@path:{}", root.join("mid.js").display()),
        ],
        &root,
    );
    let mut runtime = Runtime::with_options(
        RuntimeOptions::new()
            .with_permissions(engine)
            .with_local_cjs_root(root.clone()),
    )
    .expect("runtime with scoped permissions");
    let error = runtime
        .run_file(&entry)
        .expect_err("static import in dynamic graph denied by fs:read");
    let text = format!("{error}");
    assert!(text.contains("Permission denied: fs:read"), "{text}");
    assert!(!text.contains("does not provide an export"), "{text}");
    assert!(!text.contains("SyntaxError"), "{text}");
    assert!(!text.contains("entry ran"), "{text}");

    // Direct dynamic import() of the denied file still rejects with
    // the typed code.
    let root_json =
        serde_json::to_string(root.to_str().expect("utf8 temp path")).expect("path json");
    let deny = r#"
const ROOT = __ROOT__;
__ASSERT_HELPERS__
await rejectsCode(() => import("file://" + ROOT + "/denied.js"), "VAEL_PERMISSION_DENIED", "direct dynamic import denied");
"#
    .replace("__ASSERT_HELPERS__", ASSERT_HELPERS)
    .replace("__ROOT__", &root_json);
    run_scoped(&deny, &[], &root);
}

/// Regression (case c): a nested dynamic `import('./denied.js')` issued
/// from INSIDE a dynamically loaded `mid.js` is still a direct dynamic
/// root (`prepare_load` records it), so its rejection carries
/// `err.code === 'VAEL_PERMISSION_DENIED'` — unlike a static import in
/// the same position, which fails the load (see the test above).
#[cfg(all(not(windows), feature = "node-compat"))]
#[test]
fn nested_dynamic_import_in_dynamic_graph_reports_permission_code() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(&dir);
    std::fs::write(
        root.join("denied.js"),
        "export const secret = \"hunter2\";\n",
    )
    .unwrap();
    std::fs::write(
        root.join("mid.js"),
        r#"
let code = null;
let secret = null;
try {
  const denied = await import("./denied.js");
  secret = denied.secret;
} catch (err) {
  code = err.code;
}
export const nestedCode = code;
export const leaked = secret;
"#,
    )
    .unwrap();
    let entry = root.join("entry.mjs");
    std::fs::write(
        &entry,
        r#"
const m = await import("./mid.js");
if (m.nestedCode !== "VAEL_PERMISSION_DENIED") {
  throw new Error("nested dynamic import code, got " + m.nestedCode);
}
if (m.leaked !== null) {
  throw new Error("denied secret leaked: " + m.leaked);
}
"#,
    )
    .unwrap();

    let engine = scoped_engine(
        &[
            format!("--allow-fs=read@path:{}", entry.display()),
            format!("--allow-fs=read@path:{}", root.join("mid.js").display()),
        ],
        &root,
    );
    let mut runtime = Runtime::with_options(
        RuntimeOptions::new()
            .with_permissions(engine)
            .with_local_cjs_root(root.clone()),
    )
    .expect("runtime with scoped permissions");
    runtime
        .run_file(&entry)
        .expect("nested dynamic import rejects with VAEL_PERMISSION_DENIED");
}

/// Umask/cwd mutations mutate process-wide state, so they run only in
/// the isolated child process (see [`run_isolated_child`]).
#[cfg(feature = "node-compat")]
#[test]
fn process_umask_and_chdir_isolated() {
    if !run_isolated_child("process_umask_and_chdir_isolated", &[]) {
        return;
    }
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(&dir);
    let root_json =
        serde_json::to_string(root.to_str().expect("utf8 temp path")).expect("path json");
    let source = format!(
        r#"
import process from "node:process";
const ROOT = {root_json};
function assert(cond, msg) {{ if (!cond) throw new Error("assertion failed: " + msg); }}
const origCwd = process.cwd();
const origUmask = process.umask();
assert(typeof origUmask === "number", "umask read allowed");
process.chdir(ROOT);
assert(process.cwd() === ROOT, "chdir allowed, cwd=" + process.cwd());
process.chdir(origCwd);
assert(process.cwd() === origCwd, "chdir restored");
process.umask(0o022);
assert(process.umask() === 0o022, "umask set applied");
process.umask(origUmask);
assert(process.umask() === origUmask, "umask restored");
"#
    );
    run_scoped(
        &source,
        &[
            "--allow-sys=read,control".to_owned(),
            "--allow-env=read".to_owned(),
        ],
        &root,
    );
}

/// F-07: denied `HostModule` constants must not leak through ESM
/// `import` (static namespace or dynamic), only through the filtered
/// `Vael.getBuiltInModule` snapshot.
#[test]
fn host_module_esm_import_denied_constant() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(&dir);
    let counter = Arc::new(AtomicUsize::new(0));
    let deny = r#"
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
const ns = await import("vael:hosttest");
assert(!("ANSWER" in ns), "denied constant absent from ESM namespace");
assert(ns.ANSWER === undefined, "denied constant unreadable via import");
assert(typeof ns.ping === "function", "callable export preserved");
try { ns.ping(); throw new Error("expected denial"); }
catch (e) { assert(e.code === "VAEL_PERMISSION_DENIED", "callable gated, got " + e.code); }
"#;
    run_scoped_with_host(deny, &[], &root, host_test_module(Arc::clone(&counter)));
    assert_eq!(counter.load(Ordering::SeqCst), 0, "handler must not run");

    // Allowed constant is readable via import.
    let counter = Arc::new(AtomicUsize::new(0));
    let allow = r#"
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
assert(Vael.getBuiltInModulesList().includes("vael:hosttest"), "module listed when visible");
assert((await import("vael:hosttest")).ANSWER === 42, "constant readable via import");
"#;
    run_scoped_with_host(
        allow,
        &["--allow-sys=host@op:vael:hosttest#ANSWER".to_owned()],
        &root,
        host_test_module(Arc::clone(&counter)),
    );

    // A module whose exports are all denied constants is omitted from
    // the built-in list entirely.
    let secret_only =
        HostModule::new("vael:secretonly").with_esm_wrapper("export const SECRET = \"hunter2\";\n");
    let deny_list = r#"
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
assert(!Vael.getBuiltInModulesList().includes("vael:secretonly"), "fully denied module unlisted");
assert(Vael.getBuiltInModule("vael:secretonly") === undefined, "fully denied module absent");
const ns = await import("vael:secretonly");
assert(!("SECRET" in ns), "secret absent from ESM namespace");
"#;
    run_scoped_with_host(deny_list, &[], &root, secret_only);
}

/// Rev #8: `process.argv0` is the original argv0 (not the substituted
/// script argv), and `process.execArgv` returns the configured values
/// in checked mode.
#[cfg(feature = "node-compat")]
#[test]
fn process_argv0_and_exec_argv_checked() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(&dir);
    let orig_argv0 = std::env::args_os()
        .next()
        .map(|a| a.to_string_lossy().into_owned())
        .unwrap_or_else(|| "vjs".to_owned());
    let orig_json = serde_json::to_string(&orig_argv0).expect("path json");
    let allow = format!(
        r#"
import process from "node:process";
function assert(cond, msg) {{ if (!cond) throw new Error("assertion failed: " + msg); }}
assert(process.argv[0] === "script-name", "script argv substituted, got " + process.argv[0]);
assert(process.argv0 === {ORIG}, "argv0 preserved, got " + process.argv0);
assert(JSON.stringify(process.execArgv) === JSON.stringify(["--max-old-space-size=64"]), "execArgv authorized, got " + JSON.stringify(process.execArgv));
"#,
        ORIG = orig_json
    );
    let engine = scoped_engine(&["--allow-sys=read".to_owned()], &root);
    let mut runtime = Runtime::with_options(
        RuntimeOptions::new()
            .with_permissions(engine)
            .with_script_argv(vec!["script-name".to_owned(), "arg1".to_owned()])
            .with_exec_argv(vec!["--max-old-space-size=64".to_owned()]),
    )
    .expect("runtime");
    runtime
        .run_source("perm5b-argv-test.js", &allow)
        .expect("argv0/execArgv script succeeds");

    let deny = format!(
        r#"
import process from "node:process";
{ASSERT_HELPERS}
throwsCode(() => process.argv0, "ERR_ACCESS_DENIED", "argv0 denied");
throwsCode(() => process.execArgv, "ERR_ACCESS_DENIED", "execArgv denied");
"#,
        ASSERT_HELPERS = ASSERT_HELPERS
    );
    run_scoped(&deny, &[], &root);
}

/// F-18 + F-16: console writes need `sys:stdout`/`sys:stderr` and
/// `os.availableParallelism()` needs `sys:read@resource:cpu`.
#[cfg(feature = "node-compat")]
#[test]
fn console_and_available_parallelism_gated() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(&dir);
    let deny = r#"
import os from "node:os";
__ASSERT_HELPERS__
throwsCode(() => console.log("hello"), "VAEL_PERMISSION_DENIED", "console.log denied");
throwsCode(() => console.error("hello"), "VAEL_PERMISSION_DENIED", "console.error denied");
throwsCode(() => os.availableParallelism(), "ERR_ACCESS_DENIED", "availableParallelism denied");
"#
    .replace("__ASSERT_HELPERS__", ASSERT_HELPERS);
    run_scoped(&deny, &[], &root);

    let allow = r#"
import os from "node:os";
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
assert(typeof os.availableParallelism() === "number", "parallelism allowed");
assert(os.availableParallelism() >= 1, "parallelism positive");
"#;
    run_scoped(allow, &["--allow-sys=stdout,stderr,read".to_owned()], &root);
}

/// F-01: `vael:darwin/plist` host file operations are gated on
/// `fs:read`/`fs:write`; pure codecs stay exempt.
#[cfg(feature = "vael-darwin-plist")]
#[test]
fn darwin_plist_file_ops_gated() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(&dir);
    let plist_path = root.join("test.plist");
    let plist_json =
        serde_json::to_string(plist_path.to_str().expect("utf8 temp path")).expect("path json");
    let deny = format!(
        r#"
import {{ readFileSync, writeXmlFileSync, parseXml }} from "vael:darwin/plist";
{ASSERT_HELPERS}
assert(parseXml("<plist version=\"1.0\"><string>x</string></plist>") === "x", "codec exempt");
throwsCode(() => readFileSync({plist}), "VAEL_PERMISSION_DENIED", "plist read denied");
throwsCode(() => writeXmlFileSync({plist}, {{ a: "b" }}), "VAEL_PERMISSION_DENIED", "plist write denied");
"#,
        ASSERT_HELPERS = ASSERT_HELPERS,
        plist = plist_json
    );
    run_scoped(&deny, &[], &root);
    assert!(
        !plist_path.exists(),
        "denied write must not create the file"
    );

    // Windows checked-mode host paths fail closed by design
    // (`resolve_checked_host_path` denies provider fs paths), so
    // even a granted tree is denied there; mirror the windows
    // branches in the net suite instead of a round-trip. The
    // plist path itself is serde_json-escaped above, so the
    // backslashes in a Windows temp path reach JS intact.
    if cfg!(windows) {
        let windows_fail_closed = format!(
            r#"
import {{ writeXmlFileSync }} from "vael:darwin/plist";
{ASSERT_HELPERS}
throwsCode(() => writeXmlFileSync({plist}, {{ greeting: "hello" }}), "VAEL_PERMISSION_DENIED", "plist write fail-closed on windows");
"#,
            ASSERT_HELPERS = ASSERT_HELPERS,
            plist = plist_json
        );
        run_scoped(
            &windows_fail_closed,
            &[
                format!("--allow-fs=read@tree:{}", root.display()),
                format!("--allow-fs=write@tree:{}", root.display()),
            ],
            &root,
        );
        assert!(
            !plist_path.exists(),
            "windows fail-closed write must not create the file"
        );
        return;
    }

    let allow = format!(
        r#"
import {{ readFileSync, writeXmlFileSync }} from "vael:darwin/plist";
function assert(cond, msg) {{ if (!cond) throw new Error("assertion failed: " + msg); }}
writeXmlFileSync({plist}, {{ greeting: "hello" }});
const back = readFileSync({plist});
assert(back.greeting === "hello", "plist roundtrip, got " + JSON.stringify(back));
"#,
        plist = plist_json
    );
    run_scoped(
        &allow,
        &[
            format!("--allow-fs=read@tree:{}", root.display()),
            format!("--allow-fs=write@tree:{}", root.display()),
        ],
        &root,
    );
}

/// F-03/F-04 classification: win32 account mutations need
/// `sys:control` (not read), and `shortcut.create` gates `lnkPath`.
/// Non-Windows only: with a control grant the (unavailable) backend
/// error is distinguishable from a permission denial, while on
/// Windows the mutation would really run.
#[cfg(all(not(windows), feature = "vael-win32"))]
#[test]
fn win32_accounts_and_shortcut_classification() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(&dir);
    let lnk = root.join("test.lnk");
    let lnk_json = serde_json::to_string(lnk.to_str().expect("utf8 temp path")).expect("path json");
    let deny = format!(
        r#"
import {{ createUserSync }} from "vael:win32/accounts";
import {{ createSync }} from "vael:win32/shortcut";
{ASSERT_HELPERS}
throwsCode(() => createUserSync("u"), "VAEL_PERMISSION_DENIED", "account mutation denied");
throwsCode(() => createSync({{ lnkPath: {lnk}, target: "/bin/true" }}), "VAEL_PERMISSION_DENIED", "shortcut create denied");
"#,
        ASSERT_HELPERS = ASSERT_HELPERS,
        lnk = lnk_json
    );
    run_scoped(&deny, &[], &root);

    // A read-only grant must NOT authorize the mutation.
    let read_only = r#"
import { createUserSync } from "vael:win32/accounts";
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
let code = null;
try { createUserSync("u"); } catch (e) { code = e.code; }
assert(code === "VAEL_PERMISSION_DENIED", "read grant must not authorize mutation, got " + code);
"#;
    run_scoped(
        read_only,
        &["--allow-sys=read@resource:accounts".to_owned()],
        &root,
    );

    // With control, the gate passes and the unavailable backend
    // reports a non-permission error on this OS.
    let control = r#"
import { createUserSync } from "vael:win32/accounts";
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
let code = null;
try { createUserSync("u"); } catch (e) { code = e.code; }
assert(code !== "VAEL_PERMISSION_DENIED", "control grant passes gate (backend code=" + code + ")");
"#;
    run_scoped(
        control,
        &["--allow-sys=control@resource:accounts".to_owned()],
        &root,
    );
}

/// Rev #5: `vael:unix/user.umask()` is a read (`sys:read@resource:user`)
/// while `umask(mask)` mutates process state (`sys:control@resource:umask`).
/// Runs isolated: umask is process-wide.
#[cfg(all(unix, feature = "vael-unix"))]
#[test]
fn unix_user_umask_read_vs_control_isolated() {
    if !run_isolated_child("unix_user_umask_read_vs_control_isolated", &[]) {
        return;
    }
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(&dir);

    let deny = r#"
import { umask } from "vael:unix/user";
__ASSERT_HELPERS__
throwsCode(() => umask(), "VAEL_PERMISSION_DENIED", "umask query denied");
throwsCode(() => umask(0o022), "VAEL_PERMISSION_DENIED", "umask set denied");
"#
    .replace("__ASSERT_HELPERS__", ASSERT_HELPERS);
    run_scoped(&deny, &[], &root);

    // Read-only grant: query allowed, mutation stays denied and
    // leaves the mask unchanged.
    let read_only = r#"
import { umask } from "vael:unix/user";
__ASSERT_HELPERS__
const orig = umask();
assert(typeof orig === "number", "umask query allowed with read grant");
throwsCode(() => umask(0o022), "VAEL_PERMISSION_DENIED", "umask set denied with read grant");
assert(umask() === orig, "mask unchanged after denied set");
"#
    .replace("__ASSERT_HELPERS__", ASSERT_HELPERS);
    run_scoped(
        &read_only,
        &["--allow-sys=read@resource:user".to_owned()],
        &root,
    );

    // Control grant: mutation applies (and is restored).
    let control = r#"
import { umask } from "vael:unix/user";
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
const orig = umask();
umask(0o022);
assert(umask() === 0o022, "umask set applied with control grant");
umask(orig);
assert(umask() === orig, "umask restored");
"#;
    run_scoped(
        control,
        &[
            "--allow-sys=read@resource:user".to_owned(),
            "--allow-sys=control@resource:umask".to_owned(),
        ],
        &root,
    );
}

/// Rev #5: `isActive*`/`isEnabled*` service probes classify as
/// `sys:read@resource:service`, not `sys:control`: a read grant
/// passes the gate (backend errors are distinguishable), a
/// control-only grant does not authorize them, and mutations
/// (`startSync`) still need control.
#[cfg(feature = "vael-os-facades")]
#[test]
fn service_is_active_enabled_are_sys_read() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(&dir);

    let deny = r#"
import { isActiveSync, isEnabledSync } from "vael:os/service";
__ASSERT_HELPERS__
throwsCode(() => isActiveSync("sshd"), "VAEL_PERMISSION_DENIED", "isActive denied under deny-all");
throwsCode(() => isEnabledSync("sshd"), "VAEL_PERMISSION_DENIED", "isEnabled denied under deny-all");
"#
    .replace("__ASSERT_HELPERS__", ASSERT_HELPERS);
    run_scoped(&deny, &[], &root);

    // Control-only grant must NOT authorize the read probes.
    let control_only = r#"
import { isActiveSync } from "vael:os/service";
__ASSERT_HELPERS__
throwsCode(() => isActiveSync("sshd"), "VAEL_PERMISSION_DENIED", "control grant must not authorize isActive");
"#
    .replace("__ASSERT_HELPERS__", ASSERT_HELPERS);
    run_scoped(
        &control_only,
        &["--allow-sys=control@resource:service".to_owned()],
        &root,
    );

    // Read grant passes the gate for the probes (any backend result
    // or non-permission error is fine) but not for mutations.
    let read_grant = r#"
import { isActiveSync, isEnabledSync, startSync } from "vael:os/service";
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
let code = null;
try { isActiveSync("sshd"); } catch (e) { code = e.code; }
assert(code !== "VAEL_PERMISSION_DENIED", "isActive passes gate with read grant (backend code=" + code + ")");
code = null;
try { isEnabledSync("sshd"); } catch (e) { code = e.code; }
assert(code !== "VAEL_PERMISSION_DENIED", "isEnabled passes gate with read grant (backend code=" + code + ")");
code = null;
try { startSync("sshd"); } catch (e) { code = e.code; }
assert(code === "VAEL_PERMISSION_DENIED", "startSync needs control, got " + code);
"#;
    run_scoped(
        read_grant,
        &["--allow-sys=read@resource:service".to_owned()],
        &root,
    );
}

/// Rev #5: `wipeSecret(bytes)` is in-memory cleanup and stays
/// allowed with no keyring grant at all (and after revocation), so
/// secrets can always be scrubbed.
#[cfg(feature = "vael-os-facades")]
#[test]
fn wipe_secret_allowed_after_keyring_revocation() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(&dir);

    let deny_all = r#"
import { wipeSecret } from "vael:os/keyring";
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
const bytes = new Uint8Array([1, 2, 3, 4]);
wipeSecret(bytes);
assert(bytes.every((b) => b === 0), "wipeSecret zeroes under deny-all");
"#;
    run_scoped(deny_all, &[], &root);

    let revoked = r#"
import { wipeSecret } from "vael:os/keyring";
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
Vael.permissions.revokeSync({ domain: "sys", verb: "write", target: "resource:keyring" });
Vael.permissions.revokeSync({ domain: "sys", verb: "read", target: "resource:keyring" });
const bytes = new Uint8Array([9, 9, 9]);
wipeSecret(bytes);
assert(bytes.every((b) => b === 0), "wipeSecret zeroes after keyring revocation");
"#;
    run_scoped(
        revoked,
        &[
            "--allow-sys=read@resource:keyring".to_owned(),
            "--allow-sys=write@resource:keyring".to_owned(),
        ],
        &root,
    );
}

/// Rev #5 + F-07: a custom `HostModule` ESM wrapper in an exotic
/// form (`export *`, quoted export names, denied destructuring)
/// must fail closed in checked mode: the import throws
/// `VAEL_PERMISSION_DENIED` instead of leaking a denied export.
#[test]
fn host_module_exotic_wrapper_fails_closed() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(&dir);

    let cases: Vec<(&str, HostModule)> = vec![
        (
            "vael:wildtest",
            HostModule::new("vael:wildtest")
                .with_sync_fn("ping", |_, _| Ok(HostValue::String("pong".to_owned())))
                .with_esm_wrapper("export * from \"vael-host-native:vael:wildtest\";\n"),
        ),
        (
            "vael:quotedtest",
            HostModule::new("vael:quotedtest")
                .with_sync_fn("ping", |_, _| Ok(HostValue::String("pong".to_owned())))
                .with_esm_wrapper(
                    "export { ping as \"SECRET\" } from \"vael-host-native:vael:quotedtest\";\n",
                ),
        ),
        (
            "vael:destructuretest",
            HostModule::new("vael:destructuretest")
                .with_sync_fn("ping", |_, _| Ok(HostValue::String("pong".to_owned())))
                .with_esm_wrapper("export const { SECRET } = { SECRET: \"hunter2\" };\n"),
        ),
    ];
    for (specifier, module) in cases {
        let source = format!(
            r#"
function assert(cond, msg) {{ if (!cond) throw new Error("assertion failed: " + msg); }}
let code = null;
try {{ await import("{specifier}"); }} catch (e) {{ code = e.code; }}
assert(code === "VAEL_PERMISSION_DENIED", "exotic wrapper import denied, got " + code);
"#,
            specifier = specifier
        );
        run_scoped_with_host(&source, &[], &root, module);
    }
}

/// Rev #1: on the unrestricted fast path (`allow_all()`), a custom
/// `HostModule` wrapper using `export *` must be preserved verbatim
/// (matching the checked-mode fail-closed rejection above).
#[test]
fn host_module_wildcard_wrapper_allow_all_succeeds() {
    let module = HostModule::new("vael:wildalltest")
        .with_sync_fn("ping", |_, _| Ok(HostValue::String("pong".to_owned())))
        .with_esm_wrapper("export * from \"vael-host-native:vael:wildalltest\";\n");
    let mut runtime = Runtime::with_options(
        RuntimeOptions::new()
            .with_permissions(PermissionEngine::allow_all())
            .with_host_module(module),
    )
    .expect("runtime with allow-all permissions");
    runtime
        .run_source(
            "perm5b-wildall-test.js",
            r#"
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
const ns = await import("vael:wildalltest");
assert(typeof ns.ping === "function", "wildcard re-export preserved under allow_all");
assert(ns.ping() === "pong", "wildcard re-exported callable works under allow_all");
"#,
        )
        .expect("wildcard wrapper under allow_all succeeds");
}

/// Cross-platform (Windows + Unix) regression test for scoped
/// `--allow-fs=read@tree:<ws>` module loading (`.ts` + `.mts` + JSON
/// import attributes + nested workspace module) and `node:fs` reads.
#[cfg(feature = "node-compat")]
#[test]
fn scoped_tree_ts_mts_import_attributes_and_node_fs_allow_and_deny() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(&dir);
    let ws = root.join("ws");
    let outside = root.join("outside");
    std::fs::create_dir_all(ws.join("packages/shared")).unwrap();
    std::fs::create_dir_all(&outside).unwrap();

    std::fs::write(ws.join("mod.mts"), "export const mtsVal: number = 17;\n").unwrap();
    std::fs::write(
        ws.join("packages/shared/index.ts"),
        "export const sharedVal: string = 'ok';\n",
    )
    .unwrap();
    std::fs::write(ws.join("data.json"), "{\"k\":42}\n").unwrap();
    std::fs::write(ws.join("note.txt"), "hello-ws").unwrap();
    std::fs::write(outside.join("secret.mts"), "export const s = 1;\n").unwrap();
    std::fs::write(outside.join("secret.txt"), "nope").unwrap();

    let ws_json =
        serde_json::to_string(ws.to_str().expect("utf8 workspace path")).expect("ws json");
    let outside_secret_json = serde_json::to_string(
        outside
            .join("secret.txt")
            .to_str()
            .expect("utf8 secret path"),
    )
    .expect("secret json");

    let app = ws.join("app.ts");
    std::fs::write(
        &app,
        format!(
            r#"
import {{ mtsVal }} from "./mod.mts";
import {{ sharedVal }} from "./packages/shared/index.ts";
import data from "./data.json" with {{ type: "json" }};
import * as nfs from "node:fs";
import * as vfs from "vael:fs";

const WS = {ws_json};
const SECRET_TXT = {outside_secret_json};
function assert(cond: boolean, msg: string) {{
  if (!cond) throw new Error("assertion failed: " + msg);
}}

assert(mtsVal === 17, "mts import");
assert(sharedVal === "ok", "workspace ts import");
assert(data.k === 42, "json import attribute");
assert(nfs.readFileSync(WS + "/note.txt", "utf8") === "hello-ws", "node:fs read inside @tree");
assert(vfs.readTextFileSync(WS + "/note.txt") === "hello-ws", "vael:fs read inside @tree");

let nodeDenied: string | null = null;
try {{ nfs.readFileSync(SECRET_TXT, "utf8"); }} catch (e: any) {{ nodeDenied = e.code; }}
assert(nodeDenied === "ERR_ACCESS_DENIED", "outside node:fs read denied, got " + nodeDenied);

let importDenied: string | null = null;
try {{ await import("../outside/secret.mts"); }} catch (e: any) {{ importDenied = e.code; }}
assert(importDenied === "VAEL_PERMISSION_DENIED", "outside import denied, got " + importDenied);
"#
        ),
    )
    .unwrap();

    run_scoped_file(
        &app,
        &[format!("--allow-fs=read@tree:{}", ws.display())],
        &ws,
    );
}
