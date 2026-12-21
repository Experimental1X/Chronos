//! Windows Credential Manager, DPAPI, and Windows Hello biometric bridge.
//!
//! Uses direct Win32/COM bindings (`crypt32.dll`, `advapi32.dll`, `kernel32.dll`,
//! and `Windows.Security.Credentials.UI.UserConsentVerifier` via `windows-core`
//! + `windows-future`) so no heavy monolithic SDK crates are needed.

use std::ffi::c_void;

use windows_core::{GUID, HRESULT, HSTRING, Interface, RuntimeName, RuntimeType};
use windows_future::IAsyncOperation;
use zeroize::Zeroizing;

/// Credential Manager target identifier for the DPAPI-protected vault key.
pub const VAULT_CREDENTIAL_TARGET: &str = "ChronosNavi/VaultMasterKey";

const CRYPTPROTECT_UI_FORBIDDEN: u32 = 0x1;
const CRED_TYPE_GENERIC: u32 = 1;
const CRED_PERSIST_LOCAL_MACHINE: u32 = 2;
const DPAPI_ENTROPY: &[u8] = b"chronos-navi-vault-dpapi-v1";

#[repr(C)]
struct DataBlob {
    cb_data: u32,
    pb_data: *mut u8,
}

#[repr(C)]
#[allow(non_snake_case)]
struct FileTime {
    dwLowDateTime: u32,
    dwHighDateTime: u32,
}

#[repr(C)]
#[allow(non_snake_case)]
struct CredentialW {
    Flags: u32,
    Type: u32,
    TargetName: *mut u16,
    Comment: *mut u16,
    LastWritten: FileTime,
    CredentialBlobSize: u32,
    CredentialBlob: *mut u8,
    Persist: u32,
    AttributeCount: u32,
    Attributes: *mut c_void,
    TargetAlias: *mut u16,
    UserName: *mut u16,
}

windows_core::link!(
    "crypt32.dll" "system"
    fn CryptProtectData(
        p_data_in: *const DataBlob,
        sz_data_descr: *const u16,
        p_optional_entropy: *const DataBlob,
        pv_reserved: *mut c_void,
        p_prompt_struct: *mut c_void,
        dw_flags: u32,
        p_data_out: *mut DataBlob,
    ) -> i32
);

windows_core::link!(
    "crypt32.dll" "system"
    fn CryptUnprotectData(
        p_data_in: *const DataBlob,
        ppsz_data_descr: *mut *mut u16,
        p_optional_entropy: *const DataBlob,
        pv_reserved: *mut c_void,
        p_prompt_struct: *mut c_void,
        dw_flags: u32,
        p_data_out: *mut DataBlob,
    ) -> i32
);

windows_core::link!(
    "kernel32.dll" "system"
    fn LocalFree(hmem: *mut c_void) -> *mut c_void
);

windows_core::link!(
    "advapi32.dll" "system"
    fn CredWriteW(credential: *const CredentialW, flags: u32) -> i32
);

windows_core::link!(
    "advapi32.dll" "system"
    fn CredReadW(
        target_name: *const u16,
        cred_type: u32,
        flags: u32,
        credential: *mut *mut CredentialW,
    ) -> i32
);

windows_core::link!(
    "advapi32.dll" "system"
    fn CredDeleteW(target_name: *const u16, cred_type: u32, flags: u32) -> i32
);

windows_core::link!(
    "advapi32.dll" "system"
    fn CredFree(buffer: *mut c_void)
);

/// Seals `plaintext` using Windows DPAPI bound to the current Windows user.
pub fn dpapi_protect(plaintext: &[u8]) -> Result<Vec<u8>, String> {
    if plaintext.is_empty() {
        return Err("cannot protect empty payload".into());
    }

    let mut input_buf = plaintext.to_vec();
    let mut entropy_buf = DPAPI_ENTROPY.to_vec();
    let data_in = DataBlob {
        cb_data: u32::try_from(input_buf.len()).map_err(|_| "payload too large".to_owned())?,
        pb_data: input_buf.as_mut_ptr(),
    };
    let entropy = DataBlob {
        cb_data: entropy_buf.len() as u32,
        pb_data: entropy_buf.as_mut_ptr(),
    };
    let mut data_out = DataBlob {
        cb_data: 0,
        pb_data: std::ptr::null_mut(),
    };
    let descr = to_wide("Chronos Navi Vault Key");

    // SAFETY: Pointers remain valid through the synchronous CryptProtectData
    // call, and `data_out.pb_data` is released below with LocalFree.
    let ok = unsafe {
        CryptProtectData(
            &data_in,
            descr.as_ptr(),
            &entropy,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut data_out,
        )
    };
    Zeroizing::new(input_buf);

    if ok == 0 || data_out.pb_data.is_null() {
        return Err("Windows DPAPI CryptProtectData failed".into());
    }

    // SAFETY: `pb_data` is a heap buffer allocated by DPAPI of size `cb_data`.
    let protected = unsafe {
        let slice = std::slice::from_raw_parts(data_out.pb_data, data_out.cb_data as usize);
        let out = slice.to_vec();
        LocalFree(data_out.pb_data.cast::<c_void>());
        out
    };
    Ok(protected)
}

/// Unseals a payload created by [`dpapi_protect`].
pub fn dpapi_unprotect(ciphertext: &[u8]) -> Result<Zeroizing<Vec<u8>>, String> {
    if ciphertext.is_empty() {
        return Err("cannot unprotect empty payload".into());
    }

    let mut input_buf = ciphertext.to_vec();
    let mut entropy_buf = DPAPI_ENTROPY.to_vec();
    let data_in = DataBlob {
        cb_data: u32::try_from(input_buf.len()).map_err(|_| "payload too large".to_owned())?,
        pb_data: input_buf.as_mut_ptr(),
    };
    let entropy = DataBlob {
        cb_data: entropy_buf.len() as u32,
        pb_data: entropy_buf.as_mut_ptr(),
    };
    let mut data_out = DataBlob {
        cb_data: 0,
        pb_data: std::ptr::null_mut(),
    };

    // SAFETY: Synchronous call; `data_out.pb_data` is zeroized before LocalFree.
    let ok = unsafe {
        CryptUnprotectData(
            &data_in,
            std::ptr::null_mut(),
            &entropy,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            CRYPTPROTECT_UI_FORBIDDEN,
            &mut data_out,
        )
    };

    if ok == 0 || data_out.pb_data.is_null() {
        return Err("Windows DPAPI CryptUnprotectData failed".into());
    }

    // SAFETY: `pb_data` points to `cb_data` decrypted bytes owned until LocalFree.
    let plain = unsafe {
        let slice = std::slice::from_raw_parts_mut(data_out.pb_data, data_out.cb_data as usize);
        let out = Zeroizing::new(slice.to_vec());
        slice.fill(0);
        LocalFree(data_out.pb_data.cast::<c_void>());
        out
    };
    Ok(plain)
}

/// Stores an arbitrary protected secret in Windows Credential Manager.
pub fn write_credential_blob(target: &str, username: &str, secret: &[u8]) -> Result<(), String> {
    if secret.len() > 2560 {
        return Err("credential blob exceeds Windows 2560-byte limit".into());
    }
    let mut target_w = to_wide(target);
    let mut user_w = to_wide(username);
    let mut comment_w = to_wide("Chronos Navi encrypted password vault key");
    let mut blob = secret.to_vec();

    let cred = CredentialW {
        Flags: 0,
        Type: CRED_TYPE_GENERIC,
        TargetName: target_w.as_mut_ptr(),
        Comment: comment_w.as_mut_ptr(),
        LastWritten: FileTime {
            dwLowDateTime: 0,
            dwHighDateTime: 0,
        },
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        AttributeCount: 0,
        Attributes: std::ptr::null_mut(),
        TargetAlias: std::ptr::null_mut(),
        UserName: user_w.as_mut_ptr(),
    };

    // SAFETY: `cred` pointers refer to pinned local buffers for this call.
    let ok = unsafe { CredWriteW(&cred, 0) };
    Zeroizing::new(blob);
    if ok == 0 {
        return Err("CredWriteW failed to store vault credential".into());
    }
    Ok(())
}

/// Reads an opaque secret blob from Windows Credential Manager.
pub fn read_credential_blob(target: &str) -> Result<Zeroizing<Vec<u8>>, String> {
    let target_w = to_wide(target);
    let mut raw: *mut CredentialW = std::ptr::null_mut();

    // SAFETY: `CredReadW` allocates `*raw` which is released via `CredFree`.
    let ok = unsafe { CredReadW(target_w.as_ptr(), CRED_TYPE_GENERIC, 0, &mut raw) };
    if ok == 0 || raw.is_null() {
        return Err("no stored credential found in Windows Credential Manager".into());
    }

    // SAFETY: `raw` is non-null when `CredReadW` returns non-zero.
    let result = unsafe {
        let cred = &*raw;
        if cred.CredentialBlob.is_null() || cred.CredentialBlobSize == 0 {
            CredFree(raw.cast::<c_void>());
            return Err("stored Windows credential is empty".into());
        }
        let slice =
            std::slice::from_raw_parts(cred.CredentialBlob, cred.CredentialBlobSize as usize);
        let copy = Zeroizing::new(slice.to_vec());
        CredFree(raw.cast::<c_void>());
        copy
    };
    Ok(result)
}

/// Removes a stored secret blob from Windows Credential Manager if present.
pub fn delete_credential_blob(target: &str) {
    let target_w = to_wide(target);
    // SAFETY: Safe FFI deletion ignoring missing entries.
    unsafe {
        CredDeleteW(target_w.as_ptr(), CRED_TYPE_GENERIC, 0);
    }
}

/// Availability of Windows Hello on the host machine.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HelloAvailability {
    Available,
    NotConfigured,
    Unavailable,
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct UserConsentVerifierAvailability(pub i32);

impl UserConsentVerifierAvailability {
    const AVAILABLE: i32 = 0;
    const NOT_CONFIGURED: i32 = 2;
}

impl windows_core::imp::TypeKind for UserConsentVerifierAvailability {
    type TypeKind = windows_core::imp::CopyType;
}

impl RuntimeType for UserConsentVerifierAvailability {
    const SIGNATURE: windows_core::imp::ConstBuffer = windows_core::imp::ConstBuffer::from_slice(
        b"enum(Windows.Security.Credentials.UI.UserConsentVerifierAvailability;i4)",
    );
    const NAME: windows_core::imp::ConstBuffer = windows_core::imp::ConstBuffer::from_slice(
        b"Windows.Security.Credentials.UI.UserConsentVerifierAvailability",
    );
}

#[repr(transparent)]
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
struct UserConsentVerificationResult(pub i32);

impl UserConsentVerificationResult {
    const VERIFIED: i32 = 0;
    const CANCELED: i32 = 6;
}

impl windows_core::imp::TypeKind for UserConsentVerificationResult {
    type TypeKind = windows_core::imp::CopyType;
}

impl RuntimeType for UserConsentVerificationResult {
    const SIGNATURE: windows_core::imp::ConstBuffer = windows_core::imp::ConstBuffer::from_slice(
        b"enum(Windows.Security.Credentials.UI.UserConsentVerificationResult;i4)",
    );
    const NAME: windows_core::imp::ConstBuffer = windows_core::imp::ConstBuffer::from_slice(
        b"Windows.Security.Credentials.UI.UserConsentVerificationResult",
    );
}

struct UserConsentVerifierClass;

impl RuntimeName for UserConsentVerifierClass {
    const NAME: &'static str = "Windows.Security.Credentials.UI.UserConsentVerifier";
}

#[windows_core::interface("af4f3f91-564c-4ddc-b8b5-973447627c65")]
unsafe trait IUserConsentVerifierStatics: windows_core::IUnknown {
    fn GetIids(&self, count: *mut u32, iids: *mut *mut GUID) -> HRESULT;
    fn GetRuntimeClassName(&self, class_name: *mut *mut c_void) -> HRESULT;
    fn GetTrustLevel(&self, level: *mut i32) -> HRESULT;
    fn CheckAvailabilityAsync(&self, result: *mut *mut c_void) -> HRESULT;
    fn RequestVerificationAsync(&self, message: *mut c_void, result: *mut *mut c_void) -> HRESULT;
}

#[windows_core::interface("39e050c3-4e74-441a-8dc0-b81104df949c")]
unsafe trait IUserConsentVerifierInterop: windows_core::IUnknown {
    fn GetIids(&self, count: *mut u32, iids: *mut *mut GUID) -> HRESULT;
    fn GetRuntimeClassName(&self, class_name: *mut *mut c_void) -> HRESULT;
    fn GetTrustLevel(&self, level: *mut i32) -> HRESULT;
    fn RequestVerificationForWindowAsync(
        &self,
        app_window: *mut c_void,
        message: *mut c_void,
        riid: *const GUID,
        async_operation: *mut *mut c_void,
    ) -> HRESULT;
}

/// Checks whether Windows Hello is configured for the active Windows account.
pub fn check_windows_hello_availability() -> HelloAvailability {
    let _ = windows_core::init_mta();
    let Ok(factory) =
        windows_core::factory::<UserConsentVerifierClass, IUserConsentVerifierStatics>()
    else {
        return HelloAvailability::Unavailable;
    };

    let mut raw_op: *mut c_void = std::ptr::null_mut();
    // SAFETY: COM call via verified IUserConsentVerifierStatics vtable layout.
    let hr = unsafe { factory.CheckAvailabilityAsync(&mut raw_op) };
    if hr.is_err() || raw_op.is_null() {
        return HelloAvailability::Unavailable;
    }

    // SAFETY: `raw_op` is an owned IAsyncOperation<UserConsentVerifierAvailability>.
    let op = unsafe { IAsyncOperation::<UserConsentVerifierAvailability>::from_raw(raw_op) };
    match op.join() {
        Ok(avail) if avail.0 == UserConsentVerifierAvailability::AVAILABLE => {
            HelloAvailability::Available
        }
        Ok(avail) if avail.0 == UserConsentVerifierAvailability::NOT_CONFIGURED => {
            HelloAvailability::NotConfigured
        }
        _ => HelloAvailability::Unavailable,
    }
}

/// Prompts the user with the OS Windows Hello dialog (fingerprint, face, or PIN).
///
/// Must be called from a background worker thread (`spawn_background`) so `join()`
/// does not block the WinUI UI thread while the modal Windows Hello prompt is active.
pub fn request_windows_hello_consent(
    prompt: &str,
    owner_hwnd: Option<isize>,
) -> Result<(), String> {
    let _ = windows_core::init_mta();
    let msg = HSTRING::from(prompt);
    let msg_raw: *mut c_void = unsafe { core::mem::transmute_copy(&msg) };
    let mut raw_op: *mut c_void = std::ptr::null_mut();

    let launched = if let Some(hwnd) = owner_hwnd.filter(|&h| h != 0)
        && let Ok(interop) =
            windows_core::factory::<UserConsentVerifierClass, IUserConsentVerifierInterop>()
    {
        let iid = <IAsyncOperation<UserConsentVerificationResult> as Interface>::IID;
        // SAFETY: Valid activation factory and HSTRING ABI handle for synchronous call.
        let hr = unsafe {
            interop.RequestVerificationForWindowAsync(
                hwnd as *mut c_void,
                msg_raw,
                &iid,
                &mut raw_op,
            )
        };
        hr.is_ok() && !raw_op.is_null()
    } else {
        false
    };

    if !launched {
        let factory =
            windows_core::factory::<UserConsentVerifierClass, IUserConsentVerifierStatics>()
                .map_err(|err| format!("Windows Hello unavailable: {err}"))?;
        // SAFETY: Valid activation factory and HSTRING ABI handle.
        let hr = unsafe { factory.RequestVerificationAsync(msg_raw, &mut raw_op) };
        if hr.is_err() || raw_op.is_null() {
            return Err("Windows Hello verification request failed".into());
        }
    }

    // SAFETY: `raw_op` is an owned IAsyncOperation<UserConsentVerificationResult>.
    let op = unsafe { IAsyncOperation::<UserConsentVerificationResult>::from_raw(raw_op) };
    match op.join() {
        Ok(res) if res.0 == UserConsentVerificationResult::VERIFIED => Ok(()),
        Ok(res) if res.0 == UserConsentVerificationResult::CANCELED => {
            Err("Windows Hello prompt was canceled".into())
        }
        Ok(res) => Err(format!(
            "Windows Hello did not verify identity (code {})",
            res.0
        )),
        Err(err) => Err(format!("Windows Hello error: {err}")),
    }
}

fn to_wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

static HELLO_AVAIL_CACHE: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
static HELLO_PROBE_STARTED: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Starts a one-shot background probe for Windows Hello availability so UI clicks
/// never block on `UserConsentVerifier::CheckAvailabilityAsync().join()`.
pub fn warm_windows_hello_availability() {
    use std::sync::atomic::Ordering;
    if HELLO_PROBE_STARTED
        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
        .is_ok()
    {
        let _ = std::thread::Builder::new()
            .name("chronos-hello-probe".to_owned())
            .spawn(|| {
                let code = match check_windows_hello_availability() {
                    HelloAvailability::Available => 1,
                    HelloAvailability::NotConfigured => 2,
                    HelloAvailability::Unavailable => 3,
                };
                HELLO_AVAIL_CACHE.store(code, Ordering::SeqCst);
            });
    }
}

/// Non-blocking cached Windows Hello availability check for UI-thread popover builds.
pub fn cached_windows_hello_availability() -> HelloAvailability {
    use std::sync::atomic::Ordering;
    match HELLO_AVAIL_CACHE.load(Ordering::SeqCst) {
        1 => HelloAvailability::Available,
        2 => HelloAvailability::NotConfigured,
        3 => HelloAvailability::Unavailable,
        _ => {
            warm_windows_hello_availability();
            HelloAvailability::Unavailable
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpapi_round_trips_secret_bytes() {
        let secret = b"chronos-navi-32byte-master-key!!";
        let sealed = dpapi_protect(secret).expect("dpapi protect");
        assert_ne!(sealed.as_slice(), secret);

        let opened = dpapi_unprotect(&sealed).expect("dpapi unprotect");
        assert_eq!(opened.as_slice(), secret);
    }

    #[test]
    fn dpapi_rejects_empty_and_tampered_payload() {
        assert!(dpapi_protect(b"").is_err());
        assert!(dpapi_unprotect(b"not-valid-dpapi-blob").is_err());
    }

    #[test]
    fn credential_manager_round_trip_or_unavailable() {
        let target = "ChronosNavi/Test/UnitVaultKey";
        let payload = dpapi_protect(b"unit-test-key-material-01234567").expect("dpapi");
        if write_credential_blob(target, "chronos-test", &payload).is_ok() {
            let loaded = read_credential_blob(target).expect("read cred");
            let unwrapped = dpapi_unprotect(&loaded).expect("unprotect cred");
            assert_eq!(unwrapped.as_slice(), b"unit-test-key-material-01234567");
            delete_credential_blob(target);
            assert!(read_credential_blob(target).is_err());
        }
    }
}

