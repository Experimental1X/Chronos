//! Key derivation and authenticated encryption.
//!
//! * **KDF** — Argon2id (`argon2` crate) with a per-vault random salt.
//! * **AEAD** — AES-256-GCM (`aes-gcm` crate) with a fresh 96-bit nonce per
//!   seal and the record origin bound as additional authenticated data, so a
//!   ciphertext cannot be replayed against a different origin.
//!
//! Sealed payloads are laid out as `nonce || ciphertext || tag` so that a row
//! can be stored as a single opaque BLOB.

use aes_gcm::aead::{Aead, Nonce, Payload};
use aes_gcm::{Aes256Gcm, Key, KeyInit};
use argon2::{Algorithm, Argon2, Params, Version};
use zeroize::Zeroizing;

use crate::vault::error::VaultError;

/// Length of the derived AES-256 key in bytes.
pub const KEY_LEN: usize = 32;

/// Length of the AES-GCM nonce in bytes.
pub const NONCE_LEN: usize = 12;

/// Length of the AES-GCM authentication tag in bytes.
pub const TAG_LEN: usize = 16;

/// Length of the Argon2id salt in bytes.
pub const SALT_LEN: usize = 16;

/// Tunable Argon2id cost parameters.
///
/// The defaults target roughly 250 ms on a mid-range desktop CPU, which is a
/// sensible interactive unlock cost for a local keychain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KdfParams {
    /// Memory cost in kibibytes.
    pub memory_kib: u32,
    /// Number of passes over memory.
    pub time_cost: u32,
    /// Number of lanes.
    pub parallelism: u32,
}

impl Default for KdfParams {
    fn default() -> Self {
        Self {
            memory_kib: 262_144,
            time_cost: 3,
            parallelism: 1,
        }
    }
}

impl KdfParams {
    /// Builds the underlying Argon2id parameter set.
    ///
    /// Invalid combinations fall back to the library defaults rather than
    /// panicking, so a corrupted preference file can never lock the user out
    /// of their own vault.
    pub fn as_argon2(&self) -> Params {
        let output_len = Some(KEY_LEN);
        let params = Params::new(
            self.memory_kib,
            self.time_cost,
            self.parallelism,
            output_len,
        );
        params.unwrap_or_default()
    }
}

/// A 256-bit vault key.
///
/// The key material is held in a [`Zeroizing`] buffer so that it is wiped from
/// memory when dropped.
#[derive(Clone)]
pub struct VaultKey(Zeroizing<[u8; KEY_LEN]>);

impl std::fmt::Debug for VaultKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Never render key material.
        f.debug_struct("VaultKey").finish_non_exhaustive()
    }
}

impl VaultKey {
    /// Derives a vault key from a master password and salt.
    pub fn derive(
        master_password: &[u8],
        salt: &[u8],
        params: &KdfParams,
    ) -> Result<Self, VaultError> {
        let mut key = Zeroizing::new([0u8; KEY_LEN]);
        let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params.as_argon2());
        argon2.hash_password_into(master_password, salt, key.as_mut())?;
        Ok(Self(key))
    }

    /// Generates a random key, used for sessions that are already unlocked by
    /// another credential (for example a platform keystore handle).
    pub fn random() -> Result<Self, VaultError> {
        let mut key = Zeroizing::new([0u8; KEY_LEN]);
        getrandom::fill(key.as_mut())?;
        Ok(Self(key))
    }

    /// Borrows the raw key bytes.
    pub fn as_bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }

    /// Reconstructs a vault key from raw 32-byte key material (for example
    /// recovered from Windows Credential Manager + DPAPI).
    pub fn from_bytes(raw: &[u8]) -> Result<Self, VaultError> {
        let bytes: [u8; KEY_LEN] = raw
            .try_into()
            .map_err(|_| VaultError::InvalidKeyLength(KEY_LEN))?;
        Ok(Self(Zeroizing::new(bytes)))
    }

    /// Builds the AEAD cipher for this key.
    ///
    /// `Key<Aes256Gcm>` is an `Array<u8, U32>` -- the 32 byte key AES-256
    /// requires. The conversion is written with an explicit target type and
    /// goes through `TryInto`, the supported replacement for the deprecated
    /// `Array::from_slice`, so the compiler never has to infer the array
    /// size.
    fn cipher(&self) -> Result<Aes256Gcm, VaultError> {
        let key: &Key<Aes256Gcm> = self
            .as_bytes()
            .as_slice()
            .try_into()
            .map_err(|_| VaultError::InvalidKeyLength(KEY_LEN))?;

        Ok(Aes256Gcm::new(key))
    }

    /// Seals `plaintext` under this key, binding `aad` as additional
    /// authenticated data.
    ///
    /// Returns `nonce || ciphertext || tag`.
    pub fn seal(&self, plaintext: &[u8], aad: &[u8]) -> Result<Vec<u8>, VaultError> {
        let cipher = self.cipher()?;

        let mut nonce_bytes = [0u8; NONCE_LEN];
        getrandom::fill(&mut nonce_bytes)?;
        let nonce = to_nonce(&nonce_bytes)?;

        let ciphertext = cipher
            .encrypt(
                nonce,
                Payload {
                    msg: plaintext,
                    aad,
                },
            )
            .map_err(|_| VaultError::MalformedPayload)?;

        let mut sealed = Vec::with_capacity(NONCE_LEN + ciphertext.len() + TAG_LEN);
        sealed.extend_from_slice(&nonce_bytes);
        sealed.extend_from_slice(&ciphertext);
        Ok(sealed)
    }

    /// Opens a payload produced by [`VaultKey::seal`].
    pub fn open(&self, sealed: &[u8], aad: &[u8]) -> Result<Vec<u8>, VaultError> {
        if sealed.len() < NONCE_LEN + TAG_LEN {
            return Err(VaultError::MalformedPayload);
        }

        let cipher = self.cipher()?;
        let nonce = to_nonce(&sealed[..NONCE_LEN])?;
        let body = &sealed[NONCE_LEN..];

        cipher
            .decrypt(nonce, Payload { msg: body, aad })
            .map_err(|_| VaultError::Unauthenticated)
    }
}

/// Converts a byte slice into the AEAD nonce.
///
/// `Nonce<Aes256Gcm>` is an `Array<u8, U12>` -- the 96 bit nonce AES-GCM
/// requires. The target type is explicit, so the size is never inferred.
fn to_nonce(bytes: &[u8]) -> Result<&Nonce<Aes256Gcm>, VaultError> {
    bytes.try_into().map_err(|_| VaultError::MalformedPayload)
}

/// Generates a fresh salt for a new vault.
pub fn random_salt() -> Result<Vec<u8>, VaultError> {
    let mut salt = vec![0u8; SALT_LEN];
    getrandom::fill(&mut salt)?;
    Ok(salt)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seal_open_round_trips() {
        let key = VaultKey::random().expect("random key");
        let sealed = key.seal(b"hunter2", b"https://example.com").expect("seal");
        let opened = key.open(&sealed, b"https://example.com").expect("open");
        assert_eq!(opened, b"hunter2");
    }

    #[test]
    fn aad_mismatch_is_rejected() {
        let key = VaultKey::random().expect("random key");
        let sealed = key.seal(b"hunter2", b"https://example.com").expect("seal");
        assert!(matches!(
            key.open(&sealed, b"https://evil.test"),
            Err(VaultError::Unauthenticated)
        ));
    }

    #[test]
    fn truncated_payload_is_rejected() {
        let key = VaultKey::random().expect("random key");
        assert!(matches!(
            key.open(&[0u8; 4], b"aad"),
            Err(VaultError::MalformedPayload)
        ));
    }

    #[test]
    fn derived_keys_are_deterministic_for_the_same_salt() {
        let params = KdfParams::default();
        let salt = [7u8; SALT_LEN];
        let a = VaultKey::derive(b"password", &salt, &params).expect("derive a");
        let b = VaultKey::derive(b"password", &salt, &params).expect("derive b");
        assert_eq!(a.as_bytes(), b.as_bytes());
    }
}
