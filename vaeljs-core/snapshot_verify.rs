//! Pure snapshot verification and cfg/extension-parser helpers shared
//! by build.rs (snapshot generation, via #[path = "snapshot_verify.rs"])
//! and the library unit tests (via #[path = "../snapshot_verify.rs"] in
//! src/lib.rs, so cargo test -p vaeljs-core --lib snapshot_verify runs
//! them). Keep this file free of build-script-only dependencies: it must
//! compile unchanged in both crates.

#![allow(dead_code)]

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Canonical `(extension name, op count)` table in runtime registration
/// order. `vaeljs_host_io` is the manual op-override extension (no ops).
/// Keep in sync with `snapshot_stubs.rs`; `build.rs` verifies the exact
/// ordered extension list and per-extension ordered op lists of both the
/// real sources and the stub file against this table before generating.
const EXTENSION_OP_COUNTS: &[(&str, usize)] = &[
    ("vaeljs_builtins_lazy", 16),
    ("vaeljs_age", 5),
    ("vaeljs_assert", 1),
    ("vaeljs_cron", 7),
    ("vaeljs_crypto", 6),
    ("vaeljs_crypto_blake", 5),
    ("vaeljs_crypto_cipher", 8),
    ("vaeljs_crypto_hash", 18),
    ("vaeljs_crypto_shamir", 6),
    ("vaeljs_fs", 10),
    ("vaeljs_fs_acl", 9),
    ("vaeljs_os", 47),
    ("vaeljs_path", 2),
    ("vaeljs_ssh", 24),
    ("vaeljs_stdio", 6),
    ("vaeljs_uuid", 2),
    ("vaeljs_web_platform", 9),
    ("vaeljs_permissions_api", 5),
    ("vaeljs_archive", 11),
    ("vaeljs_keepass", 9),
    ("vaeljs_db", 24),
    ("vaeljs_db_migrate", 10),
    ("vaeljs_dotenv", 25),
    ("vaeljs_config", 4),
    ("vaeljs_env", 31),
    ("vaeljs_ansi_fmt_env", 1),
    ("vaeljs_ansi", 1),
    ("vaeljs_fmt", 2),
    ("vaeljs_exec", 60),
    ("vaeljs_fetch", 13),
    ("vaeljs_s3", 8),
    ("vaeljs_html", 59),
    ("vaeljs_http", 28),
    ("vaeljs_resilience_clock", 1),
    ("vaeljs_template", 11),
    ("vaeljs_unix", 21),
    ("vaeljs_linux", 74),
    ("vaeljs_darwin", 31),
    ("vaeljs_darwin_plist", 12),
    ("vaeljs_freebsd", 38),
    ("vaeljs_os_facades", 36),
    ("vaeljs_platform_gate", 3),
    ("vaeljs_win32", 139),
    ("vaeljs_win32_pe", 7),
    ("vaeljs_node_compat", 375),
    ("vaeljs_node_quic", 17),
    ("vaeljs_node_sqlite", 6),
    ("vaeljs_node_npm_fs", 5),
    ("vaeljs_node_ffi", 17),
    ("vaeljs_worker_threads", 28),
    ("vaeljs_node_http2", 23),
    ("vaeljs_host_plugin", 4),
    ("vaeljs_host_io", 0),
];
/// Target `cfg` values read from Cargo's `CARGO_CFG_TARGET_*` environment
/// variables (with triple-derived fallbacks only for arch/os/vendor/abi).
/// `env`, `endian`, and `pointer_width` come exclusively from Cargo: when
/// Cargo does not provide them they stay empty, so `cfg` predicates on
/// them evaluate to `false` and verification fails safe (no snapshot)
/// rather than assuming a little-endian 64-bit `gnu` target.
pub(super) struct TargetCfg {
    arch: String,
    os: String,
    vendor: String,
    env: String,
    endian: String,
    pointer_width: String,
    abi: String,
    family: String,
}

impl TargetCfg {
    pub(super) fn from_env(target: &str) -> Self {
        let parts: Vec<&str> = target.split('-').collect();
        let env_value = |name: &str| std::env::var(name).unwrap_or_default();
        let pick = |name: &str, fallback: &str| {
            let value = env_value(name);
            if value.is_empty() {
                fallback.to_owned()
            } else {
                value
            }
        };
        let arch = pick(
            "CARGO_CFG_TARGET_ARCH",
            parts.first().copied().unwrap_or(""),
        );
        let os = pick("CARGO_CFG_TARGET_OS", parts.get(2).copied().unwrap_or(""));
        let vendor = pick(
            "CARGO_CFG_TARGET_VENDOR",
            parts.get(1).copied().unwrap_or(""),
        );
        let abi = pick(
            "CARGO_CFG_TARGET_ABI",
            if parts.len() > 3 { parts[3] } else { "" },
        );
        let family = pick(
            "CARGO_CFG_TARGET_FAMILY",
            if arch == "wasm32" || arch == "wasm64" {
                "wasm"
            } else if os == "windows" {
                "windows"
            } else {
                "unix"
            },
        );
        Self {
            arch,
            os,
            vendor,
            env: env_value("CARGO_CFG_TARGET_ENV"),
            endian: env_value("CARGO_CFG_TARGET_ENDIAN"),
            pointer_width: env_value("CARGO_CFG_TARGET_POINTER_WIDTH"),
            abi,
            family,
        }
    }

    pub(super) fn is_wasm(&self) -> bool {
        self.arch == "wasm32" || self.arch == "wasm64"
    }
}
/// Evaluates a `cfg(...)` expression body against the enabled features and
/// the real target values from `CARGO_CFG_TARGET_*` (see [`TargetCfg`]).
///
/// Fails closed: any unknown predicate — including one nested inside
/// `not(...)`, `all(...)`, or `any(...)` — yields `Err`, so verification
/// fails and the snapshot is skipped rather than risk a misaligned
/// snapshot from silently treating the predicate as `false` (which
/// `not(unknown)` would otherwise turn into a spurious `true`).
fn eval_cfg(expr: &str, features: &HashSet<String>, target: &TargetCfg) -> Result<bool, String> {
    let tokens: Vec<String> = tokenize_cfg(expr);
    let mut pos = 0usize;
    let value = eval_cfg_tokens(&tokens, &mut pos, features, target)?;
    if pos != tokens.len() {
        return Err(format!(
            "malformed cfg expression `{expr}`: trailing tokens after predicate"
        ));
    }
    Ok(value)
}
fn tokenize_cfg(expr: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let chars: Vec<char> = expr.chars().collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() || c == ',' {
            i += 1;
        } else if c == '"' {
            let mut j = i + 1;
            let mut s = String::from("\"");
            while j < chars.len() && chars[j] != '"' {
                if chars[j] == '\\' && j + 1 < chars.len() {
                    s.push(chars[j]);
                    j += 1;
                }
                s.push(chars[j]);
                j += 1;
            }
            s.push('"');
            tokens.push(s);
            i = j + 1;
        } else if c.is_ascii_alphabetic() || c == '_' {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_alphanumeric() || chars[i] == '_') {
                i += 1;
            }
            tokens.push(chars[start..i].iter().collect());
        } else {
            tokens.push(c.to_string());
            i += 1;
        }
    }
    tokens
}
fn eval_cfg_tokens(
    tokens: &[String],
    pos: &mut usize,
    features: &HashSet<String>,
    target: &TargetCfg,
) -> Result<bool, String> {
    let Some(head) = tokens.get(*pos).cloned() else {
        return Err("malformed cfg expression: unexpected end of predicate".to_owned());
    };
    *pos += 1;
    if tokens.get(*pos).is_some_and(|t| t == "=") {
        *pos += 1;
        let Some(raw_value) = tokens.get(*pos).cloned() else {
            return Err(format!(
                "malformed cfg expression: missing value for predicate `{head}`"
            ));
        };
        if raw_value == "(" || raw_value == ")" || raw_value == "=" {
            return Err(format!(
                "malformed cfg expression: missing value for predicate `{head}`"
            ));
        }
        let value = raw_value.trim_matches('"').to_owned();
        *pos += 1;
        return match head.as_str() {
            "feature" => Ok(features.contains(&value)),
            "target_arch" => Ok(target.arch == value),
            "target_os" => Ok(target.os == value),
            "target_env" => Ok(target.env == value),
            "target_vendor" => Ok(target.vendor == value),
            "target_family" => Ok(target.family == value),
            "target_endian" => Ok(target.endian == value),
            "target_pointer_width" => Ok(target.pointer_width == value),
            "target_abi" => Ok(target.abi == value),
            _ => Err(format!(
                "unknown cfg predicate `{head}`: failing closed and skipping snapshot generation"
            )),
        };
    }
    if tokens.get(*pos).is_some_and(|t| t == "(") {
        *pos += 1;
        let mut values = Vec::new();
        while tokens.get(*pos).is_some_and(|t| t != ")") {
            values.push(eval_cfg_tokens(tokens, pos, features, target)?);
        }
        if tokens.get(*pos).is_none() {
            return Err(format!(
                "malformed cfg expression: unterminated `{head}(...)` predicate"
            ));
        }
        *pos += 1; // consume ')'
        return match head.as_str() {
            "all" => Ok(values.iter().all(|v| *v)),
            "any" => Ok(values.iter().any(|v| *v)),
            "not" => match values.as_slice() {
                [value] => Ok(!value),
                _ => Err(format!(
                    "malformed cfg expression: `not(...)` takes exactly one predicate, found {}",
                    values.len()
                )),
            },
            _ => Err(format!(
                "unknown cfg predicate `{head}(...)`: failing closed and skipping snapshot generation"
            )),
        };
    }
    match head.as_str() {
        "unix" => Ok(target.family == "unix"),
        "windows" => Ok(target.family == "windows" || target.os == "windows"),
        _ => Err(format!(
            "unknown cfg predicate `{head}`: failing closed and skipping snapshot generation"
        )),
    }
}
/// Finds the index of the matching close delimiter for the open delimiter
/// at `start` (naive byte scan; adequate for macro bodies here).
fn matching(text: &str, start: usize, open: u8, close: u8) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    let mut i = start;
    while i < bytes.len() {
        if bytes[i] == open {
            depth += 1;
        } else if bytes[i] == close {
            depth -= 1;
            if depth == 0 {
                return Some(i);
            }
        }
        i += 1;
    }
    None
}
/// Splits `inner` on top-level commas.
fn split_ops(inner: &str) -> Vec<String> {
    let mut parts = Vec::new();
    let mut depth_paren = 0i32;
    let mut depth_bracket = 0i32;
    let mut depth_angle = 0i32;
    let mut current = String::new();
    for c in inner.chars() {
        match c {
            '(' => depth_paren += 1,
            ')' => depth_paren -= 1,
            '[' => depth_bracket += 1,
            ']' => depth_bracket -= 1,
            '<' => depth_angle += 1,
            '>' => depth_angle -= 1,
            ',' if depth_paren == 0 && depth_bracket == 0 && depth_angle == 0 => {
                parts.push(std::mem::take(&mut current));
                continue;
            }
            _ => {}
        }
        current.push(c);
    }
    if !current.trim().is_empty() {
        parts.push(current);
    }
    parts
}
/// Extracts the op identity from one `ops = [...]` entry: the last path
/// segment (`password::op_x` and `crate::npm_cjs::op_x` both yield `op_x`).
fn op_name(entry: &str) -> String {
    let last = entry.rsplit("::").next().unwrap_or(entry).trim();
    last.chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect()
}
/// Parses every `deno_core::extension!` invocation in `text`, returning
/// `(name, active op names)` pairs in file order, with ops in listed
/// order. Invocations and ops gated off by the evaluated `cfg` are
/// skipped. An unknown `cfg` predicate anywhere a gate is evaluated
/// fails closed with `Err` (see [`eval_cfg`]).
fn parse_extensions(
    text: &str,
    features: &HashSet<String>,
    target: &TargetCfg,
) -> Result<Vec<(String, Vec<String>)>, String> {
    const MARKER: &str = "deno_core::extension!(";
    let mut results = Vec::new();
    let mut search = 0usize;
    while let Some(rel) = text[search..].find(MARKER) {
        let start = search + rel;
        search = start + MARKER.len();
        // Preceding #[cfg(...)] attributes gate the whole invocation.
        let mut prefix = text[..start].trim_end();
        let mut gated_off = false;
        while prefix.ends_with(']') {
            let Some(attr_start) = prefix.rfind("#[") else {
                break;
            };
            let attr = &prefix[attr_start + 2..prefix.len() - 1];
            if let Some(inner) = attr.strip_prefix("cfg(").and_then(|s| s.strip_suffix(')')) {
                if !eval_cfg(inner, features, target)? {
                    gated_off = true;
                }
                prefix = prefix[..attr_start].trim_end();
            } else {
                break;
            }
        }
        if gated_off {
            continue;
        }
        let open = start + MARKER.len() - 1;
        let Some(close) = matching(text, open, b'(', b')') else {
            continue;
        };
        let body = &text[open + 1..close];
        let name = body
            .trim_start()
            .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
            .next()
            .unwrap_or_default()
            .to_owned();
        let mut ops: Vec<String> = Vec::new();
        if let Some(ops_pos) = body.find("ops")
            && let Some(eq_rel) = body[ops_pos..].find('=')
        {
            let after_eq = &body[ops_pos + eq_rel..];
            if let Some(bracket_rel) = after_eq.find('[') {
                let bracket_open = ops_pos + eq_rel + bracket_rel;
                if let Some(bracket_close) = matching(body, bracket_open, b'[', b']') {
                    let inner = &body[bracket_open + 1..bracket_close];
                    for entry in split_ops(inner) {
                        let mut entry = entry.trim();
                        let mut active = true;
                        while let Some(rest) = entry.strip_prefix("#[") {
                            let Some(end) = rest.find(']') else {
                                break;
                            };
                            let attr = &rest[..end];
                            if let Some(inner_cfg) =
                                attr.strip_prefix("cfg(").and_then(|s| s.strip_suffix(')'))
                                && !eval_cfg(inner_cfg, features, target)?
                            {
                                active = false;
                            }
                            entry = rest[end + 1..].trim();
                        }
                        if active && !entry.is_empty() {
                            ops.push(op_name(entry));
                        }
                    }
                }
            }
        }
        results.push((name, ops));
    }
    Ok(results)
}
/// Recursively collects `.rs` files under `dir`.
fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rs(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}
/// One extension in ordered identity form: `(extension name, op names in
/// registration order)`. `vaeljs_host_io` is manual (no `extension!`
/// macro) and appears with an empty op list.
type ExtOps = (String, Vec<String>);
/// Verifies that `real` and `stubs` are the exact same ordered list:
/// same extension names in the same order, and the same op names in the
/// same order within each extension. Reordering any two ops or any two
/// extensions is a mismatch.
fn verify_ordered(real: &[ExtOps], stubs: &[ExtOps]) -> Result<(), String> {
    if real.len() != stubs.len() {
        return Err(format!(
            "ordered extension list length mismatch: src/ has {} extensions, snapshot_stubs.rs has {}",
            real.len(),
            stubs.len()
        ));
    }
    for (index, ((real_name, real_ops), (stub_name, stub_ops))) in
        real.iter().zip(stubs.iter()).enumerate()
    {
        if real_name != stub_name {
            return Err(format!(
                "ordered extension mismatch at position {index}: src/ has {real_name}, snapshot_stubs.rs has {stub_name}"
            ));
        }
        if real_ops.len() != stub_ops.len() {
            return Err(format!(
                "extension {real_name}: src/ has {} ops, snapshot_stubs.rs has {} ops",
                real_ops.len(),
                stub_ops.len()
            ));
        }
        for (op_index, (real_op, stub_op)) in real_ops.iter().zip(stub_ops.iter()).enumerate() {
            if real_op != stub_op {
                return Err(format!(
                    "extension {real_name}: op mismatch at position {op_index}: src/ has {real_op}, snapshot_stubs.rs has {stub_op}"
                ));
            }
        }
    }
    Ok(())
}
/// Verifies that `actual` equals `expected` exactly, name for name and
/// position for position.
fn verify_name_order(expected: &[String], actual: &[String], what: &str) -> Result<(), String> {
    if expected.len() != actual.len() {
        return Err(format!(
            "{what}: expected {} extensions, found {}",
            expected.len(),
            actual.len()
        ));
    }
    for (index, (want, got)) in expected.iter().zip(actual.iter()).enumerate() {
        if want != got {
            return Err(format!(
                "{what}: extension mismatch at position {index}: expected {want}, found {got}"
            ));
        }
    }
    Ok(())
}
/// Self-check: swapping two ops, or two extensions, in a copy of
/// `sample` must be rejected by [`verify_ordered`]. Runs on every
/// snapshot generation so the reorder detection cannot silently rot.
fn ordered_self_check(sample: &[ExtOps]) -> Result<(), String> {
    let mut swapped_ops: Vec<ExtOps> = sample.to_vec();
    let Some((_, ops)) = swapped_ops.iter_mut().find(|(_, ops)| ops.len() >= 2) else {
        return Err("self-check: no extension with at least two ops".to_owned());
    };
    ops.swap(0, 1);
    if verify_ordered(sample, &swapped_ops).is_ok() {
        return Err("self-check failed: swapping two ops was not rejected".to_owned());
    }
    if sample.len() >= 2 {
        let mut swapped_exts: Vec<ExtOps> = sample.to_vec();
        swapped_exts.swap(0, 1);
        if verify_ordered(sample, &swapped_exts).is_ok() {
            return Err("self-check failed: swapping two extensions was not rejected".to_owned());
        }
    }
    Ok(())
}
/// Returns whether the contiguous `#[cfg(...)]` attributes directly
/// preceding a statement start leave it active under the canonical
/// features/target. Statements inside a `#[cfg]`-gated enclosing block
/// (for example `if node_compat { ... }` in `runtime.rs`) have no such
/// attributes and are treated as active; generation only runs for the
/// exact canonical profiles, where those enclosing gates are on. An
/// unknown `cfg` predicate fails closed with `Err` (see [`eval_cfg`]).
fn preceding_cfg_active(
    prefix: &str,
    features: &HashSet<String>,
    target: &TargetCfg,
) -> Result<bool, String> {
    let mut prefix = prefix.trim_end();
    let mut active = true;
    while prefix.ends_with(']') {
        let Some(attr_start) = prefix.rfind("#[") else {
            break;
        };
        let attr = &prefix[attr_start + 2..prefix.len() - 1];
        if let Some(inner) = attr.strip_prefix("cfg(").and_then(|s| s.strip_suffix(')')) {
            if !eval_cfg(inner, features, target)? {
                active = false;
            }
            prefix = prefix[..attr_start].trim_end();
        } else {
            break;
        }
    }
    Ok(active)
}
/// Parses the runtime registration order from `src/runtime.rs`: the
/// `let mut extensions = vec![...]` entries and the following
/// `extensions.push(...::init())` statements, in source order, skipping
/// statements whose directly preceding `#[cfg(...)]` is off. The manual
/// `io_override_extension()` push yields `vaeljs_host_io` and ends the
/// scan (test-support pushes after it are not part of the canonical
/// snapshot list).
///
/// Fails closed: any other registration form — a vec entry or
/// `extensions.push(...)` argument that is not a plain `path::init()`
/// call, a bare `path::init()` outside the vec / a push, any method call
/// on `extensions.` other than `extensions.push(...)` (e.g.
/// `extensions.remove(0)`), any enclosing `#[cfg(...)] { ... }` block
/// around a registration, a terminator argument that is not strictly
/// `io_override_extension()`, or a missing `io_override_extension()`
/// terminator — yields `Err` instead of being
/// silently skipped, so snapshot generation is skipped rather than
/// risking a snapshot bound to a different extension list than the
/// runtime's. Inactive (cfg-off) unrecognized pushes are the canonical
/// exception: e.g. the `native-addons` `extension_with_authorizer` push
/// does not register anything in a canonical profile.
fn parse_runtime_extension_order(
    text: &str,
    features: &HashSet<String>,
    target: &TargetCfg,
) -> Result<Vec<String>, String> {
    /// Returns the final path segment of a plain `a::b::name` path, or
    /// `None` if `path` is anything else (a call, a block, an expression).
    fn plain_path_name(path: &str) -> Option<String> {
        let path = path.trim();
        if path.is_empty() {
            return None;
        }
        for segment in path.split("::") {
            let segment = segment.trim();
            let mut chars = segment.chars();
            if !matches!(chars.next(), Some(c) if c.is_ascii_alphabetic() || c == '_') {
                return None;
            }
            if !chars.all(|c| c.is_ascii_alphanumeric() || c == '_') {
                return None;
            }
        }
        path.rsplit("::").next().map(|name| name.trim().to_owned())
    }

    let unrecognized = |form: &str| -> String {
        format!(
            "runtime.rs: unrecognized extension registration form ({form}): \
             failing closed and skipping snapshot generation"
        )
    };

    let Some(start) = text.find("let mut extensions = vec![") else {
        return Err("runtime.rs: extensions vec not found".to_owned());
    };
    let slice = &text[start..];
    let vec_open = "let mut extensions = vec![".len() - 1;
    let Some(vec_close) = matching(slice, vec_open, b'[', b']') else {
        return Err("runtime.rs: extensions vec closing bracket not found".to_owned());
    };
    let mut out: Vec<String> = Vec::new();

    // Vec entries: each active entry must be a plain `path::init(...)`.
    for entry in split_ops(&slice[vec_open + 1..vec_close]) {
        let mut entry = entry.trim();
        if entry.is_empty() {
            continue;
        }
        let mut active = true;
        while let Some(rest) = entry.strip_prefix("#[") {
            let Some(end) = rest.find(']') else {
                return Err(unrecognized(
                    "unterminated attribute in extensions vec entry",
                ));
            };
            let attr = &rest[..end];
            if let Some(inner) = attr.strip_prefix("cfg(").and_then(|s| s.strip_suffix(')')) {
                if !eval_cfg(inner, features, target)? {
                    active = false;
                }
            } else {
                return Err(unrecognized("non-cfg attribute in extensions vec entry"));
            }
            entry = rest[end + 1..].trim();
        }
        if !active {
            continue;
        }
        let Some(init_rel) = entry.find("::init(") else {
            return Err(unrecognized("extensions vec entry without ::init()"));
        };
        let Some(name) = plain_path_name(&entry[..init_rel]) else {
            return Err(unrecognized(
                "extensions vec entry is not a plain path::init() call",
            ));
        };
        out.push(name);
    }

    // Push statements after the vec, up to the io-override terminator.
    // Helpers for the fail-closed scan: a cfg-gated block directly
    // wrapping a registration, and any non-`push` method on `extensions`.
    fn cfg_block_pos(slice: &str, from: usize) -> Option<usize> {
        let mut search = from;
        while let Some(rel) = slice[search..].find("#[cfg(") {
            let attr_start = search + rel;
            let Some(attr_close) = matching(slice, attr_start + 1, b'[', b']') else {
                return Some(attr_start);
            };
            let mut pos = attr_close + 1;
            // Skip whitespace and comments between `]` and the next token.
            loop {
                while pos < slice.len() && slice.as_bytes()[pos].is_ascii_whitespace() {
                    pos += 1;
                }
                if slice[pos..].starts_with("//") {
                    pos += slice[pos..].find('\n')? + 1;
                } else if slice[pos..].starts_with("/*") {
                    pos += slice[pos..].find("*/")? + 2;
                } else {
                    break;
                }
            }
            if slice.as_bytes().get(pos) == Some(&b'{') {
                return Some(attr_start);
            }
            search = attr_close + 1;
        }
        None
    }
    /// Skips ASCII whitespace and `//` / `/* ... */` comments starting
    /// at `pos`, returning the index of the next token. Returns `None`
    /// on an unterminated comment (nothing after it can be scanned
    /// reliably).
    fn skip_trivia(slice: &str, mut pos: usize) -> Option<usize> {
        loop {
            while pos < slice.len() && slice.as_bytes()[pos].is_ascii_whitespace() {
                pos += 1;
            }
            if slice[pos..].starts_with("//") {
                pos += slice[pos..].find('\n')? + 1;
            } else if slice[pos..].starts_with("/*") {
                pos += slice[pos..].find("*/")? + 2;
            } else {
                break;
            }
        }
        Some(pos)
    }
    /// Finds the next method call on the `extensions` identifier:
    /// `extensions`, optional whitespace/comments, `.`, optional
    /// whitespace/comments, then a method name. Returns the identifier
    /// start, the method name, and the index just past the method name.
    /// Matching the bare identifier plus trivia (rather than the
    /// literal `extensions.`) means spaced forms such as
    /// `extensions .remove(0)` or `extensions /* c */ .pop()` are seen
    /// as method calls too, so non-`push` ones fail closed instead of
    /// slipping past the scan.
    fn extensions_method(slice: &str, from: usize) -> Option<(usize, String, usize)> {
        let bytes = slice.as_bytes();
        let mut search = from;
        while let Some(rel) = slice[search..].find("extensions") {
            let pos = search + rel;
            if pos > 0 {
                let before = bytes[pos - 1];
                if before.is_ascii_alphanumeric() || before == b'_' {
                    search = pos + 1;
                    continue;
                }
            }
            let after_ident = pos + "extensions".len();
            if matches!(bytes.get(after_ident), Some(c) if c.is_ascii_alphanumeric() || *c == b'_')
            {
                search = pos + 1;
                continue;
            }
            let dot_pos = skip_trivia(slice, after_ident)?;
            if bytes.get(dot_pos) != Some(&b'.') {
                search = after_ident;
                continue;
            }
            let method_start = skip_trivia(slice, dot_pos + 1)?;
            let mut method_end = method_start;
            while method_end < bytes.len()
                && (bytes[method_end].is_ascii_alphanumeric() || bytes[method_end] == b'_')
            {
                method_end += 1;
            }
            if method_end == method_start {
                search = pos + 1;
                continue;
            }
            return Some((pos, slice[method_start..method_end].to_owned(), method_end));
        }
        None
    }

    let mut cursor = vec_close + 1;
    loop {
        let ext = extensions_method(slice, cursor);
        let init_pos = slice[cursor..].find("::init(").map(|rel| cursor + rel);
        let io_pos = slice[cursor..]
            .find("io_override_extension()")
            .map(|rel| cursor + rel);
        let next = [
            ext.as_ref().map(|(pos, _, _)| (*pos, "extensions")),
            init_pos.map(|pos| (pos, "init")),
            io_pos.map(|pos| (pos, "io")),
        ]
        .into_iter()
        .flatten()
        .min_by_key(|(pos, _)| *pos);
        // A `#[cfg(...)] { ... }` block before the next registration
        // would hide that registration behind a gate this parser cannot
        // see from the push itself. Reject it unconditionally. (`if`
        // blocks and cfg blocks *inside* a push argument are not direct
        // `]` + `{` in the gap before a push, and are skipped as the
        // cursor advances past each completed push call.)
        if let Some(cfg_pos) = cfg_block_pos(slice, cursor)
            && next.is_none_or(|(next_pos, _)| cfg_pos < next_pos)
        {
            return Err(unrecognized(
                "#[cfg(...)] block around extension registration",
            ));
        }
        let Some((pos, kind)) = next else {
            return Err("runtime.rs: io_override_extension() terminator not found: \
                 failing closed and skipping snapshot generation"
                .to_owned());
        };
        match kind {
            "init" => return Err(unrecognized("bare ::init() outside extensions vec/push")),
            "io" => {
                return Err(unrecognized(
                    "io_override_extension() outside extensions.push(...)",
                ));
            }
            _ => {
                let (_, method, method_end) = ext.expect("extensions candidate");
                if method != "push" {
                    return Err(unrecognized(&format!("extensions.{method}(...)")));
                }
                // `method_end` is just past `push`, however much
                // trivia separated `extensions`, `.`, and `push`;
                // only trivia may intervene before the call `(`.
                let open = skip_trivia(slice, method_end)
                    .filter(|&start| slice.as_bytes().get(start) == Some(&b'('));
                let active = preceding_cfg_active(&slice[..pos], features, target)?;
                let Some(push_open) = open else {
                    if active {
                        return Err(unrecognized("extensions.push without a call"));
                    }
                    let Some(semi_rel) = slice[pos..].find(';') else {
                        return Err(unrecognized("unterminated inactive extensions.push"));
                    };
                    cursor = pos + semi_rel + 1;
                    continue;
                };
                let close = matching(slice, push_open, b'(', b')')
                    .ok_or_else(|| unrecognized("unterminated extensions.push(...)"))?;
                let arg = slice[push_open + 1..close].trim();
                if arg == "io_override_extension()" {
                    if active {
                        out.push("vaeljs_host_io".to_owned());
                        return Ok(out);
                    }
                    cursor = close + 1;
                    continue;
                }
                if arg.starts_with("io_override_extension") {
                    // The terminator must be exactly
                    // `io_override_extension()` with nothing trailing
                    // (e.g. `.clone()`), not a prefix of a larger
                    // expression.
                    if active {
                        return Err(unrecognized(
                            "extensions.push(io_override_extension()...) terminator \
                             is not exactly io_override_extension()",
                        ));
                    }
                    cursor = close + 1;
                    continue;
                }
                if !active {
                    cursor = close + 1;
                    continue;
                }
                let arg_start = push_open
                    + 1
                    + (slice[push_open + 1..close].len()
                        - slice[push_open + 1..close].trim_start().len());
                let Some(init_rel) = slice[arg_start..close].find("::init(") else {
                    return Err(unrecognized(
                        "extensions.push(...) argument without ::init()",
                    ));
                };
                let init_pos = arg_start + init_rel;
                let Some(name) = plain_path_name(&slice[arg_start..init_pos]) else {
                    return Err(unrecognized(
                        "extensions.push(...) argument is not a plain path::init() call",
                    ));
                };
                out.push(name);
                cursor = close + 1;
            }
        }
    }
}
/// Parses the extension order of the `vaeljs_snapshot_stub_extensions()`
/// function in `snapshot_stubs.rs` (the `stub_N::<name>::init()` calls).
fn parse_stub_fn_order(text: &str) -> Vec<String> {
    let Some(start) = text.find("pub fn vaeljs_snapshot_stub_extensions") else {
        return Vec::new();
    };
    let slice = &text[start..];
    let mut out = Vec::new();
    let mut search = 0usize;
    while let Some(rel) = slice[search..].find("::init(") {
        let pos = search + rel;
        let mut name_start = pos;
        while name_start > 0 {
            let c = slice.as_bytes()[name_start - 1];
            if c.is_ascii_alphanumeric() || c == b'_' {
                name_start -= 1;
            } else {
                break;
            }
        }
        out.push(slice[name_start..pos].to_owned());
        search = pos + "::init(".len();
    }
    out
}
/// Returns the top-level module names declared in `lib.rs` whose
/// directly preceding `#[cfg(...)]` attributes evaluate to off under
/// the canonical features/target (for example `mod otel;` under
/// `vael-otel`, or `mod messaging;` under the messaging features).
/// Files for such modules are not compiled into the canonical runtime
/// at all, so extensions defined in them are inactive regardless of
/// any inner `extension!` gates: a whole-file gate is exactly how
/// `vaeljs_otel` and the `vaeljs_redis`/`vaeljs_nats`/`vaeljs_amqp`
/// extensions stay out of the canonical profile.
fn inactive_top_level_modules(
    lib_text: &str,
    features: &HashSet<String>,
    target: &TargetCfg,
) -> Result<HashSet<String>, String> {
    let mut inactive = HashSet::new();
    let mut search = 0usize;
    while let Some(rel) = lib_text[search..].find("mod ") {
        let pos = search + rel;
        search = pos + 4;
        if pos > 0 {
            let before = lib_text.as_bytes()[pos - 1];
            if before.is_ascii_alphanumeric() || before == b'_' {
                continue;
            }
        }
        let rest = lib_text[pos + 4..].trim_start();
        let name_len = rest
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .map(char::len_utf8)
            .sum::<usize>();
        if name_len == 0 {
            continue;
        }
        let name = &rest[..name_len];
        if !rest[name_len..].trim_start().starts_with(';') {
            continue;
        }
        // Statement start includes an optional `pub` / `pub(crate)`.
        let mut stmt_start = pos;
        let before = lib_text[..pos].trim_end();
        for keyword in ["pub(crate)", "pub"] {
            if before.ends_with(keyword) {
                stmt_start = before.len() - keyword.len();
                break;
            }
        }
        if !preceding_cfg_active(&lib_text[..stmt_start], features, target)? {
            inactive.insert(name.to_owned());
        }
    }
    Ok(inactive)
}
/// Verifies the exact ordered extension/op identity of the real sources
/// and `snapshot_stubs.rs` against [`EXTENSION_OP_COUNTS`], the runtime
/// registration order in `src/runtime.rs`, and the stub-extension
/// function order. Any drift — including an unexpected extra active
/// extension in `src/` — rejects snapshot generation.
pub(super) fn verify_snapshot(
    manifest_dir: &Path,
    features: &HashSet<String>,
    target: &TargetCfg,
) -> Result<(), String> {
    let canonical: Vec<String> = EXTENSION_OP_COUNTS
        .iter()
        .map(|(name, _)| (*name).to_owned())
        .collect();
    let canonical_set: HashSet<&str> = canonical.iter().map(String::as_str).collect();
    let canonical_no_host: Vec<String> = canonical
        .iter()
        .filter(|name| name.as_str() != "vaeljs_host_io")
        .cloned()
        .collect();

    let lib_text = std::fs::read_to_string(manifest_dir.join("src/lib.rs"))
        .map_err(|err| format!("read src/lib.rs: {err}"))?;
    let inactive_modules = inactive_top_level_modules(&lib_text, features, target)?;

    let mut files = Vec::new();
    collect_rs(&manifest_dir.join("src"), &mut files);
    files.sort();
    let mut real_map: HashMap<String, Vec<String>> = HashMap::new();
    for file in &files {
        if let Some(stem) = file.file_stem().and_then(|s| s.to_str())
            && inactive_modules.contains(stem)
        {
            continue;
        }
        let text = std::fs::read_to_string(file)
            .map_err(|err| format!("read {}: {err}", file.display()))?;
        for (name, ops) in parse_extensions(&text, features, target)? {
            if real_map.insert(name.clone(), ops).is_some() {
                return Err(format!(
                    "extension {name}: duplicate active extension! in src/"
                ));
            }
        }
    }
    for name in real_map.keys() {
        if !canonical_set.contains(name.as_str()) {
            return Err(format!(
                "unexpected extension {name} active in src/ but absent from the canonical snapshot table"
            ));
        }
    }
    for name in &canonical_no_host {
        if !real_map.contains_key(name) {
            return Err(format!("extension {name} not found in src/"));
        }
    }
    let real_ordered: Vec<ExtOps> = canonical
        .iter()
        .map(|name| {
            let ops = if name == "vaeljs_host_io" {
                Vec::new()
            } else {
                real_map[name].clone()
            };
            (name.clone(), ops)
        })
        .collect();

    let stub_text = std::fs::read_to_string(manifest_dir.join("snapshot_stubs.rs"))
        .map_err(|err| format!("read snapshot_stubs.rs: {err}"))?;
    let stub_list = parse_extensions(&stub_text, features, target)?;
    let stub_names: Vec<String> = stub_list.iter().map(|(name, _)| name.clone()).collect();
    verify_name_order(
        &canonical_no_host,
        &stub_names,
        "snapshot_stubs.rs extension definitions",
    )?;
    let mut stub_ordered = stub_list;
    stub_ordered.push(("vaeljs_host_io".to_owned(), Vec::new()));

    let runtime_text = std::fs::read_to_string(manifest_dir.join("src/runtime.rs"))
        .map_err(|err| format!("read src/runtime.rs: {err}"))?;
    let runtime_order = parse_runtime_extension_order(&runtime_text, features, target)?;
    verify_name_order(&canonical, &runtime_order, "src/runtime.rs registration")?;

    let fn_order = parse_stub_fn_order(&stub_text);
    verify_name_order(
        &canonical_no_host,
        &fn_order,
        "vaeljs_snapshot_stub_extensions()",
    )?;

    for (name, expected) in EXTENSION_OP_COUNTS {
        let real_len = real_ordered
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, ops)| ops.len())
            .unwrap_or(usize::MAX);
        let stub_len = stub_ordered
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, ops)| ops.len())
            .unwrap_or(usize::MAX);
        if real_len != *expected || stub_len != *expected {
            return Err(format!(
                "extension {name}: op count src/={real_len} stubs={stub_len} != snapshot table {expected}"
            ));
        }
    }

    verify_ordered(&real_ordered, &stub_ordered)?;
    ordered_self_check(&stub_ordered)?;
    Ok(())
}

/// ECMAScript string-literal encoding (mirrors `builtins::js_string` for
/// the plain-ASCII OS constants substituted into the vael shim).
fn shim_js_string(value: &str) -> String {
    let mut literal = String::with_capacity(value.len() + 2);
    literal.push('"');
    for character in value.chars() {
        match character {
            '"' => literal.push_str("\\\""),
            '\\' => literal.push_str("\\\\"),
            '\n' => literal.push_str("\\n"),
            '\r' => literal.push_str("\\r"),
            '\t' => literal.push_str("\\t"),
            character if character.is_control() => {
                literal.push_str(&format!("\\u{{{:x}}}", character as u32));
            }
            character => literal.push(character),
        }
    }
    literal.push('"');
    literal
}

/// Extracts the `HOST_JS` raw-string body from `src/fs_intrinsics.rs`.
fn extract_fs_host_js(manifest_dir: &Path) -> Result<String, String> {
    let text = std::fs::read_to_string(manifest_dir.join("src/fs_intrinsics.rs"))
        .map_err(|err| format!("read src/fs_intrinsics.rs: {err}"))?;
    let start = text
        .find("const HOST_JS")
        .ok_or_else(|| "HOST_JS not found in src/fs_intrinsics.rs".to_owned())?;
    let body_start = text[start..]
        .find("r#\"")
        .map(|rel| start + rel + 3)
        .ok_or_else(|| "HOST_JS raw string open not found".to_owned())?;
    let body_end = text[body_start..]
        .find("\"#;")
        .map(|rel| body_start + rel)
        .ok_or_else(|| "HOST_JS raw string close not found".to_owned())?;
    Ok(text[body_start..body_end].to_owned())
}

/// Rebuilds the canonical `registerEnabledLazyGroups` init script from
/// the feature set (mirrors `builtins::build_lazy_factories_init`).
fn canonical_lazy_factories(features: &HashSet<String>, target: &TargetCfg) -> String {
    let has = |name: &str| features.contains(name);
    let wasm = target.is_wasm();
    let mut out = String::from("function registerEnabledLazyGroups(registerLazy) {\n");
    let reg = |out: &mut String, group: &str, specs: &str| {
        out.push_str(&format!("        registerLazy({group:?}, {specs});\n"));
    };
    if has("vael-archive") {
        reg(&mut out, "archive", "[\"vael:archive\"]");
    }
    if has("vael-keepass") {
        reg(&mut out, "keepass", "[\"vael:keepass\"]");
    }
    if has("vael-ansi") {
        reg(&mut out, "ansi", "[\"vael:ansi\"]");
    }
    if has("vael-fmt") {
        reg(
            &mut out,
            "fmt",
            "[\"vael:fmt\", \"vael:fmt/bytes\", \"vael:fmt/duration\", \"vael:fmt/inspect\", \"vael:fmt/printf\", \"vael:fmt/strip-ansi-code\"]",
        );
    }
    if has("vael-slices") {
        reg(&mut out, "slices", "[\"vael:slices\"]");
    }
    if has("vael-db") {
        reg(&mut out, "db", "[\"vael:db\", \"vael:db/migrate\"]");
    }
    if has("vael-env") {
        reg(&mut out, "env", "[\"vael:os/env\"]");
    }
    if has("vael-dotenv") {
        reg(&mut out, "dotenv", "[\"vael:dotenv\"]");
    }
    if has("vael-config") {
        reg(
            &mut out,
            "config",
            "[\"vael:config\", \"vael:config/dotenv\", \"vael:config/env\", \"vael:config/json\", \"vael:config/jsonc\", \"vael:config/keepass\", \"vael:config/map\", \"vael:config/toml\", \"vael:config/yaml\"]",
        );
    }
    if has("vael-exec") {
        if !wasm {
            reg(
                &mut out,
                "exec",
                "[\"vael:exec\", \"vael:exec/script\", \"vael:exec/sh\", \"vael:exec/bash\", \"vael:exec/pwsh\", \"vael:exec/powershell\", \"vael:exec/cmd\", \"vael:exec/python\", \"vael:exec/uv\", \"vael:exec/node\", \"vael:exec/deno\", \"vael:exec/bun\", \"vael:exec/go\", \"vael:exec/dotnet\", \"vael:exec/ruby\"]",
            );
        } else {
            reg(&mut out, "exec", "[\"vael:exec\"]");
        }
    }
    if has("vael-fetch") {
        reg(&mut out, "fetch", "[\"vael:fetch\"]");
    }
    if has("vael-s3") {
        reg(&mut out, "s3", "[\"vael:s3\"]");
    }
    if has("vael-html") {
        reg(&mut out, "html", "[\"vael:html\"]");
    }
    if has("vael-http") {
        reg(&mut out, "http", "[\"vael:http\"]");
    }
    if has("vael-template") {
        reg(&mut out, "template", "[\"vael:template\"]");
    }
    if has("vael-unix") {
        reg(
            &mut out,
            "unix",
            "[\"vael:unix/rlimit\", \"vael:unix/signals\", \"vael:unix/user\"]",
        );
    }
    if has("vael-linux") {
        reg(
            &mut out,
            "linux",
            "[\"vael:linux/keyring\", \"vael:linux/libsecret\", \"vael:linux/mounts\", \"vael:linux/systemd\"]",
        );
    }
    if has("vael-darwin") {
        reg(
            &mut out,
            "darwin",
            "[\"vael:darwin/keychain\", \"vael:darwin/launchd\", \"vael:darwin/plist\"]",
        );
    } else if has("vael-darwin-plist") {
        reg(&mut out, "darwin-plist", "[\"vael:darwin/plist\"]");
    }
    if has("vael-freebsd") {
        reg(
            &mut out,
            "freebsd",
            "[\"vael:freebsd/jails\", \"vael:freebsd/rc\"]",
        );
    }
    if has("vael-os-facades") {
        reg(
            &mut out,
            "os_facades",
            "[\"vael:os/keyring\", \"vael:os/service\"]",
        );
    }
    if has("vael-win32") {
        reg(
            &mut out,
            "win32",
            "[\"vael:win32/accounts\", \"vael:win32/cred\", \"vael:win32/env\", \"vael:win32/pe\", \"vael:win32/registry\", \"vael:win32/scheduler\", \"vael:win32/service\", \"vael:win32/shortcut\"]",
        );
    } else if has("vael-win32-pe") {
        reg(&mut out, "win32-pe", "[\"vael:win32/pe\"]");
    }
    if has("vael-redis") {
        reg(&mut out, "redis", "[\"vael:redis\"]");
    }
    if has("vael-nats") {
        reg(&mut out, "nats", "[\"vael:nats\"]");
    }
    if has("vael-amqp") {
        reg(&mut out, "amqp", "[\"vael:amqp\"]");
    }
    if has("vael-error") {
        reg(&mut out, "error", "[\"vael:error\"]");
    }
    if has("vael-results") {
        reg(&mut out, "results", "[\"vael:results\"]");
    }
    if has("vael-concurrency") {
        reg(&mut out, "concurrency", "[\"vael:concurrency\"]");
    }
    if has("vael-log") || has("vael-trace") || has("vael-metrics") {
        let mut specs = String::from("[");
        if has("vael-log") {
            specs.push_str("\"vael:log\",");
            if !wasm {
                specs.push_str("\"vael:log/file\",");
            }
            specs.push_str("\"vael:log/json\",");
        }
        if has("vael-trace") {
            specs.push_str("\"vael:trace\",");
        }
        if has("vael-metrics") {
            specs.push_str("\"vael:metrics\",");
        }
        if has("vael-otel") && !wasm {
            specs.push_str("\"vael:otel\",");
        }
        specs.push(']');
        out.push_str(&format!("        registerLazy(\"telemetry\", {specs});\n"));
    }
    if has("vael-resilience") {
        reg(
            &mut out,
            "resilience",
            "[\"vael:resilience\", \"vael:resilience/http\"]",
        );
    }
    out.push_str("    }");
    out
}

/// Builds the exact substituted `<vaeljs:builtins>` shim source for the
/// given canonical feature set and target (W3-1), mirroring
/// `builtins::build_vael_shim` + `substitute_vael_token` from the source
/// files on disk. Used by `build.rs` to bake the shim into the startup
/// snapshot as a callable function; a lib test below asserts byte
/// equality with `crate::builtins::vael_shim()` for the test build's
/// feature set so drift between the two builders fails loudly instead
/// of silently baking a stale shim.
pub(super) fn canonical_vael_shim(
    manifest_dir: &Path,
    features: &HashSet<String>,
    target: &TargetCfg,
) -> Result<String, String> {
    let has = |name: &str| features.contains(name);
    let wasm = target.is_wasm();
    let windows = target.os == "windows";
    let platform = if target.os == "macos" {
        "darwin".to_owned()
    } else {
        target.os.clone()
    };
    let arch = match target.arch.as_str() {
        "x86_64" => "amd64".to_owned(),
        "aarch64" => "arm64".to_owned(),
        "x86" => "386".to_owned(),
        "arm" => "arm".to_owned(),
        "riscv64" => "riscv64".to_owned(),
        "powerpc64" => {
            if target.endian == "little" {
                "ppc64le".to_owned()
            } else {
                "ppc64".to_owned()
            }
        }
        "powerpc" => {
            if target.endian == "little" {
                "ppc64le".to_owned()
            } else {
                "ppc64".to_owned()
            }
        }
        "s390x" => "s390x".to_owned(),
        "loongarch64" => "loong64".to_owned(),
        other => other.to_owned(),
    };
    let bool_str = |value: bool| if value { "true" } else { "false" };
    // Registry-entry helper: `["spec", null],` entries joined as in
    // `builtins.rs` (entries after the first carry the alignment
    // newline of the source token site).
    let registry = |specs: &[&str], indent: &str| -> String {
        let mut out = String::new();
        for (index, spec) in specs.iter().enumerate() {
            if index > 0 {
                out.push_str(indent);
            }
            out.push_str(&format!("[\"{spec}\", null],"));
        }
        out
    };
    let token_value = |token: &str| -> Result<Option<String>, String> {
        let value: Option<String> = match token {
            "__VAEL_FS_FACADE__" => {
                let base = manifest_dir.join("../vaeljs-builtins/src");
                let glob = std::fs::read_to_string(base.join("fs_glob.js"))
                    .map_err(|err| format!("read fs_glob.js: {err}"))?;
                let fs = std::fs::read_to_string(base.join("fs.js"))
                    .map_err(|err| format!("read fs.js: {err}"))?;
                Some(format!(
                    "(function () {{\n{glob}\n{fs}\nreturn installFs;\n}})()"
                ))
            }
            "__VAEL_FS_HOST__" => Some(extract_fs_host_js(manifest_dir)?),
            "__VAEL_OS_PLATFORM__" => Some(shim_js_string(&platform)),
            "__VAEL_OS_ARCH__" => Some(shim_js_string(&arch)),
            "__VAEL_OS_WINDOWS__" => Some(bool_str(windows).to_owned()),
            "__VAEL_OS_LINUX__" => Some(bool_str(target.os == "linux").to_owned()),
            "__VAEL_OS_DARWIN__" => Some(bool_str(target.os == "macos").to_owned()),
            "__VAEL_OS_FREEBSD__" => Some(bool_str(target.os == "freebsd").to_owned()),
            "__VAEL_OS_UNIX__" => Some(bool_str(target.family == "unix").to_owned()),
            "__VAEL_OS_EOL__" => Some(shim_js_string(if windows { "\r\n" } else { "\n" })),
            "__VAEL_OS_PATH_SEP__" => Some(shim_js_string(if windows { ";" } else { ":" })),
            "__VAEL_OS_DIR_SEP__" => Some(shim_js_string(if windows { "\\" } else { "/" })),
            "__VAEL_OS_DEV_NULL__" => Some(shim_js_string(if windows {
                "\\\\.\\nul"
            } else {
                "/dev/null"
            })),
            "__VAEL_OS_EXE_EXT__" => Some(shim_js_string(if windows { ".exe" } else { "" })),
            "// __VAEL_LAZY_FACTORIES__" => Some(canonical_lazy_factories(features, target)),
            "// __VAEL_ARCHIVE_REGISTRY_ENTRY__" => Some(if has("vael-archive") {
                registry(&["vael:archive"], "")
            } else {
                String::new()
            }),
            "// __VAEL_KEEPASS_REGISTRY_ENTRY__" => Some(if has("vael-keepass") {
                registry(&["vael:keepass"], "")
            } else {
                String::new()
            }),
            "// __VAEL_ANSI_REGISTRY_ENTRY__" => Some(if has("vael-ansi") {
                registry(&["vael:ansi"], "")
            } else {
                String::new()
            }),
            "// __VAEL_FMT_REGISTRY_ENTRIES__" => Some(if has("vael-fmt") {
                registry(
                    &[
                        "vael:fmt",
                        "vael:fmt/bytes",
                        "vael:fmt/duration",
                        "vael:fmt/inspect",
                        "vael:fmt/printf",
                        "vael:fmt/strip-ansi-code",
                    ],
                    "\n        ",
                )
            } else {
                String::new()
            }),
            "// __VAEL_NATIVE_ENTRIES__" => Some(if has("vael-chars") {
                "...globalThis.__vaelNativeBuiltins,".to_owned()
            } else {
                String::new()
            }),
            "// __VAEL_NATIVE_STRINGS_ENTRY__" => Some(if has("vael-strings") {
                "...globalThis.__vaelNativeStrings,".to_owned()
            } else {
                String::new()
            }),
            "// __VAEL_SLICES_REGISTRY_ENTRY__" => Some(if has("vael-slices") {
                registry(&["vael:slices"], "")
            } else {
                String::new()
            }),
            "// __VAEL_DB_REGISTRY_ENTRY__" => Some(if has("vael-db") {
                registry(&["vael:db", "vael:db/migrate"], "\n        ")
            } else {
                String::new()
            }),
            "// __VAEL_ENV_REGISTRY_ENTRY__" => Some(if has("vael-env") {
                registry(&["vael:os/env"], "")
            } else {
                String::new()
            }),
            "// __VAEL_CONFIG_REGISTRY_ENTRIES__" => Some(if has("vael-config") {
                registry(
                    &[
                        "vael:config",
                        "vael:config/dotenv",
                        "vael:config/env",
                        "vael:config/json",
                        "vael:config/jsonc",
                        "vael:config/keepass",
                        "vael:config/map",
                        "vael:config/toml",
                        "vael:config/yaml",
                    ],
                    "\n        ",
                )
            } else {
                String::new()
            }),
            "// __VAEL_DOTENV_REGISTRY_ENTRY__" => Some(if has("vael-dotenv") {
                registry(&["vael:dotenv"], "")
            } else {
                String::new()
            }),
            "// __VAEL_EXEC_REGISTRY_ENTRY__" => Some(if has("vael-exec") {
                if !wasm {
                    registry(
                        &[
                            "vael:exec",
                            "vael:exec/script",
                            "vael:exec/sh",
                            "vael:exec/bash",
                            "vael:exec/pwsh",
                            "vael:exec/powershell",
                            "vael:exec/cmd",
                            "vael:exec/python",
                            "vael:exec/uv",
                            "vael:exec/node",
                            "vael:exec/deno",
                            "vael:exec/bun",
                            "vael:exec/go",
                            "vael:exec/dotnet",
                            "vael:exec/ruby",
                        ],
                        "\n        ",
                    )
                } else {
                    registry(&["vael:exec"], "")
                }
            } else {
                String::new()
            }),
            "// __VAEL_FETCH_REGISTRY_ENTRY__" => Some(if has("vael-fetch") {
                registry(&["vael:fetch"], "")
            } else {
                String::new()
            }),
            "// __VAEL_S3_REGISTRY_ENTRY__" => Some(if has("vael-s3") {
                registry(&["vael:s3"], "")
            } else {
                String::new()
            }),
            "// __VAEL_HTML_REGISTRY_ENTRY__" => Some(if has("vael-html") {
                registry(&["vael:html"], "")
            } else {
                String::new()
            }),
            "// __VAEL_HTTP_REGISTRY_ENTRY__" => Some(if has("vael-http") {
                registry(&["vael:http"], "")
            } else {
                String::new()
            }),
            "// __VAEL_TEMPLATE_REGISTRY_ENTRY__" => Some(if has("vael-template") {
                registry(&["vael:template"], "")
            } else {
                String::new()
            }),
            "// __VAEL_UNIX_REGISTRY_ENTRIES__" => Some(if has("vael-unix") {
                registry(
                    &["vael:unix/rlimit", "vael:unix/signals", "vael:unix/user"],
                    "\n             ",
                )
            } else {
                String::new()
            }),
            "// __VAEL_LINUX_REGISTRY_ENTRIES__" => Some(if has("vael-linux") {
                registry(
                    &[
                        "vael:linux/keyring",
                        "vael:linux/libsecret",
                        "vael:linux/mounts",
                        "vael:linux/systemd",
                    ],
                    "\n             ",
                )
            } else {
                String::new()
            }),
            "// __VAEL_DARWIN_REGISTRY_ENTRIES__" => Some(if has("vael-darwin") {
                registry(
                    &[
                        "vael:darwin/keychain",
                        "vael:darwin/launchd",
                        "vael:darwin/plist",
                    ],
                    "\n             ",
                )
            } else if has("vael-darwin-plist") {
                registry(&["vael:darwin/plist"], "")
            } else {
                String::new()
            }),
            "// __VAEL_FREEBSD_REGISTRY_ENTRIES__" => Some(if has("vael-freebsd") {
                registry(
                    &["vael:freebsd/jails", "vael:freebsd/rc"],
                    "\n             ",
                )
            } else {
                String::new()
            }),
            "// __VAEL_OS_FACADES_KEYRING_REGISTRY_ENTRY__" => Some(if has("vael-os-facades") {
                registry(&["vael:os/keyring"], "")
            } else {
                String::new()
            }),
            "// __VAEL_OS_FACADES_SERVICE_REGISTRY_ENTRY__" => Some(if has("vael-os-facades") {
                registry(&["vael:os/service"], "")
            } else {
                String::new()
            }),
            "// __VAEL_WIN32_REGISTRY_ENTRIES__" => Some(if has("vael-win32") {
                registry(
                    &[
                        "vael:win32/accounts",
                        "vael:win32/cred",
                        "vael:win32/env",
                        "vael:win32/pe",
                        "vael:win32/registry",
                        "vael:win32/scheduler",
                        "vael:win32/service",
                        "vael:win32/shortcut",
                    ],
                    "\n             ",
                )
            } else if has("vael-win32-pe") {
                registry(&["vael:win32/pe"], "")
            } else {
                String::new()
            }),
            "// __VAEL_REDIS_REGISTRY_ENTRY__" => Some(if has("vael-redis") {
                registry(&["vael:redis"], "")
            } else {
                String::new()
            }),
            "// __VAEL_NATS_REGISTRY_ENTRY__" => Some(if has("vael-nats") {
                registry(&["vael:nats"], "")
            } else {
                String::new()
            }),
            "// __VAEL_AMQP_REGISTRY_ENTRY__" => Some(if has("vael-amqp") {
                registry(&["vael:amqp"], "")
            } else {
                String::new()
            }),
            "// __VAEL_ERROR_REGISTRY_ENTRY__" => Some(if has("vael-error") {
                registry(&["vael:error"], "")
            } else {
                String::new()
            }),
            "// __VAEL_RESULTS_REGISTRY_ENTRY__" => Some(if has("vael-results") {
                registry(&["vael:results"], "")
            } else {
                String::new()
            }),
            "// __VAEL_CONCURRENCY_REGISTRY_ENTRY__" => Some(if has("vael-concurrency") {
                registry(&["vael:concurrency"], "")
            } else {
                String::new()
            }),
            "// __VAEL_LOG_REGISTRY_ENTRY__" => Some(if has("vael-log") {
                if !wasm {
                    registry(
                        &["vael:log", "vael:log/file", "vael:log/json"],
                        "\n        ",
                    )
                } else {
                    registry(&["vael:log", "vael:log/json"], "\n        ")
                }
            } else {
                String::new()
            }),
            "// __VAEL_TRACE_REGISTRY_ENTRY__" => Some(if has("vael-trace") {
                registry(&["vael:trace"], "")
            } else {
                String::new()
            }),
            "// __VAEL_METRICS_REGISTRY_ENTRY__" => Some(if has("vael-metrics") {
                registry(&["vael:metrics"], "")
            } else {
                String::new()
            }),
            "// __VAEL_OTEL_REGISTRY_ENTRY__" => Some(if has("vael-otel") && !wasm {
                registry(&["vael:otel"], "")
            } else {
                String::new()
            }),
            "// __VAEL_RESILIENCE_REGISTRY_ENTRIES__" => Some(if has("vael-resilience") {
                registry(&["vael:resilience", "vael:resilience/http"], "\n        ")
            } else {
                String::new()
            }),
            _ => None,
        };
        Ok(value)
    };
    let src = std::fs::read_to_string(manifest_dir.join("src/builtins/vael.js"))
        .map_err(|err| format!("read src/builtins/vael.js: {err}"))?;
    let stdio_factory = {
        let base = manifest_dir.join("../vaeljs-builtins/src");
        let stdio = std::fs::read_to_string(base.join("stdio.js"))
            .map_err(|err| format!("read stdio.js: {err}"))?;
        format!("(\n{stdio}\n)")
    };
    // Identical single-pass substitution to `builtins::build_vael_shim`.
    let mut shim = String::with_capacity(src.len() + 4096);
    let mut cursor = 0;
    let mut search_from = 0;
    let bytes = src.as_bytes();
    while let Some(rel) = src[search_from..].find("__VAEL_") {
        let marker_pos = search_from + rel;
        let Some(end_rel) = src[marker_pos + 7..].find("__") else {
            break;
        };
        let token_end = marker_pos + 7 + end_rel + 2;
        let token_start = if marker_pos >= 3 && &bytes[marker_pos - 3..marker_pos] == b"// " {
            marker_pos - 3
        } else {
            marker_pos
        };
        let token = &src[token_start..token_end];
        let replacement = match token {
            "__VAEL_STDIO_FACTORY__" => Some(stdio_factory.clone()),
            "__VAEL_STDIO_MAX_BYTES__" => Some("8388608".to_owned()),
            _ => token_value(token)?,
        };
        if let Some(replacement) = replacement {
            shim.push_str(&src[cursor..token_start]);
            shim.push_str(&replacement);
            cursor = token_end;
            search_from = token_end;
        } else {
            return Err(format!(
                "canonical vael shim: unhandled token `{token}` (snapshot generation skipped)"
            ));
        }
    }
    shim.push_str(&src[cursor..]);
    Ok(shim)
}
#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> Vec<ExtOps> {
        vec![
            (
                "ext_a".to_owned(),
                vec!["op_one".to_owned(), "op_two".to_owned()],
            ),
            ("ext_b".to_owned(), vec!["op_three".to_owned()]),
        ]
    }

    #[test]
    fn swapping_two_ops_is_rejected() {
        let mut mutated = sample();
        mutated[0].1.swap(0, 1);
        assert!(verify_ordered(&sample(), &mutated).is_err());
        assert!(ordered_self_check(&sample()).is_ok());
    }

    #[test]
    fn swapping_two_extensions_is_rejected() {
        let mut mutated = sample();
        mutated.swap(0, 1);
        assert!(verify_ordered(&sample(), &mutated).is_err());
    }

    #[test]
    fn canonical_vael_shim_matches_runtime_shim() {
        // The snapshot bakes the shim built by `canonical_vael_shim`
        // (W3-1); it must stay byte-identical to the runtime
        // `builtins::vael_shim()` for this build's feature set/target,
        // or the runtime would execute a stale registry.
        let feature_names = [
            "vael-archive",
            "vael-keepass",
            "vael-ansi",
            "vael-fmt",
            "vael-slices",
            "vael-db",
            "vael-env",
            "vael-dotenv",
            "vael-config",
            "vael-exec",
            "vael-fetch",
            "vael-s3",
            "vael-html",
            "vael-http",
            "vael-template",
            "vael-unix",
            "vael-linux",
            "vael-darwin",
            "vael-darwin-plist",
            "vael-freebsd",
            "vael-os-facades",
            "vael-win32",
            "vael-win32-pe",
            "vael-redis",
            "vael-nats",
            "vael-amqp",
            "vael-error",
            "vael-results",
            "vael-concurrency",
            "vael-log",
            "vael-trace",
            "vael-metrics",
            "vael-otel",
            "vael-resilience",
            "vael-chars",
            "vael-strings",
        ];
        let mut features = HashSet::new();
        for name in feature_names {
            let enabled = match name {
                "vael-archive" => cfg!(feature = "vael-archive"),
                "vael-keepass" => cfg!(feature = "vael-keepass"),
                "vael-ansi" => cfg!(feature = "vael-ansi"),
                "vael-fmt" => cfg!(feature = "vael-fmt"),
                "vael-slices" => cfg!(feature = "vael-slices"),
                "vael-db" => cfg!(feature = "vael-db"),
                "vael-env" => cfg!(feature = "vael-env"),
                "vael-dotenv" => cfg!(feature = "vael-dotenv"),
                "vael-config" => cfg!(feature = "vael-config"),
                "vael-exec" => cfg!(feature = "vael-exec"),
                "vael-fetch" => cfg!(feature = "vael-fetch"),
                "vael-s3" => cfg!(feature = "vael-s3"),
                "vael-html" => cfg!(feature = "vael-html"),
                "vael-http" => cfg!(feature = "vael-http"),
                "vael-template" => cfg!(feature = "vael-template"),
                "vael-unix" => cfg!(feature = "vael-unix"),
                "vael-linux" => cfg!(feature = "vael-linux"),
                "vael-darwin" => cfg!(feature = "vael-darwin"),
                "vael-darwin-plist" => cfg!(feature = "vael-darwin-plist"),
                "vael-freebsd" => cfg!(feature = "vael-freebsd"),
                "vael-os-facades" => cfg!(feature = "vael-os-facades"),
                "vael-win32" => cfg!(feature = "vael-win32"),
                "vael-win32-pe" => cfg!(feature = "vael-win32-pe"),
                "vael-redis" => cfg!(feature = "vael-redis"),
                "vael-nats" => cfg!(feature = "vael-nats"),
                "vael-amqp" => cfg!(feature = "vael-amqp"),
                "vael-error" => cfg!(feature = "vael-error"),
                "vael-results" => cfg!(feature = "vael-results"),
                "vael-concurrency" => cfg!(feature = "vael-concurrency"),
                "vael-log" => cfg!(feature = "vael-log"),
                "vael-trace" => cfg!(feature = "vael-trace"),
                "vael-metrics" => cfg!(feature = "vael-metrics"),
                "vael-otel" => cfg!(feature = "vael-otel"),
                "vael-resilience" => cfg!(feature = "vael-resilience"),
                "vael-chars" => cfg!(feature = "vael-chars"),
                "vael-strings" => cfg!(feature = "vael-strings"),
                _ => false,
            };
            if enabled {
                features.insert(name.to_owned());
            }
        }
        let target = TargetCfg {
            arch: std::env::consts::ARCH.to_owned(),
            os: std::env::consts::OS.to_owned(),
            vendor: String::new(),
            env: String::new(),
            endian: if cfg!(target_endian = "little") {
                "little".to_owned()
            } else {
                "big".to_owned()
            },
            pointer_width: String::new(),
            abi: String::new(),
            family: if cfg!(windows) {
                "windows".to_owned()
            } else {
                "unix".to_owned()
            },
        };
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let canonical =
            canonical_vael_shim(&manifest_dir, &features, &target).expect("canonical shim");
        assert_eq!(
            canonical,
            crate::builtins::vael_shim(),
            "canonical_vael_shim drifted from builtins::vael_shim(); update snapshot_verify.rs"
        );
    }

    fn test_target() -> TargetCfg {
        TargetCfg {
            arch: "x86_64".to_owned(),
            os: "linux".to_owned(),
            vendor: "unknown".to_owned(),
            env: "gnu".to_owned(),
            endian: "little".to_owned(),
            pointer_width: "64".to_owned(),
            abi: "gnu".to_owned(),
            family: "unix".to_owned(),
        }
    }

    #[test]
    fn parse_extensions_preserves_op_order_and_strips_paths() {
        let text = "deno_core::extension!(demo, ops = [op_b, nested::op_a]);";
        let features = HashSet::new();
        let target = test_target();
        let parsed = parse_extensions(text, &features, &target);
        assert_eq!(
            parsed,
            Ok(vec![(
                "demo".to_owned(),
                vec!["op_b".to_owned(), "op_a".to_owned()]
            )])
        );
    }

    #[test]
    fn unknown_cfg_predicates_fail_closed() {
        let features = HashSet::from(["vael-ansi".to_owned()]);
        let target = test_target();
        // Known predicates still evaluate normally.
        assert_eq!(
            eval_cfg("feature = \"vael-ansi\"", &features, &target),
            Ok(true)
        );
        assert_eq!(
            eval_cfg("feature = \"vael-exec\"", &features, &target),
            Ok(false)
        );
        assert_eq!(eval_cfg("unix", &features, &target), Ok(true));
        assert_eq!(eval_cfg("not(unix)", &features, &target), Ok(false));
        assert_eq!(
            eval_cfg(
                "all(feature = \"vael-ansi\", not(target_arch = \"wasm32\"))",
                &features,
                &target
            ),
            Ok(true)
        );
        // Unknown bare and key=value predicates are errors, never `false`.
        for expr in [
            "mystery",
            "mystery = \"x\"",
            "target_feature = \"sse\"",
            // Inside combinators the error must propagate, not be
            // negated (not(unknown) would otherwise become `true`) or
            // short-circuited away by a known sibling outcome.
            "not(mystery)",
            "not(mystery = \"x\")",
            "all(feature = \"vael-ansi\", mystery)",
            "all(feature = \"vael-exec\", mystery)",
            "any(feature = \"vael-ansi\", mystery)",
            "any(feature = \"vael-exec\", not(mystery = \"x\"))",
            "not(all(feature = \"vael-ansi\", mystery))",
            "some_combinator(unix)",
        ] {
            assert!(
                eval_cfg(expr, &features, &target).is_err(),
                "expected Err for unknown cfg predicate in `{expr}`"
            );
        }
    }

    #[test]
    fn unknown_cfg_predicates_fail_closed_in_parse_extensions() {
        let features = HashSet::new();
        let target = test_target();
        // Unknown gate on the whole invocation.
        let gated = "#[cfg(not(mystery))]\ndeno_core::extension!(demo, ops = [op_a]);";
        assert!(parse_extensions(gated, &features, &target).is_err());
        // Unknown gate on a single op.
        let op_gated = "deno_core::extension!(demo, ops = [# [cfg(mystery = \"x\")] op_a, op_b]);"
            .replace("# [", "#[");
        assert!(parse_extensions(&op_gated, &features, &target).is_err());
    }

    #[test]
    fn parse_runtime_extension_order_recognizes_canonical_forms() {
        let text = concat!(
            "let mut extensions = vec![crate::a::vaeljs_a::init(), vaeljs_b::init()];\n",
            "#[cfg(feature = \"vael-exec\")]\n",
            "extensions.push(crate::exec::vaeljs_exec::init());\n",
            "extensions.push(vaeljs_host_plugin::init({ }));\n",
            "extensions.push(io_override_extension());\n",
            "extensions.push(crate::cron::test_support_extension());\n",
        );
        let features = HashSet::from(["vael-exec".to_owned()]);
        let target = test_target();
        assert_eq!(
            parse_runtime_extension_order(text, &features, &target),
            Ok(vec![
                "vaeljs_a".to_owned(),
                "vaeljs_b".to_owned(),
                "vaeljs_exec".to_owned(),
                "vaeljs_host_plugin".to_owned(),
                "vaeljs_host_io".to_owned(),
            ])
        );
    }

    #[test]
    fn unrecognized_runtime_registration_forms_fail_closed() {
        let target = test_target();
        let io = "extensions.push(io_override_extension());\n";
        let gated_napi = concat!(
            "let mut extensions = vec![vaeljs_a::init()];\n",
            "#[cfg(feature = \"native-addons\")]\n",
            "extensions.push(vaeljs_napi::extension_with_authorizer(arg));\n",
        );
        // The cfg-off napi push registers nothing in a canonical
        // profile, so it is skipped rather than failing closed.
        assert_eq!(
            parse_runtime_extension_order(&format!("{gated_napi}{io}"), &HashSet::new(), &target),
            Ok(vec!["vaeljs_a".to_owned(), "vaeljs_host_io".to_owned()])
        );
        // The same push, active, is an unrecognized registration form.
        let napi_on = HashSet::from(["native-addons".to_owned()]);
        assert!(
            parse_runtime_extension_order(&format!("{gated_napi}{io}"), &napi_on, &target).is_err()
        );

        let cases: [&str; 8] = [
            // Active push whose argument is not a plain `path::init()`.
            "extensions.push(some_extension());\n",
            "extensions.push(vaeljs_napi::extension_with_authorizer(arg));\n",
            "extensions.push(Box::new(vaeljs_b::init()));\n",
            // Bare `::init()` outside the vec / a push.
            "vaeljs_b::init();\n",
            // Other ways of mutating the extensions vec.
            "extensions.extend([vaeljs_b::init()]);\n",
            "extensions.insert(0, vaeljs_b::init());\n",
            // `io_override_extension()` not via `extensions.push(...)`.
            "io_override_extension();\n",
            // Unknown cfg gate on an otherwise recognized push.
            "#[cfg(not(mystery))]\nextensions.push(vaeljs_b::init());\n",
        ];
        for case in cases {
            let text = format!("let mut extensions = vec![vaeljs_a::init()];\n{case}{io}");
            assert!(
                parse_runtime_extension_order(&text, &HashSet::new(), &target).is_err(),
                "expected Err for unrecognized registration form: {case}"
            );
        }

        // Unrecognized vec entries fail closed too.
        for text in [
            "let mut extensions = vec![vaeljs_a::init(), vaeljs_b::make()];\n".to_owned(),
            "let mut extensions = vec![#[cfg(mystery)] vaeljs_b::init(), vaeljs_a::init()];\n"
                .to_owned(),
            format!("let mut extensions = vec![vaeljs_a::init()];\n{io}").replace(
                "vec![vaeljs_a::init()]",
                "vec![vaeljs_a::init(), make_extension()]",
            ),
        ] {
            let text = if text.contains("io_override") {
                text
            } else {
                format!("{text}{io}")
            };
            assert!(
                parse_runtime_extension_order(&text, &HashSet::new(), &target).is_err(),
                "expected Err for unrecognized vec entry in: {text}"
            );
        }

        // A missing io-override terminator fails closed.
        let no_io = "let mut extensions = vec![vaeljs_a::init()];\n\
                     extensions.push(vaeljs_b::init());\n";
        assert!(parse_runtime_extension_order(no_io, &HashSet::new(), &target).is_err());
    }

    #[test]
    fn non_push_extensions_method_calls_fail_closed() {
        let target = test_target();
        let io = "extensions.push(io_override_extension());\n";
        for case in [
            "extensions.remove(0);\n",
            "extensions.swap(0, 1);\n",
            "extensions.pop();\n",
            "extensions.retain(|_| true);\n",
            "extensions.push_back(vaeljs_b::init());\n",
        ] {
            let text = format!("let mut extensions = vec![vaeljs_a::init()];\n{case}{io}");
            assert!(
                parse_runtime_extension_order(&text, &HashSet::new(), &target).is_err(),
                "expected Err for non-push extensions method: {case}"
            );
        }
    }

    #[test]
    fn spaced_extensions_method_calls_fail_closed() {
        let target = test_target();
        let io = "extensions.push(io_override_extension());\n";
        // Whitespace/comments around the `.` must not hide a non-push
        // method call on `extensions` from the fail-closed scan.
        for case in [
            "extensions .remove(0);\n",
            "extensions /* c */ .pop();\n",
            "extensions\n  .remove(0);\n",
            "extensions. /* c */ pop();\n",
            "extensions // c\n  .remove(0);\n",
        ] {
            let text = format!("let mut extensions = vec![vaeljs_a::init()];\n{case}{io}");
            assert!(
                parse_runtime_extension_order(&text, &HashSet::new(), &target).is_err(),
                "expected Err for spaced non-push extensions method: {case}"
            );
        }
        // A spaced `push` is still the recognized registration form.
        let spaced_push = concat!(
            "let mut extensions = vec![vaeljs_a::init()];\n",
            "extensions /* c */ .push(vaeljs_b::init());\n",
            "extensions.push(io_override_extension());\n",
        );
        assert_eq!(
            parse_runtime_extension_order(spaced_push, &HashSet::new(), &target),
            Ok(vec![
                "vaeljs_a".to_owned(),
                "vaeljs_b".to_owned(),
                "vaeljs_host_io".to_owned()
            ])
        );
    }

    #[test]
    fn cfg_block_around_extension_push_fails_closed() {
        let target = test_target();
        let io = "extensions.push(io_override_extension());\n";
        let blocked = concat!(
            "let mut extensions = vec![vaeljs_a::init()];\n",
            "#[cfg(not(mystery))] { extensions.push(vaeljs_b::init()); }\n",
        );
        assert!(
            parse_runtime_extension_order(&format!("{blocked}{io}"), &HashSet::new(), &target)
                .is_err()
        );
        // A cfg block is rejected even when its predicate is known and
        // on: the gate is invisible at the `extensions.push` itself.
        let blocked_known = concat!(
            "let mut extensions = vec![vaeljs_a::init()];\n",
            "#[cfg(feature = \"vael-exec\")]\n",
            "{ extensions.push(vaeljs_b::init()); }\n",
        );
        let features = HashSet::from(["vael-exec".to_owned()]);
        assert!(
            parse_runtime_extension_order(&format!("{blocked_known}{io}"), &features, &target)
                .is_err()
        );
        // A plain `if` block under a cfg attribute is the canonical
        // runtime shape and remains accepted.
        let if_block = concat!(
            "let mut extensions = vec![vaeljs_a::init()];\n",
            "#[cfg(feature = \"vael-exec\")]\n",
            "if node_compat { extensions.push(vaeljs_b::init()); }\n",
        );
        assert_eq!(
            parse_runtime_extension_order(&format!("{if_block}{io}"), &features, &target),
            Ok(vec![
                "vaeljs_a".to_owned(),
                "vaeljs_b".to_owned(),
                "vaeljs_host_io".to_owned()
            ])
        );
    }

    #[test]
    fn io_override_terminator_must_be_exact() {
        let target = test_target();
        for case in [
            "extensions.push(io_override_extension().clone());\n",
            "extensions.push(io_override_extension().foo());\n",
        ] {
            let text = format!("let mut extensions = vec![vaeljs_a::init()];\n{case}");
            assert!(
                parse_runtime_extension_order(&text, &HashSet::new(), &target).is_err(),
                "expected Err for non-exact io_override terminator: {case}"
            );
        }
    }
}
