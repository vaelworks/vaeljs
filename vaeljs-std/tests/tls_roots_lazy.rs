//! W3-1: `init_global_lazy` in the default bundled mode latches the
//! bundled-only intent, so a later extra-CA environment mutation does
//! not change (or warn about) the lazily resolved store. This lives
//! in its own test binary/process because the `tls_roots` module is
//! `#[forbid(unsafe_code)]`, and edition-2024 `env::set_var` is
//! `unsafe`; a fresh process also starts with an uninstalled global
//! store, which the latch assertion depends on.

use vaeljs_std::tls_roots::{CaConfig, CaStoreMode, bundled_certs, global_roots, init_global_lazy};

#[test]
#[allow(unsafe_code)]
fn tls_roots_lazy_bundled_only_latches_past_later_extra_ca_env() {
    for name in [
        "VAEL_EXTRA_CA_CERTS",
        "NODE_EXTRA_CA_CERTS",
        "SSL_CERT_FILE",
    ] {
        // SAFETY: this binary contains only this test, so no other
        // thread concurrently reads these variables.
        unsafe { std::env::remove_var(name) };
    }
    let pending = init_global_lazy(CaConfig::default()).expect("lazy init");
    assert!(pending.is_none(), "default bundled mode must stay lazy");
    // SAFETY: see the removal above.
    unsafe { std::env::set_var("VAEL_EXTRA_CA_CERTS", "/nonexistent") };
    let roots = global_roots();
    assert!(roots.is_default_bundled());
    assert_eq!(roots.mode(), CaStoreMode::Bundled);
    assert_eq!(roots.certs().len(), bundled_certs().len());
    assert!(roots.warnings().is_empty(), "{:?}", roots.warnings());
    // SAFETY: see the removal above.
    unsafe { std::env::remove_var("VAEL_EXTRA_CA_CERTS") };
}
