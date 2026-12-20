//! Bounded `--env-file` loading for the `vjs` / `vjs-lite` CLIs.
//!
//! Files are read through [`crate::dotenv`] (the `neotales-dotenv` parser)
//! under a 1 MiB cap with regular-file and symlink checks, then resolved
//! against the precedence documented on [`load_env_files`]: the existing
//! process environment is never overwritten, later files override earlier
//! files, and inline `KEY=VALUE` assignments (filtered by the caller via
//! `inline_keys`) win over both. This module performs no process-env
//! mutation itself; callers apply the returned pairs through their own
//! validated process-env boundary.
//!
//! Privileged control keys are rejected loudly (never silently stripped or
//! applied) when they appear in any `--env-file` / `--env-file-if-exists`
//! file, compared case-insensitively: `VAELJS_ALLOW_*`, `VAELJS_DENY_*`,
//! `VAELJS_PERMISSIONS`, `VAELJS_POLICY`, `VAELJS_ALLOW_REMOTE`,
//! `VAELJS_NODE_GLOBALS`, `HOME`, and `USERPROFILE`. A dotenv file is data,
//! not a permission grant, so it must not be able to widen permissions or
//! redirect the home directory. CA-trust keys remain allowed by design:
//! `VAEL_EXTRA_CA_CERTS`, `NODE_EXTRA_CA_CERTS`, and `SSL_CERT_FILE` may be
//! set from an env file (they only *add* trust anchors and are strictly
//! validated by `tls_roots`), as may any other non-privileged key.
//!
//! A `--env-file` path with a single trailing `?` (for example
//! `./.env.secret?`) is optional, exactly like `--env-file-if-exists`:
//! a missing file is skipped, while an existing file that is unreadable,
//! malformed, a directory, or contains a privileged key still fails.
//! The marker is interpreted only for `--env-file`; on
//! `--env-file-if-exists` a trailing `?` is part of the literal path.

use std::collections::{HashMap, HashSet};
use std::io::Read as _;
use std::path::{Path, PathBuf};

/// Maximum bytes accepted from one `--env-file`.
pub const MAX_ENV_FILE_BYTES: u64 = 1024 * 1024;

/// One `--env-file` / `--env-file-if-exists` occurrence, in CLI order.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct EnvFileSpec {
    /// Path as given on the command line (relative paths resolve against
    /// the process working directory).
    pub path: PathBuf,
    /// `true` for `--env-file` (a missing file is a startup error),
    /// `false` for `--env-file-if-exists` or a `--env-file` path with a
    /// trailing `?` marker (a missing file is skipped; permission, size,
    /// UTF-8, and parse errors still fail).
    pub required: bool,
}

/// Builds an [`EnvFileSpec`] from a `--env-file` / `--env-file-if-exists`
/// argument value.
///
/// For `--env-file`, a single trailing `?` marks the file optional: it is
/// stripped to give the real path and `required` becomes `false` (the same
/// semantics as `--env-file-if-exists`). A bare `"?"` leaves an empty path
/// and is rejected like an empty value. For `--env-file-if-exists`, a
/// trailing `?` is kept literally in the path.
pub fn env_file_spec_from_arg(
    flag: &str,
    raw_path: &std::ffi::OsStr,
) -> Result<EnvFileSpec, String> {
    if flag == "--env-file" {
        if let Some(text) = raw_path.to_str() {
            if let Some(stripped) = text.strip_suffix('?') {
                if stripped.is_empty() {
                    return Err("`--env-file` requires a non-empty path".to_string());
                }
                return Ok(EnvFileSpec {
                    path: PathBuf::from(stripped),
                    required: false,
                });
            }
        } else {
            #[cfg(unix)]
            {
                use std::os::unix::ffi::{OsStrExt, OsStringExt};
                let bytes = raw_path.as_bytes();
                if bytes.last() == Some(&b'?') {
                    if bytes.len() == 1 {
                        return Err("`--env-file` requires a non-empty path".to_string());
                    }
                    return Ok(EnvFileSpec {
                        path: PathBuf::from(std::ffi::OsString::from_vec(
                            bytes[..bytes.len() - 1].to_vec(),
                        )),
                        required: false,
                    });
                }
            }
            #[cfg(windows)]
            {
                use std::os::windows::ffi::{OsStrExt, OsStringExt};
                let wide: Vec<u16> = raw_path.encode_wide().collect();
                if wide.last() == Some(&(b'?' as u16)) {
                    if wide.len() == 1 {
                        return Err("`--env-file` requires a non-empty path".to_string());
                    }
                    return Ok(EnvFileSpec {
                        path: PathBuf::from(std::ffi::OsString::from_wide(&wide[..wide.len() - 1])),
                        required: false,
                    });
                }
            }
        }
    }
    if raw_path.is_empty() {
        return Err(format!("`{flag}` requires a non-empty path"));
    }
    Ok(EnvFileSpec {
        path: PathBuf::from(raw_path),
        required: flag == "--env-file",
    })
}

/// Loads every file in `specs` and returns the `(key, value)` pairs to set,
/// in first-seen key order with last-value-wins across files.
///
/// Precedence (matching Node.js/Bun `--env-file`): a key already present in
/// `process_env_keys` (the environment snapshot taken before any CLI
/// mutation) is never set from a file, and a key in `inline_keys` (inline
/// `KEY=VALUE` assignments) is likewise left to the inline assignment.
/// Among files, a later file's value replaces an earlier file's value for
/// the same key.
///
/// Errors name the file and, for parse errors, the 1-based line, but never
/// echo file contents or values. A privileged control key (see the module
/// docs) anywhere in any file is an error naming the disallowed key, even
/// if the key would otherwise have lost to the process environment.
pub fn load_env_files(
    specs: &[EnvFileSpec],
    process_env_keys: &HashSet<String>,
    inline_keys: &HashSet<String>,
) -> Result<Vec<(String, String)>, String> {
    // On Windows environment-variable names are case-insensitive, so a key
    // that differs only in case from an existing process/inline key must
    // still lose; normalize both sides on that platform only.
    let process_keys: HashSet<String> = process_env_keys
        .iter()
        .map(|key| normalize_env_key(key))
        .collect();
    let inline_norm: HashSet<String> = inline_keys
        .iter()
        .map(|key| normalize_env_key(key))
        .collect();
    let mut order: Vec<String> = Vec::new();
    let mut values: HashMap<String, (String, String)> = HashMap::new();
    for spec in specs {
        let Some(content) = read_env_file(spec)? else {
            continue;
        };
        let document = crate::dotenv::DotenvDocument::parse(&content);
        if let Some(invalid) = document.first_invalid() {
            return Err(format!(
                "invalid dotenv file `{}`: parse error at line {}",
                spec.path.display(),
                invalid.span.line
            ));
        }
        for (key, value) in document.to_pairs() {
            if is_disallowed_env_file_key(&key) {
                return Err(format!(
                    "env file `{}`: key `{key}` is not allowed in --env-file (privileged permission and host-trust control keys must be set in the process environment or inline, not from a dotenv file)",
                    spec.path.display()
                ));
            }
            let normalized = normalize_env_key(&key);
            if process_keys.contains(&normalized) || inline_norm.contains(&normalized) {
                continue;
            }
            record_env_value(&mut order, &mut values, key, value, &normalize_env_key);
        }
    }
    Ok(order
        .into_iter()
        .filter_map(|normalized| values.get(&normalized).cloned())
        .collect())
}

/// Normalizes an environment-variable key for comparison and accumulation:
/// ASCII-uppercase on Windows, where names are case-insensitive, and the
/// key unchanged elsewhere, where names are case-sensitive.
fn normalize_env_key(key: &str) -> String {
    #[cfg(windows)]
    {
        key.to_ascii_uppercase()
    }
    #[cfg(not(windows))]
    {
        key.to_owned()
    }
}

/// Accumulates one env-file value into `values`, keyed by its normalized
/// form, storing the latest `(original_key, value)`: on Windows successive
/// files setting `FOO=1`, `foo=2`, then `FOO=3` collapse onto a single entry
/// in first-seen order holding the last file's key spelling and value.
/// `order` holds normalized keys in first-seen order.
fn record_env_value(
    order: &mut Vec<String>,
    values: &mut HashMap<String, (String, String)>,
    key: String,
    value: String,
    normalize: &dyn Fn(&str) -> String,
) {
    let normalized = normalize(&key);
    if !values.contains_key(&normalized) {
        order.push(normalized.clone());
    }
    values.insert(normalized, (key, value));
}

/// Whether `key` (compared case-insensitively) is a privileged permission
/// or host-trust control key that an env file may never set. CA-trust keys
/// (`VAEL_EXTRA_CA_CERTS`, `NODE_EXTRA_CA_CERTS`, `SSL_CERT_FILE`, and
/// `SSL_CERT_DIR`) are intentionally not listed: they remain allowed.
fn is_disallowed_env_file_key(key: &str) -> bool {
    let upper = key.to_ascii_uppercase();
    upper.starts_with("VAELJS_ALLOW_")
        || upper.starts_with("VAELJS_DENY_")
        || matches!(
            upper.as_str(),
            "VAELJS_PERMISSIONS"
                | "VAELJS_POLICY"
                | "VAELJS_ALLOW_REMOTE"
                | "VAELJS_NODE_GLOBALS"
                | "HOME"
                | "USERPROFILE"
        )
}

/// Reads one env file under the byte cap, or returns `Ok(None)` for a
/// missing optional (`--env-file-if-exists`) file. The file is opened once
/// with `O_NOFOLLOW | O_NONBLOCK` on Unix (reparse-point rejection on
/// Windows) and the opened handle must be a regular file, so a symlink,
/// FIFO, or device swapped in after any path check cannot be read.
fn read_env_file(spec: &EnvFileSpec) -> Result<Option<String>, String> {
    let path: &Path = &spec.path;
    let (file, metadata) = match crate::bounded_file::open_regular_file(path, true) {
        Ok(opened) => opened,
        Err(crate::bounded_file::BoundedOpenError::NotFound(_)) => {
            if spec.required {
                return Err(format!("`--env-file` file not found: `{}`", path.display()));
            }
            return Ok(None);
        }
        Err(crate::bounded_file::BoundedOpenError::Symlink) => {
            return Err(format!("env file `{}` is a symbolic link", path.display()));
        }
        Err(crate::bounded_file::BoundedOpenError::NotFile) => {
            return Err(format!("env file `{}` is not a file", path.display()));
        }
        Err(crate::bounded_file::BoundedOpenError::Io(error)) => {
            return Err(format!(
                "cannot read env file `{}`: {error}",
                path.display()
            ));
        }
    };
    if metadata.len() > MAX_ENV_FILE_BYTES {
        return Err(format!(
            "env file `{}` exceeds the {MAX_ENV_FILE_BYTES}-byte limit",
            path.display()
        ));
    }
    let mut bytes = Vec::new();
    file.take(MAX_ENV_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|error| format!("cannot read env file `{}`: {error}", path.display()))?;
    if bytes.len() as u64 > MAX_ENV_FILE_BYTES {
        return Err(format!(
            "env file `{}` exceeds the {MAX_ENV_FILE_BYTES}-byte limit",
            path.display()
        ));
    }
    let text = String::from_utf8(bytes)
        .map_err(|_| format!("env file `{}` is not valid UTF-8", path.display()))?;
    Ok(Some(text))
}

#[cfg(test)]
mod tests {
    use super::{EnvFileSpec, env_file_spec_from_arg, load_env_files, record_env_value};
    use std::collections::{HashMap, HashSet};
    use std::path::PathBuf;

    fn spec(path: PathBuf, required: bool) -> EnvFileSpec {
        EnvFileSpec { path, required }
    }

    fn write(dir: &std::path::Path, name: &str, content: &str) -> PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, content).expect("write env fixture");
        path
    }

    #[test]
    fn spec_from_arg_trailing_question_mark_makes_env_file_optional() {
        use std::ffi::OsStr;
        let optional = env_file_spec_from_arg("--env-file", OsStr::new("./.env.secret?"))
            .expect("optional spec");
        assert_eq!(optional.path, PathBuf::from("./.env.secret"));
        assert!(!optional.required);
        // Only a single trailing `?` is stripped.
        let double = env_file_spec_from_arg("--env-file", OsStr::new("a.env??")).expect("spec");
        assert_eq!(double.path, PathBuf::from("a.env?"));
        assert!(!double.required);
        // Without the marker, `--env-file` stays required.
        let required = env_file_spec_from_arg("--env-file", OsStr::new("a.env")).expect("spec");
        assert_eq!(required.path, PathBuf::from("a.env"));
        assert!(required.required);
        // `--env-file-if-exists` keeps a trailing `?` literally.
        let literal =
            env_file_spec_from_arg("--env-file-if-exists", OsStr::new("a.env?")).expect("spec");
        assert_eq!(literal.path, PathBuf::from("a.env?"));
        assert!(!literal.required);
        // Degenerate and empty values are usage errors.
        for flag in ["--env-file", "--env-file-if-exists"] {
            let error = env_file_spec_from_arg(flag, OsStr::new("")).unwrap_err();
            assert!(error.contains("requires a non-empty path"), "{error}");
        }
        let error = env_file_spec_from_arg("--env-file", OsStr::new("?")).unwrap_err();
        assert!(error.contains("requires a non-empty path"), "{error}");
    }

    #[test]
    fn missing_required_fails_and_missing_optional_skips() {
        let dir = tempfile::tempdir().expect("tempdir");
        let missing = dir.path().join("absent.env");
        let error = load_env_files(
            &[spec(missing.clone(), true)],
            &HashSet::new(),
            &HashSet::new(),
        )
        .unwrap_err();
        assert!(error.contains("not found"), "{error}");
        let pairs = load_env_files(&[spec(missing, false)], &HashSet::new(), &HashSet::new())
            .expect("optional missing is skipped");
        assert!(pairs.is_empty());
    }

    #[test]
    fn precedence_process_then_files_then_inline() {
        let dir = tempfile::tempdir().expect("tempdir");
        let first = write(dir.path(), "one.env", "A=one\nB=one\nC=one\n");
        let second = write(dir.path(), "two.env", "B=two\nC=two\nD=two\n");
        let process: HashSet<String> = ["A".to_owned()].into_iter().collect();
        let inline: HashSet<String> = ["C".to_owned()].into_iter().collect();
        let pairs = load_env_files(&[spec(first, true), spec(second, true)], &process, &inline)
            .expect("load");
        // A stays with the process env, C with the inline assignment;
        // B takes the later file's value; D only exists in file two.
        assert_eq!(
            pairs,
            vec![
                ("B".to_owned(), "two".to_owned()),
                ("D".to_owned(), "two".to_owned()),
            ]
        );
    }

    #[test]
    fn accumulation_by_normalized_key_later_value_wins() {
        // Force Windows-style case-insensitive normalization on every
        // platform: FOO=1, foo=2, FOO=3 must collapse onto one entry whose
        // value is the last file's ("3").
        let upper = |key: &str| key.to_ascii_uppercase();
        let mut order: Vec<String> = Vec::new();
        let mut values: HashMap<String, (String, String)> = HashMap::new();
        for (key, value) in [("FOO", "1"), ("foo", "2"), ("FOO", "3")] {
            record_env_value(
                &mut order,
                &mut values,
                key.to_owned(),
                value.to_owned(),
                &upper,
            );
        }
        assert_eq!(order, vec!["FOO".to_owned()]);
        let pairs: Vec<(String, String)> = order
            .into_iter()
            .filter_map(|normalized| values.get(&normalized).cloned())
            .collect();
        assert_eq!(pairs, vec![("FOO".to_owned(), "3".to_owned())]);
    }

    #[cfg(windows)]
    #[test]
    fn case_insensitive_keys_collapse_across_files_on_windows() {
        let dir = tempfile::tempdir().expect("tempdir");
        let first = write(dir.path(), "one.env", "FOO=1\n");
        let second = write(dir.path(), "two.env", "foo=2\n");
        let third = write(dir.path(), "three.env", "FOO=3\n");
        let pairs = load_env_files(
            &[spec(first, true), spec(second, true), spec(third, true)],
            &HashSet::new(),
            &HashSet::new(),
        )
        .expect("load");
        assert_eq!(pairs, vec![("FOO".to_owned(), "3".to_owned())]);
    }

    #[test]
    fn parse_error_fails_even_for_optional_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        // An unterminated quoted value is a parser-invalid node.
        let bad = write(dir.path(), "bad.env", "A=\"unterminated\n");
        let error =
            load_env_files(&[spec(bad, false)], &HashSet::new(), &HashSet::new()).unwrap_err();
        assert!(error.contains("parse error"), "{error}");
        assert!(!error.contains("unterminated"), "{error}");
    }

    #[test]
    fn privileged_keys_are_rejected_even_when_process_env_has_them() {
        let dir = tempfile::tempdir().expect("tempdir");
        for (index, line) in [
            "VAELJS_ALLOW_ALL=1\n",
            "vaeljs_allow_fs=read\n",
            "VAELJS_DENY_ALL=1\n",
            "VAELJS_PERMISSIONS=all\n",
            "VAELJS_POLICY=/evil.mjs\n",
            "VAELJS_ALLOW_REMOTE=1\n",
            "VAELJS_NODE_GLOBALS=1\n",
            "HOME=/evil\n",
            "home=/evil\n",
            "USERPROFILE=C:\\evil\n",
        ]
        .iter()
        .enumerate()
        {
            let path = write(
                dir.path(),
                &format!("priv-{index}.env"),
                &format!("OK=1\n{line}"),
            );
            let key = line.split('=').next().expect("key");
            // HOME is always in the process env in practice; rejection must
            // not depend on precedence filtering.
            let process: HashSet<String> = ["HOME".to_owned(), "USERPROFILE".to_owned()]
                .into_iter()
                .collect();
            let error = load_env_files(&[spec(path, true)], &process, &HashSet::new()).unwrap_err();
            assert!(error.contains(key), "{key}: {error}");
            assert!(error.contains("not allowed in --env-file"), "{error}");
            assert!(!error.contains("/evil"), "{error}");
        }
    }

    #[test]
    fn ca_trust_keys_remain_allowed_in_env_file() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = write(
            dir.path(),
            "ca.env",
            "VAEL_EXTRA_CA_CERTS=/tmp/ca.pem\nNODE_EXTRA_CA_CERTS=/tmp/node.pem\nSSL_CERT_FILE=/tmp/ssl.pem\n",
        );
        let pairs = load_env_files(&[spec(path, true)], &HashSet::new(), &HashSet::new())
            .expect("CA keys allowed");
        assert_eq!(
            pairs,
            vec![
                ("VAEL_EXTRA_CA_CERTS".to_owned(), "/tmp/ca.pem".to_owned()),
                ("NODE_EXTRA_CA_CERTS".to_owned(), "/tmp/node.pem".to_owned()),
                ("SSL_CERT_FILE".to_owned(), "/tmp/ssl.pem".to_owned()),
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn symlink_env_file_is_rejected() {
        let dir = tempfile::tempdir().expect("tempdir");
        let target = write(dir.path(), "real.env", "A=1\n");
        let link = dir.path().join("link.env");
        std::os::unix::fs::symlink(&target, &link).expect("symlink");
        let error =
            load_env_files(&[spec(link, true)], &HashSet::new(), &HashSet::new()).unwrap_err();
        assert!(error.contains("symbolic link"), "{error}");
    }
}
