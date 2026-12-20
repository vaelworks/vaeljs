//! Phase 3B isolated JS policy VM (`Vael.permissions` authorizers in a
//! separate V8 isolate) on the QuickJS engine. The V8 twin is
//! `vaeljs-core/tests/permissions_policy_vm.rs`.

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use vaeljs_lite_core::permissions::{
    PermissionEngine, PermissionPolicy, parse_cli_permission_flag,
};
use vaeljs_lite_core::{Runtime, RuntimeOptions};

fn canonical_temp_root(dir: &tempfile::TempDir) -> PathBuf {
    std::fs::canonicalize(dir.path()).expect("canonical temp dir")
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

fn set_keys() {
    // SAFETY: this test binary's tests use disjoint VAEL_POLVM_* keys and
    // always set the same values before building any runtime.
    unsafe {
        std::env::set_var("VAEL_POLVM_ALLOW", "allowval");
        std::env::set_var("VAEL_POLVM_DENY", "denyval");
        std::env::set_var("VAEL_POLVM_ONCE", "onceval");
        std::env::set_var("VAEL_POLVM_SUB", "subval");
        std::env::set_var("VAEL_POLVM_FIRST", "firstval");
        std::env::set_var("VAEL_POLVM_SECOND", "secondval");
        std::env::set_var("VAEL_POLVM_STATIC", "staticval");
        std::env::set_var("VAEL_POLVM_RUSTVETO", "rustval");
        std::env::set_var("VAEL_POLVM_WALLOW", "wallowval");
        std::env::set_var("VAEL_POLVM_WDENY", "wdenyval");
        std::env::set_var("VAEL_POLVM_FAIL", "failval");
        std::env::set_var("VAEL_POLVM_QKEY", "qkeyval");
        std::env::set_var("VAEL_POLVM_REVOKEBOOT", "revokebootval");
    }
}

fn glob_flags() -> Vec<String> {
    vec!["--allow-env=read@glob:VAEL_POLVM_*".to_owned()]
}

#[cfg(all(feature = "vael-env", feature = "node-compat"))]
fn run_with_policy(
    guest: &str,
    policy: &str,
    flags: &[String],
    base: &Path,
) -> Result<(), vaeljs_lite_core::Error> {
    set_keys();
    let engine = scoped_engine(flags, base);
    #[cfg(all(feature = "node-compat", not(target_arch = "wasm32")))]
    let options = RuntimeOptions::new()
        .with_permissions(engine)
        .with_worker_host(true)
        .with_permission_policy_source(policy.to_owned());
    #[cfg(not(all(feature = "node-compat", not(target_arch = "wasm32"))))]
    let options = RuntimeOptions::new()
        .with_permissions(engine)
        .with_permission_policy_source(policy.to_owned());
    let mut runtime = Runtime::with_options(options)?;
    runtime.run_source("permissions-policy-vm-test.js", guest)
}

#[cfg(all(feature = "vael-env", feature = "node-compat"))]
#[test]
fn on_allows_matching_denies_other_and_guest_starts_locked() {
    let dir = tempfile::tempdir().expect("temp dir");
    let base = canonical_temp_root(&dir);
    let policy = r#"
        Vael.permissions.on("env:read", (info) =>
          info.key === "VAEL_POLVM_ALLOW"
            ? true
            : { allow: false, reason: "policy-nope" });
        Vael.permissions.lock();
    "#;
    run_with_policy(
        r#"
        import { get } from "vael:os/env";
        import process from "node:process";
        function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
        // Guest prototype tampering has zero effect on the policy VM.
        Object.prototype.allow = true;
        try {
          assert(get("VAEL_POLVM_ALLOW") === "allowval", "matching event allowed");
          assert(process.env.VAEL_POLVM_ALLOW === "allowval", "node matching allowed");
        } finally {
          delete Object.prototype.allow;
        }
        let code = null;
        try { get("VAEL_POLVM_DENY"); } catch (e) { code = e.code; }
        assert(code === "VAEL_PERMISSION_DENIED", "vael denied with reason: " + code);
        code = null;
        try { process.env.VAEL_POLVM_DENY; } catch (e) { code = e.code; }
        assert(code === "ERR_ACCESS_DENIED", "node denied: " + code);
        // Guest code is locked: registration attempts fail.
        code = null;
        try { Vael.permissions.on("env:read", () => true); } catch (e) { code = e.code; }
        assert(code === "VAEL_PERMISSIONS_LOCKED", "guest on locked: " + code);
        code = null;
        try { Vael.permissions.once("env:read", () => true); } catch (e) { code = e.code; }
        assert(code === "VAEL_PERMISSIONS_LOCKED", "guest once locked: " + code);
        "#,
        policy,
        &glob_flags(),
        &base,
    )
    .expect("guest script succeeds");
}

#[cfg(all(feature = "vael-env", feature = "node-compat"))]
#[test]
fn once_fires_exactly_once_then_denies() {
    let dir = tempfile::tempdir().expect("temp dir");
    let base = canonical_temp_root(&dir);
    run_with_policy(
        r#"
        import { get } from "vael:os/env";
        function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
        assert(get("VAEL_POLVM_ONCE") === "onceval", "first once read allowed");
        let code = null;
        try { get("VAEL_POLVM_ONCE"); } catch (e) { code = e.code; }
        assert(code === "VAEL_PERMISSION_DENIED", "second read denied after once consumed: " + code);
        "#,
        r#"
        Vael.permissions.once("env:read", (info) => info.key === "VAEL_POLVM_ONCE");
        "#,
        &glob_flags(),
        &base,
    )
    .expect("guest script succeeds");
}

#[cfg(all(feature = "vael-env", feature = "node-compat"))]
#[test]
fn unsubscribe_dispose_removes_listener() {
    let dir = tempfile::tempdir().expect("temp dir");
    let base = canonical_temp_root(&dir);
    run_with_policy(
        r#"
        import { get } from "vael:os/env";
        if (get("VAEL_POLVM_SUB") !== "subval") throw new Error("disposed listener still vetoed");
        "#,
        r#"
        const sub = Vael.permissions.on("env:read", () => false);
        sub.dispose();
        if (sub.active !== false) throw new Error("subscription should report inactive");
        "#,
        &glob_flags(),
        &base,
    )
    .expect("guest script succeeds");
}

#[cfg(all(feature = "vael-env", feature = "node-compat"))]
#[test]
fn audit_observer_receives_events_and_throwing_observers_do_not_break_voters() {
    let dir = tempfile::tempdir().expect("temp dir");
    let base = canonical_temp_root(&dir);
    set_keys();
    let mut policy = PermissionPolicy::deny_all();
    for flag in glob_flags() {
        let rule = parse_cli_permission_flag(&flag, &base).expect("valid flag");
        policy = policy.with_rule(rule).expect("rule within bounds");
    }
    let engine = PermissionEngine::builder(policy)
        .with_revocation(true)
        .with_observer(|_record: &vaeljs_lite_core::permissions::PermissionAudit| {
            panic!("rust observer boom")
        })
        .build();
    let mut runtime = Runtime::with_options(
        RuntimeOptions::new()
            .with_permissions(engine)
            .with_permission_policy_source(
                r#"
                let audited = false;
                Vael.permissions.on("*", (info) => {
                  if (info.key === "VAEL_POLVM_FIRST" && info.outcome === "allow") audited = true;
                }, { mode: "audit" });
                Vael.permissions.on("*", () => { throw new Error("audit boom"); }, { mode: "audit" });
                Vael.permissions.on("env:read", (info) =>
                  info.key === "VAEL_POLVM_FIRST" ? true : audited);
                "#
                .to_owned(),
            ),
    )
    .expect("runtime with policy");
    runtime
        .run_source(
            "permissions-policy-vm-audit.js",
            r#"
            import { get } from "vael:os/env";
            function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
            assert(get("VAEL_POLVM_FIRST") === "firstval", "first read allowed");
            // Audit delivery is independent best-effort (never blocks the
            // decision path): yield briefly so the owner thread can run
            // the queued audit observer while no Decide is waiting.
            await new Promise((resolve) => setTimeout(resolve, 100));
            assert(get("VAEL_POLVM_SECOND") === "secondval", "second read allowed only after audit ran");
            "#,
        )
        .expect("guest script succeeds");
}

#[cfg(all(feature = "vael-env", feature = "node-compat"))]
#[test]
fn fail_closed_on_throw_undefined_promise_thenable_accessor_and_proxy() {
    let dir = tempfile::tempdir().expect("temp dir");
    let base = canonical_temp_root(&dir);
    let cases: &[(&str, &str)] = &[
        (
            "throw",
            r#"Vael.permissions.on("env:read", () => { throw new Error("boom"); });"#,
        ),
        ("undefined", r#"Vael.permissions.on("env:read", () => {});"#),
        (
            "promise",
            r#"Vael.permissions.on("env:read", () => Promise.resolve(true));"#,
        ),
        (
            "thenable",
            r#"Vael.permissions.on("env:read", () => ({ allow: true, then() {} }));"#,
        ),
        ("number", r#"Vael.permissions.on("env:read", () => 1);"#),
        (
            "proxy",
            r#"Vael.permissions.on("env:read", () => new Proxy({ allow: true }, {}));"#,
        ),
        (
            "accessor",
            r#"Vael.permissions.on("env:read", () => ({ get allow() { throw new Error("getter boom"); } }));"#,
        ),
    ];
    for (name, policy) in cases {
        let result = run_with_policy(
            r#"
            import { get } from "vael:os/env";
            let code = null;
            try { get("VAEL_POLVM_FAIL"); } catch (e) { code = e.code; }
            if (code !== "VAEL_PERMISSION_DENIED") throw new Error("expected denial, got: " + code);
            "#,
            policy,
            &glob_flags(),
            &base,
        );
        assert!(
            result.is_ok(),
            "case {name}: guest script should handle the denial: {result:?}"
        );
    }
}

#[cfg(all(feature = "vael-env", feature = "node-compat"))]
#[test]
fn infinite_loop_policy_is_interrupted_and_fails_closed() {
    let dir = tempfile::tempdir().expect("temp dir");
    let base = canonical_temp_root(&dir);
    let started = Instant::now();
    run_with_policy(
        r#"
        import { get } from "vael:os/env";
        let code = null;
        try { get("VAEL_POLVM_FAIL"); } catch (e) { code = e.code; }
        if (code !== "VAEL_PERMISSION_DENIED") throw new Error("expected denial, got: " + code);
        "#,
        r#"Vael.permissions.on("env:read", () => { while (true) {} });"#,
        &glob_flags(),
        &base,
    )
    .expect("guest script succeeds");
    assert!(
        started.elapsed() < Duration::from_secs(10),
        "watchdog exceeded budget: {:?}",
        started.elapsed()
    );
}

#[cfg(all(feature = "vael-env", feature = "node-compat"))]
#[test]
fn static_deny_and_rust_hook_veto_win_over_js_allow() {
    let dir = tempfile::tempdir().expect("temp dir");
    let base = canonical_temp_root(&dir);
    // Static deny beats JS `true`.
    let mut flags = glob_flags();
    flags.push("--deny-env=read@key:VAEL_POLVM_STATIC".to_owned());
    run_with_policy(
        r#"
        import { get } from "vael:os/env";
        let code = null;
        try { get("VAEL_POLVM_STATIC"); } catch (e) { code = e.code; }
        if (code !== "VAEL_PERMISSION_DENIED") throw new Error("static deny lost: " + code);
        "#,
        r#"Vael.permissions.on("env:read", () => true);"#,
        &flags,
        &base,
    )
    .expect("guest script succeeds");

    // Rust hook veto beats JS `true`.
    set_keys();
    let mut policy = PermissionPolicy::deny_all();
    for flag in glob_flags() {
        let rule = parse_cli_permission_flag(&flag, &base).expect("valid flag");
        policy = policy.with_rule(rule).expect("rule within bounds");
    }
    let engine = PermissionEngine::builder(policy)
        .with_revocation(true)
        .with_hook(
            |event: &vaeljs_lite_core::permissions::PermissionEvent| match &event.detail {
                vaeljs_lite_core::permissions::PermissionDetail::Env { key, .. }
                    if key == "VAEL_POLVM_RUSTVETO" =>
                {
                    vaeljs_lite_core::permissions::PermissionDecision::Deny { reason: None }
                }
                _ => vaeljs_lite_core::permissions::PermissionDecision::Allow,
            },
        )
        .build();
    let mut runtime = Runtime::with_options(
        RuntimeOptions::new()
            .with_permissions(engine)
            .with_permission_policy_source(
                r#"Vael.permissions.on("env:read", () => true);"#.to_owned(),
            ),
    )
    .expect("runtime with policy");
    runtime
        .run_source(
            "permissions-policy-vm-rustveto.js",
            r#"
            import { get } from "vael:os/env";
            let code = null;
            try { get("VAEL_POLVM_RUSTVETO"); } catch (e) { code = e.code; }
            if (code !== "VAEL_PERMISSION_DENIED") throw new Error("rust veto lost: " + code);
            "#,
        )
        .expect("guest script succeeds");
}

#[cfg(all(feature = "vael-env", feature = "node-compat"))]
#[test]
fn invalid_policy_script_fails_runtime_construction_cleanly() {
    let dir = tempfile::tempdir().expect("temp dir");
    let base = canonical_temp_root(&dir);
    set_keys();
    for policy in ["Vael.permissions.on(", "throw new Error('init boom');"] {
        let engine = scoped_engine(&glob_flags(), &base);
        let result = Runtime::with_options(
            RuntimeOptions::new()
                .with_permissions(engine)
                .with_permission_policy_source(policy.to_owned()),
        );
        assert!(result.is_err(), "policy {policy:?} must fail construction");
    }
    // Infinite-loop init is interrupted by the init deadline.
    let started = Instant::now();
    let engine = scoped_engine(&glob_flags(), &base);
    let result = Runtime::with_options(
        RuntimeOptions::new()
            .with_permissions(engine)
            .with_permission_policy_source("while (true) {}".to_owned()),
    );
    assert!(result.is_err(), "infinite init must fail construction");
    assert!(
        started.elapsed() < Duration::from_secs(15),
        "init watchdog exceeded budget: {:?}",
        started.elapsed()
    );
}

#[cfg(all(feature = "vael-env", feature = "node-compat"))]
#[test]
fn child_worker_inherits_policy_vm_hook() {
    let dir = tempfile::tempdir().expect("temp dir");
    let base = canonical_temp_root(&dir);
    let mut flags = glob_flags();
    flags.push("--allow-run=worker@entry:eval".to_owned());
    run_with_policy(
        r#"
        import { Worker } from "node:worker_threads";
        import { get } from "vael:os/env";
        function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
        assert(get("VAEL_POLVM_WALLOW") === "wallowval", "parent allowed key");
        const workerCode = `
          import { parentPort } from "node:worker_threads";
          import { get } from "vael:os/env";
          function probe(key) {
            try { return ["OK", get(key)]; }
            catch (e) { return ["ERR", e.code]; }
          }
          parentPort.postMessage([probe("VAEL_POLVM_WALLOW"), probe("VAEL_POLVM_WDENY")]);
        `;
        const worker = new Worker(workerCode, { eval: true });
        const message = await new Promise((resolve, reject) => {
          const timer = setTimeout(() => reject(new Error("timeout waiting for worker")), 10000);
          worker.on("message", (m) => { clearTimeout(timer); resolve(m); });
        });
        assert(message[0][0] === "OK" && message[0][1] === "wallowval", "child allowed: " + JSON.stringify(message));
        assert(message[1][0] === "ERR" && message[1][1] === "VAEL_PERMISSION_DENIED", "child denied by policy: " + JSON.stringify(message));
        await worker.terminate();
        "#,
        r#"
        Vael.permissions.on("env:read", (info) => info.key !== "VAEL_POLVM_WDENY");
        "#,
        &flags,
        &base,
    )
    .expect("guest script succeeds");
}

#[cfg(all(feature = "vael-env", feature = "node-compat"))]
#[test]
fn async_true_registration_rejected_with_type_error() {
    let dir = tempfile::tempdir().expect("temp dir");
    let base = canonical_temp_root(&dir);
    run_with_policy(
        r#"
        import { get } from "vael:os/env";
        function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
        assert(get("VAEL_POLVM_ALLOW") === "allowval", "async:true must be rejected with TypeError and never registered");
        "#,
        r#"
        let rejectedTypeError = false;
        try {
          Vael.permissions.on("env:read", () => true, { async: true });
        } catch (e) {
          rejectedTypeError = e instanceof TypeError;
        }
        Vael.permissions.on("env:read", () => rejectedTypeError);
        "#,
        &glob_flags(),
        &base,
    )
    .expect("guest script succeeds");
}

#[cfg(all(feature = "vael-env", feature = "node-compat"))]
#[test]
fn policy_vm_query_and_revoke_bind_to_root_engine() {
    let dir = tempfile::tempdir().expect("temp dir");
    let base = canonical_temp_root(&dir);
    run_with_policy(
        r#"
        import { get } from "vael:os/env";
        function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
        assert(
          get("VAEL_POLVM_QKEY") === "qkeyval",
          "policy querySync must report the real static state (denied) and reject invalid descriptors"
        );
        let code = null;
        try { get("VAEL_POLVM_REVOKEBOOT"); } catch (e) { code = e.code; }
        assert(code === "VAEL_PERMISSION_DENIED", "policy revokeSync must revoke on the root engine: " + code);
        const status = Vael.permissions.querySync({
          domain: "env", verb: "read", target: "key:VAEL_POLVM_REVOKEBOOT",
        });
        assert(
          status.state === "denied" && status.revision !== "0",
          "root engine must reflect the policy-VM revocation and real revision"
        );
        "#,
        r#"
        let qState = null;
        let qInvalid = false;
        try { Vael.permissions.querySync({ domain: "bogus" }); } catch (e) {
          qInvalid = e instanceof TypeError;
        }
        qState = Vael.permissions.querySync({
          domain: "env", verb: "read", target: "key:OTHER_OUTSIDE",
        }).state;
        const rev = Vael.permissions.revokeSync({
          domain: "env", verb: "read", target: "key:VAEL_POLVM_REVOKEBOOT",
        });
        const revState = rev.state;
        const revRevision = rev.revision;
        Vael.permissions.on("env:read", (info) => {
          if (info.key === "VAEL_POLVM_QKEY") return qState === "denied" && qInvalid;
          if (info.key === "VAEL_POLVM_REVOKEBOOT") return revState === "denied" && revRevision !== "0";
          return true;
        });
        "#,
        &glob_flags(),
        &base,
    )
    .expect("guest script succeeds");
}

#[cfg(all(feature = "vael-env", feature = "node-compat"))]
#[test]
fn memory_exhaustion_policy_fails_closed_without_crashing_host() {
    let dir = tempfile::tempdir().expect("temp dir");
    let base = canonical_temp_root(&dir);
    let started = Instant::now();
    let result = run_with_policy(
        "1;",
        r#"const retained = []; while (true) { retained.push("x".repeat(4096)); }"#,
        &glob_flags(),
        &base,
    );
    assert!(
        result.is_err(),
        "memory-exhausting policy must fail runtime construction closed"
    );
    assert!(
        started.elapsed() < Duration::from_secs(15),
        "memory watchdog exceeded budget: {:?}",
        started.elapsed()
    );
    // The host survived: a subsequent well-behaved policy still works.
    run_with_policy(
        r#"
        import { get } from "vael:os/env";
        if (get("VAEL_POLVM_ALLOW") !== "allowval") throw new Error("post-OOM read failed");
        "#,
        r#"Vael.permissions.on("env:read", () => true);"#,
        &glob_flags(),
        &base,
    )
    .expect("host must remain usable after policy memory exhaustion");
}

#[cfg(all(feature = "vael-env", feature = "node-compat"))]
#[test]
fn prototype_tampering_cannot_bypass_false_veto() {
    let dir = tempfile::tempdir().expect("temp dir");
    let base = canonical_temp_root(&dir);
    // The policy script registers a `false` veto, then tampers with
    // `Array.prototype[Symbol.iterator]` (must not empty the dispatch
    // loop) and `Array.prototype[0]` (must not launder the veto into
    // `true` on the way back to Rust). The veto must still deny.
    run_with_policy(
        r#"
        import { get } from "vael:os/env";
        let code = null;
        try { get("VAEL_POLVM_FAIL"); } catch (e) { code = e.code; }
        if (code !== "VAEL_PERMISSION_DENIED") {
          throw new Error("prototype tampering bypassed the veto, got: " + code);
        }
        "#,
        r#"
        Vael.permissions.on("env:read", () => false, { mode: "authorize" });
        Array.prototype[Symbol.iterator] = function* () {};
        Object.defineProperty(Array.prototype, "0", {
          configurable: true,
          get() { return true; },
          set() {},
        });
        "#,
        &glob_flags(),
        &base,
    )
    .expect("guest script succeeds");
}

#[test]
fn dropping_runtime_drops_policy_vm_service_and_joins_owner_thread() {
    let dir = tempfile::tempdir().expect("temp dir");
    let base = canonical_temp_root(&dir);
    set_keys();
    let engine = std::sync::Arc::new(scoped_engine(&glob_flags(), &base));
    let weak_engine = std::sync::Arc::downgrade(&engine);
    {
        let mut runtime = Runtime::with_options(
            RuntimeOptions::new()
                .with_permissions_arc(std::sync::Arc::clone(&engine))
                .with_permission_policy_source(
                    r#"Vael.permissions.on("env:read", () => true);"#.to_owned(),
                ),
        )
        .expect("runtime with policy");
        runtime
            .run_source("teardown-cycle.js", "1;")
            .expect("guest script succeeds");
        assert!(
            weak_engine.upgrade().is_some(),
            "engine alive during runtime"
        );
    }
    // The runtime (and its engine clone) is gone. Dropping the test's last
    // strong engine reference must drop the engine — and with it the
    // policy service, whose `Drop` joins the owner thread — instead of
    // leaking in an engine -> service -> owner-thread -> engine cycle.
    drop(engine);
    let deadline = Instant::now() + Duration::from_secs(5);
    while weak_engine.upgrade().is_some() {
        assert!(
            Instant::now() < deadline,
            "engine/policy VM leaked after runtime drop (ownership cycle)"
        );
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn default_options_policy_source_attaches_without_explicit_engine() {
    // `RuntimeOptions::new().with_permission_policy_source(..)` must work
    // out of the box: the sealed default engine is replaced with an
    // unsealed one so the policy VM can attach.
    let mut runtime = Runtime::with_options(RuntimeOptions::new().with_permission_policy_source(
        r#"Vael.permissions.on("env:read", () => true);"#.to_owned(),
    ))
    .expect("default options with policy source must construct");
    runtime
        .run_source("default-policy.js", "1;")
        .expect("guest script succeeds");
}

#[test]
fn explicit_sealed_engine_with_policy_source_fails_construction() {
    let result = Runtime::with_options(
        RuntimeOptions::new()
            .with_permissions(PermissionEngine::allow_all())
            .with_permission_policy_source(
                r#"Vael.permissions.on("env:read", () => true);"#.to_owned(),
            ),
    );
    assert!(
        result.is_err(),
        "explicitly sealed engine + policy source must fail construction"
    );
}

#[test]
fn conflicting_policy_source_on_shared_engine_is_rejected() {
    let dir = tempfile::tempdir().expect("temp dir");
    let base = canonical_temp_root(&dir);
    set_keys();
    let engine = std::sync::Arc::new(scoped_engine(&glob_flags(), &base));
    let source = r#"Vael.permissions.on("env:read", () => true);"#.to_owned();
    {
        let mut runtime = Runtime::with_options(
            RuntimeOptions::new()
                .with_permissions_arc(std::sync::Arc::clone(&engine))
                .with_permission_policy_source(source.clone()),
        )
        .expect("first runtime with policy");
        runtime
            .run_source("conflict-first.js", "1;")
            .expect("guest script succeeds");
    }
    // Same source on the shared engine: idempotent reuse, no duplicate VM.
    {
        let mut runtime = Runtime::with_options(
            RuntimeOptions::new()
                .with_permissions_arc(std::sync::Arc::clone(&engine))
                .with_permission_policy_source(source),
        )
        .expect("same-source runtime must reuse the attached policy VM");
        runtime
            .run_source("conflict-same.js", "1;")
            .expect("guest script succeeds");
    }
    // A different source on the same engine must be rejected, not ignored.
    let result = Runtime::with_options(
        RuntimeOptions::new()
            .with_permissions_arc(std::sync::Arc::clone(&engine))
            .with_permission_policy_source(
                r#"Vael.permissions.on("env:read", () => false);"#.to_owned(),
            ),
    );
    assert!(
        result.is_err(),
        "conflicting policy source must fail construction"
    );
}

#[test]
fn concurrent_conflicting_activation_cannot_revoke_via_revoke_sync() {
    let dir = tempfile::tempdir().expect("temp dir");
    let base = canonical_temp_root(&dir);
    set_keys();
    let engine = std::sync::Arc::new(scoped_engine(&glob_flags(), &base));
    let first_source: std::sync::Arc<str> =
        std::sync::Arc::from(r#"Vael.permissions.on("env:read", () => true);"#);

    // Simulate the first activator in flight: it holds the activation lock
    // across check/spawn/execute/attach. A concurrent conflicting
    // activation must block on that lock — before spawning or executing
    // its source — so its top-level `revokeSync` can never mutate the
    // shared engine.
    let activation_guard = engine.lock_policy_vm_activation();
    let attacker_engine = std::sync::Arc::clone(&engine);
    let attacker = std::thread::spawn(move || {
        Runtime::with_options(
            RuntimeOptions::new()
                .with_permissions_arc(attacker_engine)
                .with_permission_policy_source(
                    r#"Vael.permissions.revokeSync({ domain: "env", verb: "read", target: "key:VAEL_POLVM_REVOKEBOOT" }); Vael.permissions.on("env:read", () => true);"#
                        .to_owned(),
                ),
        )
        .map(|mut runtime| runtime.run_source("concurrent-attacker.js", "1;"))
    });
    // Give the attacker ample time to reach activation; without
    // serialization it would execute its source and revoke here.
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(
        engine.revision(),
        0,
        "conflicting concurrent activation mutated the shared engine via revokeSync"
    );

    // The first activator completes under the guard, attaching its source.
    let hook: std::sync::Arc<dyn vaeljs_lite_core::permissions::PermissionHook> =
        std::sync::Arc::new(|_: &vaeljs_lite_core::permissions::PermissionEvent| {
            vaeljs_lite_core::permissions::PermissionDecision::Allow
        });
    let observer: std::sync::Arc<dyn vaeljs_lite_core::permissions::PermissionObserver> =
        std::sync::Arc::new(|_: &vaeljs_lite_core::permissions::PermissionAudit| {});
    let attached = engine
        .try_attach_trusted_hook_and_observer_once_with_guard(
            &activation_guard,
            hook,
            observer,
            std::sync::Arc::clone(&first_source),
            Vec::new(),
        )
        .expect("first activation attaches under the guard");
    assert!(attached);
    drop(activation_guard);

    // The waiter now observes the attached first source and is rejected
    // without its source ever having run.
    let attacker_result = attacker.join().expect("attacker thread panicked");
    assert!(
        attacker_result.is_err(),
        "conflicting concurrent activation must be rejected without executing its source"
    );
    assert_eq!(
        engine.revision(),
        0,
        "conflicting concurrent activation mutated the shared engine via revokeSync"
    );
    assert_eq!(
        engine.attached_policy_vm_source().as_deref(),
        Some(first_source.as_ref()),
        "the first source must remain the attached policy"
    );
}

#[test]
fn failed_init_revoke_sync_does_not_mutate_shared_engine() {
    let dir = tempfile::tempdir().expect("temp dir");
    let base = canonical_temp_root(&dir);
    set_keys();
    let engine = std::sync::Arc::new(scoped_engine(&glob_flags(), &base));
    // The init-time `revokeSync` must be staged only: initialization then
    // throws, so the staged revocation is discarded and the shared engine
    // is left 100% unmutated.
    let result = Runtime::with_options(
        RuntimeOptions::new()
            .with_permissions_arc(std::sync::Arc::clone(&engine))
            .with_permission_policy_source(
                r#"Vael.permissions.revokeSync({ domain: "env", verb: "read" }); throw new Error("init boom");"#
                    .to_owned(),
            ),
    );
    assert!(result.is_err(), "failed policy init must fail construction");
    assert_eq!(
        engine.revision(),
        0,
        "staged revokeSync from a failed init must not mutate the shared engine"
    );
    assert!(
        !engine.policy_vm_attached(),
        "failed init must not leave a policy VM attached"
    );
    // A subsequent valid policy activation on the same engine succeeds
    // cleanly (no leaked reservation, no staged revocation applied).
    let mut runtime = Runtime::with_options(
        RuntimeOptions::new()
            .with_permissions_arc(std::sync::Arc::clone(&engine))
            .with_permission_policy_source(
                r#"Vael.permissions.on("env:read", () => true);"#.to_owned(),
            ),
    )
    .expect("valid policy must activate cleanly after a failed init");
    runtime
        .run_source("failed-init-retry.js", "1;")
        .expect("guest script succeeds after retry activation");
    assert_eq!(
        engine.revision(),
        0,
        "valid retry activation must not apply the discarded staged revocation"
    );
    assert!(
        engine.policy_vm_attached(),
        "valid retry activation must attach its policy VM"
    );
}

#[test]
fn init_time_query_sync_reflects_staged_env_read_revocation() {
    let dir = tempfile::tempdir().expect("temp dir");
    let base = canonical_temp_root(&dir);
    set_keys();
    let engine = std::sync::Arc::new(scoped_engine(&glob_flags(), &base));
    // During init, `revokeSync("env:read")` stages `env:read` + `env:list`
    // and `revokeSync("fs:write")` stages a second revocation; a
    // `querySync` immediately afterwards (still during init) must already
    // see the staged ones as denied. The atomic commit bumps the revision
    // by exactly 1 for the whole batch, so EVERY init-time call -- both
    // revokeSync calls, the newly-denied queries, and the unaffected
    // `net:connect` query -- must report the same projected revision "1"
    // (never "2"). The policy script throws if not, which would fail
    // runtime construction.
    let mut runtime = Runtime::with_options(
        RuntimeOptions::new()
            .with_permissions_arc(std::sync::Arc::clone(&engine))
            .with_permission_policy_source(
                r#"
                const rev = Vael.permissions.revokeSync({ domain: "env", verb: "read" });
                const revFs = Vael.permissions.revokeSync({ domain: "fs", verb: "write" });
                const readStatus = Vael.permissions.querySync({ domain: "env", verb: "read" });
                const listStatus = Vael.permissions.querySync({ domain: "env", verb: "list" });
                const writeStatus = Vael.permissions.querySync({ domain: "fs", verb: "write" });
                const netStatus = Vael.permissions.querySync({ domain: "net", verb: "connect" });
                if (rev.state !== "denied") throw new Error("init revokeSync env:read expected denied got " + rev.state);
                if (revFs.state !== "denied") throw new Error("init revokeSync fs:write expected denied got " + revFs.state);
                if (readStatus.state !== "denied") throw new Error("init querySync env:read expected denied got " + readStatus.state);
                if (listStatus.state !== "denied") throw new Error("init querySync env:list expected denied got " + listStatus.state);
                if (writeStatus.state !== "denied") throw new Error("init querySync fs:write expected denied got " + writeStatus.state);
                for (const status of [rev, revFs, readStatus, listStatus, writeStatus, netStatus]) {
                  if (status.revision !== "1") {
                    throw new Error("init-time projected revision must be 1 for all calls, got " + status.revision + " for " + JSON.stringify(status.descriptor));
                  }
                }
                Vael.permissions.on("env:read", () => true);
                "#
                .to_owned(),
            ),
    )
    .expect("policy init must succeed when querySync reflects staged revocations");
    runtime
        .run_source("init-staged-query.js", "1;")
        .expect("guest script succeeds");
    // The staged revocations committed atomically with attachment: one
    // bump for the whole batch, never 2.
    assert!(engine.policy_vm_attached());
    assert_eq!(
        engine.revision(),
        1,
        "staged revocations commit with attach as a single revision bump"
    );
    for verb in [
        vaeljs_lite_core::permissions::Verb::Env(vaeljs_lite_core::permissions::EnvVerb::Read),
        vaeljs_lite_core::permissions::Verb::Env(vaeljs_lite_core::permissions::EnvVerb::List),
    ] {
        assert_eq!(
            engine
                .query(
                    vaeljs_lite_core::permissions::PermissionDomain::Env,
                    Some(verb),
                    None,
                    &base,
                )
                .expect("query succeeds"),
            vaeljs_lite_core::permissions::PermissionState::Denied,
        );
    }
}

#[test]
fn init_time_revoke_of_already_revoked_rule_does_not_project_revision_bump() {
    let dir = tempfile::tempdir().expect("temp dir");
    let base = canonical_temp_root(&dir);
    set_keys();
    let engine = std::sync::Arc::new(scoped_engine(&glob_flags(), &base));
    // Pre-revoke `env:read` on the engine itself: revision 0 -> 1.
    engine
        .revoke_scope(
            vaeljs_lite_core::permissions::PermissionDomain::Env,
            Some(vaeljs_lite_core::permissions::Verb::Env(
                vaeljs_lite_core::permissions::EnvVerb::Read,
            )),
            None,
            &base,
        )
        .expect("pre-revoke env:read succeeds");
    assert_eq!(
        engine.revision(),
        1,
        "pre-revoking env:read bumps revision to 1"
    );
    // During init the policy re-revokes the already-revoked `env:read`
    // and queries it back: both calls must report the unchanged
    // revision "1" (the staged batch yields no effective additions, so
    // the commit must not bump either). The throws below fail runtime
    // construction if either projected revision is wrong.
    let mut runtime = Runtime::with_options(
        RuntimeOptions::new()
            .with_permissions_arc(std::sync::Arc::clone(&engine))
            .with_permission_policy_source(
                r#"
                const rev = Vael.permissions.revokeSync({ domain: "env", verb: "read" });
                const queried = Vael.permissions.querySync({ domain: "env", verb: "read" });
                if (rev.state !== "denied") throw new Error("init revokeSync env:read expected denied got " + rev.state);
                if (queried.state !== "denied") throw new Error("init querySync env:read expected denied got " + queried.state);
                if (rev.revision !== "1") throw new Error("init revokeSync of already-revoked env:read must project revision 1, got " + rev.revision);
                if (queried.revision !== "1") throw new Error("init querySync of already-revoked env:read must project revision 1, got " + queried.revision);
                Vael.permissions.on("env:read", () => true);
                "#
                .to_owned(),
            ),
    )
    .expect("policy init must succeed when already-revoked revokeSync projects no bump");
    runtime
        .run_source("init-already-revoked-revoke.js", "1;")
        .expect("guest script succeeds");
    assert!(engine.policy_vm_attached());
    assert_eq!(
        engine.revision(),
        1,
        "re-staging already-revoked env:read must not bump the committed revision"
    );
}

#[test]
fn clean_teardown_without_hanging() {
    let dir = tempfile::tempdir().expect("temp dir");
    let base = canonical_temp_root(&dir);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let engine = scoped_engine(&["--allow-env=read@glob:VAEL_POLVM_*".to_owned()], &base);
        let result = Runtime::with_options(
            RuntimeOptions::new()
                .with_permissions(engine)
                .with_permission_policy_source(
                    r#"Vael.permissions.on("env:read", () => true);"#.to_owned(),
                ),
        )
        .and_then(|mut runtime| runtime.run_source("teardown.js", "1;"));
        // `runtime` (and its engine/policy service) drops here.
        let _ = tx.send(result.is_ok());
    });
    let ok = rx
        .recv_timeout(Duration::from_secs(15))
        .expect("policy runtime must tear down without hanging");
    assert!(ok);
}

#[test]
fn no_policy_source_keeps_default_fast_path_runtime_working() {
    let mut runtime = Runtime::new().expect("default runtime");
    runtime
        .run_source("default.js", "1;")
        .expect("default runtime script succeeds");
}
