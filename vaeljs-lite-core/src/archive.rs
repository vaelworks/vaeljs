//! Native `vael:archive` synchronous and asynchronous bindings for QuickJS.
//!
//! All path-traversal hardening, special-entry rejection, streaming bounds,
//! compression-bomb checks, atomic archive creation, and pure-Rust TAR/ZIP
//! codecs live in [`vaeljs_std::archive`]. This module wires synchronous and
//! `HostReactor`-backed asynchronous host functions into `archive.js`
//! (primordial-safe `ArchiveError` class and wrappers) and exports one frozen
//! registry object shared across `Vael.getBuiltInModule("vael:archive")` and
//! `import ... from "vael:archive"`.

use std::path::Path;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::Arc;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::atomic::{AtomicBool, Ordering};

use rquickjs::{
    Array, Ctx, Exception, Function, Object, Result, String as JsString, TypedArray, Value,
    function::Rest, module::ModuleDef, object::Property, qjs,
};
use vaeljs_std::archive::{
    ArchiveEntryInfo, ArchiveEntryKind, ArchiveError, ArchiveErrorCode, ArchiveFormat,
    ArchiveLimits, CheckedArchiveError, CreateOptions, CreateResult, CreateSource,
    DEFAULT_MAX_FILE_BYTES, DEFAULT_MAX_TOTAL_BYTES, ExtractOptions, ExtractResult,
    HARD_MAX_ENTRIES, PackEntry, UnpackedEntry, create_file, create_file_checked,
    detect_format_from_bytes, detect_format_from_path, extract_file, extract_file_checked,
    list_file, list_file_checked, pack_bytes_with_limits, read_entry_file, read_entry_file_checked,
    unpack_bytes,
};

use crate::native::{
    define_own_method, freeze_native, new_null_proto_object, own_array_element, parse_options,
    set_null_proto, with_uint8_array_bytes,
};

/// Canonical module specifier for `vael:archive`.
pub(super) const SPECIFIER: &str = vaeljs_std::archive::SPECIFIER;

/// Exact sorted named exports of `vael:archive`.
pub(super) const EXPORTS: &[&str] = &[
    "ArchiveError",
    "create",
    "createSync",
    "detectFormat",
    "extract",
    "extractSync",
    "list",
    "listSync",
    "packBytesSync",
    "readEntry",
    "readEntrySync",
    "unpackBytesSync",
];

const FACTORY_SOURCE: &str = concat!("(\n", include_str!("archive.js"), "\n)");
const MAX_SAFE_INTEGER_F64: f64 = 9_007_199_254_740_991.0;

fn define_prop<'js>(
    object: &Object<'js>,
    key: &str,
    value: impl rquickjs::IntoJs<'js>,
) -> Result<()> {
    object.prop(
        key,
        Property::from(value).writable().enumerable().configurable(),
    )
}

fn archive_error_code_str(code: ArchiveErrorCode) -> &'static str {
    match code {
        ArchiveErrorCode::ZipBombDetected => "VAEL_ARCHIVE_ZIP_BOMB",
        other => other.as_str(),
    }
}

fn ok_result<'js>(ctx: &Ctx<'js>, value: impl rquickjs::IntoJs<'js>) -> Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;
    set_null_proto(ctx, &obj)?;
    define_prop(&obj, "ok", true)?;
    define_prop(&obj, "value", value)?;
    Ok(obj)
}

fn err_permission<'js>(ctx: &Ctx<'js>, verb: &str) -> Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;
    set_null_proto(ctx, &obj)?;
    define_prop(&obj, "ok", false)?;
    define_prop(&obj, "code", "VAEL_PERMISSION_DENIED")?;
    define_prop(&obj, "message", format!("Permission denied: {verb}"))?;
    Ok(obj)
}

/// Permission checks for host-file archive ops (Phase 6): every input
/// archive, source file/directory listing, extracted output, and
/// staging destination is checked against the runtime snapshot before
/// the backend runs. Byte-oriented ops over already-read buffers stay
/// exempt; missing state fails closed via the deny-all fallback.
fn perm_check_path<'js>(
    ctx: &Ctx<'js>,
    verb: vaeljs_module_policy::permissions::FsVerb,
    path: &str,
) -> Result<std::result::Result<std::path::PathBuf, Object<'js>>> {
    let snap = crate::perm_state::snapshot(ctx);
    match crate::perm_state::check_fs_host_snapshot_checked(
        &snap,
        verb,
        path,
        false,
        "vael:archive",
        "archive",
    ) {
        Ok(resolved) => Ok(Ok(resolved)),
        Err(denied) => Ok(Err(err_permission(ctx, denied.verb.name())?)),
    }
}

/// Maps a checked-archive verb name to the policy verb.
fn archive_fs_verb(verb: &str) -> vaeljs_module_policy::permissions::FsVerb {
    use vaeljs_module_policy::permissions::FsVerb;
    match verb {
        "fs:list" => FsVerb::List,
        "fs:write" => FsVerb::Write,
        "fs:remove" => FsVerb::Remove,
        _ => FsVerb::Read,
    }
}

/// Builds the authorize callback for the std checked archive ops
/// from a permission snapshot (usable on worker threads against
/// the live engine): every (verb, path) the backend touches is
/// checked at that moment; the denied verb name is the payload.
fn snap_checked_authorize(
    snap: &crate::perm_state::PermSnapshot,
) -> impl FnMut(&str, &std::path::Path) -> std::result::Result<(), String> + '_ {
    move |verb, path| {
        let text = path.to_string_lossy().into_owned();
        crate::perm_state::check_fs_host_snapshot_checked(
            snap,
            archive_fs_verb(verb),
            &text,
            false,
            "vael:archive",
            "archive",
        )
        .map(|_| ())
        .map_err(|d| d.verb.name().to_owned())
    }
}

/// Worker-thread archive error: permission denials stay distinct
/// from archive I/O failures so they encode as
/// `VAEL_PERMISSION_DENIED`, not `VAEL_ARCHIVE_IO` (P6-12).
enum ArchiveWorkerError {
    Archive(ArchiveError),
    Permission(String),
}

impl From<CheckedArchiveError<String>> for ArchiveWorkerError {
    fn from(err: CheckedArchiveError<String>) -> Self {
        match err {
            CheckedArchiveError::Archive(e) => Self::Archive(e),
            CheckedArchiveError::Denied(verb) => Self::Permission(verb),
        }
    }
}

impl From<ArchiveError> for ArchiveWorkerError {
    fn from(err: ArchiveError) -> Self {
        Self::Archive(err)
    }
}

/// Resolves only the top-level create source paths (`fs:read`
/// each) to anchored forms; recursive authorization happens
/// inside `create_file_checked` at read time.
fn resolve_create_sources_top<'js>(
    ctx: &Ctx<'js>,
    sources: &[CreateSource],
) -> Result<std::result::Result<Vec<CreateSource>, Object<'js>>> {
    if crate::perm_state::snapshot(ctx).fast_path {
        return Ok(Ok(sources.to_vec()));
    }
    let mut resolved = Vec::with_capacity(sources.len());
    for source in sources {
        let text = source.source_path.to_string_lossy().into_owned();
        match perm_check_path(ctx, vaeljs_module_policy::permissions::FsVerb::Read, &text)? {
            Ok(checked) => resolved.push(CreateSource {
                source_path: checked,
                archive_path: source.archive_path.clone(),
            }),
            Err(obj) => return Ok(Err(obj)),
        }
    }
    Ok(Ok(resolved))
}

fn err_result<'js>(ctx: &Ctx<'js>, err: &ArchiveError) -> Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;
    set_null_proto(ctx, &obj)?;
    define_prop(&obj, "ok", false)?;
    define_prop(&obj, "code", archive_error_code_str(err.code()))?;
    define_prop(&obj, "message", err.to_string())?;
    Ok(obj)
}

/// Creates the frozen public registry object for `vael:archive`.
pub(super) fn object<'js>(ctx: &Ctx<'js>) -> Result<Object<'js>> {
    let factory: Function<'js> = ctx.eval(FACTORY_SOURCE)?;
    let host = new_null_proto_object(ctx)?;
    define_own_method(
        ctx,
        &host,
        "detectFormat",
        Function::new(ctx.clone(), host_detect_format)?,
        1,
    )?;
    define_own_method(
        ctx,
        &host,
        "packBytesSync",
        Function::new(ctx.clone(), host_pack_bytes_sync)?,
        2,
    )?;
    define_own_method(
        ctx,
        &host,
        "unpackBytesSync",
        Function::new(ctx.clone(), host_unpack_bytes_sync)?,
        2,
    )?;
    define_own_method(
        ctx,
        &host,
        "listSync",
        Function::new(ctx.clone(), host_list_sync)?,
        2,
    )?;
    define_own_method(
        ctx,
        &host,
        "list",
        Function::new(ctx.clone(), host_list)?,
        2,
    )?;
    define_own_method(
        ctx,
        &host,
        "readEntrySync",
        Function::new(ctx.clone(), host_read_entry_sync)?,
        3,
    )?;
    define_own_method(
        ctx,
        &host,
        "readEntry",
        Function::new(ctx.clone(), host_read_entry)?,
        3,
    )?;
    define_own_method(
        ctx,
        &host,
        "extractSync",
        Function::new(ctx.clone(), host_extract_sync)?,
        3,
    )?;
    define_own_method(
        ctx,
        &host,
        "extract",
        Function::new(ctx.clone(), host_extract)?,
        3,
    )?;
    define_own_method(
        ctx,
        &host,
        "createSync",
        Function::new(ctx.clone(), host_create_sync)?,
        3,
    )?;
    define_own_method(
        ctx,
        &host,
        "create",
        Function::new(ctx.clone(), host_create)?,
        3,
    )?;
    freeze_native(ctx, &host)?;
    let module: Object<'js> = factory.call((host,))?;
    freeze_native(ctx, &module)?;
    Ok(module)
}

fn read_strict_string<'js>(ctx: &Ctx<'js>, value: &Value<'js>, type_msg: &str) -> Result<String> {
    if !value.is_string() {
        return Err(Exception::throw_type(ctx, type_msg));
    }
    let js_str =
        JsString::from_value(value.clone()).map_err(|_| Exception::throw_type(ctx, type_msg))?;
    js_str
        .to_string()
        .map_err(|_| Exception::throw_type(ctx, "string contains an unpaired UTF-16 surrogate"))
}

fn read_strict_string_bounded<'js>(
    ctx: &Ctx<'js>,
    value: &Value<'js>,
    type_msg: &str,
    max_bytes: u64,
) -> Result<std::result::Result<String, ArchiveError>> {
    if !value.is_string() {
        return Err(Exception::throw_type(ctx, type_msg));
    }
    let raw = ctx.as_raw().as_ptr();
    let mut byte_len: usize = 0;
    let ptr = unsafe { qjs::JS_ToCStringLen(raw, &mut byte_len, value.as_raw()) };
    if ptr.is_null() {
        if ctx.has_exception() {
            let _ = ctx.catch();
        }
        return Err(Exception::throw_type(
            ctx,
            "string contains an unpaired UTF-16 surrogate",
        ));
    }
    let len_u64 = byte_len as u64;
    if len_u64 > max_bytes {
        unsafe { qjs::JS_FreeCString(raw, ptr) };
        return Ok(Err(ArchiveError::LimitExceeded {
            reason: format!("entry data exceeds limit of {max_bytes} bytes"),
        }));
    }
    let slice = unsafe { std::slice::from_raw_parts(ptr.cast::<u8>(), byte_len) };
    let text = std::str::from_utf8(slice).map(ToOwned::to_owned);
    unsafe { qjs::JS_FreeCString(raw, ptr) };
    match text {
        Ok(s) => Ok(Ok(s)),
        Err(_) => Err(Exception::throw_type(
            ctx,
            "string contains an unpaired UTF-16 surrogate",
        )),
    }
}

fn read_uint8_copy_bounded<'js>(
    ctx: &Ctx<'js>,
    value: &Value<'js>,
    type_msg: &str,
    max_bytes: u64,
) -> Result<std::result::Result<Vec<u8>, ArchiveError>> {
    // Report failures as pure-Rust errors from inside the callback;
    // construct the JS RangeError only after `with_uint8_array_bytes`
    // returns and the `&[u8]` borrow has ended.
    enum CopyBytesError {
        Limit(ArchiveError),
        AllocFailed,
    }
    let copied = with_uint8_array_bytes(ctx, value, type_msg, |slice| {
        if (slice.len() as u64) > max_bytes {
            return Ok(Err(CopyBytesError::Limit(ArchiveError::LimitExceeded {
                reason: format!("entry data exceeds limit of {max_bytes} bytes"),
            })));
        }
        let mut out = Vec::new();
        if out.try_reserve_exact(slice.len()).is_err() {
            return Ok(Err(CopyBytesError::AllocFailed));
        }
        out.extend_from_slice(slice);
        Ok(Ok(out))
    })?;
    match copied {
        Ok(bytes) => Ok(Ok(bytes)),
        Err(CopyBytesError::Limit(err)) => Ok(Err(err)),
        Err(CopyBytesError::AllocFailed) => Err(Exception::throw_range(
            ctx,
            "byte buffer exceeds allocation limit",
        )),
    }
}

fn opt_bool<'js>(ctx: &Ctx<'js>, val: &Value<'js>, target: &mut bool, msg: &str) -> Result<()> {
    if val.is_undefined() {
        return Ok(());
    }
    let Some(b) = val.as_bool() else {
        return Err(Exception::throw_type(ctx, msg));
    };
    *target = b;
    Ok(())
}

fn opt_safe_u64<'js>(ctx: &Ctx<'js>, val: &Value<'js>, name: &str) -> Result<Option<u64>> {
    if val.is_undefined() {
        return Ok(None);
    }
    if !val.is_number() {
        return Err(Exception::throw_type(
            ctx,
            &format!("{name} must be a number"),
        ));
    }
    let Some(num) = val.as_number() else {
        return Err(Exception::throw_type(
            ctx,
            &format!("{name} must be a number"),
        ));
    };
    if !num.is_finite() || num.fract() != 0.0 || num < 0.0 || num > MAX_SAFE_INTEGER_F64 {
        return Err(Exception::throw_range(
            ctx,
            &format!("{name} must be a non-negative safe integer"),
        ));
    }
    Ok(Some(num as u64))
}

fn opt_i32<'js>(ctx: &Ctx<'js>, val: &Value<'js>, name: &str) -> Result<Option<i32>> {
    if val.is_undefined() {
        return Ok(None);
    }
    if !val.is_number() {
        return Err(Exception::throw_type(
            ctx,
            &format!("{name} must be a number"),
        ));
    }
    let Some(num) = val.as_number() else {
        return Err(Exception::throw_type(
            ctx,
            &format!("{name} must be a number"),
        ));
    };
    if !num.is_finite()
        || num.fract() != 0.0
        || num < f64::from(i32::MIN)
        || num > f64::from(i32::MAX)
    {
        return Err(Exception::throw_range(
            ctx,
            &format!("{name} must be a 32-bit integer"),
        ));
    }
    Ok(Some(num as i32))
}

fn u64_to_usize_checked<'js>(ctx: &Ctx<'js>, val: u64, name: &str) -> Result<usize> {
    usize::try_from(val)
        .map_err(|_| Exception::throw_range(ctx, &format!("{name} exceeds platform usize limit")))
}

fn validate_level_for_format(
    ctx: &Ctx<'_>,
    format: ArchiveFormat,
    level: Option<i32>,
) -> Result<()> {
    let Some(lvl) = level else {
        return Ok(());
    };
    let (min_lvl, max_lvl) = match format {
        ArchiveFormat::Tar | ArchiveFormat::TarGz | ArchiveFormat::TarXz | ArchiveFormat::Zip => {
            (0, 9)
        }
        // libbz2 has no level 0: `tar.bz2` levels are exactly 1..=9.
        ArchiveFormat::TarBz2 => (1, 9),
        ArchiveFormat::TarZst => (0, 22),
    };
    if !(min_lvl..=max_lvl).contains(&lvl) {
        return Err(Exception::throw_range(
            ctx,
            &format!("options.level must be an integer in {min_lvl}..={max_lvl}"),
        ));
    }
    Ok(())
}

fn parse_limits_object<'js>(ctx: &Ctx<'js>, val: &Value<'js>) -> Result<(ArchiveLimits, bool)> {
    let mut limits = ArchiveLimits::default();
    let mut dup_explicit = false;
    parse_options(
        ctx,
        Some(val),
        "options.limits must be a plain object",
        |ctx, key, field| match key {
            "maxEntries" => {
                if let Some(v) = opt_safe_u64(ctx, field, "options.limits.maxEntries")? {
                    limits.max_entries = u64_to_usize_checked(ctx, v, "options.limits.maxEntries")?;
                }
                Ok(())
            }
            "maxFileBytes" => {
                if let Some(v) = opt_safe_u64(ctx, field, "options.limits.maxFileBytes")? {
                    limits.max_file_bytes = v;
                }
                Ok(())
            }
            "maxTotalBytes" => {
                if let Some(v) = opt_safe_u64(ctx, field, "options.limits.maxTotalBytes")? {
                    limits.max_total_bytes = v;
                }
                Ok(())
            }
            "maxCompressionRatio" => {
                if let Some(v) = opt_safe_u64(ctx, field, "options.limits.maxCompressionRatio")? {
                    limits.max_compression_ratio = u32::try_from(v).map_err(|_| {
                        Exception::throw_range(
                            ctx,
                            "options.limits.maxCompressionRatio exceeds u32",
                        )
                    })?;
                }
                Ok(())
            }
            "maxPathLen" => {
                if let Some(v) = opt_safe_u64(ctx, field, "options.limits.maxPathLen")? {
                    limits.max_path_len =
                        u64_to_usize_checked(ctx, v, "options.limits.maxPathLen")?;
                }
                Ok(())
            }
            "maxDepth" => {
                if let Some(v) = opt_safe_u64(ctx, field, "options.limits.maxDepth")? {
                    limits.max_depth = u64_to_usize_checked(ctx, v, "options.limits.maxDepth")?;
                }
                Ok(())
            }
            "allowDuplicateEntries" => {
                if !field.is_undefined() {
                    dup_explicit = true;
                }
                opt_bool(
                    ctx,
                    field,
                    &mut limits.allow_duplicate_entries,
                    "options.limits.allowDuplicateEntries must be a boolean",
                )
            }
            _ => Err(Exception::throw_type(ctx, "unknown option key")),
        },
    )?;
    Ok((limits, dup_explicit))
}

fn parse_format_value<'js>(
    ctx: &Ctx<'js>,
    val: &Value<'js>,
    field_name: &str,
) -> Result<std::result::Result<ArchiveFormat, ArchiveError>> {
    let raw = read_strict_string(ctx, val, &format!("{field_name} must be a string"))?;
    Ok(ArchiveFormat::parse(&raw))
}

fn parse_unpack_options<'js>(
    ctx: &Ctx<'js>,
    value: Option<&Value<'js>>,
) -> Result<std::result::Result<(Option<ArchiveFormat>, ArchiveLimits), ArchiveError>> {
    let mut format_str: Option<String> = None;
    let mut limits = ArchiveLimits::default();
    let mut allow_dup_override: Option<bool> = None;
    let mut limits_dup_explicit = false;
    parse_options(
        ctx,
        value,
        "options must be a plain object",
        |ctx, key, val| match key {
            "format" => {
                if !val.is_undefined() {
                    format_str = Some(read_strict_string(
                        ctx,
                        val,
                        "options.format must be a string",
                    )?);
                }
                Ok(())
            }
            "allowDuplicateEntries" => {
                if !val.is_undefined() {
                    let mut flag = false;
                    opt_bool(
                        ctx,
                        val,
                        &mut flag,
                        "options.allowDuplicateEntries must be a boolean",
                    )?;
                    allow_dup_override = Some(flag);
                }
                Ok(())
            }
            "limits" => {
                if !val.is_undefined() {
                    let (parsed, explicit) = parse_limits_object(ctx, val)?;
                    limits_dup_explicit = explicit;
                    limits = parsed;
                }
                Ok(())
            }
            _ => Err(Exception::throw_type(ctx, "unknown option key")),
        },
    )?;
    if let Some(flag) = allow_dup_override {
        if limits_dup_explicit && limits.allow_duplicate_entries != flag {
            return Err(Exception::throw_type(
                ctx,
                "specify allowDuplicateEntries either at the top level or in limits, not both with different values",
            ));
        }
        limits.allow_duplicate_entries = flag;
    }
    let format = match format_str {
        Some(raw) => match ArchiveFormat::parse(&raw) {
            Ok(f) => Some(f),
            Err(err) => return Ok(Err(err)),
        },
        None => None,
    };
    Ok(Ok((format, limits)))
}

fn parse_extract_options<'js>(
    ctx: &Ctx<'js>,
    value: Option<&Value<'js>>,
) -> Result<std::result::Result<ExtractOptions, ArchiveError>> {
    let mut opts = ExtractOptions::default();
    let mut format_str: Option<String> = None;
    let mut allow_dup_override: Option<bool> = None;
    let mut limits_dup_explicit = false;
    parse_options(
        ctx,
        value,
        "options must be a plain object",
        |ctx, key, val| match key {
            "format" => {
                if !val.is_undefined() {
                    format_str = Some(read_strict_string(
                        ctx,
                        val,
                        "options.format must be a string",
                    )?);
                }
                Ok(())
            }
            "overwrite" => opt_bool(
                ctx,
                val,
                &mut opts.overwrite,
                "options.overwrite must be a boolean",
            ),
            "stripComponents" => {
                if let Some(v) = opt_safe_u64(ctx, val, "options.stripComponents")? {
                    opts.strip_components =
                        u64_to_usize_checked(ctx, v, "options.stripComponents")?;
                }
                Ok(())
            }
            "allowDuplicateEntries" => {
                if !val.is_undefined() {
                    let mut b = false;
                    opt_bool(
                        ctx,
                        val,
                        &mut b,
                        "options.allowDuplicateEntries must be a boolean",
                    )?;
                    allow_dup_override = Some(b);
                }
                Ok(())
            }
            "limits" => {
                if !val.is_undefined() {
                    let (limits, explicit) = parse_limits_object(ctx, val)?;
                    limits_dup_explicit = explicit;
                    opts.limits = limits;
                }
                Ok(())
            }
            _ => Err(Exception::throw_type(ctx, "unknown option key")),
        },
    )?;
    if let Some(b) = allow_dup_override {
        if limits_dup_explicit && opts.limits.allow_duplicate_entries != b {
            return Err(Exception::throw_type(
                ctx,
                "specify allowDuplicateEntries either at the top level or in limits, not both with different values",
            ));
        }
        opts.limits.allow_duplicate_entries = b;
    }
    opts.format = match format_str {
        Some(raw) => match ArchiveFormat::parse(&raw) {
            Ok(f) => Some(f),
            Err(err) => return Ok(Err(err)),
        },
        None => None,
    };
    Ok(Ok(opts))
}

fn parse_pack_entry<'js>(
    ctx: &Ctx<'js>,
    value: &Value<'js>,
    remaining_total: u64,
) -> Result<std::result::Result<PackEntry, ArchiveError>> {
    if value.is_undefined() {
        return Err(Exception::throw_type(
            ctx,
            "each entry must be a plain object",
        ));
    }
    let mut path: Option<String> = None;
    let mut is_dir = false;
    let mut data: Option<Vec<u8>> = None;
    let mut mode: Option<u32> = None;
    let mut mtime: Option<u64> = None;
    let mut limit_err: Option<ArchiveError> = None;
    let entry_cap = DEFAULT_MAX_FILE_BYTES.min(remaining_total);

    parse_options(
        ctx,
        Some(value),
        "each entry must be a plain object",
        |ctx, key, val| match key {
            "path" => {
                path = Some(read_strict_string(ctx, val, "entry.path must be a string")?);
                Ok(())
            }
            "isDir" => opt_bool(ctx, val, &mut is_dir, "entry.isDir must be a boolean"),
            "data" => {
                if val.is_undefined() {
                    return Ok(());
                }
                let res = if val.is_string() {
                    read_strict_string_bounded(
                        ctx,
                        val,
                        "entry.data must be a Uint8Array or string",
                        entry_cap,
                    )?
                    .map(String::into_bytes)
                } else {
                    read_uint8_copy_bounded(
                        ctx,
                        val,
                        "entry.data must be a Uint8Array or string",
                        entry_cap,
                    )?
                };
                match res {
                    Ok(bytes) => data = Some(bytes),
                    Err(err) => limit_err = Some(err),
                }
                Ok(())
            }
            "mode" => {
                if let Some(v) = opt_safe_u64(ctx, val, "entry.mode")? {
                    mode =
                        Some(u32::try_from(v).map_err(|_| {
                            Exception::throw_range(ctx, "entry.mode must fit in u32")
                        })?);
                }
                Ok(())
            }
            "mtime" => {
                mtime = opt_safe_u64(ctx, val, "entry.mtime")?;
                Ok(())
            }
            _ => Err(Exception::throw_type(ctx, "unknown entry key")),
        },
    )?;

    if let Some(err) = limit_err {
        return Ok(Err(err));
    }
    let path = path.ok_or_else(|| Exception::throw_type(ctx, "entry.path must be a string"))?;
    Ok(Ok(PackEntry {
        path,
        kind: if is_dir {
            ArchiveEntryKind::Directory
        } else {
            ArchiveEntryKind::File
        },
        data: data.unwrap_or_default(),
        mode,
        mtime,
    }))
}

fn require_array<'js>(ctx: &Ctx<'js>, value: &Value<'js>, msg: &str) -> Result<Array<'js>> {
    if !value.is_object() || value.is_proxy() || !unsafe { qjs::JS_IsArray(value.as_raw()) } {
        return Err(Exception::throw_type(ctx, msg));
    }
    value
        .as_array()
        .cloned()
        .ok_or_else(|| Exception::throw_type(ctx, msg))
}

fn opt_u32_to_js<'js>(ctx: &Ctx<'js>, val: Option<u32>) -> Value<'js> {
    match val {
        Some(v) => Value::new_number(ctx.clone(), f64::from(v)),
        None => Value::new_null(ctx.clone()),
    }
}

fn opt_u64_to_js<'js>(ctx: &Ctx<'js>, val: Option<u64>) -> Value<'js> {
    match val {
        Some(v) => Value::new_number(ctx.clone(), v as f64),
        None => Value::new_null(ctx.clone()),
    }
}

fn unpacked_entry_to_js<'js>(ctx: &Ctx<'js>, entry: UnpackedEntry) -> Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;
    set_null_proto(ctx, &obj)?;
    define_prop(&obj, "path", entry.path.as_str())?;
    define_prop(&obj, "size", entry.size as f64)?;
    define_prop(&obj, "isDir", entry.kind == ArchiveEntryKind::Directory)?;
    define_prop(&obj, "mode", opt_u32_to_js(ctx, entry.mode))?;
    define_prop(&obj, "mtime", opt_u64_to_js(ctx, entry.mtime))?;
    let data = TypedArray::<u8>::new(ctx.clone(), entry.data)?;
    define_prop(&obj, "data", data)?;
    freeze_native(ctx, &obj)?;
    Ok(obj)
}

fn entry_info_to_js<'js>(ctx: &Ctx<'js>, entry: ArchiveEntryInfo) -> Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;
    set_null_proto(ctx, &obj)?;
    define_prop(&obj, "path", entry.path.as_str())?;
    define_prop(&obj, "size", entry.size as f64)?;
    define_prop(
        &obj,
        "compressedSize",
        opt_u64_to_js(ctx, entry.compressed_size),
    )?;
    define_prop(&obj, "isDir", entry.kind == ArchiveEntryKind::Directory)?;
    define_prop(&obj, "mode", opt_u32_to_js(ctx, entry.mode))?;
    define_prop(&obj, "mtime", opt_u64_to_js(ctx, entry.mtime))?;
    freeze_native(ctx, &obj)?;
    Ok(obj)
}

fn extract_result_to_js<'js>(ctx: &Ctx<'js>, res: ExtractResult) -> Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;
    set_null_proto(ctx, &obj)?;
    define_prop(&obj, "filesExtracted", res.files_extracted as f64)?;
    define_prop(&obj, "dirsCreated", res.dirs_created as f64)?;
    define_prop(&obj, "totalBytes", res.bytes_written as f64)?;
    freeze_native(ctx, &obj)?;
    Ok(obj)
}

fn create_result_to_js<'js>(
    ctx: &Ctx<'js>,
    dest_path: &str,
    res: CreateResult,
) -> Result<Object<'js>> {
    let obj = Object::new(ctx.clone())?;
    set_null_proto(ctx, &obj)?;
    define_prop(&obj, "path", dest_path)?;
    define_prop(&obj, "entriesWritten", res.entries_written as f64)?;
    define_prop(&obj, "archiveBytes", res.bytes_written as f64)?;
    freeze_native(ctx, &obj)?;
    Ok(obj)
}

fn host_detect_format<'js>(ctx: Ctx<'js>, args: Rest<Value<'js>>) -> Result<Value<'js>> {
    if args.0.len() != 1 {
        return Err(Exception::throw_type(
            &ctx,
            "detectFormat takes exactly one argument",
        ));
    }
    let val = &args.0[0];
    let detected = if val.is_string() {
        let path_str = read_strict_string(&ctx, val, "input must be a string or Uint8Array")?;
        let resolved = match perm_check_path(
            &ctx,
            vaeljs_module_policy::permissions::FsVerb::Read,
            &path_str,
        )? {
            Ok(resolved) => resolved,
            Err(_obj) => {
                return Err(crate::native::throw_coded_error(
                    &ctx,
                    None,
                    "VAEL_PERMISSION_DENIED",
                    "Permission denied: fs:read",
                ));
            }
        };
        detect_format_from_path(&resolved)
    } else {
        with_uint8_array_bytes(&ctx, val, "input must be a string or Uint8Array", |bytes| {
            Ok(detect_format_from_bytes(bytes))
        })?
    };
    match detected {
        Some(fmt) => Ok(JsString::from_str(ctx, fmt.as_str())?.into_value()),
        None => Ok(Value::new_null(ctx)),
    }
}

fn host_pack_bytes_sync<'js>(ctx: Ctx<'js>, args: Rest<Value<'js>>) -> Result<Object<'js>> {
    if args.0.len() != 2 {
        return Err(Exception::throw_type(
            &ctx,
            "packBytesSync takes exactly two arguments",
        ));
    }
    let arr = require_array(&ctx, &args.0[0], "entries must be an array")?;
    if arr.len() > HARD_MAX_ENTRIES {
        return err_result(
            &ctx,
            &ArchiveError::LimitExceeded {
                reason: format!(
                    "entry count {} exceeds hard limit of {HARD_MAX_ENTRIES}",
                    arr.len()
                ),
            },
        );
    }
    let mut entries = Vec::with_capacity(arr.len());
    let mut total_bytes: u64 = 0;
    for i in 0..arr.len() as u32 {
        let Some(elem) =
            own_array_element(&ctx, &arr, i, "entry element must not use an accessor")?
        else {
            return Err(Exception::throw_type(
                &ctx,
                "each entry must be a plain object",
            ));
        };
        let remaining = DEFAULT_MAX_TOTAL_BYTES.saturating_sub(total_bytes);
        let entry = match parse_pack_entry(&ctx, &elem, remaining)? {
            Ok(e) => e,
            Err(err) => return err_result(&ctx, &err),
        };
        total_bytes = total_bytes.saturating_add(entry.data.len() as u64);
        entries.push(entry);
    }

    let opts_val = &args.0[1];
    if opts_val.is_undefined() {
        return Err(Exception::throw_type(
            &ctx,
            "options must be a plain object",
        ));
    }
    let mut format_val: Option<Value<'js>> = None;
    let mut level: Option<i32> = None;
    let mut limits = ArchiveLimits::default();
    parse_options(
        &ctx,
        Some(opts_val),
        "options must be a plain object",
        |ctx, key, val| match key {
            "format" => {
                if !val.is_undefined() {
                    format_val = Some(val.clone());
                }
                Ok(())
            }
            "level" => {
                level = opt_i32(ctx, val, "options.level")?;
                if let Some(lvl) = level
                    && !(0..=22).contains(&lvl)
                {
                    return Err(Exception::throw_range(
                        ctx,
                        "options.level must be an integer in 0..=22",
                    ));
                }
                Ok(())
            }
            "limits" => {
                if !val.is_undefined() {
                    limits = parse_limits_object(ctx, val)?.0;
                }
                Ok(())
            }
            _ => Err(Exception::throw_type(ctx, "unknown option key")),
        },
    )?;

    let format_val =
        format_val.ok_or_else(|| Exception::throw_type(&ctx, "options.format must be a string"))?;
    let format = match parse_format_value(&ctx, &format_val, "options.format")? {
        Ok(f) => f,
        Err(err) => return err_result(&ctx, &err),
    };
    validate_level_for_format(&ctx, format, level)?;

    match pack_bytes_with_limits(&entries, format, level, &limits) {
        Ok(bytes) => {
            let ta = TypedArray::<u8>::new(ctx.clone(), bytes)?;
            ok_result(&ctx, ta)
        }
        Err(err) => err_result(&ctx, &err),
    }
}

fn host_unpack_bytes_sync<'js>(ctx: Ctx<'js>, args: Rest<Value<'js>>) -> Result<Object<'js>> {
    if args.0.is_empty() || args.0.len() > 2 {
        return Err(Exception::throw_type(
            &ctx,
            "unpackBytesSync takes one or two arguments",
        ));
    }
    let (format, limits) = match parse_unpack_options(&ctx, args.0.get(1))? {
        Ok(v) => v,
        Err(err) => return err_result(&ctx, &err),
    };
    // Encoded-input ceiling is independent of `maxTotalBytes`.
    let bytes = match read_uint8_copy_bounded(
        &ctx,
        &args.0[0],
        "bytes must be a Uint8Array",
        256 * 1024 * 1024,
    )? {
        Ok(bytes) => bytes,
        Err(err) => return err_result(&ctx, &err),
    };

    match unpack_bytes(&bytes, format, &limits) {
        Ok(entries) => {
            let out = Array::new(ctx.clone())?;
            for (idx, entry) in entries.into_iter().enumerate() {
                let js_entry = unpacked_entry_to_js(&ctx, entry)?;
                out.as_object().prop(
                    idx as u32,
                    Property::from(js_entry)
                        .writable()
                        .enumerable()
                        .configurable(),
                )?;
            }
            ok_result(&ctx, out)
        }
        Err(err) => err_result(&ctx, &err),
    }
}

fn resolved_outcome_promise<'js>(ctx: &Ctx<'js>, outcome: Object<'js>) -> Result<Value<'js>> {
    let (promise, resolve, _) = rquickjs::Promise::new(ctx)?;
    let _ = resolve.call::<_, Value<'js>>((outcome,))?;
    Ok(promise.into_value())
}

fn spawn_archive_op<'js, T: Send + 'static>(
    ctx: &Ctx<'js>,
    work: impl FnOnce() -> std::result::Result<T, ArchiveWorkerError> + Send + 'static,
    to_js: impl for<'a> FnOnce(&Ctx<'a>, T) -> Result<Object<'a>> + Send + 'static,
) -> Result<Value<'js>> {
    #[cfg(target_arch = "wasm32")]
    {
        let _ = (work, to_js);
        let obj = err_result(
            ctx,
            &ArchiveError::Io {
                reason: "async archive operations are unavailable on wasm32".to_owned(),
                source: None,
            },
        )?;
        return resolved_outcome_promise(ctx, obj);
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        let state = ctx
            .userdata::<super::vael::VaelState>()
            .ok_or(rquickjs::Error::Unknown)?;
        if state.in_virtual_fs {
            let obj = err_result(
                ctx,
                &ArchiveError::Io {
                    reason: "vael:archive is unavailable in virtual-fs mode".to_owned(),
                    source: None,
                },
            )?;
            return resolved_outcome_promise(ctx, obj);
        }
        let cancel = Arc::new(AtomicBool::new(false));
        let cancel_worker = Arc::clone(&cancel);
        let mut reactor = state.reactor.borrow_mut();
        let completions = reactor.completions_handle();
        let (op_id, promise) = reactor.create_promise(
            ctx,
            false,
            Some(crate::reactor::CancelHandle::Flag(Arc::clone(&cancel))),
        )?;
        let job = Box::new(move || {
            if cancel_worker.load(Ordering::Acquire) {
                return;
            }
            let res = work();
            completions.push_resolve(
                op_id,
                Box::new(move |ctx| {
                    let obj = match res {
                        Ok(val) => to_js(ctx, val)?,
                        // Worker revocation denials keep their
                        // `VAEL_PERMISSION_DENIED` code (P6-12).
                        Err(ArchiveWorkerError::Permission(verb)) => err_permission(ctx, &verb)?,
                        Err(ArchiveWorkerError::Archive(err)) => err_result(ctx, &err)?,
                    };
                    Ok(crate::reactor::JsOutcome::Resolve(obj.into_value()))
                }),
            );
        });
        if let Err(err) = reactor.spawn_worker(job) {
            let _ = reactor.cancel_op(op_id);
            let msg = match err {
                crate::reactor::WorkerDispatchError::QueueFull => "worker pool queue is full",
                crate::reactor::WorkerDispatchError::Closed => "runtime is shutting down",
            };
            let obj = err_result(
                ctx,
                &ArchiveError::Io {
                    reason: msg.to_owned(),
                    source: None,
                },
            )?;
            return resolved_outcome_promise(ctx, obj);
        }
        Ok(promise.into_value())
    }
}

fn list_entries_to_js<'js>(ctx: &Ctx<'js>, entries: Vec<ArchiveEntryInfo>) -> Result<Object<'js>> {
    let out = Array::new(ctx.clone())?;
    for (idx, entry) in entries.into_iter().enumerate() {
        let js_entry = entry_info_to_js(ctx, entry)?;
        out.as_object().prop(
            idx as u32,
            Property::from(js_entry)
                .writable()
                .enumerable()
                .configurable(),
        )?;
    }
    ok_result(ctx, out)
}

fn host_list_sync<'js>(ctx: Ctx<'js>, args: Rest<Value<'js>>) -> Result<Object<'js>> {
    if args.0.is_empty() || args.0.len() > 2 {
        return Err(Exception::throw_type(
            &ctx,
            "listSync takes one or two arguments",
        ));
    }
    let path = read_strict_string(&ctx, &args.0[0], "path must be a string")?;
    let resolved =
        match perm_check_path(&ctx, vaeljs_module_policy::permissions::FsVerb::Read, &path)? {
            Ok(resolved) => resolved,
            Err(obj) => return Ok(obj),
        };
    let (format, limits) = match parse_unpack_options(&ctx, args.0.get(1))? {
        Ok(v) => v,
        Err(err) => return err_result(&ctx, &err),
    };
    if crate::perm_state::snapshot(&ctx).fast_path {
        return match list_file(&resolved, format, &limits) {
            Ok(entries) => list_entries_to_js(&ctx, entries),
            Err(err) => err_result(&ctx, &err),
        };
    }
    let snap = crate::perm_state::snapshot(&ctx);
    match list_file_checked(
        &resolved,
        format,
        &limits,
        &mut snap_checked_authorize(&snap),
    ) {
        Ok(entries) => list_entries_to_js(&ctx, entries),
        Err(CheckedArchiveError::Denied(verb)) => err_permission(&ctx, &verb),
        Err(CheckedArchiveError::Archive(err)) => err_result(&ctx, &err),
    }
}

fn host_list<'js>(ctx: Ctx<'js>, args: Rest<Value<'js>>) -> Result<Value<'js>> {
    if args.0.is_empty() || args.0.len() > 2 {
        return Err(Exception::throw_type(
            &ctx,
            "list takes one or two arguments",
        ));
    }
    let path = read_strict_string(&ctx, &args.0[0], "path must be a string")?;
    let resolved =
        match perm_check_path(&ctx, vaeljs_module_policy::permissions::FsVerb::Read, &path)? {
            Ok(resolved) => resolved,
            Err(obj) => return resolved_outcome_promise(&ctx, obj),
        };
    let (format, limits) = match parse_unpack_options(&ctx, args.0.get(1))? {
        Ok(v) => v,
        Err(err) => {
            let obj = err_result(&ctx, &err)?;
            return resolved_outcome_promise(&ctx, obj);
        }
    };
    let worker_snap = crate::perm_state::snapshot(&ctx);
    spawn_archive_op(
        &ctx,
        move || {
            if worker_snap.fast_path {
                list_file(&resolved, format, &limits).map_err(ArchiveWorkerError::from)
            } else {
                list_file_checked(
                    &resolved,
                    format,
                    &limits,
                    &mut snap_checked_authorize(&worker_snap),
                )
                .map_err(ArchiveWorkerError::from)
            }
        },
        list_entries_to_js,
    )
}

fn host_read_entry_sync<'js>(ctx: Ctx<'js>, args: Rest<Value<'js>>) -> Result<Object<'js>> {
    if args.0.len() < 2 || args.0.len() > 3 {
        return Err(Exception::throw_type(
            &ctx,
            "readEntrySync takes two or three arguments",
        ));
    }
    let path = read_strict_string(&ctx, &args.0[0], "path must be a string")?;
    let resolved =
        match perm_check_path(&ctx, vaeljs_module_policy::permissions::FsVerb::Read, &path)? {
            Ok(resolved) => resolved,
            Err(obj) => return Ok(obj),
        };
    let entry_path = read_strict_string(&ctx, &args.0[1], "entryPath must be a string")?;
    let (format, limits) = match parse_unpack_options(&ctx, args.0.get(2))? {
        Ok(v) => v,
        Err(err) => return err_result(&ctx, &err),
    };
    let snap = crate::perm_state::snapshot(&ctx);
    let entry_res = if snap.fast_path {
        read_entry_file(&resolved, &entry_path, format, &limits)
            .map_err(CheckedArchiveError::Archive)
    } else {
        read_entry_file_checked(
            &resolved,
            &entry_path,
            format,
            &limits,
            &mut snap_checked_authorize(&snap),
        )
    };
    match entry_res {
        Ok(bytes) => {
            let ta = TypedArray::<u8>::new(ctx.clone(), bytes)?;
            ok_result(&ctx, ta)
        }
        Err(CheckedArchiveError::Denied(verb)) => err_permission(&ctx, &verb),
        Err(CheckedArchiveError::Archive(err)) => err_result(&ctx, &err),
    }
}

fn host_read_entry<'js>(ctx: Ctx<'js>, args: Rest<Value<'js>>) -> Result<Value<'js>> {
    if args.0.len() < 2 || args.0.len() > 3 {
        return Err(Exception::throw_type(
            &ctx,
            "readEntry takes two or three arguments",
        ));
    }
    let path = read_strict_string(&ctx, &args.0[0], "path must be a string")?;
    let resolved =
        match perm_check_path(&ctx, vaeljs_module_policy::permissions::FsVerb::Read, &path)? {
            Ok(resolved) => resolved,
            Err(obj) => return resolved_outcome_promise(&ctx, obj),
        };
    let entry_path = read_strict_string(&ctx, &args.0[1], "entryPath must be a string")?;
    let (format, limits) = match parse_unpack_options(&ctx, args.0.get(2))? {
        Ok(v) => v,
        Err(err) => {
            let obj = err_result(&ctx, &err)?;
            return resolved_outcome_promise(&ctx, obj);
        }
    };
    let worker_snap = crate::perm_state::snapshot(&ctx);
    spawn_archive_op(
        &ctx,
        move || {
            if worker_snap.fast_path {
                read_entry_file(&resolved, &entry_path, format, &limits)
                    .map_err(ArchiveWorkerError::from)
            } else {
                read_entry_file_checked(
                    &resolved,
                    &entry_path,
                    format,
                    &limits,
                    &mut snap_checked_authorize(&worker_snap),
                )
                .map_err(ArchiveWorkerError::from)
            }
        },
        |ctx, bytes| {
            let ta = TypedArray::<u8>::new(ctx.clone(), bytes)?;
            ok_result(ctx, ta)
        },
    )
}

fn host_extract_sync<'js>(ctx: Ctx<'js>, args: Rest<Value<'js>>) -> Result<Object<'js>> {
    if args.0.len() < 2 || args.0.len() > 3 {
        return Err(Exception::throw_type(
            &ctx,
            "extractSync takes two or three arguments",
        ));
    }
    let archive_path = read_strict_string(&ctx, &args.0[0], "archivePath must be a string")?;
    let dest_dir = read_strict_string(&ctx, &args.0[1], "destDir must be a string")?;
    let options = match parse_extract_options(&ctx, args.0.get(2))? {
        Ok(v) => v,
        Err(err) => return err_result(&ctx, &err),
    };

    let resolved_archive = match perm_check_path(
        &ctx,
        vaeljs_module_policy::permissions::FsVerb::Read,
        &archive_path,
    )? {
        Ok(resolved) => resolved,
        Err(obj) => return Ok(obj),
    };
    let resolved_dest = match perm_check_path(
        &ctx,
        vaeljs_module_policy::permissions::FsVerb::Write,
        &dest_dir,
    )? {
        Ok(resolved) => resolved,
        Err(obj) => return Ok(obj),
    };
    let snap = crate::perm_state::snapshot(&ctx);
    if snap.fast_path {
        if options.overwrite
            && let Err(obj) = perm_check_path(
                &ctx,
                vaeljs_module_policy::permissions::FsVerb::Remove,
                &dest_dir,
            )?
        {
            return Ok(obj);
        }
        return match extract_file(&resolved_archive, &resolved_dest, &options) {
            Ok(res) => {
                let js_res = extract_result_to_js(&ctx, res)?;
                ok_result(&ctx, js_res)
            }
            Err(err) => err_result(&ctx, &err),
        };
    }
    // Checked mode: single authorized snapshot + pinned writes.
    match extract_file_checked(
        &resolved_archive,
        &resolved_dest,
        &options,
        &mut snap_checked_authorize(&snap),
    ) {
        Ok(res) => {
            let js_res = extract_result_to_js(&ctx, res)?;
            ok_result(&ctx, js_res)
        }
        Err(CheckedArchiveError::Denied(verb)) => err_permission(&ctx, &verb),
        Err(CheckedArchiveError::Archive(err)) => err_result(&ctx, &err),
    }
}

fn host_extract<'js>(ctx: Ctx<'js>, args: Rest<Value<'js>>) -> Result<Value<'js>> {
    if args.0.len() < 2 || args.0.len() > 3 {
        return Err(Exception::throw_type(
            &ctx,
            "extract takes two or three arguments",
        ));
    }
    let archive_path = read_strict_string(&ctx, &args.0[0], "archivePath must be a string")?;
    let dest_dir = read_strict_string(&ctx, &args.0[1], "destDir must be a string")?;
    let options = match parse_extract_options(&ctx, args.0.get(2))? {
        Ok(v) => v,
        Err(err) => {
            let obj = err_result(&ctx, &err)?;
            return resolved_outcome_promise(&ctx, obj);
        }
    };
    let resolved_archive = match perm_check_path(
        &ctx,
        vaeljs_module_policy::permissions::FsVerb::Read,
        &archive_path,
    )? {
        Ok(resolved) => resolved,
        Err(obj) => return resolved_outcome_promise(&ctx, obj),
    };
    let resolved_dest = match perm_check_path(
        &ctx,
        vaeljs_module_policy::permissions::FsVerb::Write,
        &dest_dir,
    )? {
        Ok(resolved) => resolved,
        Err(obj) => return resolved_outcome_promise(&ctx, obj),
    };
    let main_snap = crate::perm_state::snapshot(&ctx);
    if main_snap.fast_path
        && options.overwrite
        && let Err(obj) = perm_check_path(
            &ctx,
            vaeljs_module_policy::permissions::FsVerb::Remove,
            &dest_dir,
        )?
    {
        return resolved_outcome_promise(&ctx, obj);
    }
    let worker_snap = crate::perm_state::snapshot(&ctx);
    spawn_archive_op(
        &ctx,
        move || {
            if worker_snap.fast_path {
                extract_file(&resolved_archive, &resolved_dest, &options)
                    .map_err(ArchiveWorkerError::from)
            } else {
                // Live-engine re-authorization on the worker
                // thread bound to the single checked snapshot;
                // denials keep `VAEL_PERMISSION_DENIED` (P6-12).
                extract_file_checked(
                    &resolved_archive,
                    &resolved_dest,
                    &options,
                    &mut snap_checked_authorize(&worker_snap),
                )
                .map_err(ArchiveWorkerError::from)
            }
        },
        |ctx, res| {
            let js_res = extract_result_to_js(ctx, res)?;
            ok_result(ctx, js_res)
        },
    )
}

fn parse_create_source<'js>(ctx: &Ctx<'js>, value: &Value<'js>) -> Result<CreateSource> {
    if value.is_string() {
        let p = read_strict_string(ctx, value, "source path must be a string")?;
        return Ok(CreateSource::new(p));
    }
    if value.is_undefined() {
        return Err(Exception::throw_type(
            ctx,
            "each source must be a string or { path, archivePath? } object",
        ));
    }
    let mut path: Option<String> = None;
    let mut archive_path: Option<String> = None;
    parse_options(
        ctx,
        Some(value),
        "each source must be a string or { path, archivePath? } object",
        |ctx, key, val| match key {
            "path" => {
                path = Some(read_strict_string(
                    ctx,
                    val,
                    "source.path must be a string",
                )?);
                Ok(())
            }
            "archivePath" => {
                if !val.is_undefined() {
                    archive_path = Some(read_strict_string(
                        ctx,
                        val,
                        "source.archivePath must be a string",
                    )?);
                }
                Ok(())
            }
            _ => Err(Exception::throw_type(ctx, "unknown source key")),
        },
    )?;
    let path = path.ok_or_else(|| Exception::throw_type(ctx, "source.path must be a string"))?;
    Ok(match archive_path {
        Some(ap) => CreateSource::with_archive_path(path, ap),
        None => CreateSource::new(path),
    })
}

type ParsedCreateArgs =
    std::result::Result<(String, Vec<CreateSource>, CreateOptions), ArchiveError>;

fn parse_create_args<'js>(
    ctx: &Ctx<'js>,
    args: &Rest<Value<'js>>,
    fn_name: &str,
) -> Result<ParsedCreateArgs> {
    if args.0.len() < 2 || args.0.len() > 3 {
        return Err(Exception::throw_type(
            ctx,
            &format!("{fn_name} takes two or three arguments"),
        ));
    }
    let dest_path = read_strict_string(ctx, &args.0[0], "destPath must be a string")?;
    let arr = require_array(ctx, &args.0[1], "sources must be an array")?;
    if arr.len() > HARD_MAX_ENTRIES {
        return Ok(Err(ArchiveError::LimitExceeded {
            reason: format!(
                "source count {} exceeds hard limit of {HARD_MAX_ENTRIES}",
                arr.len()
            ),
        }));
    }
    let mut sources = Vec::with_capacity(arr.len());
    for i in 0..arr.len() as u32 {
        let Some(elem) =
            own_array_element(ctx, &arr, i, "source element must not use an accessor")?
        else {
            return Err(Exception::throw_type(
                ctx,
                "each source must be a string or { path, archivePath? } object",
            ));
        };
        sources.push(parse_create_source(ctx, &elem)?);
    }

    let mut format_val: Option<Value<'js>> = None;
    let mut opts = CreateOptions::default();
    if let Some(opts_val) = args.0.get(2)
        && !opts_val.is_undefined()
    {
        parse_options(
            ctx,
            Some(opts_val),
            "options must be a plain object",
            |ctx, key, val| match key {
                "format" => {
                    if !val.is_undefined() {
                        format_val = Some(val.clone());
                    }
                    Ok(())
                }
                "level" => {
                    opts.level = opt_i32(ctx, val, "options.level")?;
                    if let Some(lvl) = opts.level
                        && !(0..=22).contains(&lvl)
                    {
                        return Err(Exception::throw_range(
                            ctx,
                            "options.level must be an integer in 0..=22",
                        ));
                    }
                    Ok(())
                }
                "overwrite" => opt_bool(
                    ctx,
                    val,
                    &mut opts.overwrite,
                    "options.overwrite must be a boolean",
                ),
                "followSymlinks" => opt_bool(
                    ctx,
                    val,
                    &mut opts.follow_symlinks,
                    "options.followSymlinks must be a boolean",
                ),
                "limits" => {
                    if !val.is_undefined() {
                        opts.limits = parse_limits_object(ctx, val)?.0;
                    }
                    Ok(())
                }
                _ => Err(Exception::throw_type(ctx, "unknown option key")),
            },
        )?;
    }

    let format = match format_val {
        Some(fval) => match parse_format_value(ctx, &fval, "options.format")? {
            Ok(f) => f,
            Err(err) => return Ok(Err(err)),
        },
        None => match detect_format_from_path(Path::new(&dest_path)) {
            Some(f) => f,
            None => {
                return Ok(Err(ArchiveError::InvalidFormat {
                    reason: "unable to infer archive format from destination path".to_owned(),
                }));
            }
        },
    };
    validate_level_for_format(ctx, format, opts.level)?;
    opts.format = Some(format);
    Ok(Ok((dest_path, sources, opts)))
}

fn host_create_sync<'js>(ctx: Ctx<'js>, args: Rest<Value<'js>>) -> Result<Object<'js>> {
    let (dest_path, sources, opts) = match parse_create_args(&ctx, &args, "createSync")? {
        Ok(v) => v,
        Err(err) => return err_result(&ctx, &err),
    };
    if opts.follow_symlinks && !crate::perm_state::snapshot(&ctx).fast_path {
        return err_permission(&ctx, "fs:read");
    }

    let resolved_dest = match perm_check_path(
        &ctx,
        vaeljs_module_policy::permissions::FsVerb::Write,
        &dest_path,
    )? {
        Ok(resolved) => resolved,
        Err(obj) => return Ok(obj),
    };
    let snap = crate::perm_state::snapshot(&ctx);
    if snap.fast_path {
        if (opts.overwrite || resolved_dest.symlink_metadata().is_ok())
            && let Err(obj) = perm_check_path(
                &ctx,
                vaeljs_module_policy::permissions::FsVerb::Remove,
                &dest_path,
            )?
        {
            return Ok(obj);
        }
        return match create_file(&resolved_dest, &sources, &opts) {
            Ok(res) => {
                let js_res = create_result_to_js(&ctx, &dest_path, res)?;
                ok_result(&ctx, js_res)
            }
            Err(err) => err_result(&ctx, &err),
        };
    }
    let sources = match resolve_create_sources_top(&ctx, &sources)? {
        Ok(resolved) => resolved,
        Err(obj) => return Ok(obj),
    };
    match create_file_checked(
        &resolved_dest,
        &sources,
        &opts,
        &mut snap_checked_authorize(&snap),
    ) {
        Ok(res) => {
            let js_res = create_result_to_js(&ctx, &dest_path, res)?;
            ok_result(&ctx, js_res)
        }
        Err(CheckedArchiveError::Denied(verb)) => err_permission(&ctx, &verb),
        Err(CheckedArchiveError::Archive(err)) => err_result(&ctx, &err),
    }
}

fn host_create<'js>(ctx: Ctx<'js>, args: Rest<Value<'js>>) -> Result<Value<'js>> {
    let (dest_path, sources, opts) = match parse_create_args(&ctx, &args, "create")? {
        Ok(v) => v,
        Err(err) => {
            let obj = err_result(&ctx, &err)?;
            return resolved_outcome_promise(&ctx, obj);
        }
    };
    if opts.follow_symlinks && !crate::perm_state::snapshot(&ctx).fast_path {
        let obj = err_permission(&ctx, "fs:read")?;
        return resolved_outcome_promise(&ctx, obj);
    }
    let resolved_dest = match perm_check_path(
        &ctx,
        vaeljs_module_policy::permissions::FsVerb::Write,
        &dest_path,
    )? {
        Ok(resolved) => resolved,
        Err(obj) => return resolved_outcome_promise(&ctx, obj),
    };
    let main_snap = crate::perm_state::snapshot(&ctx);
    if main_snap.fast_path
        && (opts.overwrite || resolved_dest.symlink_metadata().is_ok())
        && let Err(obj) = perm_check_path(
            &ctx,
            vaeljs_module_policy::permissions::FsVerb::Remove,
            &dest_path,
        )?
    {
        return resolved_outcome_promise(&ctx, obj);
    }
    let sources = match resolve_create_sources_top(&ctx, &sources)? {
        Ok(resolved) => resolved,
        Err(obj) => return resolved_outcome_promise(&ctx, obj),
    };
    let worker_snap = crate::perm_state::snapshot(&ctx);
    spawn_archive_op(
        &ctx,
        move || {
            // Live-engine re-authorization on the worker thread
            // (P6-07/P6-12): the checked backend authorizes dest,
            // staging parent, and every source at read time;
            // denials keep `VAEL_PERMISSION_DENIED`.
            if worker_snap.fast_path {
                create_file(&resolved_dest, &sources, &opts).map_err(ArchiveWorkerError::from)
            } else {
                if opts.follow_symlinks {
                    return Err(ArchiveWorkerError::Permission("fs:read".to_owned()));
                }
                create_file_checked(
                    &resolved_dest,
                    &sources,
                    &opts,
                    &mut snap_checked_authorize(&worker_snap),
                )
                .map_err(ArchiveWorkerError::from)
            }
        },
        move |ctx, res| {
            let js_res = create_result_to_js(ctx, &dest_path, res)?;
            ok_result(ctx, js_res)
        },
    )
}

/// The native QuickJS module served for `vael:archive`.
pub(super) struct ArchiveModule;

impl ModuleDef for ArchiveModule {
    fn declare(declarations: &rquickjs::module::Declarations<'_>) -> Result<()> {
        for name in EXPORTS {
            declarations.declare(*name)?;
        }
        Ok(())
    }

    fn evaluate<'js>(ctx: &Ctx<'js>, exports: &rquickjs::module::Exports<'js>) -> Result<()> {
        super::vael::export_builtin(ctx, exports, SPECIFIER, EXPORTS, false)
    }
}
