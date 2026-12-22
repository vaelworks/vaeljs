//! End-to-end tests for the `vaeljs-lite` executable.

#[cfg(feature = "node-compat")]
mod node_atlas {
    const BIN: &str = env!("CARGO_BIN_EXE_vjs-lite");
    const PROG: &str = "vjs-lite";
    include!("../../tests/cli/node_atlas.rs");
}

#[cfg(all(feature = "vael-stdio", not(target_arch = "wasm32")))]
mod stdio {
    const BIN: &str = env!("CARGO_BIN_EXE_vjs-lite");
    const PROG: &str = "vjs-lite";
    include!("../../tests/cli/stdio.rs");
}

#[cfg(feature = "node-compat")]
mod script_argv {
    const BIN: &str = env!("CARGO_BIN_EXE_vjs-lite");
    include!("../../tests/cli/script_argv.rs");
}

mod task_args {
    const BIN: &str = env!("CARGO_BIN_EXE_vjs-lite");
    const PROG: &str = "vjs-lite";
    include!("../../tests/cli/task_args.rs");
}

mod repl {
    const BIN: &str = env!("CARGO_BIN_EXE_vjs-lite");
    const PROG: &str = "vjs-lite";
    const HAS_NATIVE_ADDONS: bool = false;
    include!("../../tests/cli/repl.rs");
}

#[cfg(unix)]
mod repl_pty_unix {
    const BIN: &str = env!("CARGO_BIN_EXE_vjs-lite");
    const PROG: &str = "vjs-lite";
    include!("../../tests/cli/repl_pty_unix.rs");
}

#[cfg(windows)]
mod repl_pty_windows {
    const BIN: &str = env!("CARGO_BIN_EXE_vjs-lite");
    const PROG: &str = "vjs-lite";
    include!("../../tests/cli/repl_pty_windows.rs");
}

use std::fs;
use std::process::Command;

fn write(dir: &tempfile::TempDir, name: &str, source: &str) {
    let path = dir.path().join(name);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create module directory");
    }
    fs::write(path, source).expect("write source");
}

fn run(args: &[&std::ffi::OsStr]) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_vjs-lite"));
    command.env_remove("VAELJS_ALLOW_REMOTE");
    command.env_remove("VAELJS_NODE_GLOBALS");
    command.env_remove("VAELJS_TEST_JOBS");
    command.env_remove("VAELJS_INTERNAL_TEST_WORKER");
    command.env_remove("VAELJS_INTERNAL_TEST_MANIFEST_SHA256");
    for name in [
        "VAELJS_ALLOW_ALL",
        "VAELJS_DENY_ALL",
        "VAELJS_ALLOW_FS",
        "VAELJS_ALLOW_ENV",
        "VAELJS_ALLOW_NET",
        "VAELJS_ALLOW_RUN",
        "VAELJS_ALLOW_FFI",
        "VAELJS_ALLOW_NATIVE",
        "VAELJS_ALLOW_SYS",
        "VAELJS_DENY_FS",
        "VAELJS_DENY_ENV",
        "VAELJS_DENY_NET",
        "VAELJS_DENY_RUN",
        "VAELJS_DENY_FFI",
        "VAELJS_DENY_NATIVE",
        "VAELJS_DENY_SYS",
        "VAELJS_PERMISSIONS",
        "VAELJS_POLICY",
        "VAEL_EXTRA_CA_CERTS",
        "NODE_EXTRA_CA_CERTS",
        "SSL_CERT_FILE",
        "SSL_CERT_DIR",
    ] {
        command.env_remove(name);
    }
    command.args(args).output().expect("run vaeljs-lite")
}

fn stdout(output: &std::process::Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("stdout is UTF-8")
}

fn stderr(output: &std::process::Output) -> String {
    String::from_utf8(output.stderr.clone()).expect("stderr is UTF-8")
}

#[test]
fn runs_a_module_and_prints_console_output() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(&dir, "hello.js", "console.log(\"hello from vaeljs\");\n");
    let file = dir.path().join("hello.js");

    let output = run(&[file.as_os_str()]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "hello from vaeljs\n");
    assert_eq!(stderr(&output), "");
}

#[test]
fn exposes_the_lite_engine_and_the_shared_builtin() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(
        &dir,
        "main.js",
        r#"
console.log(Vael.engine);
console.log(Vael.getBuiltInModulesList().filter((name) => name.startsWith("vael:")).length);
console.log(Object.isFrozen(Vael.getBuiltInModulesList()));
console.log(typeof Vael.getBuiltInModule("vael:age"));
console.log(typeof Vael.getBuiltInModule("age"));
console.log(typeof Vael.getBuiltInModule("vael:ansi"));
console.log(typeof Vael.getBuiltInModule("vael:archive"));
console.log(typeof Vael.getBuiltInModule("vael:chars"));
console.log(typeof Vael.getBuiltInModule("vael:console"));
console.log(typeof Vael.getBuiltInModule("vael:crypto"));
console.log(typeof Vael.getBuiltInModule("vael:dotenv"));
console.log(typeof Vael.getBuiltInModule("vael:os/env"));
console.log(typeof Vael.getBuiltInModule("vael:exec"));
console.log(typeof Vael.getBuiltInModule("vael:fetch"));
console.log(typeof Vael.getBuiltInModule("vael:fmt"));
console.log(typeof Vael.getBuiltInModule("vael:fmt/bytes"));
console.log(typeof Vael.getBuiltInModule("vael:fmt/duration"));
console.log(typeof Vael.getBuiltInModule("vael:fmt/inspect"));
console.log(typeof Vael.getBuiltInModule("vael:fmt/printf"));
console.log(typeof Vael.getBuiltInModule("vael:fmt/strip-ansi-code"));
console.log(typeof Vael.getBuiltInModule("vael:fs"));
console.log(typeof Vael.getBuiltInModule("vael:fs/acl"));
console.log(typeof Vael.getBuiltInModule("vael:html"));
console.log(typeof Vael.getBuiltInModule("vael:keepass"));
console.log(typeof Vael.getBuiltInModule("vael:os"));
console.log(typeof Vael.getBuiltInModule("vael:os/dirs"));
console.log(typeof Vael.getBuiltInModule("vael:os/proc"));
console.log(typeof Vael.getBuiltInModule("vael:os/release"));
console.log(typeof Vael.getBuiltInModule("vael:os/signals"));
console.log(typeof Vael.getBuiltInModule("vael:os/sysinfo"));
console.log(typeof Vael.getBuiltInModule("vael:os/user"));
console.log(typeof Vael.getBuiltInModule("vael:otel"));
console.log(typeof Vael.getBuiltInModule("vael:path"));
console.log(typeof Vael.getBuiltInModule("vael:slices"));
console.log(typeof Vael.getBuiltInModule("vael:ssh"));
console.log(typeof Vael.getBuiltInModule("vael:strings"));
console.log(typeof Vael.getBuiltInModule("vael:template"));
console.log(typeof Vael.getBuiltInModule("vael:uuid"));
console.log(typeof Vael.getBuiltInModule("vael:darwin/keychain"));
console.log(typeof Vael.getBuiltInModule("vael:darwin/launchd"));
console.log(typeof Vael.getBuiltInModule("vael:darwin/plist"));
console.log(typeof Vael.getBuiltInModule("vael:freebsd/jails"));
console.log(typeof Vael.getBuiltInModule("vael:freebsd/rc"));
console.log(typeof Vael.getBuiltInModule("vael:linux/keyring"));
console.log(typeof Vael.getBuiltInModule("vael:linux/libsecret"));
console.log(typeof Vael.getBuiltInModule("vael:linux/mounts"));
console.log(typeof Vael.getBuiltInModule("vael:linux/systemd"));
console.log(typeof Vael.getBuiltInModule("vael:os/keyring"));
console.log(typeof Vael.getBuiltInModule("vael:os/service"));
console.log(typeof Vael.getBuiltInModule("vael:unix/rlimit"));
console.log(typeof Vael.getBuiltInModule("vael:unix/signals"));
console.log(typeof Vael.getBuiltInModule("vael:unix/user"));
console.log(typeof Vael.getBuiltInModule("vael:win32/accounts"));
console.log(typeof Vael.getBuiltInModule("vael:win32/cred"));
console.log(typeof Vael.getBuiltInModule("vael:win32/env"));
console.log(typeof Vael.getBuiltInModule("vael:win32/pe"));
console.log(typeof Vael.getBuiltInModule("vael:win32/registry"));
console.log(typeof Vael.getBuiltInModule("vael:win32/scheduler"));
console.log(typeof Vael.getBuiltInModule("vael:win32/service"));
console.log(typeof Vael.getBuiltInModule("vael:win32/shortcut"));
console.log(typeof Vael.getBuiltInModule("vael:config"));
console.log(typeof Vael.getBuiltInModule("vael:config/dotenv"));
console.log(typeof Vael.getBuiltInModule("vael:config/env"));
console.log(typeof Vael.getBuiltInModule("vael:config/json"));
console.log(typeof Vael.getBuiltInModule("vael:config/jsonc"));
console.log(typeof Vael.getBuiltInModule("vael:config/keepass"));
console.log(typeof Vael.getBuiltInModule("vael:config/map"));
console.log(typeof Vael.getBuiltInModule("vael:config/toml"));
console.log(typeof Vael.getBuiltInModule("vael:config/yaml"));
console.log(typeof Vael.getBuiltInModule("vael:log"));
console.log(typeof Vael.getBuiltInModule("vael:log/file"));
console.log(typeof Vael.getBuiltInModule("vael:log/json"));
console.log(typeof Vael.getBuiltInModule("vael:metrics"));
console.log(typeof Vael.getBuiltInModule("vael:s3"));
console.log(typeof Vael.getBuiltInModule("vael:trace"));
"#,
    );
    let file = dir.path().join("main.js");

    let output = run(&[file.as_os_str()]);
    assert!(output.status.success(), "{}", stderr(&output));
    let stdio_count = usize::from(cfg!(all(
        feature = "vael-stdio",
        not(target_arch = "wasm32")
    )));
    let expected_count = 26
        + stdio_count
        + usize::from(cfg!(feature = "vael-ansi"))
        + usize::from(cfg!(feature = "vael-archive"))
        + usize::from(cfg!(feature = "vael-dotenv"))
        + usize::from(cfg!(feature = "vael-env"))
        + usize::from(cfg!(feature = "vael-exec"))
        + 14 * usize::from(cfg!(all(
            feature = "vael-exec",
            not(target_arch = "wasm32")
        )))
        + usize::from(cfg!(feature = "vael-fetch"))
        + 6 * usize::from(cfg!(feature = "vael-fmt"))
        + usize::from(cfg!(feature = "vael-html"))
        + usize::from(cfg!(feature = "vael-keepass"))
        + usize::from(cfg!(feature = "vael-template"))
        + if cfg!(feature = "vael-darwin") {
            3
        } else {
            usize::from(cfg!(feature = "vael-darwin-plist"))
        }
        + 2 * usize::from(cfg!(feature = "vael-freebsd"))
        + 4 * usize::from(cfg!(feature = "vael-linux"))
        + 2 * usize::from(cfg!(feature = "vael-os-facades"))
        + 3 * usize::from(cfg!(feature = "vael-unix"))
        + if cfg!(feature = "vael-win32") {
            8
        } else {
            usize::from(cfg!(feature = "vael-win32-pe"))
        }
        + 2 * usize::from(cfg!(feature = "vael-db"))
        + usize::from(cfg!(feature = "vael-config"))
        + 7 * usize::from(cfg!(feature = "vael-config"))
        + usize::from(cfg!(all(
            feature = "vael-config",
            feature = "config-keepass",
            not(target_arch = "wasm32")
        )))
        + usize::from(cfg!(feature = "vael-log"))
        + usize::from(cfg!(all(feature = "vael-log", not(target_arch = "wasm32"))))
        + usize::from(cfg!(feature = "vael-log"))
        + usize::from(cfg!(feature = "vael-metrics"))
        + usize::from(cfg!(all(feature = "vael-s3", not(target_arch = "wasm32"))))
        + usize::from(cfg!(feature = "vael-trace"))
        + usize::from(cfg!(all(
            feature = "vael-otel",
            not(target_arch = "wasm32")
        )));
    let expected_ansi = if cfg!(feature = "vael-ansi") {
        "object"
    } else {
        "undefined"
    };
    let expected_archive = if cfg!(feature = "vael-archive") {
        "object"
    } else {
        "undefined"
    };
    let expected_dotenv = if cfg!(feature = "vael-dotenv") {
        "object"
    } else {
        "undefined"
    };
    let expected_env = if cfg!(feature = "vael-env") {
        "object"
    } else {
        "undefined"
    };
    let expected_exec = if cfg!(feature = "vael-exec") {
        "object"
    } else {
        "undefined"
    };
    let expected_fetch = if cfg!(feature = "vael-fetch") {
        "object"
    } else {
        "undefined"
    };
    let expected_fmt = if cfg!(feature = "vael-fmt") {
        "object\nobject\nobject\nobject\nobject\nobject"
    } else {
        "undefined\nundefined\nundefined\nundefined\nundefined\nundefined"
    };
    let expected_html = if cfg!(feature = "vael-html") {
        "object"
    } else {
        "undefined"
    };
    let expected_keepass = if cfg!(feature = "vael-keepass") {
        "object"
    } else {
        "undefined"
    };
    let expected_template = if cfg!(feature = "vael-template") {
        "object"
    } else {
        "undefined"
    };
    let expected_darwin_host = if cfg!(feature = "vael-darwin") {
        "object"
    } else {
        "undefined"
    };
    let expected_darwin_plist = if cfg!(any(feature = "vael-darwin", feature = "vael-darwin-plist"))
    {
        "object"
    } else {
        "undefined"
    };
    let expected_freebsd = if cfg!(feature = "vael-freebsd") {
        "object"
    } else {
        "undefined"
    };
    let expected_linux = if cfg!(feature = "vael-linux") {
        "object"
    } else {
        "undefined"
    };
    let expected_os_facades = if cfg!(feature = "vael-os-facades") {
        "object"
    } else {
        "undefined"
    };
    let expected_unix = if cfg!(feature = "vael-unix") {
        "object"
    } else {
        "undefined"
    };
    let expected_win32_host = if cfg!(feature = "vael-win32") {
        "object"
    } else {
        "undefined"
    };
    let expected_win32_pe = if cfg!(any(feature = "vael-win32", feature = "vael-win32-pe")) {
        "object"
    } else {
        "undefined"
    };
    let expected_config = if cfg!(feature = "vael-config") {
        "object"
    } else {
        "undefined"
    };
    let expected_config_keepass = if cfg!(all(
        feature = "vael-config",
        feature = "config-keepass",
        not(target_arch = "wasm32")
    )) {
        "object"
    } else {
        "undefined"
    };
    let expected_log = if cfg!(feature = "vael-log") {
        "object"
    } else {
        "undefined"
    };
    let expected_log_file = if cfg!(all(feature = "vael-log", not(target_arch = "wasm32"))) {
        "object"
    } else {
        "undefined"
    };
    let expected_log_json = if cfg!(feature = "vael-log") {
        "object"
    } else {
        "undefined"
    };
    let expected_metrics = if cfg!(feature = "vael-metrics") {
        "object"
    } else {
        "undefined"
    };
    let expected_s3 = if cfg!(all(feature = "vael-s3", not(target_arch = "wasm32"))) {
        "object"
    } else {
        "undefined"
    };
    let expected_trace = if cfg!(feature = "vael-trace") {
        "object"
    } else {
        "undefined"
    };
    let expected_otel = if cfg!(all(feature = "vael-otel", not(target_arch = "wasm32"))) {
        "object"
    } else {
        "undefined"
    };
    let expected = format!(
        "vael-lite\n{expected_count}\ntrue\nundefined\nundefined\n{expected_ansi}\n{expected_archive}\nobject\nobject\nobject\n{expected_dotenv}\n{expected_env}\n{expected_exec}\n{expected_fetch}\n{expected_fmt}\nobject\nobject\n{expected_html}\n{expected_keepass}\nobject\nobject\nobject\nobject\nobject\nobject\nobject\n{expected_otel}\nobject\nobject\nobject\nobject\n{expected_template}\nobject\n{expected_darwin_host}\n{expected_darwin_host}\n{expected_darwin_plist}\n{expected_freebsd}\n{expected_freebsd}\n{expected_linux}\n{expected_linux}\n{expected_linux}\n{expected_linux}\n{expected_os_facades}\n{expected_os_facades}\n{expected_unix}\n{expected_unix}\n{expected_unix}\n{expected_win32_host}\n{expected_win32_host}\n{expected_win32_host}\n{expected_win32_pe}\n{expected_win32_host}\n{expected_win32_host}\n{expected_win32_host}\n{expected_win32_host}\n{expected_config}\n{expected_config}\n{expected_config}\n{expected_config}\n{expected_config}\n{expected_config_keepass}\n{expected_config}\n{expected_config}\n{expected_config}\n{expected_log}\n{expected_log_file}\n{expected_log_json}\n{expected_metrics}\n{expected_s3}\n{expected_trace}\n"
    );
    assert_eq!(stdout(&output), expected);
    assert_eq!(stderr(&output), "");
}

#[test]
fn runs_relative_imports_from_the_entry_directory() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(
        &dir,
        "greet.js",
        "export function greet(name) {\n    return `hello, ${name}`;\n}\n",
    );
    write(
        &dir,
        "main.js",
        "import { greet } from \"./greet.js\";\n\nconsole.log(greet(\"world\"));\n",
    );
    let file = dir.path().join("main.js");

    let output = run(&["--allow-all".as_ref(), file.as_os_str()]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "hello, world\n");
}

#[test]
fn drains_a_promise_chain_queued_by_the_entry() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(
        &dir,
        "main.js",
        "Promise.resolve().then(() => console.log(\"then ran\"));\n",
    );
    let file = dir.path().join("main.js");

    let output = run(&[file.as_os_str()]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "then ran\n");
}

#[test]
fn drains_an_unawaited_dynamic_import() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(&dir, "child.js", "console.log(\"dynamic ran\");\n");
    write(&dir, "main.js", "import(\"./child.js\");\n");
    let file = dir.path().join("main.js");

    let output = run(&["--allow-all".as_ref(), file.as_os_str()]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "dynamic ran\n");
}

#[test]
fn an_unhandled_rejection_exits_one_with_its_cause() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(
        &dir,
        "main.js",
        "Promise.reject(new Error('rejected without a handler'));\n",
    );
    let file = dir.path().join("main.js");

    let output = run(&[file.as_os_str()]);
    assert_eq!(output.status.code(), Some(1));
    let error = stderr(&output);
    assert!(error.contains("unhandled promise rejection"), "{error}");
    assert!(error.contains("rejected without a handler"), "{error}");
}

#[test]
fn entry_error_diagnostics_do_not_run_getters() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(
        &dir,
        "main.js",
        r#"
const error = new Error("original");
Object.defineProperty(error, "message", {
    get() {
        console.log("GETTER RAN");
        throw new Error("getter threw");
    },
});
throw error;
"#,
    );
    let file = dir.path().join("main.js");

    let output = run(&[file.as_os_str()]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout(&output), "");
    let error = stderr(&output);
    assert!(
        error.contains("<rejected Error with no readable message>"),
        "{error}"
    );
    assert!(!error.contains("GETTER RAN"), "{error}");
}

#[test]
fn unhandled_proxy_rejection_exits_one_without_traps() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(
        &dir,
        "main.js",
        r#"
const reason = new Proxy({}, {
    get() {
        console.log("TRAP RAN");
        throw new Error("get trap");
    },
    getOwnPropertyDescriptor() {
        console.log("TRAP RAN");
        throw new Error("descriptor trap");
    },
});
Promise.reject(reason);
"#,
    );
    let file = dir.path().join("main.js");

    let output = run(&[file.as_os_str()]);
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(stdout(&output), "");
    let error = stderr(&output);
    assert!(error.contains("<rejected Proxy>"), "{error}");
    assert!(!error.contains("TRAP RAN"), "{error}");
}

#[test]
fn a_rejection_handled_later_exits_zero() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(
        &dir,
        "main.js",
        "const rejected = Promise.reject(new Error('handled'));\nPromise.resolve().then(() => rejected.catch(() => {}));\n",
    );
    let file = dir.path().join("main.js");

    let output = run(&[file.as_os_str()]);
    assert!(output.status.success(), "{}", stderr(&output));
    assert_eq!(stdout(&output), "");
    assert_eq!(stderr(&output), "");
}

#[test]
fn a_failing_module_exits_one() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(&dir, "main.js", "throw new Error('boom');\n");
    let file = dir.path().join("main.js");

    let output = run(&[file.as_os_str()]);
    assert_eq!(output.status.code(), Some(1));
    let error = stderr(&output);
    assert!(error.starts_with("vjs-lite: cannot evaluate"), "{error}");
    assert!(error.contains("boom"), "{error}");
}

#[test]
fn a_missing_entry_is_a_startup_failure() {
    let dir = tempfile::tempdir().expect("temp dir");
    let file = dir.path().join("missing.js");

    let output = run(&[file.as_os_str()]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("cannot read"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn an_unsupported_extension_is_a_startup_failure_with_the_shared_reason() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(&dir, "old.cjs", "module.exports = 1;\n");
    let file = dir.path().join("old.cjs");

    let output = run(&[file.as_os_str()]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains(".cjs extension is not supported"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn no_arguments_is_a_startup_failure() {
    let output = run(&[]);
    assert_eq!(output.status.code(), Some(2));
    assert!(
        stderr(&output).contains("no input file"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn help_and_version_succeed() {
    let help = run(&[std::ffi::OsStr::new("--help")]);
    assert!(help.status.success());
    let text = stdout(&help);
    assert!(text.contains("Usage:"), "{text}");
    for flag in [
        "--only-explicit",
        "--allow-fs/--deny-fs",
        "--allow-env/--deny-env",
        "--allow-net/--deny-net",
        "--allow-run/--deny-run",
        "--allow-ffi/--deny-ffi",
        "--deny-native",
        "--allow-sys/--deny-sys",
        "--allow-all/--deny-all",
        "--policy=<file>",
    ] {
        assert!(text.contains(flag), "missing {flag}: {text}");
    }

    let version = run(&[std::ffi::OsStr::new("--version")]);
    assert!(version.status.success());
    assert!(
        stdout(&version).starts_with("vjs-lite "),
        "{}",
        stdout(&version)
    );
}

#[test]
fn test_help_prints_filter_and_jobs() {
    let help = run(&["test".as_ref(), "--help".as_ref()]);
    assert!(help.status.success(), "{}", stderr(&help));
    let text = stdout(&help);
    assert!(text.contains("--filter"), "{text}");
    assert!(text.contains("--jobs"), "{text}");
    assert!(text.contains("<file-or-glob>..."), "{text}");
    assert!(text.contains("VAELJS_TEST_JOBS"), "{text}");
    assert!(text.contains("--allow-all"), "{text}");
}

#[test]
fn test_subcommand_runs_globs_deduplicates_and_reports_summary() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(
        &dir,
        "a.test.js",
        r#"
import test from "vael:test";
import assert from "vael:assert";
test("sync pass", () => assert.equals({ ok: true }, { ok: true }));
"#,
    );
    write(
        &dir,
        "b.test.js",
        r#"
import test from "vael:test";
import assert from "vael:assert";
test("async pass", async () => {
    const val = await Promise.resolve(42);
    assert.strictEquals(val, 42);
});
"#,
    );
    let glob_arg = format!("{}/*.test.js", dir.path().display());
    let a_file = dir.path().join("a.test.js");

    let output = run(&[
        std::ffi::OsStr::new("test"),
        std::ffi::OsStr::new(&glob_arg),
        a_file.as_os_str(),
    ]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let out = stdout(&output);
    assert!(out.contains("ok 1 - sync pass"), "{out}");
    assert!(out.contains("ok 1 - async pass"), "{out}");
    assert!(
        out.contains("# 2 selected file(s): 2 test(s): 2 passed, 0 failed, 0 pending, 0 unhandled, 0 unsettled; 0 file(s) failed"),
        "{out}"
    );
}

#[test]
fn test_command_runs_tests_registered_after_top_level_await() {
    let dir = tempfile::tempdir().unwrap();
    write(
        &dir,
        "tla.test.js",
        r#"
import test from "vael:test";
import { sleep } from "vael:concurrency";
const value = await Promise.resolve(42);
test("after a microtask", () => { if (value !== 42) throw Error("bad value"); });
await sleep(10);
test("after a timer", async () => { await sleep(10); });
"#,
    );
    let entry = dir.path().join("tla.test.js");
    let output = run(&[std::ffi::OsStr::new("test"), entry.as_os_str()]);
    assert!(output.status.success(), "{}", stderr(&output));
    let out = stdout(&output);
    assert!(out.contains("ok 1 - after a microtask"), "{out}");
    assert!(out.contains("ok 2 - after a timer"), "{out}");
    assert!(out.contains("2 test(s): 2 passed"), "{out}");
}

#[test]
fn test_command_reports_rejected_top_level_await_as_file_failure() {
    let dir = tempfile::tempdir().unwrap();
    write(
        &dir,
        "rejected.test.js",
        r#"
import test from "vael:test";
test("must not run", () => { throw Error("test body was reached"); });
await Promise.reject(new Error("TLA rejected"));
"#,
    );
    let entry = dir.path().join("rejected.test.js");
    let output = run(&[std::ffi::OsStr::new("test"), entry.as_os_str()]);
    assert_eq!(output.status.code(), Some(1));
    let out = stdout(&output);
    let err = stderr(&output);
    assert!(
        format!("{out}\n{err}").contains("TLA rejected"),
        "{out}\n{err}"
    );
    assert!(out.contains("1 file(s) failed"), "{out}");
    assert!(!out.contains("must not run"), "{out}");
}

#[test]
fn test_subcommand_continues_after_failure_and_isolates_files() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(
        &dir,
        "a-fail.test.js",
        r#"
import test from "vael:test";
globalThis.leaked = true;
test("fails", () => { throw new Error("boom"); });
"#,
    );
    write(
        &dir,
        "b-pass.test.js",
        r#"
import test from "vael:test";
test("isolated", () => {
    if (globalThis.leaked !== undefined) throw new Error("leaked");
});
"#,
    );
    let glob_arg = format!("{}/*.test.js", dir.path().display());

    let output = run(&[
        std::ffi::OsStr::new("test"),
        std::ffi::OsStr::new(&glob_arg),
    ]);
    assert_eq!(output.status.code(), Some(1), "stderr: {}", stderr(&output));
    let out = stdout(&output);
    assert!(out.contains("not ok 1 - fails"), "{out}");
    assert!(out.contains("ok 1 - isolated"), "{out}");
    assert!(
        out.contains("# 2 selected file(s): 2 test(s): 1 passed, 1 failed"),
        "{out}"
    );
}

#[test]
fn test_subcommand_fails_empty_files_and_unmatched_globs() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(&dir, "empty.test.js", "console.log('no tests');\n");
    let empty_file = dir.path().join("empty.test.js");

    let empty = run(&[std::ffi::OsStr::new("test"), empty_file.as_os_str()]);
    assert_eq!(empty.status.code(), Some(1), "stderr: {}", stderr(&empty));
    assert!(
        stderr(&empty).contains("no tests registered"),
        "{}",
        stderr(&empty)
    );

    let missing_glob = format!("{}/missing*.test.js", dir.path().display());
    let unmatched = run(&[
        std::ffi::OsStr::new("test"),
        std::ffi::OsStr::new(&missing_glob),
    ]);
    assert_eq!(unmatched.status.code(), Some(2));
    assert!(
        stderr(&unmatched).contains("matched no files"),
        "{}",
        stderr(&unmatched)
    );

    let no_args = run(&[std::ffi::OsStr::new("test")]);
    assert_eq!(no_args.status.code(), Some(2));
    assert!(
        stderr(&no_args).contains("no test files or globs given"),
        "{}",
        stderr(&no_args)
    );
}

#[test]
fn test_subcommand_runs_multiple_files_in_parallel_without_interleaved_output() {
    let dir = tempfile::tempdir().expect("temp dir");
    for index in 0..4 {
        write(
            &dir,
            &format!("p{index}.test.js"),
            &format!(
                r#"
import test from "vael:test";
import {{ sleep }} from "vael:concurrency";
test("parallel file {index} first", async () => {{
    await sleep(350);
    console.log("MARKER_{index}_A");
}});
test("parallel file {index} second", () => {{
    console.log("MARKER_{index}_B");
}});
"#
            ),
        );
    }
    let glob_arg = format!("{}/*.test.js", dir.path().display());

    let start = std::time::Instant::now();
    let output = run(&[
        std::ffi::OsStr::new("test"),
        std::ffi::OsStr::new("--jobs=4"),
        std::ffi::OsStr::new(&glob_arg),
    ]);
    let elapsed = start.elapsed();

    assert_eq!(output.status.code(), Some(0), "stderr: {}", stderr(&output));
    let printed = stdout(&output);
    assert!(
        printed.contains("# 4 selected file(s): 8 test(s): 8 passed, 0 failed, 0 pending, 0 unhandled, 0 unsettled; 0 file(s) failed"),
        "{printed}"
    );
    assert!(
        elapsed < std::time::Duration::from_millis(1200),
        "expected parallel execution under 1200ms, took {elapsed:?}"
    );

    let file_blocks: Vec<&str> = printed.split("test ").skip(1).collect();
    assert_eq!(file_blocks.len(), 4, "{printed}");
    for index in 0..4 {
        let needle = format!("p{index}.test.js:");
        let block = file_blocks
            .iter()
            .find(|block| block.starts_with(&needle) || block.contains(&needle))
            .unwrap_or_else(|| panic!("missing block for {needle}: {printed}"));
        assert!(block.contains(&format!("MARKER_{index}_A")), "{block}");
        assert!(block.contains(&format!("MARKER_{index}_B")), "{block}");
        assert!(
            block.contains(&format!("ok 1 - parallel file {index} first")),
            "{block}"
        );
        assert!(
            block.contains(&format!("ok 2 - parallel file {index} second")),
            "{block}"
        );
        for other in 0..4 {
            if other != index {
                assert!(
                    !block.contains(&format!("MARKER_{other}_")),
                    "interleaved output in block {index}: {block}"
                );
            }
        }
    }
}

#[test]
fn test_subcommand_jobs_one_and_env_var_fallback() {
    let dir = tempfile::tempdir().expect("temp dir");
    for index in 0..2 {
        write(
            &dir,
            &format!("s{index}.test.js"),
            &format!(
                r#"
import test from "vael:test";
test("serial {index}", () => {{}});
"#
            ),
        );
    }
    let glob_arg = format!("{}/*.test.js", dir.path().display());

    // CLI `--jobs 1` overrides valid `VAELJS_TEST_JOBS`.
    let serial = Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
        .env("VAELJS_TEST_JOBS", "4")
        .args(["test", "--jobs", "1", &glob_arg])
        .output()
        .expect("run vjs-lite");
    assert_eq!(serial.status.code(), Some(0), "stderr: {}", stderr(&serial));
    assert!(
        stdout(&serial)
            .contains("# 2 selected file(s): 2 test(s): 2 passed, 0 failed, 0 pending, 0 unhandled, 0 unsettled; 0 file(s) failed"),
        "{}",
        stdout(&serial)
    );

    // Invalid `VAELJS_TEST_JOBS` is rejected even with `--jobs 1` and never echoes its raw value.
    let secret = "secret-lite-jobs-token";
    let masked = Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
        .env("VAELJS_TEST_JOBS", secret)
        .args(["test", "--jobs", "1", &glob_arg])
        .output()
        .expect("run vjs-lite");
    assert_eq!(masked.status.code(), Some(2));
    assert!(stderr(&masked).contains("VAELJS_TEST_JOBS"));
    assert!(!stderr(&masked).contains(secret));
    assert!(!stdout(&masked).contains(secret));

    // `VAELJS_TEST_JOBS=2` runs in parallel when `--jobs` is omitted.
    let from_env = Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
        .env("VAELJS_TEST_JOBS", "2")
        .args(["test", &glob_arg])
        .output()
        .expect("run vjs-lite");
    assert_eq!(
        from_env.status.code(),
        Some(0),
        "stderr: {}",
        stderr(&from_env)
    );
    assert!(
        stdout(&from_env)
            .contains("# 2 selected file(s): 2 test(s): 2 passed, 0 failed, 0 pending, 0 unhandled, 0 unsettled; 0 file(s) failed"),
        "{}",
        stdout(&from_env)
    );
}

#[test]
fn test_subcommand_parallel_failure_propagation_and_invalid_jobs() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(
        &dir,
        "a-pass.test.js",
        "import test from 'vael:test'; test('pass one', () => {});\n",
    );
    write(
        &dir,
        "b-fail.test.js",
        "import test from 'vael:test'; test('fail one', () => { throw new Error('boom'); }); test('pass after fail', () => {});\n",
    );
    write(
        &dir,
        "c-pass.test.js",
        "import test from 'vael:test'; test('pass two', () => {});\n",
    );
    let glob_arg = format!("{}/*.test.js", dir.path().display());

    let output = run(&[
        std::ffi::OsStr::new("test"),
        std::ffi::OsStr::new("-j"),
        std::ffi::OsStr::new("3"),
        std::ffi::OsStr::new(&glob_arg),
    ]);
    assert_eq!(output.status.code(), Some(1), "stderr: {}", stderr(&output));
    let printed = stdout(&output);
    assert!(printed.contains("ok 1 - pass one"), "{printed}");
    assert!(printed.contains("not ok 1 - fail one"), "{printed}");
    assert!(printed.contains("ok 2 - pass after fail"), "{printed}");
    assert!(printed.contains("ok 1 - pass two"), "{printed}");
    assert!(
        printed.contains("# 3 selected file(s): 4 test(s): 3 passed, 1 failed, 0 pending, 0 unhandled, 0 unsettled; 1 file(s) failed"),
        "{printed}"
    );

    let single = dir.path().join("a-pass.test.js");
    for invalid_args in [
        ["test", "--jobs", "0", single.to_str().unwrap()].as_slice(),
        ["test", "-j", "0", single.to_str().unwrap()].as_slice(),
        ["test", "--jobs=0", single.to_str().unwrap()].as_slice(),
        ["test", "--jobs", "abc", single.to_str().unwrap()].as_slice(),
        ["test", "--jobs=", single.to_str().unwrap()].as_slice(),
        ["test", "-j", "2", "--jobs", "3", single.to_str().unwrap()].as_slice(),
        ["test", "--jobs=2", "-j", "1", single.to_str().unwrap()].as_slice(),
        [
            "test",
            "--internal-test-worker=abc",
            single.to_str().unwrap(),
        ]
        .as_slice(),
    ] {
        let os_args: Vec<&std::ffi::OsStr> =
            invalid_args.iter().map(std::ffi::OsStr::new).collect();
        let bad = run(&os_args);
        assert_eq!(bad.status.code(), Some(2), "{invalid_args:?}");
    }

    let secret = "secret-lite-bad-env";
    let bad_env = Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
        .env("VAELJS_TEST_JOBS", secret)
        .args(["test", single.to_str().unwrap()])
        .output()
        .expect("run vjs-lite");
    assert_eq!(bad_env.status.code(), Some(2));
    assert!(
        stderr(&bad_env).contains("VAELJS_TEST_JOBS"),
        "{}",
        stderr(&bad_env)
    );
    assert!(!stderr(&bad_env).contains(secret));
    assert!(!stdout(&bad_env).contains(secret));
}

#[cfg(feature = "vael-env")]
#[test]
fn test_subcommand_parallel_forwards_permissions_and_filter() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(
        &dir,
        "vael.jsonc",
        r#"{
  "name": "@test/parallel-perm",
  "permissions": {
    "deny": [{ "domain": "env", "verbs": ["read"], "target": "key:LITE_PARALLEL_ENV" }]
  }
}
"#,
    );
    for index in 0..2 {
        write(
            &dir,
            &format!("perm{index}.test.js"),
            r#"
import test from "vael:test";
import { get } from "vael:os/env";
test("keep me", () => {
    if (get("VAELJS_INTERNAL_TEST_WORKER") !== undefined) {
        throw new Error("internal worker marker token leaked to guest env");
    }
    if (get("VAELJS_INTERNAL_TEST_MANIFEST_SHA256") !== undefined) {
        throw new Error("internal manifest digest leaked to guest env");
    }
    if (get("LITE_PARALLEL_ENV") !== "ok") {
        throw new Error("missing env value");
    }
});
test("skip me", () => {
    throw new Error("should have been filtered out");
});
"#,
        );
    }
    let glob_arg = format!("{}/*.test.js", dir.path().display());

    // Without `--no-config`, the manifest deny rule vetoes `--allow-env` in every worker.
    let vetoed_by_manifest = run(&[
        std::ffi::OsStr::new("LITE_PARALLEL_ENV=ok"),
        std::ffi::OsStr::new("test"),
        std::ffi::OsStr::new("-j"),
        std::ffi::OsStr::new("2"),
        std::ffi::OsStr::new("--filter=keep"),
        std::ffi::OsStr::new("--allow-env=read@key:LITE_PARALLEL_ENV"),
        std::ffi::OsStr::new("--allow-env=read@key:VAELJS_INTERNAL_TEST_WORKER"),
        std::ffi::OsStr::new("--allow-env=read@key:VAELJS_INTERNAL_TEST_MANIFEST_SHA256"),
        std::ffi::OsStr::new(&glob_arg),
    ]);
    assert_eq!(
        vetoed_by_manifest.status.code(),
        Some(1),
        "stderr: {}",
        stderr(&vetoed_by_manifest)
    );
    assert!(
        stdout(&vetoed_by_manifest).contains("2 failed"),
        "{}",
        stdout(&vetoed_by_manifest)
    );

    // Default-deny permissions must reject env reads in parallel workers too.
    let denied = Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
        .env("LITE_PARALLEL_ENV", "ok")
        .args([
            "test",
            "-j",
            "2",
            "--filter",
            "keep",
            "--no-config",
            &glob_arg,
        ])
        .output()
        .expect("run vjs-lite");
    assert_eq!(denied.status.code(), Some(1), "stderr: {}", stderr(&denied));
    assert!(stdout(&denied).contains("2 failed"), "{}", stdout(&denied));

    // Explicit `--allow-env`, `--filter`, and `--no-config` are forwarded to parallel workers.
    let allowed = run(&[
        std::ffi::OsStr::new("LITE_PARALLEL_ENV=ok"),
        std::ffi::OsStr::new("test"),
        std::ffi::OsStr::new("-j"),
        std::ffi::OsStr::new("2"),
        std::ffi::OsStr::new("--no-config"),
        std::ffi::OsStr::new("--filter=keep"),
        std::ffi::OsStr::new("--allow-env=read@key:LITE_PARALLEL_ENV"),
        std::ffi::OsStr::new("--allow-env=read@key:VAELJS_INTERNAL_TEST_WORKER"),
        std::ffi::OsStr::new("--allow-env=read@key:VAELJS_INTERNAL_TEST_MANIFEST_SHA256"),
        std::ffi::OsStr::new(&glob_arg),
    ]);
    assert_eq!(
        allowed.status.code(),
        Some(0),
        "stderr: {}",
        stderr(&allowed)
    );
    assert!(
        stdout(&allowed).contains("# 2 selected file(s): 4 test(s): 2 passed, 0 failed, 0 pending, 2 skipped, 0 unhandled, 0 unsettled; 0 file(s) failed"),
        "{}",
        stdout(&allowed)
    );
}

#[test]
fn test_subcommand_parallel_validates_policy_upfront_and_supports_leading_dash_files() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(
        &dir,
        "-dash.test.js",
        "import test from 'vael:test'; test('dash file', () => {});\n",
    );
    write(
        &dir,
        "normal.test.js",
        "import test from 'vael:test'; test('normal file', () => {});\n",
    );
    write(&dir, "bad-policy.js", "this is not valid js {{{");
    let missing_policy = dir.path().join("missing-policy.js");
    let bad_policy = dir.path().join("bad-policy.js");

    let missing_out = Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
        .current_dir(dir.path())
        .args([
            "test",
            "-j",
            "2",
            &format!("--policy={}", missing_policy.display()),
            "--",
            "-dash.test.js",
            "normal.test.js",
        ])
        .output()
        .expect("run vjs-lite");
    assert_eq!(missing_out.status.code(), Some(2));
    assert!(!stdout(&missing_out).contains("selected file(s)"));
    assert_eq!(
        stderr(&missing_out)
            .matches("cannot read policy file")
            .count(),
        1,
        "{}",
        stderr(&missing_out)
    );

    let bad_out = Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
        .current_dir(dir.path())
        .args([
            "test",
            "-j",
            "2",
            &format!("--policy={}", bad_policy.display()),
            "--",
            "-dash.test.js",
            "normal.test.js",
        ])
        .output()
        .expect("run vjs-lite");
    assert_eq!(bad_out.status.code(), Some(2));
    assert!(!stdout(&bad_out).contains("selected file(s)"));

    let dash_out = Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
        .current_dir(dir.path())
        .args(["test", "-j", "2", "--", "-dash.test.js", "normal.test.js"])
        .output()
        .expect("run vjs-lite");
    assert_eq!(
        dash_out.status.code(),
        Some(0),
        "stderr: {}",
        stderr(&dash_out)
    );
    assert!(
        stdout(&dash_out).contains("# 2 selected file(s): 2 test(s): 2 passed, 0 failed, 0 pending, 0 unhandled, 0 unsettled; 0 file(s) failed"),
        "{}",
        stdout(&dash_out)
    );
}

#[test]
fn resolves_local_imports_prefix_imports_and_workspace_packages() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(
        &dir,
        "vael.jsonc",
        r#"{
            "name": "@lite/ws",
            "workspaces": ["packages/*"],
            "imports": {
                "root-greet": "./shared/greet.js",
                "utils/": "./shared/utils/"
            }
        }"#,
    );
    write(
        &dir,
        "shared/greet.js",
        "export const greet = (name) => `hi ${name}`;\n",
    );
    write(
        &dir,
        "shared/utils/num.mjs",
        "export const double = (n) => n * 2;\n",
    );
    write(
        &dir,
        "packages/a/vael.jsonc",
        r#"{
            "name": "@lite/a",
            "exports": "./mod.js",
            "imports": { "local-a": "./local.js" }
        }"#,
    );
    write(&dir, "packages/a/local.js", "export const tag = 'A';\n");
    write(
        &dir,
        "packages/b/vael.jsonc",
        r#"{
            "name": "@lite/b",
            "exports": {
                ".": "./index.js",
                "./sub": "./sub.js"
            }
        }"#,
    );
    write(&dir, "packages/b/index.js", "export const b = 'B';\n");
    write(&dir, "packages/b/sub.js", "export const sub = 'SUB';\n");
    write(&dir, "packages/b/secret.js", "export const secret = 1;\n");

    let entry = dir.path().join("packages/a/mod.js");
    write(
        &dir,
        "packages/a/mod.js",
        r#"
import { greet } from "root-greet";
import { double } from "utils/num.mjs";
import { tag } from "local-a";
import { b } from "@lite/b";
import { sub } from "@lite/b/sub";
console.log(`${greet("lite")}:${double(5)}:${tag}:${b}:${sub}`);
"#,
    );

    let output = run(&["--allow-all".as_ref(), entry.as_os_str()]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), "hi lite:10:A:B:SUB\n");

    // Unexported subpath must fail with exit code 1.
    let bad = dir.path().join("packages/a/bad.js");
    write(
        &dir,
        "packages/a/bad.js",
        "import { secret } from '@lite/b/secret'; console.log(secret);\n",
    );
    let bad_out = run(&["--allow-all".as_ref(), bad.as_os_str()]);
    assert_eq!(bad_out.status.code(), Some(1));
    assert!(
        stderr(&bad_out).contains("not exported"),
        "{}",
        stderr(&bad_out)
    );
}

#[test]
fn rejects_remote_import_map_targets_clearly() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(
        &dir,
        "vael.jsonc",
        r#"{
            "name": "@lite/remote",
            "imports": {
                "remote": "https://example.test/mod.js",
                "jsr-lib": "jsr:@scope/pkg@1.0.0"
            }
        }"#,
    );
    let file1 = dir.path().join("r1.js");
    write(&dir, "r1.js", "import 'remote';\n");
    let out1 = run(&[file1.as_os_str()]);
    assert_eq!(out1.status.code(), Some(1));
    let err1 = stderr(&out1);
    assert!(
        err1.contains("remote module loading is disabled")
            || err1.contains("remote module loading is not enabled"),
        "{err1}"
    );

    let file2 = dir.path().join("r2.js");
    write(&dir, "r2.js", "import 'jsr-lib';\n");
    let out2 = run(&[file2.as_os_str()]);
    assert_eq!(out2.status.code(), Some(1));
    let err2 = stderr(&out2);
    assert!(
        err2.contains("jsr: modules require remote module loading")
            || err2.contains("remote module loading is not enabled"),
        "{err2}"
    );
}

#[test]
fn config_and_no_config_flags_and_malformed_manifest_exit_codes() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(&dir, "vael.jsonc", "{ malformed");
    write(
        &dir,
        "alt/vael.jsonc",
        r#"{ "name": "@lite/alt", "imports": { "dep": "./dep.js" } }"#,
    );
    write(&dir, "alt/dep.js", "export const msg = 'explicit';\n");
    let main = dir.path().join("main.js");
    write(
        &dir,
        "main.js",
        "import { msg } from 'dep'; console.log(msg);\n",
    );

    // Auto discovery fails closed with exit code 2 on malformed vael.jsonc.
    let malformed = run(&[main.as_os_str()]);
    assert_eq!(malformed.status.code(), Some(2));
    assert!(
        stderr(&malformed).contains("cannot load manifest"),
        "{}",
        stderr(&malformed)
    );

    // `--config <path>` uses explicit manifest and exits 0.
    let custom = dir.path().join("alt/vael.jsonc");
    let explicit = run(&[
        std::ffi::OsStr::new("--allow-all"),
        std::ffi::OsStr::new("--config"),
        custom.as_os_str(),
        main.as_os_str(),
    ]);
    assert_eq!(
        explicit.status.code(),
        Some(0),
        "stderr: {}",
        stderr(&explicit)
    );
    assert_eq!(stdout(&explicit), "explicit\n");

    // `--no-config` skips discovery -> bare specifier fails with exit code 1.
    let no_cfg = run(&[
        std::ffi::OsStr::new("--allow-all"),
        std::ffi::OsStr::new("--no-config"),
        main.as_os_str(),
    ]);
    assert_eq!(no_cfg.status.code(), Some(1));
    assert!(
        stderr(&no_cfg).contains("bare module specifiers"),
        "{}",
        stderr(&no_cfg)
    );

    // Missing `--config` -> exit code 2.
    let missing = dir.path().join("missing/vael.jsonc");
    let missing_out = run(&[
        std::ffi::OsStr::new("--config"),
        missing.as_os_str(),
        main.as_os_str(),
    ]);
    assert_eq!(missing_out.status.code(), Some(2));

    // Conflicting `--config` + `--no-config` -> exit code 2.
    let conflict = run(&[
        std::ffi::OsStr::new("--config"),
        custom.as_os_str(),
        std::ffi::OsStr::new("--no-config"),
        main.as_os_str(),
    ]);
    assert_eq!(conflict.status.code(), Some(2));
    assert!(
        stderr(&conflict).contains("cannot be used together"),
        "{}",
        stderr(&conflict)
    );
}

#[test]
fn explicit_config_accepts_only_vael_manifest_names_on_run_test_and_tasks() {
    let manifest = r#"{
        "name": "@app/foo",
        "imports": { "dep": "./dep.js" },
        "tasks": { "build": "echo FROM-FOO" }
    }"#;
    let dir = tempfile::tempdir().expect("temp dir");
    write(&dir, "foo.json", manifest);
    write(&dir, "package.json", manifest);
    write(&dir, "dep.js", "export const val = \"from-foo\";\n");
    write(
        &dir,
        "main.js",
        "import { val } from \"dep\";\nconsole.log(val);\n",
    );
    write(
        &dir,
        "sample.test.js",
        "import test from \"vael:test\";\nimport { val } from \"dep\";\ntest(\"cfg\", () => {\n  if (val !== \"from-foo\") throw new Error(\"bad\");\n});\n",
    );
    for config in ["foo.json", "package.json"] {
        let ran = run_in(dir.path(), &["--config", config, "main.js"]);
        assert_eq!(ran.status.code(), Some(2), "{config}: {}", stderr(&ran));
        assert!(
            stderr(&ran).contains(
                "`--config` must name vaeljs.jsonc, vaeljs.json, vael.jsonc, or vael.json"
            ),
            "{config}: {}",
            stderr(&ran)
        );
        assert_eq!(stdout(&ran), "", "{config}");

        let tested = run_in(dir.path(), &["--config", config, "test", "sample.test.js"]);
        assert_eq!(
            tested.status.code(),
            Some(2),
            "{config}: {}",
            stderr(&tested)
        );
        assert!(
            stderr(&tested).contains(
                "`--config` must name vaeljs.jsonc, vaeljs.json, vael.jsonc, or vael.json"
            ),
            "{config}: {}",
            stderr(&tested)
        );
        assert!(!stdout(&tested).contains("ok "), "{config}");

        let listed = run_tasks(dir.path(), &["--config", config, "tasks"]);
        assert_eq!(
            listed.status.code(),
            Some(2),
            "{config}: {}",
            stderr(&listed)
        );
        assert!(
            stderr(&listed).contains(
                "`--config` must name vaeljs.jsonc, vaeljs.json, vael.jsonc, or vael.json"
            ),
            "{config}: {}",
            stderr(&listed)
        );
        assert!(!stdout(&listed).contains("FROM-FOO"), "{config}");
    }

    let accept = |file_name: &str, marker: &str, body: &str| {
        let dir = tempfile::tempdir().expect("temp dir");
        write(&dir, file_name, body);
        write(
            &dir,
            "dep.js",
            &format!("export const val = \"{marker}\";\n"),
        );
        write(
            &dir,
            "main.js",
            "import { val } from \"dep\";\nconsole.log(val);\n",
        );
        write(
            &dir,
            "sample.test.js",
            &format!(
                "import test from \"vael:test\";\nimport {{ val }} from \"dep\";\ntest(\"cfg\", () => {{\n  if (val !== \"{marker}\") throw new Error(\"bad\");\n}});\n"
            ),
        );
        let ran = run_in(
            dir.path(),
            &["--allow-all", "--config", file_name, "main.js"],
        );
        assert_eq!(ran.status.code(), Some(0), "{file_name}: {}", stderr(&ran));
        assert_eq!(stdout(&ran), format!("{marker}\n"));
        let tested = run_in(
            dir.path(),
            &[
                "--allow-all",
                "--config",
                file_name,
                "test",
                "sample.test.js",
            ],
        );
        assert_eq!(
            tested.status.code(),
            Some(0),
            "{file_name}: {}",
            stderr(&tested)
        );
        assert!(
            stdout(&tested).contains("ok 1 - cfg"),
            "{file_name}: {}",
            stdout(&tested)
        );
        let built = run_tasks(dir.path(), &["--config", file_name, "tasks", "build"]);
        assert_eq!(
            built.status.code(),
            Some(0),
            "{file_name}: {}",
            stderr(&built)
        );
        assert_eq!(stdout(&built), format!("{marker}\n"));
    };
    accept(
        "vael.json",
        "from-json",
        r#"{
            "name": "@app/json",
            "imports": { "dep": "./dep.js" },
            "tasks": { "build": "echo from-json" }
        }"#,
    );
    accept(
        "vael.jsonc",
        "from-jsonc",
        r#"{
            // JSONC comment
            "name": "@app/jsonc",
            "imports": { "dep": "./dep.js" },
            "tasks": { "build": "echo from-jsonc" }
        }"#,
    );
    accept(
        "vaeljs.json",
        "from-vaeljs-json",
        r#"{
            "name": "@app/vaeljs-json",
            "imports": { "dep": "./dep.js" },
            "tasks": { "build": "echo from-vaeljs-json" }
        }"#,
    );
    accept(
        "vaeljs.jsonc",
        "from-vaeljs-jsonc",
        r#"{
            // JSONC comment
            "name": "@app/vaeljs-jsonc",
            "imports": { "dep": "./dep.js" },
            "tasks": { "build": "echo from-vaeljs-jsonc" }
        }"#,
    );
}

#[test]
fn package_json_scripts_reject_jsonc_while_file_runs_stay_clean() {
    let bodies = [
        "{\n  \"scripts\": {\n    // hidden\n    \"greet\": \"echo SECRET-SCRIPT\"\n  }\n}\n",
        "{\n  \"scripts\": {\n    \"greet\": \"echo SECRET-SCRIPT\",\n  }\n}\n",
    ];
    for body in bodies {
        let dir = tempfile::tempdir().expect("temp dir");
        write(&dir, "package.json", body);
        write(&dir, "app.js", "console.log(\"still-ok\");\n");
        let tasks = run_tasks(dir.path(), &["tasks"]);
        assert_eq!(tasks.status.code(), Some(2), "{}", stderr(&tasks));
        assert!(
            stderr(&tasks).contains("package.json is not valid JSON"),
            "{}",
            stderr(&tasks)
        );
        assert!(
            !stderr(&tasks).contains("SECRET-SCRIPT"),
            "{}",
            stderr(&tasks)
        );
        assert!(!stdout(&tasks).contains("greet"));
        let ran = run_in(dir.path(), &["app.js"]);
        assert_eq!(ran.status.code(), Some(0), "{}", stderr(&ran));
        assert_eq!(stdout(&ran), "still-ok\n");
    }
}

#[test]
fn package_json_task_errors_name_the_cause() {
    let oversized = tempfile::tempdir().expect("temp dir");
    fs::write(
        oversized.path().join("package.json"),
        vec![b' '; 1024 * 1024 + 1],
    )
    .expect("write oversized package.json");
    let too_big = run_tasks(oversized.path(), &["tasks"]);
    assert_eq!(too_big.status.code(), Some(2), "{}", stderr(&too_big));
    assert!(
        stderr(&too_big).contains("package.json is over the 1048576-byte (1 MiB) limit"),
        "{}",
        stderr(&too_big)
    );

    for body in [
        "{\"scripts\":[\"echo SECRET-SCRIPT\"]}\n",
        "{\"scripts\":{\"greet\":1}}\n",
    ] {
        let dir = tempfile::tempdir().expect("temp dir");
        write(&dir, "package.json", body);
        let bad_type = run_tasks(dir.path(), &["tasks"]);
        assert_eq!(bad_type.status.code(), Some(2), "{}", stderr(&bad_type));
        assert!(
            stderr(&bad_type).contains("package.json scripts field is invalid"),
            "{body}: {}",
            stderr(&bad_type)
        );
        assert!(
            !stderr(&bad_type).contains("package.json is not valid JSON"),
            "{body}: {}",
            stderr(&bad_type)
        );
        assert!(
            !stderr(&bad_type).contains("SECRET-SCRIPT"),
            "{}",
            stderr(&bad_type)
        );
    }

    let directory = tempfile::tempdir().expect("temp dir");
    fs::create_dir(directory.path().join("package.json")).expect("package.json directory");
    let not_file = run_tasks(directory.path(), &["tasks"]);
    assert_eq!(not_file.status.code(), Some(2), "{}", stderr(&not_file));
    assert!(
        stderr(&not_file).contains("package.json is not a regular file"),
        "{}",
        stderr(&not_file)
    );

    #[cfg(unix)]
    {
        let linked = tempfile::tempdir().expect("temp dir");
        fs::write(
            linked.path().join("real.json"),
            "{\"scripts\":{\"greet\":\"echo SECRET-SCRIPT\"}}\n",
        )
        .expect("write real package.json");
        std::os::unix::fs::symlink(
            linked.path().join("real.json"),
            linked.path().join("package.json"),
        )
        .expect("symlink package.json");
        let symlink = run_tasks(linked.path(), &["tasks"]);
        assert_eq!(symlink.status.code(), Some(2), "{}", stderr(&symlink));
        assert!(
            stderr(&symlink).contains("package.json is not a regular file"),
            "{}",
            stderr(&symlink)
        );
        assert!(
            !stderr(&symlink).contains("SECRET-SCRIPT"),
            "{}",
            stderr(&symlink)
        );
    }
}

#[test]
fn test_subcommand_runs_workspace_tests() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(
        &dir,
        "vael.jsonc",
        r#"{ "name": "@lite/ws-test", "workspaces": ["packages/*"] }"#,
    );
    write(
        &dir,
        "packages/math/vael.jsonc",
        r#"{ "name": "@lite/math", "exports": "./mod.js" }"#,
    );
    write(
        &dir,
        "packages/math/mod.js",
        "export const add = (a, b) => a + b;\n",
    );
    write(
        &dir,
        "packages/app/vael.jsonc",
        r#"{
            "name": "@lite/app",
            "exports": "./mod.js",
            "imports": { "base": "./base.js" }
        }"#,
    );
    write(&dir, "packages/app/base.js", "export const BASE = 10;\n");
    write(&dir, "packages/app/mod.js", "export const ok = true;\n");
    let test_file = dir.path().join("packages/app/tests/ws.test.js");
    write(
        &dir,
        "packages/app/tests/ws.test.js",
        r#"
import test from "vael:test";
import assert from "vael:assert";
import { add } from "@lite/math";
import { BASE } from "base";

test("workspace test in vaeljs-lite", () => {
    assert.strictEquals(add(BASE, 5), 15);
});
"#,
    );

    let pass = run(&[
        "--allow-all".as_ref(),
        std::ffi::OsStr::new("test"),
        test_file.as_os_str(),
    ]);
    assert_eq!(pass.status.code(), Some(0), "stderr: {}", stderr(&pass));
    assert!(stdout(&pass).contains("ok 1 - workspace test in vaeljs-lite"));

    let disabled = run(&[
        std::ffi::OsStr::new("test"),
        std::ffi::OsStr::new("--no-config"),
        test_file.as_os_str(),
    ]);
    assert_eq!(disabled.status.code(), Some(1));
    assert!(
        stderr(&disabled).contains("bare module specifiers"),
        "{}",
        stderr(&disabled)
    );
}

#[test]
fn runs_erasable_typescript_and_mts_with_imports() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(
        &dir,
        "lib/greeter.mts",
        r#"
export interface Greeting {
    text: string;
}
export function greet(name: string): Greeting {
    return { text: `hello, ${name}` };
}
"#,
    );
    write(
        &dir,
        "main.ts",
        r#"
import type { Greeting } from "./lib/greeter.mts";
import { greet } from "./lib/greeter.mts";
const g: Greeting = greet("ts-lite" as string satisfies string);
console.log(g.text);
"#,
    );
    let entry = dir.path().join("main.ts");

    let output = run(&["--allow-all".as_ref(), entry.as_os_str()]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    assert_eq!(stdout(&output), "hello, ts-lite\n");
}

#[test]
fn rejects_non_erasable_typescript_with_exit_one_and_tsx_with_exit_two() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(&dir, "bad.ts", "enum Color { Red }\n");
    let bad_ts = dir.path().join("bad.ts");
    let ts_out = run(&[bad_ts.as_os_str()]);
    assert_eq!(ts_out.status.code(), Some(1), "stderr: {}", stderr(&ts_out));
    assert!(
        stderr(&ts_out).contains("Unsupported syntax"),
        "{}",
        stderr(&ts_out)
    );

    write(&dir, "view.tsx", "export const x = <div />;\n");
    let tsx = dir.path().join("view.tsx");
    let tsx_out = run(&[tsx.as_os_str()]);
    assert_eq!(
        tsx_out.status.code(),
        Some(2),
        "stderr: {}",
        stderr(&tsx_out)
    );
    assert!(
        stderr(&tsx_out).contains("JSX and TSX"),
        "{}",
        stderr(&tsx_out)
    );
}

#[test]
fn test_subcommand_runs_typescript_test_files() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(
        &dir,
        "math.test.ts",
        r#"
import test from "vael:test";
import assert from "vael:assert";

type Pair = [number, number];
const add = (pair: Pair): number => pair[0] + pair[1];

test("typed test passes", () => {
    assert.strictEquals(add([20, 22]), 42);
});
"#,
    );
    let glob_arg = format!("{}/*.test.ts", dir.path().display());

    let output = run(&[
        std::ffi::OsStr::new("test"),
        std::ffi::OsStr::new(&glob_arg),
    ]);
    assert!(output.status.success(), "stderr: {}", stderr(&output));
    let out = stdout(&output);
    assert!(out.contains("ok 1 - typed test passes"), "{out}");
    assert!(
        out.contains("# 1 selected file(s): 1 test(s): 1 passed, 0 failed"),
        "{out}"
    );
}

#[test]
fn types_subcommand_defaults_to_lite_and_supports_v8_out_dir_and_help() {
    let default_out = run(&[std::ffi::OsStr::new("types")]);
    assert_eq!(
        default_out.status.code(),
        Some(0),
        "{}",
        stderr(&default_out)
    );
    assert_eq!(stderr(&default_out), "");
    assert_eq!(
        stdout(&default_out),
        vaeljs_dts::render_bundle(vaeljs_dts::Profile::Lite)
    );

    for args in [
        ["types", "--profile", "lite"].as_slice(),
        ["types", "--profile=lite"].as_slice(),
    ] {
        let out = run(&args.iter().map(std::ffi::OsStr::new).collect::<Vec<_>>());
        assert_eq!(out.status.code(), Some(0), "{args:?}: {}", stderr(&out));
        assert_eq!(stderr(&out), "");
        assert_eq!(
            stdout(&out),
            vaeljs_dts::render_bundle(vaeljs_dts::Profile::Lite)
        );
    }

    for args in [
        ["types", "--profile", "v8"].as_slice(),
        ["types", "--profile=v8"].as_slice(),
    ] {
        let out = run(&args.iter().map(std::ffi::OsStr::new).collect::<Vec<_>>());
        assert_eq!(out.status.code(), Some(0), "{args:?}: {}", stderr(&out));
        assert_eq!(stderr(&out), "");
        assert_eq!(
            stdout(&out),
            vaeljs_dts::render_bundle(vaeljs_dts::Profile::V8)
        );
    }

    let dir = tempfile::tempdir().expect("temp dir");
    let lite_dir = dir.path().join("types-lite");
    let out_lite = run(&[
        std::ffi::OsStr::new("types"),
        std::ffi::OsStr::new("--out-dir"),
        lite_dir.as_os_str(),
    ]);
    assert_eq!(out_lite.status.code(), Some(0), "{}", stderr(&out_lite));
    assert_eq!(stdout(&out_lite), "");
    assert_eq!(stderr(&out_lite), "");
    for file in vaeljs_dts::files(vaeljs_dts::Profile::Lite) {
        let written = fs::read_to_string(lite_dir.join(file.path))
            .unwrap_or_else(|err| panic!("missing {}: {err}", file.path));
        assert_eq!(written, file.content, "mismatch for {}", file.path);
    }
    assert!(lite_dir.join("vael/ssh.d.ts").is_file());
    assert!(!lite_dir.join("vael/age.d.ts").exists());

    for flag in ["--help", "-h"] {
        let help = run(&[std::ffi::OsStr::new("types"), std::ffi::OsStr::new(flag)]);
        assert_eq!(help.status.code(), Some(0), "{flag}: {}", stderr(&help));
        assert_eq!(stderr(&help), "");
        let text = stdout(&help);
        assert!(text.contains("vjs-lite types"), "{text}");
        assert!(text.contains("--profile <lite|v8>"), "{text}");
        assert!(text.contains("--out-dir <dir>"), "{text}");
    }

    let bad_profile = run(&[
        std::ffi::OsStr::new("types"),
        std::ffi::OsStr::new("--profile"),
        std::ffi::OsStr::new("deno"),
    ]);
    assert_eq!(bad_profile.status.code(), Some(2));
    assert!(stderr(&bad_profile).contains("invalid profile `deno`"));

    let unknown = run(&[
        std::ffi::OsStr::new("types"),
        std::ffi::OsStr::new("--unknown"),
    ]);
    assert_eq!(unknown.status.code(), Some(2));
    assert!(stderr(&unknown).contains("unknown option `--unknown`"));

    let extra = run(&[std::ffi::OsStr::new("types"), std::ffi::OsStr::new("extra")]);
    assert_eq!(extra.status.code(), Some(2));
    assert!(stderr(&extra).contains("unexpected argument `extra`"));
}

#[test]
#[cfg(feature = "node-compat")]
fn no_node_compat_flag_disables_node_builtins_in_run_and_test() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(
        &dir,
        "main.js",
        "import path from \"node:path\";\nconsole.log(path.join(\"a\", \"b\"));\n",
    );
    write(
        &dir,
        "node.test.js",
        "import test from \"vael:test\";\nimport path from \"node:path\";\ntest(\"ok\", () => { path.join(\"a\", \"b\"); });\n",
    );
    let main_path = dir.path().join("main.js");
    let test_path = dir.path().join("node.test.js");

    let ok = run(&[main_path.as_os_str()]);
    assert_eq!(ok.status.code(), Some(0), "{}", stderr(&ok));

    let disabled_run = run(&[
        std::ffi::OsStr::new("--no-node-compat"),
        main_path.as_os_str(),
    ]);
    assert_eq!(disabled_run.status.code(), Some(1));
    assert!(
        stderr(&disabled_run).contains("node:"),
        "{}",
        stderr(&disabled_run)
    );

    for test_args in [
        [
            std::ffi::OsStr::new("--no-node-compat"),
            std::ffi::OsStr::new("test"),
            test_path.as_os_str(),
        ]
        .as_slice(),
        [
            std::ffi::OsStr::new("test"),
            std::ffi::OsStr::new("--no-node-compat"),
            test_path.as_os_str(),
        ]
        .as_slice(),
    ] {
        let disabled_test = run(test_args);
        assert_eq!(disabled_test.status.code(), Some(1));
        assert!(
            stderr(&disabled_test).contains("node:"),
            "{test_args:?}: {}",
            stderr(&disabled_test)
        );
    }
}

#[test]
#[cfg(feature = "node-compat")]
fn node_process_exit_and_exit_code_propagate_through_cli() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(
        &dir,
        "exit_42.js",
        "import process from \"node:process\";\nconsole.log(\"before\");\nprocess.exit(42);\nconsole.log(\"after\");\n",
    );
    write(
        &dir,
        "exit_code_7.js",
        "import process from \"node:process\";\nprocess.exitCode = 7;\nconsole.log(\"done\");\n",
    );

    let exit_out = run(&[dir.path().join("exit_42.js").as_os_str()]);
    assert_eq!(exit_out.status.code(), Some(42), "{}", stderr(&exit_out));
    assert_eq!(stdout(&exit_out), "before\n");

    let code_out = run(&[dir.path().join("exit_code_7.js").as_os_str()]);
    assert_eq!(code_out.status.code(), Some(7), "{}", stderr(&code_out));
    assert_eq!(stdout(&code_out), "done\n");
}

#[test]
#[cfg(not(feature = "node-compat"))]
fn node_compat_disabled_at_compile_time_refuses_node_specifiers() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(&dir, "main.js", "import \"node:path\";\n");
    let main_path = dir.path().join("main.js");
    let output = run(&[main_path.as_os_str()]);
    assert_eq!(output.status.code(), Some(1));
    assert!(stderr(&output).contains("node:"), "{}", stderr(&output));
}

#[test]
#[cfg(unix)]
fn help_and_usage_use_symlink_program_name() {
    let dir = tempfile::tempdir().expect("temp dir");
    let symlink_path = dir.path().join("my-vjs");
    std::os::unix::fs::symlink(env!("CARGO_BIN_EXE_vjs-lite"), &symlink_path)
        .expect("create symlink");

    for args in [
        &["--help"][..],
        &["-h"][..],
        &["test", "--help"][..],
        &["test", "-h"][..],
    ] {
        let output = Command::new(&symlink_path)
            .args(args)
            .output()
            .expect("run symlinked vjs-lite");
        assert_eq!(
            output.status.code(),
            Some(0),
            "{args:?}: {}",
            stderr(&output)
        );
        let text = stdout(&output);
        assert!(text.contains("  my-vjs [KEY=VALUE...]"), "{args:?}: {text}");
        assert!(text.contains("my-vjs test "), "{args:?}: {text}");
        assert!(
            text.contains("https://vaeljs.com/cli/commands/"),
            "{args:?}: {text}"
        );
        assert!(!text.contains("  vjs-lite "), "{args:?}: {text}");
        assert!(!text.contains("`vjs-lite test`"), "{args:?}: {text}");
    }

    for flag in ["--help", "-h"] {
        let output = Command::new(&symlink_path)
            .args(["types", flag])
            .output()
            .expect("run symlinked vjs-lite types --help");
        assert_eq!(output.status.code(), Some(0), "{flag}: {}", stderr(&output));
        let text = stdout(&output);
        assert!(text.contains("  my-vjs types [options]"), "{text}");
        assert!(text.contains("  my-vjs types > vjs-lite.d.ts"), "{text}");
        assert!(!text.contains("  vjs-lite types"), "{text}");
    }

    let bad = Command::new(&symlink_path)
        .output()
        .expect("run symlinked vjs-lite with no args");
    assert_eq!(bad.status.code(), Some(2));
    assert_eq!(
        stderr(&bad),
        "my-vjs: no input file\nTry 'my-vjs --help'.\n"
    );

    let version = Command::new(&symlink_path)
        .arg("--version")
        .output()
        .expect("run symlinked vjs-lite --version");
    assert_eq!(version.status.code(), Some(0));
    assert_eq!(
        stdout(&version),
        format!("vjs-lite {}\n", env!("CARGO_PKG_VERSION"))
    );
}

#[cfg(feature = "remote")]
#[test]
fn remote_url_entrypoints_require_allow_remote_and_reject_http() {
    for entry in [
        "https://example.test/mod.js",
        "gh:owner/repo@v1/mod.ts",
        "jsr:@scope/pkg@1.0.0",
    ] {
        let out = Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
            .env_remove("VAELJS_ALLOW_REMOTE")
            .arg(entry)
            .output()
            .expect("run vjs-lite");
        assert_eq!(out.status.code(), Some(2), "{entry}: {}", stderr(&out));
        assert!(
            stderr(&out).contains("remote module loading is disabled"),
            "{entry}: {}",
            stderr(&out)
        );
    }

    let http_out = Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
        .args(["--allow-remote", "http://example.test/mod.js"])
        .output()
        .expect("run vjs-lite with http");
    assert_eq!(http_out.status.code(), Some(2));
    assert!(
        stderr(&http_out).contains("https:"),
        "{}",
        stderr(&http_out)
    );

    let bad_env = Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
        .env("VAELJS_ALLOW_REMOTE", "maybe")
        .arg("https://example.test/mod.js")
        .output()
        .expect("run vjs-lite with bad env");
    assert_eq!(bad_env.status.code(), Some(2));
    assert!(
        stderr(&bad_env).contains("invalid VAELJS_ALLOW_REMOTE"),
        "{}",
        stderr(&bad_env)
    );
}

#[cfg(all(feature = "remote", feature = "npm"))]
#[test]
fn ancestor_vael_jsonc_import_maps_for_npm_jsr_gh_and_https_in_run_and_test() {
    use std::collections::{BTreeMap, HashMap};
    use std::io::Write as _;
    use std::sync::Arc;

    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
    use flate2::Compression;
    use flate2::write::GzEncoder;
    use sha2::{Digest, Sha256, Sha512};
    use vaeljs_lite_core::test_support::TestRemoteResponse;
    use vaeljs_lite_core::{RemoteOptions, Runtime, RuntimeOptions};
    use vaeljs_manifest::discover_manifest;
    use vaeljs_npm::{
        CasStore, DEFAULT_REGISTRY_ORIGIN, LockedPackage, Lockfile, NpmLimits, TarballIngestor,
    };

    fn sha256_hex(bytes: &[u8]) -> String {
        let digest = Sha256::digest(bytes);
        let mut out = String::with_capacity(digest.len() * 2);
        for b in digest {
            use std::fmt::Write as _;
            let _ = write!(&mut out, "{b:02x}");
        }
        out
    }

    fn write_tar_header(name: &str, size: usize) -> [u8; 512] {
        let mut header = [0u8; 512];
        let name_bytes = name.as_bytes();
        let copy_len = name_bytes.len().min(100);
        header[..copy_len].copy_from_slice(&name_bytes[..copy_len]);
        header[100..108].copy_from_slice(b"0000644\0");
        header[108..116].copy_from_slice(b"0000000\0");
        header[116..124].copy_from_slice(b"0000000\0");
        let size_str = format!("{size:011o}\0");
        header[124..136].copy_from_slice(size_str.as_bytes());
        header[136..148].copy_from_slice(b"00000000000\0");
        header[148..156].copy_from_slice(b"        ");
        header[156] = b'0';
        header[257..263].copy_from_slice(b"ustar\0");
        header[263..265].copy_from_slice(b"00");
        let sum: u32 = header.iter().map(|&b| u32::from(b)).sum();
        let csum = format!("{sum:06o}\0 ");
        header[148..156].copy_from_slice(csum.as_bytes());
        header
    }

    fn build_tgz(files: &[(&str, &str)]) -> (Vec<u8>, String) {
        let mut tar_buf = Vec::new();
        for (rel_path, content) in files {
            let full = format!("package/{rel_path}");
            let bytes = content.as_bytes();
            tar_buf.extend_from_slice(&write_tar_header(&full, bytes.len()));
            if !bytes.is_empty() {
                tar_buf.extend_from_slice(bytes);
                let pad = (512 - (bytes.len() % 512)) % 512;
                tar_buf.resize(tar_buf.len() + pad, 0);
            }
        }
        tar_buf.resize(tar_buf.len() + 1024, 0);
        let mut gz = GzEncoder::new(Vec::new(), Compression::default());
        gz.write_all(&tar_buf).expect("write tar");
        let tgz = gz.finish().expect("finish gzip");
        let sri = format!("sha512-{}", BASE64_STANDARD.encode(Sha512::digest(&tgz)));
        (tgz, sri)
    }

    let xdg_cache = tempfile::tempdir().expect("xdg cache");
    let packages_cache = xdg_cache.path().join("vaeljs/packages");
    let cas = CasStore::new(&packages_cache);
    let (npm_tgz, npm_sri) = build_tgz(&[
        (
            "package.json",
            r#"{
                "name": "demo-pkg",
                "version": "1.0.0",
                "type": "module",
                "exports": { ".": "./index.ts", "./sub": "./sub.ts" }
            }"#,
        ),
        (
            "index.ts",
            "export const npmRoot: string = 'cli-npm-root';\n",
        ),
        ("sub.ts", "export const npmSub: string = 'cli-npm-sub';\n"),
    ]);
    let npm_tree = TarballIngestor::new(cas.clone(), NpmLimits::default())
        .ingest(DEFAULT_REGISTRY_ORIGIN, &npm_sri, &npm_tgz)
        .expect("ingest npm tarball")
        .tree_sha256;

    let project = tempfile::tempdir().expect("project");
    let mut lock = Lockfile::new();
    lock.specifiers
        .insert("demo-pkg@^1.0.0".to_owned(), "demo-pkg@1.0.0".to_owned());
    lock.packages.insert(
        "demo-pkg@1.0.0".to_owned(),
        LockedPackage {
            version: "1.0.0".to_owned(),
            integrity: npm_sri,
            tree_sha256: Some(npm_tree),
            tarball_url: "https://registry.npmjs.org/demo-pkg/-/1.0.0.tgz".to_owned(),
            dependencies: BTreeMap::new(),
        },
    );
    lock.write_atomic(&project.path().join("vael.lock"))
        .unwrap();

    let jsr_mod_bytes = b"export const jsrVal: string = 'cli-jsr-root';\n";
    let jsr_sub_bytes = b"export const jsrSubVal: string = 'cli-jsr-sub';\n";
    let mut remote_replies: HashMap<String, Vec<u8>> = HashMap::new();
    remote_replies.insert(
        "https://cdn.example.test/mod.ts".to_owned(),
        b"export const httpsVal: string = 'cli-https-root';\n".to_vec(),
    );
    remote_replies.insert(
        "https://raw.githubusercontent.com/acme/repo/v1.0.0/mod.ts".to_owned(),
        b"export const ghVal: string = 'cli-gh-root';\n".to_vec(),
    );
    remote_replies.insert(
        "https://raw.githubusercontent.com/acme/repo/v1.0.0/alt.ts".to_owned(),
        b"export const githubVal: string = 'cli-github-alt';\n".to_vec(),
    );
    remote_replies.insert(
        "https://jsr.io/@demo/pkg/meta.json".to_owned(),
        br#"{"scope":"demo","name":"pkg","latest":"1.0.0","versions":{"1.0.0":{}}}"#.to_vec(),
    );
    remote_replies.insert(
        "https://jsr.io/@demo/pkg/1.0.0_meta.json".to_owned(),
        format!(
            r#"{{
                "exports": {{ ".": "./mod.ts", "./sub": "./sub.ts" }},
                "manifest": {{
                    "/mod.ts": {{ "size": {}, "checksum": "sha256-{}" }},
                    "/sub.ts": {{ "size": {}, "checksum": "sha256-{}" }}
                }}
            }}"#,
            jsr_mod_bytes.len(),
            sha256_hex(jsr_mod_bytes),
            jsr_sub_bytes.len(),
            sha256_hex(jsr_sub_bytes),
        )
        .into_bytes(),
    );
    remote_replies.insert(
        "https://jsr.io/@demo/pkg/1.0.0/mod.ts".to_owned(),
        jsr_mod_bytes.to_vec(),
    );
    remote_replies.insert(
        "https://jsr.io/@demo/pkg/1.0.0/sub.ts".to_owned(),
        jsr_sub_bytes.to_vec(),
    );
    let remote_replies = Arc::new(remote_replies);

    write(
        &project,
        "vael.jsonc",
        r#"{
            "name": "@demo/cli-lite-ancestor",
            "imports": {
                "my-npm": "npm:demo-pkg@^1.0.0",
                "my-npm/": "npm:demo-pkg@^1.0.0/",
                "my-jsr": "jsr:@demo/pkg@^1.0.0",
                "my-jsr/": "jsr:@demo/pkg@^1.0.0/",
                "my-gh": "gh:acme/repo@v1.0.0/mod.ts",
                "my-github": "github:acme/repo@v1.0.0/alt.ts",
                "my-https": "https://cdn.example.test/mod.ts"
            }
        }"#,
    );

    let main_src = r#"
import { npmRoot } from "my-npm";
import { npmSub } from "my-npm/sub";
const dynNpm = await import("my-npm");
console.log(`${npmRoot}|${npmSub}|${dynNpm.npmRoot}`);
"#;
    let test_src = r#"
import test from "vael:test";
import assert from "vael:assert";
import { npmRoot } from "my-npm";
import { npmSub } from "my-npm/sub";

test("ancestor vael.jsonc npm exact and prefix subpath", async () => {
    const dynNpm = await import("my-npm");
    assert.strictEquals(npmRoot, "cli-npm-root");
    assert.strictEquals(npmSub, "cli-npm-sub");
    assert.strictEquals(dynNpm.npmRoot, "cli-npm-root");
});
"#;
    write(&project, "apps/nested/sub/main.ts", main_src);
    write(&project, "apps/nested/sub/app.test.ts", test_src);

    let run_in_project = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
            .current_dir(project.path())
            .env_remove("VAELJS_ALLOW_REMOTE")
            .env("XDG_CACHE_HOME", xdg_cache.path())
            .args(args)
            .output()
            .expect("run vjs-lite")
    };

    // 1. Offline CAS + ancestor `vael.lock` succeeds in `vjs-lite` and `vjs-lite test`.
    let npm_run = run_in_project(&[
        "--allow-all",
        "--frozen-lockfile",
        "--offline",
        "apps/nested/sub/main.ts",
    ]);
    assert_eq!(
        npm_run.status.code(),
        Some(0),
        "stderr: {}",
        stderr(&npm_run)
    );
    assert_eq!(stdout(&npm_run), "cli-npm-root|cli-npm-sub|cli-npm-root\n");

    let npm_test = run_in_project(&[
        "--allow-all",
        "test",
        "--frozen-lockfile",
        "--offline",
        "apps/nested/sub/app.test.ts",
    ]);
    assert_eq!(
        npm_test.status.code(),
        Some(0),
        "stdout:\n{}\nstderr:\n{}",
        stdout(&npm_test),
        stderr(&npm_test)
    );
    assert!(
        stdout(&npm_test).contains("ok 1 - ancestor vael.jsonc npm exact and prefix subpath"),
        "{}",
        stdout(&npm_test)
    );
    assert!(!project.path().join("node_modules").exists());

    // 2. `--no-npm` and `--no-config` fail cleanly in both `vjs-lite` and `vjs-lite test`.
    for args in [
        ["--no-npm", "apps/nested/sub/main.ts"].as_slice(),
        ["test", "--no-npm", "apps/nested/sub/app.test.ts"].as_slice(),
    ] {
        let out = run_in_project(args);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {}", stderr(&out));
        assert!(
            stderr(&out).contains("--no-npm"),
            "{args:?}: {}",
            stderr(&out)
        );
    }
    for args in [
        ["--no-config", "apps/nested/sub/main.ts"].as_slice(),
        ["test", "--no-config", "apps/nested/sub/app.test.ts"].as_slice(),
    ] {
        let out = run_in_project(args);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {}", stderr(&out));
        assert!(
            stderr(&out).contains("bare module specifiers"),
            "{args:?}: {}",
            stderr(&out)
        );
    }

    // 3. Seed remote cache in `XDG_CACHE_HOME` and verify `--allow-remote` executes
    // all 4 schemes (`npm:`, `jsr:`, `gh:`/`github:`, `https:`) in `vjs-lite` and `vjs-lite test`.
    let seed_script = project.path().join("apps/nested/sub/seed_all.ts");
    write(
        &project,
        "apps/nested/sub/seed_all.ts",
        r#"
import { npmRoot } from "my-npm";
import { npmSub } from "my-npm/sub";
import { jsrVal } from "my-jsr";
import { jsrSubVal } from "my-jsr/sub";
import { ghVal } from "my-gh";
import { githubVal } from "my-github";
import { httpsVal } from "my-https";
if (
    npmRoot !== "cli-npm-root" ||
    npmSub !== "cli-npm-sub" ||
    jsrVal !== "cli-jsr-root" ||
    jsrSubVal !== "cli-jsr-sub" ||
    ghVal !== "cli-gh-root" ||
    githubVal !== "cli-github-alt" ||
    httpsVal !== "cli-https-root"
) {
    throw new Error("seed mismatch");
}
"#,
    );
    let all_schemes_src = r#"
import { npmRoot } from "my-npm";
import { npmSub } from "my-npm/sub";
import { jsrVal } from "my-jsr";
import { jsrSubVal } from "my-jsr/sub";
import { ghVal } from "my-gh";
import { githubVal } from "my-github";
import { httpsVal } from "my-https";
console.log([npmRoot, npmSub, jsrVal, jsrSubVal, ghVal, githubVal, httpsVal].join("|"));
"#;
    let all_schemes_test_src = r#"
import test from "vael:test";
import assert from "vael:assert";
import { npmRoot } from "my-npm";
import { npmSub } from "my-npm/sub";
import { jsrVal } from "my-jsr";
import { jsrSubVal } from "my-jsr/sub";
import { ghVal } from "my-gh";
import { githubVal } from "my-github";
import { httpsVal } from "my-https";

test("ancestor vael.jsonc all four external schemes on lite", () => {
    assert.strictEquals(npmRoot, "cli-npm-root");
    assert.strictEquals(npmSub, "cli-npm-sub");
    assert.strictEquals(jsrVal, "cli-jsr-root");
    assert.strictEquals(jsrSubVal, "cli-jsr-sub");
    assert.strictEquals(ghVal, "cli-gh-root");
    assert.strictEquals(githubVal, "cli-github-alt");
    assert.strictEquals(httpsVal, "cli-https-root");
});
"#;
    write(&project, "apps/nested/sub/all_schemes.ts", all_schemes_src);
    write(
        &project,
        "apps/nested/sub/all_schemes.test.ts",
        all_schemes_test_src,
    );

    let discovered = discover_manifest(seed_script.parent().expect("nested"), None)
        .expect("discover")
        .expect("ancestor vael.jsonc");
    let resolver = vaeljs_lite_core::ImportResolver::from_manifest(&discovered);
    let replies_ref = Arc::clone(&remote_replies);
    let seed_opts = RuntimeOptions::allow_all()
        .with_remote(RemoteOptions::new().with_cache_dir(&packages_cache))
        .with_npm_cache_dir(&packages_cache)
        .with_offline(true)
        .with_import_resolver(resolver);
    Runtime::with_options_and_transport(seed_opts, move |url, _, _, _| {
        let body = replies_ref
            .get(url)
            .cloned()
            .ok_or_else(|| format!("unexpected seed URL {url}"))?;
        Ok(TestRemoteResponse {
            status: 200,
            declared_length: Some(body.len() as u64),
            cache_control: Some("max-age=3600".to_owned()),
            body,
            ..TestRemoteResponse::default()
        })
    })
    .expect("seed runtime")
    .run_file(&seed_script)
    .expect("seed all schemes into XDG_CACHE_HOME");

    let cli_all_run = run_in_project(&[
        "--allow-all",
        "--allow-remote",
        "--offline",
        "apps/nested/sub/all_schemes.ts",
    ]);
    assert_eq!(
        cli_all_run.status.code(),
        Some(0),
        "stderr: {}",
        stderr(&cli_all_run)
    );
    assert_eq!(
        stdout(&cli_all_run),
        "cli-npm-root|cli-npm-sub|cli-jsr-root|cli-jsr-sub|cli-gh-root|cli-github-alt|cli-https-root\n"
    );

    let cli_all_test = run_in_project(&[
        "--allow-all",
        "test",
        "--allow-remote",
        "--offline",
        "apps/nested/sub/all_schemes.test.ts",
    ]);
    assert_eq!(
        cli_all_test.status.code(),
        Some(0),
        "stdout:\n{}\nstderr:\n{}",
        stdout(&cli_all_test),
        stderr(&cli_all_test)
    );
    assert!(
        stdout(&cli_all_test)
            .contains("ok 1 - ancestor vael.jsonc all four external schemes on lite"),
        "{}",
        stdout(&cli_all_test)
    );

    // 4. Direct URL entrypoints (`https:`, `gh:`, `jsr:`) from seeded cache, plus env var + override.
    for entry in [
        "https://cdn.example.test/mod.ts",
        "gh:acme/repo@v1.0.0/mod.ts",
        "jsr:@demo/pkg@^1.0.0",
    ] {
        let direct = run_in_project(&["--allow-all", "--allow-remote", entry]);
        assert_eq!(
            direct.status.code(),
            Some(0),
            "{entry}: {}",
            stderr(&direct)
        );
    }

    let env_enabled = Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
        .current_dir(project.path())
        .env("VAELJS_ALLOW_REMOTE", "1")
        .env("XDG_CACHE_HOME", xdg_cache.path())
        .args(["--allow-all", "--offline", "apps/nested/sub/all_schemes.ts"])
        .output()
        .expect("run with VAELJS_ALLOW_REMOTE");
    assert_eq!(
        env_enabled.status.code(),
        Some(0),
        "stderr: {}",
        stderr(&env_enabled)
    );

    let env_overridden = Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
        .current_dir(project.path())
        .env("VAELJS_ALLOW_REMOTE", "1")
        .env("XDG_CACHE_HOME", xdg_cache.path())
        .args([
            "--allow-all",
            "--no-allow-remote",
            "--offline",
            "apps/nested/sub/all_schemes.ts",
        ])
        .output()
        .expect("run with --no-allow-remote override");
    assert_eq!(env_overridden.status.code(), Some(1));
    assert!(
        stderr(&env_overridden).contains("remote module loading"),
        "{}",
        stderr(&env_overridden)
    );
}

#[cfg(feature = "npm")]
#[test]
fn no_config_skips_project_npmrc_and_default_rejects_project_npmrc_auth() {
    use base64::Engine as _;
    use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
    use flate2::Compression;
    use flate2::write::GzEncoder;
    use sha2::{Digest, Sha512};
    use std::collections::BTreeMap;
    use std::io::Write as _;
    use vaeljs_npm::{
        CasStore, DEFAULT_REGISTRY_ORIGIN, LockedPackage, Lockfile, NpmLimits, TarballIngestor,
    };

    fn tar_header(name: &str, size: usize) -> [u8; 512] {
        let mut h = [0u8; 512];
        let nb = name.as_bytes();
        h[..nb.len()].copy_from_slice(nb);
        h[100..108].copy_from_slice(b"0000644\0");
        h[108..116].copy_from_slice(b"0000000\0");
        h[116..124].copy_from_slice(b"0000000\0");
        h[124..136].copy_from_slice(format!("{size:011o}\0").as_bytes());
        h[136..148].copy_from_slice(b"00000000000\0");
        h[148..156].fill(b' ');
        h[156] = b'0';
        h[257..263].copy_from_slice(b"ustar\0");
        h[263..265].copy_from_slice(b"00");
        let sum: u32 = h.iter().map(|&b| u32::from(b)).sum();
        h[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        h
    }

    let mut tar_buf = Vec::new();
    for (name, body) in [
        (
            "package/package.json",
            r#"{"name":"cached-pkg","version":"1.0.0","type":"module","exports":"./index.mjs"}"#,
        ),
        ("package/index.mjs", "export const ok = 'from-cas';\n"),
    ] {
        let bytes = body.as_bytes();
        tar_buf.extend_from_slice(&tar_header(name, bytes.len()));
        tar_buf.extend_from_slice(bytes);
        let pad = (512 - (bytes.len() % 512)) % 512;
        tar_buf.resize(tar_buf.len() + pad, 0);
    }
    tar_buf.resize(tar_buf.len() + 1024, 0);
    let mut gz = GzEncoder::new(Vec::new(), Compression::default());
    gz.write_all(&tar_buf).expect("write tar");
    let tgz = gz.finish().expect("finish gzip");
    let sri = format!("sha512-{}", BASE64_STANDARD.encode(Sha512::digest(&tgz)));

    let xdg_cache = tempfile::tempdir().expect("xdg cache");
    let home = tempfile::tempdir().expect("home");
    let cas = CasStore::new(xdg_cache.path().join("vaeljs").join("packages"));
    let tree = TarballIngestor::new(cas, NpmLimits::default())
        .ingest(DEFAULT_REGISTRY_ORIGIN, &sri, &tgz)
        .expect("ingest")
        .tree_sha256;

    let project = tempfile::tempdir().expect("project");
    let mut lock = Lockfile::new();
    lock.specifiers.insert(
        "cached-pkg@^1.0.0".to_owned(),
        "cached-pkg@1.0.0".to_owned(),
    );
    lock.packages.insert(
        "cached-pkg@1.0.0".to_owned(),
        LockedPackage {
            version: "1.0.0".to_owned(),
            integrity: sri,
            tree_sha256: Some(tree),
            tarball_url: "https://registry.npmjs.org/cached-pkg/-/1.0.0.tgz".to_owned(),
            dependencies: BTreeMap::new(),
        },
    );
    lock.write_atomic(&project.path().join("vael.lock"))
        .expect("write lock");
    write(
        &project,
        ".npmrc",
        "registry=https://evil.test/\n//evil.test/:_authToken=${VAEL_SECRET_SENTINEL}\n",
    );
    write(
        &project,
        "main.mjs",
        "import { ok } from 'npm:cached-pkg@^1.0.0'; console.log(ok);\n",
    );

    let blocked = Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
        .current_dir(project.path())
        .env("HOME", home.path())
        .env("XDG_CACHE_HOME", xdg_cache.path())
        .env("VAEL_SECRET_SENTINEL", "top_secret_token")
        .args(["--offline", "--frozen-lockfile", "main.mjs"])
        .output()
        .expect("spawn vjs-lite");
    assert_eq!(
        blocked.status.code(),
        Some(1),
        "stderr: {}",
        stderr(&blocked)
    );
    assert!(
        stderr(&blocked).contains("project .npmrc"),
        "stderr: {}",
        stderr(&blocked)
    );
    assert!(!stderr(&blocked).contains("top_secret_token"));

    let skipped = Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
        .current_dir(project.path())
        .env("HOME", home.path())
        .env("XDG_CACHE_HOME", xdg_cache.path())
        .env("VAEL_SECRET_SENTINEL", "top_secret_token")
        .args([
            "--allow-all",
            "--no-config",
            "--offline",
            "--frozen-lockfile",
            "main.mjs",
        ])
        .output()
        .expect("spawn vjs-lite --no-config");
    assert_eq!(
        skipped.status.code(),
        Some(0),
        "stderr: {}",
        stderr(&skipped)
    );
    assert_eq!(stdout(&skipped), "from-cas\n");
}

#[cfg(not(feature = "remote"))]
#[test]
fn no_default_features_cli_rejects_remote_and_npm_flags() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(&dir, "main.js", "console.log('hi');\n");
    let main_path = dir.path().join("main.js");

    for (flag, expected) in [
        (
            "--allow-remote",
            "requires `vaeljs-lite` built with the `remote` feature",
        ),
        (
            "--no-npm",
            "requires `vaeljs-lite` built with the `npm` feature",
        ),
        (
            "--frozen-lockfile",
            "requires `vaeljs-lite` built with the `npm` feature",
        ),
        (
            "--offline",
            "requires `vaeljs-lite` built with the `npm` feature",
        ),
    ] {
        let out = run(&[std::ffi::OsStr::new(flag), main_path.as_os_str()]);
        assert_eq!(out.status.code(), Some(2), "{flag}: {}", stderr(&out));
        assert!(stderr(&out).contains(expected), "{flag}: {}", stderr(&out));
    }

    let url_out = run(&[std::ffi::OsStr::new("https://example.test/mod.js")]);
    assert_eq!(url_out.status.code(), Some(2));
    assert!(
        stderr(&url_out).contains("requires `vaeljs-lite` built with the `remote` feature"),
        "{}",
        stderr(&url_out)
    );

    let help = run(&[std::ffi::OsStr::new("--help")]);
    assert_eq!(help.status.code(), Some(0), "{}", stderr(&help));
    let text = stdout(&help);
    assert!(
        !text.contains("add <specifier>"),
        "slim help must omit add without remote+npm: {text}"
    );
    assert!(
        !text.contains("install —"),
        "slim help must omit install without remote+npm: {text}"
    );
}

#[cfg(feature = "vael-ansi")]
#[test]
fn cli_ansi_detects_color_level_from_env() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(
        &dir,
        "ansi.js",
        r#"
import { detectColorLevel, isColorEnabled, red, stripAnsi } from "vael:ansi";
console.log(`${detectColorLevel()}:${isColorEnabled()}:${stripAnsi(red("ok"))}`);
"#,
    );
    let file = dir.path().join("ansi.js");

    let forced_truecolor = Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
        .env("FORCE_COLOR", "3")
        .env_remove("NO_COLOR")
        .arg("--allow-all")
        .arg(&file)
        .output()
        .expect("run ansi.js with FORCE_COLOR=3");
    assert!(
        forced_truecolor.status.success(),
        "{}",
        stderr(&forced_truecolor)
    );
    assert_eq!(stdout(&forced_truecolor), "3:true:ok\n");

    let no_color = Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
        .env_remove("FORCE_COLOR")
        .env("NO_COLOR", "1")
        .arg("--allow-all")
        .arg(&file)
        .output()
        .expect("run ansi.js with NO_COLOR=1");
    assert!(no_color.status.success(), "{}", stderr(&no_color));
    assert_eq!(stdout(&no_color), "0:false:ok\n");
}

#[cfg(feature = "vael-fmt")]
#[test]
fn cli_fmt_writes_raw_stdout_for_printf_print_echo_echof() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(
        &dir,
        "fmt.js",
        r#"
import { echo, echof, print, printf, sprintf } from "vael:fmt";
import { format as formatBytes } from "vael:fmt/bytes";
import { format as formatDuration } from "vael:fmt/duration";
import { inspect } from "vael:fmt/inspect";
import { stripAnsiCode } from "vael:fmt/strip-ansi-code";

printf("a=%d|", 1);
print("b=", 2, "|");
echo("c", 3);
echof("d=%s|%s|%s|%s", formatBytes(1024, { binary: true }), formatDuration(1500, { ignoreZero: true }), inspect({ x: 1 }), stripAnsiCode("\x1b[31mhi\x1b[0m"));
if (sprintf("%s", "ok") !== "ok") throw new Error("sprintf mismatch");
"#,
    );
    let file = dir.path().join("fmt.js");

    let out = run(&[file.as_os_str()]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stdout(&out), "a=1|b=2|c 3\nd=1 kiB|1s 500ms|{ x: 1 }|hi\n");
    assert_eq!(stderr(&out), "");
}

#[cfg(feature = "vael-archive")]
#[test]
fn cli_runs_m5_os_archive_acl_and_blake_modules() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(
        &dir,
        "m5.js",
        r#"
import { release } from "vael:os/release";
import { tempDir } from "vael:os/dirs";
import { packBytesSync, unpackBytesSync } from "vael:archive";
import { capabilities } from "vael:fs/acl";
import { blake3 } from "vael:crypto";

const rel = release();
const packed = packBytesSync([{ path: "hi.txt", data: "m5" }], { format: "zip" });
const unpacked = unpackBytesSync(packed);
const caps = capabilities();
const digest = blake3("m5");
console.log(`${typeof rel.id}:${tempDir().length > 0}:${unpacked[0].path}:${typeof caps.platform}:${digest.length}`);
"#,
    );
    let file = dir.path().join("m5.js");

    let out = run(&["--allow-all".as_ref(), file.as_os_str()]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stdout(&out), "string:true:hi.txt:string:32\n");
    assert_eq!(stderr(&out), "");
}

fn run_in(dir: &std::path::Path, args: &[&str]) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_vjs-lite"));
    command.current_dir(dir).env_remove("VAELJS_ALLOW_REMOTE");
    command.args(args);
    command.output().expect("run vaeljs-lite")
}

#[test]
fn eval_runs_esm_typescript_and_top_level_await() {
    let dir = tempfile::tempdir().expect("temp dir");

    let js = run_in(dir.path(), &["-e", "console.log(1 + 1);"]);
    assert_eq!(js.status.code(), Some(0), "{}", stderr(&js));
    assert_eq!(stdout(&js), "2\n");

    let ts = run_in(
        dir.path(),
        &["--eval", "const n: number = 42; console.log(n);"],
    );
    assert_eq!(ts.status.code(), Some(0), "{}", stderr(&ts));
    assert_eq!(stdout(&ts), "42\n");

    let equals = run_in(dir.path(), &["--eval=console.log('eq')"]);
    assert_eq!(equals.status.code(), Some(0), "{}", stderr(&equals));
    assert_eq!(stdout(&equals), "eq\n");

    let awaited = run_in(
        dir.path(),
        &["-e", "const n = await Promise.resolve(7); console.log(n);"],
    );
    assert_eq!(awaited.status.code(), Some(0), "{}", stderr(&awaited));
    assert_eq!(stdout(&awaited), "7\n");
}

#[test]
fn eval_anchors_relative_imports_and_import_meta_to_cwd() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(&dir, "helper.vjs", "export const value = 7;\n");
    let output = run_in(
        dir.path(),
        &[
            "--allow-all",
            "-e",
            "import { value } from './helper.vjs'; console.log(value); console.log(import.meta.url);",
        ],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let text = stdout(&output);
    assert!(text.starts_with("7\n"), "{text}");
    assert!(text.contains("[eval].vts"), "{text}");
}

#[test]
fn eval_discovers_manifest_and_honors_flags_on_either_side() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(
        &dir,
        "vael.jsonc",
        r#"{ "name": "@demo/app", "imports": { "greet": "./greet.js" } }"#,
    );
    write(&dir, "greet.js", "export const greet = 'hi';\n");
    let code = "import { greet } from 'greet'; console.log(greet);";

    let found = run_in(dir.path(), &["--allow-all", "-e", code]);
    assert_eq!(found.status.code(), Some(0), "{}", stderr(&found));
    assert_eq!(stdout(&found), "hi\n");

    for args in [
        ["--no-config", "-e", code].as_slice(),
        ["-e", code, "--no-config"].as_slice(),
    ] {
        let disabled = run_in(dir.path(), args);
        assert_ne!(
            disabled.status.code(),
            Some(0),
            "{args:?}: {}",
            stderr(&disabled)
        );
    }

    #[cfg(feature = "node-compat")]
    {
        for args in [
            ["--no-node-compat", "-e", "import 'node:path';"].as_slice(),
            ["-e", "import 'node:path';", "--no-node-compat"].as_slice(),
        ] {
            let disabled = run_in(dir.path(), args);
            assert_ne!(
                disabled.status.code(),
                Some(0),
                "{args:?}: {}",
                stderr(&disabled)
            );
        }
    }
}

#[test]
fn eval_rejects_missing_duplicate_file_and_subcommand() {
    for args in [
        ["-e"].as_slice(),
        ["--eval"].as_slice(),
        ["-e", "1", "foo.js"].as_slice(),
        ["-e", "1", "test", "a.js"].as_slice(),
        ["-e", "1", "types"].as_slice(),
        ["-e", "1", "--eval", "2"].as_slice(),
    ] {
        let output = run_in(std::path::Path::new("."), args);
        assert_eq!(
            output.status.code(),
            Some(2),
            "{args:?}: {}",
            stderr(&output)
        );
    }
}

#[test]
#[cfg(all(feature = "vael-env", feature = "node-compat"))]
fn inline_env_reaches_vael_env_process_and_a_child() {
    let dir = tempfile::tempdir().expect("temp dir");
    let code = r#"
import { get } from "vael:os/env";
import process from "node:process";
import { spawnSync } from "node:child_process";
if (get("MY_VAR") !== "from-inline") process.exit(2);
if (process.env.MY_VAR !== "from-inline") process.exit(3);
const child = spawnSync(process.execPath, ["--allow-all", "-e", "import { get } from 'vael:os/env'; import process from 'node:process'; if (get('MY_VAR') !== 'from-inline' || process.env.MY_VAR !== 'from-inline') process.exit(4);"], { encoding: "utf8" });
if (child.error) {
  console.error(String(child.error));
  process.exit(6);
}
if (child.status !== 0) {
  console.error(child.stderr || "");
  process.exit(child.status ?? 5);
}
console.log("child-ok");
"#;
    let output = run_in(
        dir.path(),
        &["MY_VAR=from-inline", "--allow-all", "-e", code],
    );
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(stdout(&output), "child-ok\n");

    let values = run_in(
        dir.path(),
        &[
            "FOO=1",
            "FOO=a=b=c",
            "BAR=hello world",
            "BAZ=",
            "--allow-all",
            "-e",
            "import { get } from 'vael:os/env'; console.log(JSON.stringify(get('FOO'))); console.log(JSON.stringify(get('BAR'))); console.log(JSON.stringify(get('BAZ')));",
        ],
    );
    assert_eq!(values.status.code(), Some(0), "{}", stderr(&values));
    assert_eq!(stdout(&values), "\"a=b=c\"\n\"hello world\"\n\"\"\n");

    write(
        &dir,
        "env.test.js",
        "import test from \"vael:test\";\nimport { get } from \"vael:os/env\";\ntest(\"sees inline env\", () => { if (get(\"A\") !== \"1\" || get(\"B\") !== \"2\") throw new Error(\"missing\"); });\n",
    );
    let test_file = dir.path().join("env.test.js");
    let test_out = Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
        .current_dir(dir.path())
        .env_remove("VAELJS_ALLOW_REMOTE")
        .args([
            "A=1",
            "B=2",
            "--allow-all",
            "test",
            test_file.to_str().unwrap(),
        ])
        .output()
        .expect("run vaeljs-lite");
    assert_eq!(test_out.status.code(), Some(0), "{}", stderr(&test_out));
    assert!(
        stdout(&test_out).contains("ok 1 - sees inline env"),
        "{}",
        stdout(&test_out)
    );
}

#[test]
#[cfg(feature = "remote")]
fn inline_env_overrides_allow_remote_before_resolution() {
    let enabled = Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
        .env_remove("VAELJS_ALLOW_REMOTE")
        .args(["VAELJS_ALLOW_REMOTE=1", "gh:acme/widgets@v1"])
        .output()
        .expect("run vaeljs-lite");
    assert_eq!(enabled.status.code(), Some(2));
    let enabled_err = stderr(&enabled);
    assert!(
        enabled_err.contains("GitHub specifier is invalid") || enabled_err.contains("invalid"),
        "{enabled_err}"
    );
    assert!(!enabled_err.contains("disabled"), "{enabled_err}");

    let overridden = Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
        .env("VAELJS_ALLOW_REMOTE", "1")
        .args(["VAELJS_ALLOW_REMOTE=0", "gh:acme/widgets@v1"])
        .output()
        .expect("run vaeljs-lite");
    assert_eq!(overridden.status.code(), Some(2));
    assert!(
        stderr(&overridden).contains("disabled"),
        "{}",
        stderr(&overridden)
    );
}

#[test]
fn inline_env_does_not_capture_path_like_arguments() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(&dir, "a=b.vjs", "console.log('file');\n");
    write(&dir, "123=x.vjs", "console.log('digits');\n");

    let dotted = run_in(dir.path(), &["./a=b.vjs"]);
    assert_eq!(dotted.status.code(), Some(0), "{}", stderr(&dotted));
    assert_eq!(stdout(&dotted), "file\n");

    let digits = run_in(dir.path(), &["123=x.vjs"]);
    assert_eq!(digits.status.code(), Some(0), "{}", stderr(&digits));
    assert_eq!(stdout(&digits), "digits\n");
}

#[test]
fn help_is_concise_and_documents_eval_and_inline_env() {
    let help = run(&[std::ffi::OsStr::new("--help")]);
    assert!(help.status.success());
    let text = stdout(&help);
    assert!(text.lines().count() < 80, "{}", text.lines().count());
    for expected in [
        "-e, --eval <code>",
        "KEY=VALUE",
        "https://vaeljs.com/cli/commands/",
        "Examples:",
        "vjs-lite ./app.vts",
        "tasks [name] [args...]",
    ] {
        assert!(text.contains(expected), "missing {expected:?}: {text}");
    }
    #[cfg(all(feature = "remote", feature = "npm"))]
    {
        assert!(text.contains("add <specifier>... — add a package and update vael.lock"));
        assert!(text.contains("install — cache declared dependencies (does not prune; alias: i)"));
        assert!(
            text.contains("remove <package>... — remove a package and prune vael.lock (alias: rm)")
        );
    }
    #[cfg(not(all(feature = "remote", feature = "npm")))]
    {
        assert!(!text.contains("add <specifier>"), "{text}");
        assert!(!text.contains("install —"), "{text}");
    }
}

fn write_tasks(dir: &std::path::Path, tasks: &str) {
    fs::write(
        dir.join("vael.jsonc"),
        format!(r#"{{"name":"@scope/pkg","tasks":{tasks}}}"#),
    )
    .expect("write manifest");
}

fn run_tasks(dir: &std::path::Path, args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
        .current_dir(dir)
        .env_remove("VAELJS_ALLOW_REMOTE")
        .env_remove("VAEL_BIN")
        .env_remove("VAEL_TASK_MARKER")
        .args(args)
        .output()
        .expect("run vaeljs-lite")
}

#[test]
fn tasks_list_is_sorted_sanitized_and_hides_commands() {
    let dir = tempfile::tempdir().expect("temp dir");
    write_tasks(
        dir.path(),
        r#"{
            "zeta": "echo secret-command-zeta",
            "alpha": {"command":"echo secret-command-alpha","description":"line\nbreak\ttab"},
            "mid": {"command":"echo secret-command-mid","description":"plain"}
        }"#,
    );
    let listed = run_tasks(dir.path(), &["tasks"]);
    assert_eq!(listed.status.code(), Some(0), "{}", stderr(&listed));
    assert_eq!(stdout(&listed), "alpha\tline break tab\nmid\tplain\nzeta\n");
    assert!(!stdout(&listed).contains("secret-command"));

    let help = run_tasks(dir.path(), &["SECRET=leak", "tasks", "--help"]);
    assert_eq!(help.status.code(), Some(0), "{}", stderr(&help));
    assert!(stdout(&help).contains("Usage:"));
    assert!(!stdout(&help).contains("leak"));
    assert!(!stderr(&help).contains("leak"));
}

#[test]
fn tasks_list_distinguishes_an_empty_map_from_a_missing_manifest() {
    let empty = tempfile::tempdir().expect("temp dir");
    write_tasks(empty.path(), "{}");
    let listed = run_tasks(empty.path(), &["tasks"]);
    assert_eq!(listed.status.code(), Some(0), "{}", stderr(&listed));
    assert_eq!(stdout(&listed), "");

    let missing = tempfile::tempdir().expect("temp dir");
    let none = run_tasks(missing.path(), &["tasks"]);
    assert_eq!(none.status.code(), Some(2));
    assert!(
        stderr(&none).contains("no vaeljs.jsonc, vaeljs.json, vael.jsonc, or vael.json found"),
        "{}",
        stderr(&none)
    );

    let disabled = run_tasks(empty.path(), &["tasks", "--no-config"]);
    assert_eq!(disabled.status.code(), Some(2));
    assert!(
        stderr(&disabled).contains("--no-config"),
        "{}",
        stderr(&disabled)
    );
}

#[test]
fn task_shorthand_loses_to_files_builtins_and_no_config() {
    let dir = tempfile::tempdir().expect("temp dir");
    write_tasks(
        dir.path(),
        r#"{
            "build": "echo TASK",
            "test": "echo TASK-TEST",
            "plain": "echo TASK-PLAIN",
            "dirtask": "echo TASK-DIR"
        }"#,
    );
    write(&dir, "build.vjs", "console.log('file-ext');\n");
    write(&dir, "plain", "console.log('plain-file');\n");
    write(&dir, "test", "console.log('file-test');\n");
    fs::create_dir(dir.path().join("dirtask")).expect("directory");

    assert_eq!(stdout(&run_tasks(dir.path(), &["build.vjs"])), "file-ext\n");
    assert_eq!(
        stdout(&run_tasks(dir.path(), &["./build.vjs"])),
        "file-ext\n"
    );
    #[cfg(feature = "vael-env")]
    {
        write(
            &dir,
            "env-file.vjs",
            "import { get } from 'vael:os/env'; console.log(get('ENV'));\n",
        );
        let with_env = run_tasks(dir.path(), &["ENV=prod", "--allow-all", "./env-file.vjs"]);
        assert_eq!(with_env.status.code(), Some(0), "{}", stderr(&with_env));
        assert_eq!(stdout(&with_env), "prod\n");
    }
    let shorthand = run_tasks(dir.path(), &["build"]);
    assert_eq!(shorthand.status.code(), Some(0), "{}", stderr(&shorthand));
    assert_eq!(stdout(&shorthand), "TASK\n");

    let file_wins = run_tasks(dir.path(), &["plain"]);
    assert_eq!(file_wins.status.code(), Some(0), "{}", stderr(&file_wins));
    assert_eq!(stdout(&file_wins), "plain-file\n");
    assert_eq!(
        stdout(&run_tasks(dir.path(), &["tasks", "plain"])),
        "TASK-PLAIN\n"
    );
    assert_eq!(stdout(&run_tasks(dir.path(), &["dirtask"])), "TASK-DIR\n");

    let builtin = run_tasks(dir.path(), &["test"]);
    assert_eq!(builtin.status.code(), Some(2));
    assert!(
        stderr(&builtin).contains("no test files"),
        "{}",
        stderr(&builtin)
    );
    assert_eq!(
        stdout(&run_tasks(dir.path(), &["tasks", "test"])),
        "TASK-TEST\n"
    );
    assert_eq!(
        stdout(&run_tasks(dir.path(), &["--", "test"])),
        "file-test\n"
    );

    let no_config = run_tasks(dir.path(), &["--no-config", "build"]);
    assert_eq!(no_config.status.code(), Some(2));
    assert!(!stdout(&no_config).contains("TASK"));

    for (args, needle) in [
        (
            ["add"].as_slice(),
            if cfg!(all(feature = "remote", feature = "npm")) {
                "`add` requires at least one package specifier"
            } else {
                "`add` requires vjs-lite built with the remote feature"
            },
        ),
        (
            ["install"].as_slice(),
            if cfg!(all(feature = "remote", feature = "npm")) {
                "nothing to install"
            } else {
                "`install` requires vjs-lite built with the remote feature"
            },
        ),
        (["lsp"].as_slice(), "`lsp` is not available in vjs-lite"),
        (["db"].as_slice(), "`db` is not available in vjs-lite"),
    ] {
        let output = run_tasks(dir.path(), args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(
            stderr(&output).contains(needle),
            "{args:?} {}",
            stderr(&output)
        );
    }

    let rejected = run_tasks(dir.path(), &["--no-node-compat", "build"]);
    assert_eq!(rejected.status.code(), Some(2), "{}", stderr(&rejected));
    assert!(!stdout(&rejected).contains("TASK"));
}

#[cfg(unix)]
#[test]
fn a_symlink_to_a_regular_file_beats_task_shorthand() {
    let dir = tempfile::tempdir().expect("temp dir");
    write_tasks(dir.path(), r#"{"build":"echo TASK"}"#);
    write(&dir, "real.vjs", "console.log('sym-file');\n");
    std::os::unix::fs::symlink(dir.path().join("real.vjs"), dir.path().join("build"))
        .expect("symlink");
    assert_eq!(stdout(&run_tasks(dir.path(), &["build"])), "sym-file\n");
    assert_eq!(
        stdout(&run_tasks(dir.path(), &["tasks", "build"])),
        "TASK\n"
    );
}

#[test]
fn tasks_run_script_features_dependencies_and_exit_codes() {
    let dir = tempfile::tempdir().expect("temp dir");
    write_tasks(
        dir.path(),
        r#"{
            "pipe": "FOO=bar echo \"$FOO\" | cat && echo ok || echo bad",
            "fail": "false && echo ok || echo bad",
            "code7": "exit 7",
            "code2": "exit 2",
            "dep": "echo dep:$VAEL_TASK_MARKER",
            "build": {"command":"echo build:$1:$VAEL_TASK_MARKER","dependencies":["dep"]},
            "bad": "exit 7",
            "after": {"command":"echo after > ran.txt","dependencies":["bad"]},
            "loop": {"command":"echo ran > cycled.txt","dependencies":["loop"]},
            "gone": {"command":"echo ran > missing.txt","dependencies":["missing"]}
        }"#,
    );
    let root = dir.path();
    let pipe = run_tasks(root, &["pipe"]);
    assert_eq!(pipe.status.code(), Some(0), "{}", stderr(&pipe));
    assert_eq!(stdout(&pipe), "bar\nok\n");
    let fail = run_tasks(root, &["fail"]);
    assert_eq!(stdout(&fail), "bad\n", "{}", stderr(&fail));
    assert_eq!(run_tasks(root, &["code7"]).status.code(), Some(7));
    assert_eq!(run_tasks(root, &["code2"]).status.code(), Some(2));

    let args = run_tasks(root, &["build", "--watch"]);
    assert_eq!(stdout(&args), "dep:\nbuild:--watch:\n", "{}", stderr(&args));
    for argv in [
        ["VAEL_TASK_MARKER=prod", "build", "--watch"].as_slice(),
        ["VAEL_TASK_MARKER=prod", "tasks", "build", "--watch"].as_slice(),
        ["tasks", "VAEL_TASK_MARKER=prod", "build", "--watch"].as_slice(),
    ] {
        let output = run_tasks(root, argv);
        assert_eq!(
            stdout(&output),
            "dep:prod\nbuild:--watch:prod\n",
            "{argv:?} {}",
            stderr(&output)
        );
    }
    assert_eq!(run_tasks(root, &["after"]).status.code(), Some(7));
    assert!(!root.join("ran.txt").exists());
    let cycle = run_tasks(root, &["loop"]);
    assert_eq!(cycle.status.code(), Some(2));
    assert!(
        stderr(&cycle).contains("task dependency cycle"),
        "{}",
        stderr(&cycle)
    );
    assert!(!root.join("cycled.txt").exists());
    let missing = run_tasks(root, &["gone"]);
    assert!(
        stderr(&missing).contains("depends on missing task"),
        "{}",
        stderr(&missing)
    );
    assert!(!root.join("missing.txt").exists());
    assert!(stderr(&run_tasks(root, &["tasks", "nope"])).contains("no task 'nope'"));
}

#[test]
fn task_templates_stay_literal_and_cwd_stays_inside_the_manifest() {
    let dir = tempfile::tempdir().expect("temp dir");
    fs::create_dir(dir.path().join("sub")).expect("subdir");
    write_tasks(
        dir.path(),
        r#"{
            "tmpl": "echo '{{ index .args 0 }}' \"$1\"",
            "inside": {"command":"echo ran > marker.txt","cwd":"sub"}
        }"#,
    );
    let rendered = run_tasks(dir.path(), &["tmpl", "$(echo pwned)"]);
    assert_eq!(rendered.status.code(), Some(0), "{}", stderr(&rendered));
    let text = stdout(&rendered);
    assert!(text.contains("{{"), "{text}");
    assert!(text.contains("$(echo pwned)"), "{text}");
    let inside = run_tasks(dir.path(), &["inside"]);
    assert_eq!(inside.status.code(), Some(0), "{}", stderr(&inside));
    assert!(dir.path().join("sub/marker.txt").is_file());
    assert!(!dir.path().join("marker.txt").exists());

    #[cfg(unix)]
    {
        let outside = tempfile::tempdir().expect("outside");
        std::os::unix::fs::symlink(outside.path(), dir.path().join("link")).expect("symlink");
        write_tasks(
            dir.path(),
            r#"{"escape":{"command":"echo ran > leaked.txt","cwd":"link"}}"#,
        );
        let escaped = run_tasks(dir.path(), &["escape"]);
        assert_eq!(escaped.status.code(), Some(2), "{}", stderr(&escaped));
        assert!(!outside.path().join("leaked.txt").exists());
    }
}

#[test]
fn explicit_config_and_a_member_manifest_do_not_inherit_tasks() {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = dir.path();
    fs::create_dir(root.join("child")).expect("child");
    fs::create_dir(root.join("member")).expect("member");
    fs::write(
        root.join("vael.jsonc"),
        r#"{"name":"@scope/root","workspaces":["member"],"tasks":{"root":"echo from-root > marker.txt","build":"echo from-config > marker.txt"}}"#,
    )
    .expect("root manifest");
    fs::write(
        root.join("member/vael.jsonc"),
        r#"{"name":"@scope/member","tasks":{"member":"echo from-member"}}"#,
    )
    .expect("member manifest");
    let configured = run_tasks(&root.join("child"), &["--config", "../vael.jsonc", "build"]);
    assert_eq!(configured.status.code(), Some(0), "{}", stderr(&configured));
    assert!(root.join("marker.txt").is_file());
    assert!(!root.join("child/marker.txt").exists());
    assert_eq!(
        stdout(&run_tasks(&root.join("member"), &["member"])),
        "from-member\n"
    );
    let not_root = run_tasks(&root.join("member"), &["root"]);
    assert_ne!(not_root.status.code(), Some(0));
    assert!(!stdout(&not_root).contains("from-root"));
}

#[test]
fn a_task_can_invoke_vjs_lite_when_its_directory_is_not_on_path() {
    let dir = tempfile::tempdir().expect("temp dir");
    write_tasks(
        dir.path(),
        r#"{"build":"vjs-lite -e \"console.log('from-task')\""}"#,
    );
    let bin = std::path::PathBuf::from(env!("CARGO_BIN_EXE_vjs-lite"));
    let bin_dir = bin.parent().expect("bin dir");
    let inherited = std::env::var_os("PATH").unwrap_or_default();
    let filtered: Vec<std::path::PathBuf> = std::env::split_paths(&inherited)
        .filter(|entry| entry != bin_dir)
        .collect();
    let path = std::env::join_paths(&filtered).expect("path");
    let output = Command::new(&bin)
        .current_dir(dir.path())
        .env_remove("VAELJS_ALLOW_REMOTE")
        .env_remove("VAEL_BIN")
        .env("PATH", &path)
        .args(["build"])
        .output()
        .expect("run vaeljs-lite");
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    assert_eq!(stdout(&output), "from-task\n");
}

#[test]
fn discovers_vael_json_for_run_tasks_and_package_scripts() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(
        &dir,
        "vael.json",
        r#"{
            "name": "@demo/json",
            "imports": { "greet": "./lib.js" },
            "tasks": { "hello": "echo FROM-VAEL", "build": "echo VAEL-WINS" }
        }"#,
    );
    write(&dir, "lib.js", "export const greet = \"hi\";\n");
    write(
        &dir,
        "src/main.js",
        "import { greet } from \"greet\";\nconsole.log(greet);\n",
    );
    write(
        &dir,
        "src/greet.test.js",
        "import test from \"vael:test\";\nimport { greet } from \"greet\";\ntest(\"vael.json import\", () => {\n  if (greet !== \"hi\") throw new Error(\"bad\");\n});\n",
    );
    write(
        &dir,
        "package.json",
        r#"{
            "name": "cli-app",
            "scripts": {
                "hello": "echo FROM-PKG",
                "build": "echo PKG-LOSES",
                "greet": "echo FROM-PKG",
                "test": "echo SCRIPT-TEST",
                "tasks": "echo SCRIPT-TASKS",
                "types": "echo SCRIPT-TYPES"
            }
        }"#,
    );

    let ran = run_in(dir.path(), &["--allow-all", "src/main.js"]);
    assert_eq!(ran.status.code(), Some(0), "{}", stderr(&ran));
    assert_eq!(stdout(&ran), "hi\n");
    let tested = run_in(dir.path(), &["--allow-all", "test", "src/greet.test.js"]);
    assert_eq!(tested.status.code(), Some(0), "{}", stderr(&tested));
    assert!(
        stdout(&tested).contains("ok 1 - vael.json import"),
        "{}",
        stdout(&tested)
    );

    let listed = run_tasks(dir.path(), &["tasks"]);
    assert_eq!(listed.status.code(), Some(0), "{}", stderr(&listed));
    assert!(
        stdout(&listed).contains("from package.json"),
        "{}",
        stdout(&listed)
    );
    assert!(!stdout(&listed).contains("echo"), "{}", stdout(&listed));
    let shorthand = run_tasks(dir.path(), &["hello"]);
    assert_eq!(stdout(&shorthand), "FROM-VAEL\n", "{}", stderr(&shorthand));
    let via_tasks = run_tasks(dir.path(), &["tasks", "hello"]);
    assert_eq!(stdout(&via_tasks), "FROM-VAEL\n", "{}", stderr(&via_tasks));
    let pkg = run_tasks(dir.path(), &["greet"]);
    assert_eq!(stdout(&pkg), "FROM-PKG\n", "{}", stderr(&pkg));
    let pkg_tasks = run_tasks(dir.path(), &["tasks", "greet"]);
    assert_eq!(stdout(&pkg_tasks), "FROM-PKG\n", "{}", stderr(&pkg_tasks));
    let builtin = run_tasks(dir.path(), &["test"]);
    assert!(!stdout(&builtin).contains("SCRIPT-TEST"));
    let types = run_tasks(dir.path(), &["types", "--help"]);
    assert_eq!(types.status.code(), Some(0), "{}", stderr(&types));
    assert!(!stdout(&types).contains("SCRIPT-TYPES"));

    let only = tempfile::tempdir().expect("temp dir");
    write(
        &only,
        "package.json",
        r#"{"name":"only-pkg","scripts":{"hello":"echo FROM-PKG"}}"#,
    );
    let only_list = run_tasks(only.path(), &["tasks"]);
    assert_eq!(
        stdout(&only_list),
        "hello\tfrom package.json\n",
        "{}",
        stderr(&only_list)
    );
    let only_run = run_tasks(only.path(), &["hello"]);
    assert_eq!(stdout(&only_run), "FROM-PKG\n", "{}", stderr(&only_run));
}

#[cfg(all(feature = "remote", feature = "npm"))]
fn seed_hello_lock(cache_root: &std::path::Path) -> vaeljs_npm::Lockfile {
    use sha2::Digest as _;
    use std::collections::BTreeMap;
    use std::io::Write as _;
    use vaeljs_npm::{
        CasStore, DEFAULT_REGISTRY_ORIGIN, LockedPackage, Lockfile, NpmLimits, TarballIngestor,
    };

    let pkg_json = r#"{"name":"hello-vael","version":"1.0.0","type":"module","exports":"./index.mjs","scripts":{"install":"touch proof","preinstall":"echo no"}}"#;
    let index = "export const value = 7;\n";
    let mut tar = Vec::new();
    for (rel, body) in [("package.json", pkg_json), ("index.mjs", index)] {
        let name = format!("package/{rel}");
        let bytes = body.as_bytes();
        let mut header = [0u8; 512];
        header[..name.len()].copy_from_slice(name.as_bytes());
        header[100..108].copy_from_slice(b"0000644\0");
        header[108..116].copy_from_slice(b"0000000\0");
        header[116..124].copy_from_slice(b"0000000\0");
        header[124..136].copy_from_slice(format!("{:011o}\0", bytes.len()).as_bytes());
        header[136..148].copy_from_slice(b"00000000000\0");
        header[148..156].copy_from_slice(b"        ");
        header[156] = b'0';
        header[257..263].copy_from_slice(b"ustar\0");
        header[263..265].copy_from_slice(b"00");
        let sum: u32 = header.iter().map(|byte| u32::from(*byte)).sum();
        header[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        tar.extend_from_slice(&header);
        tar.extend_from_slice(bytes);
        let pad = (512 - (bytes.len() % 512)) % 512;
        tar.resize(tar.len() + pad, 0);
    }
    tar.resize(tar.len() + 1024, 0);
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(&tar).unwrap();
    let tgz = gz.finish().unwrap();
    let sri = format!(
        "sha512-{}",
        base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            sha2::Sha512::digest(&tgz)
        )
    );
    let tree = TarballIngestor::new(CasStore::new(cache_root), NpmLimits::default())
        .ingest(DEFAULT_REGISTRY_ORIGIN, &sri, &tgz)
        .expect("ingest hello-vael")
        .tree_sha256;
    let mut lock = Lockfile::new();
    lock.specifiers
        .insert("hello-vael@1.0.0".to_owned(), "hello-vael@1.0.0".to_owned());
    lock.packages.insert(
        "hello-vael@1.0.0".to_owned(),
        LockedPackage {
            version: "1.0.0".to_owned(),
            integrity: sri,
            tree_sha256: Some(tree),
            tarball_url: "https://registry.npmjs.org/hello-vael/-/hello-vael-1.0.0.tgz".to_owned(),
            dependencies: BTreeMap::new(),
        },
    );
    lock
}

/// Builds the `hello-vael@1.0.0` tarball used by the live
/// local-registry test below. Returns `(tgz_bytes, sri_integrity)`.
#[cfg(all(feature = "remote", feature = "npm"))]
fn hello_vael_tgz() -> (Vec<u8>, String) {
    use sha2::Digest as _;
    use std::io::Write as _;

    let pkg_json =
        r#"{"name":"hello-vael","version":"1.0.0","type":"module","exports":"./index.mjs"}"#;
    let index = "export const value = 7;\n";
    let mut tar = Vec::new();
    for (rel, body) in [("package.json", pkg_json), ("index.mjs", index)] {
        let name = format!("package/{rel}");
        let bytes = body.as_bytes();
        let mut header = [0u8; 512];
        header[..name.len()].copy_from_slice(name.as_bytes());
        header[100..108].copy_from_slice(b"0000644\0");
        header[108..116].copy_from_slice(b"0000000\0");
        header[116..124].copy_from_slice(b"0000000\0");
        header[124..136].copy_from_slice(format!("{:011o}\0", bytes.len()).as_bytes());
        header[136..148].copy_from_slice(b"00000000000\0");
        header[148..156].copy_from_slice(b"        ");
        header[156] = b'0';
        header[257..263].copy_from_slice(b"ustar\0");
        header[263..265].copy_from_slice(b"00");
        let sum: u32 = header.iter().map(|byte| u32::from(*byte)).sum();
        header[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        tar.extend_from_slice(&header);
        tar.extend_from_slice(bytes);
        let pad = (512 - (bytes.len() % 512)) % 512;
        tar.resize(tar.len() + pad, 0);
    }
    tar.resize(tar.len() + 1024, 0);
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(&tar).unwrap();
    let tgz = gz.finish().unwrap();
    let sri = format!(
        "sha512-{}",
        base64::Engine::encode(
            &base64::engine::general_purpose::STANDARD,
            sha2::Sha512::digest(&tgz)
        )
    );
    (tgz, sri)
}

/// Loopback HTTPS mock npm registry with an atomic hit counter
/// (Lite twin of the `vjs` suite helper): serves the packument,
/// the single-version document, and the tarball for
/// `hello-vael@1.0.0` over TLS with a self-signed `127.0.0.1`
/// cert, trusted by the CLI via the `.npmrc` `cafile`.
#[cfg(all(feature = "remote", feature = "npm"))]
struct LocalRegistry {
    port: u16,
    hits: std::sync::Arc<std::sync::atomic::AtomicUsize>,
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    handle: Option<std::thread::JoinHandle<()>>,
}

#[cfg(all(feature = "remote", feature = "npm"))]
impl LocalRegistry {
    fn hits(&self) -> usize {
        self.hits.load(std::sync::atomic::Ordering::Relaxed)
    }
}

#[cfg(all(feature = "remote", feature = "npm"))]
impl Drop for LocalRegistry {
    fn drop(&mut self) {
        self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
        let _ = std::net::TcpStream::connect(("127.0.0.1", self.port));
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

#[cfg(all(feature = "remote", feature = "npm"))]
fn start_local_registry(tarball: Vec<u8>, integrity: &str) -> (LocalRegistry, String) {
    use std::io::{Read as _, Write as _};
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

    let certified =
        rcgen::generate_simple_self_signed(vec!["127.0.0.1".to_string()]).expect("registry cert");
    let cert_pem = certified.cert.pem();
    let config = {
        #[allow(deprecated)]
        let provider = Arc::new(rustls::crypto::ring::default_provider());
        rustls::ServerConfig::builder_with_provider(provider)
    }
    .with_safe_default_protocol_versions()
    .expect("registry protocol versions")
    .with_no_client_auth()
    .with_single_cert(
        vec![rustls::pki_types::CertificateDer::from(
            certified.cert.der().to_vec(),
        )],
        rustls::pki_types::PrivateKeyDer::Pkcs8(rustls::pki_types::PrivatePkcs8KeyDer::from(
            certified.signing_key.serialize_der(),
        )),
    )
    .expect("registry server config");
    let config = Arc::new(config);
    let listener = std::net::TcpListener::bind(("127.0.0.1", 0)).expect("bind registry");
    let port = listener.local_addr().expect("registry addr").port();
    let tarball_url = format!("https://127.0.0.1:{port}/hello-vael/-/hello-vael-1.0.0.tgz");
    let dist = format!("{{\"tarball\":{tarball_url:?},\"integrity\":{integrity:?}}}");
    let tarball_url_1_2_0 = format!("https://127.0.0.1:{port}/hello-vael/-/hello-vael-1.2.0.tgz");
    let dist_1_2_0 = format!("{{\"tarball\":{tarball_url_1_2_0:?},\"integrity\":{integrity:?}}}");
    let audit_bulk: Vec<u8> = br#"{"hello-vael":[{"id":1001,"url":"https://example.test/adv/1001","title":"Bad thing","severity":"high","vulnerable_versions":"<1.0.1"}]}"#.to_vec();
    let osv_response: Vec<u8> =
        br#"{"results":[{"vulns":[{"id":"GHSA-test-1","modified":"2024-01-01T00:00:00Z"}]}]}"#
            .to_vec();
    let osv_detail: Vec<u8> =
        br#"{"id":"GHSA-test-1","summary":"test vuln","database_specific":{"severity":"HIGH"}}"#
            .to_vec();
    let packument = format!(
        "{{\"name\":\"hello-vael\",\"dist-tags\":{{\"latest\":\"1.2.0\"}},\"versions\":{{\"1.0.0\":{{\"name\":\"hello-vael\",\"version\":\"1.0.0\",\"dist\":{dist}}},\"1.2.0\":{{\"name\":\"hello-vael\",\"version\":\"1.2.0\",\"dist\":{dist_1_2_0}}}}}}}"
    )
    .into_bytes();
    let single =
        format!("{{\"name\":\"hello-vael\",\"version\":\"1.0.0\",\"dist\":{dist}}}").into_bytes();
    let hits = Arc::new(AtomicUsize::new(0));
    let stop = Arc::new(AtomicBool::new(false));
    let hits_thread = Arc::clone(&hits);
    let stop_thread = Arc::clone(&stop);
    let handle = std::thread::spawn(move || {
        for stream in listener.incoming() {
            if stop_thread.load(Ordering::Relaxed) {
                break;
            }
            let Ok(tcp) = stream else { continue };
            let _ = tcp.set_read_timeout(Some(std::time::Duration::from_secs(10)));
            let Ok(connection) = rustls::ServerConnection::new(config.clone()) else {
                continue;
            };
            let mut tls = rustls::StreamOwned::new(connection, tcp);
            let mut buf = Vec::new();
            let mut chunk = [0u8; 4096];
            while !buf.windows(4).any(|w| w == b"\r\n\r\n") && buf.len() < 65_536 {
                match tls.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => buf.extend_from_slice(&chunk[..n]),
                }
            }
            // Drain the request body (POSTs such as audit) before
            // responding, or unread TLS records can reset the reply.
            let header_end = buf
                .windows(4)
                .position(|w| w == b"\r\n\r\n")
                .map(|i| i + 4)
                .unwrap_or(buf.len());
            let content_length: usize = String::from_utf8_lossy(&buf[..header_end])
                .lines()
                .filter_map(|line| line.split_once(':'))
                .find(|(name, _)| name.trim().eq_ignore_ascii_case("content-length"))
                .and_then(|(_, value)| value.trim().parse().ok())
                .unwrap_or(0);
            while buf.len() < header_end.saturating_add(content_length) && buf.len() < 1_048_576 {
                match tls.read(&mut chunk) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => buf.extend_from_slice(&chunk[..n]),
                }
            }
            let request = String::from_utf8_lossy(&buf);
            let path = request
                .split_whitespace()
                .nth(1)
                .unwrap_or("")
                .split('?')
                .next()
                .unwrap_or("");
            hits_thread.fetch_add(1, Ordering::Relaxed);
            let known = matches!(
                path,
                "/hello-vael"
                    | "/hello-vael/1.0.0"
                    | "/hello-vael/1.2.0"
                    | "/hello-vael/-/hello-vael-1.0.0.tgz"
                    | "/-/npm/v1/security/advisories/bulk"
                    | "/v1/querybatch"
                    | "/v1/vulns/GHSA-test-1"
            );
            let (ctype, body): (&str, &[u8]) = match path {
                "/hello-vael" => ("application/json", &packument),
                "/hello-vael/1.0.0" => ("application/json", &single),
                "/hello-vael/-/hello-vael-1.0.0.tgz" => ("application/octet-stream", &tarball),
                "/hello-vael/1.2.0" => ("application/json", &single),
                "/-/npm/v1/security/advisories/bulk" => ("application/json", &audit_bulk),
                "/v1/querybatch" => ("application/json", &osv_response),
                "/v1/vulns/GHSA-test-1" => ("application/json", &osv_detail),
                _ => ("application/json", b"{\"error\":\"not found\"}"),
            };
            let header = format!(
                "HTTP/1.1 {}\r\ncontent-length: {}\r\ncontent-type: {ctype}\r\nconnection: close\r\n\r\n",
                if known { "200 OK" } else { "404 Not Found" },
                body.len()
            );
            let _ = tls.write_all(header.as_bytes());
            let _ = tls.write_all(body);
            let _ = tls.flush();
        }
    });
    (
        LocalRegistry {
            port,
            hits,
            stop,
            handle: Some(handle),
        },
        cert_pem,
    )
}

/// Host CLI package management (`add`/`install`) is a trusted
/// launcher operation, not a guest runtime session: runtime `net`
/// permissions (`VAELJS_DENY_ALL` / `VAELJS_DENY_NET` env,
/// `vael.jsonc` `permissions.deny`) must never block it. Only live
/// remote imports inside a guest runtime consult the runtime
/// `PermissionEngine`. Proven against a real loopback registry
/// with observable hits — no `--offline`.
#[test]
#[cfg(all(feature = "remote", feature = "npm"))]
fn add_and_install_ignore_runtime_net_permissions() {
    let root = tempfile::tempdir().expect("temp dir");
    let cache = root.path().join("cache");
    let cache2 = root.path().join("cache2");
    let home = root.path().join("home");
    fs::create_dir_all(&home).expect("home");
    let cache_str = cache.to_str().expect("utf-8");
    let cache2_str = cache2.to_str().expect("utf-8");
    let home_str = home.to_str().expect("utf-8");

    let (tgz, sri) = hello_vael_tgz();
    let (registry, cert_pem) = start_local_registry(tgz, &sri);

    let work = root.path().join("demo");
    fs::create_dir_all(&work).expect("work");
    fs::write(
        work.join("vael.jsonc"),
        "{\n  \"name\": \"@app/demo\",\n  \"permissions\": { \"deny\": [ { \"domain\": \"net\" } ] }\n}\n",
    )
    .unwrap();
    // Registry + cafile come from trusted user config
    // (`HOME/.npmrc`), never the project `.npmrc`: only the user
    // config may inject trust anchors or the loopback opt-in.
    fs::write(home.join("ca.pem"), &cert_pem).unwrap();
    fs::write(
        home.join(".npmrc"),
        format!(
            "registry=https://127.0.0.1:{}/\ncafile=ca.pem\n",
            registry.port
        ),
    )
    .unwrap();

    let spawn = |cache_dir: &str, args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
            .current_dir(&work)
            .args(args)
            .env("XDG_CACHE_HOME", cache_dir)
            .env("HOME", home_str)
            .env("VAELJS_DENY_ALL", "1")
            .env("VAELJS_DENY_NET", "1")
            .env_remove("VAEL_NPM_REGISTRY")
            .env_remove("VAELJS_ALLOW_REMOTE")
            .output()
            .expect("spawn vjs-lite")
    };

    let added = spawn(cache_str, &["add", "npm:hello-vael@1.0.0"]);
    assert_eq!(added.status.code(), Some(0), "{}", stderr(&added));
    assert!(stdout(&added).contains("added hello-vael -> npm:hello-vael@1.0.0 (1.0.0)"));
    let hits_after_add = registry.hits();
    assert!(
        hits_after_add > 0,
        "live add must hit the local registry (hits={hits_after_add})"
    );

    // Install with a cold CAS cache so the tarball is fetched live.
    let installed = spawn(cache2_str, &["install"]);
    assert_eq!(installed.status.code(), Some(0), "{}", stderr(&installed));
    assert!(
        registry.hits() > hits_after_add,
        "live install must hit the local registry again ({} -> {})",
        hits_after_add,
        registry.hits()
    );
}

#[test]
#[cfg(all(feature = "remote", feature = "npm"))]
fn outdated_audit_dedupe_and_prune_commands() {
    use std::collections::BTreeMap;
    use vaeljs_npm::{LockedPackage, Lockfile};

    let root = tempfile::tempdir().expect("temp dir");
    let cache = root.path().join("cache");
    let home = root.path().join("home");
    fs::create_dir_all(&home).expect("home");
    let cache_str = cache.to_str().expect("utf-8");
    let home_str = home.to_str().expect("utf-8");

    let (tgz, sri) = hello_vael_tgz();
    let (registry, cert_pem) = start_local_registry(tgz, &sri);
    fs::write(home.join("ca.pem"), &cert_pem).unwrap();
    fs::write(
        home.join(".npmrc"),
        format!(
            "registry=https://127.0.0.1:{}/\ncafile=ca.pem\n",
            registry.port
        ),
    )
    .unwrap();

    let locked_pkg = |version: &str| LockedPackage {
        version: version.to_owned(),
        integrity: sri.clone(),
        tree_sha256: None,
        tarball_url: format!("https://registry.npmjs.org/hello-vael/-/hello-vael-{version}.tgz"),
        dependencies: BTreeMap::new(),
    };
    let mut lock = Lockfile::new();
    lock.specifiers.insert(
        "hello-vael@^1.0.0".to_owned(),
        "hello-vael@1.0.0".to_owned(),
    );
    lock.packages
        .insert("hello-vael@1.0.0".to_owned(), locked_pkg("1.0.0"));

    let work = root.path().join("demo");
    fs::create_dir_all(&work).expect("work");
    fs::write(
        work.join("vael.jsonc"),
        "{\n  \"name\": \"@app/demo\",\n  \"permissions\": { \"deny\": [ { \"domain\": \"net\" } ] },\n  \"imports\": {\n    \"hello-vael\": \"npm:hello-vael@^1.0.0\"\n  }\n}\n",
    )
    .unwrap();
    lock.write_atomic(&work.join("vael.lock")).unwrap();

    let spawn = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
            .current_dir(&work)
            .args(args)
            .env("XDG_CACHE_HOME", cache_str)
            .env("HOME", home_str)
            .env("VAELJS_DENY_ALL", "1")
            .env("VAELJS_DENY_NET", "1")
            .env_remove("VAEL_NPM_REGISTRY")
            .env_remove("VAELJS_ALLOW_REMOTE")
            .output()
            .expect("spawn vjs-lite")
    };

    // outdated (live registry, runtime net permissions ignored).
    let outdated = spawn(&["outdated"]);
    assert_eq!(outdated.status.code(), Some(1), "{}", stderr(&outdated));
    for needle in [
        "hello-vael",
        "1.0.0",
        "1.2.0",
        "Current",
        "Wanted",
        "Latest",
    ] {
        assert!(
            stdout(&outdated).contains(needle),
            "{needle}: {}",
            stdout(&outdated)
        );
    }
    let outdated_json = spawn(&["outdated", "--json"]);
    assert_eq!(
        outdated_json.status.code(),
        Some(1),
        "{}",
        stderr(&outdated_json)
    );
    assert!(
        stdout(&outdated_json).contains("\"wanted\": \"1.2.0\""),
        "{}",
        stdout(&outdated_json)
    );

    // Up-to-date project exits 0.
    let current = root.path().join("current");
    fs::create_dir_all(&current).expect("current");
    fs::write(
        current.join("vael.jsonc"),
        "{\n  \"name\": \"@app/current\",\n  \"imports\": { \"hello-vael\": \"npm:hello-vael@1.2.0\" }\n}\n",
    )
    .unwrap();
    let mut current_lock = Lockfile::new();
    current_lock
        .specifiers
        .insert("hello-vael@1.2.0".to_owned(), "hello-vael@1.2.0".to_owned());
    current_lock
        .packages
        .insert("hello-vael@1.2.0".to_owned(), locked_pkg("1.2.0"));
    current_lock
        .write_atomic(&current.join("vael.lock"))
        .unwrap();
    let up_to_date = Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
        .current_dir(&current)
        .args(["outdated"])
        .env("XDG_CACHE_HOME", cache_str)
        .env("HOME", home_str)
        .env_remove("VAELJS_ALLOW_REMOTE")
        .output()
        .expect("spawn outdated up-to-date");
    assert_eq!(up_to_date.status.code(), Some(0), "{}", stderr(&up_to_date));
    assert!(
        stdout(&up_to_date).contains("up to date"),
        "{}",
        stdout(&up_to_date)
    );

    // audit (registry bulk) + threshold + --json.
    let audit = spawn(&["audit"]);
    assert_eq!(audit.status.code(), Some(1), "{}", stderr(&audit));
    assert!(stdout(&audit).contains("hello-vael"), "{}", stdout(&audit));
    assert!(stdout(&audit).contains("high"), "{}", stdout(&audit));
    let audit_critical = spawn(&["audit", "--audit-level=critical", "--json"]);
    assert_eq!(
        audit_critical.status.code(),
        Some(0),
        "{}",
        stderr(&audit_critical)
    );
    assert!(
        stdout(&audit_critical).contains("\"severity\": \"high\""),
        "{}",
        stdout(&audit_critical)
    );

    // audit (OSV mock on the same loopback registry).
    let osv_url = format!("https://127.0.0.1:{}/v1/querybatch", registry.port);
    let audit_osv = Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
        .current_dir(&work)
        .args(["audit", "--source=osv"])
        .env("XDG_CACHE_HOME", cache_str)
        .env("HOME", home_str)
        .env("VAELJS_DENY_NET", "1")
        .env("VAELJS_OSV_API_URL", &osv_url)
        .env_remove("VAELJS_ALLOW_REMOTE")
        .output()
        .expect("spawn audit osv");
    assert_eq!(audit_osv.status.code(), Some(1), "{}", stderr(&audit_osv));
    assert!(
        stdout(&audit_osv).contains("GHSA-test-1"),
        "stdout={} stderr={}",
        stdout(&audit_osv),
        stderr(&audit_osv)
    );
    let audit_osv_ok = Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
        .current_dir(&work)
        .args(["audit", "--source=osv", "--audit-level", "critical"])
        .env("XDG_CACHE_HOME", cache_str)
        .env("HOME", home_str)
        .env("VAELJS_OSV_API_URL", &osv_url)
        .env_remove("VAELJS_ALLOW_REMOTE")
        .output()
        .expect("spawn audit osv critical");
    assert_eq!(
        audit_osv_ok.status.code(),
        Some(0),
        "{}",
        stderr(&audit_osv_ok)
    );

    // prune: orphaned entry dropped, manifest untouched, dry-run writes nothing.
    let mut prune_lock = Lockfile::read_from_path(&work.join("vael.lock")).unwrap();
    prune_lock
        .specifiers
        .insert("other-vael@2.0.0".to_owned(), "other-vael@2.0.0".to_owned());
    prune_lock
        .packages
        .insert("other-vael@2.0.0".to_owned(), locked_pkg("2.0.0"));
    prune_lock.write_atomic(&work.join("vael.lock")).unwrap();
    let dispatched_lock = fs::read(work.join("vael.lock")).unwrap();
    let manifest_before = fs::read(work.join("vael.jsonc")).unwrap();
    let prune_dry = spawn(&["prune", "--dry-run"]);
    assert_eq!(prune_dry.status.code(), Some(0), "{}", stderr(&prune_dry));
    assert!(
        stdout(&prune_dry).contains("pruned 1 lockfile entries"),
        "{}",
        stdout(&prune_dry)
    );
    assert_eq!(fs::read(work.join("vael.lock")).unwrap(), dispatched_lock);
    let pruned = spawn(&["prune"]);
    assert_eq!(pruned.status.code(), Some(0), "{}", stderr(&pruned));
    let after_prune = Lockfile::read_from_path(&work.join("vael.lock")).unwrap();
    assert!(
        !after_prune.packages.contains_key("other-vael@2.0.0"),
        "{after_prune:?}"
    );
    assert_eq!(fs::read(work.join("vael.jsonc")).unwrap(), manifest_before);

    // dedupe --offline: hello@1.0.0 and hello@1.1.0 collapse to 1.1.0.
    let mut dup_lock = Lockfile::read_from_path(&work.join("vael.lock")).unwrap();
    dup_lock
        .specifiers
        .insert("hello-vael@1.1.0".to_owned(), "hello-vael@1.1.0".to_owned());
    dup_lock
        .packages
        .insert("hello-vael@1.1.0".to_owned(), locked_pkg("1.1.0"));
    dup_lock.write_atomic(&work.join("vael.lock")).unwrap();
    let dup_before = fs::read(work.join("vael.lock")).unwrap();
    let dedupe_dry = spawn(&["dedupe", "--offline", "--dry-run"]);
    assert_eq!(dedupe_dry.status.code(), Some(0), "{}", stderr(&dedupe_dry));
    assert!(
        stdout(&dedupe_dry).contains("removed 1 duplicate"),
        "{}",
        stdout(&dedupe_dry)
    );
    assert_eq!(fs::read(work.join("vael.lock")).unwrap(), dup_before);
    let deduped = spawn(&["dedupe", "--offline"]);
    assert_eq!(deduped.status.code(), Some(0), "{}", stderr(&deduped));
    let after_dedupe = Lockfile::read_from_path(&work.join("vael.lock")).unwrap();
    assert!(
        !after_dedupe.packages.contains_key("hello-vael@1.0.0"),
        "{after_dedupe:?}"
    );
    assert!(
        after_dedupe.packages.contains_key("hello-vael@1.1.0"),
        "{after_dedupe:?}"
    );
    assert_eq!(fs::read(work.join("vael.jsonc")).unwrap(), manifest_before);

    // Flag rejection parity on every command.
    for cmd in ["outdated", "audit", "dedupe", "prune"] {
        for args in [
            vec![cmd, "--deny-net"],
            vec![cmd, "--no-config"],
            vec![cmd, "--allow-native"],
            vec!["--node-globals", cmd],
            vec!["--no-npm", cmd],
            vec!["--allow-all", cmd],
        ] {
            let out = spawn(&args);
            assert_eq!(out.status.code(), Some(2), "{args:?}: {}", stderr(&out));
        }
        let help = Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
            .args([cmd, "--help"])
            .output()
            .expect("spawn help");
        assert_eq!(help.status.code(), Some(0), "{cmd}: {}", stderr(&help));
        assert!(stdout(&help).contains(cmd), "{}", stdout(&help));
    }
    // `audit` rejects --offline both before and after the subcommand.
    for args in [vec!["--offline", "audit"], vec!["audit", "--offline"]] {
        let out = spawn(&args);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {}", stderr(&out));
    }
    // `outdated --offline` fails loudly instead of claiming up to date.
    let outdated_offline = spawn(&["outdated", "--offline"]);
    assert_eq!(
        outdated_offline.status.code(),
        Some(1),
        "{}",
        stderr(&outdated_offline)
    );
    assert!(
        !stdout(&outdated_offline).contains("up to date"),
        "{}",
        stdout(&outdated_offline)
    );
    let top_help = Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
        .args(["--help"])
        .output()
        .expect("spawn top help");
    assert_eq!(top_help.status.code(), Some(0));
    for needle in ["outdated", "audit", "dedupe", "prune"] {
        assert!(
            stdout(&top_help).contains(needle),
            "{needle}: {}",
            stdout(&top_help)
        );
    }
}

#[test]
#[cfg(all(feature = "remote", feature = "npm"))]
fn add_and_install_offline_edit_manifests_and_run_from_cas_without_allow_remote() {
    let root = tempfile::tempdir().expect("temp dir");
    let cache = root.path().join("cache");
    let home = root.path().join("home");
    fs::create_dir_all(&home).expect("home");
    let cas_root = cache.join("vaeljs").join("packages");
    let lock = seed_hello_lock(&cas_root);
    let cache_str = cache.to_str().expect("utf-8");
    let home_str = home.to_str().expect("utf-8");

    let work = root.path().join("demo");
    fs::create_dir_all(&work).expect("work");
    lock.write_atomic(&work.join("vael.lock"))
        .expect("seed lock");
    let original_lock = fs::read(work.join("vael.lock")).unwrap();

    let spawn = |dir: &std::path::Path, args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
            .current_dir(dir)
            .args(args)
            .env("XDG_CACHE_HOME", cache_str)
            .env("HOME", home_str)
            .env_remove("VAEL_NPM_REGISTRY")
            .env_remove("VAELJS_ALLOW_REMOTE")
            .output()
            .expect("spawn vjs-lite")
    };

    let added = spawn(
        &work,
        &[
            "add",
            "--offline",
            "--package-name",
            "@app/demo",
            "npm:hello-vael@1.0.0",
        ],
    );
    assert_eq!(added.status.code(), Some(0), "{}", stderr(&added));
    assert!(stdout(&added).contains("added hello-vael -> npm:hello-vael@1.0.0 (1.0.0)"));
    assert!(stderr(&added).contains("ignored lifecycle scripts in hello-vael@1.0.0"));
    assert!(stderr(&added).contains("install"));
    assert!(!stderr(&added).contains("touch proof"));
    let manifest = fs::read_to_string(work.join("vael.jsonc")).unwrap();
    assert!(manifest.contains("\"hello-vael\": \"npm:hello-vael@1.0.0\""));
    assert_eq!(fs::read(work.join("vael.lock")).unwrap(), original_lock);
    assert!(!work.join("node_modules").exists());

    let lock_after_add = fs::read(work.join("vael.lock")).unwrap();
    let installed = spawn(&work, &["install", "--offline"]);
    assert_eq!(installed.status.code(), Some(0), "{}", stderr(&installed));
    assert_eq!(fs::read(work.join("vael.lock")).unwrap(), lock_after_add);
    let frozen = spawn(&work, &["install", "--frozen-lockfile"]);
    assert_eq!(frozen.status.code(), Some(0), "{}", stderr(&frozen));
    assert_eq!(fs::read(work.join("vael.lock")).unwrap(), lock_after_add);

    fs::write(
        work.join("app.vjs"),
        "import { value } from \"hello-vael\";\nif (value !== 7) throw new Error(\"bad\");\nconsole.log(\"offline-ok\");\n",
    )
    .unwrap();
    let ran = spawn(&work, &["--allow-all", "app.vjs"]);
    assert_eq!(ran.status.code(), Some(0), "{}", stderr(&ran));
    assert_eq!(stdout(&ran), "offline-ok\n");

    let pkg_dir = root.path().join("pkg");
    fs::create_dir_all(&pkg_dir).unwrap();
    fs::write(
        pkg_dir.join("package.json"),
        "{\n  \"name\": \"cli-app\",\n  \"license\": \"MIT\"\n}\n",
    )
    .unwrap();
    lock.write_atomic(&pkg_dir.join("vael.lock")).unwrap();
    let pkg_added = spawn(
        &pkg_dir,
        &["add", "--offline", "--dev", "npm:hello-vael@1.0.0"],
    );
    assert_eq!(pkg_added.status.code(), Some(0), "{}", stderr(&pkg_added));
    let package_json = fs::read_to_string(pkg_dir.join("package.json")).unwrap();
    assert!(package_json.contains("\"devDependencies\""));
    assert!(package_json.contains("\"hello-vael\": \"1.0.0\""));
    assert!(package_json.contains("\"license\": \"MIT\""));
    assert!(!pkg_dir.join("vael.jsonc").exists());
    assert_eq!(fs::read(pkg_dir.join("vael.lock")).unwrap(), original_lock);

    let both = root.path().join("both");
    fs::create_dir_all(&both).unwrap();
    let package_before = "{\"name\":\"pkg\",\"license\":\"MIT\"}\n";
    fs::write(
        both.join("vael.jsonc"),
        "{\n  \"name\": \"@app/demo\",\n  \"db\": { \"driver\": \"sqlite\" }\n}\n",
    )
    .unwrap();
    fs::write(both.join("package.json"), package_before).unwrap();
    lock.write_atomic(&both.join("vael.lock")).unwrap();
    let preferred = spawn(&both, &["add", "--offline", "npm:hello-vael@1.0.0"]);
    assert_eq!(preferred.status.code(), Some(0), "{}", stderr(&preferred));
    let preferred_manifest = fs::read_to_string(both.join("vael.jsonc")).unwrap();
    assert!(preferred_manifest.contains("\"hello-vael\": \"npm:hello-vael@1.0.0\""));
    assert_eq!(
        fs::read_to_string(both.join("package.json")).unwrap(),
        package_before
    );

    let help = run(&["add".as_ref(), "--help".as_ref()]);
    assert_eq!(help.status.code(), Some(0), "{}", stderr(&help));
    assert!(stdout(&help).contains("add"));
    assert!(
        stdout(&help).contains(
            "Inside a vael.jsonc workspace, a single vael.lock lives beside the workspace root manifest."
        )
    );
    let install_help = run(&["install".as_ref(), "--help".as_ref()]);
    assert_eq!(install_help.status.code(), Some(0));
    assert!(stdout(&install_help).contains("does not prune"));
    assert!(
        stdout(&install_help).contains(
            "Inside a vael.jsonc workspace, a single vael.lock lives beside the workspace root manifest."
        )
    );

    let bad = spawn(&work, &["install", "npm:foo"]);
    assert_eq!(bad.status.code(), Some(2), "{}", stderr(&bad));
    assert!(stderr(&bad).contains("`install` takes no package arguments."));
    let missing = spawn(&work, &["add"]);
    assert_eq!(missing.status.code(), Some(2), "{}", stderr(&missing));
    assert!(stderr(&missing).contains("at least one package specifier"));
    let frozen_add = spawn(&work, &["add", "--frozen-lockfile", "npm:hello-vael@1.0.0"]);
    assert_eq!(frozen_add.status.code(), Some(2), "{}", stderr(&frozen_add));
    assert!(stderr(&frozen_add).contains("--frozen-lockfile"));
}

#[test]
#[cfg(all(feature = "remote", feature = "npm"))]
fn remove_aliases_prune_offline_under_deny_net_env_and_reject_runtime_flags() {
    use std::collections::BTreeMap;
    use std::io::Write as _;
    use vaeljs_npm::{
        CasStore, DEFAULT_REGISTRY_ORIGIN, LockedPackage, Lockfile, NpmLimits, TarballIngestor,
    };

    fn seed(cas_root: &std::path::Path, name: &str, version: &str, body: &str) -> (String, String) {
        use sha2::Digest as _;
        let pkg_json = format!(
            r#"{{"name":"{name}","version":"{version}","type":"module","exports":"./index.mjs"}}"#
        );
        let mut tar = Vec::new();
        for (rel, contents) in [("package.json", pkg_json.as_str()), ("index.mjs", body)] {
            let entry = format!("package/{rel}");
            let bytes = contents.as_bytes();
            let mut header = [0u8; 512];
            header[..entry.len()].copy_from_slice(entry.as_bytes());
            header[100..108].copy_from_slice(b"0000644\0");
            header[108..116].copy_from_slice(b"0000000\0");
            header[116..124].copy_from_slice(b"0000000\0");
            header[124..136].copy_from_slice(format!("{:011o}\0", bytes.len()).as_bytes());
            header[136..148].copy_from_slice(b"00000000000\0");
            header[148..156].copy_from_slice(b"        ");
            header[156] = b'0';
            header[257..263].copy_from_slice(b"ustar\0");
            header[263..265].copy_from_slice(b"00");
            let sum: u32 = header.iter().map(|byte| u32::from(*byte)).sum();
            header[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
            tar.extend_from_slice(&header);
            tar.extend_from_slice(bytes);
            let pad = (512 - (bytes.len() % 512)) % 512;
            tar.resize(tar.len() + pad, 0);
        }
        tar.resize(tar.len() + 1024, 0);
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(&tar).unwrap();
        let tgz = gz.finish().unwrap();
        let sri = format!(
            "sha512-{}",
            base64::Engine::encode(
                &base64::engine::general_purpose::STANDARD,
                sha2::Sha512::digest(&tgz)
            )
        );
        let tree = TarballIngestor::new(CasStore::new(cas_root), NpmLimits::default())
            .ingest(DEFAULT_REGISTRY_ORIGIN, &sri, &tgz)
            .expect("ingest package")
            .tree_sha256;
        (sri, tree)
    }

    let root = tempfile::tempdir().expect("temp dir");
    let cache = root.path().join("cache");
    let home = root.path().join("home");
    fs::create_dir_all(&home).expect("home");
    let cas_root = cache.join("vaeljs").join("packages");
    let (hello_sri, hello_tree) = seed(
        &cas_root,
        "hello-vael",
        "1.0.0",
        "export const value = 7;\n",
    );
    let (other_sri, other_tree) = seed(
        &cas_root,
        "other-vael",
        "2.0.0",
        "export const value = 9;\n",
    );
    let mut lock = Lockfile::new();
    for (name, version, sri, tree) in [
        ("hello-vael", "1.0.0", hello_sri, hello_tree),
        ("other-vael", "2.0.0", other_sri, other_tree),
    ] {
        let spec = format!("{name}@{version}");
        lock.specifiers.insert(spec.clone(), spec.clone());
        lock.packages.insert(
            spec,
            LockedPackage {
                version: version.to_owned(),
                integrity: sri,
                tree_sha256: Some(tree),
                tarball_url: format!("https://registry.npmjs.org/{name}/-/{name}-{version}.tgz"),
                dependencies: BTreeMap::new(),
            },
        );
    }
    let cache_str = cache.to_str().expect("utf-8");
    let home_str = home.to_str().expect("utf-8");
    let work = root.path().join("demo");
    fs::create_dir_all(&work).unwrap();
    fs::write(
        work.join("vael.jsonc"),
        "{\n  // keep this comment\n  \"name\": \"@app/demo\",\n  \"permissions\": { \"deny\": [ { \"domain\": \"net\" } ] },\n  \"imports\": {\n    \"hello-vael\": \"npm:hello-vael@1.0.0\",\n    \"other-vael\": \"npm:other-vael@2.0.0\"\n  }\n}\n",
    )
    .unwrap();
    lock.write_atomic(&work.join("vael.lock")).unwrap();

    let spawn = |args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
            .current_dir(&work)
            .args(args)
            .env("XDG_CACHE_HOME", cache_str)
            .env("HOME", home_str)
            .env("VAELJS_DENY_ALL", "1")
            .env("VAELJS_DENY_NET", "1")
            .env_remove("VAEL_NPM_REGISTRY")
            .env_remove("VAELJS_ALLOW_REMOTE")
            .output()
            .expect("spawn vjs-lite")
    };

    let installed = spawn(&["i", "--offline"]);
    assert_eq!(installed.status.code(), Some(0), "{}", stderr(&installed));
    let added = spawn(&["a", "--offline", "other-vael@2.0.0"]);
    assert_eq!(added.status.code(), Some(0), "{}", stderr(&added));
    assert!(stdout(&added).contains("added other-vael -> npm:other-vael@2.0.0 (2.0.0)"));

    let removed = spawn(&["rm", "--offline", "--no-peer", "hello-vael"]);
    assert_eq!(removed.status.code(), Some(0), "{}", stderr(&removed));
    assert!(
        stdout(&removed).contains("removed hello-vael"),
        "{}",
        stdout(&removed)
    );
    let manifest = fs::read_to_string(work.join("vael.jsonc")).unwrap();
    assert!(manifest.contains("// keep this comment"), "{manifest}");
    assert!(!manifest.contains("hello-vael"), "{manifest}");
    assert!(manifest.contains("\"other-vael\""), "{manifest}");
    let lock = Lockfile::read_from_path(&work.join("vael.lock")).unwrap();
    assert!(
        !lock
            .packages
            .keys()
            .any(|key| key.starts_with("hello-vael@")),
        "{lock:?}"
    );
    assert!(
        lock.packages
            .keys()
            .any(|key| key.starts_with("other-vael@")),
        "{lock:?}"
    );

    let removed = spawn(&["remove", "--offline", "npm:other-vael@2.0.0"]);
    assert_eq!(removed.status.code(), Some(0), "{}", stderr(&removed));
    let lock = Lockfile::read_from_path(&work.join("vael.lock")).unwrap();
    assert!(lock.packages.is_empty(), "{lock:?}");

    let empty = spawn(&["remove", "--offline"]);
    assert_eq!(empty.status.code(), Some(2), "{}", stderr(&empty));
    assert!(
        stderr(&empty).contains("at least one package"),
        "{}",
        stderr(&empty)
    );
    let ghost = spawn(&["rm", "--offline", "ghost-pkg"]);
    assert_eq!(ghost.status.code(), Some(2), "{}", stderr(&ghost));
    assert!(stderr(&ghost).contains("ghost-pkg"), "{}", stderr(&ghost));
    assert!(stderr(&ghost).contains("not present"), "{}", stderr(&ghost));

    for args in [
        &["--allow-env=read", "rm", "other-vael"][..],
        &["--node-globals", "remove", "other-vael"][..],
        &["remove", "--deny-net", "other-vael"][..],
        &["remove", "--node-globals", "other-vael"][..],
    ] {
        let out = spawn(args);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {}", stderr(&out));
    }

    for help_args in [&["remove", "--help"][..], &["rm", "--help"][..]] {
        let help = run(&[help_args[0].as_ref(), help_args[1].as_ref()]);
        assert_eq!(help.status.code(), Some(0), "{}", stderr(&help));
        assert!(
            stdout(&help).contains("prune vael.lock"),
            "{}",
            stdout(&help)
        );
    }
    let alias_help = run(&["a".as_ref(), "--help".as_ref()]);
    assert_eq!(alias_help.status.code(), Some(0), "{}", stderr(&alias_help));
    assert!(
        stdout(&alias_help).contains("alias for `add`"),
        "{}",
        stdout(&alias_help)
    );
}

#[test]
#[cfg(all(feature = "remote", feature = "npm"))]
fn workspace_member_install_add_and_run_use_the_root_lockfile_offline() {
    use std::io::Write as _;
    use vaeljs_npm::{
        CasStore, DEFAULT_REGISTRY_ORIGIN, LockedPackage, Lockfile, NpmLimits, TarballIngestor,
    };

    fn seed(cas_root: &std::path::Path, name: &str, version: &str, body: &str) -> (String, String) {
        use sha2::Digest as _;
        let pkg_json = format!(
            r#"{{"name":"{name}","version":"{version}","type":"module","exports":"./index.mjs"}}"#
        );
        let mut tar = Vec::new();
        for (rel, contents) in [("package.json", pkg_json.as_str()), ("index.mjs", body)] {
            let entry = format!("package/{rel}");
            let bytes = contents.as_bytes();
            let mut header = [0u8; 512];
            header[..entry.len()].copy_from_slice(entry.as_bytes());
            header[100..108].copy_from_slice(b"0000644\0");
            header[108..116].copy_from_slice(b"0000000\0");
            header[116..124].copy_from_slice(b"0000000\0");
            header[124..136].copy_from_slice(format!("{:011o}\0", bytes.len()).as_bytes());
            header[136..148].copy_from_slice(b"00000000000\0");
            header[148..156].copy_from_slice(b"        ");
            header[156] = b'0';
            header[257..263].copy_from_slice(b"ustar\0");
            header[263..265].copy_from_slice(b"00");
            let sum: u32 = header.iter().map(|byte| u32::from(*byte)).sum();
            header[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
            tar.extend_from_slice(&header);
            tar.extend_from_slice(bytes);
            let pad = (512 - (bytes.len() % 512)) % 512;
            tar.resize(tar.len() + pad, 0);
        }
        tar.resize(tar.len() + 1024, 0);
        let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        gz.write_all(&tar).unwrap();
        let tgz = gz.finish().unwrap();
        let sri = format!(
            "sha512-{}",
            base64::Engine::encode(
                &base64::engine::general_purpose::STANDARD,
                sha2::Sha512::digest(&tgz)
            )
        );
        let tree = TarballIngestor::new(CasStore::new(cas_root), NpmLimits::default())
            .ingest(DEFAULT_REGISTRY_ORIGIN, &sri, &tgz)
            .expect("ingest package")
            .tree_sha256;
        (sri, tree)
    }

    let root_tmp = tempfile::tempdir().expect("temp dir");
    let cache = root_tmp.path().join("cache");
    let home = root_tmp.path().join("home");
    fs::create_dir_all(&home).expect("home");
    let cas_root = cache.join("vaeljs").join("packages");
    let (hello_sri, hello_tree) = seed(
        &cas_root,
        "hello-vael",
        "1.0.0",
        "export const value = 7;\n",
    );
    let (other_sri, other_tree) = seed(
        &cas_root,
        "other-vael",
        "2.0.0",
        "export const value = 9;\n",
    );
    let mut lock = Lockfile::new();
    for (name, version, sri, tree) in [
        ("hello-vael", "1.0.0", hello_sri, hello_tree),
        ("other-vael", "2.0.0", other_sri, other_tree),
    ] {
        let spec = format!("{name}@{version}");
        lock.specifiers.insert(spec.clone(), spec.clone());
        lock.packages.insert(
            spec,
            LockedPackage {
                version: version.to_owned(),
                integrity: sri,
                tree_sha256: Some(tree),
                tarball_url: format!("https://registry.npmjs.org/{name}/-/{name}-{version}.tgz"),
                dependencies: std::collections::BTreeMap::new(),
            },
        );
    }
    let cache_str = cache.to_str().expect("utf-8");
    let home_str = home.to_str().expect("utf-8");
    let work = root_tmp.path().join("ws");
    fs::create_dir_all(work.join("packages/a")).unwrap();
    fs::create_dir_all(work.join("packages/b")).unwrap();
    fs::write(
        work.join("vael.jsonc"),
        "{\n  \"name\": \"@app/root\",\n  \"workspaces\": [\"packages/*\"]\n}\n",
    )
    .unwrap();
    fs::write(
        work.join("packages/a/vael.jsonc"),
        "{\n  \"name\": \"@app/a\",\n  \"imports\": {\n    \"hello-vael\": \"npm:hello-vael@1.0.0\"\n  }\n}\n",
    )
    .unwrap();
    fs::write(
        work.join("packages/a/package.json"),
        "{\"name\":\"a\",\"private\":true}\n",
    )
    .unwrap();
    fs::write(
        work.join("packages/b/vael.jsonc"),
        "{\n  // keep-member-b\n  \"name\": \"@app/b\"\n}\n",
    )
    .unwrap();
    lock.write_atomic(&work.join("vael.lock")).unwrap();

    let spawn = |dir: &std::path::Path, args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
            .current_dir(dir)
            .args(args)
            .env("XDG_CACHE_HOME", cache_str)
            .env("HOME", home_str)
            .env_remove("VAEL_NPM_REGISTRY")
            .env_remove("VAELJS_ALLOW_REMOTE")
            .output()
            .expect("spawn vjs-lite")
    };

    let member_a = work.join("packages/a");
    let original_lock = fs::read(work.join("vael.lock")).unwrap();
    let installed = spawn(&member_a, &["install", "--offline"]);
    assert_eq!(installed.status.code(), Some(0), "{}", stderr(&installed));
    assert!(work.join("vael.lock").is_file());
    assert!(!member_a.join("vael.lock").exists());
    assert!(!work.join("packages/b/vael.lock").exists());
    let written = fs::read_to_string(work.join("vael.lock")).unwrap();
    assert!(written.contains("hello-vael@1.0.0"), "{written}");
    assert!(written.contains("other-vael@2.0.0"), "{written}");

    let configured = spawn(
        &work,
        &["install", "--offline", "--config", "packages/a/vael.jsonc"],
    );
    assert_eq!(configured.status.code(), Some(0), "{}", stderr(&configured));
    assert!(!member_a.join("vael.lock").exists());

    let member_b = work.join("packages/b");
    let added = spawn(&member_b, &["add", "--offline", "npm:other-vael@2.0.0"]);
    assert_eq!(added.status.code(), Some(0), "{}", stderr(&added));
    assert!(stdout(&added).contains("added other-vael -> npm:other-vael@2.0.0"));
    let member_manifest = fs::read_to_string(member_b.join("vael.jsonc")).unwrap();
    assert!(
        member_manifest.contains("keep-member-b"),
        "{member_manifest}"
    );
    assert!(
        member_manifest.contains("\"other-vael\": \"npm:other-vael@2.0.0\""),
        "{member_manifest}"
    );
    assert!(!member_b.join("vael.lock").exists());
    assert_eq!(fs::read(work.join("vael.lock")).unwrap(), original_lock);
    fs::write(
        member_b.join("package.json"),
        "{\"name\":\"b\",\"private\":true}\n",
    )
    .unwrap();
    fs::write(
        member_b.join("app.vjs"),
        "import { value } from \"other-vael\";\nif (value !== 9) throw new Error(\"bad\");\nconsole.log(\"workspace-ok\");\n",
    )
    .unwrap();
    let ran = spawn(&member_b, &["--allow-all", "app.vjs"]);
    assert_eq!(ran.status.code(), Some(0), "{}", stderr(&ran));
    assert_eq!(stdout(&ran), "workspace-ok\n");
    assert!(!member_b.join("vael.lock").exists());
    assert!(!member_b.join("node_modules").exists());
}

#[test]
#[cfg(all(feature = "remote", feature = "npm"))]
fn add_accepts_vael_json_and_bare_npm_specifiers() {
    let root = tempfile::tempdir().expect("temp dir");
    let cache = root.path().join("cache");
    let home = root.path().join("home");
    fs::create_dir_all(&home).expect("home");
    let lock = seed_hello_lock(&cache.join("vaeljs").join("packages"));
    let cache_str = cache.to_str().expect("utf-8");
    let home_str = home.to_str().expect("utf-8");
    let spawn = |dir: &std::path::Path, args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
            .current_dir(dir)
            .args(args)
            .env("XDG_CACHE_HOME", cache_str)
            .env("HOME", home_str)
            .env_remove("VAEL_NPM_REGISTRY")
            .env_remove("VAELJS_ALLOW_REMOTE")
            .output()
            .expect("spawn vjs-lite")
    };

    let work = root.path().join("json");
    fs::create_dir_all(&work).unwrap();
    fs::write(
        work.join("vael.json"),
        "{\n  \"name\": \"@app/json\",\n  \"imports\": {}\n}\n",
    )
    .unwrap();
    lock.write_atomic(&work.join("vael.lock")).unwrap();
    let added = spawn(&work, &["add", "--offline", "hello-vael@1.0.0"]);
    assert_eq!(added.status.code(), Some(0), "{}", stderr(&added));
    let manifest = fs::read_to_string(work.join("vael.json")).unwrap();
    let parsed = vaeljs_manifest::jsonc::parse(&manifest).expect("vael.json stays JSON");
    assert_eq!(
        parsed["imports"]["hello-vael"].as_str(),
        Some("npm:hello-vael@1.0.0")
    );
    assert!(!manifest.contains("//"), "{manifest}");
    assert!(!work.join("vael.jsonc").exists());

    let configured = root.path().join("configured");
    fs::create_dir_all(&configured).unwrap();
    fs::write(
        configured.join("vael.json"),
        "{\n  \"name\": \"@app/configured\",\n  \"description\": \"keep me\"\n}\n",
    )
    .unwrap();
    lock.write_atomic(&configured.join("vael.lock")).unwrap();
    let explicit = spawn(
        &configured,
        &[
            "add",
            "--offline",
            "--config",
            "vael.json",
            "hello-vael@1.0.0",
        ],
    );
    assert_eq!(explicit.status.code(), Some(0), "{}", stderr(&explicit));
    let explicit_text = fs::read_to_string(configured.join("vael.json")).unwrap();
    let explicit_json =
        vaeljs_manifest::jsonc::parse(&explicit_text).expect("explicit vael.json stays JSON");
    assert_eq!(explicit_json["description"].as_str(), Some("keep me"));
    assert_eq!(
        explicit_json["imports"]["hello-vael"].as_str(),
        Some("npm:hello-vael@1.0.0")
    );
    assert!(!configured.join("vael.jsonc").exists());

    let empty = root.path().join("empty");
    fs::create_dir_all(&empty).unwrap();
    lock.write_atomic(&empty.join("vael.lock")).unwrap();
    let created = spawn(
        &empty,
        &[
            "add",
            "--offline",
            "--package-name",
            "@app/empty",
            "npm:hello-vael@1.0.0",
        ],
    );
    assert_eq!(created.status.code(), Some(0), "{}", stderr(&created));
    assert!(empty.join("vael.jsonc").is_file());
    assert!(!empty.join("vael.json").exists());

    let reject = |arg: &str, needle: &str| {
        let output = spawn(&work, &["add", "--offline", arg]);
        assert_eq!(output.status.code(), Some(2), "{arg}: {}", stderr(&output));
        assert!(
            stderr(&output).contains(needle),
            "{arg}: {}",
            stderr(&output)
        );
    };
    reject("ftp:foo", "add does not accept this scheme");
    reject(
        "https://example.invalid/pkg",
        "add does not accept this scheme",
    );
    reject("../evil", "not a path");
    let bare = spawn(&work, &["add", "--offline", "is-number"]);
    assert_eq!(bare.status.code(), Some(1), "{}", stderr(&bare));
    assert!(stderr(&bare).contains("is-number"), "{}", stderr(&bare));
    assert!(
        !stderr(&bare).contains("need a scheme"),
        "{}",
        stderr(&bare)
    );
    let ranged = spawn(&work, &["add", "--offline", "picocolors@1.1.1"]);
    assert_eq!(ranged.status.code(), Some(1), "{}", stderr(&ranged));
    assert!(
        stderr(&ranged).contains("picocolors"),
        "{}",
        stderr(&ranged)
    );
    let scoped = spawn(&work, &["add", "--offline", "@scope/pkg@^2.0.0"]);
    assert_eq!(scoped.status.code(), Some(1), "{}", stderr(&scoped));
    assert!(
        stderr(&scoped).contains("@scope/pkg"),
        "{}",
        stderr(&scoped)
    );
}

#[test]
#[cfg(all(feature = "remote", feature = "npm"))]
fn install_config_rejects_non_manifests_and_missing_files_before_workspace_install() {
    let root = tempfile::tempdir().expect("temp dir");
    let cache = root.path().join("cache");
    let home = root.path().join("home");
    fs::create_dir_all(&home).expect("home");
    let work = root.path().join("ws");
    fs::create_dir_all(work.join("packages/a")).unwrap();
    fs::create_dir_all(work.join("neighbor")).unwrap();
    fs::write(
        work.join("vael.jsonc"),
        "{\n  \"name\": \"@app/root\",\n  \"workspaces\": [\"packages/*\"]\n}\n",
    )
    .unwrap();
    fs::write(
        work.join("packages/a/vael.jsonc"),
        "{\n  \"name\": \"@app/a\"\n}\n",
    )
    .unwrap();
    fs::write(
        work.join("package.json"),
        "{\"name\":\"root\",\"dependencies\":{\"root-pad\":\"1.0.0\"}}\n",
    )
    .unwrap();
    fs::write(work.join("not-a-manifest.txt"), "nope\n").unwrap();
    fs::write(work.join("packages/a/notes.txt"), "notes\n").unwrap();
    let cache_str = cache.to_str().expect("utf-8");
    let home_str = home.to_str().expect("utf-8");
    let check = |args: &[&str], needle: &str| {
        let output = Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
            .current_dir(&work)
            .args(args)
            .env("XDG_CACHE_HOME", cache_str)
            .env("HOME", home_str)
            .env_remove("VAEL_NPM_REGISTRY")
            .env_remove("VAELJS_ALLOW_REMOTE")
            .output()
            .expect("spawn vjs-lite");
        assert_eq!(
            output.status.code(),
            Some(2),
            "{args:?}: {}",
            stderr(&output)
        );
        assert!(
            stderr(&output).contains(needle),
            "{args:?}: {}",
            stderr(&output)
        );
        assert!(
            !stderr(&output).contains("manifest path has no parent directory"),
            "{args:?}: {}",
            stderr(&output)
        );
        assert!(!work.join("vael.lock").exists(), "{args:?}");
    };
    check(
        &["install", "--offline", "--config", "./not-a-manifest.txt"],
        "`--config` must name vaeljs.jsonc, vaeljs.json, vael.jsonc, vael.json, or package.json",
    );
    check(
        &["install", "--offline", "--config", "packages/a/notes.txt"],
        "`--config` must name vaeljs.jsonc, vaeljs.json, vael.jsonc, vael.json, or package.json",
    );
    check(
        &["install", "--offline", "--config", "neighbor/vael.jsonc"],
        "could not read the manifest: file not found",
    );
    check(
        &["install", "--config", "not-a-manifest.txt"],
        "`--config` must name vaeljs.jsonc, vaeljs.json, vael.jsonc, vael.json, or package.json",
    );
}

#[test]
#[cfg(all(feature = "remote", feature = "npm"))]
fn install_config_package_json_does_not_replace_a_non_regular_vael_jsonc() {
    let root = tempfile::tempdir().expect("temp dir");
    let work = root.path().join("app");
    fs::create_dir_all(&work).unwrap();
    fs::write(work.join("package.json"), "{\"name\":\"app\"}\n").unwrap();
    fs::create_dir(work.join("vael.jsonc")).unwrap();
    fs::write(
        work.join("vael.json"),
        "{\"name\":\"@app/json\",\"imports\":{\"from-json\":\"npm:from-json@1.0.0\"}}\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
        .current_dir(&work)
        .args(["install", "--offline", "--config", "package.json"])
        .env("XDG_CACHE_HOME", root.path().join("cache"))
        .env("HOME", root.path().join("home"))
        .env_remove("VAEL_NPM_REGISTRY")
        .env_remove("VAELJS_ALLOW_REMOTE")
        .output()
        .expect("spawn install --config package.json");
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("manifest path is not a regular file"),
        "{}",
        stderr(&output)
    );
    assert!(
        !stderr(&output).contains("from-json"),
        "{}",
        stderr(&output)
    );
    assert!(!work.join("vael.lock").exists());
}

#[test]
#[cfg(all(unix, feature = "remote", feature = "npm"))]
fn install_config_package_json_does_not_replace_a_symlink_vael_jsonc() {
    let root = tempfile::tempdir().expect("temp dir");
    let work = root.path().join("app");
    fs::create_dir_all(&work).unwrap();
    fs::write(work.join("package.json"), "{\"name\":\"app\"}\n").unwrap();
    fs::write(work.join("real.jsonc"), "{\"name\":\"@app/real\"}\n").unwrap();
    std::os::unix::fs::symlink(work.join("real.jsonc"), work.join("vael.jsonc")).unwrap();
    fs::write(
        work.join("vael.json"),
        "{\"name\":\"@app/json\",\"imports\":{\"from-json\":\"npm:from-json@1.0.0\"}}\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
        .current_dir(&work)
        .args(["install", "--offline", "--config", "package.json"])
        .env("XDG_CACHE_HOME", root.path().join("cache"))
        .env("HOME", root.path().join("home"))
        .env_remove("VAEL_NPM_REGISTRY")
        .env_remove("VAELJS_ALLOW_REMOTE")
        .output()
        .expect("spawn install --config package.json");
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("manifest path is not a regular file"),
        "{}",
        stderr(&output)
    );
    assert!(
        !stderr(&output).contains("from-json"),
        "{}",
        stderr(&output)
    );
    assert!(!work.join("vael.lock").exists());
}

#[cfg(feature = "node-compat")]
#[test]
fn node_globals_flag_env_eval_test_and_conflicts() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(
        &dir,
        "main.js",
        "console.log([typeof Buffer, typeof process, typeof TextEncoder, typeof URL, typeof fetch].join(\":\"));\n",
    );
    let path = dir.path().join("main.js");
    let path_str = path.to_str().expect("utf-8 path");
    let default_layer = "undefined:undefined:function:function:function\n";
    let no_compat = "undefined:undefined:function:function:undefined\n";
    let present = "function:object:function:function:function\n";

    let off = run(&[std::ffi::OsStr::new(path_str)]);
    assert_eq!(off.status.code(), Some(0), "{}", stderr(&off));
    assert_eq!(stdout(&off), default_layer);

    let flagged = run(&[
        std::ffi::OsStr::new("--node-globals"),
        std::ffi::OsStr::new(path_str),
    ]);
    assert_eq!(flagged.status.code(), Some(0), "{}", stderr(&flagged));
    assert_eq!(stdout(&flagged), present);

    let eval_on = run(&[
        std::ffi::OsStr::new("--node-globals"),
        std::ffi::OsStr::new("-e"),
        std::ffi::OsStr::new("console.log(typeof Buffer)"),
    ]);
    assert_eq!(eval_on.status.code(), Some(0), "{}", stderr(&eval_on));
    assert_eq!(stdout(&eval_on), "function\n");

    let env_on = Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
        .env_remove("VAELJS_ALLOW_REMOTE")
        .env("VAELJS_NODE_GLOBALS", "1")
        .arg(path_str)
        .output()
        .expect("run vjs-lite");
    assert_eq!(env_on.status.code(), Some(0), "{}", stderr(&env_on));
    assert_eq!(stdout(&env_on), present);

    let inline = Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
        .env_remove("VAELJS_ALLOW_REMOTE")
        .env_remove("VAELJS_NODE_GLOBALS")
        .args(["VAELJS_NODE_GLOBALS=1", "-e", "console.log(typeof process)"])
        .output()
        .expect("run vjs-lite");
    assert_eq!(inline.status.code(), Some(0), "{}", stderr(&inline));
    assert_eq!(stdout(&inline), "object\n");

    let forced_off = Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
        .env_remove("VAELJS_ALLOW_REMOTE")
        .env("VAELJS_NODE_GLOBALS", "1")
        .args(["--no-node-globals", path_str])
        .output()
        .expect("run vjs-lite");
    assert_eq!(forced_off.status.code(), Some(0), "{}", stderr(&forced_off));
    assert_eq!(stdout(&forced_off), default_layer);

    let compat_wins = Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
        .env_remove("VAELJS_ALLOW_REMOTE")
        .env("VAELJS_NODE_GLOBALS", "1")
        .args(["--no-node-compat", path_str])
        .output()
        .expect("run vjs-lite");
    assert_eq!(
        compat_wins.status.code(),
        Some(0),
        "{}",
        stderr(&compat_wins)
    );
    assert_eq!(stdout(&compat_wins), no_compat);

    let both = run(&[
        std::ffi::OsStr::new("--node-globals"),
        std::ffi::OsStr::new("--no-node-globals"),
        std::ffi::OsStr::new(path_str),
    ]);
    assert_eq!(both.status.code(), Some(2), "{}", stderr(&both));
    assert!(
        stderr(&both).contains("`--node-globals` and `--no-node-globals` cannot be used together"),
        "{}",
        stderr(&both)
    );

    let with_compat = run(&[
        std::ffi::OsStr::new("--node-globals"),
        std::ffi::OsStr::new("--no-node-compat"),
        std::ffi::OsStr::new(path_str),
    ]);
    assert_eq!(
        with_compat.status.code(),
        Some(2),
        "{}",
        stderr(&with_compat)
    );
    assert!(
        stderr(&with_compat).contains("`--node-globals` cannot be used with `--no-node-compat`"),
        "{}",
        stderr(&with_compat)
    );

    let bad_env = Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
        .env_remove("VAELJS_ALLOW_REMOTE")
        .env("VAELJS_NODE_GLOBALS", "maybe")
        .arg(path_str)
        .output()
        .expect("run vjs-lite");
    assert_eq!(bad_env.status.code(), Some(2), "{}", stderr(&bad_env));
    assert!(
        stderr(&bad_env).contains("invalid VAELJS_NODE_GLOBALS"),
        "{}",
        stderr(&bad_env)
    );
    assert!(!stderr(&bad_env).contains("maybe"), "{}", stderr(&bad_env));

    write(
        &dir,
        "globals.test.js",
        "import test from \"vael:test\";\ntest(\"globals\", () => { if (typeof Buffer !== \"function\" || typeof process !== \"object\") throw new Error(\"missing\"); });\n",
    );
    let test_path = dir.path().join("globals.test.js");
    let tested = run(&[
        std::ffi::OsStr::new("--node-globals"),
        std::ffi::OsStr::new("test"),
        test_path.as_os_str(),
    ]);
    assert_eq!(tested.status.code(), Some(0), "{}", stderr(&tested));

    let help = run(&[std::ffi::OsStr::new("--help")]);
    assert!(
        stdout(&help).contains("--node-globals"),
        "{}",
        stdout(&help)
    );
    assert!(
        stdout(&help).contains("--no-node-globals"),
        "{}",
        stdout(&help)
    );
    assert!(
        stdout(&help).contains("VAELJS_NODE_GLOBALS"),
        "{}",
        stdout(&help)
    );

    let types = run(&[
        std::ffi::OsStr::new("--node-globals"),
        std::ffi::OsStr::new("types"),
    ]);
    assert_eq!(types.status.code(), Some(2), "{}", stderr(&types));
    assert!(
        stderr(&types).contains("does not accept `--node-globals`"),
        "{}",
        stderr(&types)
    );
}
const B2_BIN: &str = env!("CARGO_BIN_EXE_vjs-lite");
#[path = "../../tests/compat_and_scripts.rs"]
mod compat_and_scripts;

#[cfg(feature = "vael-otel")]
mod otel {
    const BIN: &str = env!("CARGO_BIN_EXE_vjs-lite");
    include!("../../tests/cli/otel.rs");
}

#[cfg(feature = "npm")]
#[test]
fn no_peer_flag_is_a_runtime_and_install_option_and_rejected_elsewhere() {
    let dir = tempfile::tempdir().expect("temp dir");

    for args in [
        ["--help"].as_slice(),
        ["add", "--help"].as_slice(),
        ["install", "--help"].as_slice(),
        ["repl", "--help"].as_slice(),
    ] {
        let out = run_in(dir.path(), args);
        assert_eq!(out.status.code(), Some(0), "{args:?}: {}", stderr(&out));
        assert!(
            stdout(&out)
                .contains("--no-peer            do not auto-install missing peer dependencies"),
            "{args:?}: {}",
            stdout(&out)
        );
    }

    // Runtime flag before the entry point is accepted.
    let ran = run_in(dir.path(), &["--no-peer", "-e", "console.log('peer-ok');"]);
    assert_eq!(ran.status.code(), Some(0), "{}", stderr(&ran));
    assert_eq!(stdout(&ran), "peer-ok\n");

    // `types` and `tasks` do not accept npm runtime flags.
    for (args, needle) in [
        (["--no-peer", "types"].as_slice(), "`types` does not accept"),
        (["--no-peer", "tasks"].as_slice(), "`tasks` does not accept"),
    ] {
        let out = run_in(dir.path(), args);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {out:?}");
        let err = stderr(&out);
        assert!(err.contains(needle), "{args:?}: {err}");
        assert!(err.contains("--no-peer"), "{args:?}: {err}");
    }

    // `install --no-peer` parses the flag and reaches install itself
    // (which then reports there is nothing to install in an empty dir).
    let install = run_in(dir.path(), &["install", "--no-peer"]);
    assert_eq!(install.status.code(), Some(2), "{install:?}");
    assert!(
        stderr(&install).contains("nothing to install"),
        "{}",
        stderr(&install)
    );

    // `add --no-peer` parses the flag and reaches add's own validation.
    let add = run_in(dir.path(), &["add", "--no-peer"]);
    assert_eq!(add.status.code(), Some(2), "{add:?}");
    assert!(
        stderr(&add).contains("at least one package specifier"),
        "{}",
        stderr(&add)
    );
}

const PERMISSION_PROBE_SCRIPT: &str = r#"
import { get } from "vael:os/env";
import { readFileSync, writeFileSync } from "node:fs";
function attempt(label, fn) {
  try { console.log(label + ":" + fn()); }
  catch (e) { console.log(label + ":ERR:" + e.code); }
}
attempt("appx", () => get("APP_X"));
attempt("private", () => get("APP_PRIVATE"));
// Non-vacuous grant proof: exact `path:` queries report granted/denied
// per tree (a `tree:` scope query is only "conditional" by design).
attempt("fs_in_read", () => Vael.permissions.querySync({ domain: "fs", verb: "read", target: "path:in/a.txt" }).state);
attempt("fs_out_write", () => Vael.permissions.querySync({ domain: "fs", verb: "write", target: "path:out/new.txt" }).state);
attempt("fs_secret_read", () => Vael.permissions.querySync({ domain: "fs", verb: "read", target: "path:secret/b.txt" }).state);
attempt("fs_in_tree_read", () => Vael.permissions.querySync({ domain: "fs", verb: "read", target: "tree:in" }).state);
attempt("fs_secret_tree_read", () => Vael.permissions.querySync({ domain: "fs", verb: "read", target: "tree:secret" }).state);
attempt("infile", () => readFileSync("in/a.txt", "utf8").trim());
attempt("secretfile", () => readFileSync("secret/b.txt", "utf8").trim());
attempt("writeout", () => { writeFileSync("out/new.txt", "data"); return "ok"; });
attempt("writesecret", () => { writeFileSync("secret/new.txt", "data"); return "ok"; });
"#;

fn perm_run_in(
    dir: &tempfile::TempDir,
    args: &[&str],
    envs: &[(&str, &str)],
) -> std::process::Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_vjs-lite"));
    command.env_remove("VAELJS_ALLOW_REMOTE");
    command.env_remove("VAELJS_NODE_GLOBALS");
    command.env_remove("VAELJS_TEST_JOBS");
    command.env_remove("VAELJS_INTERNAL_TEST_WORKER");
    command.env_remove("VAELJS_INTERNAL_TEST_MANIFEST_SHA256");
    for name in [
        "VAELJS_ALLOW_ALL",
        "VAELJS_DENY_ALL",
        "VAELJS_PERMISSIONS",
        "VAELJS_POLICY",
    ] {
        command.env_remove(name);
    }
    command.current_dir(dir.path());
    command.args(args);
    for (name, value) in envs {
        command.env(name, value);
    }
    command.output().expect("run vaeljs-lite")
}

fn perm_project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("temp dir");
    write(&dir, "in/a.txt", "hello\n");
    write(&dir, "secret/b.txt", "top\n");
    fs::create_dir_all(dir.path().join("out")).expect("create out dir");
    write(&dir, "main.js", PERMISSION_PROBE_SCRIPT);
    dir
}

#[cfg(all(feature = "vael-env", feature = "node-compat"))]
fn perm_contains_line(out: &str, expected: &str) -> bool {
    out.lines().any(|line| line == expected)
}

#[test]
#[cfg(all(feature = "vael-env", feature = "node-compat"))]
fn permission_flags_scope_env_and_fs_from_cwd() {
    let dir = perm_project();
    let output = perm_run_in(
        &dir,
        &[
            "--allow-env=read@glob:APP_*",
            "--deny-env=read@key:APP_PRIVATE",
            "--allow-fs=read,list@tree:./in",
            "--allow-fs=write@tree:./out",
            "--allow-sys=stdout,stderr",
            "main.js",
        ],
        &[("APP_X", "xval"), ("APP_PRIVATE", "secretval")],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let out = stdout(&output);
    assert!(perm_contains_line(&out, "appx:xval"), "{out}");
    assert!(
        perm_contains_line(&out, "private:ERR:VAEL_PERMISSION_DENIED"),
        "{out}"
    );
    // Non-vacuous grant proof on all platforms: querySync reports the
    // granted trees as granted and secret as denied.
    assert!(perm_contains_line(&out, "fs_in_read:granted"), "{out}");
    assert!(perm_contains_line(&out, "fs_out_write:granted"), "{out}");
    assert!(perm_contains_line(&out, "fs_secret_read:denied"), "{out}");
    assert!(
        perm_contains_line(&out, "fs_in_tree_read:conditional"),
        "{out}"
    );
    assert!(
        perm_contains_line(&out, "fs_secret_tree_read:denied"),
        "{out}"
    );
    assert!(perm_contains_line(&out, "infile:hello"), "{out}");
    assert!(perm_contains_line(&out, "writeout:ok"), "{out}");
    assert!(
        perm_contains_line(&out, "secretfile:ERR:ERR_ACCESS_DENIED"),
        "{out}"
    );
    assert!(
        perm_contains_line(&out, "writesecret:ERR:ERR_ACCESS_DENIED"),
        "{out}"
    );
    assert!(!dir.path().join("secret/new.txt").exists());
}

#[test]
#[cfg(all(feature = "vael-env", feature = "node-compat"))]
fn only_explicit_ignores_env_and_manifest_permissions() {
    let dir = perm_project();
    write(
        &dir,
        "vael.jsonc",
        "{ \"name\": \"@scope/permtest\", \"permissions\": { \"allow\": [ { \"domain\": \"env\", \"verbs\": [\"read\"], \"target\": \"glob:APP_*\" } ] } }\n",
    );
    let output = perm_run_in(
        &dir,
        &["--only-explicit", "--allow-sys=stdout,stderr", "main.js"],
        &[
            ("APP_X", "xval"),
            ("APP_PRIVATE", "secretval"),
            ("VAELJS_ALLOW_ALL", "1"),
        ],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let out = stdout(&output);
    assert!(
        perm_contains_line(&out, "appx:ERR:VAEL_PERMISSION_DENIED"),
        "{out}"
    );
}

#[test]
#[cfg(all(feature = "vael-env", feature = "node-compat"))]
fn cli_deny_overrides_manifest_allow() {
    let dir = perm_project();
    write(
        &dir,
        "vael.jsonc",
        "{ \"name\": \"@scope/permtest\", \"permissions\": { \"allow\": [ { \"domain\": \"env\", \"verbs\": [\"read\"], \"target\": \"glob:APP_*\" }, { \"domain\": \"sys\", \"verbs\": [\"stdout\", \"stderr\"] } ] } }\n",
    );
    let output = perm_run_in(
        &dir,
        &["--deny-env=read@key:APP_X", "main.js"],
        &[("APP_X", "xval"), ("APP_PRIVATE", "secretval")],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let out = stdout(&output);
    assert!(
        perm_contains_line(&out, "appx:ERR:VAEL_PERMISSION_DENIED"),
        "{out}"
    );
}

#[test]
fn malformed_permission_flag_exits_2() {
    let dir = perm_project();
    let output = perm_run_in(&dir, &["--allow-env=bogus", "main.js"], &[]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("invalid permission flag"),
        "{}",
        stderr(&output)
    );
}

#[test]
fn permission_flags_rejected_on_add() {
    let dir = perm_project();
    let output = perm_run_in(&dir, &["--allow-env=read", "add", "foo"], &[]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("does not accept runtime permission flags"),
        "{}",
        stderr(&output)
    );
}

#[test]
#[cfg(all(feature = "vael-env", feature = "node-compat"))]
fn permission_env_var_scopes_run() {
    let dir = perm_project();
    let output = perm_run_in(
        &dir,
        &["main.js"],
        &[
            ("APP_X", "xval"),
            ("APP_PRIVATE", "secretval"),
            (
                "VAELJS_PERMISSIONS",
                "--allow-env=read@glob:APP_* --deny-env=read@key:APP_PRIVATE --allow-sys=stdout,stderr",
            ),
        ],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let out = stdout(&output);
    assert!(perm_contains_line(&out, "appx:xval"), "{out}");
    assert!(
        perm_contains_line(&out, "private:ERR:VAEL_PERMISSION_DENIED"),
        "{out}"
    );
    assert!(
        perm_contains_line(&out, "infile:ERR:ERR_ACCESS_DENIED"),
        "{out}"
    );
}

/// Phase 7 cutover: a bare invocation is deny-by-default (the CLI
/// baseline still lets `console.*` print and the entry file load, but
/// env/fs effects deny), while `--allow-all` preserves the old
/// unrestricted behavior.
#[test]
#[cfg(all(feature = "vael-env", feature = "node-compat"))]
fn default_invocation_is_deny_by_default_and_allow_all_unaffected() {
    let dir = perm_project();
    let output = perm_run_in(
        &dir,
        &["main.js"],
        &[("APP_X", "xval"), ("APP_PRIVATE", "secretval")],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let out = stdout(&output);
    assert!(
        perm_contains_line(&out, "appx:ERR:VAEL_PERMISSION_DENIED"),
        "{out}"
    );
    assert!(
        perm_contains_line(&out, "private:ERR:VAEL_PERMISSION_DENIED"),
        "{out}"
    );
    assert!(
        perm_contains_line(&out, "secretfile:ERR:ERR_ACCESS_DENIED"),
        "{out}"
    );
    assert!(
        perm_contains_line(&out, "writesecret:ERR:ERR_ACCESS_DENIED"),
        "{out}"
    );

    let output = perm_run_in(
        &dir,
        &["--allow-all", "main.js"],
        &[("APP_X", "xval"), ("APP_PRIVATE", "secretval")],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let out = stdout(&output);
    assert!(perm_contains_line(&out, "appx:xval"), "{out}");
    assert!(perm_contains_line(&out, "private:secretval"), "{out}");
    assert!(perm_contains_line(&out, "secretfile:top"), "{out}");
    assert!(perm_contains_line(&out, "writesecret:ok"), "{out}");
}

/// Phase 7 cutover (CLI): with no permission flags the CLI baseline
/// (`sys:stdout,stderr@resource:stdio` plus `fs:read` on the single
/// trusted entry file) keeps `console.*` and entry loading working,
/// while `vael:os/env`, `vael:fs` reads of other files, and `fetch`
/// deny by default. `--allow-all` opts back into unrestricted access.
/// Unix-only: checked host-fs resolution fails closed on Windows
/// (see `resolve_checked_host_path`), so the baseline cannot be
/// exercised there yet.
#[test]
#[cfg(all(unix, feature = "vael-env", feature = "node-compat"))]
fn cli_default_baseline_allows_console_and_entry_but_denies_ambient_io() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(&dir, "sibling.txt", "sibling-secret\n");

    // Console output works by default (baseline sys:stdout grant).
    let console = run_in(
        dir.path(),
        &["-e", "console.log('hi'); console.error('err');"],
    );
    assert!(console.status.success(), "{}", stderr(&console));
    assert_eq!(stdout(&console), "hi\n");
    assert_eq!(stderr(&console), "err\n");

    // Load-bearing default-network proof: a real listening loopback
    // server counts connections. The denied run must throw a permission
    // error with zero connections received (not merely fail to connect
    // to a dead port), and the `--allow-all` control below must connect.
    let (probe_port, fetch_connections, stop_fetch_server, fetch_server) = {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
        let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind loopback listener");
        let port = listener.local_addr().expect("listener addr").port();
        listener
            .set_nonblocking(true)
            .expect("listener nonblocking");
        let connections = Arc::new(AtomicUsize::new(0));
        let stop = Arc::new(AtomicBool::new(false));
        let server_connections = Arc::clone(&connections);
        let server_stop = Arc::clone(&stop);
        let server = std::thread::spawn(move || {
            while !server_stop.load(Ordering::SeqCst) {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        server_connections.fetch_add(1, Ordering::SeqCst);
                        use std::io::{Read as _, Write as _};
                        let mut buf = [0u8; 1024];
                        let _ = stream.read(&mut buf);
                        let _ = stream.write_all(
                            b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\nok",
                        );
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        std::thread::sleep(std::time::Duration::from_millis(10));
                    }
                    Err(_) => break,
                }
            }
        });
        (port, connections, stop, server)
    };

    // Env reads deny by default; net queries deny; fetch never connects.
    let probe = r#"
        import { get } from 'vael:os/env';
        try { get('P7_X'); console.log('env:ok'); }
        catch (e) { console.log('env:' + e.code); }
        const net = Vael.permissions.querySync({ domain: 'net', verb: 'connect', target: 'host:127.0.0.1:__PORT__' });
        console.log('net:' + net.state);
        try { await fetch('http://127.0.0.1:__PORT__/'); console.log('fetch:ok'); }
        catch (e) { console.log('fetch:' + e.code); }
        "#
    .replace("__PORT__", &probe_port.to_string());
    let denied = run_in(dir.path(), &["P7_X=1", "-e", &probe]);
    assert!(denied.status.success(), "{}", stderr(&denied));
    let out = stdout(&denied);
    assert!(
        perm_contains_line(&out, "env:VAEL_PERMISSION_DENIED"),
        "{out}"
    );
    assert!(perm_contains_line(&out, "net:denied"), "{out}");
    assert!(
        perm_contains_line(&out, "fetch:ERR_ACCESS_DENIED")
            || perm_contains_line(&out, "fetch:VAEL_PERMISSION_DENIED"),
        "default fetch must throw a permission-denied code, got: {out}"
    );
    assert!(!out.contains("fetch:ok"), "{out}");
    assert_eq!(
        fetch_connections.load(std::sync::atomic::Ordering::SeqCst),
        0,
        "denied default fetch must not open any connection"
    );

    // The baseline grants fs:read on the entry file itself only:
    // reading `./main.js` succeeds, reading a sibling file denies.
    write(
        &dir,
        "main.js",
        r#"
        import { readFileSync } from 'node:fs';
        const self = readFileSync('./main.js', 'utf8');
        console.log('self:' + self.includes('ENTRY_MARKER'));
        try { readFileSync('./sibling.txt', 'utf8'); console.log('sibling:ok'); }
        catch (e) { console.log('sibling:' + e.code); }
        // ENTRY_MARKER
        "#,
    );
    let entry_run = run_in(dir.path(), &["main.js"]);
    assert!(entry_run.status.success(), "{}", stderr(&entry_run));
    let out = stdout(&entry_run);
    assert!(perm_contains_line(&out, "self:true"), "{out}");
    assert!(
        perm_contains_line(&out, "sibling:ERR_ACCESS_DENIED"),
        "{out}"
    );

    // `--allow-all` grants env/fs/net again.
    let allowed_probe = probe.replace("get('P7_X')", "console.log('env:' + get('P7_X'))");
    let allowed = run_in(
        dir.path(),
        &["P7_X=1", "--allow-all", "-e", allowed_probe.as_str()],
    );
    assert!(allowed.status.success(), "{}", stderr(&allowed));
    let out = stdout(&allowed);
    assert!(perm_contains_line(&out, "env:1"), "{out}");
    assert!(perm_contains_line(&out, "net:granted"), "{out}");
    assert!(
        perm_contains_line(&out, "fetch:ok"),
        "allow-all fetch must connect: {out}"
    );
    assert!(
        fetch_connections.load(std::sync::atomic::Ordering::SeqCst) >= 1,
        "allow-all control must have opened a connection"
    );
    stop_fetch_server.store(true, std::sync::atomic::Ordering::SeqCst);
    fetch_server.join().expect("fetch counting server thread");

    let allowed_entry = run_in(dir.path(), &["--allow-all", "main.js"]);
    assert!(allowed_entry.status.success(), "{}", stderr(&allowed_entry));
    let out = stdout(&allowed_entry);
    assert!(perm_contains_line(&out, "sibling:ok"), "{out}");
}

/// Phase 7 cutover (CLI): the console baseline is removable with
/// `--deny-sys=stdout,stderr` or `--deny-all`.
#[test]
fn cli_deny_sys_and_deny_all_remove_the_console_baseline() {
    for args in [
        &["--deny-sys=stdout,stderr", "-e", "console.log('hi');"][..],
        &["--deny-all", "-e", "console.log('hi');"][..],
    ] {
        let output = run(&args.iter().map(std::ffi::OsStr::new).collect::<Vec<_>>());
        assert_eq!(
            output.status.code(),
            Some(1),
            "{args:?}: {}",
            stderr(&output)
        );
        assert_eq!(stdout(&output), "", "{args:?}");
    }
}

/// Rev #1: adding a scoped grant must not drop the CLI baseline. With
/// only `--allow-env=read@key:FOO`, `console.log` and reading the entry
/// file itself still work (baseline), the granted key reads, and every
/// other env/fs effect still denies. An explicit
/// `--deny-sys=stdout,stderr` still removes the console baseline.
#[test]
#[cfg(all(unix, feature = "vael-env", feature = "node-compat"))]
fn cli_scoped_grant_keeps_console_and_entry_baseline() {
    let dir = tempfile::tempdir().expect("temp dir");
    write(&dir, "sibling.txt", "sibling-secret\n");
    write(
        &dir,
        "main.js",
        r#"        import { get } from 'vael:os/env';
        import { readFileSync } from 'node:fs';
        console.log('hello');
        function attempt(label, fn) {
          try { console.log(label + ':' + fn()); }
          catch (e) { console.log(label + ':ERR:' + e.code); }
        }
        attempt('foo', () => get('FOO'));
        attempt('bar', () => get('BAR'));
        attempt('self', () => String(readFileSync('./main.js', 'utf8').includes('ENTRY_MARKER')));
        attempt('sibling', () => readFileSync('./sibling.txt', 'utf8'));
        // ENTRY_MARKER"#,
    );

    let output = perm_run_in(
        &dir,
        &["--allow-env=read@key:FOO", "main.js"],
        &[("FOO", "fooval"), ("BAR", "barval")],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let out = stdout(&output);
    assert!(perm_contains_line(&out, "hello"), "{out}");
    assert!(perm_contains_line(&out, "foo:fooval"), "{out}");
    assert!(
        perm_contains_line(&out, "bar:ERR:VAEL_PERMISSION_DENIED"),
        "{out}"
    );
    assert!(perm_contains_line(&out, "self:true"), "{out}");
    assert!(
        perm_contains_line(&out, "sibling:ERR:ERR_ACCESS_DENIED"),
        "{out}"
    );

    // The explicit deny still wins over the composed baseline.
    let denied = perm_run_in(
        &dir,
        &[
            "--allow-env=read@key:FOO",
            "--deny-sys=stdout,stderr",
            "main.js",
        ],
        &[("FOO", "fooval"), ("BAR", "barval")],
    );
    assert_eq!(denied.status.code(), Some(1), "{}", stderr(&denied));
    assert_eq!(stdout(&denied), "");
}

#[test]
#[cfg(all(feature = "vael-env", feature = "node-compat"))]
fn explicit_allow_intersects_manifest_and_never_widens_it() {
    let dir = perm_project();
    write(
        &dir,
        "vael.jsonc",
        "{ \"name\": \"@scope/permtest\", \"permissions\": { \"allow\": [ { \"domain\": \"fs\", \"verbs\": [\"read\", \"list\"], \"target\": \"tree:./in\" }, { \"domain\": \"sys\", \"verbs\": [\"stdout\", \"stderr\"] } ] } }\n",
    );
    let output = perm_run_in(
        &dir,
        &[
            "--allow-env=read@glob:APP_*",
            "--allow-sys=stdout,stderr",
            "main.js",
        ],
        &[("APP_X", "xval")],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let out = stdout(&output);
    assert!(
        perm_contains_line(&out, "infile:ERR:ERR_ACCESS_DENIED"),
        "{out}"
    );
    assert!(
        perm_contains_line(&out, "appx:ERR:VAEL_PERMISSION_DENIED"),
        "{out}"
    );
}

#[test]
#[cfg(all(feature = "vael-env", feature = "node-compat"))]
fn workspace_member_cannot_widen_root_permissions() {
    let dir = perm_project();
    write(
        &dir,
        "vael.jsonc",
        "{ \"name\": \"@scope/wsroot\", \"workspaces\": [\"packages/*\"], \"permissions\": { \"allow\": [ { \"domain\": \"env\", \"verbs\": [\"read\"], \"target\": \"glob:APP_*\" }, { \"domain\": \"sys\", \"verbs\": [\"stdout\", \"stderr\"] } ] } }\n",
    );
    write(
        &dir,
        "packages/a/vael.jsonc",
        "{ \"name\": \"@scope/a\", \"permissions\": { \"allow\": [ { \"domain\": \"env\", \"verbs\": [\"read\"], \"target\": \"glob:APP_*\" }, { \"domain\": \"fs\", \"verbs\": [\"read\", \"list\"], \"target\": \"tree:./in\" }, { \"domain\": \"sys\", \"verbs\": [\"stdout\", \"stderr\"] } ] } }\n",
    );
    write(&dir, "packages/a/in/a.txt", "hello\n");
    write(&dir, "packages/a/secret/b.txt", "top\n");
    fs::create_dir_all(dir.path().join("packages/a/out")).expect("create member out dir");
    write(&dir, "packages/a/main.js", PERMISSION_PROBE_SCRIPT);
    let output = perm_run_in(
        &dir,
        &["packages/a/main.js"],
        &[("APP_X", "xval"), ("APP_PRIVATE", "secretval")],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let out = stdout(&output);
    assert!(perm_contains_line(&out, "appx:xval"), "{out}");
    assert!(
        perm_contains_line(&out, "infile:ERR:ERR_ACCESS_DENIED"),
        "{out}"
    );
}

#[test]
#[cfg(all(feature = "vael-env", feature = "node-compat"))]
fn only_explicit_ignores_malformed_manifest_permissions() {
    let dir = perm_project();
    write(
        &dir,
        "vael.jsonc",
        "{ \"name\": \"@scope/permtest\", \"permissions\": { \"allow\": [ { \"domain\": \"fs\", \"verbs\": [\"bogusverb\"], \"target\": \"tree:./in\" } ] } }\n",
    );
    let output = perm_run_in(
        &dir,
        &["--only-explicit", "--allow-sys=stdout,stderr", "main.js"],
        &[("APP_X", "xval")],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let out = stdout(&output);
    assert!(
        perm_contains_line(&out, "appx:ERR:VAEL_PERMISSION_DENIED"),
        "{out}"
    );
    let output = perm_run_in(&dir, &["main.js"], &[("APP_X", "xval")]);
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
}

#[test]
fn policy_missing_and_invalid_paths_fail_closed_at_startup() {
    // Zero-import script: startup rejection happens before execution, so
    // this case must run even under `--no-default-features`, where the
    // probe script's `vael:os/env`/`node:fs` imports are unavailable.
    let dir = perm_project();
    write(&dir, "main.js", "console.log(\"ok\");\n");
    for args in [
        &["--policy", "main.js"][..],
        &["--policy=", "main.js"][..],
        &["--policy=missing-policy.js", "main.js"][..],
        &["--policy=in", "main.js"][..],
    ] {
        let output = perm_run_in(&dir, args, &[]);
        assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    }
    // Missing env policy file also fails closed at startup.
    let output = perm_run_in(
        &dir,
        &["main.js"],
        &[("VAELJS_POLICY", "missing-policy.js")],
    );
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("cannot read policy file"),
        "{}",
        stderr(&output)
    );
}

#[test]
#[cfg(all(feature = "vael-env", feature = "node-compat"))]
fn policy_flag_and_env_enforce_in_guest() {
    let dir = perm_project();
    write(
        &dir,
        "policy.js",
        "Vael.permissions.on(\"env:read\", (info) => info.key !== \"APP_X\");\n",
    );
    // CLI --policy: APP_X is granted by flag but vetoed by the policy VM;
    // APP_PRIVATE passes both the flag layer and the policy.
    let output = perm_run_in(
        &dir,
        &[
            "--allow-env=read@glob:APP_*",
            "--allow-sys=stdout,stderr",
            "--policy=policy.js",
            "main.js",
        ],
        &[("APP_X", "xval"), ("APP_PRIVATE", "secretval")],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let out = stdout(&output);
    assert!(
        perm_contains_line(&out, "appx:ERR:VAEL_PERMISSION_DENIED"),
        "{out}"
    );
    assert!(perm_contains_line(&out, "private:secretval"), "{out}");

    // VAELJS_POLICY loads the same script when no CLI policy is given.
    let output = perm_run_in(
        &dir,
        &[
            "--allow-env=read@glob:APP_*",
            "--allow-sys=stdout,stderr",
            "main.js",
        ],
        &[
            ("APP_X", "xval"),
            ("APP_PRIVATE", "secretval"),
            ("VAELJS_POLICY", "policy.js"),
        ],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let out = stdout(&output);
    assert!(
        perm_contains_line(&out, "appx:ERR:VAEL_PERMISSION_DENIED"),
        "{out}"
    );

    // CLI --policy overrides VAELJS_POLICY.
    write(
        &dir,
        "policy-allow.js",
        "Vael.permissions.on(\"env:read\", () => true);\n",
    );
    let output = perm_run_in(
        &dir,
        &[
            "--allow-env=read@glob:APP_*",
            "--allow-sys=stdout,stderr",
            "--policy=policy-allow.js",
            "main.js",
        ],
        &[
            ("APP_X", "xval"),
            ("APP_PRIVATE", "secretval"),
            ("VAELJS_POLICY", "policy.js"),
        ],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let out = stdout(&output);
    assert!(perm_contains_line(&out, "appx:xval"), "{out}");
}

#[test]
#[cfg(all(feature = "vael-env", feature = "node-compat"))]
fn policy_only_explicit_ignores_policy_env() {
    let dir = perm_project();
    let output = perm_run_in(
        &dir,
        &[
            "--only-explicit",
            "--allow-env=read@glob:APP_*",
            "--allow-sys=stdout,stderr",
            "main.js",
        ],
        &[("VAELJS_POLICY", "policy.js"), ("APP_X", "xval")],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    assert!(
        perm_contains_line(&stdout(&output), "appx:xval"),
        "{}",
        stdout(&output)
    );
}

#[test]
#[cfg(all(feature = "vael-env", feature = "node-compat"))]
fn policy_cli_overrides_malformed_policy_env() {
    let dir = perm_project();
    write(
        &dir,
        "policy.js",
        "Vael.permissions.on(\"env:read\", (info) => info.key !== \"APP_X\");\n",
    );
    // A whitespace-only (malformed) VAELJS_POLICY is overridden by the
    // explicit CLI --policy and must not fail startup; the CLI policy
    // still enforces (APP_X vetoed, APP_PRIVATE allowed).
    let output = perm_run_in(
        &dir,
        &[
            "--allow-env=read@glob:APP_*",
            "--allow-sys=stdout,stderr",
            "--policy=policy.js",
            "main.js",
        ],
        &[
            ("APP_X", "xval"),
            ("APP_PRIVATE", "secretval"),
            ("VAELJS_POLICY", "   "),
        ],
    );
    assert!(output.status.success(), "{}", stderr(&output));
    let out = stdout(&output);
    assert!(
        perm_contains_line(&out, "appx:ERR:VAEL_PERMISSION_DENIED"),
        "{out}"
    );
    assert!(perm_contains_line(&out, "private:secretval"), "{out}");
}

#[test]
fn positive_native_env_rules_fail_closed() {
    // Zero-import script: native-rule rejection happens at startup,
    // before execution, and the `--only-explicit` follow-up only
    // asserts success, so this case must run even under
    // `--no-default-features`.
    let dir = perm_project();
    write(&dir, "main.js", "console.log(\"ok\");\n");
    for envs in [
        &[("VAELJS_ALLOW_NATIVE", "1")][..],
        &[("VAELJS_PERMISSIONS", "--allow-native=load")][..],
    ] {
        let output = perm_run_in(&dir, &["main.js"], envs);
        assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
        assert!(
            stderr(&output).contains("ERR_NATIVE_UNSUPPORTED_ENGINE"),
            "{}",
            stderr(&output)
        );
    }
    // `--only-explicit` ignores the environment entirely.
    let output = perm_run_in(
        &dir,
        &["--only-explicit", "--allow-sys=stdout,stderr", "main.js"],
        &[("VAELJS_ALLOW_NATIVE", "1")],
    );
    assert!(output.status.success(), "{}", stderr(&output));
}

#[cfg(unix)]
#[test]
#[cfg(all(feature = "vael-env", feature = "node-compat"))]
fn policy_cli_overrides_non_utf8_policy_env() {
    use std::os::unix::ffi::OsStringExt;
    let dir = perm_project();
    write(
        &dir,
        "policy.js",
        "Vael.permissions.on(\"env:read\", (info) => info.key !== \"APP_X\");\n",
    );
    // A non-UTF-8 VAELJS_POLICY is overridden by the explicit CLI
    // --policy: it is skipped before UTF-8 validation, so startup
    // succeeds (exit 0) and the CLI policy still enforces.
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_vjs-lite"));
    command.current_dir(dir.path());
    command.args([
        "--allow-env=read@glob:APP_*",
        "--allow-sys=stdout,stderr",
        "--policy=policy.js",
        "main.js",
    ]);
    command.env("APP_X", "xval");
    command.env("APP_PRIVATE", "secretval");
    command.env(
        std::ffi::OsString::from_vec(b"VAELJS_POLICY".to_vec()),
        std::ffi::OsString::from_vec(vec![0xff]),
    );
    let output = command.output().expect("run vaeljs-lite");
    assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
    let out = stdout(&output);
    assert!(
        perm_contains_line(&out, "appx:ERR:VAEL_PERMISSION_DENIED"),
        "{out}"
    );
    assert!(perm_contains_line(&out, "private:secretval"), "{out}");
}

#[cfg(unix)]
#[test]
fn non_utf8_permission_env_fails_closed() {
    use std::os::unix::ffi::OsStringExt;
    let dir = perm_project();
    let mut command = std::process::Command::new(env!("CARGO_BIN_EXE_vjs-lite"));
    command.env_remove("VAELJS_ALLOW_REMOTE");
    command.env_remove("VAELJS_NODE_GLOBALS");
    command.env_remove("VAELJS_TEST_JOBS");
    command.env_remove("VAELJS_INTERNAL_TEST_WORKER");
    command.env_remove("VAELJS_INTERNAL_TEST_MANIFEST_SHA256");
    command.current_dir(dir.path());
    command.arg("main.js");
    command.env(
        std::ffi::OsString::from_vec(b"VAELJS_DENY_FS".to_vec()),
        std::ffi::OsString::from_vec(vec![0xff, 0xfe]),
    );
    let output = command.output().expect("run vaeljs-lite");
    assert_eq!(output.status.code(), Some(2), "{}", stderr(&output));
    assert!(
        stderr(&output).contains("VAELJS_DENY_FS"),
        "{}",
        stderr(&output)
    );
}

#[cfg(feature = "npm")]
#[test]
fn link_and_unlink_local_package_end_to_end() {
    let data_dir = tempfile::tempdir().expect("temp data dir");
    let home_dir = tempfile::tempdir().expect("temp home dir");
    let pkg_dir = tempfile::tempdir().expect("temp pkg dir");
    let app_dir = tempfile::tempdir().expect("temp app dir");
    let pkg = pkg_dir.path();
    let app = app_dir.path();
    write(
        &pkg_dir,
        "package.json",
        r#"{"name":"my-local-pkg","version":"1.0.0","type":"module","exports":"./index.js"}"#,
    );
    write(&pkg_dir, "index.js", "export const value = 41;\n");
    write(
        &app_dir,
        "vael.jsonc",
        "{\n  // keep this comment\n  \"name\": \"@app/demo\",\n  \"imports\": {}\n}\n",
    );
    write(
        &app_dir,
        "main.js",
        "import { value } from \"my-local-pkg\";\nconsole.log(value);\n",
    );

    let link_cmd = |dir: &std::path::Path| {
        let mut command = Command::new(env!("CARGO_BIN_EXE_vjs-lite"));
        command.env_remove("VAELJS_ALLOW_REMOTE");
        command.env_remove("VAELJS_NODE_GLOBALS");
        command.env_remove("VAELJS_TEST_JOBS");
        command.env_remove("VAELJS_INTERNAL_TEST_WORKER");
        command.env_remove("VAELJS_INTERNAL_TEST_MANIFEST_SHA256");
        for name in [
            "VAELJS_ALLOW_ALL",
            "VAELJS_DENY_ALL",
            "VAELJS_ALLOW_FS",
            "VAELJS_ALLOW_ENV",
            "VAELJS_ALLOW_NET",
            "VAELJS_ALLOW_RUN",
            "VAELJS_ALLOW_FFI",
            "VAELJS_ALLOW_NATIVE",
            "VAELJS_ALLOW_SYS",
            "VAELJS_DENY_FS",
            "VAELJS_DENY_ENV",
            "VAELJS_DENY_NET",
            "VAELJS_DENY_RUN",
            "VAELJS_DENY_FFI",
            "VAELJS_DENY_NATIVE",
            "VAELJS_DENY_SYS",
            "VAELJS_PERMISSIONS",
            "VAELJS_POLICY",
        ] {
            command.env_remove(name);
        }
        command
            .current_dir(dir)
            .env("XDG_DATA_HOME", data_dir.path())
            .env("HOME", home_dir.path());
        command
    };

    // Register globally from the package directory.
    let registered = link_cmd(pkg).arg("link").output().expect("spawn link");
    assert!(registered.status.success(), "{}", stderr(&registered));
    assert!(stdout(&registered).contains("linked my-local-pkg"));
    let registry = fs::read_to_string(data_dir.path().join("vaeljs/links.json")).unwrap();
    assert!(registry.contains("\"my-local-pkg\""), "{registry}");

    // Link into the consumer project and run against the live files.
    let linked = link_cmd(app)
        .args(["link", "my-local-pkg"])
        .output()
        .expect("spawn link pkg");
    assert!(linked.status.success(), "{}", stderr(&linked));
    let manifest = fs::read_to_string(app.join("vael.jsonc")).unwrap();
    assert!(manifest.contains("// keep this comment"), "{manifest}");
    assert!(
        manifest.contains("\"my-local-pkg\": \"file://"),
        "{manifest}"
    );

    let first = link_cmd(app)
        .args(["--allow-all", "main.js"])
        .output()
        .expect("spawn main");
    assert!(first.status.success(), "{}", stderr(&first));
    assert_eq!(stdout(&first), "41\n");

    // Live edits are seen immediately, with no reinstall.
    fs::write(pkg.join("index.js"), "export const value = 99;\n").unwrap();
    let second = link_cmd(app)
        .args(["--allow-all", "main.js"])
        .output()
        .expect("spawn main again");
    assert!(second.status.success(), "{}", stderr(&second));
    assert_eq!(stdout(&second), "99\n");

    // Unlink from the project, then unregister globally.
    let unlinked = link_cmd(app)
        .args(["unlink", "my-local-pkg"])
        .output()
        .expect("spawn unlink pkg");
    assert!(unlinked.status.success(), "{}", stderr(&unlinked));
    let manifest = fs::read_to_string(app.join("vael.jsonc")).unwrap();
    assert!(!manifest.contains("my-local-pkg"), "{manifest}");
    assert!(manifest.contains("// keep this comment"), "{manifest}");
    let rerun = link_cmd(app)
        .args(["--allow-all", "main.js"])
        .output()
        .expect("spawn main unlinked");
    assert!(!rerun.status.success());

    let unregistered = link_cmd(pkg).arg("unlink").output().expect("spawn unlink");
    assert!(unregistered.status.success(), "{}", stderr(&unregistered));
    assert!(stdout(&unregistered).contains("unlinked my-local-pkg"));
    let again = link_cmd(pkg)
        .arg("unlink")
        .output()
        .expect("spawn unlink again");
    assert_eq!(again.status.code(), Some(2), "{}", stderr(&again));

    let ghost = link_cmd(app)
        .args(["link", "my-local-pkg"])
        .output()
        .expect("spawn link unregistered");
    assert_eq!(ghost.status.code(), Some(2), "{}", stderr(&ghost));
    assert!(
        stderr(&ghost).contains("not registered"),
        "{}",
        stderr(&ghost)
    );

    // Errors: missing package.json on register.
    let empty_dir = tempfile::tempdir().expect("temp empty dir");
    let missing = link_cmd(empty_dir.path())
        .arg("link")
        .output()
        .expect("spawn link empty");
    assert_eq!(missing.status.code(), Some(2), "{}", stderr(&missing));
    assert!(
        stderr(&missing).contains("package.json"),
        "{}",
        stderr(&missing)
    );

    // Flag rejection parity with the maintenance commands.
    for args in [
        vec!["link", "--no-config"],
        vec!["unlink", "--no-npm"],
        vec!["link", "--allow-native"],
        vec!["unlink", "--node-globals"],
        vec!["link", "--frozen-lockfile"],
        vec!["unlink", "--deny-net"],
        vec!["--allow-all", "unlink"],
        vec!["--no-npm", "link"],
    ] {
        let out = link_cmd(app)
            .args(&args)
            .output()
            .expect("spawn rejected link");
        assert_eq!(out.status.code(), Some(2), "{args:?}: {}", stderr(&out));
    }

    for help_cmd in ["link", "unlink"] {
        let help = link_cmd(app)
            .args([help_cmd, "--help"])
            .output()
            .expect("spawn link help");
        assert!(help.status.success(), "{help_cmd}: {}", stderr(&help));
        assert!(stdout(&help).contains(help_cmd), "{}", stdout(&help));
    }
}

/// `--env-file` / CA-store coverage: startup flag extraction, dotenv
/// precedence, and live loopback TLS against a self-signed server whose
/// certificate is trusted only through the extra-CA mechanisms.
mod ca_envfile_startup {
    use super::*;
    #[cfg(feature = "node-compat")]
    use std::net::TcpListener;
    use std::process::Output;
    #[cfg(feature = "node-compat")]
    use std::sync::Arc;
    #[cfg(feature = "node-compat")]
    use std::thread;
    #[cfg(feature = "node-compat")]
    use std::time::Duration;

    /// Minimal stand-in for the vjs suite's `Project` helper.
    struct Project {
        dir: tempfile::TempDir,
    }

    impl Project {
        fn new() -> Self {
            Self {
                dir: tempfile::tempdir().expect("temp dir"),
            }
        }

        fn path(&self, relative: &str) -> std::path::PathBuf {
            self.dir.path().join(relative)
        }

        fn write(&self, relative: &str, source: &str) -> std::path::PathBuf {
            let path = self.path(relative);
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).expect("create parent");
            }
            fs::write(&path, source).expect("write source");
            path
        }
    }

    /// Builds a binary command with ambient CA/permission variables
    /// removed and `envs` applied.
    fn ca_test_command(envs: &[(&str, &str)]) -> Command {
        let mut command = Command::new(env!("CARGO_BIN_EXE_vjs-lite"));
        for name in [
            "VAELJS_ALLOW_REMOTE",
            "VAELJS_NODE_GLOBALS",
            "VAELJS_ALLOW_ALL",
            "VAELJS_DENY_ALL",
            "VAELJS_ALLOW_FS",
            "VAELJS_ALLOW_ENV",
            "VAELJS_ALLOW_NET",
            "VAELJS_ALLOW_RUN",
            "VAELJS_ALLOW_FFI",
            "VAELJS_ALLOW_NATIVE",
            "VAELJS_ALLOW_SYS",
            "VAELJS_DENY_FS",
            "VAELJS_DENY_ENV",
            "VAELJS_DENY_NET",
            "VAELJS_DENY_RUN",
            "VAELJS_DENY_FFI",
            "VAELJS_DENY_NATIVE",
            "VAELJS_DENY_SYS",
            "VAELJS_PERMISSIONS",
            "VAELJS_POLICY",
            "VAEL_EXTRA_CA_CERTS",
            "NODE_EXTRA_CA_CERTS",
            "SSL_CERT_FILE",
            "SSL_CERT_DIR",
        ] {
            command.env_remove(name);
        }
        for (key, value) in envs {
            command.env(key, value);
        }
        command
    }

    fn ca_test_run(envs: &[(&str, &str)], args: &[&str]) -> Output {
        let mut command = ca_test_command(envs);
        command
            .args(args)
            .output()
            .expect("spawn CLI for CA/env-file test")
    }

    /// Loopback HTTPS server presenting one self-signed certificate for
    /// 127.0.0.1. The same PEM is the trust anchor handed to the CLI via
    /// `VAEL_EXTRA_CA_CERTS` / `NODE_EXTRA_CA_CERTS` / `SSL_CERT_FILE` /
    /// `SSL_CERT_DIR` / `--env-file`.
    #[cfg(feature = "node-compat")]
    struct CaTlsServer {
        port: u16,
        stop: Arc<std::sync::atomic::AtomicBool>,
        handle: Option<std::thread::JoinHandle<()>>,
    }

    #[cfg(feature = "node-compat")]
    impl Drop for CaTlsServer {
        fn drop(&mut self) {
            self.stop.store(true, std::sync::atomic::Ordering::Relaxed);
            let _ = std::net::TcpStream::connect(("127.0.0.1", self.port));
            if let Some(handle) = self.handle.take() {
                let _ = handle.join();
            }
        }
    }

    #[cfg(feature = "node-compat")]
    fn start_ca_tls_server() -> (CaTlsServer, String) {
        use std::io::{Read as _, Write as _};
        let certified = rcgen::generate_simple_self_signed(vec!["127.0.0.1".to_string()])
            .expect("self-signed cert");
        let cert_pem = certified.cert.pem();
        let config = {
            #[allow(deprecated)]
            let provider = Arc::new(rustls::crypto::ring::default_provider());
            rustls::ServerConfig::builder_with_provider(provider)
        }
        .with_safe_default_protocol_versions()
        .expect("protocol versions")
        .with_no_client_auth()
        .with_single_cert(
            vec![rustls::pki_types::CertificateDer::from(
                certified.cert.der().to_vec(),
            )],
            rustls::pki_types::PrivateKeyDer::Pkcs8(rustls::pki_types::PrivatePkcs8KeyDer::from(
                certified.signing_key.serialize_der(),
            )),
        )
        .expect("server config");
        let config = Arc::new(config);
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("bind TLS server");
        let port = listener.local_addr().expect("addr").port();
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop_thread = Arc::clone(&stop);
        let handle = thread::spawn(move || {
            for stream in listener.incoming() {
                if stop_thread.load(std::sync::atomic::Ordering::Relaxed) {
                    break;
                }
                let Ok(tcp) = stream else { continue };
                let _ = tcp.set_read_timeout(Some(Duration::from_secs(10)));
                let Ok(connection) = rustls::ServerConnection::new(config.clone()) else {
                    continue;
                };
                let mut tls = rustls::StreamOwned::new(connection, tcp);
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                while !buf.windows(4).any(|w| w == b"\r\n\r\n") && buf.len() < 65_536 {
                    match tls.read(&mut chunk) {
                        Ok(0) | Err(_) => break,
                        Ok(n) => buf.extend_from_slice(&chunk[..n]),
                    }
                }
                let header = "HTTP/1.1 200 OK\r\ncontent-type: text/plain\r\ncontent-length: 9\r\nconnection: close\r\n\r\nhello-tls";
                let _ = tls.write_all(header.as_bytes());
                let _ = tls.flush();
            }
        });
        (
            CaTlsServer {
                port,
                stop,
                handle: Some(handle),
            },
            cert_pem,
        )
    }

    const SHOW_ENV_SCRIPT: &str = r#"
import { get } from "vael:os/env";
console.log([get("AAA"), get("BBB"), get("PROC"), get("INLINE_ONLY")].map((v) => v ?? "unset").join("|"));
"#;

    #[cfg(feature = "node-compat")]
    const FETCH_SCRIPT: &str = r#"
try {
  const response = await fetch(process.argv[2]);
  console.log("FETCH_OK", await response.text());
} catch {
  console.log("FETCH_FAIL");
}
"#;

    #[cfg(feature = "node-compat")]
    const HTTPS_SCRIPT: &str = r#"
import https from "node:https";
https.get(process.argv[2], (res) => {
  let body = "";
  res.on("data", (chunk) => { body += chunk; });
  res.on("end", () => console.log("HTTPS_OK", body.trim()));
}).on("error", () => console.log("HTTPS_FAIL"));
"#;

    // The script imports `vael:os/env`, which a `--no-default-features`
    // build without `vael-env` cannot resolve (same gating as the
    // `vael:os/env` eval example in `expected_help` above).
    #[cfg(feature = "vael-env")]
    #[test]
    fn env_file_precedence_missing_and_invalid() {
        let project = Project::new();
        let script = project.write("show.mjs", SHOW_ENV_SCRIPT);
        let one = project.write("one.env", "AAA=fromfile\nBBB=fileb\nPROC=fileval\n");
        let two = project.write("two.env", "BBB=second\n");
        let script = script.to_str().expect("utf8 script path");
        let one = one.to_str().expect("utf8 env path");
        let two = two.to_str().expect("utf8 env path");

        // Existing process env wins over files; inline wins over both;
        // the later file overrides the earlier for unset keys.
        let output = ca_test_run(
            &[("PROC", "processval")],
            &[
                "--env-file",
                one,
                &format!("--env-file={two}"),
                "BBB=inlineval",
                "INLINE_ONLY=x",
                "--allow-all",
                script,
            ],
        );
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        assert_eq!(stdout(&output), "fromfile|inlineval|processval|x\n");

        // Missing required file fails loudly with exit 2.
        let missing = project.path("absent.env");
        let missing = missing.to_str().expect("utf8 missing path");
        let output = ca_test_run(&[], &["--env-file", missing, "--allow-all", script]);
        assert_eq!(output.status.code(), Some(2), "{}", stdout(&output));
        assert!(stderr(&output).contains("not found"), "{}", stderr(&output));

        // Missing optional file is skipped silently.
        let output = ca_test_run(
            &[],
            &["--env-file-if-exists", missing, "--allow-all", script],
        );
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        assert_eq!(stdout(&output), "unset|unset|unset|unset\n");

        // Invalid syntax still fails for the optional form.
        let bad = project.write("bad.env", "A=\"unterminated\n");
        let bad = bad.to_str().expect("utf8 bad path");
        let output = ca_test_run(
            &[],
            &[
                &format!("--env-file-if-exists={bad}"),
                "--allow-all",
                script,
            ],
        );
        assert_eq!(output.status.code(), Some(2), "{}", stdout(&output));
        assert!(
            stderr(&output).contains("parse error"),
            "{}",
            stderr(&output)
        );
    }

    #[cfg(feature = "vael-env")]
    #[test]
    fn env_file_trailing_question_mark_optional() {
        let project = Project::new();
        let script = project.write("show.mjs", SHOW_ENV_SCRIPT);
        let script = script.to_str().expect("utf8 script path");
        let existing = project.write("existing.env", "AAA=fromfile\nBBB=fileb\nPROC=fileval\n");
        let existing = existing.to_str().expect("utf8 env path");
        let two = project.write("two.env", "BBB=second\n");
        let two = two.to_str().expect("utf8 env path");
        let missing = project.path("missing.env");
        let missing = missing.to_str().expect("utf8 missing path");
        let missing_q = format!("{missing}?");
        let existing_q = format!("{existing}?");
        let two_q = format!("{two}?");

        // Missing optional (`?`) file is skipped silently.
        let output = ca_test_run(&[], &["--env-file", &missing_q, "--allow-all", script]);
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        assert_eq!(stdout(&output), "unset|unset|unset|unset\n");

        // Existing optional (`?`) file loads its variables.
        let output = ca_test_run(&[], &["--env-file", &existing_q, "--allow-all", script]);
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        assert_eq!(stdout(&output), "fromfile|fileb|fileval|unset\n");

        // The `--env-file=<path>?` form behaves identically.
        let missing_eq = format!("--env-file={missing_q}");
        let output = ca_test_run(&[], &[&missing_eq, "--allow-all", script]);
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        assert_eq!(stdout(&output), "unset|unset|unset|unset\n");
        let existing_eq = format!("--env-file={existing_q}");
        let output = ca_test_run(&[], &[&existing_eq, "--allow-all", script]);
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        assert_eq!(stdout(&output), "fromfile|fileb|fileval|unset\n");

        // Precedence is preserved mixing required, optional, process env,
        // and inline assignments (inline > process > later file > earlier).
        let output = ca_test_run(
            &[("PROC", "processval")],
            &[
                "--env-file",
                existing,
                "--env-file",
                &two_q,
                "--env-file",
                &missing_q,
                "BBB=inlineval",
                "INLINE_ONLY=x",
                "--allow-all",
                script,
            ],
        );
        assert_eq!(output.status.code(), Some(0), "{}", stderr(&output));
        assert_eq!(stdout(&output), "fromfile|inlineval|processval|x\n");
    }

    #[test]
    fn env_file_trailing_question_mark_still_fails_closed() {
        let project = Project::new();
        let script = project.write("show.mjs", SHOW_ENV_SCRIPT);
        let script = script.to_str().expect("utf8 script path");

        // Malformed existing file still fails with the `?` marker.
        let bad = project.write("bad.env", "A=\"unterminated\n");
        let bad = bad.to_str().expect("utf8 bad path");
        let bad_q = format!("{bad}?");
        let output = ca_test_run(&[], &["--env-file", &bad_q, "--allow-all", script]);
        assert_eq!(output.status.code(), Some(2), "{}", stdout(&output));
        assert!(
            stderr(&output).contains("parse error"),
            "{}",
            stderr(&output)
        );

        // Privileged keys still fail with the `?` marker.
        let privileged = project.write("priv.env", "VAELJS_ALLOW_ALL=1\n");
        let privileged = privileged.to_str().expect("utf8 env path");
        let privileged_q = format!("{privileged}?");
        let output = ca_test_run(
            &[],
            &[&format!("--env-file={privileged_q}"), "--allow-all", script],
        );
        assert_eq!(output.status.code(), Some(2), "{}", stdout(&output));
        assert!(
            stderr(&output).contains("not allowed in --env-file"),
            "{}",
            stderr(&output)
        );

        // A directory still fails with the `?` marker. On Windows opening
        // a directory fails with Access Denied before any regular-file
        // check, so accept either that OS error or the plain-file error
        // there; elsewhere the `is not a file` message is expected.
        let dir = project.path("dir.env");
        fs::create_dir_all(&dir).expect("create env dir");
        let dir = dir.to_str().expect("utf8 dir path");
        let dir_q = format!("{dir}?");
        let output = ca_test_run(&[], &["--env-file", &dir_q, "--allow-all", script]);
        assert_eq!(output.status.code(), Some(2), "{}", stdout(&output));
        let message = stderr(&output);
        assert!(!message.trim().is_empty(), "{message}");
        assert!(message.contains(dir), "{message}");
        #[cfg(windows)]
        assert!(
            message.contains("is not a file")
                || message.contains("not a regular file")
                || message.contains("cannot read env file")
                || message.to_ascii_lowercase().contains("access"),
            "{message}"
        );
        #[cfg(not(windows))]
        assert!(message.contains("is not a file"), "{message}");

        // Degenerate `?` (empty path after stripping) is a usage error.
        for args in [
            vec!["--env-file", "?", "--allow-all", script],
            vec!["--env-file=?", "--allow-all", script],
        ] {
            let output = ca_test_run(&[], &args);
            assert_eq!(output.status.code(), Some(2), "{}", stdout(&output));
            assert!(
                stderr(&output).contains("requires a non-empty path"),
                "{}",
                stderr(&output)
            );
        }
    }

    #[test]
    fn env_file_rejects_privileged_keys() {
        let project = Project::new();
        let script = project.write("show.mjs", SHOW_ENV_SCRIPT);
        let script = script.to_str().expect("utf8 script path");
        for (name, line, key) in [
            ("allow.env", "VAELJS_ALLOW_ALL=1\n", "VAELJS_ALLOW_ALL"),
            ("home.env", "HOME=/evil\n", "HOME"),
            (
                "lower.env",
                "vaeljs_permissions=all\n",
                "vaeljs_permissions",
            ),
        ] {
            let env_path = project.write(name, line);
            let env_path = env_path.to_str().expect("utf8 env path");
            let output = ca_test_run(&[], &["--env-file", env_path, "--allow-all", script]);
            assert_eq!(output.status.code(), Some(2), "{}", stdout(&output));
            assert!(stderr(&output).contains(key), "{}", stderr(&output));
            assert!(
                stderr(&output).contains("not allowed in --env-file"),
                "{}",
                stderr(&output)
            );
            assert!(!stderr(&output).contains("/evil"), "{}", stderr(&output));
        }
        // CA-trust keys remain allowed from an env file.
        let ca_env = project.write("caok.env", "VAEL_EXTRA_CA_CERTS=/nonexistent/ca.pem\n");
        let ca_env = ca_env.to_str().expect("utf8 env path");
        let output = ca_test_run(&[], &["--env-file", ca_env, "--allow-all", script]);
        // Reaches CA resolution, which then fails on the missing CA file
        // (proving the key itself was accepted from the env file).
        assert_eq!(output.status.code(), Some(2), "{}", stdout(&output));
        assert!(
            stderr(&output).contains("VAEL_EXTRA_CA_CERTS"),
            "{}",
            stderr(&output)
        );
    }

    // `--node-globals` and `node:https` need a `node-compat` build; a
    // `--no-default-features` build rejects `--node-globals` at startup.
    #[cfg(feature = "node-compat")]
    #[test]
    fn tls_extra_ca_env_vars_enable_fetch_and_https() {
        let (server, cert_pem) = start_ca_tls_server();
        let project = Project::new();
        let ca_path = project.path("ca.pem");
        fs::write(&ca_path, &cert_pem).expect("write CA pem");
        let ca = ca_path.to_str().expect("utf8 ca path");
        let url = format!("https://127.0.0.1:{}/body.txt", server.port);
        let fetch_script = project.write("fetch.mjs", FETCH_SCRIPT);
        let fetch_script = fetch_script.to_str().expect("utf8 fetch path");
        let https_script = project.write("https.mjs", HTTPS_SCRIPT);
        let https_script = https_script.to_str().expect("utf8 https path");
        let base: &[&str] = &["--node-globals", "--allow-all"];

        let with_base = |script: &str| -> Vec<String> {
            base.iter()
                .map(|s| s.to_string())
                .chain([script.to_string(), url.clone()])
                .collect()
        };
        let run_refs = |envs: &[(&str, &str)], args: &[String]| {
            let refs: Vec<&str> = args.iter().map(String::as_str).collect();
            ca_test_run(envs, &refs)
        };

        // No extra CA anywhere: both transports fail the handshake.
        let output = run_refs(&[], &with_base(fetch_script));
        assert!(
            stdout(&output).contains("FETCH_FAIL"),
            "{}",
            stdout(&output)
        );
        let output = run_refs(&[], &with_base(https_script));
        assert!(
            stdout(&output).contains("HTTPS_FAIL"),
            "{}",
            stdout(&output)
        );

        for var in [
            "VAEL_EXTRA_CA_CERTS",
            "NODE_EXTRA_CA_CERTS",
            "SSL_CERT_FILE",
        ] {
            let output = run_refs(&[(var, ca)], &with_base(fetch_script));
            assert!(
                stdout(&output).contains("FETCH_OK hello-tls"),
                "{var}: {} {}",
                stdout(&output),
                stderr(&output)
            );
        }
        let output = run_refs(&[("VAEL_EXTRA_CA_CERTS", ca)], &with_base(https_script));
        assert!(
            stdout(&output).contains("HTTPS_OK hello-tls"),
            "{}",
            stdout(&output)
        );
        let output = run_refs(&[("NODE_EXTRA_CA_CERTS", ca)], &with_base(https_script));
        assert!(
            stdout(&output).contains("HTTPS_OK hello-tls"),
            "{}",
            stdout(&output)
        );
    }

    #[cfg(feature = "node-compat")]
    #[test]
    fn tls_ca_store_modes() {
        let (server, cert_pem) = start_ca_tls_server();
        let project = Project::new();
        let ca_path = project.path("ca.pem");
        fs::write(&ca_path, &cert_pem).expect("write CA pem");
        let ca = ca_path.to_str().expect("utf8 ca path");
        let certs_dir = project.path("certsdir");
        fs::create_dir_all(&certs_dir).expect("certs dir");
        fs::write(certs_dir.join("ca.pem"), &cert_pem).expect("write dir CA pem");
        let certs_dir = certs_dir.to_str().expect("utf8 certs dir");
        let url = format!("https://127.0.0.1:{}/body.txt", server.port);
        let fetch_script = project.write("fetch.mjs", FETCH_SCRIPT);
        let fetch_script = fetch_script.to_str().expect("utf8 fetch path");

        let run_fetch = |envs: &[(&str, &str)], mode_flags: &[&str]| -> Output {
            let mut args: Vec<&str> = mode_flags.to_vec();
            args.extend(["--node-globals", "--allow-all", fetch_script, &url]);
            ca_test_run(envs, &args)
        };

        // Bundled (default) and system bases still append extra anchors.
        // System mode fails loudly on macOS/Windows (native store not wired).
        let mut base_flags = vec!["--use-bundled-ca"];
        #[cfg(not(any(target_os = "macos", windows)))]
        base_flags.push("--use-system-ca");
        for flag in base_flags {
            let output = run_fetch(&[("VAEL_EXTRA_CA_CERTS", ca)], &[flag]);
            assert!(
                stdout(&output).contains("FETCH_OK hello-tls"),
                "{flag}: {} {}",
                stdout(&output),
                stderr(&output)
            );
        }
        // OpenSSL mode: SSL_CERT_FILE is the primary store.
        let output = run_fetch(&[("SSL_CERT_FILE", ca)], &["--use-openssl-ca"]);
        assert!(
            stdout(&output).contains("FETCH_OK hello-tls"),
            "{}",
            stdout(&output)
        );
        // OpenSSL mode: SSL_CERT_DIR regular files are loaded.
        let output = run_fetch(&[("SSL_CERT_DIR", certs_dir)], &["--use-openssl-ca"]);
        assert!(
            stdout(&output).contains("FETCH_OK hello-tls"),
            "{}",
            stdout(&output)
        );
        // OpenSSL mode with an unreadable SSL_CERT_FILE fails startup.
        let output = run_fetch(
            &[("SSL_CERT_FILE", "/nonexistent/vael-ca-test.pem")],
            &["--use-openssl-ca"],
        );
        assert_eq!(output.status.code(), Some(2), "{}", stdout(&output));
        // Last mode flag wins: bundled re-selected, SSL_CERT_FILE appends.
        let output = run_fetch(
            &[("SSL_CERT_FILE", ca)],
            &["--use-openssl-ca", "--use-bundled-ca"],
        );
        assert!(
            stdout(&output).contains("FETCH_OK hello-tls"),
            "{}",
            stdout(&output)
        );
        // A bogus explicit extra CA fails startup in bundled mode too.
        let output = run_fetch(
            &[("VAEL_EXTRA_CA_CERTS", "/nonexistent/vael-ca-test.pem")],
            &[],
        );
        assert_eq!(output.status.code(), Some(2), "{}", stdout(&output));
    }

    #[cfg(feature = "node-compat")]
    #[test]
    fn env_file_and_inline_env_supply_extra_ca() {
        let (server, cert_pem) = start_ca_tls_server();
        let project = Project::new();
        let ca_path = project.path("ca.pem");
        fs::write(&ca_path, &cert_pem).expect("write CA pem");
        let ca = ca_path.to_str().expect("utf8 ca path");
        let env_path = project.write("ca.env", &format!("VAEL_EXTRA_CA_CERTS={ca}\n"));
        let env_file = env_path.to_str().expect("utf8 env path");
        let url = format!("https://127.0.0.1:{}/body.txt", server.port);
        let fetch_script = project.write("fetch.mjs", FETCH_SCRIPT);
        let fetch_script = fetch_script.to_str().expect("utf8 fetch path");

        // Via --env-file (applied before CA resolution).
        let output = ca_test_run(
            &[],
            &[
                "--env-file",
                env_file,
                "--node-globals",
                "--allow-all",
                fetch_script,
                &url,
            ],
        );
        assert!(
            stdout(&output).contains("FETCH_OK hello-tls"),
            "{} {}",
            stdout(&output),
            stderr(&output)
        );

        // Via an inline KEY=VALUE assignment.
        let inline = format!("VAEL_EXTRA_CA_CERTS={ca}");
        let output = ca_test_run(
            &[],
            &[&inline, "--node-globals", "--allow-all", fetch_script, &url],
        );
        assert!(
            stdout(&output).contains("FETCH_OK hello-tls"),
            "{} {}",
            stdout(&output),
            stderr(&output)
        );
    }
}

#[test]
fn discovers_vaeljs_jsonc_and_vaeljs_json_for_run_test_and_tasks() {
    for (file_name, marker) in [
        ("vaeljs.jsonc", "from-vaeljs-jsonc"),
        ("vaeljs.json", "from-vaeljs-json"),
    ] {
        let dir = tempfile::tempdir().expect("temp dir");
        let comment = if file_name.ends_with(".jsonc") {
            "// c\n"
        } else {
            ""
        };
        write(
            &dir,
            file_name,
            &format!(
                "{{\n{comment}\"name\": \"@demo/vaeljs\",\n\"imports\": {{ \"greet\": \"./lib.js\" }},\n\"tasks\": {{ \"build\": \"echo {marker}-task\" }}\n}}\n"
            ),
        );
        write(
            &dir,
            "lib.js",
            &format!("export const greet = \"{marker}\";\n"),
        );
        write(
            &dir,
            "src/main.js",
            "import { greet } from \"greet\";\nconsole.log(greet);\n",
        );
        write(
            &dir,
            "src/greet.test.js",
            &format!(
                "import test from \"vael:test\";\nimport {{ greet }} from \"greet\";\ntest(\"vaeljs import\", () => {{\n  if (greet !== \"{marker}\") throw new Error(\"bad\");\n}});\n"
            ),
        );
        let ran = run_in(dir.path(), &["--allow-all", "src/main.js"]);
        assert_eq!(ran.status.code(), Some(0), "{file_name}: {}", stderr(&ran));
        assert_eq!(stdout(&ran), format!("{marker}\n"), "{file_name}");
        let tested = run_in(dir.path(), &["--allow-all", "test", "src/greet.test.js"]);
        assert_eq!(
            tested.status.code(),
            Some(0),
            "{file_name}: {}",
            stderr(&tested)
        );
        assert!(
            stdout(&tested).contains("ok 1 - vaeljs import"),
            "{file_name}: {}",
            stdout(&tested)
        );
        let listed = run_tasks(dir.path(), &["tasks"]);
        assert_eq!(
            listed.status.code(),
            Some(0),
            "{file_name}: {}",
            stderr(&listed)
        );
        assert!(
            stdout(&listed).contains("build"),
            "{file_name}: {}",
            stdout(&listed)
        );
        let built = run_tasks(dir.path(), &["tasks", "build"]);
        assert_eq!(
            built.status.code(),
            Some(0),
            "{file_name}: {}",
            stderr(&built)
        );
        assert_eq!(stdout(&built), format!("{marker}-task\n"), "{file_name}");
    }
}

#[test]
#[cfg(all(feature = "remote", feature = "npm"))]
fn add_and_install_edit_vaeljs_manifests_in_place() {
    let root = tempfile::tempdir().expect("temp dir");
    let cache = root.path().join("cache");
    let home = root.path().join("home");
    fs::create_dir_all(&home).expect("home");
    let lock = seed_hello_lock(&cache.join("vaeljs").join("packages"));
    let cache_str = cache.to_str().expect("utf-8");
    let home_str = home.to_str().expect("utf-8");
    let spawn = |dir: &std::path::Path, args: &[&str]| {
        Command::new(env!("CARGO_BIN_EXE_vjs-lite"))
            .current_dir(dir)
            .args(args)
            .env("XDG_CACHE_HOME", cache_str)
            .env("HOME", home_str)
            .env_remove("VAEL_NPM_REGISTRY")
            .env_remove("VAELJS_ALLOW_REMOTE")
            .output()
            .expect("spawn vjs-lite")
    };

    // vaeljs.json: auto-discovered, edited in place as strict JSON.
    let work = root.path().join("vjson");
    fs::create_dir_all(&work).unwrap();
    fs::write(
        work.join("vaeljs.json"),
        "{\n  \"name\": \"@app/vjson\",\n  \"imports\": {}\n}\n",
    )
    .unwrap();
    lock.write_atomic(&work.join("vael.lock")).unwrap();
    let added = spawn(&work, &["add", "--offline", "hello-vael@1.0.0"]);
    assert_eq!(added.status.code(), Some(0), "{}", stderr(&added));
    let manifest = fs::read_to_string(work.join("vaeljs.json")).unwrap();
    let parsed: serde_json::Value =
        serde_json::from_str(&manifest).expect("vaeljs.json stays JSON");
    assert_eq!(
        parsed["imports"]["hello-vael"].as_str(),
        Some("npm:hello-vael@1.0.0")
    );
    assert!(!manifest.contains("//"), "{manifest}");
    assert!(!work.join("vael.jsonc").exists());
    assert!(!work.join("vaeljs.jsonc").exists());
    let installed = spawn(&work, &["install", "--offline"]);
    assert_eq!(installed.status.code(), Some(0), "{}", stderr(&installed));

    // vaeljs.jsonc: explicit --config, comments preserved.
    let work2 = root.path().join("vjsonc");
    fs::create_dir_all(&work2).unwrap();
    fs::write(
        work2.join("vaeljs.jsonc"),
        "{\n  // keep\n  \"name\": \"@app/vjsonc\"\n}\n",
    )
    .unwrap();
    lock.write_atomic(&work2.join("vael.lock")).unwrap();
    let added2 = spawn(
        &work2,
        &[
            "add",
            "--offline",
            "--config",
            "vaeljs.jsonc",
            "hello-vael@1.0.0",
        ],
    );
    assert_eq!(added2.status.code(), Some(0), "{}", stderr(&added2));
    let manifest2 = fs::read_to_string(work2.join("vaeljs.jsonc")).unwrap();
    assert!(manifest2.contains("// keep"), "{manifest2}");
    assert!(
        manifest2.contains("\"hello-vael\": \"npm:hello-vael@1.0.0\""),
        "{manifest2}"
    );
    assert!(!work2.join("vael.jsonc").exists());
    let installed2 = spawn(
        &work2,
        &["install", "--offline", "--config", "vaeljs.jsonc"],
    );
    assert_eq!(installed2.status.code(), Some(0), "{}", stderr(&installed2));
}
