//! Saved passwords and the vault. A password comes back to the page in one way only:
//! through `hand_out`, which runs the check the user chose. No error holds one.

use super::{Hubs, Result};
use crate::hub::{Hub, Source};
use crate::library::{Auth, Credential, Id, SecretPlace};
use crate::secrets::guard::{Method, Passkey};
use crate::secrets::{Login, Secret, SecretError, SyncReport, folder_name};
use serde::{Serialize, Serializer};
use std::time::Duration;
use tauri::{AppHandle, Emitter, WebviewWindow};
use ts_rs::TS;

/// How long a copied password stays on the clipboard.
const ON_CLIPBOARD: Duration = Duration::from_secs(30);

/// A password on its way to the screen, after the check.
pub struct Shown(Secret);

impl Serialize for Shown {
    fn serialize<S: Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(self.0.expose())
    }
}

#[derive(Serialize, TS, Clone, Copy, Debug)]
#[ts(export)]
pub struct Protection {
    /// `None` when the setting cannot be read. Passwords then stay hidden.
    pub method: Option<Method>,
    pub passkey_available: bool,
    pub admin_available: bool,
    /// A check passed a moment ago, so showing a password asks nothing.
    pub recent: bool,
}

#[derive(Serialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum SecretState {
    Saved,
    None,
    /// The vault must be unlocked to know.
    Locked,
    /// This place cannot be used on this PC.
    Unavailable,
}

/// A login that has a place for its password.
#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[ts(export)]
pub struct SavedSecret {
    pub credential: Id,
    pub place: SecretPlace,
    pub state: SecretState,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[ts(export)]
pub struct VaultState {
    pub exists: bool,
    pub open: bool,
    /// The program of the password manager is on this PC.
    pub manager_found: bool,
    /// Its master password was given since the vault was unlocked.
    pub manager_open: bool,
    /// Windows Hello can be set up to open the vault.
    pub hello_available: bool,
    /// It is set up.
    pub hello: bool,
    /// The manager's master password is kept in the vault.
    pub manager_remembered: bool,
    pub syncing: bool,
    /// Why the last sync failed.
    pub sync_error: Option<String>,
}

fn state(hub: &Hub) -> VaultState {
    let s = &hub.secrets;
    #[cfg(windows)]
    let hello_available = crate::secrets::hello::can_open_vault();
    #[cfg(not(windows))]
    let hello_available = false;
    let (syncing, sync_error) = {
        let auto = s.auto();
        (auto.running, auto.error.clone())
    };
    VaultState {
        exists: s.vault_exists(),
        open: s.vault_open(),
        manager_found: s.manager_found(),
        manager_open: s.manager_open(),
        hello_available,
        hello: s.hello_set_up(),
        manager_remembered: s.manager_remembered(),
        syncing,
        sync_error,
    }
}

/// Tell the page after every change to the vault or the saved passwords.
pub(super) fn announce(app: &AppHandle, hub: &Hub) {
    let _ = app.emit("vault", state(hub));
}

fn note(hub: &Hub, text: impl Into<String>) {
    hub.log(Source::System, "you", 0, text);
}

/// Called every second by the window.
pub fn lock_if_idle(app: &AppHandle, hub: &Hub) {
    let minutes = hub.settings.lock().unwrap_or_else(|e| e.into_inner()).vault.lock_after_minutes;
    if hub.secrets.lock_if_idle(minutes) {
        hub.log(Source::System, "system", 0, "locked the vault, it was not used for a while");
        announce(app, hub);
    }
}

fn login(hub: &Hub, credential: Id) -> Option<Credential> {
    hub.settings.lock().unwrap_or_else(|e| e.into_inner()).library.credential(credential).cloned()
}

fn known(hub: &Hub, credential: Id) -> Result<Credential> {
    login(hub, credential).ok_or_else(|| "This login is not in your list any more.".to_string())
}

/// Errors are full sentences on screen.
fn words(e: SecretError) -> String {
    format!("{e}.")
}

fn look(hub: &Hub, c: &Credential) -> SecretState {
    match hub.secrets.has(c.id, c.auth.secret_place()) {
        Ok(true) => SecretState::Saved,
        Ok(false) => SecretState::None,
        Err(SecretError::Locked) => SecretState::Locked,
        Err(SecretError::Unavailable(_)) => SecretState::Unavailable,
    }
}

fn other(place: SecretPlace) -> SecretPlace {
    if place == SecretPlace::Vault { SecretPlace::System } else { SecretPlace::Vault }
}

fn set_place(hub: &Hub, credential: Id, to: SecretPlace) {
    hub.update_settings(|s| {
        if let Some(c) = s.library.credentials.iter_mut().find(|c| c.id == credential) {
            match &mut c.auth {
                Auth::Key { passphrase: place, .. } | Auth::Password { secret: place } => *place = to,
                Auth::Agent => {}
            }
        }
    });
}

pub(crate) fn save(hub: &Hub, credential: Id, secret: &Secret) -> Result<()> {
    let c = known(hub, credential)?;
    if c.auth == Auth::Agent {
        return Err("This login uses the SSH agent, which needs no password.".into());
    }
    let mut place = c.auth.secret_place();
    // Saving for a login that asks every time puts it where new passwords go.
    if place == SecretPlace::Ask {
        place = hub.settings.lock().unwrap_or_else(|e| e.into_inner()).vault.keep_new;
    }
    hub.secrets.save(c.id, place, secret).map_err(|e| {
        if e == SecretError::Locked && !hub.secrets.vault_exists() { "Create the vault first, under Settings, Passwords.".into() } else { words(e) }
    })?;
    if place != c.auth.secret_place() {
        set_place(hub, c.id, place);
    }
    // No older copy stays behind in the other place. A locked vault keeps its own.
    let _ = hub.secrets.remove(c.id, other(place));
    note(hub, format!("saved the password of {}", c.name));
    Ok(())
}

fn forget(hub: &Hub, credential: Id) -> Result<()> {
    let found = login(hub, credential);
    match found.as_ref().map(|c| c.auth.secret_place()) {
        Some(place @ (SecretPlace::System | SecretPlace::Vault)) => {
            hub.secrets.remove(credential, place).map_err(words)?;
            let _ = hub.secrets.remove(credential, other(place));
        }
        // A deleted login, or one set to ask since: where its password was is not known.
        _ => {
            let system = hub.secrets.remove(credential, SecretPlace::System);
            system.and(hub.secrets.remove(credential, SecretPlace::Vault)).map_err(words)?;
        }
    }
    if let Some(c) = found {
        note(hub, format!("forgot the password of {}", c.name));
    }
    Ok(())
}

/// Move a saved password: first store it in the new place, and only then remove the old one.
/// Moving out of the vault makes a password readable by other programs, so it passes the
/// same check as seeing it.
fn relocate(hub: &Hub, credential: Id, to: SecretPlace, proof: Option<&Secret>, passkey: &dyn Passkey) -> Result<()> {
    let c = known(hub, credential)?;
    let from = c.auth.secret_place();
    if to == SecretPlace::Ask {
        return Err("Use Forget to stop saving this password.".into());
    }
    if from == to {
        return Ok(());
    }
    let _approved = match from {
        SecretPlace::Vault => Some(hub.secrets.guard().approve(proof, passkey).map_err(|e| format!("{e}."))?),
        _ => None,
    };
    let secret = hub.secrets.load(c.id, from).map_err(words)?.ok_or("There is no saved password to move.")?;
    hub.secrets.save(c.id, to, &secret).map_err(words)?;
    set_place(hub, c.id, to);
    note(hub, format!("moved the password of {} to {}", c.name, if to == SecretPlace::Vault { "the vault" } else { "Windows Credential Manager" }));
    hub.secrets.remove(c.id, from).map_err(words)
}

/// The one way a saved password leaves its store towards the page or the clipboard.
fn hand_out(hub: &Hub, credential: Id, proof: Option<&Secret>, passkey: &dyn Passkey) -> Result<(Credential, Secret)> {
    let c = known(hub, credential)?;
    let place = c.auth.secret_place();
    // Before the check, so that nobody proves who they are for nothing.
    if place == SecretPlace::Vault && !hub.secrets.vault_open() {
        return Err("Unlock the vault first.".into());
    }
    approve_to_see(hub, &c, "password", proof, passkey)?;
    let secret = hub.secrets.load(c.id, place).map_err(words)?.ok_or("There is no saved password for this login.")?;
    Ok((c, secret))
}

fn approve_to_see(hub: &Hub, c: &Credential, what: &str, proof: Option<&Secret>, passkey: &dyn Passkey) -> Result<()> {
    hub.secrets.guard().approve_recent(proof, passkey).map(drop).map_err(|e| {
        note(hub, format!("did not pass the check to see the {what} of {}", c.name));
        format!("{e}.")
    })
}

/// The private key of a login, from its file, after the same check as a password.
fn hand_out_key(hub: &Hub, credential: Id, proof: Option<&Secret>, passkey: &dyn Passkey) -> Result<(Credential, Secret)> {
    let c = known(hub, credential)?;
    let Auth::Key { path, .. } = &c.auth else {
        return Err("This credential has no key file.".into());
    };
    approve_to_see(hub, &c, "private key", proof, passkey)?;
    let key = crate::keys::read_private(path)?;
    Ok((c, key))
}

/// Put a secret on the clipboard, and take it off again after a while.
fn to_clipboard(hub: &std::sync::Arc<Hub>, secret: Secret) -> Result<()> {
    super::setup::copy_secret(secret.expose().to_string())?;
    let number = hub.secrets.copied(secret);
    let hub = hub.clone();
    std::thread::spawn(move || {
        std::thread::sleep(ON_CLIPBOARD);
        hub.secrets.uncopy(Some(number));
    });
    Ok(())
}

fn reveal(hub: &Hub, credential: Id, proof: Option<&Secret>, passkey: &dyn Passkey) -> Result<Shown> {
    let (c, secret) = hand_out(hub, credential, proof, passkey)?;
    note(hub, format!("viewed the password of {}", c.name));
    Ok(Shown(secret))
}

/// The passkey dialog of this system, on top of `window`.
fn passkeys(hub: &Hub, window: &WebviewWindow) -> Box<dyn Passkey> {
    #[cfg(windows)]
    {
        let window = window.hwnd().map_or(0, |h| h.0 as isize);
        Box::new(crate::secrets::hello::Hello { window, folder: hub.secrets.folder.clone() })
    }
    #[cfg(not(windows))]
    {
        let _ = (hub, window);
        Box::new(NoPasskeys)
    }
}

#[cfg(not(windows))]
struct NoPasskeys;

#[cfg(not(windows))]
impl Passkey for NoPasskeys {
    fn create(&self, _: &[u8]) -> Result<Vec<u8>> {
        Err("Passkeys need Windows".into())
    }

    fn sign(&self, _: &[u8], _: &[u8]) -> Result<crate::secrets::guard::Assertion> {
        Err("Passkeys need Windows".into())
    }
}

fn list(hub: &Hub) -> Vec<SavedSecret> {
    let all = hub.settings.lock().unwrap_or_else(|e| e.into_inner()).library.credentials.clone();
    all.iter().filter(|c| c.auth.secret_place() != SecretPlace::Ask).map(|c| SavedSecret { credential: c.id, place: c.auth.secret_place(), state: look(hub, c) }).collect()
}

// ---------- passwords ----------

/// Save the password or key passphrase of a login, in the place its settings name.
#[tauri::command(async)]
pub fn save_secret(app: AppHandle, hub: Hubs, credential: Id, secret: Secret) -> Result<()> {
    let done = save(&hub, credential, &secret);
    announce(&app, &hub);
    done
}

#[tauri::command(async)]
pub fn forget_secret(app: AppHandle, hub: Hubs, credential: Id) -> Result<()> {
    let done = forget(&hub, credential);
    announce(&app, &hub);
    done
}

#[tauri::command(async)]
pub fn secret_state(hub: Hubs, credential: Id) -> SecretState {
    login(&hub, credential).map_or(SecretState::None, |c| look(&hub, &c))
}

#[tauri::command(async)]
pub fn saved_secrets(hub: Hubs) -> Vec<SavedSecret> {
    list(&hub)
}

#[tauri::command(async)]
pub fn move_secret(app: AppHandle, window: WebviewWindow, hub: Hubs, credential: Id, place: SecretPlace, proof: Option<Secret>) -> Result<()> {
    let done = relocate(&hub, credential, place, proof.as_ref(), &*passkeys(&hub, &window));
    announce(&app, &hub);
    done
}

#[tauri::command(async)]
pub fn set_keep_new(hub: Hubs, place: SecretPlace) {
    if place != SecretPlace::Ask {
        hub.update_settings(|s| s.vault.keep_new = place);
    }
}

// ---------- seeing a password ----------

#[tauri::command(async)]
pub fn reveal_secret(window: WebviewWindow, hub: Hubs, credential: Id, proof: Option<Secret>) -> Result<Shown> {
    reveal(&hub, credential, proof.as_ref(), &*passkeys(&hub, &window))
}

#[tauri::command(async)]
pub fn copy_saved_secret(window: WebviewWindow, hub: Hubs, credential: Id, proof: Option<Secret>) -> Result<()> {
    let (c, secret) = hand_out(&hub, credential, proof.as_ref(), &*passkeys(&hub, &window))?;
    to_clipboard(&hub, secret)?;
    note(&hub, format!("copied the password of {}", c.name));
    Ok(())
}

#[tauri::command(async)]
pub fn reveal_private_key(window: WebviewWindow, hub: Hubs, credential: Id, proof: Option<Secret>) -> Result<Shown> {
    let (c, key) = hand_out_key(&hub, credential, proof.as_ref(), &*passkeys(&hub, &window))?;
    note(&hub, format!("viewed the private key of {}", c.name));
    Ok(Shown(key))
}

#[tauri::command(async)]
pub fn copy_private_key(window: WebviewWindow, hub: Hubs, credential: Id, proof: Option<Secret>) -> Result<()> {
    let (c, key) = hand_out_key(&hub, credential, proof.as_ref(), &*passkeys(&hub, &window))?;
    to_clipboard(&hub, key)?;
    note(&hub, format!("copied the private key of {}", c.name));
    Ok(())
}

#[tauri::command(async)]
pub fn protection(hub: Hubs) -> Protection {
    #[cfg(windows)]
    let passkey_available = crate::secrets::hello::available();
    #[cfg(not(windows))]
    let passkey_available = false;
    let guard = hub.secrets.guard();
    Protection { method: guard.method(), passkey_available, admin_available: cfg!(windows), recent: guard.recent() }
}

/// Choose the check before a password is shown. `proof` passes the present one.
#[tauri::command(async)]
pub fn set_protection(app: AppHandle, window: WebviewWindow, hub: Hubs, method: Method, new: Option<Secret>, proof: Option<Secret>) -> Result<()> {
    let passkey = passkeys(&hub, &window);
    hub.secrets.guard().protect(method, new.as_ref(), proof.as_ref(), &*passkey).map_err(|e| format!("{e}."))?;
    note(&hub, "changed the check before saved passwords are shown");
    announce(&app, &hub);
    Ok(())
}

/// For a forgotten PIN or password: a Windows administrator turns the check off.
#[tauri::command(async)]
pub fn protection_off_as_admin(app: AppHandle, hub: Hubs) -> Result<()> {
    #[cfg(windows)]
    {
        hub.secrets.guard().off_as_admin(&crate::secrets::admin::Uac).map_err(|e| format!("{e}."))?;
        note(&hub, "turned off the check before saved passwords are shown, as a Windows administrator");
        announce(&app, &hub);
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = (app, hub);
        Err("This needs Windows.".into())
    }
}

// ---------- vault ----------

#[tauri::command(async)]
pub fn vault_state(hub: Hubs) -> VaultState {
    state(&hub)
}

#[tauri::command(async)]
pub fn create_vault(app: AppHandle, hub: Hubs, password: Secret) -> Result<()> {
    hub.secrets.create_vault(&password).map_err(words)?;
    note(&hub, "created the vault");
    announce(&app, &hub);
    Ok(())
}

#[tauri::command(async)]
pub fn unlock_vault(app: AppHandle, hub: Hubs, password: Secret) -> Result<()> {
    hub.secrets.unlock_vault(&password).map_err(words)?;
    note(&hub, "unlocked the vault");
    announce(&app, &hub);
    hub.retry_locked();
    Ok(())
}

#[tauri::command(async)]
pub fn lock_vault(app: AppHandle, hub: Hubs) {
    hub.secrets.lock_vault();
    note(&hub, "locked the vault");
    announce(&app, &hub);
}

#[tauri::command(async)]
pub fn change_vault_password(app: AppHandle, hub: Hubs, current: Secret, new: Secret) -> Result<()> {
    hub.secrets.change_vault_password(&current, &new).map_err(words)?;
    note(&hub, "changed the master password of the vault");
    announce(&app, &hub);
    Ok(())
}

/// For a forgotten master password: put the vault file aside. Returns its new name.
#[tauri::command(async)]
pub fn start_vault_over(app: AppHandle, hub: Hubs) -> Result<String> {
    let name = hub.secrets.set_vault_aside().map_err(words)?;
    note(&hub, format!("put the vault aside as {name}"));
    announce(&app, &hub);
    Ok(name)
}

#[tauri::command(async)]
pub fn set_lock_time(hub: Hubs, minutes: Option<u32>) {
    hub.update_settings(|s| s.vault.lock_after_minutes = minutes.map(|m| m.clamp(1, 24 * 60)));
}

// ---------- unlocking with Windows Hello ----------

#[cfg(windows)]
fn hello_sign(hub: &Hub, challenge: &[u8], create: bool) -> Result<Secret> {
    crate::secrets::hello::sign_for_vault(&hub.secrets.folder, challenge, create)
}

#[cfg(not(windows))]
fn hello_sign(_: &Hub, _: &[u8], _: bool) -> Result<Secret> {
    Err("Windows Hello needs Windows".into())
}

#[tauri::command(async)]
pub fn enable_hello_unlock(app: AppHandle, hub: Hubs) -> Result<()> {
    hub.secrets.enable_hello(|challenge| hello_sign(&hub, challenge, true)).map_err(|e| format!("{e}."))?;
    note(&hub, "set up Windows Hello to unlock the vault");
    announce(&app, &hub);
    Ok(())
}

#[tauri::command(async)]
pub fn disable_hello_unlock(app: AppHandle, hub: Hubs) {
    hub.secrets.disable_hello();
    note(&hub, "turned off unlocking the vault with Windows Hello");
    announce(&app, &hub);
}

#[tauri::command(async)]
pub fn unlock_vault_hello(app: AppHandle, hub: Hubs) -> Result<()> {
    hub.secrets.unlock_with_hello(|challenge| hello_sign(&hub, challenge, false)).map_err(|e| format!("{e}."))?;
    note(&hub, "unlocked the vault with Windows Hello");
    announce(&app, &hub);
    hub.retry_locked();
    Ok(())
}

// ---------- password manager ----------

/// Give the password manager's master password, and from now on sync with it.
/// Syncing sends the passwords of the vault to whatever account that program is signed in
/// to, so it passes the same check as seeing them. With `remember` the password is kept in
/// the vault, and syncing goes on by itself.
#[tauri::command(async)]
pub fn sync_connect(app: AppHandle, window: WebviewWindow, hub: Hubs, password: Secret, remember: bool, proof: Option<Secret>) -> Result<()> {
    let passkey = passkeys(&hub, &window);
    let _approved = hub.secrets.guard().approve(proof.as_ref(), &*passkey).map_err(|e| format!("{e}."))?;
    hub.secrets.open_manager(&password).map_err(|e| format!("{e}."))?;
    hub.secrets.remember_manager(remember.then_some(&password)).map_err(|e| format!("{e}."))?;
    hub.update_settings(|s| s.vault.sync_with = Some("bitwarden".into()));
    announce(&app, &hub);
    Ok(())
}

#[tauri::command(async)]
pub fn sync_stop(app: AppHandle, hub: Hubs) {
    hub.secrets.close_manager();
    // A locked vault forgets it once it is open again.
    let _ = hub.secrets.remember_manager(None);
    hub.update_settings(|s| s.vault.sync_with = None);
    announce(&app, &hub);
}

fn sync_now(hub: &Hub) -> Result<SyncReport> {
    let logins: Vec<Login> = {
        let s = hub.settings.lock().unwrap_or_else(|e| e.into_inner());
        if s.vault.sync_with.is_none() {
            return Err("Connect a password manager first.".into());
        }
        s.library.credentials.iter().filter(|c| c.auth.secret_place() == SecretPlace::Vault).map(|c| Login { id: c.id, name: c.name.clone(), user: c.user.clone(), folder: folder_name(s.library.home(c.id)) }).collect()
    };
    let done = hub.secrets.sync(&logins).map_err(|e| format!("{e}."));
    if done.is_ok() {
        hub.update_settings(|s| s.vault.last_sync = Some(chrono::Local::now().to_rfc3339()));
    }
    done
}

fn note_sync(hub: &Hub, r: &SyncReport) {
    note(hub, format!("synced the vault with Bitwarden: {} sent, {} received", r.sent.len(), r.received.len()));
}

#[tauri::command(async)]
pub fn sync_vault(app: AppHandle, hub: Hubs) -> Result<SyncReport> {
    // With a remembered password it may not have been opened yet.
    let done = hub.secrets.reopen_manager().map_err(|e| format!("{e}.")).and_then(|()| sync_now(&hub));
    if let Ok(r) = &done {
        note_sync(&hub, r);
    }
    announce(&app, &hub);
    done
}

/// Called every second by the window: sync by itself when it is time.
pub fn auto_sync(app: &AppHandle, hub: &std::sync::Arc<Hub>) {
    if hub.settings.lock().unwrap_or_else(|e| e.into_inner()).vault.sync_with.is_none() {
        if hub.secrets.manager_remembered() && hub.secrets.vault_open() {
            let _ = hub.secrets.remember_manager(None);
        }
        return;
    }
    if !hub.secrets.take_auto_sync() {
        return;
    }
    announce(app, hub);
    let (app, hub) = (app.clone(), hub.clone());
    std::thread::spawn(move || {
        match hub.secrets.reopen_manager() {
            Err(e) => hub.secrets.synced(Some(format!("{e}."))),
            Ok(()) => {
                // Only a sync that did something is worth a line in the log.
                if let Ok(r) = sync_now(&hub)
                    && !(r.sent.is_empty() && r.received.is_empty() && r.moved.is_empty())
                {
                    note_sync(&hub, &r);
                }
            }
        }
        announce(&app, &hub);
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::secrets::tests::random_secret;
    use crate::settings::{Settings, data_dir};

    #[test]
    fn passwords_reach_only_their_store() {
        let mut settings = Settings::default();
        let mut add = |name: &str, auth: Auth| {
            let id = settings.library.new_id();
            settings.library.credentials.push(Credential { id, name: name.into(), user: "u".into(), auth, global: false });
            id
        };
        let a = add("Admin", Auth::Password { secret: SecretPlace::Vault });
        let key = add("Key", Auth::Key { path: "k".into(), passphrase: SecretPlace::Vault });
        let ask = add("Ask", Auth::Password { secret: SecretPlace::Ask });
        let agent = add("Agent", Auth::Agent);
        settings.vault.keep_new = SecretPlace::Vault;
        let hub = Hub::new(settings, "t".into());
        let (master, one, two) = (random_secret(), random_secret(), random_secret());
        let states = || [a, key, ask].map(|id| look(&hub, &known(&hub, id).unwrap()));

        assert_eq!(states(), [SecretState::None; 3]);
        assert!(save(&hub, a, &one).is_err_and(|e| e.starts_with("Create the vault")));
        hub.secrets.create_vault(&master).unwrap();
        save(&hub, a, &one).unwrap();
        save(&hub, key, &two).unwrap();
        assert!(save(&hub, agent, &two).is_err());
        assert!(save(&hub, 999, &two).is_err(), "an unknown login");
        assert_eq!(states(), [SecretState::Saved, SecretState::Saved, SecretState::None]);
        assert_eq!(list(&hub).len(), 2);

        // A login that asks gets the place new passwords go to, once one is saved for it.
        save(&hub, ask, &two).unwrap();
        assert_eq!(known(&hub, ask).unwrap().auth.secret_place(), SecretPlace::Vault);
        forget(&hub, ask).unwrap();

        hub.secrets.lock_vault();
        assert_eq!(states()[0], SecretState::Locked);
        let errors = [save(&hub, a, &one), forget(&hub, a), relocate(&hub, a, SecretPlace::System, None, &crate::secrets::guard::tests::FakePasskey::default())].map(|r| r.unwrap_err());
        hub.secrets.unlock_vault(&master).unwrap();
        forget(&hub, key).unwrap();
        assert_eq!(states()[1], SecretState::None);
        // A login deleted before its password.
        hub.update_settings(|s| s.library.remove_credential(a));
        forget(&hub, a).unwrap();
        assert_eq!(hub.secrets.load(a, SecretPlace::Vault), Ok(None));

        let live = (format!("{:?}", crate::state::config(&hub)), hub.activity.lock().unwrap().iter().map(|e| e.text.as_str()).collect::<String>(), format!("{errors:?} {:?}", state(&hub)));
        let mut seen = vec![live.0, live.1, live.2];
        for file in std::fs::read_dir(data_dir()).unwrap().flatten().filter(|f| f.path().is_file()) {
            seen.push(String::from_utf8_lossy(&std::fs::read(file.path()).unwrap_or_default()).into());
        }
        assert!(seen.iter().any(|t| t.contains("saved the password of Admin")), "the audit log was looked at");
        for s in [&master, &one, &two] {
            assert!(!seen.iter().any(|t| t.contains(s.expose())), "a password got out");
        }
        std::fs::remove_file(data_dir().join("vault.bin")).unwrap();
    }

    #[cfg(windows)]
    #[test]
    fn a_password_is_handed_out_only_after_the_check() {
        use crate::secrets::guard::tests::{FakePasskey, Fault};
        use crate::secrets::tests::temp_dir;
        use crate::secrets::Secrets;
        let mut settings = Settings::default();
        let id = settings.library.new_id();
        settings.library.credentials.push(Credential { id, name: "Admin".into(), user: "u".into(), auth: Auth::Password { secret: SecretPlace::Vault }, global: false });
        let mut hub = Hub::new(settings, "t".into());
        // A folder of its own: other tests use the vault of the shared one.
        std::sync::Arc::get_mut(&mut hub).unwrap().secrets = Secrets::at(temp_dir("reveal"));
        let _clean = NoMarker(hub.clone());
        let (s, pin, key) = (random_secret(), Secret::new("482913"), FakePasskey::default());
        hub.secrets.create_vault(&random_secret()).unwrap();
        save(&hub, id, &s).unwrap();

        assert!(reveal(&hub, id, None, &key).is_ok_and(|shown| shown.0 == s), "off by default");
        hub.secrets.guard().protect(Method::Pin, Some(&pin), None, &key).unwrap();
        for bad in [None, Some(Secret::new("111111"))] {
            let e = reveal(&hub, id, bad.as_ref(), &key).err().unwrap();
            assert!(!e.contains(s.expose()));
            assert!(hand_out(&hub, id, bad.as_ref(), &key).is_err());
        }
        assert!(reveal(&hub, id, Some(&pin), &key).is_ok_and(|shown| shown.0 == s));
        assert!(reveal(&hub, id, None, &key).is_ok(), "not asked again right away");
        hub.secrets.guard().forget();
        assert!(reveal(&hub, id, None, &key).is_err());

        hub.secrets.guard().protect(Method::Passkey, None, Some(&pin), &key).unwrap();
        hub.secrets.guard().forget();
        key.fault.set(Fault::Cancel);
        assert!(reveal(&hub, id, Some(&pin), &key).is_err());
        key.fault.set(Fault::None);
        assert!(reveal(&hub, id, None, &key).is_ok());

        // Moving it to where other programs can read it is not a way around the check.
        key.fault.set(Fault::Cancel);
        assert!(relocate(&hub, id, SecretPlace::System, None, &key).is_err());
        assert_eq!(known(&hub, id).unwrap().auth.secret_place(), SecretPlace::Vault);
        key.fault.set(Fault::None);

        hub.secrets.lock_vault();
        assert!(reveal(&hub, id, None, &key).is_err_and(|e| e.starts_with("Unlock")));
        let log: String = hub.activity.lock().unwrap().iter().map(|e| e.text.as_str()).collect();
        assert!(log.contains("viewed the password of Admin") && !log.contains(s.expose()));
    }

    /// Takes the marker out of Credential Manager again, also when the test fails.
    #[cfg(windows)]
    struct NoMarker(std::sync::Arc<Hub>);

    #[cfg(windows)]
    impl Drop for NoMarker {
        fn drop(&mut self) {
            self.0.secrets.guard().forget_marker();
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_password_moves_as_a_whole() {
        let key = crate::secrets::guard::tests::FakePasskey::default();
        let mut settings = Settings::default();
        let id = settings.library.new_id();
        settings.library.credentials.push(Credential { id, name: "Admin".into(), user: "u".into(), auth: Auth::Password { secret: SecretPlace::System }, global: false });
        let (hub, s) = (Hub::new(settings, "t".into()), random_secret());
        assert!(relocate(&hub, id, SecretPlace::Vault, None, &key).is_err(), "nothing to move");
        save(&hub, id, &s).unwrap();
        // There is no open vault, so the password must stay where it is.
        let failed = relocate(&hub, id, SecretPlace::Vault, None, &key);
        let kept = hub.secrets.load(id, SecretPlace::System);
        let place = known(&hub, id).unwrap().auth.secret_place();
        forget(&hub, id).unwrap();
        assert!(failed.is_err() && kept == Ok(Some(s)) && place == SecretPlace::System);
        assert_eq!(look(&hub, &known(&hub, id).unwrap()), SecretState::None);
    }
}
