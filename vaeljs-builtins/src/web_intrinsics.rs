//! Engine-neutral Web bootstrap sources. Embedders decide whether to install public globals.

/// Web stream constructors and the `node:stream/web` module factory.
pub const STREAM_WEB_JS: &str = include_str!("stream_web.js");

/// Named installer for the default Web and WinterCG globals.
pub const WEB_GLOBALS_JS: &str = include_str!("web_globals.js");

/// Realm-local text, URL, and WebCrypto factories. The returned installer
/// accepts private engine operations and an optional extended crypto adapter.
///
/// `url_pattern.js` is deliberately NOT part of this eager bundle (W2-4):
/// the installer fetches it through `host.urlPatternSource()` on first
/// `URLPattern` access only.
pub const WEB_PLATFORM_JS: &str = concat!(
    "(() => {\n",
    include_str!("web_platform.js"),
    include_str!("web_encoding.js"),
    include_str!("web_url.js"),
    include_str!("web_crypto.js"),
    "\n    return installWebPlatform;\n})()",
);

/// Lazily evaluated `URLPattern` factory source (`function
/// createUrlPattern(URLCtor, caps)`). Hosts expose it via a
/// `urlPatternSource()` callback that the platform installer calls on
/// first access; embedders that eval `WEB_PLATFORM_JS` without the host
/// callback simply get no `URLPattern` global.
pub const URL_PATTERN_JS: &str = include_str!("url_pattern.js");

/// Maximum UTF-8 output of a single text encode.
pub const MAX_TEXT_ENCODE_BYTES: usize = 16 * 1024 * 1024;

/// Maximum UTF-8 input of a single text decode.
pub const MAX_TEXT_DECODE_BYTES: usize = 64 * 1024 * 1024;
