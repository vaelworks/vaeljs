//! Engine-neutral pure-Rust async messaging core for `vael:redis`, `vael:nats`, and `vael:amqp`.
//!
//! All three protocols share a fail-closed TLS transport (`rustls` + `ring` +
//! `webpki-roots`), redacted errors, `Zeroizing` credential buffers, bounded
//! frame sizes (`16 MiB`), bounded nesting depth, and shared `Instant` deadlines.

#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod error;
mod tls;

#[cfg(feature = "amqp")]
pub mod amqp;
#[cfg(feature = "nats")]
pub mod nats;
#[cfg(feature = "redis")]
pub mod redis;

pub use error::{MessagingError, MessagingErrorKind};

/// Runtime-permission authorizer consulted before DNS resolution
/// and again on every resolved concrete IP, before any socket is
/// opened, for every dial this crate performs (initial connect,
/// Redis pool growth/replacement, subscriptions, and blocking
/// commands). Reconnect/dial paths re-consult it, so a revocation
/// landing between dials takes effect at the next dial.
///
/// Returning `Err(permission)` denies the effect with
/// [`MessagingErrorKind::PermissionDenied`]; `permission` is the
/// canonical `domain:verb` name (for example `"net:dns"` or
/// `"net:connect"`) and must never carry target values. Engine
/// bindings back this trait with the runtime permission engine
/// whenever the runtime is not on the sealed unrestricted fast
/// path, and pass it through the `connect_with_authorizer`
/// entrypoints; the plain `connect` entrypoints keep the legacy
/// no-authorizer flow for direct Rust embedders.
///
/// All three drivers dial only vetted `SocketAddr`s: the host is
/// resolved once (under the connect deadline), every candidate is
/// authorized, and only those addresses are dialed — there is no
/// second resolution, no `MOVED`/`ASK` cluster following (Redis),
/// and no cluster URL following (NATS), so there is no unmediated
/// redirect or failover dial to refuse.
pub trait MessagingNetAuthorizer: Send + Sync {
    /// Authorizes one DNS question for `host` before resolution.
    /// Literal-IP hosts never reach this hook. `tls` selects the
    /// transport detail for policy events.
    ///
    /// # Errors
    ///
    /// Returns the canonical denied permission name on veto.
    fn authorize_dns(&self, host: &str, tls: bool) -> Result<(), String>;

    /// Authorizes one connect endpoint. Called with the logical
    /// `host` and `ip == None` before resolution, and again per
    /// resolved candidate with `ip == Some(...)` before dialing.
    ///
    /// # Errors
    ///
    /// Returns the canonical denied permission name on veto.
    fn authorize_connect(
        &self,
        host: Option<&str>,
        port: u16,
        ip: Option<std::net::IpAddr>,
        tls: bool,
    ) -> Result<(), String>;
}
pub use tls::{
    MAX_FRAME_BYTES, MAX_HOST_BYTES, MAX_TLS_BLOB_BYTES, MAX_TLS_CA_CERTS, MAX_TLS_CA_TOTAL_BYTES,
    TlsClientOptions, pem_or_der_blocks, pem_or_der_blocks_zeroizing,
};
pub use zeroize::Zeroizing;

#[cfg(all(doctest, feature = "redis", feature = "nats", feature = "amqp"))]
#[doc = include_str!("../README.md")]
#[allow(missing_docs)]
mod readme_doctests {}
