//! Thread-safe encrypted vault session connecting Argon2id + AES-256-GCM
//! SQLite storage to Windows DPAPI, Credential Manager, and Windows Hello.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::error::{AppError, AppResult};
use crate::platform::security::{
    HelloAvailability, VAULT_CREDENTIAL_TARGET, check_windows_hello_availability,
    delete_credential_blob, dpapi_protect, dpapi_unprotect, read_credential_blob,
    request_windows_hello_consent, write_credential_blob,
};
use crate::vault::crypto::{KdfParams, SALT_LEN, VaultKey};
use crate::vault::error::VaultError;
use crate::vault::records::{
    Credential, EmailAlias, PasskeyRecord, PaymentCard, VaultExportBundle, VaultExtras, unix_now,
};
use crate::vault::store::VaultStore;

const META_MAGIC: &[u8; 8] = b"CNVAULT1";
const CANARY_PLAINTEXT: &[u8] = b"chronos-navi-vault-canary-v1";
const CANARY_AAD: &[u8] = b"chronos-navi://vault-meta";
const EXTRAS_AAD: &[u8] = b"chronos-navi://vault-extras-v1";
const EXPORT_MAGIC: &[u8; 9] = b"CNEXPORT1";
const EXPORT_AAD: &[u8] = b"chronos-navi://export-v1";

/// Snapshot of the vault's lock state for the Settings UI and top-bar popovers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VaultStatus {
    /// No master password has been configured yet.
    Uninitialized,
    /// Vault metadata exists on disk and requires password or Windows Hello.
    Locked {
        hello_enrolled: bool,
        hello_available: bool,
    },
    /// Vault is unlocked in memory and ready for autofill and editing.
    Unlocked {
        entry_count: usize,
        hello_enrolled: bool,
        hello_available: bool,
    },
}

struct VaultMeta {
    hello_enrolled: bool,
    salt: [u8; SALT_LEN],
    canary: Vec<u8>,
}

struct UnlockedState {
    store: VaultStore,
    key: VaultKey,
}

struct VaultInner {
    db_path: PathBuf,
    meta_path: PathBuf,
    extras_path: PathBuf,
    cred_target: String,
    unlocked: Option<UnlockedState>,
}

/// Shareable handle to the encrypted local credential vault.
#[derive(Clone)]
pub struct VaultManager {
    inner: Arc<Mutex<VaultInner>>,
}

impl std::fmt::Debug for VaultManager {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("VaultManager").finish_non_exhaustive()
    }
}

impl VaultManager {
    /// Creates a vault manager storing `vault.sqlite` and `vault.meta` inside `dir`.
    pub fn new(user_data_dir: &Path) -> Self {
        Self::with_target(user_data_dir, VAULT_CREDENTIAL_TARGET)
    }

    fn with_target(dir: &Path, cred_target: &str) -> Self {
        Self {
            inner: Arc::new(Mutex::new(VaultInner {
                db_path: dir.join("vault.sqlite"),
                meta_path: dir.join("vault.meta"),
                extras_path: dir.join("vault_extras.enc"),
                cred_target: cred_target.to_owned(),
                unlocked: None,
            })),
        }
    }

    /// Returns the current status without prompting for credentials.
    pub fn status(&self) -> VaultStatus {
        let hello_available = crate::platform::security::cached_windows_hello_availability()
            == HelloAvailability::Available;
        let Ok(guard) = self.inner.lock() else {
            return VaultStatus::Uninitialized;
        };
        if let Some(state) = &guard.unlocked {
            let entry_count = state.store.list_all().map(|v| v.len()).unwrap_or(0);
            let hello_enrolled = read_meta(&guard.meta_path)
                .map(|m| m.hello_enrolled)
                .unwrap_or(false);
            return VaultStatus::Unlocked {
                entry_count,
                hello_enrolled,
                hello_available,
            };
        }

        match read_meta(&guard.meta_path) {
            Some(meta) => VaultStatus::Locked {
                hello_enrolled: meta.hello_enrolled,
                hello_available,
            },
            None => VaultStatus::Uninitialized,
        }
    }

    /// Returns `true` when credentials can currently be queried and autofilled.
    pub fn is_unlocked(&self) -> bool {
        self.inner
            .lock()
            .map(|g| g.unlocked.is_some())
            .unwrap_or(false)
    }

    /// Initializes a brand-new encrypted vault protected by `master_password`.
    pub fn setup_vault(&self, master_password: &str, enroll_hello: bool) -> AppResult<VaultStatus> {
        if master_password.trim().is_empty() {
            return Err(AppError::Vault(VaultError::Invalid(
                "master password cannot be empty".into(),
            )));
        }

        let mut salt = [0u8; SALT_LEN];
        getrandom::fill(&mut salt).map_err(VaultError::from)?;
        let key = VaultKey::derive(master_password.as_bytes(), &salt, &KdfParams::default())?;
        let canary = key.seal(CANARY_PLAINTEXT, CANARY_AAD)?;

        let mut guard = self
            .inner
            .lock()
            .map_err(|_| AppError::Ui("vault mutex poisoned".into()))?;

        let enrolled = if enroll_hello {
            enroll_key_in_windows_credential_manager(&guard.cred_target, &key).is_ok()
        } else {
            false
        };

        let meta = VaultMeta {
            hello_enrolled: enrolled,
            salt,
            canary,
        };
        write_meta(&guard.meta_path, &meta)?;
        let store = VaultStore::open(&guard.db_path, key.clone())?;
        guard.unlocked = Some(UnlockedState { store, key });
        drop(guard);

        Ok(self.status())
    }

    /// Unlocks an existing vault with `master_password`.
    pub fn unlock_with_password(&self, master_password: &str) -> AppResult<VaultStatus> {
        let mut guard = self
            .inner
            .lock()
            .map_err(|_| AppError::Ui("vault mutex poisoned".into()))?;
        let meta = read_meta(&guard.meta_path).ok_or_else(|| {
            AppError::Vault(VaultError::Invalid("vault is not initialized".into()))
        })?;

        let key = VaultKey::derive(
            master_password.as_bytes(),
            &meta.salt,
            &KdfParams::default(),
        )?;
        let plain = key.open(&meta.canary, CANARY_AAD)?;
        if plain.as_slice() != CANARY_PLAINTEXT {
            return Err(AppError::Vault(VaultError::Unauthenticated));
        }

        let store = VaultStore::open(&guard.db_path, key.clone())?;
        guard.unlocked = Some(UnlockedState { store, key });
        drop(guard);

        Ok(self.status())
    }

    /// Prompts Windows Hello and unlocks the vault using the DPAPI-wrapped key
    /// stored in Windows Credential Manager.
    pub fn unlock_with_hello(&self, owner_hwnd: Option<isize>) -> AppResult<VaultStatus> {
        let (cred_target, meta) = {
            let guard = self
                .inner
                .lock()
                .map_err(|_| AppError::Ui("vault mutex poisoned".into()))?;
            let meta = read_meta(&guard.meta_path).ok_or_else(|| {
                AppError::Vault(VaultError::Invalid("vault is not initialized".into()))
            })?;
            if !meta.hello_enrolled {
                return Err(AppError::Vault(VaultError::Invalid(
                    "Windows Hello unlock is not enabled for this vault".into(),
                )));
            }
            (guard.cred_target.clone(), meta)
        };

        request_windows_hello_consent(
            "Verify your identity to unlock Chronos Navi Passwords",
            owner_hwnd,
        )
        .map_err(AppError::Ui)?;

        let sealed_blob = read_credential_blob(&cred_target).map_err(AppError::Ui)?;
        let raw_key = dpapi_unprotect(&sealed_blob).map_err(AppError::Ui)?;
        let key = VaultKey::from_bytes(&raw_key)?;

        let plain = key.open(&meta.canary, CANARY_AAD)?;
        if plain.as_slice() != CANARY_PLAINTEXT {
            return Err(AppError::Vault(VaultError::Unauthenticated));
        }

        let mut guard = self
            .inner
            .lock()
            .map_err(|_| AppError::Ui("vault mutex poisoned".into()))?;
        let store = VaultStore::open(&guard.db_path, key.clone())?;
        guard.unlocked = Some(UnlockedState { store, key });
        drop(guard);

        Ok(self.status())
    }

    /// Enables or disables Windows Hello biometric unlock while the vault is unlocked.
    pub fn set_hello_enabled(&self, enabled: bool) -> AppResult<VaultStatus> {
        let guard = self
            .inner
            .lock()
            .map_err(|_| AppError::Ui("vault mutex poisoned".into()))?;
        let state = guard
            .unlocked
            .as_ref()
            .ok_or_else(|| AppError::Vault(VaultError::Invalid("unlock vault first".into())))?;
        let mut meta = read_meta(&guard.meta_path)
            .ok_or_else(|| AppError::Vault(VaultError::Invalid("vault metadata missing".into())))?;

        if enabled {
            enroll_key_in_windows_credential_manager(&guard.cred_target, &state.key)
                .map_err(AppError::Ui)?;
            meta.hello_enrolled = true;
        } else {
            delete_credential_blob(&guard.cred_target);
            meta.hello_enrolled = false;
        }
        write_meta(&guard.meta_path, &meta)?;
        drop(guard);

        Ok(self.status())
    }

    /// Locks the vault and drops the in-memory `VaultKey` (zeroized on drop).
    pub fn lock(&self) {
        if let Ok(mut guard) = self.inner.lock() {
            guard.unlocked = None;
        }
    }

    /// Returns all decrypted credentials when unlocked.
    pub fn list_entries(&self) -> AppResult<Vec<Credential>> {
        let guard = self
            .inner
            .lock()
            .map_err(|_| AppError::Ui("vault mutex poisoned".into()))?;
        let state = guard
            .unlocked
            .as_ref()
            .ok_or_else(|| AppError::Vault(VaultError::Invalid("vault is locked".into())))?;
        Ok(state.store.list_all()?)
    }

    /// Finds credentials matching `url` (normalizes `https://host` or raw host).
    pub fn find_for_url(&self, url: &str) -> AppResult<Vec<Credential>> {
        let guard = self
            .inner
            .lock()
            .map_err(|_| AppError::Ui("vault mutex poisoned".into()))?;
        let state = guard
            .unlocked
            .as_ref()
            .ok_or_else(|| AppError::Vault(VaultError::Invalid("vault is locked".into())))?;
        let target_origin = normalize_origin(url);
        let mut matches = state.store.find_by_origin(&target_origin)?;
        if matches.is_empty()
            && let Some(host) = extract_host_part(&target_origin)
        {
            for cred in state.store.list_all()? {
                if extract_host_part(&cred.origin).as_deref() == Some(host.as_str()) {
                    matches.push(cred);
                }
            }
        }
        Ok(matches)
    }

    /// Inserts or updates a credential entry in the encrypted SQLite store.
    pub fn save_entry(
        &self,
        id: Option<i64>,
        origin: &str,
        username: &str,
        password: &str,
        notes: Option<&str>,
    ) -> AppResult<i64> {
        let guard = self
            .inner
            .lock()
            .map_err(|_| AppError::Ui("vault mutex poisoned".into()))?;
        let state = guard
            .unlocked
            .as_ref()
            .ok_or_else(|| AppError::Vault(VaultError::Invalid("vault is locked".into())))?;
        let norm_origin = normalize_origin(origin);
        let mut cred = Credential::new(norm_origin, username.trim(), password);
        cred.notes = notes.map(|n| n.trim().to_owned()).filter(|n| !n.is_empty());

        if let Some(old_id) = id {
            let _ = state.store.delete(old_id);
        }
        Ok(state.store.upsert(&mut cred)?)
    }

    /// Deletes a credential row by id.
    pub fn delete_entry(&self, id: i64) -> AppResult<()> {
        let guard = self
            .inner
            .lock()
            .map_err(|_| AppError::Ui("vault mutex poisoned".into()))?;
        let state = guard
            .unlocked
            .as_ref()
            .ok_or_else(|| AppError::Vault(VaultError::Invalid("vault is locked".into())))?;
        state.store.delete(id)?;
        Ok(())
    }

    /// Returns all locally stored WebAuthn / Windows Hello passkeys when unlocked.
    pub fn list_passkeys(&self) -> AppResult<Vec<PasskeyRecord>> {
        let extras = self.read_extras_unlocked()?;
        Ok(extras.passkeys)
    }

    /// Registers a local WebAuthn / Windows Hello passkey inside the encrypted vault.
    pub fn enroll_passkey(
        &self,
        rp_id: &str,
        username: &str,
        display_name: &str,
        require_hello: bool,
        owner_hwnd: Option<isize>,
    ) -> AppResult<PasskeyRecord> {
        let clean_rp = normalize_host_or_rp(rp_id);
        let clean_user = username.trim().to_owned();
        if clean_rp.is_empty() || clean_user.is_empty() {
            return Err(AppError::Vault(VaultError::Invalid(
                "site domain and username are required for passkey".into(),
            )));
        }

        let hello_available = check_windows_hello_availability() == HelloAvailability::Available;
        let hello_backed = if require_hello && hello_available {
            request_windows_hello_consent(
                &format!("Create passkey for {clean_rp} ({clean_user})"),
                owner_hwnd,
            )
            .map_err(AppError::Ui)?;
            true
        } else {
            false
        };

        let record = PasskeyRecord {
            id: random_hex(8)?,
            rp_id: clean_rp,
            username: clean_user.clone(),
            display_name: if display_name.trim().is_empty() {
                clean_user
            } else {
                display_name.trim().to_owned()
            },
            credential_id_hex: random_hex(24)?,
            windows_hello_backed: hello_backed,
            created_at: unix_now(),
        };

        self.mutate_extras_unlocked(|extras| {
            extras.passkeys.push(record.clone());
        })?;
        Ok(record)
    }

    /// Deletes a stored passkey by id.
    pub fn delete_passkey(&self, id: &str) -> AppResult<()> {
        self.mutate_extras_unlocked(|extras| {
            extras.passkeys.retain(|p| p.id != id);
        })
    }

    /// Returns all locally stored encrypted payment cards when unlocked.
    pub fn list_payment_cards(&self) -> AppResult<Vec<PaymentCard>> {
        let extras = self.read_extras_unlocked()?;
        Ok(extras.payment_cards)
    }

    /// Saves a local encrypted payment card inside the vault.
    pub fn save_payment_card(
        &self,
        label: &str,
        cardholder: &str,
        number: &str,
        exp_month: &str,
        exp_year: &str,
        cvc: &str,
    ) -> AppResult<PaymentCard> {
        let digits: String = number.chars().filter(|c| c.is_ascii_digit()).collect();
        if digits.len() < 12 {
            return Err(AppError::Vault(VaultError::Invalid(
                "card number must contain at least 12 digits".into(),
            )));
        }
        let clean_holder = cardholder.trim().to_owned();
        if clean_holder.is_empty() {
            return Err(AppError::Vault(VaultError::Invalid(
                "cardholder name is required".into(),
            )));
        }
        let clean_label = if label.trim().is_empty() {
            format!("Card •••• {}", &digits[digits.len() - 4..])
        } else {
            label.trim().to_owned()
        };
        let card = PaymentCard {
            id: random_hex(8)?,
            label: clean_label,
            cardholder: clean_holder,
            number: digits,
            exp_month: exp_month.trim().to_owned(),
            exp_year: exp_year.trim().to_owned(),
            cvc: cvc.trim().to_owned(),
        };
        self.mutate_extras_unlocked(|extras| {
            extras.payment_cards.push(card.clone());
        })?;
        Ok(card)
    }

    /// Deletes a stored payment card by id.
    pub fn delete_payment_card(&self, id: &str) -> AppResult<()> {
        self.mutate_extras_unlocked(|extras| {
            extras.payment_cards.retain(|c| c.id != id);
        })
    }

    /// Returns all locally tracked Hide My Email `+alias` records when unlocked.
    pub fn list_email_aliases(&self) -> AppResult<Vec<EmailAlias>> {
        let extras = self.read_extras_unlocked()?;
        Ok(extras.email_aliases)
    }

    /// Generates a 100% local `+alias` email label and tracks it in the encrypted vault.
    pub fn generate_email_alias(
        &self,
        base_email: &str,
        site: &str,
        note: &str,
    ) -> AppResult<EmailAlias> {
        let trimmed = base_email.trim();
        let Some((local_part, domain_part)) = trimmed.split_once('@') else {
            return Err(AppError::Vault(VaultError::Invalid(
                "enter a valid base email (e.g. you@example.com)".into(),
            )));
        };
        if local_part.is_empty() || !domain_part.contains('.') {
            return Err(AppError::Vault(VaultError::Invalid(
                "enter a valid base email (e.g. you@example.com)".into(),
            )));
        }
        let clean_local = local_part.split('+').next().unwrap_or(local_part);
        let slug: String = site
            .trim()
            .to_ascii_lowercase()
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .take(14)
            .collect();
        let suffix = random_hex(2)?;
        let tag = if slug.is_empty() {
            format!("navi-{suffix}")
        } else {
            format!("{slug}-{suffix}")
        };
        let alias_addr = format!("{clean_local}+{tag}@{}", domain_part.to_ascii_lowercase());
        let record = EmailAlias {
            id: random_hex(8)?,
            site: if site.trim().is_empty() {
                "General".to_owned()
            } else {
                site.trim().to_owned()
            },
            alias: alias_addr,
            note: note.trim().to_owned(),
            active: true,
            created_at: unix_now(),
        };
        self.mutate_extras_unlocked(|extras| {
            extras.email_aliases.insert(0, record.clone());
        })?;
        Ok(record)
    }

    /// Toggles whether a local email alias is marked active.
    pub fn toggle_email_alias(&self, id: &str, active: bool) -> AppResult<()> {
        self.mutate_extras_unlocked(|extras| {
            if let Some(entry) = extras.email_aliases.iter_mut().find(|a| a.id == id) {
                entry.active = active;
            }
        })
    }

    /// Deletes a tracked local email alias by id.
    pub fn delete_email_alias(&self, id: &str) -> AppResult<()> {
        self.mutate_extras_unlocked(|extras| {
            extras.email_aliases.retain(|a| a.id != id);
        })
    }

    /// Exports all passwords, passkeys, payment cards, and email aliases into a
    /// portable Argon2id + AES-256-GCM encrypted `.navi-vault` file.
    pub fn export_encrypted_vault(
        &self,
        export_path: &Path,
        passphrase: &str,
    ) -> AppResult<(PathBuf, usize)> {
        if passphrase.len() < 4 {
            return Err(AppError::Vault(VaultError::Invalid(
                "export passphrase must be at least 4 characters".into(),
            )));
        }
        let guard = self
            .inner
            .lock()
            .map_err(|_| AppError::Ui("vault mutex poisoned".into()))?;
        let state = guard
            .unlocked
            .as_ref()
            .ok_or_else(|| AppError::Vault(VaultError::Invalid("unlock vault first".into())))?;
        let credentials = state.store.list_all()?;
        let extras = read_extras_file(&guard.extras_path, &state.key)?;
        drop(guard);

        let total_items = credentials.len()
            + extras.passkeys.len()
            + extras.payment_cards.len()
            + extras.email_aliases.len();

        let bundle = VaultExportBundle {
            version: 1,
            exported_at: unix_now(),
            credentials,
            extras,
        };
        let plain = serde_json::to_vec(&bundle)
            .map_err(|e| AppError::Vault(VaultError::Invalid(e.to_string())))?;

        let mut salt = [0u8; SALT_LEN];
        getrandom::fill(&mut salt).map_err(VaultError::from)?;
        let export_key = VaultKey::derive(passphrase.as_bytes(), &salt, &KdfParams::default())?;
        let sealed = export_key.seal(&plain, EXPORT_AAD)?;

        if let Some(parent) = export_path.parent() {
            std::fs::create_dir_all(parent).map_err(VaultError::from)?;
        }
        let mut out = Vec::with_capacity(EXPORT_MAGIC.len() + SALT_LEN + sealed.len());
        out.extend_from_slice(EXPORT_MAGIC);
        out.extend_from_slice(&salt);
        out.extend_from_slice(&sealed);
        std::fs::write(export_path, out).map_err(VaultError::from)?;

        Ok((export_path.to_path_buf(), total_items))
    }

    /// Decrypts a `.navi-vault` backup file and merges credentials, passkeys,
    /// payment cards, and email aliases into the currently unlocked vault.
    pub fn import_encrypted_vault(
        &self,
        import_path: &Path,
        passphrase: &str,
    ) -> AppResult<(usize, usize)> {
        let bytes = std::fs::read(import_path).map_err(VaultError::from)?;
        let header_len = EXPORT_MAGIC.len() + SALT_LEN;
        if bytes.len() <= header_len || &bytes[..EXPORT_MAGIC.len()] != EXPORT_MAGIC {
            return Err(AppError::Vault(VaultError::Invalid(
                "not a valid .navi-vault encrypted backup".into(),
            )));
        }
        let mut salt = [0u8; SALT_LEN];
        salt.copy_from_slice(&bytes[EXPORT_MAGIC.len()..header_len]);
        let import_key = VaultKey::derive(passphrase.as_bytes(), &salt, &KdfParams::default())?;
        let plain = import_key.open(&bytes[header_len..], EXPORT_AAD)?;
        let bundle: VaultExportBundle = serde_json::from_slice(&plain)
            .map_err(|e| AppError::Vault(VaultError::Invalid(e.to_string())))?;

        let guard = self
            .inner
            .lock()
            .map_err(|_| AppError::Ui("vault mutex poisoned".into()))?;
        let state = guard
            .unlocked
            .as_ref()
            .ok_or_else(|| AppError::Vault(VaultError::Invalid("unlock vault first".into())))?;

        let mut imported_creds = 0usize;
        for mut cred in bundle.credentials {
            cred.id = None;
            if state.store.upsert(&mut cred).is_ok() {
                imported_creds += 1;
            }
        }

        let mut extras = read_extras_file(&guard.extras_path, &state.key)?;
        let mut imported_extras = 0usize;
        for pk in bundle.extras.passkeys {
            if !extras.passkeys.iter().any(|existing| existing.id == pk.id) {
                extras.passkeys.push(pk);
                imported_extras += 1;
            }
        }
        for card in bundle.extras.payment_cards {
            if !extras
                .payment_cards
                .iter()
                .any(|existing| existing.id == card.id)
            {
                extras.payment_cards.push(card);
                imported_extras += 1;
            }
        }
        for alias in bundle.extras.email_aliases {
            if !extras
                .email_aliases
                .iter()
                .any(|existing| existing.id == alias.id)
            {
                extras.email_aliases.push(alias);
                imported_extras += 1;
            }
        }
        write_extras_file(&guard.extras_path, &state.key, &extras)?;
        Ok((imported_creds, imported_extras))
    }

    fn read_extras_unlocked(&self) -> AppResult<VaultExtras> {
        let guard = self
            .inner
            .lock()
            .map_err(|_| AppError::Ui("vault mutex poisoned".into()))?;
        let state = guard
            .unlocked
            .as_ref()
            .ok_or_else(|| AppError::Vault(VaultError::Invalid("vault is locked".into())))?;
        Ok(read_extras_file(&guard.extras_path, &state.key)?)
    }

    fn mutate_extras_unlocked<F: FnOnce(&mut VaultExtras)>(&self, edit: F) -> AppResult<()> {
        let guard = self
            .inner
            .lock()
            .map_err(|_| AppError::Ui("vault mutex poisoned".into()))?;
        let state = guard
            .unlocked
            .as_ref()
            .ok_or_else(|| AppError::Vault(VaultError::Invalid("vault is locked".into())))?;
        let mut extras = read_extras_file(&guard.extras_path, &state.key)?;
        edit(&mut extras);
        write_extras_file(&guard.extras_path, &state.key, &extras)?;
        Ok(())
    }
}

/// Normalizes a site input (`"github.com"`, `"https://github.com/login"`) into a
/// clean `scheme://authority` origin key for the password vault.
pub fn normalize_origin(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let with_scheme = if trimmed.contains("://") {
        trimmed.to_owned()
    } else {
        format!("https://{trimmed}")
    };
    let Some((scheme, rest)) = with_scheme.split_once("://") else {
        return with_scheme;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    format!(
        "{}://{}",
        scheme.to_ascii_lowercase(),
        authority.to_ascii_lowercase()
    )
}

fn extract_host_part(origin: &str) -> Option<String> {
    let after_scheme = origin.split("://").nth(1).unwrap_or(origin);
    let authority = after_scheme.split('/').next()?;
    let host = authority.split(':').next()?;
    if host.is_empty() {
        None
    } else {
        Some(
            host.strip_prefix("www.")
                .unwrap_or(host)
                .to_ascii_lowercase(),
        )
    }
}

fn enroll_key_in_windows_credential_manager(target: &str, key: &VaultKey) -> Result<(), String> {
    let protected = dpapi_protect(key.as_bytes())?;
    write_credential_blob(target, "ChronosNaviVault", &protected)
}

fn read_meta(path: &Path) -> Option<VaultMeta> {
    let bytes = std::fs::read(path).ok()?;
    let header_len = META_MAGIC.len() + 1 + SALT_LEN + 4;
    if bytes.len() < header_len || &bytes[..8] != META_MAGIC {
        return None;
    }
    let hello_enrolled = bytes[8] != 0;
    let mut salt = [0u8; SALT_LEN];
    salt.copy_from_slice(&bytes[9..9 + SALT_LEN]);
    let canary_len =
        u32::from_le_bytes(bytes[9 + SALT_LEN..13 + SALT_LEN].try_into().ok()?) as usize;
    if bytes.len() < header_len + canary_len {
        return None;
    }
    let canary = bytes[header_len..header_len + canary_len].to_vec();
    Some(VaultMeta {
        hello_enrolled,
        salt,
        canary,
    })
}

fn write_meta(path: &Path, meta: &VaultMeta) -> Result<(), VaultError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut buf = Vec::with_capacity(8 + 1 + SALT_LEN + 4 + meta.canary.len());
    buf.extend_from_slice(META_MAGIC);
    buf.push(u8::from(meta.hello_enrolled));
    buf.extend_from_slice(&meta.salt);
    buf.extend_from_slice(&(meta.canary.len() as u32).to_le_bytes());
    buf.extend_from_slice(&meta.canary);
    std::fs::write(path, buf)?;
    Ok(())
}

fn read_extras_file(path: &Path, key: &VaultKey) -> Result<VaultExtras, VaultError> {
    if !path.exists() {
        return Ok(VaultExtras::default());
    }
    let sealed = std::fs::read(path)?;
    if sealed.is_empty() {
        return Ok(VaultExtras::default());
    }
    let plain = key.open(&sealed, EXTRAS_AAD)?;
    let extras: VaultExtras =
        serde_json::from_slice(&plain).map_err(|e| VaultError::Invalid(e.to_string()))?;
    Ok(extras)
}

fn write_extras_file(path: &Path, key: &VaultKey, extras: &VaultExtras) -> Result<(), VaultError> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let plain = serde_json::to_vec(extras).map_err(|e| VaultError::Invalid(e.to_string()))?;
    let sealed = key.seal(&plain, EXTRAS_AAD)?;
    std::fs::write(path, sealed)?;
    Ok(())
}

fn random_hex(num_bytes: usize) -> Result<String, VaultError> {
    let mut buf = vec![0u8; num_bytes];
    getrandom::fill(&mut buf)?;
    let mut out = String::with_capacity(num_bytes * 2);
    for b in buf {
        out.push_str(&format!("{b:02x}"));
    }
    Ok(out)
}

fn normalize_host_or_rp(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let after_scheme = trimmed.split("://").nth(1).unwrap_or(trimmed);
    let authority = after_scheme
        .split(['/', '?', '#'])
        .next()
        .unwrap_or(after_scheme);
    let host = authority.split(':').next().unwrap_or(authority);
    host.strip_prefix("www.")
        .unwrap_or(host)
        .to_ascii_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_vault_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "chronos_navi_vault_test_{name}_{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    #[test]
    fn setup_lock_reject_wrong_password_and_crud_cycle() {
        let dir = temp_vault_dir("crud");
        let mgr = VaultManager::with_target(&dir, "ChronosNavi/Test/CrudSession");

        assert!(matches!(mgr.status(), VaultStatus::Uninitialized));
        let status = mgr
            .setup_vault("correct-horse-battery", false)
            .expect("setup");
        assert!(matches!(
            status,
            VaultStatus::Unlocked { entry_count: 0, .. }
        ));

        let id = mgr
            .save_entry(
                None,
                "https://github.com/login",
                "octocat",
                "ghp_12345",
                Some("2fa"),
            )
            .expect("save");
        assert_eq!(mgr.list_entries().expect("list").len(), 1);
        let found = mgr
            .find_for_url("https://www.github.com/settings")
            .expect("find");
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].username, "octocat");

        mgr.lock();
        assert!(!mgr.is_unlocked());
        assert!(matches!(mgr.status(), VaultStatus::Locked { .. }));
        assert!(mgr.unlock_with_password("wrong-password").is_err());

        let unlocked = mgr
            .unlock_with_password("correct-horse-battery")
            .expect("re-unlock");
        assert!(matches!(
            unlocked,
            VaultStatus::Unlocked { entry_count: 1, .. }
        ));

        mgr.delete_entry(id).expect("delete");
        assert!(mgr.list_entries().expect("list after delete").is_empty());

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn origin_normalization_handles_bare_domains_and_paths() {
        assert_eq!(
            normalize_origin("GitHub.COM/login?next=/"),
            "https://github.com"
        );
        assert_eq!(
            normalize_origin("http://localhost:8080/auth"),
            "http://localhost:8080"
        );
    }
}
