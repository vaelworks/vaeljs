//! Phase 5A permission wiring on the V8 engine: `run` (`vael:exec`,
//! `node:child_process`, `node:worker_threads`), `ffi` (`node:ffi`),
//! and `native` (`process.dlopen` / `vaeljs-napi`) enforcement.
//!
//! The Lite twin is `vaeljs-lite-core/tests/permissions_run_ffi_native.rs`
//! (native-addon cases are V8-only). Denied spawns are proven with a
//! side-effect sentinel file: if the forbidden process ever ran, the
//! sentinel would exist.

use std::path::{Path, PathBuf};

use vaeljs_core::permissions::{PermissionEngine, PermissionPolicy, parse_cli_permission_flag};
use vaeljs_core::{Runtime, RuntimeOptions};

#[allow(dead_code)]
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

/// The system C runtime library used for the `strlen` FFI probes.
///
/// On Unix `dlopen(null)` (the process image) exports `strlen` from
/// libc, so the probe uses the self image. The Windows process image
/// does not reliably export `strlen`, so the probe opens the canonical
/// `ucrtbase.dll` under `%SystemRoot%\System32` by absolute path
/// instead (a bare soname would authorize by soname spelling, and a
/// path open additionally requires an `fs:read` grant).
#[cfg(windows)]
fn ffi_strlen_library() -> PathBuf {
    let root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
    let dll = root.join(r"System32\ucrtbase.dll");
    let canonical = std::fs::canonicalize(&dll).unwrap_or(dll);
    let Some(text) = canonical.to_str() else {
        return canonical;
    };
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

/// JS expression opening the `strlen` probe library: `null` (self
/// image) on Unix, the JSON-escaped absolute `ucrtbase.dll` path on
/// Windows.
#[allow(dead_code)]
fn ffi_open_arg() -> String {
    #[cfg(windows)]
    {
        serde_json::to_string(
            ffi_strlen_library()
                .to_str()
                .expect("system directory path is utf8"),
        )
        .expect("json string")
    }
    #[cfg(not(windows))]
    {
        "null".to_owned()
    }
}

/// Permission target naming the probe library image:
/// `image:self` on Unix, `lib:<canonical ucrtbase.dll>` on Windows.
#[allow(dead_code)]
fn ffi_lib_target() -> String {
    #[cfg(windows)]
    {
        format!("lib:{}", ffi_strlen_library().display())
    }
    #[cfg(not(windows))]
    {
        "image:self".to_owned()
    }
}

/// Extra flags a path-based probe open needs on Windows: `fs:read` on
/// the exact `ucrtbase.dll` (path opens are fs-authorized in checked
/// mode). Empty on Unix, where the self image needs no fs grant.
#[allow(dead_code)]
fn ffi_lib_extra_flags() -> Vec<String> {
    #[cfg(windows)]
    {
        vec![format!(
            "--allow-fs=read@path:{}",
            ffi_strlen_library().display()
        )]
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

#[allow(dead_code)]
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

#[allow(dead_code)]
fn run_scoped(source: &str, flags: &[String], base: &Path) {
    let engine = scoped_engine(flags, base);
    let runtime = Runtime::with_options(RuntimeOptions::new().with_permissions(engine));
    runtime
        .expect("runtime with scoped permissions")
        .run_source("perm5-test.js", source)
        .expect("permission script succeeds");
}

#[cfg(unix)]
#[allow(dead_code)]
fn canonical_bin(name: &str) -> PathBuf {
    for candidate in [
        PathBuf::from("/bin").join(name),
        PathBuf::from("/usr/bin").join(name),
    ] {
        if let Ok(canonical) = std::fs::canonicalize(&candidate) {
            return canonical;
        }
    }
    panic!("{name} not found on this host");
}

#[cfg(unix)]
#[allow(dead_code)]
fn bin_flag(verb: &str, name: &str) -> String {
    format!("--allow-run={verb}@bin:{}", canonical_bin(name).display())
}

/// Grants shared by the unix spawn tests: executable reads under
/// `/usr`, the temp root tree, and the ambient env probes.
#[cfg(unix)]
#[allow(dead_code)]
fn base_flags(root: &Path) -> Vec<String> {
    let mut flags = vec![
        "--allow-fs=read,list@tree:/usr".to_owned(),
        format!("--allow-fs=read,list,write,remove@tree:{}", root.display()),
        "--allow-env=read,list@key:VAEL_PERM5_PUBLIC".to_owned(),
        "--allow-env=read,list@key:VAEL_PERM5_KEEP".to_owned(),
        "--deny-env=read,list@key:VAEL_PERM5_SECRET".to_owned(),
    ];
    // Spawn also checks `fs:read` on the canonical executable.
    // macOS keeps `sh` at /bin/sh (outside the /usr tree above)
    // while Linux resolves /bin -> /usr/bin, so grant the
    // canonicalized path explicitly (`canonical_bin` does the
    // same canonicalization for the run:spawn bin grant).
    for candidate in ["/bin/sh", "/usr/bin/sh"] {
        if let Ok(exe) = std::fs::canonicalize(candidate) {
            flags.push(format!("--allow-fs=read@path:{}", exe.display()));
            break;
        }
    }
    flags
}

#[allow(dead_code)]
fn set_ambient_env() {
    // SAFETY: disjoint VAEL_PERM5_* keys set before runtime creation.
    unsafe {
        std::env::set_var("VAEL_PERM5_SECRET", "leakme");
        std::env::set_var("VAEL_PERM5_PUBLIC", "pubval");
        std::env::set_var("VAEL_PERM5_KEEP", "keepval");
    }
}

#[cfg(all(unix, feature = "vael-exec"))]
#[test]
fn vael_exec_spawn_deny_allow_shell_and_revoke() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(&dir);
    let sh = canonical_bin("sh");
    let script = r#"
import { execSync, spawn } from "vael:exec";
const ROOT = __ROOT__;
const SH = __SH__;
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
function throwsCode(fn, code, msg) {
  try { fn(); } catch (e) { assert(e.code === code, msg + " (got " + e.code + ": " + e.message + ")"); return; }
  throw new Error("expected throw: " + msg);
}
// Denied spawn: the sentinel command must never run.
throwsCode(
  () => execSync(SH, ["-c", "echo ran > denied-sentinel.txt"], { cwd: ROOT }),
  "VAEL_PERMISSION_DENIED",
  "vael:exec spawn denied",
);
// Allowed temporarily via grant below is impossible in one runtime;
// this runtime has the spawn grant. Denied spawn above used a
// separate runtime — see the Rust harness for the split.
"#;
    // Phase 1: no run:spawn grant at all.
    let source = script
        .replace(
            "__ROOT__",
            &serde_json::to_string(root.to_str().expect("utf8")).expect("json"),
        )
        .replace(
            "__SH__",
            &serde_json::to_string(sh.to_str().expect("utf8")).expect("json"),
        );
    run_scoped(&source, &base_flags(&root), &root);
    assert!(
        !root.join("denied-sentinel.txt").exists(),
        "denied vael:exec spawn created the sentinel (process ran!)"
    );

    // Phase 2: spawn granted; shell-less sh -c allowed via bin grant,
    // kill denied (no run:kill grant), then revoked spawn denied.
    set_ambient_env();
    let mut flags = base_flags(&root);
    flags.push(bin_flag("spawn", "sh"));
    let source2 = r#"
import { execSync, spawn } from "vael:exec";
const ROOT = __ROOT__;
const SH = __SH__;
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
function throwsCode(fn, code, msg) {
  try { fn(); } catch (e) { assert(e.code === code, msg + " (got " + e.code + ": " + e.message + ")"); return; }
  throw new Error("expected throw: " + msg);
}
const out = execSync(SH, ["-c", "printf %s \"$VAEL_PERM5_SECRET|$VAEL_PERM5_PUBLIC\""], { cwd: ROOT });
assert(out.text() === "|pubval", "ambient env filtered, got: " + out.text());
execSync(SH, ["-c", "echo ran > allowed-sentinel.txt"], { cwd: ROOT });
// run:kill is not granted in this runtime.
const child = spawn(SH, ["-c", "sleep 30"], { cwd: ROOT });
throwsCode(() => child.kill(), "VAEL_PERMISSION_DENIED", "vael:exec kill denied");
try { await child[Symbol.asyncDispose]?.(); } catch {}
// Post-revoke: spawn denied again, sentinel from phase 2 untouched.
Vael.permissions.revokeSync({ domain: "run", verb: "spawn", target: "bin:" + SH });
throwsCode(
  () => execSync(SH, ["-c", "echo ran > revoked-sentinel.txt"], { cwd: ROOT }),
  "VAEL_PERMISSION_DENIED",
  "vael:exec spawn denied after revoke",
);
"#;
    let source2 = source2
        .replace(
            "__ROOT__",
            &serde_json::to_string(root.to_str().expect("utf8")).expect("json"),
        )
        .replace(
            "__SH__",
            &serde_json::to_string(sh.to_str().expect("utf8")).expect("json"),
        );
    run_scoped(&source2, &flags, &root);
    assert!(
        root.join("allowed-sentinel.txt").exists(),
        "allowed vael:exec spawn did not run"
    );
    assert!(
        !root.join("revoked-sentinel.txt").exists(),
        "post-revoke vael:exec spawn ran (sentinel created)"
    );
}

#[cfg(all(unix, feature = "vael-exec"))]
#[test]
fn vael_exec_kill_allowed_with_grant() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(&dir);
    set_ambient_env();
    let mut flags = base_flags(&root);
    flags.push(bin_flag("spawn", "sh"));
    flags.push("--allow-run=kill".to_owned());
    let sh = canonical_bin("sh");
    let source = r#"
import { spawn } from "vael:exec";
const ROOT = __ROOT__;
const SH = __SH__;
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
const child = spawn(SH, ["-c", "sleep 30"], { cwd: ROOT });
child.kill();
const status = await child.wait();
assert(status !== null && status.success === false, "killed child wait status");
try { await child[Symbol.asyncDispose]?.(); } catch {}
"#;
    let source = source
        .replace(
            "__ROOT__",
            &serde_json::to_string(root.to_str().expect("utf8")).expect("json"),
        )
        .replace(
            "__SH__",
            &serde_json::to_string(sh.to_str().expect("utf8")).expect("json"),
        );
    run_scoped(&source, &flags, &root);
}

#[cfg(all(unix, feature = "node-compat"))]
#[test]
fn node_child_process_spawn_deny_allow_shell_env_kill_revoke() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(&dir);
    let sh = canonical_bin("sh");
    // Phase 1: no run:spawn grant.
    let mut flags = base_flags(&root);
    flags.push("--allow-env=read,list@glob:VAEL_PERM5_*".to_owned());
    flags.push("--deny-env=read,list@key:VAEL_PERM5_SECRET".to_owned());
    let source = r#"
import { spawnSync } from "node:child_process";
const ROOT = __ROOT__;
const SH = __SH__;
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
let code = null;
try { spawnSync(SH, ["-c", "echo ran > denied-sentinel.txt"], { cwd: ROOT, encoding: "utf8" }); }
catch (e) { code = e.code; }
assert(code === "ERR_ACCESS_DENIED", "node spawnSync denied code: " + code);
// shell:true is blocked (permission layer and/or shell-disabled gate).
let shellThrew = false;
try { spawnSync(SH, ["-c", "echo ran > shell-sentinel.txt"], { cwd: ROOT, shell: true, encoding: "utf8" }); }
catch { shellThrew = true; }
assert(shellThrew, "shell:true blocked");
"#;
    let source = source
        .replace(
            "__ROOT__",
            &serde_json::to_string(root.to_str().expect("utf8")).expect("json"),
        )
        .replace(
            "__SH__",
            &serde_json::to_string(sh.to_str().expect("utf8")).expect("json"),
        );
    run_scoped(&source, &flags, &root);
    assert!(
        !root.join("denied-sentinel.txt").exists(),
        "denied node spawnSync ran (sentinel created)"
    );
    assert!(
        !root.join("shell-sentinel.txt").exists(),
        "shell:true spawn ran (sentinel created)"
    );

    // Phase 2: spawn granted, kill denied, env filtered, revoke.
    set_ambient_env();
    flags.push(bin_flag("spawn", "sh"));
    let source2 = r#"
import { spawnSync, spawn } from "node:child_process";
const ROOT = __ROOT__;
const SH = __SH__;
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
const filtered = spawnSync(SH, ["-c", "printf %s \"$VAEL_PERM5_SECRET|$VAEL_PERM5_PUBLIC\""], { cwd: ROOT, encoding: "utf8" });
assert(filtered.status === 0, "spawnSync allowed status: " + JSON.stringify(filtered));
assert(filtered.stdout === "|pubval", "node ambient env filtered, got: " + filtered.stdout);
const ok = spawnSync(SH, ["-c", "echo ran > allowed-sentinel.txt"], { cwd: ROOT, encoding: "utf8" });
assert(ok.status === 0, "allowed spawnSync status");
// run:kill denied: kill() must not deliver the signal.
const child = spawn(SH, ["-c", "sleep 30"], { cwd: ROOT });
let killCode = null;
try { child.kill(); } catch (e) { killCode = e.code; }
assert(killCode === "ERR_ACCESS_DENIED", "node kill denied code: " + killCode);
assert(child.killed === false, "node child not killed after deny");
// Post-revoke spawn denial.
Vael.permissions.revokeSync({ domain: "run", verb: "spawn", target: "bin:" + SH });
let revokeCode = null;
try { spawnSync(SH, ["-c", "echo ran > revoked-sentinel.txt"], { cwd: ROOT, encoding: "utf8" }); }
catch (e) { revokeCode = e.code; }
assert(revokeCode === "ERR_ACCESS_DENIED", "node spawn denied after revoke: " + revokeCode);
"#;
    let source2 = source2
        .replace(
            "__ROOT__",
            &serde_json::to_string(root.to_str().expect("utf8")).expect("json"),
        )
        .replace(
            "__SH__",
            &serde_json::to_string(sh.to_str().expect("utf8")).expect("json"),
        );
    run_scoped(&source2, &flags, &root);
    assert!(
        root.join("allowed-sentinel.txt").exists(),
        "allowed node spawnSync did not run"
    );
    assert!(
        !root.join("revoked-sentinel.txt").exists(),
        "post-revoke node spawnSync ran (sentinel created)"
    );
}

#[cfg(all(feature = "node-compat", not(target_arch = "wasm32")))]
#[test]
fn worker_run_gate_inherit_revoke_and_env_filter() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(&dir);
    set_ambient_env();
    // Phase 1: no run:worker grant — creation denied.
    let flags = vec![
        "--allow-env=read,list@key:VAEL_PERM5_PUBLIC".to_owned(),
        "--deny-env=read,list@key:VAEL_PERM5_SECRET".to_owned(),
    ];
    run_scoped(
        r#"
        import { Worker } from "node:worker_threads";
        function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
        let code = null;
        try { new Worker("globalThis.x = 1;", { eval: true }); } catch (e) { code = e.code; }
        assert(code === "ERR_ACCESS_DENIED", "worker denied code: " + code);
        "#,
        &flags,
        &root,
    );

    // Phase 2: entry:eval granted. Worker env filtered; nested spawn
    // works before revoke and is denied after the parent revokes.
    let flags2 = vec![
        "--allow-run=worker@entry:eval".to_owned(),
        "--allow-env=read,list@key:VAEL_PERM5_PUBLIC".to_owned(),
        "--deny-env=read,list@key:VAEL_PERM5_SECRET".to_owned(),
    ];
    run_scoped(
        r#"
        import { Worker } from "node:worker_threads";
        function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
        const workerCode = `
          import { parentPort, Worker } from "node:worker_threads";
          import process from "node:process";
          function envProbe() {
            let pub = null, sec = null;
            try { pub = process.env.VAEL_PERM5_PUBLIC; } catch (e) { pub = "ERR:" + e.code; }
            try { sec = process.env.VAEL_PERM5_SECRET; } catch (e) { sec = "ERR:" + e.code; }
            return [pub, sec];
          }
          async function tryNested(label) {
            try {
              const inner = new Worker("globalThis.y = 2;", { eval: true });
              parentPort.postMessage([label, "OK"]);
              await inner.terminate();
            } catch (e) {
              parentPort.postMessage([label, "ERR:" + e.code]);
            }
          }
          parentPort.on("message", async (m) => { if (m === "nested") await tryNested("nested"); });
          const envResult = envProbe();
          parentPort.postMessage(["env", envResult[0], envResult[1]]);
          await tryNested("nested-before-revoke");
        `;
        const worker = new Worker(workerCode, {
          eval: true,
          env: { VAEL_PERM5_SECRET: "leakme", VAEL_PERM5_PUBLIC: "pubval" },
        });
        const waitFor = (label) => new Promise((resolve, reject) => {
          const timer = setTimeout(() => reject(new Error("timeout waiting for " + label)), 15000);
          worker.on("message", (m) => { if (m[0] === label) { clearTimeout(timer); resolve(m); } });
        });
        const envMsg = await waitFor("env");
        assert(envMsg[1] === "pubval", "worker public env kept: " + envMsg.join(":"));
        assert(envMsg[2] !== "leakme", "worker secret env filtered: " + envMsg.join(":"));
        const before = await waitFor("nested-before-revoke");
        assert(before[1] === "OK", "nested worker allowed before revoke: " + before.join(":"));
        Vael.permissions.revokeSync({ domain: "run", verb: "worker", target: "entry:eval" });
        const nestedPromise = waitFor("nested");
        worker.postMessage("nested");
        const after = await nestedPromise;
        assert(after[1] === "ERR:ERR_ACCESS_DENIED", "nested worker denied after parent revoke: " + after.join(":"));
        await worker.terminate();
        "#,
        &flags2,
        &root,
    );
}

#[cfg(all(feature = "node-ffi", not(target_arch = "wasm32")))]
fn run_ffi_scoped(source: &str, flags: &[String], base: &Path, allow_ffi: bool) {
    let engine = scoped_engine(flags, base);
    let mut runtime = Runtime::with_options(
        RuntimeOptions::new()
            .with_permissions(engine)
            .with_allow_ffi(allow_ffi),
    )
    .expect("ffi runtime");
    runtime
        .run_source("perm5-ffi-test.js", source)
        .expect("ffi permission script succeeds");
}

#[cfg(all(feature = "node-ffi", not(target_arch = "wasm32")))]
#[test]
fn ffi_verbs_denied_even_with_allow_ffi_true() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(&dir);
    let script = r#"
import { DynamicLibrary, dlopen, getRawPointer } from "node:ffi";
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
function codeOf(fn) { try { fn(); } catch (e) { return e.code; } return "NO-THROW"; }
// ffi:open denied (no grant).
assert(codeOf(() => new DynamicLibrary(null)) === "ERR_ACCESS_DENIED", "ffi:open denied");
// ffi:memory denied via getRawPointer (open grant irrelevant).
assert(codeOf(() => getRawPointer(new Uint8Array(4))) === "ERR_ACCESS_DENIED", "ffi:memory denied");
"#;
    // No ffi grants at all, but the embedder switch is on.
    run_ffi_scoped(script, &[], &root, true);

    // open self granted; symbol denied.
    run_ffi_scoped(
        r#"
        import { DynamicLibrary } from "node:ffi";
        function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
        const lib = new DynamicLibrary(null);
        let code = null;
        try { lib.getSymbol("strlen"); } catch (e) { code = e.code; }
        assert(code === "ERR_ACCESS_DENIED", "ffi:symbol denied: " + code);
        lib.close();
        "#,
        &["--allow-ffi=open@image:self".to_owned()],
        &root,
        true,
    );

    // open+symbol+memory granted; call denied. On Windows the probe
    // library is `ucrtbase.dll` by absolute path (the process image has
    // no reliable `strlen` export), so grants name `lib:<dll>` and the
    // open also needs the `fs:read` flag from `ffi_lib_extra_flags`.
    let lib_target = ffi_lib_target();
    let phase3_source = r#"
        import { dlopen, getRawPointer } from "node:ffi";
        function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
        const { lib, functions } = dlopen(__LIB__, { strlen: { arguments: ["pointer"], return: "int32" } });
        const ptr = getRawPointer(new Uint8Array([97, 0]));
        let code = null;
        try { functions.strlen(ptr); } catch (e) { code = e.code; }
        assert(code === "ERR_ACCESS_DENIED", "ffi:call denied: " + code);
        lib.close();
        "#
    .replace("__LIB__", &ffi_open_arg());
    let mut phase3_flags = vec![
        format!("--allow-ffi=open@{lib_target}"),
        format!("--allow-ffi=symbol@{lib_target}"),
        "--allow-ffi=memory@image:raw".to_owned(),
    ];
    phase3_flags.extend(ffi_lib_extra_flags());
    run_ffi_scoped(&phase3_source, &phase3_flags, &root, true);
}

#[cfg(all(unix, feature = "node-ffi", not(target_arch = "wasm32")))]
#[test]
fn ffi_allow_all_verbs_succeeds_and_allow_ffi_false_dominates() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(&dir);
    run_ffi_scoped(
        r#"
        import { dlopen, getRawPointer } from "node:ffi";
        function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
        const { lib, functions } = dlopen(null, { strlen: { arguments: ["pointer"], return: "int32" } });
        const ptr = getRawPointer(new Uint8Array([97, 98, 99, 0]));
        assert(functions.strlen(ptr) === 3, "ffi call allowed");
        lib.close();
        "#,
        &["--allow-ffi".to_owned()],
        &root,
        true,
    );

    // with_allow_ffi(false) dominates even a sealed allow-all engine.
    let mut runtime = Runtime::with_options(
        RuntimeOptions::new()
            .with_permissions(PermissionEngine::allow_all())
            .with_allow_ffi(false),
    )
    .expect("ffi runtime");
    runtime
        .run_source(
            "perm5-ffi-off.js",
            r#"
            import { DynamicLibrary } from "node:ffi";
            let code = null;
            try { new DynamicLibrary(null); } catch (e) { code = e.code; }
            if (code !== "ERR_ACCESS_DENIED") throw new Error("allow_ffi(false) must dominate: " + code);
            "#,
        )
        .expect("allow_ffi(false) script succeeds");
}

#[cfg(all(feature = "native-addons", feature = "node-compat"))]
#[test]
fn native_load_denied_by_permission_and_allow_native_false_dominates() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(&dir);
    let addon = root.join("missing-addon.node");
    let addon_js = serde_json::to_string(addon.to_str().expect("utf8")).expect("json");

    // Permission denies native:load even though the embedder switch is on.
    let engine = scoped_engine(&[], &root);
    let mut runtime = Runtime::with_options(
        RuntimeOptions::new()
            .with_permissions(engine)
            .with_allow_native(true),
    )
    .expect("native runtime");
    let source = format!(
        r#"
        import process from "node:process";
        let code = null;
        try {{ process.dlopen({{ exports: {{}} }}, {addon_js}); }} catch (e) {{ code = e.code; }}
        if (code !== "ERR_ACCESS_DENIED") throw new Error("native:load denied code: " + code);
        "#
    );
    runtime
        .run_source("perm5-native-test.js", &source)
        .expect("native denied script succeeds");

    // with_allow_native(false) dominates even a sealed allow-all engine.
    let mut runtime = Runtime::with_options(
        RuntimeOptions::new()
            .with_permissions(PermissionEngine::allow_all())
            .with_allow_native(false),
    )
    .expect("native runtime");
    let source = format!(
        r#"
        import process from "node:process";
        let code = null;
        try {{ process.dlopen({{ exports: {{}} }}, {addon_js}); }} catch (e) {{ code = e.code; }}
        if (code !== "ERR_NATIVE_DENIED") throw new Error("allow_native(false) must dominate: " + code);
        "#
    );
    runtime
        .run_source("perm5-native-off.js", &source)
        .expect("allow_native(false) script succeeds");
}

#[cfg(all(feature = "node-ffi", not(target_arch = "wasm32")))]
#[test]
fn ffi_existing_capabilities_blocked_after_revocation() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(&dir);
    let source = r#"
        import { dlopen, getRawPointer, toArrayBuffer, toBuffer } from "node:ffi";
        function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
        function deniedCode(fn) {
          try { fn(); } catch (e) { return e.code; }
          return "NO-THROW";
        }
        const { lib, functions } = dlopen(__LIB__, { strlen: { arguments: ["pointer"], return: "int32" } });
        const ptr = getRawPointer(new Uint8Array([97, 0]));
        assert(functions.strlen(ptr) === 1, "ffi call allowed before revoke");
        // Zero-copy view works while ffi:memory is granted.
        const view = toArrayBuffer(ptr, 1, false);
        assert(view.byteLength === 1, "zero-copy view before revoke");
        // Revoke ffi:call: the already-resolved symbol capability dies.
        Vael.permissions.revokeSync({ domain: "ffi", verb: "call", target: __TARGET__ });
        assert(
          deniedCode(() => functions.strlen(ptr)) === "ERR_ACCESS_DENIED",
          "ffi:call denied after revoke for existing symbol",
        );
        // Revoke ffi:symbol: resolving through the open handle dies.
        Vael.permissions.revokeSync({ domain: "ffi", verb: "symbol", target: __TARGET__ });
        assert(
          deniedCode(() => lib.getSymbol("memcpy")) === "ERR_ACCESS_DENIED",
          "ffi:symbol denied after revoke for open handle",
        );
        // Revoke ffi:memory: raw pointer and zero-copy views die.
        Vael.permissions.revokeSync({ domain: "ffi", verb: "memory", target: "image:raw" });
        assert(
          deniedCode(() => getRawPointer(new Uint8Array(1))) === "ERR_ACCESS_DENIED",
          "ffi:memory denied after revoke (getRawPointer)",
        );
        assert(
          deniedCode(() => toArrayBuffer(ptr, 1, false)) === "ERR_ACCESS_DENIED",
          "ffi:memory denied after revoke (toArrayBuffer zero-copy)",
        );
        assert(
          deniedCode(() => toBuffer(ptr, 1, false)) === "ERR_ACCESS_DENIED",
          "ffi:memory denied after revoke (toBuffer zero-copy)",
        );
        lib.close();
        "#
    .replace("__LIB__", &ffi_open_arg())
    .replace(
        "__TARGET__",
        &serde_json::to_string(&ffi_lib_target()).expect("target json"),
    );
    let mut revoke_flags = vec!["--allow-ffi".to_owned()];
    revoke_flags.extend(ffi_lib_extra_flags());
    run_ffi_scoped(&source, &revoke_flags, &root, true);
}

#[cfg(all(unix, feature = "vael-exec", not(target_arch = "wasm32")))]
#[test]
fn vael_exec_script_fails_closed_in_checked_mode() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(&dir);
    let mut flags = base_flags(&root);
    flags.push("--allow-run=spawn".to_owned());
    flags.push("--allow-run=shell".to_owned());
    run_scoped(
        r#"
        import { execSync, exec } from "vael:exec/script";
        function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
        let syncCode = null;
        try { execSync("echo ran > script-sentinel.txt"); } catch (e) { syncCode = e.code; }
        assert(syncCode === "VAEL_PERMISSION_DENIED", "script execSync denied code: " + syncCode);
        let asyncCode = null;
        try { await exec("echo ran > script-sentinel.txt"); } catch (e) { asyncCode = e.code; }
        assert(asyncCode === "VAEL_PERMISSION_DENIED", "script exec denied code: " + asyncCode);
        "#,
        &flags,
        &root,
    );
    assert!(
        !root.join("script-sentinel.txt").exists(),
        "vael:exec/script ran in checked mode (sentinel created)"
    );
}

#[cfg(all(feature = "native-addons", feature = "node-compat"))]
#[allow(dead_code)]
#[path = "../../vaeljs-napi/tests/fixtures/support.rs"]
mod native_fixture;

#[cfg(all(
    feature = "native-addons",
    feature = "node-compat",
    any(
        target_os = "linux",
        target_os = "macos",
        all(target_os = "windows", target_env = "msvc")
    )
))]
#[test]
fn native_cached_addon_reload_denied_after_revocation() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(&dir);
    native_fixture::fixtures(&root);
    let addon = root.join("direct.node");
    let entry = root.join("main.mjs");
    let addon_js = serde_json::to_string(addon.to_str().expect("utf8")).expect("json");
    std::fs::write(
        &entry,
        format!(
            r#"
            import process from "node:process";
            function assert(cond, msg) {{ if (!cond) throw new Error("assertion failed: " + msg); }}
            const first = {{}};
            process.dlopen({{ exports: first }}, {addon_js});
            assert(typeof first.counts === "function", "first native load succeeded");
            Vael.permissions.revokeSync({{ domain: "native", verb: "load", target: "addon:" + {addon_js} }});
            let code = null;
            try {{ process.dlopen({{ exports: {{}} }}, {addon_js}); }} catch (e) {{ code = e.code; }}
            assert(code === "ERR_ACCESS_DENIED", "cached native reload denied after revoke: " + code);
            "#
        ),
    )
    .expect("write entry");
    let engine = scoped_engine(
        &[
            format!("--allow-native=load@addon:{}", addon.display()),
            format!("--allow-fs=read@tree:{}", root.display()),
        ],
        &root,
    );
    let mut runtime = Runtime::with_options(
        RuntimeOptions::new()
            .with_permissions(engine)
            .with_allow_native(true)
            .with_local_cjs_root(&root),
    )
    .expect("native runtime");
    runtime
        .run_file(&entry)
        .expect("native cached-reload script succeeds");
}

#[cfg(all(unix, feature = "vael-exec"))]
#[test]
fn which_explicit_path_and_all_denied_path_return_none() {
    struct ProbeGuard(PathBuf);
    impl Drop for ProbeGuard {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(&self.0);
        }
    }

    // An executable probe in the live cwd: the pre-fix bug turned an
    // all-denied filtered PATH into `Some("")`, which Unix `which`
    // probes as `.` in the live cwd and would find this file.
    let cwd = std::env::current_dir().expect("current dir");
    let probe_name = format!("vael-perm5-which-probe-{}", std::process::id());
    let probe = cwd.join(&probe_name);
    std::fs::write(&probe, b"#!/bin/sh\n").expect("write probe");
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&probe, std::fs::Permissions::from_mode(0o755))
            .expect("chmod probe");
    }
    let _guard = ProbeGuard(probe.clone());

    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(&dir);
    let source = r#"
import { whichSync, whichAllSync } from "vael:exec";
import process from "node:process";
const PROBE = __PROBE__;
const NAME = __NAME__;
const CWD = __CWD__;
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
// Explicit path-like names bypass PATH filtering in `which`, so they
// are gated on fs:read directly: denied here (no fs grant).
assert(whichSync(PROBE) === null, "explicit denied path must not be probed");
assert(whichAllSync(PROBE).length === 0, "explicit denied path (all) must be empty");
// Every PATH directory denied: the search is distinctly empty and
// must never degrade into probing "." in the live cwd (where the
// probe executable exists).
process.env.PATH = CWD;
assert(whichSync(NAME) === null, "all-denied PATH must not probe '.'");
assert(whichAllSync(NAME).length === 0, "all-denied PATH (all) must be empty");
"#;
    let source = source
        .replace(
            "__PROBE__",
            &serde_json::to_string(probe.to_str().expect("utf8")).expect("json"),
        )
        .replace(
            "__NAME__",
            &serde_json::to_string(&probe_name).expect("json"),
        )
        .replace(
            "__CWD__",
            &serde_json::to_string(cwd.to_str().expect("utf8")).expect("json"),
        );
    run_scoped(
        &source,
        &["--allow-env=read,write,list@key:PATH".to_owned()],
        &root,
    );
}
