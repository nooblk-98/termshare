//! Passkeys through Windows' own WebAuthn dialog (Windows Hello, security keys, phones).
//! Windows only shows and signs. What it returns is checked in `guard`.

use super::guard::{Assertion, Passkey, RP_ID};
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
