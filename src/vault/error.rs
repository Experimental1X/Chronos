//! Error type shared by every vault subsystem.

use thiserror::Error;

/// Failures raised by the encrypted credential store.
#[derive(Debug, Error)]
pub enum VaultError {
    /// Argon2id rejected the supplied parameters or password material.
    #[error("key derivation failed: {0}")]
    KeyDerivation(#[from] argon2::Error),

    /// The OS random number generator was unavailable.
    #[error("secure randomness unavailable: {0}")]
    Randomness(#[from] getrandom::Error),

    /// The encrypted blob was too short to contain a nonce and tag.
    #[error("encrypted payload is malformed")]
    MalformedPayload,

    /// The sealed payload failed authenticated decryption.
    ///
    /// This is the expected outcome for a wrong master password, or for a
    /// tampered database file.
    #[error("decryption failed: authentication tag mismatch")]
    Unauthenticated,

    /// SQLite rejected the statement or the row could not be bound.
    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),

    /// Filesystem failure while opening or creating the vault.
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    /// A record violated a domain invariant.
    #[error("invalid credential: {0}")]
    Invalid(String),

    /// The key material did not have the expected length.
    #[error("the vault key must be {0} bytes")]
    InvalidKeyLength(usize),
}
