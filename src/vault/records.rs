//! The credential model.

use crate::vault::error::VaultError;

/// A single credential row.
///
/// Only `origin` and `username` are stored in the clear: they are the index
/// keys the UI needs to render a list. The password and any free-form notes
/// are sealed before they reach SQLite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Credential {
    /// Stable row identifier, assigned by the store on insert.
    pub id: Option<i64>,
    /// Scheme + host of the site the credential belongs to, for example
    /// `https://accounts.example.com`.
    pub origin: String,
    /// Account name or login handle.
    pub username: String,
    /// The secret itself.
    pub password: String,
    /// Optional user-authored note, also sealed.
    pub notes: Option<String>,
    /// Unix timestamp (seconds) at which the record was created.
    pub created_at: i64,
    /// Unix timestamp (seconds) of the last modification.
    pub updated_at: i64,
}

impl Credential {
    /// Creates a credential for `origin` with the current timestamp.
    pub fn new(
        origin: impl Into<String>,
        username: impl Into<String>,
        password: impl Into<String>,
    ) -> Self {
        let now = unix_now();
        Self {
            id: None,
            origin: origin.into(),
            username: username.into(),
            password: password.into(),
            notes: None,
            created_at: now,
            updated_at: now,
        }
    }

    /// Rejects records that could not be matched back to a site.
    pub fn validate(&self) -> Result<(), VaultError> {
        if self.origin.trim().is_empty() {
            return Err(VaultError::Invalid("origin must not be empty".into()));
        }
        if self.username.trim().is_empty() {
            return Err(VaultError::Invalid("username must not be empty".into()));
        }
        Ok(())
    }

    /// Additional authenticated data for this record.
    ///
    /// Binding the ciphertext to the origin prevents a row from being moved
    /// between origins without invalidating the authentication tag.
    pub fn aad(&self) -> &[u8] {
        self.origin.as_bytes()
    }
}

/// Current wall-clock time as whole seconds since the Unix epoch.
pub fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or_default()
}
