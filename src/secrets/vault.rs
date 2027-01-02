//! The vault: one encrypted file, opened with a master password.
//!
//! Layout: a header in the clear, then the encrypted contents with their checksum.
//! - 8 bytes `TSVAULT`, 0
//! - 1 byte format version
//! - 3 numbers of 4 bytes, little endian: Argon2 memory in KiB, passes, lanes
//! - 16 bytes salt, new for every master password
//! - 24 bytes nonce, new for every write
//!
//! Argon2id turns the master password into the key. XChaCha20-Poly1305 encrypts the
//! contents and covers the whole header too, so a change to any byte is noticed.

use super::{Result, Secret, SecretError};
use crate::library::Id;
use argon2::{Algorithm, Argon2, Block, Params, Version};
use chacha20poly1305::{AeadInOut, KeyInit, XChaCha20Poly1305};
use serde::{Deserialize, Serialize, Serializer};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use zeroize::{Zeroize, Zeroizing};

const MAGIC: &[u8; 8] = b"TSVAULT\0";
/// The layout of the file around the encrypted contents.
const VERSION: u8 = 1;
/// The shape of the contents. Raise it together with a new step in `migrate`.
const SCHEMA: u32 = 2;
const NEWER: &str = "This vault was made by a newer version of TermShare. Update TermShare to open it";
const SALT: usize = 16;
const NONCE: usize = 24;
const TAG: usize = 16;
const HEADER: usize = 8 + 1 + 12 + SALT + NONCE;
/// Far more than any real vault. Keeps a wrong file from filling the memory.
const MAX_FILE: u64 = 16 << 20;
/// Shortest master password, in characters.
const SHORTEST: usize = 10;

pub const WRONG: &str = "This is not the master password, or the vault file was changed";
const DAMAGED: &str = "The vault file is damaged";
const CHANGED: &str = "The vault file was changed by something else. Unlock it again";

/// How much work one guess of the master password takes.
#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cost {
    memory_kib: u32,
    passes: u32,
    lanes: u32,
}

impl Cost {
    /// Under a second on an ordinary PC.
    pub const DESKTOP: Cost = Cost { memory_kib: 128 << 10, passes: 3, lanes: 1 };
    /// The smallest and largest work a file may ask for. Less would be too easy to guess,
    /// more would let a bad file freeze the PC.
    pub const LEAST: Cost = Cost { memory_kib: 19 << 10, passes: 1, lanes: 1 };
    const MOST: Cost = Cost { memory_kib: 1 << 20, passes: 10, lanes: 8 };

    pub fn is_sensible(self) -> bool {
        let (a, b) = (Cost::LEAST, Cost::MOST);
        (a.memory_kib..=b.memory_kib).contains(&self.memory_kib) && (a.passes..=b.passes).contains(&self.passes) && (a.lanes..=b.lanes).contains(&self.lanes)
    }
}

type Key = Zeroizing<[u8; 32]>;

pub fn derive(password: &Secret, salt: &[u8; SALT], cost: Cost) -> Result<Key> {
    let failed = |_| SecretError::because("The master password could not be processed");
    let params = Params::new(cost.memory_kib, cost.passes, cost.lanes, Some(32)).map_err(failed)?;
    let mut memory: Vec<Block> = vec![];
    memory.try_reserve_exact(params.block_count()).map_err(|_| SecretError::because("There is not enough free memory to open the vault"))?;
    memory.resize(params.block_count(), Block::new());
    let mut key = Key::default();
    let done = Argon2::new(Algorithm::Argon2id, Version::V0x13, params).hash_password_into_with_memory(password.expose().as_bytes(), salt, &mut key[..], &mut memory);
    // The key could be worked out from what is left in there.
    memory.zeroize();
    done.map_err(failed)?;
    Ok(key)
}

pub fn random<const N: usize>() -> Result<[u8; N]> {
    let mut out = [0; N];
    getrandom::fill(&mut out).map_err(|_| SecretError::because("The system gave no random numbers"))?;
    Ok(out)
}

struct Header {
    cost: Cost,
    salt: [u8; SALT],
    nonce: [u8; NONCE],
}

impl Header {
    fn to_bytes(&self) -> Vec<u8> {
        let mut out = [&MAGIC[..], &[VERSION]].concat();
        for n in [self.cost.memory_kib, self.cost.passes, self.cost.lanes] {
            out.extend(n.to_le_bytes());
        }
        out.extend(self.salt);
        out.extend(self.nonce);
        out
    }

    fn read(file: &[u8]) -> Result<Header> {
        if file.len() < HEADER + TAG || !file.starts_with(MAGIC) {
            return Err(SecretError::because(DAMAGED));
        }
        if file[8] != VERSION {
            return Err(SecretError::because(NEWER));
        }
        let number = |at: usize| u32::from_le_bytes(file[at..at + 4].try_into().unwrap());
        let cost = Cost { memory_kib: number(9), passes: number(13), lanes: number(17) };
        if !cost.is_sensible() {
            return Err(SecretError::because(DAMAGED));
        }
        Ok(Header { cost, salt: file[21..21 + SALT].try_into().unwrap(), nonce: file[21 + SALT..HEADER].try_into().unwrap() })
    }
}

/// What is inside. Passwords by login.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Contents {
    /// 0 in a vault from before versions.
    #[serde(default)]
    version: u32,
    pub entries: BTreeMap<Id, Entry>,
    /// Master password of the password manager, when it is to be remembered. Since version 2.
    #[serde(default, serialize_with = "expose")]
    pub manager: Option<Secret>,
}

impl Default for Contents {
    fn default() -> Self {
        Contents { version: SCHEMA, entries: BTreeMap::new(), manager: None }
    }
}

/// Bring the contents of an older vault up to date, one version at a time.
fn migrate(contents: &mut Contents) {
    while contents.version < SCHEMA {
        // Version 0 to 1 adds the number itself, 1 to 2 the manager's password, which is
        // empty until asked for. A change of shape goes here.
        contents.version += 1;
    }
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Entry {
    /// `None` = forgotten here, but still in the password manager.
    #[serde(serialize_with = "expose")]
    pub secret: Option<Secret>,
    /// When the password was last changed, in milliseconds since 1970.
    pub changed: i64,
    /// Its item in the password manager.
    pub item: Option<String>,
}

/// The only way a secret becomes text: on its way into the encrypted file.
fn expose<S: Serializer>(secret: &Option<Secret>, s: S) -> Result<S::Ok, S::Error> {
    secret.as_ref().map(Secret::expose).serialize(s)
}

fn seal(open: &Open, contents: &Contents) -> Result<Vec<u8>> {
    let header = Header { cost: open.cost, salt: open.salt, nonce: random()? };
    // Enough room from the start: growing would leave copies of passwords behind in memory.
    let room = contents.entries.values().map(|e| 200 + 6 * (e.secret.as_ref().map_or(0, |s| s.expose().len()) + e.item.as_ref().map_or(0, String::len))).sum::<usize>();
    let manager = contents.manager.as_ref().map_or(0, |s| 6 * s.expose().len());
    let mut body = Zeroizing::new(Vec::with_capacity(100 + room + manager));
    serde_json::to_writer(&mut *body, contents).map_err(|_| SecretError::because("The vault could not be written"))?;
    let mut file = header.to_bytes();
    XChaCha20Poly1305::new((&*open.key).into())
        .encrypt_in_place((&header.nonce).into(), &file, &mut *body)
        .map_err(|_| SecretError::because("The vault could not be encrypted"))?;
    file.extend_from_slice(&body);
    Ok(file)
}

/// `None` when the key does not fit or any byte was changed.
fn unseal(key: &Key, header: &Header, file: &[u8]) -> Option<Contents> {
    let mut body = Zeroizing::new(file[HEADER..].to_vec());
    XChaCha20Poly1305::new((&**key).into()).decrypt_in_place((&header.nonce).into(), &file[..HEADER], &mut *body).ok()?;
    serde_json::from_slice(&body).ok()
}

#[derive(Serialize, Deserialize)]
struct HelloFile {
    version: u32,
    challenge: Vec<u8>,
    salt: Vec<u8>,
    nonce: Vec<u8>,
    /// The vault's key, encrypted.
    key: Vec<u8>,
}

fn wrapping(signature: &Secret) -> Key {
    use sha2::{Digest, Sha256};
    Zeroizing::new(Sha256::digest(signature.expose()).into())
}

/// What an unlocked vault keeps in memory. The passwords stay encrypted until they are needed.
struct Open {
    key: Key,
    cost: Cost,
    salt: [u8; SALT],
    /// Key that opens the password manager. Kept here so that locking forgets it too.
    manager: Option<Secret>,
}

impl Open {
    fn new(password: &Secret, cost: Cost) -> Result<Open> {
        let salt = random()?;
        Ok(Open { key: derive(password, &salt, cost)?, cost, salt, manager: None })
    }
}

pub struct Vault {
    path: PathBuf,
    open: Option<Open>,
    used: Instant,
}

impl Vault {
    pub fn at(path: PathBuf) -> Vault {
        Vault { path, open: None, used: Instant::now() }
    }

    pub fn exists(&self) -> bool {
        // A file that is there but out of reach still counts: a new vault must not replace it.
        self.path.try_exists().unwrap_or(true)
    }

    pub fn is_open(&self) -> bool {
        self.open.is_some()
    }

    pub fn unused_for(&self) -> Duration {
        self.used.elapsed()
    }

    pub fn last_used(&self) -> Instant {
        self.used
    }

    /// So that work done in the background does not keep the vault from locking.
    pub fn set_last_used(&mut self, used: Instant) {
        self.used = used;
    }

    pub fn lock(&mut self) {
        self.open = None;
    }

    pub fn create(&mut self, password: &Secret, cost: Cost) -> Result<()> {
        if self.exists() {
            return Err(SecretError::because("There is a vault already"));
        }
        check_new(password)?;
        let open = Open::new(password, cost)?;
        write(&self.path, &seal(&open, &Contents::default())?)?;
        self.set_open(open);
        Ok(())
    }

    pub fn unlock(&mut self, password: &Secret) -> Result<()> {
        let (open, contents) = self.try_password(password)?;
        self.finish_unlock(open, contents)
    }

    /// The part of unlocking that is the same however the key was found.
    fn finish_unlock(&mut self, open: Open, mut contents: Contents) -> Result<()> {
        if contents.version < SCHEMA {
            // The file as it was stays beside the new one, in case the update goes wrong.
            let kept = self.path.with_extension(format!("v{}.bak", contents.version));
            if !kept.exists() {
                write(&kept, &self.file()?)?;
            }
            migrate(&mut contents);
            write(&self.path, &seal(&open, &contents)?)?;
        }
        self.set_open(open);
        Ok(())
    }

    // ---------- unlocking with Windows Hello ----------
    //
    // The vault's key is kept beside the vault, encrypted with a key made from what only
    // Windows Hello can produce: its signature over a challenge of our own.

    fn hello_path(&self) -> PathBuf {
        self.path.with_extension("hello")
    }

    pub fn has_hello(&self) -> bool {
        self.hello_path().exists()
    }

    /// What Hello has to sign to open the vault.
    pub fn hello_challenge(&self) -> Result<Vec<u8>> {
        Ok(self.hello_file()?.challenge)
    }

    fn hello_file(&self) -> Result<HelloFile> {
        let text = std::fs::read(self.hello_path()).map_err(|_| SecretError::because("Windows Hello is not set up for this vault"))?;
        let file: HelloFile = serde_json::from_slice(&text).map_err(|_| SecretError::because(DAMAGED))?;
        if file.version != 1 {
            return Err(SecretError::because(NEWER));
        }
        Ok(file)
    }

    /// Set it up for an open vault. `signature` is Hello's over `challenge`.
    pub fn enable_hello(&mut self, challenge: &[u8], signature: &Secret) -> Result<()> {
        let open = self.open.as_ref().ok_or(SecretError::Locked)?;
        let nonce: [u8; NONCE] = random()?;
        let mut key = open.key.to_vec();
        XChaCha20Poly1305::new((&*wrapping(signature)).into())
            .encrypt_in_place((&nonce).into(), &open.salt, &mut key)
            .map_err(|_| SecretError::because("The vault could not be encrypted"))?;
        let file = HelloFile { version: 1, challenge: challenge.to_vec(), salt: open.salt.to_vec(), nonce: nonce.to_vec(), key };
        let text = serde_json::to_vec(&file).map_err(|_| SecretError::because("The vault could not be written"))?;
        write(&self.hello_path(), &text)
    }

    pub fn disable_hello(&mut self) {
        let _ = std::fs::remove_file(self.hello_path());
    }

    pub fn unlock_with_hello(&mut self, signature: &Secret) -> Result<()> {
        let hello = self.hello_file()?;
        let file = self.file()?;
        let h = Header::read(&file)?;
        let nonce: [u8; NONCE] = hello.nonce.as_slice().try_into().map_err(|_| SecretError::because(DAMAGED))?;
        let mut key = Zeroizing::new(hello.key.clone());
        let stale = "Windows Hello no longer fits this vault. Unlock with the master password and turn it on again";
        // The salt is new with every master password, so an old key is never tried.
        if hello.salt != h.salt
            || XChaCha20Poly1305::new((&*wrapping(signature)).into()).decrypt_in_place((&nonce).into(), &h.salt, &mut *key).is_err()
        {
            return Err(SecretError::because(stale));
        }
        let key: Key = Zeroizing::new(key.as_slice().try_into().map_err(|_| SecretError::because(DAMAGED))?);
        let contents = unseal(&key, &h, &file).ok_or(SecretError::because(DAMAGED))?;
        if contents.version > SCHEMA {
            return Err(SecretError::because(NEWER));
        }
        self.finish_unlock(Open { key, cost: h.cost, salt: h.salt, manager: None }, contents)
    }

    /// Encrypts everything again with a key from the new password.
    pub fn change_password(&mut self, now: &Secret, new: &Secret, cost: Cost) -> Result<()> {
        check_new(new)?;
        let (_, contents) = self.try_password(now)?;
        let mut open = Open::new(new, cost)?;
        write(&self.path, &seal(&open, &contents)?)?;
        // A copy from before an update still opens with the old password.
        for from in 0..SCHEMA {
            let _ = std::fs::remove_file(self.path.with_extension(format!("v{from}.bak")));
        }
        open.manager = self.manager_key().cloned();
        // It holds the old key.
        self.disable_hello();
        self.set_open(open);
        Ok(())
    }

    pub fn manager_key(&self) -> Option<&Secret> {
        self.open.as_ref()?.manager.as_ref()
    }

    pub fn set_manager_key(&mut self, key: Option<Secret>) -> Result<()> {
        self.open.as_mut().ok_or(SecretError::Locked)?.manager = key;
        Ok(())
    }

    /// Read for a use of the vault, which puts off locking it.
    pub fn read(&mut self) -> Result<Contents> {
        let contents = self.peek()?;
        self.used = Instant::now();
        Ok(contents)
    }

    /// Read only to show what is there. It does not count as a use.
    pub fn peek(&mut self) -> Result<Contents> {
        let open = self.open.as_ref().ok_or(SecretError::Locked)?;
        let file = self.file()?;
        let Some(contents) = Header::read(&file).ok().and_then(|h| unseal(&open.key, &h, &file)) else {
            self.lock();
            return Err(SecretError::because(CHANGED));
        };
        Ok(contents)
    }

    pub fn change(&mut self, f: impl FnOnce(&mut Contents)) -> Result<()> {
        let mut contents = self.read()?;
        f(&mut contents);
        let open = self.open.as_ref().ok_or(SecretError::Locked)?;
        write(&self.path, &seal(open, &contents)?)
    }

    /// Rename the file out of the way. Nothing is deleted: the password may come back to mind.
    pub fn set_aside(&mut self) -> Result<String> {
        let name = format!("vault-old-{}.bin", chrono::Local::now().format("%Y%m%d-%H%M%S"));
        let to = self.path.with_file_name(&name);
        if to.exists() {
            return Err(SecretError::because("Try again in a moment"));
        }
        std::fs::rename(&self.path, to).map_err(|e| SecretError::because(format!("The vault file could not be renamed: {e}")))?;
        self.disable_hello();
        self.lock();
        Ok(name)
    }

    fn set_open(&mut self, open: Open) {
        self.open = Some(open);
        self.used = Instant::now();
    }

    fn try_password(&self, password: &Secret) -> Result<(Open, Contents)> {
        let file = self.file()?;
        let h = Header::read(&file)?;
        let key = derive(password, &h.salt, h.cost)?;
        // The cipher cannot tell a wrong password from a changed file, so neither can we.
        let contents = unseal(&key, &h, &file).ok_or(SecretError::because(WRONG))?;
        if contents.version > SCHEMA {
            return Err(SecretError::because(NEWER));
        }
        Ok((Open { key, cost: h.cost, salt: h.salt, manager: None }, contents))
    }

    fn file(&self) -> Result<Vec<u8>> {
        let failed = |e: std::io::Error| SecretError::because(format!("The vault file could not be read: {e}"));
        if std::fs::metadata(&self.path).map_err(failed)?.len() > MAX_FILE {
            return Err(SecretError::because(DAMAGED));
        }
        std::fs::read(&self.path).map_err(failed)
    }
}

fn check_new(password: &Secret) -> Result<()> {
    if password.expose().chars().count() < SHORTEST {
        return Err(SecretError::because(format!("Use at least {SHORTEST} characters")));
    }
    Ok(())
}

/// Write beside the old file and then take its place, so a crash or power cut leaves one
/// of the two whole.
fn write(path: &Path, data: &[u8]) -> Result<()> {
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let write = || {
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let mut f = options.open(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, path)
    };
    write().map_err(|e| {
        let _ = std::fs::remove_file(&tmp);
        SecretError::because(format!("The vault file could not be written: {e}"))
    })
}

#[cfg(test)]
mod tests {
    use super::super::tests::{random_secret, temp_dir};
    use super::*;

    fn vault(name: &str) -> (Vault, Secret) {
        let (mut v, master) = (Vault::at(temp_dir(name).join("vault.bin")), random_secret());
        v.create(&master, Cost::LEAST).unwrap();
        (v, master)
    }

    fn put(v: &mut Vault, id: Id, secret: &Secret) {
        v.change(|c| drop(c.entries.insert(id, Entry { secret: Some(secret.clone()), changed: 5, item: None }))).unwrap();
    }

    #[test]
    fn what_goes_in_comes_out_after_a_restart() {
        let (mut v, master) = vault("round");
        let secrets = [random_secret(), Secret::new("\"quotes\"\\ \n 漢字 \u{1}"), Secret::new("x".repeat(5000))];
        for (id, s) in secrets.iter().enumerate() {
            put(&mut v, id as Id, s);
        }
        let file = std::fs::read(&v.path).unwrap();
        for s in &secrets {
            assert!(!file.windows(s.expose().len()).any(|w| w == s.expose().as_bytes()), "readable in the file");
        }
        let mut again = Vault::at(v.path.clone());
        assert_eq!(again.read(), Err(SecretError::Locked));
        again.unlock(&master).unwrap();
        for (id, s) in secrets.iter().enumerate() {
            assert!(again.read().unwrap().entries[&(id as Id)].secret.as_ref() == Some(s));
        }
        assert!(v.create(&master, Cost::LEAST).is_err(), "never replaces a vault");
        assert_eq!(std::fs::read_dir(v.path.parent().unwrap()).unwrap().count(), 1, "nothing is left beside the vault");
    }

    #[test]
    fn every_write_uses_a_new_nonce() {
        let (mut v, _) = vault("nonce");
        let mut seen = std::collections::HashSet::new();
        for _ in 0..20 {
            v.change(|_| {}).unwrap();
            assert!(seen.insert(Header::read(&std::fs::read(&v.path).unwrap()).unwrap().nonce));
        }
    }

    #[test]
    fn a_change_to_any_byte_is_noticed() {
        let (mut v, master) = vault("tamper");
        put(&mut v, 1, &random_secret());
        let good = std::fs::read(&v.path).unwrap();
        let key = derive(&master, &Header::read(&good).unwrap().salt, Cost::LEAST).unwrap();
        let opens = |file: &[u8]| Header::read(file).is_ok_and(|h| unseal(&key, &h, file).is_some());
        assert!(opens(&good));
        for at in 0..good.len() {
            let mut bad = good.clone();
            bad[at] ^= 1;
            assert!(!opens(&bad), "byte {at}");
        }
        for len in 0..good.len() {
            assert!(!opens(&good[..len]), "cut to {len}");
        }
        assert!(!opens(&[&good[..], &[0]].concat()), "made longer");

        // An open vault closes when its file was swapped, and never writes over it.
        let mut bad = good.clone();
        *bad.last_mut().unwrap() ^= 1;
        std::fs::write(&v.path, &bad).unwrap();
        assert!(v.change(|_| {}).is_err_and(|e| e.to_string() == CHANGED));
        assert!(!v.is_open());
        assert!(std::fs::read(&v.path).unwrap() == bad);
        assert!(v.unlock(&master).is_err_and(|e| e.to_string() == WRONG));
    }

    #[test]
    fn a_wrong_password_opens_nothing() {
        let (mut v, master) = vault("wrong");
        v.lock();
        for bad in [random_secret(), Secret::default(), Secret::new(format!("{} ", master.expose()))] {
            let e = v.unlock(&bad).unwrap_err().to_string();
            assert_eq!(e, WRONG);
            assert!(!v.is_open());
        }
        v.unlock(&master).unwrap();
        v.unlock(&random_secret()).unwrap_err();
        assert!(v.is_open(), "a wrong guess does not lock an open vault");
    }

    #[test]
    fn a_file_cannot_ask_for_too_little_or_too_much_work() {
        let (v, _) = vault("limits");
        let good = std::fs::read(&v.path).unwrap();
        let (least, most) = (Cost::LEAST, Cost::MOST);
        for (at, bad) in [
            (9, least.memory_kib - 1), (9, most.memory_kib + 1), (9, u32::MAX), (9, 0),
            (13, 0), (13, most.passes + 1), (13, u32::MAX),
            (17, 0), (17, most.lanes + 1), (17, u32::MAX),
        ] {
            let mut file = good.clone();
            file[at..at + 4].copy_from_slice(&bad.to_le_bytes());
            assert!(Header::read(&file).is_err_and(|e| e.to_string() == DAMAGED), "{bad} at {at}");
        }
        assert!(Cost::DESKTOP.is_sensible());
        let mut newer = good.clone();
        newer[8] = VERSION + 1;
        assert!(Header::read(&newer).is_err_and(|e| e.to_string() == NEWER));
    }

    #[test]
    fn a_new_master_password_replaces_the_old_one() {
        let (mut v, old) = vault("change");
        let (new, s) = (random_secret(), random_secret());
        put(&mut v, 7, &s);
        let before = Header::read(&std::fs::read(&v.path).unwrap()).unwrap();
        assert!(v.change_password(&new, &new, Cost::LEAST).is_err(), "needs the old one");
        assert!(v.change_password(&old, &Secret::new("short"), Cost::LEAST).is_err());
        v.change_password(&old, &new, Cost::LEAST).unwrap();
        let after = Header::read(&std::fs::read(&v.path).unwrap()).unwrap();
        assert!(before.salt != after.salt && before.nonce != after.nonce);
        v.lock();
        assert!(v.unlock(&old).is_err());
        v.unlock(&new).unwrap();
        assert!(v.read().unwrap().entries[&7].secret == Some(s));
    }

    #[test]
    fn an_older_vault_is_updated_and_a_newer_one_is_left_alone() {
        let (mut v, master) = vault("schema");
        let s = random_secret();
        put(&mut v, 3, &s);
        let mut contents = v.read().unwrap();
        let rewrite = |v: &Vault, contents: &Contents| write(&v.path, &seal(v.open.as_ref().unwrap(), contents).unwrap()).unwrap();

        contents.version = 0;
        rewrite(&v, &contents);
        v.lock();
        v.unlock(&master).unwrap();
        assert_eq!(v.read().unwrap().version, SCHEMA);
        assert!(v.read().unwrap().entries[&3].secret == Some(s));
        let kept = v.path.with_extension("v0.bak");
        assert!(kept.exists());
        v.change_password(&master, &random_secret(), Cost::LEAST).unwrap();
        assert!(!kept.exists(), "it would still open with the old password");

        contents.version = SCHEMA + 1;
        v.unlock(&master).unwrap_err();
        let (mut v, master) = vault("schema-newer");
        rewrite(&v, &contents);
        let before = std::fs::read(&v.path).unwrap();
        v.lock();
        assert!(v.unlock(&master).is_err_and(|e| e.to_string() == NEWER));
        assert!(std::fs::read(&v.path).unwrap() == before);
    }

    #[test]
    fn hello_opens_the_vault_until_the_password_changes() {
        let (mut v, master) = vault("hello");
        let (s, signature) = (random_secret(), random_secret());
        put(&mut v, 1, &s);
        v.enable_hello(b"challenge", &signature).unwrap();
        v.lock();
        assert!(v.enable_hello(b"challenge", &signature).is_err(), "only an open vault");
        assert_eq!(v.hello_challenge().unwrap(), b"challenge");
        assert!(v.unlock_with_hello(&random_secret()).is_err() && !v.is_open());
        v.unlock_with_hello(&signature).unwrap();
        assert!(v.read().unwrap().entries[&1].secret == Some(s));
        v.change_password(&master, &random_secret(), Cost::LEAST).unwrap();
        assert!(!v.has_hello(), "it held the old key");
    }

    #[test]
    fn a_forgotten_vault_is_put_aside_not_deleted() {
        let (mut v, master) = vault("aside");
        let name = v.set_aside().unwrap();
        assert!(!v.exists() && !v.is_open());
        v.create(&random_secret(), Cost::LEAST).unwrap();
        let mut old = Vault::at(v.path.with_file_name(name));
        old.unlock(&master).unwrap();
    }
}
