//! Phase 6 provider permission mediation (QuickJS (Lite)): `vael:archive`,
//! `vael:config`, `vael:keepass`, `node:sqlite`, `vael:db` /
//! `vael:db/migrate`, and `vael:template` env helpers enforce
//! `fs:*`/`env:read` in checked mode, with pure in-memory subsets
//! exempt. The twin suite for the other engine lives in the matching
//! `permissions_providers.rs`.
//!
//! Windows checked provider paths remain fail-closed at the core
//! host-path resolver, so granted-tree successes assert only on Unix
//! (`__CHECKED_FS_OK__`); denials and in-memory exemptions assert on
//! every platform.

use std::path::{Path, PathBuf};

use vaeljs_lite_core::permissions::{
    PermissionEngine, PermissionPolicy, parse_cli_permission_flag,
};
use vaeljs_lite_core::{Runtime, RuntimeOptions};

/// Canonical tempdir root (verbatim prefix stripped); see the
/// `permissions.rs` suites for the rationale.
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
    #[cfg(all(feature = "node-compat", not(target_arch = "wasm32")))]
    let options = RuntimeOptions::new()
        .with_permissions(engine)
        .with_worker_host(true);
    #[cfg(not(all(feature = "node-compat", not(target_arch = "wasm32"))))]
    let options = RuntimeOptions::new().with_permissions(engine);
    let mut runtime = Runtime::with_options(options).expect("runtime with scoped permissions");
    runtime
        .run_source("permissions-providers-test.js", source)
        .expect("permission script succeeds");
}

#[allow(dead_code)]
fn checked_fs_ok() -> &'static str {
    if cfg!(unix) { "true" } else { "false" }
}

#[allow(dead_code)]
fn is_windows() -> &'static str {
    if cfg!(windows) { "true" } else { "false" }
}

#[allow(dead_code)]
fn make_fixture() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().expect("temp dir");
    let root = canonical_temp_root(&dir);
    std::fs::create_dir_all(root.join("in/srcdir")).expect("in/srcdir");
    std::fs::create_dir_all(root.join("in/migrations")).expect("in/migrations");
    std::fs::create_dir_all(root.join("out")).expect("out");
    std::fs::create_dir_all(root.join("secret")).expect("secret");
    std::fs::write(root.join("in/a.txt"), "hello\n").expect("a.txt");
    std::fs::write(root.join("in/srcdir/file.txt"), "nested\n").expect("nested");
    std::fs::write(root.join("in/app.json"), "{\"key\":\"jsonval\"}").expect("app.json");
    std::fs::write(root.join("in/.env"), "VAEL_DOTENV_KEY=dotenvval\n").expect(".env");
    std::fs::write(
        root.join("in/migrations/001_init.sql"),
        "-- migrate:up\nCREATE TABLE t (id INTEGER);\n",
    )
    .expect("migration");
    (dir, root)
}

#[allow(dead_code)]
fn grant_flags(root: &Path) -> Vec<String> {
    vec![
        format!(
            "--allow-fs=read,list,write,remove,metadata@tree:{}",
            root.join("in").display()
        ),
        format!(
            "--allow-fs=read,list,write,remove,metadata@tree:{}",
            root.join("out").display()
        ),
        "--allow-env=read@key:VAEL_PERM_TMPL".to_owned(),
        // Rev #4: authorized-but-unset key for TemplateSet renders.
        "--allow-env=read@key:VAEL_PERM_TMPL_UNSET".to_owned(),
    ]
}

#[allow(dead_code)]
const DENY_ALL_SCRIPT: &str = r#"
import * as nfs from "node:fs";
const ROOT = __ROOT__;
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
const IS_WINDOWS = __IS_WINDOWS__;
// Windows checked provider paths fail closed in
// `resolve_checked_host_path` before the policy check, and some
// surfaces map that denial to the node-style code instead of the
// vael-style one. On Windows (only) accept either permission-denied
// code; the no-file side-effect asserts in Rust stay load-bearing.
function codeMatchesPermission(got, expected) {
  if (got === expected) return true;
  const perm = (c) => c === "VAEL_PERMISSION_DENIED" || c === "ERR_ACCESS_DENIED";
  return IS_WINDOWS && perm(got) && perm(expected);
}
function throwsCode(fn, code, msg) {
  try { fn(); } catch (e) { assert(codeMatchesPermission(e.code, code), msg + " (got " + e.code + ": " + e.message + ")"); return; }
  throw new Error("expected throw: " + msg);
}
async function rejectsCode(fn, code, msg) {
  try { await fn(); } catch (e) { assert(codeMatchesPermission(e.code, code), msg + " (got " + e.code + ": " + e.message + ")"); return; }
  throw new Error("expected rejection: " + msg);
}
// `existsSync` may itself deny/throw in checked mode on Windows; a
// throw means the path is certainly absent as far as the guest can
// tell, and the Rust side asserts actual absence after the run.
function absent(path) { try { return !nfs.existsSync(path); } catch { return true; } }
function anyThrow(fn, msg) {
  try { fn(); } catch (e) { return; }
  throw new Error("expected throw: " + msg);
}

// --- vael:archive: in-memory exempt, host files denied -------------------
const archive = await import("vael:archive");
const packed = archive.packBytesSync([{ path: "a.txt", data: "hello\n" }], { format: "tar" });
assert(packed.length > 0, "archive packBytesSync works under deny-all");
const unpacked = archive.unpackBytesSync(packed);
assert(unpacked.length === 1 && unpacked[0].path === "a.txt", "archive unpackBytesSync works under deny-all");
throwsCode(() => archive.listSync(ROOT + "/in/arch.tar"), "VAEL_PERMISSION_DENIED", "archive listSync denied");
await rejectsCode(() => archive.list(ROOT + "/in/arch.tar"), "VAEL_PERMISSION_DENIED", "archive list denied");
throwsCode(() => archive.createSync(ROOT + "/out/arch.tar", [ROOT + "/in/a.txt"]), "VAEL_PERMISSION_DENIED", "archive createSync denied");
await rejectsCode(() => archive.create(ROOT + "/out/arch.tar", [ROOT + "/in/a.txt"]), "VAEL_PERMISSION_DENIED", "archive create denied");
assert(absent(ROOT + "/out/arch.tar"), "denied archive createSync wrote no file");

// --- vael:config: map exempt, file/env denied, optional still denied ----
const cfgMod = await import("vael:config");
const mapped = cfgMod.buildConfigSync({ sources: [cfgMod.map({ greeting: "hi" })] });
assert(mapped.get("greeting") === "hi", "config map() works under deny-all");
throwsCode(
  () => cfgMod.buildConfigSync({ sources: [cfgMod.jsonFile({ name: "j", path: ROOT + "/in/app.json" })] }),
  "VAEL_PERMISSION_DENIED", "config json file denied");
throwsCode(
  () => cfgMod.buildConfigSync({ sources: [cfgMod.jsonFile({ name: "j", path: ROOT + "/in/app.json", optional: true })] }),
  "VAEL_PERMISSION_DENIED", "config optional:true file denial is not a silent miss");
throwsCode(
  () => cfgMod.buildConfigSync({ sources: [cfgMod.dotenvFile({ name: "d", path: ROOT + "/in/.env" })] }),
  "VAEL_PERMISSION_DENIED", "config dotenv file denied");
const envCfg = cfgMod.buildConfigSync({ sources: [cfgMod.env({ name: "env" })] });
assert(envCfg.has("VAEL_PERM_TMPL") === false, "config env source denied under deny-all");

// --- vael:keepass: in-memory exempt, host files denied -------------------
const kp = await import("vael:keepass");
const created = kp.create();
const bytes = created.toBytesSync({ password: "pw" });
assert(bytes.length > 0, "keepass toBytesSync works under deny-all");
const opened = kp.openSync(bytes, { password: "pw" });
assert(opened.toBytesSync({ password: "pw" }).length > 0, "keepass openSync(bytes) works under deny-all");
throwsCode(() => kp.openFileSync(ROOT + "/in/vault.kdbx", { password: "pw" }), "VAEL_PERMISSION_DENIED", "keepass openFileSync denied");
await rejectsCode(() => kp.openFile(ROOT + "/in/vault.kdbx", { password: "pw" }), "VAEL_PERMISSION_DENIED", "keepass openFile denied");
throwsCode(() => created.saveAsSync(ROOT + "/out/vault.kdbx", { password: "pw" }), "VAEL_PERMISSION_DENIED", "keepass saveAsSync denied");
await rejectsCode(() => created.saveAs(ROOT + "/out/vault.kdbx", { password: "pw" }), "VAEL_PERMISSION_DENIED", "keepass saveAs denied");
assert(absent(ROOT + "/out/vault.kdbx"), "denied keepass saveAsSync wrote no file");

// --- node:sqlite (§7.4): :memory: exempt, files fail-closed in checked mode ---
const sqliteMod = await import("node:sqlite");
const mem = new sqliteMod.DatabaseSync(":memory:");
mem.exec("CREATE TABLE t (id INTEGER)");
mem.close();
throwsCode(() => new sqliteMod.DatabaseSync(ROOT + "/out/d.sqlite"), "ERR_ACCESS_DENIED", "node:sqlite file open denied");
throwsCode(() => new sqliteMod.DatabaseSync(ROOT + "/out/d.sqlite", { readOnly: true }), "ERR_ACCESS_DENIED", "node:sqlite read-only file open denied");
throwsCode(() => new sqliteMod.DatabaseSync("file:" + ROOT + "/out/d.sqlite?mode=rwc"), "ERR_ACCESS_DENIED", "node:sqlite file: URI denied");
const mem2 = new sqliteMod.DatabaseSync(":memory:");
await rejectsCode(() => sqliteMod.backup(mem2, ROOT + "/out/backup.sqlite"), "ERR_ACCESS_DENIED", "node:sqlite backup denied");
mem2.close();
assert(absent(ROOT + "/out/d.sqlite"), "denied node:sqlite open created no file");
assert(absent(ROOT + "/out/backup.sqlite"), "denied node:sqlite backup created no file");

// --- vael:db / vael:db/migrate ------------------------------------------
// Covered by the explicit `#[cfg(feature = "vael-db")]` test below
// (no silent import-failure skip here): `:memory:` stays allowed and
// file-backed SQLite / directory migrations fail closed (§7.4).

// --- vael:template: pure exempt, env helpers denied ------------------------
const tmpl = await import("vael:template");
assert(tmpl.render("Hello {{.name}}!", { name: "Vael" }) === "Hello Vael!", "template pure render works under deny-all");
assert(tmpl.render("prose mentioning env and expandenv helpers", {}) === "prose mentioning env and expandenv helpers", "template pure text with env word works under deny-all");
assert(tmpl.render('{{/* env "VAEL_PERM_TMPL" */}}plain', {}) === "plain", "template comment env text is not an env access");
throwsCode(() => tmpl.render('{{ env "VAEL_PERM_TMPL" }}', {}), "VAEL_PERMISSION_DENIED", "template env denied");
throwsCode(() => tmpl.render('{{ expandenv "$VAEL_PERM_TMPL" }}', {}), "VAEL_PERMISSION_DENIED", "template expandenv denied");
throwsCode(() => tmpl.render('{{ env .key }}', { key: "VAEL_PERM_TMPL" }), "VAEL_PERMISSION_DENIED", "template dynamic env argument denied");
throwsCode(() => tmpl.render('{{ .key | env }}', { key: "VAEL_PERM_TMPL" }), "VAEL_PERMISSION_DENIED", "template dynamic piped env argument denied");
anyThrow(() => tmpl.render('{{ getHostByName "localhost" }}', {}), "template DNS helper unavailable");
"#;

#[allow(dead_code)]
const GRANTED_SCRIPT: &str = r#"
import * as nfs from "node:fs";
const ROOT = __ROOT__;
const CHECKED_FS_OK = __CHECKED_FS_OK__;
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
function codeMatchesPermission(got, expected) {
  if (got === expected) return true;
  const perm = (c) => c === "VAEL_PERMISSION_DENIED" || c === "ERR_ACCESS_DENIED";
  return !CHECKED_FS_OK && perm(got) && perm(expected);
}
function throwsCode(fn, code, msg) {
  try { fn(); } catch (e) { assert(codeMatchesPermission(e.code, code), msg + " (got " + e.code + ": " + e.message + ")"); return; }
  throw new Error("expected throw: " + msg);
}
async function rejectsCode(fn, code, msg) {
  try { await fn(); } catch (e) { assert(codeMatchesPermission(e.code, code), msg + " (got " + e.code + ": " + e.message + ")"); return; }
  throw new Error("expected rejection: " + msg);
}
if (!CHECKED_FS_OK) {
  // Windows checked provider paths remain fail-closed (core host-path
  // resolution); only the pure in-memory/template assertions run.
  const archive = await import("vael:archive");
  const packed = archive.packBytesSync([{ path: "a.txt", data: "x" }], { format: "tar" });
  assert(archive.unpackBytesSync(packed).length === 1, "archive in-memory works on windows checked");
  throwsCode(() => archive.listSync(ROOT + "/in/arch.tar"), "VAEL_PERMISSION_DENIED", "archive list windows fail-closed");
  const tmpl = await import("vael:template");
  assert(tmpl.render("Hi {{.n}}", { n: "x" }) === "Hi x", "template pure render windows checked");
  // vael:template env rendering touches no host FS, so the granted
  // env read succeeds on Windows checked mode just like on Unix.
  assert(tmpl.render('{{ env "VAEL_PERM_TMPL" }}', {}) === "tmplval", "template env granted windows checked");
  const sqliteMod = await import("node:sqlite");
  const winMem = new sqliteMod.DatabaseSync(":memory:");
  throwsCode(() => new sqliteMod.DatabaseSync(ROOT + "/out/d.sqlite"), "ERR_ACCESS_DENIED", "node:sqlite file open windows fail-closed");
  await rejectsCode(() => sqliteMod.backup(winMem, ROOT + "/out/backup.sqlite"), "ERR_ACCESS_DENIED", "node:sqlite backup windows fail-closed");
  winMem.close();
} else {
  // --- vael:archive granted -------------------------------------------
  const archive = await import("vael:archive");
  const created = archive.createSync(ROOT + "/out/arch.tar", [ROOT + "/in/a.txt"]);
  assert(created.entriesWritten === 1, "archive createSync granted wrote entries");
  const listed = archive.listSync(ROOT + "/out/arch.tar");
  assert(listed.length === 1 && listed[0].path === "a.txt", "archive listSync granted");
  const extracted = archive.extractSync(ROOT + "/out/arch.tar", ROOT + "/out/extracted");
  assert(extracted.filesExtracted === 1, "archive extractSync granted");
  assert(nfs.readFileSync(ROOT + "/out/extracted/a.txt", "utf8") === "hello\n", "archive extracted content");
  const entryBytes = archive.readEntrySync(ROOT + "/out/arch.tar", "a.txt");
  assert(new TextDecoder().decode(entryBytes) === "hello\n", "archive readEntrySync granted");
  await archive.create(ROOT + "/out/arch2.tar", [ROOT + "/in/srcdir"]);
  assert(nfs.existsSync(ROOT + "/out/arch2.tar"), "archive async create granted");

  // --- vael:config granted ---------------------------------------------
  const cfgMod = await import("vael:config");
  const cfg = cfgMod.buildConfigSync({
    sources: [
      cfgMod.jsonFile({ name: "j", path: ROOT + "/in/app.json" }),
      cfgMod.dotenvFile({ name: "d", path: ROOT + "/in/.env" }),
      cfgMod.env({ name: "env" }),
      cfgMod.map({ greeting: "hi" }),
    ],
  });
  assert(cfg.get("key") === "jsonval", "config json file granted: " + cfg.get("key"));
  assert(cfg.get("VAEL_DOTENV_KEY") === "dotenvval", "config dotenv granted");
  assert(cfg.get("VAEL_PERM_TMPL") === "tmplval", "config env source granted");
  assert(cfg.get("greeting") === "hi", "config map granted");

  // --- vael:keepass granted --------------------------------------------
  const kp = await import("vael:keepass");
  const createdDb = kp.create();
  createdDb.saveAsSync(ROOT + "/out/vault.kdbx", { password: "pw" });
  assert(nfs.existsSync(ROOT + "/out/vault.kdbx"), "keepass saveAsSync granted wrote file");
  const reopened = kp.openFileSync(ROOT + "/out/vault.kdbx", { password: "pw" });
  assert(reopened.toBytesSync({ password: "pw" }).length > 0, "keepass openFileSync granted reopened");
  await createdDb.saveAs(ROOT + "/out/vault2.kdbx", { password: "pw" });
  assert(nfs.existsSync(ROOT + "/out/vault2.kdbx"), "keepass async saveAs granted wrote file");

  // --- node:sqlite fail-closed in checked mode even when granted (§7.4) --
  // rusqlite opens by pathname without an O_NOFOLLOW custom VFS, so
  // file-backed opens/backups fail closed; only exact ":memory:" works.
  const sqliteMod = await import("node:sqlite");
  const memDb = new sqliteMod.DatabaseSync(":memory:");
  memDb.exec("CREATE TABLE t (id INTEGER)");
  throwsCode(() => new sqliteMod.DatabaseSync(ROOT + "/out/d.sqlite"), "ERR_ACCESS_DENIED", "node:sqlite file open fail-closed even when granted");
  throwsCode(() => new sqliteMod.DatabaseSync(ROOT + "/out/d.sqlite", { readOnly: true }), "ERR_ACCESS_DENIED", "node:sqlite read-only file open fail-closed even when granted");
  throwsCode(() => new sqliteMod.DatabaseSync("file:" + ROOT + "/out/d.sqlite?mode=rwc"), "ERR_ACCESS_DENIED", "node:sqlite file: URI fail-closed even when granted");
  await rejectsCode(() => sqliteMod.backup(memDb, ROOT + "/out/backup.sqlite"), "ERR_ACCESS_DENIED", "node:sqlite backup fail-closed even when granted");
  memDb.close();
  assert(!nfs.existsSync(ROOT + "/out/d.sqlite"), "fail-closed node:sqlite open created no file");
  assert(!nfs.existsSync(ROOT + "/out/backup.sqlite"), "fail-closed node:sqlite backup created no file");

  // --- vael:db / migrate -----------------------------------------------
  // File-backed SQLite and directory migrations fail closed in
  // checked mode even when granted (§7.4 opaque backend); covered by
  // the explicit `#[cfg(feature = "vael-db")]` test below.

  // --- vael:template env granted -----------------------------------------
  const tmpl = await import("vael:template");
  assert(tmpl.render('{{ env "VAEL_PERM_TMPL" }}', {}) === "tmplval", "template env granted");
  assert(tmpl.render('{{ expandenv "v=$VAEL_PERM_TMPL" }}', {}) === "v=tmplval", "template expandenv granted");
  assert(tmpl.render('{{ "VAEL_PERM_TMPL" | env }}', {}) === "tmplval", "template env pipeline granted");
  // Rev #4: an authorized-but-unset env key renders "" in direct and
  // TemplateSet renders alike (empty snapshot must not drop helpers).
  assert(tmpl.render('{{ env "VAEL_PERM_TMPL_UNSET" }}', {}) === "", "direct render unset authorized env key renders empty");
  const tmplSet = tmpl.createTemplateSet();
  tmplSet.add("main", '{{ env "VAEL_PERM_TMPL_UNSET" }}');
  assert(tmplSet.render("main", {}) === "", "template set unset authorized env key renders empty");
  throwsCode(() => tmpl.render('{{ env .key }}', { key: "VAEL_PERM_TMPL" }), "VAEL_PERMISSION_DENIED", "template dynamic env denied even when key itself granted");
  const compiledTmpl = tmpl.compile('{{ env "VAEL_PERM_TMPL" }}');
  assert(compiledTmpl.render({}) === "tmplval", "compiled template env granted before revocation");
  Vael.permissions.revokeSync({ domain: "env", verb: "read", target: "key:VAEL_PERM_TMPL" });
  throwsCode(() => compiledTmpl.render({}), "VAEL_PERMISSION_DENIED", "compiled template env denied after revocation");
}
"#;

#[cfg(all(
    feature = "vael-archive",
    feature = "vael-config",
    feature = "vael-keepass",
    feature = "vael-template",
    feature = "node-compat",
    feature = "node-sqlite"
))]
#[test]
fn providers_deny_all_with_in_memory_exemptions() {
    let (_dir, root) = make_fixture();
    // SAFETY: disjoint VAEL_PERM_* test key, set before runtime creation.
    unsafe { std::env::set_var("VAEL_PERM_TMPL", "tmplval") };
    let source = DENY_ALL_SCRIPT
        .replace(
            "__ROOT__",
            &serde_json::to_string(root.to_str().expect("utf8 temp path")).expect("path json"),
        )
        .replace("__IS_WINDOWS__", is_windows());
    run_scoped(&source, &[], &root);
    assert!(
        !root.join("out/arch.tar").exists(),
        "denied archive createSync wrote a file"
    );
    assert!(
        !root.join("out/vault.kdbx").exists(),
        "denied keepass saveAsSync wrote a file"
    );
    assert!(
        !root.join("out/d.sqlite").exists(),
        "denied node:sqlite open created a file"
    );
    assert!(
        !root.join("out/app.db").exists(),
        "denied vael:db open created a file"
    );
}

#[cfg(all(
    feature = "vael-archive",
    feature = "vael-config",
    feature = "vael-keepass",
    feature = "vael-template",
    feature = "node-compat",
    feature = "node-sqlite"
))]
#[test]
fn providers_granted_paths_succeed() {
    let (_dir, root) = make_fixture();
    // SAFETY: disjoint VAEL_PERM_* test key, set before runtime creation.
    unsafe { std::env::set_var("VAEL_PERM_TMPL", "tmplval") };
    // SAFETY: Rev #4 unset-key fixture; disjoint key, never set elsewhere.
    unsafe { std::env::remove_var("VAEL_PERM_TMPL_UNSET") };
    let source = GRANTED_SCRIPT
        .replace(
            "__ROOT__",
            &serde_json::to_string(root.to_str().expect("utf8 temp path")).expect("path json"),
        )
        .replace("__CHECKED_FS_OK__", checked_fs_ok());
    run_scoped(&source, &grant_flags(&root), &root);
}

/// §7.4 fail-closed coverage for `vael:db` / `vael:db/migrate`:
/// `:memory:` SQLite stays allowed in checked mode, while every
/// file-backed SQLite open and directory-backed migration load is
/// denied even when the tree is granted (the `neotales-dbapi-sqlite`
/// backend has no mandatory authorizer/confined VFS).
#[cfg(all(feature = "vael-db", feature = "node-compat"))]
const DB_FAIL_CLOSED_SCRIPT: &str = r#"
import * as nfs from "node:fs";
const ROOT = __ROOT__;
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
async function rejectsCode(fn, code, msg) {
  try { await fn(); } catch (e) { assert(e.code === code, msg + " (got " + e.code + ": " + e.message + ")"); return; }
  throw new Error("expected rejection: " + msg);
}
const dbMod = await import("vael:db");
const memDb = await dbMod.openSqlite(":memory:");
// P6-10: only exact ":memory:" is in-memory in checked mode;
// "sqlite::memory:" names a literal host file for the backend.
await rejectsCode(() => dbMod.openSqlite("sqlite::memory:"), "VAEL_PERMISSION_DENIED", "vael:db sqlite::memory: denied in checked mode");
await rejectsCode(() => dbMod.openSqlite("SQLITE::MEMORY:"), "VAEL_PERMISSION_DENIED", "vael:db SQLITE::MEMORY: denied in checked mode");
await rejectsCode(
  () => dbMod.open({ driver: "sqlite", database: "sqlite::memory:" }),
  "VAEL_PERMISSION_DENIED", "vael:db config sqlite::memory: denied in checked mode");
// P6-11: guest SQL on a :memory: handle cannot touch host files.
let attachBlocked = false;
try { await memDb.execute("ATTACH DATABASE '" + ROOT + "/out/evil.db' AS evil"); } catch { attachBlocked = true; }
assert(attachBlocked, "ATTACH DATABASE inside :memory: blocked");
assert(!nfs.existsSync(ROOT + "/out/evil.db"), "blocked ATTACH created no host file");
let vacuumBlocked = false;
try { await memDb.execute("VACUUM INTO '" + ROOT + "/out/evil2.db'"); } catch { vacuumBlocked = true; }
assert(vacuumBlocked, "VACUUM INTO inside :memory: blocked");
assert(!nfs.existsSync(ROOT + "/out/evil2.db"), "blocked VACUUM INTO created no host file");
await memDb.close();
await rejectsCode(() => dbMod.openSqlite(ROOT + "/out/app.db"), "VAEL_PERMISSION_DENIED", "vael:db file sqlite fail-closed even when granted");
await rejectsCode(
  () => dbMod.open({ driver: "sqlite", database: ROOT + "/out/app2.db" }),
  "VAEL_PERMISSION_DENIED", "vael:db config file sqlite fail-closed even when granted");
assert(!nfs.existsSync(ROOT + "/out/app.db"), "fail-closed vael:db open created no file");
assert(!nfs.existsSync(ROOT + "/out/app2.db"), "fail-closed vael:db config open created no file");
const migrateMod = await import("vael:db/migrate");
await rejectsCode(() => migrateMod.loadMigrations(ROOT + "/in/migrations"), "VAEL_PERMISSION_DENIED", "migrate dir fail-closed even when granted");
"#;

#[cfg(all(feature = "vael-db", feature = "node-compat"))]
#[test]
fn db_file_backed_sqlite_and_migrate_dir_fail_closed_in_checked_mode() {
    let (_dir, root) = make_fixture();
    let source = DB_FAIL_CLOSED_SCRIPT.replace(
        "__ROOT__",
        &serde_json::to_string(root.to_str().expect("utf8 temp path")).expect("path json"),
    );
    run_scoped(&source, &grant_flags(&root), &root);
    assert!(
        !root.join("out/app.db").exists(),
        "fail-closed vael:db open created a file"
    );
}

/// `stripComponents` must authorize the effective stripped output
/// path (and every intermediate parent), not the raw archive name:
/// extracting `sub/vael.jsonc` with `stripComponents: 1` writes
/// `<dest>/vael.jsonc`, so a path-specific deny there must reject.
#[allow(dead_code)]
const ARCHIVE_STRIP_SCRIPT: &str = r#"
import * as nfs from "node:fs";
const ROOT = __ROOT__;
const CHECKED_FS_OK = __CHECKED_FS_OK__;
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
function throwsCode(fn, code, msg) {
  try { fn(); } catch (e) {
    const perm = (c) => c === "VAEL_PERMISSION_DENIED" || c === "ERR_ACCESS_DENIED";
    assert(e.code === code || (!CHECKED_FS_OK && perm(e.code) && perm(code)), msg + " (got " + e.code + ": " + e.message + ")");
    return;
  }
  throw new Error("expected throw: " + msg);
}
const archive = await import("vael:archive");
const packed = archive.packBytesSync([{ path: "sub/vael.jsonc", data: "stripped\n" }], { format: "tar" });
// On Windows node:fs writes fail closed in checked mode too, so the
// tar is only materialized in the Unix branch below; the Windows
// branch asserts the provider denial (the resolver fails closed
// before any file access, so the tar need not exist there).
if (!CHECKED_FS_OK) {
  throwsCode(() => archive.extractSync(ROOT + "/out/strip.tar", ROOT + "/out/denied", { stripComponents: 1, overwrite: true }), "VAEL_PERMISSION_DENIED", "archive extract windows fail-closed");
} else {
  nfs.writeFileSync(ROOT + "/out/strip.tar", packed);
  throwsCode(() => archive.extractSync(ROOT + "/out/strip.tar", ROOT + "/out/denied", { stripComponents: 1, overwrite: true }), "VAEL_PERMISSION_DENIED", "archive stripComponents denied effective path");
  assert(!nfs.existsSync(ROOT + "/out/denied/vael.jsonc"), "denied stripped extract wrote no file");
  archive.extractSync(ROOT + "/out/strip.tar", ROOT + "/out/ok", { stripComponents: 1, overwrite: true });
  assert(nfs.readFileSync(ROOT + "/out/ok/vael.jsonc", "utf8") === "stripped\n", "allowed stripped extract wrote effective path");
  throwsCode(() => archive.createSync(ROOT + "/out/follow.tar", [ROOT + "/in/a.txt"], { followSymlinks: true }), "VAEL_PERMISSION_DENIED", "archive followSymlinks denied in checked mode");
}
"#;

#[cfg(all(
    feature = "vael-archive",
    feature = "vael-config",
    feature = "vael-keepass",
    feature = "vael-template",
    feature = "node-compat",
    feature = "node-sqlite"
))]
#[test]
fn archive_strip_components_authorizes_effective_path() {
    let (_dir, root) = make_fixture();
    let mut flags = vec![
        format!(
            "--allow-fs=read,list,write,remove,metadata@tree:{}",
            root.join("in").display()
        ),
        format!(
            "--allow-fs=read,list,write,remove,metadata@tree:{}",
            root.join("out").display()
        ),
        format!(
            "--deny-fs=write,remove@path:{}",
            root.join("out/denied/vael.jsonc").display()
        ),
    ];
    flags.push("--allow-env=read@key:VAEL_PERM_TMPL".to_owned());
    let source = ARCHIVE_STRIP_SCRIPT
        .replace(
            "__ROOT__",
            &serde_json::to_string(root.to_str().expect("utf8 temp path")).expect("path json"),
        )
        .replace("__CHECKED_FS_OK__", checked_fs_ok());
    run_scoped(&source, &flags, &root);
}

/// A retained `keyFilePath` must be re-authorized (`fs:read`) on
/// every later use: after revoking read on the key file, bound
/// saves and even pure `toBytesSync` must deny (P6-05).
#[allow(dead_code)]
const KEEPASS_REVOKED_KEY_SCRIPT: &str = r#"
import * as nfs from "node:fs";
const ROOT = __ROOT__;
const CHECKED_FS_OK = __CHECKED_FS_OK__;
function assert(cond, msg) { if (!cond) throw new Error("assertion failed: " + msg); }
function throwsCode(fn, code, msg) {
  try { fn(); } catch (e) {
    const perm = (c) => c === "VAEL_PERMISSION_DENIED" || c === "ERR_ACCESS_DENIED";
    assert(e.code === code || (!CHECKED_FS_OK && perm(e.code) && perm(code)), msg + " (got " + e.code + ": " + e.message + ")");
    return;
  }
  throw new Error("expected throw: " + msg);
}
async function rejectsCode(fn, code, msg) {
  try { await fn(); } catch (e) {
    const perm = (c) => c === "VAEL_PERMISSION_DENIED" || c === "ERR_ACCESS_DENIED";
    assert(e.code === code || (!CHECKED_FS_OK && perm(e.code) && perm(code)), msg + " (got " + e.code + ": " + e.message + ")");
    return;
  }
  throw new Error("expected rejection: " + msg);
}
const kp = await import("vael:keepass");
const keyPath = ROOT + "/in/key.bin";
// The key file is only materialized in the Unix branch below: on
// Windows node:fs writes fail closed in checked mode, and the Windows
// branch asserts the provider denial before any key read occurs.
const db = kp.create();
if (!CHECKED_FS_OK) {
  throwsCode(() => db.saveAsSync(ROOT + "/out/keyvault.kdbx", { password: "pw", keyFilePath: keyPath }), "VAEL_PERMISSION_DENIED", "keepass saveAsSync windows fail-closed");
} else {
  nfs.writeFileSync(keyPath, new Uint8Array(32).fill(7));
  db.saveAsSync(ROOT + "/out/keyvault.kdbx", { password: "pw", keyFilePath: keyPath });
  assert(nfs.existsSync(ROOT + "/out/keyvault.kdbx"), "keepass saveAsSync with keyFilePath granted");
  db.saveSync();
  assert(db.toBytesSync().length > 0, "keepass toBytesSync with retained key before revocation");
  Vael.permissions.revokeSync({ domain: "fs", verb: "read", target: "path:" + keyPath });
  throwsCode(() => db.toBytesSync(), "VAEL_PERMISSION_DENIED", "keepass toBytesSync after key-file revocation");
  throwsCode(() => db.saveSync(), "VAEL_PERMISSION_DENIED", "keepass saveSync after key-file revocation");
  await rejectsCode(() => db.saveAs(ROOT + "/out/keyvault2.kdbx"), "VAEL_PERMISSION_DENIED", "keepass async saveAs after key-file revocation");
}
"#;

#[cfg(all(
    feature = "vael-archive",
    feature = "vael-config",
    feature = "vael-keepass",
    feature = "vael-template",
    feature = "node-compat",
    feature = "node-sqlite"
))]
#[test]
fn keepass_retained_key_file_reauthorized_after_revocation() {
    let (_dir, root) = make_fixture();
    let source = KEEPASS_REVOKED_KEY_SCRIPT
        .replace(
            "__ROOT__",
            &serde_json::to_string(root.to_str().expect("utf8 temp path")).expect("path json"),
        )
        .replace("__CHECKED_FS_OK__", checked_fs_ok());
    run_scoped(&source, &grant_flags(&root), &root);
}
