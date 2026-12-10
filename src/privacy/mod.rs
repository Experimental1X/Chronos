//! Built-in privacy protection for Chronos Navi.
//!
//! Combines a Rust EasyList / EasyPrivacy ruleset matcher with HTTPS-Only URL
//! upgrading and a thread-safe per-site Privacy Report ledger.

pub mod blocker;

#[allow(unused_imports)]
pub use blocker::{
    BlockCategory, BlockDecision, BlockedEvent, PrivacyBlocker, PrivacyLedger, SitePrivacyReport,
    extract_host, upgrade_to_https,
};
