//! Passkeys through Windows' own WebAuthn dialog (Windows Hello, security keys, phones).
//! Windows only shows and signs. What it returns is checked in `guard`.

use super::Secret;
use super::guard::{Assertion, Passkey, RP_ID};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Duration;
use windows::Security::Credentials::{KeyCredentialCreationOption, KeyCredentialManager, KeyCredentialStatus};
use windows::Security::Cryptography::CryptographicBuffer;
use windows::Win32::UI::WindowsAndMessaging::{FindWindowW, SetForegroundWindow};
use sha2::{Digest, Sha256};
use windows::Win32::Foundation::{HWND, NTE_USER_CANCELLED};
use windows::Win32::Networking::WindowsWebServices::*;
use windows::Win32::System::LibraryLoader::{LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
use windows::core::{HSTRING, PCWSTR, w};

/// webauthn.dll is missing on old versions of Windows. `build.rs` makes it load only when
/// used, and nothing here may be called unless this says yes.
pub fn available() -> bool {
    // SAFETY: loading a system library by name; it stays loaded.
    unsafe { LoadLibraryExW(w!("webauthn.dll"), None, LOAD_LIBRARY_SEARCH_SYSTEM32).is_ok() && WebAuthNGetApiVersionNumber() >= 1 }
}

// ---------- opening the vault ----------

/// Windows Hello can hold a key for the vault.
pub fn can_open_vault() -> bool {
    static YES: OnceLock<bool> = OnceLock::new();
    *YES.get_or_init(|| KeyCredentialManager::IsSupportedAsync().and_then(|o| o.join()).unwrap_or(false))
}

/// Windows Hello opens its dialog behind the window that asked. Bring it to the front.
fn bring_forward(done: Arc<AtomicBool>) {
    std::thread::spawn(move || {
        for _ in 0..100 {
            if done.load(Ordering::SeqCst) {
                return;
            }
            // SAFETY: looking up a window by its class name and activating it.
            unsafe {
                if let Ok(window) = FindWindowW(w!("Credential Dialog Xaml Host"), None) {
                    let _ = SetForegroundWindow(window);
                    return;
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    });
}

/// Hello's signature over `challenge`, as text, made with a key that never leaves it. The
/// same challenge always gives the same signature, which is what lets it open the vault.
/// With `create` a new key is made first.
pub fn sign_for_vault(folder: &str, challenge: &[u8], create: bool) -> Result<Secret, String> {
    let failed = |_| "Windows Hello did not answer".to_string();
    let check = |status: KeyCredentialStatus| match status {
        KeyCredentialStatus::Success => Ok(()),
        KeyCredentialStatus::UserCanceled | KeyCredentialStatus::UserPrefersPassword => Err("Windows Hello was cancelled".to_string()),
        KeyCredentialStatus::NotFound => Err("Windows Hello no longer has the key. Turn it on again".to_string()),
        _ => Err("Windows Hello did not answer".to_string()),
    };
    let tag: String = Sha256::digest(folder.to_lowercase())[..8].iter().map(|b| format!("{b:02x}")).collect();
    let name = HSTRING::from(format!("termshare-vault-{tag}"));
    let done = Arc::new(AtomicBool::new(false));
    bring_forward(done.clone());
    let signed = (|| {
        let found = if create { KeyCredentialManager::RequestCreateAsync(&name, KeyCredentialCreationOption::ReplaceExisting) } else { KeyCredentialManager::OpenAsync(&name) };
        let found = found.and_then(|o| o.join()).map_err(failed)?;
        check(found.Status().map_err(failed)?)?;
        let key = found.Credential().map_err(failed)?;
        if create {
            bring_forward(done.clone());
        }
        let data = CryptographicBuffer::CreateFromByteArray(challenge).map_err(failed)?;
        let signed = key.RequestSignAsync(&data).and_then(|o| o.join()).map_err(failed)?;
        check(signed.Status().map_err(failed)?)?;
        let mut bytes = windows::core::Array::<u8>::new();
        signed.Result().and_then(|b| CryptographicBuffer::CopyToByteArray(&b, &mut bytes)).map_err(failed)?;
        Ok(Secret::new(bytes.iter().map(|b| format!("{b:02x}")).collect::<String>()))
    })();
    done.store(true, Ordering::SeqCst);
    signed
}

// ---------- the check before a password is shown ----------

pub struct Hello {
    /// The window the dialog belongs to.
    pub window: isize,
    /// Keeps the passkeys of different settings folders apart.
    pub folder: String,
}

fn words(e: windows::core::Error) -> String {
    if e.code() == NTE_USER_CANCELLED { "The passkey check was cancelled".into() } else { "Windows could not check your passkey".into() }
}

fn client(json: &mut [u8]) -> WEBAUTHN_CLIENT_DATA {
    WEBAUTHN_CLIENT_DATA {
        dwVersion: WEBAUTHN_CLIENT_DATA_CURRENT_VERSION,
        cbClientDataJSON: json.len() as u32,
        pbClientDataJSON: json.as_mut_ptr(),
        pwszHashAlgId: WEBAUTHN_HASH_ALGORITHM_SHA_256,
    }
}

const WAIT_MS: u32 = 60_000;

impl Passkey for Hello {
    fn create(&self, client_data: &[u8]) -> Result<Vec<u8>, String> {
        if !available() {
            return Err("This Windows has no passkeys".into());
        }
        let rp_id = HSTRING::from(RP_ID);
        let rp = WEBAUTHN_RP_ENTITY_INFORMATION { dwVersion: 1, pwszId: PCWSTR(rp_id.as_ptr()), pwszName: w!("TermShare"), ..Default::default() };
        // The same user every time, so a new passkey replaces the earlier one.
        let mut user_id = Sha256::digest(self.folder.to_lowercase()).to_vec();
        let user = WEBAUTHN_USER_ENTITY_INFORMATION {
            dwVersion: 1,
            cbId: user_id.len() as u32,
            pbId: user_id.as_mut_ptr(),
            pwszName: w!("saved passwords"),
            pwszDisplayName: w!("TermShare saved passwords"),
            ..Default::default()
        };
        let mut kind = WEBAUTHN_COSE_CREDENTIAL_PARAMETER {
            dwVersion: 1,
            pwszCredentialType: WEBAUTHN_CREDENTIAL_TYPE_PUBLIC_KEY,
            lAlg: WEBAUTHN_COSE_ALGORITHM_ECDSA_P256_WITH_SHA256,
        };
        let kinds = WEBAUTHN_COSE_CREDENTIAL_PARAMETERS { cCredentialParameters: 1, pCredentialParameters: &mut kind };
        let mut json = client_data.to_vec();
        let options = WEBAUTHN_AUTHENTICATOR_MAKE_CREDENTIAL_OPTIONS {
            dwVersion: 1,
            dwTimeoutMilliseconds: WAIT_MS,
            dwUserVerificationRequirement: WEBAUTHN_USER_VERIFICATION_REQUIREMENT_REQUIRED,
            dwAttestationConveyancePreference: WEBAUTHN_ATTESTATION_CONVEYANCE_PREFERENCE_NONE,
            ..Default::default()
        };
        // SAFETY: everything pointed to lives until the call returns. The answer is read
        // with the length it gives and freed once.
        unsafe {
            let made = WebAuthNAuthenticatorMakeCredential(HWND(self.window as _), &rp, &user, &kinds, &client(&mut json), Some(&options)).map_err(words)?;
            let data = std::slice::from_raw_parts((*made).pbAuthenticatorData, (*made).cbAuthenticatorData as usize).to_vec();
            WebAuthNFreeCredentialAttestation(Some(made));
            Ok(data)
        }
    }

    fn sign(&self, id: &[u8], client_data: &[u8]) -> Result<Assertion, String> {
        if !available() {
            return Err("This Windows has no passkeys".into());
        }
        let mut id = id.to_vec();
        let mut allowed = WEBAUTHN_CREDENTIAL { dwVersion: 1, cbId: id.len() as u32, pbId: id.as_mut_ptr(), pwszCredentialType: WEBAUTHN_CREDENTIAL_TYPE_PUBLIC_KEY };
        let mut json = client_data.to_vec();
        let options = WEBAUTHN_AUTHENTICATOR_GET_ASSERTION_OPTIONS {
            dwVersion: 1,
            dwTimeoutMilliseconds: WAIT_MS,
            CredentialList: WEBAUTHN_CREDENTIALS { cCredentials: 1, pCredentials: &mut allowed },
            dwUserVerificationRequirement: WEBAUTHN_USER_VERIFICATION_REQUIREMENT_REQUIRED,
            ..Default::default()
        };
        // SAFETY: as above.
        unsafe {
            let got = WebAuthNAuthenticatorGetAssertion(HWND(self.window as _), &HSTRING::from(RP_ID), &client(&mut json), Some(&options)).map_err(words)?;
            let bytes = |p: *const u8, n: u32| std::slice::from_raw_parts(p, n as usize).to_vec();
            let answer = Assertion { data: bytes((*got).pbAuthenticatorData, (*got).cbAuthenticatorData), signature: bytes((*got).pbSignature, (*got).cbSignature) };
            WebAuthNFreeAssertion(got);
            Ok(answer)
        }
    }
}
