//! V8/`deno_core` op adapter for `vael:template`.
//!
//! All Go `text/template` parsing, Sprig helper execution, HTML escaping,
//! layout/partial composition, and resource limits live in the engine-neutral
//! [`vaeljs_std::template`] crate. This module validates V8 arguments, converts
//! plain options and bounded JSON data without running user getters or Proxy
//! traps, stores compiled templates and template sets in `ResourceTable` under a
//! per-runtime handle cap, and returns null-prototype outcome objects to
//! [`crate::builtins`].

use std::borrow::Cow;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use deno_core::{OpState, Resource, ResourceId, op2, v8};
use vaeljs_std::template::{
    CompiledTemplate, MAX_DATA_BYTES, MAX_FUNCTION_CALLS_CEILING, MAX_ITERATIONS_CEILING,
    MAX_NESTING_DEPTH, MAX_OUTPUT_LENGTH_CEILING, MAX_SOURCE_LENGTH_CEILING, MissingValue,
    TemplateError, TemplateOptions, TemplateSet,
};

const MAX_SAFE_INTEGER_F64: f64 = 9_007_199_254_740_991.0;
const MAX_DATA_DEPTH: usize = 128;
const MAX_DATA_NODES: usize = 100_000;
const MAX_TEMPLATE_HANDLES: usize = 4096;

struct TemplateSlots(Rc<Cell<usize>>);

struct TemplateSlot(Rc<Cell<usize>>);

impl Drop for TemplateSlot {
    fn drop(&mut self) {
        self.0.set(self.0.get().saturating_sub(1));
    }
}

fn template_slots(state: &mut OpState) -> Rc<Cell<usize>> {
    if !state.has::<TemplateSlots>() {
        state.put(TemplateSlots(Rc::new(Cell::new(0))));
    }
    state.borrow::<TemplateSlots>().0.clone()
}

fn reserve_template_slot(state: &mut OpState) -> Result<TemplateSlot, BindingError> {
    let slots = template_slots(state);
    if slots.get() >= MAX_TEMPLATE_HANDLES {
        return Err(BindingError::Template(TemplateError::LimitExceeded(
            "compiled template handle count exceeds 4096".to_owned(),
        )));
    }
    slots.set(slots.get() + 1);
    Ok(TemplateSlot(slots))
}

/// Scans a template source for `env`/`expandenv` helper uses and
/// returns every env name they would read: the string argument of a
/// direct call (`{{ env "KEY" }}`, `{{ expandenv "$KEY" }}`), the
/// `$NAME`/`${NAME}` references inside an `expandenv` argument, and
/// the piped form (`{{ "KEY" | env }}`). The second return value is
/// `true` when an executable `env`/`expandenv` invocation carries a
/// dynamic (non-literal) argument that cannot be statically
/// attributed to a literal key name (`{{ env .key }}`,
/// `{{ env $var }}`, `{{ .field | env }}`) — checked renders must
/// fail closed for those instead of silently returning `""`
/// (Rev #6). Only executable template actions (`{{ ... }}`) are
/// scanned — literal text and `{{/* ... */}}` comments never count
/// as env accesses — in a single linear pass.
fn template_env_scan(source: &str) -> (Vec<String>, bool) {
    fn parse_literal(bytes: &[u8], start: usize) -> Option<(String, usize)> {
        let quote = *bytes.get(start)?;
        if quote == b'`' {
            let rest = &bytes[start + 1..];
            let end = rest.iter().position(|b| *b == b'`')?;
            let text = String::from_utf8_lossy(&rest[..end]).into_owned();
            return Some((text, start + 1 + end + 1));
        }
        if quote != b'"' {
            return None;
        }
        let mut out = String::new();
        let mut i = start + 1;
        while i < bytes.len() {
            match bytes[i] {
                b'"' => return Some((out, i + 1)),
                b'\\' => {
                    let next = *bytes.get(i + 1)?;
                    match next {
                        b'n' => out.push('\n'),
                        b't' => out.push('\t'),
                        b'r' => out.push('\r'),
                        other => out.push(other as char),
                    }
                    i += 2;
                }
                byte => {
                    let ch_len = utf8_len(byte);
                    let end = (i + ch_len).min(bytes.len());
                    out.push_str(&String::from_utf8_lossy(&bytes[i..end]));
                    i = end;
                }
            }
        }
        None
    }
    fn utf8_len(first: u8) -> usize {
        if first < 0x80 {
            1
        } else if first >= 0xF0 {
            4
        } else if first >= 0xE0 {
            3
        } else {
            2
        }
    }
    fn collect_expand_refs(text: &str, keys: &mut Vec<String>) {
        let bytes = text.as_bytes();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] != b'$' {
                i += 1;
                continue;
            }
            if bytes.get(i + 1) == Some(&b'{') {
                let Some(close) = text[i + 2..].find('}') else {
                    return;
                };
                let name = &text[i + 2..i + 2 + close];
                if !name.is_empty() {
                    keys.push(name.to_owned());
                }
                i += 2 + close + 1;
                continue;
            }
            let mut j = i + 1;
            while j < bytes.len() && (bytes[j].is_ascii_alphanumeric() || bytes[j] == b'_') {
                j += 1;
            }
            if j > i + 1 {
                keys.push(text[i + 1..j].to_owned());
            }
            i = if j == i + 1 { i + 1 } else { j };
        }
    }
    fn is_ident_start(byte: u8) -> bool {
        byte.is_ascii_alphabetic() || byte == b'_'
    }
    fn is_ident_char(byte: u8) -> bool {
        byte.is_ascii_alphanumeric() || byte == b'_'
    }
    fn push_key(word: &str, literal: String, keys: &mut Vec<String>) {
        if word == "env" {
            if !literal.is_empty() {
                keys.push(literal);
            }
        } else {
            collect_expand_refs(&literal, keys);
        }
    }

    let bytes = source.as_bytes();
    let mut keys: Vec<String> = Vec::new();
    let mut dynamic = false;
    let mut i = 0;
    while i + 1 < bytes.len() {
        if bytes[i] != b'{' || bytes[i + 1] != b'{' {
            i += 1;
            continue;
        }
        // Action start, skipping an optional trim marker and space.
        let mut j = i + 2;
        if j < bytes.len() && bytes[j] == b'-' {
            j += 1;
        }
        while j < bytes.len() && bytes[j].is_ascii_whitespace() {
            j += 1;
        }
        // Comment action `{{/* ... */}}` (trim markers tolerated).
        if j + 1 < bytes.len() && bytes[j] == b'/' && bytes[j + 1] == b'*' {
            let mut k = j + 2;
            let mut after = None;
            while k + 1 < bytes.len() {
                if bytes[k] == b'*' && bytes[k + 1] == b'/' {
                    after = Some(k + 2);
                    break;
                }
                k += 1;
            }
            let Some(mut after) = after else { break };
            while after + 1 < bytes.len() && !(bytes[after] == b'}' && bytes[after + 1] == b'}') {
                after += 1;
            }
            i = after + 2;
            continue;
        }
        // Executable action: single linear token scan to `}}`.
        // `candidate` is the last string literal seen with only
        // whitespace/`|` since it ended (the piped form).
        let mut candidate: Option<String> = None;
        let mut k = j;
        while k < bytes.len() {
            if k + 1 < bytes.len() && bytes[k] == b'}' && bytes[k + 1] == b'}' {
                k += 2;
                break;
            }
            match bytes[k] {
                b'"' | b'`' => {
                    if let Some((literal, end)) = parse_literal(bytes, k) {
                        candidate = Some(literal);
                        k = end;
                    } else {
                        k += 1;
                    }
                }
                byte if is_ident_start(byte) => {
                    let start = k;
                    while k < bytes.len() && is_ident_char(bytes[k]) {
                        k += 1;
                    }
                    let word = &source[start..k];
                    // Field access (`.env`) and variables (`$env`)
                    // are not helper calls.
                    let mut p = start;
                    while p > 0 && bytes[p - 1].is_ascii_whitespace() {
                        p -= 1;
                    }
                    let prev = if p > 0 { Some(bytes[p - 1]) } else { None };
                    if matches!(prev, Some(b'.') | Some(b'$')) {
                        candidate = None;
                    } else if word == "env" || word == "expandenv" {
                        let mut m = k;
                        while m < bytes.len() && bytes[m].is_ascii_whitespace() {
                            m += 1;
                        }
                        let mut attributed = false;
                        if m < bytes.len()
                            && (bytes[m] == b'"' || bytes[m] == b'`')
                            && let Some((literal, end)) = parse_literal(bytes, m)
                        {
                            push_key(word, literal, &mut keys);
                            k = end;
                            attributed = true;
                        }
                        if !attributed && let Some(literal) = candidate.take() {
                            push_key(word, literal, &mut keys);
                            attributed = true;
                        }
                        if !attributed {
                            // Dynamic argument: cannot be attributed
                            // to a literal key name. Checked renders
                            // fail closed on this (Rev #6).
                            dynamic = true;
                        }
                        candidate = None;
                    } else {
                        candidate = None;
                    }
                }
                b'|' => {
                    k += 1;
                }
                byte if byte.is_ascii_whitespace() => {
                    k += 1;
                }
                _ => {
                    candidate = None;
                    k += 1;
                }
            }
        }
        i = k;
    }
    (keys, dynamic)
}

/// Authorizes template `env`/`expandenv` uses against `env:read`
/// (Phase 6) and installs the filtered snapshot on `options`.
/// Fast-path and hermetic/no-Sprig renders keep the historical
/// behavior (helpers unregistered). A denied referenced name fails
/// the render before any helper runs; pure rendering is exempt.
fn apply_template_env(
    state: &OpState,
    options: &mut TemplateOptions,
    source: &str,
) -> Result<(), BindingError> {
    let perm = crate::perm_state::PermCheck::from_state(state);
    if perm.fast || options.hermetic || !options.sprig {
        return Ok(());
    }
    let (keys, dynamic) = template_env_scan(source);
    if dynamic {
        // `env`/`expandenv` with a non-literal argument cannot be
        // attributed to an authorized key: fail closed (Rev #6).
        return Err(BindingError::PermissionDenied);
    }
    if keys.is_empty() {
        return Ok(());
    }
    // Reuse the shared authorizer so the runtime's actual env
    // store (Worker vs Process) is used consistently (Rev #7).
    let allowed = authorize_template_env_keys(state, &keys)?;
    options.env = Some(std::sync::Arc::new(allowed));
    Ok(())
}

/// Authorizes `keys` against `env:read` and returns the filtered
/// candidate entries for exactly those keys. Used at compile/add time
/// and re-run on every checked render so a post-compile revocation
/// takes effect immediately (never a stale snapshot).
fn authorize_template_env_keys(
    state: &OpState,
    keys: &[String],
) -> Result<std::collections::BTreeMap<String, String>, BindingError> {
    let perm = crate::perm_state::PermCheck::from_state(state);
    #[allow(unused_mut)]
    let mut store = vaeljs_module_policy::permissions::EnvStore::Process;
    #[cfg(any(
        feature = "vael-env",
        feature = "node-compat",
        feature = "vael-ansi",
        feature = "vael-fmt"
    ))]
    {
        if state
            .try_borrow::<crate::runtime::WorkerEnvStore>()
            .is_some()
        {
            store = vaeljs_module_policy::permissions::EnvStore::Worker;
        }
    }
    for key in keys {
        let event = vaeljs_module_policy::permissions::PermissionEvent {
            id: 0,
            step: 0,
            runtime_id: 0,
            origin: "vael:template".to_owned(),
            operation: "render".to_owned(),
            mode: vaeljs_module_policy::permissions::Mode::Sync,
            phase: vaeljs_module_policy::permissions::Phase::Request,
            detail: vaeljs_module_policy::permissions::PermissionDetail::Env {
                verb: vaeljs_module_policy::permissions::EnvVerb::Read,
                key: key.clone(),
                store,
                purpose: vaeljs_module_policy::permissions::EnvPurpose::Direct,
            },
        };
        perm.engine
            .evaluate(&event)
            .map_err(|_| BindingError::PermissionDenied)?;
    }
    let entries = template_env_entries(state);
    Ok(entries
        .into_iter()
        .filter(|(key, _)| keys.iter().any(|k| k == key))
        .collect())
}

/// Fresh authorized env snapshot for the union of `sources` (set
/// renders re-authorize every tracked source on each render).
fn fresh_template_env(
    state: &OpState,
    sources: &[String],
) -> Result<std::collections::BTreeMap<String, String>, BindingError> {
    let mut keys: Vec<String> = Vec::new();
    let mut dynamic = false;
    for source in sources {
        let (source_keys, source_dynamic) = template_env_scan(source);
        keys.extend(source_keys);
        dynamic |= source_dynamic;
    }
    if dynamic {
        return Err(BindingError::PermissionDenied);
    }
    if keys.is_empty() {
        return Ok(std::collections::BTreeMap::new());
    }
    authorize_template_env_keys(state, &keys)
}

/// The runtime's candidate env entries for template helpers: the
/// worker store snapshot when installed, else the process entries
/// (callers filter through `env:read` first).
#[allow(unused_mut)]
#[allow(clippy::needless_return, reason = "cfg-gated tail variants")]
fn template_env_entries(state: &OpState) -> Vec<(String, String)> {
    let _ = state;
    #[cfg(any(
        feature = "vael-env",
        feature = "node-compat",
        feature = "vael-ansi",
        feature = "vael-fmt"
    ))]
    if let Some(store) = state.try_borrow::<crate::runtime::WorkerEnvStore>() {
        return store.entries_snapshot();
    }
    // The process-env fallback needs the std `env` module, which only
    // the `vael-env` feature enables; a template-only build falls back
    // to an empty candidate set in checked mode (never ambient env).
    #[cfg(all(not(target_arch = "wasm32"), feature = "vael-env"))]
    {
        return vaeljs_std::env::process::to_object().into_iter().collect();
    }
    #[cfg(not(all(not(target_arch = "wasm32"), feature = "vael-env")))]
    {
        Vec::new()
    }
}

#[derive(Debug)]
enum BindingError {
    Type(&'static str, &'static str),
    Range(&'static str, &'static str),
    Template(TemplateError),
    PermissionDenied,
}

impl From<TemplateError> for BindingError {
    fn from(err: TemplateError) -> Self {
        Self::Template(err)
    }
}

fn template_error_code(err: &TemplateError) -> &'static str {
    match err {
        TemplateError::Parse(_) => "PARSE",
        TemplateError::Render(_) => "RENDER",
        TemplateError::LimitExceeded(_) => "LIMIT_EXCEEDED",
        TemplateError::TemplateNotFound(_) => "TEMPLATE_NOT_FOUND",
        TemplateError::InvalidName(_) => "INVALID_NAME",
        TemplateError::InvalidData(_) => "INVALID_DATA",
        _ => "RENDER",
    }
}

struct DisallowedPrototypes {
    protos: Vec<v8::Global<v8::Value>>,
}

struct CompiledTemplateResource {
    template: CompiledTemplate,
    source: String,
    _slot: TemplateSlot,
}

impl Resource for CompiledTemplateResource {
    fn name(&self) -> Cow<'_, str> {
        "vael::template::Template".into()
    }
}

struct TemplateSetResource {
    set: RefCell<TemplateSet>,
    sources: RefCell<std::collections::BTreeMap<String, String>>,
    _slot: TemplateSlot,
}

impl Resource for TemplateSetResource {
    fn name(&self) -> Cow<'_, str> {
        "vael::template::TemplateSet".into()
    }
}

fn response<'s>(scope: &mut v8::PinScope<'s, '_>) -> v8::Local<'s, v8::Object> {
    let prototype = v8::null(scope);
    v8::Object::with_prototype_and_properties(scope, prototype.into(), &[], &[])
}

fn set<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    object: v8::Local<'s, v8::Object>,
    name: &str,
    value: v8::Local<'s, v8::Value>,
) {
    let Some(key) = v8::String::new(scope, name) else {
        return;
    };
    object.create_data_property(scope, key.into(), value);
}

fn set_string<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    object: v8::Local<'s, v8::Object>,
    name: &str,
    value: &str,
) {
    let Some(value) = v8::String::new(scope, value) else {
        return;
    };
    set(scope, object, name, value.into());
}

fn set_failure<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    object: v8::Local<'s, v8::Object>,
    error: BindingError,
) {
    set(scope, object, "ok", v8::Boolean::new(scope, false).into());
    match error {
        BindingError::Type(code, message) => {
            set_string(scope, object, "name", "TypeError");
            set_string(scope, object, "code", code);
            set_string(scope, object, "message", message);
        }
        BindingError::Range(code, message) => {
            set_string(scope, object, "name", "RangeError");
            set_string(scope, object, "code", code);
            set_string(scope, object, "message", message);
        }
        BindingError::Template(err) => {
            set_string(scope, object, "name", "TemplateError");
            set_string(scope, object, "code", template_error_code(&err));
            set_string(scope, object, "message", &err.to_string());
        }
        BindingError::PermissionDenied => {
            set_string(scope, object, "name", "Error");
            set_string(scope, object, "code", "VAEL_PERMISSION_DENIED");
            set_string(scope, object, "message", "Permission denied: env:read");
        }
    }
}

fn outcome_value<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    result: Result<v8::Local<'s, v8::Value>, BindingError>,
) -> v8::Local<'s, v8::Value> {
    let object = response(scope);
    match result {
        Ok(value) => {
            set(scope, object, "ok", v8::Boolean::new(scope, true).into());
            set(scope, object, "value", value);
        }
        Err(error) => set_failure(scope, object, error),
    }
    object.into()
}

fn outcome_unit<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    result: Result<(), BindingError>,
) -> v8::Local<'s, v8::Value> {
    let object = response(scope);
    match result {
        Ok(()) => set(scope, object, "ok", v8::Boolean::new(scope, true).into()),
        Err(error) => set_failure(scope, object, error),
    }
    object.into()
}

fn charge_data_bytes(bytes: &mut usize, add: usize) -> Result<(), BindingError> {
    let Some(next) = bytes
        .checked_add(add)
        .filter(|total| *total <= MAX_DATA_BYTES)
    else {
        return Err(BindingError::Template(TemplateError::InvalidData(format!(
            "template data cumulative string bytes exceed maximum {MAX_DATA_BYTES}"
        ))));
    };
    *bytes = next;
    Ok(())
}

/// Copies a V8 string only after its UTF-8 length fits in the data budget.
fn read_budgeted_string(
    scope: &v8::PinScope<'_, '_>,
    value: v8::Local<'_, v8::Value>,
    bytes: &mut usize,
    code: &'static str,
    type_msg: &'static str,
    surrogate_err: fn(String) -> TemplateError,
) -> Result<String, BindingError> {
    if !value.is_string() {
        return Err(BindingError::Type(code, type_msg));
    }
    let string =
        v8::Local::<v8::String>::try_from(value).map_err(|_| BindingError::Type(code, type_msg))?;
    charge_data_bytes(bytes, string.utf8_length(scope))?;
    let length = string.utf8_length(scope);
    let capacity = length
        .checked_add(4)
        .ok_or_else(|| TemplateError::LimitExceeded("string length overflow".to_owned()))?;
    let mut buffer = Vec::new();
    buffer
        .try_reserve_exact(capacity)
        .map_err(|_| TemplateError::LimitExceeded("failed to allocate string buffer".to_owned()))?;
    buffer.resize(capacity, 0);
    let written = string.write_utf8_v2(scope, &mut buffer, v8::WriteFlags::default(), None);
    buffer.truncate(written);
    String::from_utf8(buffer).map_err(|_| {
        BindingError::Template(surrogate_err(
            "string contains an unpaired UTF-16 surrogate".to_owned(),
        ))
    })
}

fn read_strict_string(
    scope: &v8::PinScope<'_, '_>,
    value: v8::Local<'_, v8::Value>,
    code: &'static str,
    type_msg: &'static str,
    surrogate_err: fn(String) -> TemplateError,
) -> Result<String, BindingError> {
    if !value.is_string() {
        return Err(BindingError::Type(code, type_msg));
    }
    let string =
        v8::Local::<v8::String>::try_from(value).map_err(|_| BindingError::Type(code, type_msg))?;
    let length = string.utf8_length(scope);
    let capacity = length
        .checked_add(4)
        .ok_or_else(|| TemplateError::LimitExceeded("string length overflow".to_owned()))?;
    let mut buffer = Vec::new();
    buffer
        .try_reserve_exact(capacity)
        .map_err(|_| TemplateError::LimitExceeded("failed to allocate string buffer".to_owned()))?;
    buffer.resize(capacity, 0);
    let written = string.write_utf8_v2(scope, &mut buffer, v8::WriteFlags::default(), None);
    buffer.truncate(written);
    String::from_utf8(buffer).map_err(|_| {
        BindingError::Template(surrogate_err(
            "string contains an unpaired UTF-16 surrogate".to_owned(),
        ))
    })
}

fn v8_string<'s>(
    scope: &mut v8::PinScope<'s, '_>,
    text: &str,
) -> Result<v8::Local<'s, v8::Value>, BindingError> {
    v8::String::new(scope, text).map(Into::into).ok_or_else(|| {
        BindingError::Template(TemplateError::Render(
            "failed to allocate JS string".to_owned(),
        ))
    })
}

fn plain_object_prototype<'s>(
    scope: &v8::PinScope<'s, '_>,
) -> Result<v8::Local<'s, v8::Value>, BindingError> {
    let object = v8::Object::new(scope);
    object.get_prototype(scope).ok_or(BindingError::Type(
        "INVALID_DATA",
        "options must be a plain object",
    ))
}

fn own_descriptor_field<'s>(
    scope: &v8::PinScope<'s, '_>,
    object: v8::Local<'s, v8::Object>,
    name: &str,
) -> Result<Option<v8::Local<'s, v8::Value>>, BindingError> {
    let Some(key) = v8::String::new(scope, name) else {
        return Err(BindingError::Type(
            "INVALID_DATA",
            "invalid property descriptor",
        ));
    };
    let key: v8::Local<'s, v8::Name> = key.into();
    match object.has_own_property(scope, key) {
        Some(true) => object
            .get(scope, key.into())
            .map(Some)
            .ok_or(BindingError::Type(
                "INVALID_DATA",
                "invalid property descriptor",
            )),
        Some(false) => Ok(None),
        None => Err(BindingError::Type(
            "INVALID_DATA",
            "invalid property descriptor",
        )),
    }
}

fn own_descriptor_boolean(
    scope: &v8::PinScope<'_, '_>,
    object: v8::Local<'_, v8::Object>,
    name: &str,
) -> Result<bool, BindingError> {
    let Some(value) = own_descriptor_field(scope, object, name)? else {
        return Err(BindingError::Type(
            "INVALID_DATA",
            "invalid property descriptor",
        ));
    };
    if !value.is_boolean() {
        return Err(BindingError::Type(
            "INVALID_DATA",
            "invalid property descriptor",
        ));
    }
    Ok(value.boolean_value(scope))
}

fn parse_options(
    scope: &v8::PinScope<'_, '_>,
    value: v8::Local<'_, v8::Value>,
) -> Result<TemplateOptions, BindingError> {
    let mut opts = TemplateOptions::default();
    if value.is_undefined() {
        return Ok(opts);
    }
    if !value.is_object() || value.is_proxy() || value.is_array() || value.is_function() {
        return Err(BindingError::Type(
            "INVALID_DATA",
            "options must be a plain object",
        ));
    }
    let object = v8::Local::<v8::Object>::try_from(value)
        .map_err(|_| BindingError::Type("INVALID_DATA", "options must be a plain object"))?;
    let Some(prototype) = object.get_prototype(scope) else {
        return Err(BindingError::Type(
            "INVALID_DATA",
            "options must be a plain object",
        ));
    };
    if !prototype.is_null() && prototype != plain_object_prototype(scope)? {
        return Err(BindingError::Type(
            "INVALID_DATA",
            "options must be a plain object",
        ));
    }

    let args = v8::GetPropertyNamesArgs {
        mode: v8::KeyCollectionMode::OwnOnly,
        property_filter: v8::PropertyFilter::ALL_PROPERTIES,
        index_filter: v8::IndexFilter::IncludeIndices,
        key_conversion: v8::KeyConversionMode::ConvertToString,
    };
    let Some(names) = object.get_own_property_names(scope, args) else {
        return Err(BindingError::Type(
            "INVALID_DATA",
            "options must be a plain object",
        ));
    };

    for index in 0..names.length() {
        let Some(name_value) = names.get_index(scope, index) else {
            return Err(BindingError::Type(
                "INVALID_DATA",
                "options must be a plain object",
            ));
        };
        if name_value.is_symbol() {
            return Err(BindingError::Type(
                "INVALID_DATA",
                "options must not contain symbol properties",
            ));
        }
        let Ok(name) = v8::Local::<v8::Name>::try_from(name_value) else {
            return Err(BindingError::Type(
                "INVALID_DATA",
                "options must be a plain object",
            ));
        };
        let Some(descriptor_value) = object.get_own_property_descriptor(scope, name) else {
            return Err(BindingError::Type(
                "INVALID_DATA",
                "options must be a plain object",
            ));
        };
        let Ok(descriptor) = v8::Local::<v8::Object>::try_from(descriptor_value) else {
            return Err(BindingError::Type(
                "INVALID_DATA",
                "options must be a plain object",
            ));
        };
        if !own_descriptor_boolean(scope, descriptor, "enumerable")? {
            return Err(BindingError::Type(
                "INVALID_DATA",
                "options must not contain non-enumerable properties",
            ));
        }
        if own_descriptor_field(scope, descriptor, "get")?.is_some()
            || own_descriptor_field(scope, descriptor, "set")?.is_some()
        {
            return Err(BindingError::Type(
                "INVALID_DATA",
                "options must not contain accessor properties",
            ));
        }
        let Ok(key_str) = v8::Local::<v8::String>::try_from(name_value) else {
            return Err(BindingError::Type(
                "INVALID_DATA",
                "options must be a plain object",
            ));
        };
        let key = key_str.to_rust_string_lossy(scope);
        let Some(field) = own_descriptor_field(scope, descriptor, "value")? else {
            return Err(BindingError::Type(
                "INVALID_DATA",
                "options must be a plain object",
            ));
        };
        match key.as_str() {
            "sprig" => opt_bool(
                scope,
                field,
                &mut opts.sprig,
                "options.sprig must be a boolean",
            )?,
            "hermetic" => opt_bool(
                scope,
                field,
                &mut opts.hermetic,
                "options.hermetic must be a boolean",
            )?,
            "htmlEscape" => opt_bool(
                scope,
                field,
                &mut opts.html_escape,
                "options.htmlEscape must be a boolean",
            )?,
            "maxSourceLength" => {
                opt_usize(
                    scope,
                    field,
                    &mut opts.max_source_length,
                    "options.maxSourceLength must be a non-negative safe integer",
                )?;
                if opts.max_source_length > MAX_SOURCE_LENGTH_CEILING {
                    return Err(BindingError::Range(
                        "INVALID_DATA",
                        "options.maxSourceLength exceeds maximum allowed limit",
                    ));
                }
            }
            "maxNestingDepth" => {
                opt_usize(
                    scope,
                    field,
                    &mut opts.max_nesting_depth,
                    "options.maxNestingDepth must be a non-negative safe integer",
                )?;
                if opts.max_nesting_depth > MAX_NESTING_DEPTH {
                    return Err(BindingError::Range(
                        "INVALID_DATA",
                        "options.maxNestingDepth exceeds maximum allowed limit",
                    ));
                }
            }
            "maxOutputLength" => {
                opt_usize(
                    scope,
                    field,
                    &mut opts.max_output_length,
                    "options.maxOutputLength must be a non-negative safe integer",
                )?;
                if opts.max_output_length > MAX_OUTPUT_LENGTH_CEILING {
                    return Err(BindingError::Range(
                        "INVALID_DATA",
                        "options.maxOutputLength exceeds maximum allowed limit",
                    ));
                }
            }
            "maxIterations" => {
                opt_usize(
                    scope,
                    field,
                    &mut opts.max_iterations,
                    "options.maxIterations must be a non-negative safe integer",
                )?;
                if opts.max_iterations > MAX_ITERATIONS_CEILING {
                    return Err(BindingError::Range(
                        "INVALID_DATA",
                        "options.maxIterations exceeds maximum allowed limit",
                    ));
                }
            }
            "maxFunctionCalls" => {
                opt_usize(
                    scope,
                    field,
                    &mut opts.max_function_calls,
                    "options.maxFunctionCalls must be a non-negative safe integer",
                )?;
                if opts.max_function_calls > MAX_FUNCTION_CALLS_CEILING {
                    return Err(BindingError::Range(
                        "INVALID_DATA",
                        "options.maxFunctionCalls exceeds maximum allowed limit",
                    ));
                }
            }
            "missingValue" => {
                // Explicit `undefined` is absent, matching ordinary JS options.
                if field.is_undefined() || field.is_null() {
                    continue;
                }
                if !field.is_string() {
                    return Err(BindingError::Type(
                        "INVALID_DATA",
                        "options.missingValue must be \"error\" or \"null\"",
                    ));
                }
                let text = v8::Local::<v8::String>::try_from(field)
                    .map_err(|_| {
                        BindingError::Type(
                            "INVALID_DATA",
                            "options.missingValue must be \"error\" or \"null\"",
                        )
                    })?
                    .to_rust_string_lossy(scope);
                opts.missing_value = match text.as_str() {
                    "error" => MissingValue::Error,
                    "null" => MissingValue::Null,
                    _ => {
                        return Err(BindingError::Type(
                            "INVALID_DATA",
                            "options.missingValue must be \"error\" or \"null\"",
                        ));
                    }
                };
            }
            _ => {
                return Err(BindingError::Type(
                    "INVALID_DATA",
                    "unknown template option",
                ));
            }
        }
    }

    Ok(opts)
}

fn opt_bool(
    scope: &v8::PinScope<'_, '_>,
    value: v8::Local<'_, v8::Value>,
    target: &mut bool,
    msg: &'static str,
) -> Result<(), BindingError> {
    if value.is_undefined() {
        return Ok(());
    }
    if !value.is_boolean() {
        return Err(BindingError::Type("INVALID_DATA", msg));
    }
    *target = value.boolean_value(scope);
    Ok(())
}

fn opt_usize(
    scope: &v8::PinScope<'_, '_>,
    value: v8::Local<'_, v8::Value>,
    target: &mut usize,
    msg: &'static str,
) -> Result<(), BindingError> {
    if value.is_undefined() {
        return Ok(());
    }
    if !value.is_number() {
        return Err(BindingError::Type("INVALID_DATA", msg));
    }
    let Some(num) = value.number_value(scope) else {
        return Err(BindingError::Type("INVALID_DATA", msg));
    };
    if !num.is_finite() || num.fract() != 0.0 || num < 0.0 || num > MAX_SAFE_INTEGER_F64 {
        return Err(BindingError::Range("INVALID_DATA", msg));
    }
    #[allow(clippy::cast_precision_loss)]
    if num > usize::MAX as f64 {
        return Err(BindingError::Range("INVALID_DATA", msg));
    }
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    {
        *target = num as usize;
    }
    Ok(())
}

fn is_disallowed_data_object(
    scope: &v8::PinScope<'_, '_>,
    state: &OpState,
    value: v8::Local<'_, v8::Value>,
) -> bool {
    if value.is_function()
        || value.is_proxy()
        || value.is_map()
        || value.is_set()
        || value.is_weak_map()
        || value.is_weak_set()
        || value.is_arguments_object()
        || value.is_generator_object()
        || value.is_module_namespace_object()
        || value.is_map_iterator()
        || value.is_set_iterator()
        || value.is_wasm_memory_object()
        || value.is_wasm_module_object()
        || value.is_external()
        || value.is_date()
        || value.is_reg_exp()
        || value.is_promise()
        || value.is_native_error()
        || value.is_array_buffer()
        || value.is_shared_array_buffer()
        || value.is_array_buffer_view()
        || value.is_symbol_object()
        || value.is_big_int_object()
        || value.is_number_object()
        || value.is_string_object()
        || value.is_boolean_object()
    {
        return true;
    }
    if let Ok(object) = v8::Local::<v8::Object>::try_from(value)
        && let Some(proto) = object.get_prototype(scope)
        && let Some(disallowed) = state.try_borrow::<DisallowedPrototypes>()
    {
        for blocked in &disallowed.protos {
            let blocked_local = v8::Local::new(scope, blocked);
            if proto == blocked_local {
                return true;
            }
        }
    }
    false
}

fn js_data_to_json<'s>(
    scope: &v8::PinScope<'s, '_>,
    state: &OpState,
    value: v8::Local<'s, v8::Value>,
) -> Result<serde_json::Value, BindingError> {
    if value.is_undefined() {
        return Ok(serde_json::Value::Object(serde_json::Map::new()));
    }
    if !value.is_object() || value.is_array() || is_disallowed_data_object(scope, state, value) {
        return Err(BindingError::Template(TemplateError::InvalidData(
            "template data must be a JSON object".to_owned(),
        )));
    }
    let mut nodes = 0usize;
    let mut bytes = 0usize;
    let mut ancestors = Vec::new();
    js_value_to_json(
        scope,
        state,
        value,
        0,
        &mut nodes,
        &mut bytes,
        &mut ancestors,
    )
}

fn js_value_to_json<'s>(
    scope: &v8::PinScope<'s, '_>,
    state: &OpState,
    value: v8::Local<'s, v8::Value>,
    depth: usize,
    nodes: &mut usize,
    bytes: &mut usize,
    ancestors: &mut Vec<v8::Local<'s, v8::Object>>,
) -> Result<serde_json::Value, BindingError> {
    if depth > MAX_DATA_DEPTH {
        return Err(BindingError::Template(TemplateError::InvalidData(format!(
            "template data nesting depth exceeds maximum {MAX_DATA_DEPTH}"
        ))));
    }
    if *nodes >= MAX_DATA_NODES {
        return Err(BindingError::Template(TemplateError::InvalidData(format!(
            "template data exceeds maximum node count {MAX_DATA_NODES}"
        ))));
    }
    *nodes += 1;

    if value.is_null() {
        return Ok(serde_json::Value::Null);
    }
    if value.is_boolean() {
        return Ok(serde_json::Value::Bool(value.boolean_value(scope)));
    }
    if value.is_number() {
        let Some(num) = value.number_value(scope) else {
            return Err(BindingError::Template(TemplateError::InvalidData(
                "invalid number in template data".to_owned(),
            )));
        };
        if !num.is_finite() {
            return Err(BindingError::Template(TemplateError::InvalidData(
                "template data must not contain NaN or Infinity".to_owned(),
            )));
        }
        if num.fract() == 0.0 && (-9_007_199_254_740_991.0..=MAX_SAFE_INTEGER_F64).contains(&num) {
            #[allow(clippy::cast_possible_truncation)]
            let int = num as i64;
            return Ok(serde_json::Value::Number(serde_json::Number::from(int)));
        }
        let number = serde_json::Number::from_f64(num).ok_or_else(|| {
            BindingError::Template(TemplateError::InvalidData(
                "invalid floating-point number in template data".to_owned(),
            ))
        })?;
        return Ok(serde_json::Value::Number(number));
    }
    if value.is_string() {
        let text = read_budgeted_string(
            scope,
            value,
            bytes,
            "INVALID_DATA",
            "template data string expected",
            TemplateError::InvalidData,
        )?;
        return Ok(serde_json::Value::String(text));
    }
    if value.is_undefined()
        || value.is_symbol()
        || value.is_big_int()
        || is_disallowed_data_object(scope, state, value)
    {
        return Err(BindingError::Template(TemplateError::InvalidData(
            "template data contains an unsupported value".to_owned(),
        )));
    }
    if value.is_array() {
        let array = v8::Local::<v8::Array>::try_from(value).map_err(|_| {
            BindingError::Template(TemplateError::InvalidData(
                "invalid array in template data".to_owned(),
            ))
        })?;
        let obj: v8::Local<'s, v8::Object> = array.into();
        if ancestors.contains(&obj) {
            return Err(BindingError::Template(TemplateError::InvalidData(
                "template data contains a circular reference".to_owned(),
            )));
        }
        let len = array.length() as usize;
        if len > MAX_DATA_NODES - *nodes {
            return Err(BindingError::Template(TemplateError::InvalidData(format!(
                "template data array length {len} exceeds maximum node budget"
            ))));
        }
        ancestors.push(obj);
        let mut out = Vec::with_capacity(len);
        for index in 0..array.length() {
            let Some(key_str) = v8::String::new(scope, &index.to_string()) else {
                ancestors.pop();
                return Err(BindingError::Template(TemplateError::InvalidData(
                    "failed to index array".to_owned(),
                )));
            };
            let key_name: v8::Local<'s, v8::Name> = key_str.into();
            match obj.get_own_property_descriptor(scope, key_name) {
                Some(desc_val) if desc_val.is_object() => {
                    let Ok(desc) = v8::Local::<v8::Object>::try_from(desc_val) else {
                        ancestors.pop();
                        return Err(BindingError::Template(TemplateError::InvalidData(
                            "invalid array element descriptor".to_owned(),
                        )));
                    };
                    if own_descriptor_field(scope, desc, "get")?.is_some()
                        || own_descriptor_field(scope, desc, "set")?.is_some()
                    {
                        ancestors.pop();
                        return Err(BindingError::Template(TemplateError::InvalidData(
                            "template data must not contain accessor properties".to_owned(),
                        )));
                    }
                    match own_descriptor_field(scope, desc, "value")? {
                        Some(elem) if !elem.is_undefined() => {
                            let converted = js_value_to_json(
                                scope,
                                state,
                                elem,
                                depth + 1,
                                nodes,
                                bytes,
                                ancestors,
                            )?;
                            out.push(converted);
                        }
                        _ => {
                            if *nodes >= MAX_DATA_NODES {
                                ancestors.pop();
                                return Err(BindingError::Template(TemplateError::InvalidData(
                                    format!(
                                        "template data exceeds maximum node count {MAX_DATA_NODES}"
                                    ),
                                )));
                            }
                            *nodes += 1;
                            out.push(serde_json::Value::Null);
                        }
                    }
                }
                _ => {
                    if *nodes >= MAX_DATA_NODES {
                        ancestors.pop();
                        return Err(BindingError::Template(TemplateError::InvalidData(format!(
                            "template data exceeds maximum node count {MAX_DATA_NODES}"
                        ))));
                    }
                    *nodes += 1;
                    out.push(serde_json::Value::Null);
                }
            }
        }
        ancestors.pop();
        return Ok(serde_json::Value::Array(out));
    }

    if value.is_object() {
        let obj = v8::Local::<v8::Object>::try_from(value).map_err(|_| {
            BindingError::Template(TemplateError::InvalidData(
                "invalid object in template data".to_owned(),
            ))
        })?;
        if ancestors.contains(&obj) {
            return Err(BindingError::Template(TemplateError::InvalidData(
                "template data contains a circular reference".to_owned(),
            )));
        }
        let args = v8::GetPropertyNamesArgs {
            mode: v8::KeyCollectionMode::OwnOnly,
            property_filter: v8::PropertyFilter::ALL_PROPERTIES,
            index_filter: v8::IndexFilter::IncludeIndices,
            key_conversion: v8::KeyConversionMode::ConvertToString,
        };
        let Some(names) = obj.get_own_property_names(scope, args) else {
            return Err(BindingError::Template(TemplateError::InvalidData(
                "failed to inspect template data properties".to_owned(),
            )));
        };
        ancestors.push(obj);
        let mut map = serde_json::Map::new();
        for index in 0..names.length() {
            let Some(name_value) = names.get_index(scope, index) else {
                ancestors.pop();
                return Err(BindingError::Template(TemplateError::InvalidData(
                    "failed to read template data property name".to_owned(),
                )));
            };
            if name_value.is_symbol() {
                continue;
            }
            let Ok(name) = v8::Local::<v8::Name>::try_from(name_value) else {
                continue;
            };
            let Some(desc_val) = obj.get_own_property_descriptor(scope, name) else {
                continue;
            };
            let Ok(desc) = v8::Local::<v8::Object>::try_from(desc_val) else {
                ancestors.pop();
                return Err(BindingError::Template(TemplateError::InvalidData(
                    "invalid property descriptor in template data".to_owned(),
                )));
            };
            if !own_descriptor_boolean(scope, desc, "enumerable")? {
                continue;
            }
            if own_descriptor_field(scope, desc, "get")?.is_some()
                || own_descriptor_field(scope, desc, "set")?.is_some()
            {
                ancestors.pop();
                return Err(BindingError::Template(TemplateError::InvalidData(
                    "template data must not contain accessor properties".to_owned(),
                )));
            }
            let Some(field) = own_descriptor_field(scope, desc, "value")? else {
                continue;
            };
            if field.is_undefined() {
                continue;
            }
            let key = read_budgeted_string(
                scope,
                name_value,
                bytes,
                "INVALID_DATA",
                "template data key must be a string",
                TemplateError::InvalidData,
            )?;
            let converted =
                js_value_to_json(scope, state, field, depth + 1, nodes, bytes, ancestors)?;
            map.insert(key, converted);
        }
        ancestors.pop();
        return Ok(serde_json::Value::Object(map));
    }

    Err(BindingError::Template(TemplateError::InvalidData(
        "template data contains an unsupported value".to_owned(),
    )))
}

#[op2(fast)]
fn op_vael_template_register_disallowed_protos(
    scope: &mut v8::PinScope<'_, '_>,
    state: &mut OpState,
    protos: v8::Local<'_, v8::Value>,
) {
    if state.try_borrow::<DisallowedPrototypes>().is_some() {
        return;
    }
    let Ok(array) = v8::Local::<v8::Array>::try_from(protos) else {
        return;
    };
    let mut globals = Vec::with_capacity(array.length() as usize);
    for index in 0..array.length() {
        if let Some(item) = array.get_index(scope, index) {
            globals.push(v8::Global::new(scope, item));
        }
    }
    state.put(DisallowedPrototypes { protos: globals });
}

#[op2]
fn op_vael_template_render<'s, 'i>(
    scope: &mut v8::PinScope<'s, 'i>,
    state: &OpState,
    source: v8::Local<'s, v8::Value>,
    data: v8::Local<'s, v8::Value>,
    options: v8::Local<'s, v8::Value>,
) -> v8::Local<'s, v8::Value> {
    let result = (|| {
        let source = read_strict_string(
            scope,
            source,
            "INVALID_DATA",
            "source must be a string",
            TemplateError::InvalidData,
        )?;
        let mut options = parse_options(scope, options)?;
        apply_template_env(state, &mut options, &source)?;
        let data = js_data_to_json(scope, state, data)?;
        let rendered = vaeljs_std::template::render(&source, &data, &options)?;
        v8_string(scope, &rendered)
    })();
    outcome_value(scope, result)
}

#[op2]
fn op_vael_template_compile<'s, 'i>(
    scope: &mut v8::PinScope<'s, 'i>,
    state: &mut OpState,
    source: v8::Local<'s, v8::Value>,
    options: v8::Local<'s, v8::Value>,
) -> v8::Local<'s, v8::Value> {
    let result = (|| {
        let source = read_strict_string(
            scope,
            source,
            "INVALID_DATA",
            "source must be a string",
            TemplateError::InvalidData,
        )?;
        let mut options = parse_options(scope, options)?;
        apply_template_env(state, &mut options, &source)?;
        let slot = reserve_template_slot(state)?;
        let compiled = match CompiledTemplate::compile(&source, &options) {
            Ok(compiled) => compiled,
            Err(err) => return Err(err.into()),
        };
        let rid = state.resource_table.add(CompiledTemplateResource {
            template: compiled,
            source,
            _slot: slot,
        });
        Ok(v8::Integer::new_from_unsigned(scope, rid).into())
    })();
    outcome_value(scope, result)
}

#[op2]
fn op_vael_template_compiled_render<'s, 'i>(
    scope: &mut v8::PinScope<'s, 'i>,
    state: &mut OpState,
    #[smi] id: ResourceId,
    data: v8::Local<'s, v8::Value>,
) -> v8::Local<'s, v8::Value> {
    let result = (|| {
        let resource = state
            .resource_table
            .get::<CompiledTemplateResource>(id)
            .map_err(|_| {
                BindingError::Template(TemplateError::Render(
                    "invalid compiled template handle".to_owned(),
                ))
            })?;
        let data = js_data_to_json(scope, state, data)?;
        // Re-authorize and refresh the env snapshot on EVERY render
        // in checked mode: recompile with a fresh authorized snapshot
        // so a post-compile revocation denies instead of serving the
        // stale pre-revocation snapshot.
        let perm = crate::perm_state::PermCheck::from_state(state);
        let rendered = if perm.fast {
            resource.template.render(&data)?
        } else {
            let mut options = resource.template.options().clone();
            options.env = None;
            apply_template_env(state, &mut options, &resource.source)?;
            CompiledTemplate::compile(&resource.source, &options)?.render(&data)?
        };
        v8_string(scope, &rendered)
    })();
    outcome_value(scope, result)
}

#[op2]
fn op_vael_template_set_create<'s, 'i>(
    scope: &mut v8::PinScope<'s, 'i>,
    state: &mut OpState,
    options: v8::Local<'s, v8::Value>,
) -> v8::Local<'s, v8::Value> {
    let result = (|| {
        let options = parse_options(scope, options)?;
        let slot = reserve_template_slot(state)?;
        let set = TemplateSet::new(options);
        let rid = state.resource_table.add(TemplateSetResource {
            set: RefCell::new(set),
            sources: RefCell::new(std::collections::BTreeMap::new()),
            _slot: slot,
        });
        Ok(v8::Integer::new_from_unsigned(scope, rid).into())
    })();
    outcome_value(scope, result)
}

#[op2]
fn op_vael_template_set_add<'s, 'i>(
    scope: &mut v8::PinScope<'s, 'i>,
    state: &mut OpState,
    #[smi] id: ResourceId,
    name: v8::Local<'s, v8::Value>,
    source: v8::Local<'s, v8::Value>,
) -> v8::Local<'s, v8::Value> {
    let result = (|| {
        let resource = state
            .resource_table
            .get::<TemplateSetResource>(id)
            .map_err(|_| {
                BindingError::Template(TemplateError::Render(
                    "invalid template set handle".to_owned(),
                ))
            })?;
        let name = read_strict_string(
            scope,
            name,
            "INVALID_NAME",
            "template name must be a string",
            TemplateError::InvalidName,
        )?;
        let source = read_strict_string(
            scope,
            source,
            "INVALID_DATA",
            "template source must be a string",
            TemplateError::InvalidData,
        )?;
        {
            let perm = crate::perm_state::PermCheck::from_state(state);
            if !perm.fast {
                let mut probe = resource.set.borrow().options().clone();
                apply_template_env(state, &mut probe, &source)?;
                if let Some(env) = probe.env.take() {
                    let entries: std::collections::BTreeMap<String, String> =
                        (*env).iter().map(|(k, v)| (k.clone(), v.clone())).collect();
                    resource.set.borrow_mut().merge_env(entries);
                }
            }
        }
        resource.set.borrow_mut().add(&name, &source)?;
        resource.sources.borrow_mut().insert(name, source);
        Ok(())
    })();
    outcome_unit(scope, result)
}

#[op2]
fn op_vael_template_set_render<'s, 'i>(
    scope: &mut v8::PinScope<'s, 'i>,
    state: &mut OpState,
    #[smi] id: ResourceId,
    name: v8::Local<'s, v8::Value>,
    data: v8::Local<'s, v8::Value>,
) -> v8::Local<'s, v8::Value> {
    let result = (|| {
        let resource = state
            .resource_table
            .get::<TemplateSetResource>(id)
            .map_err(|_| {
                BindingError::Template(TemplateError::Render(
                    "invalid template set handle".to_owned(),
                ))
            })?;
        let name = read_strict_string(
            scope,
            name,
            "INVALID_NAME",
            "template name must be a string",
            TemplateError::InvalidName,
        )?;
        let data = js_data_to_json(scope, state, data)?;
        // Re-authorize (and replace, never merge) the env snapshot on
        // every checked render from the tracked sources.
        {
            let perm = crate::perm_state::PermCheck::from_state(state);
            if !perm.fast {
                // Hermetic / no-Sprig sets never consult env
                // helpers: skip the fresh-env authorization
                // entirely instead of denying their renders
                // (Rev #6).
                let (hermetic, sprig) = {
                    let set_ref = resource.set.borrow();
                    let opts = set_ref.options();
                    (opts.hermetic, opts.sprig)
                };
                if !hermetic && sprig {
                    let sources: Vec<String> =
                        resource.sources.borrow().values().cloned().collect();
                    let fresh = fresh_template_env(state, &sources)?;
                    resource.set.borrow_mut().replace_env(fresh);
                }
            }
        }
        let rendered = resource.set.borrow().render(&name, &data)?;
        v8_string(scope, &rendered)
    })();
    outcome_value(scope, result)
}

#[op2]
fn op_vael_template_set_names<'s, 'i>(
    scope: &mut v8::PinScope<'s, 'i>,
    state: &mut OpState,
    #[smi] id: ResourceId,
) -> v8::Local<'s, v8::Value> {
    let result = (|| {
        let resource = state
            .resource_table
            .get::<TemplateSetResource>(id)
            .map_err(|_| {
                BindingError::Template(TemplateError::Render(
                    "invalid template set handle".to_owned(),
                ))
            })?;
        let names = resource.set.borrow().names();
        let mut elements = Vec::with_capacity(names.len());
        for name in &names {
            elements.push(v8_string(scope, name)?);
        }
        Ok(v8::Array::new_with_elements(scope, &elements).into())
    })();
    outcome_value(scope, result)
}

#[op2]
fn op_vael_template_escape_html<'s, 'i>(
    scope: &mut v8::PinScope<'s, 'i>,
    input: v8::Local<'s, v8::Value>,
) -> v8::Local<'s, v8::Value> {
    let result = (|| {
        let input = read_strict_string(
            scope,
            input,
            "INVALID_DATA",
            "input must be a string",
            TemplateError::InvalidData,
        )?;
        let escaped = vaeljs_std::template::escape_html(&input);
        v8_string(scope, &escaped)
    })();
    outcome_value(scope, result)
}

#[op2(fast)]
fn op_vael_template_release(state: &mut OpState, #[smi] id: ResourceId) {
    let _ = state.resource_table.take::<CompiledTemplateResource>(id);
}

#[op2(fast)]
fn op_vael_template_set_release(state: &mut OpState, #[smi] id: ResourceId) {
    let _ = state.resource_table.take::<TemplateSetResource>(id);
}

deno_core::extension!(
    vaeljs_template,
    ops = [
        op_vael_template_register_disallowed_protos,
        op_vael_template_render,
        op_vael_template_compile,
        op_vael_template_compiled_render,
        op_vael_template_set_create,
        op_vael_template_set_add,
        op_vael_template_set_render,
        op_vael_template_set_names,
        op_vael_template_escape_html,
        op_vael_template_release,
        op_vael_template_set_release,
    ],
    docs =
        "Go text/template and Sprig operations behind `Vael.getBuiltInModule(\"vael:template\")`."
);
