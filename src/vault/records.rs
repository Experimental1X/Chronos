//! The credential, passkey, payment card, email alias, and encrypted export models.

use serde::{Deserialize, Serialize};

use crate::vault::error::VaultError;

/// A single credential row.
///
/// Only `origin` and `username` are stored in the clear: they are the index
/// keys the UI needs to render a list. The password and any free-form notes
/// are sealed before they reach SQLite.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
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

/// Local WebAuthn / Windows Hello passkey record stored encrypted inside the vault.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PasskeyRecord {
    pub id: String,
    pub rp_id: String,
    pub username: String,
    pub display_name: String,
    pub credential_id_hex: String,
    pub windows_hello_backed: bool,
    pub created_at: i64,
}

/// Local encrypted payment card stored inside the Argon2id + AES-256-GCM vault.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PaymentCard {
    pub id: String,
    pub label: String,
    pub cardholder: String,
    pub number: String,
    pub exp_month: String,
    pub exp_year: String,
    pub cvc: String,
}

impl PaymentCard {
    /// Returns a masked summary such as `•••• 4242`.
    pub fn masked_number(&self) -> String {
        let digits: String = self.number.chars().filter(|c| c.is_ascii_digit()).collect();
        if digits.len() >= 4 {
            format!("•••• {}", &digits[digits.len() - 4..])
        } else {
            "••••".to_owned()
        }
    }
}

/// Local Hide My Email `+alias` record generated and tracked offline inside the vault.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EmailAlias {
    pub id: String,
    pub site: String,
    pub alias: String,
    pub note: String,
    pub active: bool,
    pub created_at: i64,
}

/// Supplementary encrypted vault records sealed alongside `vault.sqlite`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct VaultExtras {
    pub passkeys: Vec<PasskeyRecord>,
    pub payment_cards: Vec<PaymentCard>,
    pub email_aliases: Vec<EmailAlias>,
}

/// Portable encrypted `.navi-vault` export/import payload.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VaultExportBundle {
    pub version: u32,
    pub exported_at: i64,
    pub credentials: Vec<Credential>,
    #[serde(default)]
    pub extras: VaultExtras,
}

/// Current wall-clock time as whole seconds since the Unix epoch.
pub fn unix_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or_default()
}
