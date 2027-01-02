//! Windows Credential Manager. Entries belong to the signed-in Windows user and stay on
//! this PC. Other systems have no store yet.

use super::{Result, Secret, SecretError};
use crate::library::Id;
use std::path::Path;

pub struct Store {
    /// Start of every entry's name. It differs per settings folder, so a second copy of
    /// termshare with its own folder never touches the passwords of the first.
    #[cfg_attr(not(windows), allow(unused))]
    prefix: String,
}

impl Store {
    pub fn new(dir: &Path) -> Store {
        let dir = std::path::absolute(dir).unwrap_or_else(|_| dir.to_path_buf());
        // A slash at the end names the same folder.
        let dir: std::path::PathBuf = dir.components().collect();
        // FNV-1a: must give the same number in every version of termshare.
        let mark = dir.to_string_lossy().to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
        Store { prefix: format!("termshare/{mark:016x}/") }
    }
}

#[cfg(not(windows))]
impl Store {
    pub fn load(&self, _: Id) -> Result<Option<Secret>> {
        Err(SecretError::because("Only Windows has a password store termshare can use. Use the vault instead"))
    }

    pub fn save(&self, id: Id, _: &Secret) -> Result<()> {
        self.load(id).map(|_| ())
    }

    pub fn remove(&self, _: Id) -> Result<()> {
        Ok(())
    }
}

#[cfg(windows)]
impl Store {
    fn name(&self, id: Id) -> Vec<u16> {
        wide(&format!("{}{id}", self.prefix))
    }

    pub fn load(&self, id: Id) -> Result<Option<Secret>> {
        use windows_sys::Win32::Security::Credentials::*;
        let (name, mut found) = (self.name(id), std::ptr::null_mut::<CREDENTIALW>());
        // SAFETY: `name` ends with a zero. On success `found` points to one entry, whose blob
        // has the given size, until CredFree.
        unsafe {
            if CredReadW(name.as_ptr(), CRED_TYPE_GENERIC, 0, &mut found) == 0 {
                return if nothing_there() { Ok(None) } else { Err(failed("read")) };
            }
            let c = &*found;
            let text = if c.CredentialBlobSize == 0 {
                Ok(String::new())
            } else {
                let blob = std::slice::from_raw_parts_mut(c.CredentialBlob, c.CredentialBlobSize as usize);
                let text = std::str::from_utf8(blob).map(str::to_owned);
                zeroize::Zeroize::zeroize(blob);
                text
            };
            CredFree(found.cast());
            text.map(|t| Some(Secret::new(t)).filter(|s| !s.is_empty())).map_err(|_| SecretError::because("The password in Windows Credential Manager cannot be read"))
        }
    }

    pub fn save(&self, id: Id, secret: &Secret) -> Result<()> {
        use windows_sys::Win32::Security::Credentials::*;
        let blob = secret.expose().as_bytes();
        if blob.len() > CRED_MAX_CREDENTIAL_BLOB_SIZE as usize {
            return Err(SecretError::because("This password is too long for Windows Credential Manager. Use the vault instead"));
        }
        let (mut name, mut user) = (self.name(id), wide("termshare"));
        let c = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: name.as_mut_ptr(),
            UserName: user.as_mut_ptr(),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: blob.as_ptr().cast_mut(),
            // For this user on this PC only; it does not follow the user to other PCs.
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..Default::default()
        };
        // SAFETY: every pointer in `c` stays valid during the call, and Windows only reads from them.
        if unsafe { CredWriteW(&c, 0) } == 0 { Err(failed("save")) } else { Ok(()) }
    }

    pub fn remove(&self, id: Id) -> Result<()> {
        use windows_sys::Win32::Security::Credentials::*;
        let name = self.name(id);
        // SAFETY: the name ends with a zero.
        let gone = unsafe { CredDeleteW(name.as_ptr(), CRED_TYPE_GENERIC, 0) } != 0;
        if gone || nothing_there() { Ok(()) } else { Err(failed("remove")) }
    }
}

#[cfg(windows)]
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

#[cfg(windows)]
fn nothing_there() -> bool {
    std::io::Error::last_os_error().raw_os_error() == Some(windows_sys::Win32::Foundation::ERROR_NOT_FOUND as i32)
}

#[cfg(windows)]
fn failed(what: &str) -> SecretError {
    SecretError::because(format!("Windows Credential Manager could not {what} the password: {}", std::io::Error::last_os_error()))
}

#[cfg(all(test, windows))]
mod tests {
    use super::super::tests::{random_secret, temp_dir};
    use super::*;

    #[test]
    fn saves_reads_replaces_and_removes() {
        // Random folders, so the names cannot clash with real entries.
        let (a, b) = (Store::new(&temp_dir("system")), Store::new(&temp_dir("system")));
        /// Takes the entry away again even when the test fails.
        struct Clean<'a>(&'a Store);
        impl Drop for Clean<'_> {
            fn drop(&mut self) {
                let _ = self.0.remove(1);
            }
        }
        let _clean = Clean(&a);
        let (one, two) = (random_secret(), random_secret());
        assert!(a.load(1) == Ok(None));
        a.save(1, &one).unwrap();
        assert!(a.load(1) == Ok(Some(one)));
        a.save(1, &two).unwrap();
        assert!(a.load(1) == Ok(Some(two)));
        assert!(b.load(1) == Ok(None), "another settings folder sees nothing");
        assert!(a.save(1, &Secret::new("x".repeat(3000))).is_err());
        a.remove(1).unwrap();
        a.remove(1).unwrap();
        assert!(a.load(1) == Ok(None));
    }

    #[test]
    fn the_name_stays_the_same_between_versions() {
        assert_eq!(Store::new(Path::new("C:\\Data\\termshare")).prefix, Store::new(Path::new("c:\\data\\Termshare")).prefix);
        assert_eq!(Store::new(Path::new("C:\\a\\")).prefix, "termshare/7f89de91ebb8dc77/");
    }
}
