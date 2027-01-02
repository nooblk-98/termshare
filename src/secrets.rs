//! Passwords and key passphrases. They are kept in the system's credential store or
//! in the encrypted vault, and never in settings, logs, recordings or exports.

pub mod admin;
mod bitwarden;
pub mod guard;
#[cfg(windows)]
pub mod hello;
mod sync;
mod system;
mod vault;

use crate::library::{Id, SecretPlace};
use serde::Deserialize;
use std::fmt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};
pub use sync::{Login, SyncReport, folder_name};
use vault::{Cost, Entry, Vault};
use zeroize::Zeroize;

/// A password in memory. It does not show up in debug output, cannot be turned into
/// JSON, and is wiped when it is dropped.
#[derive(Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(transparent)]
pub struct Secret(String);

impl Secret {
    pub fn new(s: impl Into<String>) -> Secret {
        Secret(s.into())
    }

    /// The text itself. Use it only to hand the password to its destination.
    pub fn expose(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl Drop for Secret {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(…)")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SecretError {
    /// The vault must be unlocked first, or created if there is none.
    Locked,
    /// This place cannot be used, with the reason in words for the user.
    Unavailable(String),
}

impl SecretError {
    fn because(why: impl Into<String>) -> SecretError {
        SecretError::Unavailable(why.into())
    }
}

impl fmt::Display for SecretError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SecretError::Locked => f.write_str("The vault is locked"),
            SecretError::Unavailable(why) => f.write_str(why),
        }
    }
}

type Result<T, E = SecretError> = std::result::Result<T, E>;

/// Longest password or passphrase that is saved, in bytes. Keeps the vault file readable.
const LONGEST: usize = 4096;

/// How often a sync runs by itself while the vault is open.
const SYNC_EVERY: Duration = Duration::from_secs(15 * 60);
/// How long after a change, so that a few changes go in one sync.
const SYNC_SOON: Duration = Duration::from_secs(5);

/// What the automatic sync has done since the vault was unlocked.
#[derive(Default)]
pub struct AutoSync {
    ran: Option<Instant>,
    changed: Option<Instant>,
    /// A password of the manager is kept in the vault.
    remembered: bool,
    pub running: bool,
    /// Why the last one failed.
    pub error: Option<String>,
}

impl AutoSync {
    fn due(&self) -> bool {
        !self.running
            && match self.ran {
                None => true,
                // A failure waits for the next round, whatever changes.
                Some(ran) => ran.elapsed() >= SYNC_EVERY || self.error.is_none() && self.changed.is_some_and(|at| at.elapsed() >= SYNC_SOON),
            }
    }
}

/// The token of the user's Cloudflare tunnel, in Windows Credential Manager. It has
/// names of its own there, so it cannot meet the password of a login.
fn tunnel_store() -> system::Store {
    system::Store::new(&crate::settings::data_dir().join("tunnel"))
}

pub fn tunnel_token() -> Result<Option<Secret>> {
    tunnel_store().load(1)
}

/// Keep the token, or forget it.
pub fn keep_tunnel_token(token: Option<&Secret>) -> Result<()> {
    match token {
        Some(t) => tunnel_store().save(1, t),
        None => tunnel_store().remove(1),
    }
}

/// Every place a secret can be stored, behind one interface.
pub struct Secrets {
    system: system::Store,
    vault: Mutex<Vault>,
    guard: Mutex<guard::Guard>,
    /// Syncing with the password manager: one at a time, and when it last ran.
    syncing: Mutex<()>,
    pub auto: Mutex<AutoSync>,
    /// The password last put on the clipboard, until it is taken off again.
    copied: Mutex<Option<(u64, Secret)>>,
    copies: AtomicU64,
    /// Names this settings folder, for passkeys. Only Windows has passkeys.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub folder: String,
}

impl Default for Secrets {
    fn default() -> Self {
        Secrets::at(crate::settings::data_dir())
    }
}

impl Secrets {
    pub(crate) fn at(dir: PathBuf) -> Secrets {
        Secrets {
            system: system::Store::new(&dir),
            vault: Mutex::new(Vault::at(dir.join("vault.bin"))),
            guard: Mutex::new(guard::Guard::new(&dir)),
            syncing: Mutex::default(),
            auto: Mutex::default(),
            copied: Mutex::default(),
            copies: AtomicU64::new(0),
            folder: dir.to_string_lossy().into(),
        }
    }

    /// The check before a password is shown. One caller at a time, so guesses cannot run side by side.
    pub fn guard(&self) -> MutexGuard<'_, guard::Guard> {
        self.guard.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Remember a password that was put on the clipboard. The number goes to `uncopy`.
    pub fn copied(&self, secret: Secret) -> u64 {
        let number = self.copies.fetch_add(1, Ordering::SeqCst) + 1;
        *self.copied.lock().unwrap_or_else(|e| e.into_inner()) = Some((number, secret));
        number
    }

    /// Take the copied password off the clipboard, if it is still what is there.
    /// With a number, only when nothing was copied after it.
    pub fn uncopy(&self, number: Option<u64>) {
        self.uncopy_with(number, || {
            let clipboard = arboard::Clipboard::new().ok();
            clipboard.map(|mut c| move |secret: &str| {
                if c.get_text().is_ok_and(|now| now == secret) {
                    let _ = c.clear();
                }
            })
        });
    }

    fn uncopy_with<F: FnOnce(&str)>(&self, number: Option<u64>, clipboard: impl FnOnce() -> Option<F>) {
        let mut copied = self.copied.lock().unwrap_or_else(|e| e.into_inner());
        if copied.as_ref().is_some_and(|(n, _)| number.is_none_or(|want| want == *n))
            && let Some((_, secret)) = copied.take()
            && let Some(clear) = clipboard()
        {
            clear(secret.expose());
        }
    }

    fn vault(&self) -> MutexGuard<'_, Vault> {
        self.vault.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The saved secret of a login, or `None` when there is none.
    pub fn load(&self, credential: Id, place: SecretPlace) -> Result<Option<Secret>> {
        match place {
            SecretPlace::Ask => Ok(None),
            SecretPlace::System => self.system.load(credential),
            SecretPlace::Vault => {
                let mut v = self.vault();
                if !v.exists() {
                    return Ok(None);
                }
                Ok(v.read()?.entries.get(&credential).and_then(|e| e.secret.clone()))
            }
        }
    }

    /// Whether a secret is saved. Looking does not keep the vault from locking.
    pub fn has(&self, credential: Id, place: SecretPlace) -> Result<bool> {
        if place != SecretPlace::Vault {
            return Ok(self.load(credential, place)?.is_some());
        }
        let mut v = self.vault();
        Ok(v.exists() && v.peek()?.entries.get(&credential).is_some_and(|e| e.secret.is_some()))
    }

    pub fn save(&self, credential: Id, place: SecretPlace, secret: &Secret) -> Result<()> {
        if secret.is_empty() {
            return Err(SecretError::because("There is no password to save"));
        }
        if secret.expose().len() > LONGEST {
            return Err(SecretError::because("This password is too long to save"));
        }
        match place {
            SecretPlace::Ask => Err(SecretError::because("This login is set to ask every time")),
            SecretPlace::System => self.system.save(credential, secret),
            SecretPlace::Vault => {
                self.vault().change(|c| {
                    let item = c.entries.remove(&credential).and_then(|e| e.item);
                    c.entries.insert(credential, Entry { secret: Some(secret.clone()), changed: now(), item });
                })?;
                self.auto().changed = Some(Instant::now());
                Ok(())
            }
        }
    }

    /// Forget a secret. It is fine when there is none.
    pub fn remove(&self, credential: Id, place: SecretPlace) -> Result<()> {
        match place {
            SecretPlace::Ask => Ok(()),
            SecretPlace::System => self.system.remove(credential),
            SecretPlace::Vault => {
                let mut v = self.vault();
                if !v.exists() || !v.read()?.entries.contains_key(&credential) {
                    return Ok(());
                }
                v.change(|c| {
                    // A synced password leaves a note behind, or the next sync would bring it back.
                    if let Some(item) = c.entries.remove(&credential).and_then(|e| e.item) {
                        c.entries.insert(credential, Entry { secret: None, changed: now(), item: Some(item) });
                    }
                })
            }
        }
    }

    // ---------- the vault ----------

    pub fn vault_exists(&self) -> bool {
        self.vault().exists()
    }

    pub fn vault_open(&self) -> bool {
        self.vault().is_open()
    }

    pub fn create_vault(&self, password: &Secret) -> Result<()> {
        self.vault().create(password, Cost::DESKTOP)
    }

    pub fn unlock_vault(&self, password: &Secret) -> Result<()> {
        self.vault().unlock(password)?;
        self.unlocked();
        Ok(())
    }

    fn unlocked(&self) {
        let remembered = self.vault().peek().is_ok_and(|c| c.manager.is_some());
        *self.auto() = AutoSync { remembered, ..AutoSync::default() };
        self.guard().remember();
    }

    /// Nothing that came from being unlocked outlasts it.
    fn locked(&self) {
        self.guard().forget();
        *self.auto() = AutoSync::default();
    }

    // ---------- Windows Hello ----------

    pub fn hello_set_up(&self) -> bool {
        self.vault().has_hello()
    }

    /// `sign` asks Windows Hello. The vault is not held while the user answers.
    pub fn enable_hello(&self, sign: impl FnOnce(&[u8]) -> Result<Secret, String>) -> Result<(), String> {
        if !self.vault_open() {
            return Err("Unlock the vault first".into());
        }
        let challenge: [u8; 32] = vault::random().map_err(|e| e.to_string())?;
        let signature = sign(&challenge)?;
        self.vault().enable_hello(&challenge, &signature).map_err(|e| e.to_string())
    }

    pub fn disable_hello(&self) {
        self.vault().disable_hello();
    }

    pub fn unlock_with_hello(&self, sign: impl FnOnce(&[u8]) -> Result<Secret, String>) -> Result<(), String> {
        let challenge = self.vault().hello_challenge().map_err(|e| e.to_string())?;
        let signature = sign(&challenge)?;
        self.vault().unlock_with_hello(&signature).map_err(|e| e.to_string())?;
        self.unlocked();
        Ok(())
    }

    pub fn change_vault_password(&self, now: &Secret, new: &Secret) -> Result<()> {
        self.vault().change_password(now, new, Cost::DESKTOP)
    }

    pub fn lock_vault(&self) {
        self.vault().lock();
        self.locked();
    }

    /// Lock the vault when it was not used for `minutes`. True when it was locked just now.
    pub fn lock_if_idle(&self, minutes: Option<u32>) -> bool {
        let Some(minutes) = minutes else { return false };
        // A busy vault is in use. Waiting for it here would hold up the window.
        let Ok(mut v) = self.vault.try_lock() else { return false };
        let idle = v.is_open() && v.unused_for() >= Duration::from_secs(60 * minutes as u64);
        if idle {
            v.lock();
            drop(v);
            self.locked();
        }
        idle
    }

    /// Put the vault file aside, so a new one can be made. Returns the name it has now.
    pub fn set_vault_aside(&self) -> Result<String> {
        self.vault().set_aside()
    }

    // ---------- password manager ----------

    /// The Bitwarden program is installed on this PC.
    pub fn manager_found(&self) -> bool {
        bitwarden::find().is_some()
    }

    pub fn manager_open(&self) -> bool {
        self.vault().manager_key().is_some()
    }

    /// The key from the password manager lasts only as long as the vault stays open.
    pub fn open_manager(&self, password: &Secret) -> Result<(), String> {
        const FIRST: &str = "Unlock the vault first";
        if !self.vault_open() {
            return Err(FIRST.into());
        }
        // Without holding the vault: the program can take long.
        let key = sync::Manager::unlock(&bitwarden::find().ok_or(bitwarden::MISSING)?, password)?;
        self.vault().set_manager_key(Some(key)).map_err(|_| FIRST.into())
    }

    pub fn close_manager(&self) {
        let _ = self.vault().set_manager_key(None);
    }

    /// Keep the manager's master password in the vault, or forget it with `None`.
    pub fn remember_manager(&self, password: Option<&Secret>) -> Result<(), String> {
        self.vault().change(|c| c.manager = password.cloned()).map_err(|e| e.to_string())?;
        self.auto().remembered = password.is_some();
        Ok(())
    }

    pub fn manager_remembered(&self) -> bool {
        self.auto().remembered
    }

    /// Open the manager with the remembered password, if it is not open yet.
    pub fn reopen_manager(&self) -> Result<(), String> {
        if self.manager_open() {
            return Ok(());
        }
        let kept = self.vault().peek().map_err(|e| e.to_string())?.manager;
        self.open_manager(&kept.ok_or(bitwarden::LOCKED)?)
    }

    pub fn auto(&self) -> MutexGuard<'_, AutoSync> {
        self.auto.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// True when a sync should start by itself now. It is then marked as running.
    pub fn take_auto_sync(&self) -> bool {
        // A busy vault can wait for the next second.
        let open = self.vault.try_lock().is_ok_and(|v| v.is_open() && (v.manager_key().is_some() || self.auto().remembered));
        let mut auto = self.auto();
        let take = open && auto.due();
        auto.running |= take;
        take
    }

    /// Bring the vault and the password manager in line, for these logins.
    pub fn sync(&self, logins: &[Login]) -> Result<SyncReport, String> {
        // Two at once would add the same item twice.
        let _one = self.syncing.lock().unwrap_or_else(|e| e.into_inner());
        let used = self.vault().last_used();
        let done = (|| {
            let key = self.vault().manager_key().cloned().ok_or(bitwarden::LOCKED)?;
            sync::run(&self.vault, logins, &bitwarden::find().ok_or(bitwarden::MISSING)?, &key)
        })();
        self.vault().set_last_used(used);
        if done.as_ref().is_err_and(|e| e == bitwarden::LOCKED) {
            self.close_manager();
        }
        self.synced(done.as_ref().err().cloned());
        done
    }

    /// Note how a sync ended.
    pub fn synced(&self, error: Option<String>) {
        let mut auto = self.auto();
        (auto.ran, auto.changed, auto.running, auto.error) = (Some(Instant::now()), None, false, error);
    }
}

/// Milliseconds since 1970.
fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A random password, so tests never hold a real one.
    pub fn random_secret() -> Secret {
        Secret::new(format!("{:032x}é", rand::random::<u128>()))
    }

    pub fn temp_dir(name: &str) -> PathBuf {
        let dir = crate::settings::data_dir().join(format!("{name}-{:x}", rand::random::<u64>()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn a_secret_does_not_show_itself() {
        let s = random_secret();
        let err = SecretError::because("x");
        assert!(!format!("{s:?} {:?} {err:?} {err}", Some(s.clone())).contains(s.expose()));
        let secrets = Secrets::at(temp_dir("debug"));
        assert!(secrets.save(1, SecretPlace::System, &Secret::default()).is_err());
        assert!(secrets.save(1, SecretPlace::Ask, &s).is_err_and(|e| !e.to_string().contains(s.expose())));
    }

    #[test]
    fn a_locked_vault_gives_nothing_and_takes_nothing() {
        let secrets = Secrets::at(temp_dir("locked"));
        let (master, s) = (random_secret(), random_secret());
        assert_eq!(secrets.load(1, SecretPlace::Vault), Ok(None), "no vault holds no password");
        assert_eq!(secrets.save(1, SecretPlace::Vault, &s), Err(SecretError::Locked));
        assert_eq!(secrets.remove(1, SecretPlace::Vault), Ok(()));

        secrets.vault().create(&master, Cost::LEAST).unwrap();
        secrets.save(1, SecretPlace::Vault, &s).unwrap();
        assert_eq!(secrets.load(1, SecretPlace::Vault), Ok(Some(s.clone())));
        assert_eq!(secrets.load(1, SecretPlace::Ask), Ok(None));
        assert_eq!((secrets.has(1, SecretPlace::Vault), secrets.has(2, SecretPlace::Vault)), (Ok(true), Ok(false)));
        secrets.vault().set_manager_key(Some(random_secret())).unwrap();
        secrets.change_vault_password(&master, &master).unwrap();
        assert!(secrets.manager_open(), "a new master password keeps the sync open");

        secrets.lock_vault();
        assert!(!secrets.vault_open() && !secrets.manager_open());
        assert_eq!(secrets.has(1, SecretPlace::Vault), Err(SecretError::Locked));
        assert_eq!(secrets.load(1, SecretPlace::Vault), Err(SecretError::Locked));
        assert_eq!(secrets.save(1, SecretPlace::Vault, &s), Err(SecretError::Locked));
        assert_eq!(secrets.remove(1, SecretPlace::Vault), Err(SecretError::Locked));

        secrets.unlock_vault(&master).unwrap();
        assert_eq!(secrets.load(1, SecretPlace::Vault), Ok(Some(s)));
        secrets.remove(1, SecretPlace::Vault).unwrap();
        assert_eq!(secrets.load(1, SecretPlace::Vault), Ok(None));
    }

    #[test]
    fn a_remembered_manager_password_stays_in_the_vault() {
        let dir = temp_dir("remember");
        let secrets = Secrets::at(dir.clone());
        let (master, bw) = (random_secret(), random_secret());
        secrets.vault().create(&master, Cost::LEAST).unwrap();
        assert!(!secrets.take_auto_sync(), "nothing to sync with");
        secrets.remember_manager(Some(&bw)).unwrap();
        assert!(!std::fs::read(dir.join("vault.bin")).unwrap().windows(bw.expose().len()).any(|w| w == bw.expose().as_bytes()));
        secrets.lock_vault();
        assert!(!secrets.take_auto_sync(), "not while locked");
        secrets.unlock_vault(&master).unwrap();
        assert!(secrets.guard().recent() && secrets.manager_remembered());
        assert!(secrets.take_auto_sync() && !secrets.take_auto_sync(), "one at a time");
        secrets.synced(Some("no".into()));
        secrets.save(1, SecretPlace::Vault, &random_secret()).unwrap();
        assert!(!secrets.take_auto_sync(), "a failure waits");
        secrets.lock_vault();
        assert!(!secrets.guard().recent());
    }

    #[test]
    fn an_unused_vault_locks_by_itself() {
        let secrets = Secrets::at(temp_dir("idle"));
        secrets.vault().create(&random_secret(), Cost::LEAST).unwrap();
        assert!(!secrets.lock_if_idle(None));
        assert!(!secrets.lock_if_idle(Some(1)));
        assert!(secrets.vault_open());
        assert!(secrets.lock_if_idle(Some(0)));
        assert!(!secrets.vault_open());
        assert!(!secrets.lock_if_idle(Some(0)), "only once");
    }

    #[test]
    fn only_the_latest_copy_is_taken_off_the_clipboard() {
        let secrets = Secrets::at(temp_dir("copy"));
        let (a, b) = (random_secret(), random_secret());
        let first = secrets.copied(a);
        let second = secrets.copied(b.clone());
        let cleared = std::cell::RefCell::new(vec![]);
        let clipboard = || Some(|s: &str| cleared.borrow_mut().push(s.to_string()));
        secrets.uncopy_with(Some(first), clipboard);
        assert!(cleared.borrow().is_empty(), "the newer one keeps its own time");
        secrets.uncopy_with(Some(second), clipboard);
        secrets.uncopy_with(None, clipboard);
        assert_eq!(*cleared.borrow(), [b.expose()]);
    }

    #[test]
    fn only_a_use_puts_off_locking() {
        let secrets = Secrets::at(temp_dir("peek"));
        secrets.vault().create(&random_secret(), Cost::LEAST).unwrap();
        secrets.save(1, SecretPlace::Vault, &random_secret()).unwrap();
        std::thread::sleep(Duration::from_millis(40));
        assert!(secrets.has(1, SecretPlace::Vault).unwrap());
        assert!(secrets.vault().unused_for() >= Duration::from_millis(40));
        secrets.load(1, SecretPlace::Vault).unwrap();
        assert!(secrets.vault().unused_for() < Duration::from_millis(40));
        assert!(secrets.save(1, SecretPlace::Vault, &Secret::new("x".repeat(LONGEST + 1))).is_err());
    }
}
