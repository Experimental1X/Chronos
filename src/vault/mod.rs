//! Local, offline-first credential storage for Chronos Navi.
//!
//! This module is the deliberate replacement for iCloud Keychain: no
//! credential ever leaves the machine. Records live in a SQLite database, and
//! every secret column is sealed with AES-256-GCM under a key derived from the
//! user's master password with Argon2id.
//!
//! Layering:
//!
//! | Layer | Module | Responsibility |
//! |-------|--------|----------------|
//! | Policy | [`policy`] | Detects Apple-cloud endpoints and reroutes them offline |
//! | Crypto | [`crypto`] | Argon2id KDF + AES-256-GCM sealing |
//! | Records | [`records`] | Credential model and validation |
//! | Schema | [`schema`] | DDL and forward-only migrations |
//! | Store | [`store`] | Encrypted CRUD over SQLite |
//! | Session | [`session`] | Argon2id + DPAPI + Windows Hello vault controller |

pub mod crypto;
pub mod error;
pub mod policy;
pub mod records;
pub mod schema;
pub mod session;
pub mod store;

#[allow(unused_imports)]
pub use crate::vault::crypto::{KdfParams, VaultKey};
#[allow(unused_imports)]
pub use crate::vault::error::VaultError;
#[allow(unused_imports)]
pub use crate::vault::records::Credential;
#[allow(unused_imports)]
pub use crate::vault::session::{VaultManager, VaultStatus, normalize_origin};
#[allow(unused_imports)]
pub use crate::vault::store::VaultStore;
