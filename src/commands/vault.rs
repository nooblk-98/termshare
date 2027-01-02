//! Saved passwords and the vault. Passwords only go in, never out to the page.

use super::{Hubs, Result};
use crate::hub::{Hub, Source};
use crate::library::{Auth, Credential, Id, SecretPlace};
use crate::secrets::{Login, Secret, SecretError, SyncReport};
use serde::Serialize;
use tauri::{AppHandle, Emitter};
use ts_rs::TS;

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
}

fn state(hub: &Hub) -> VaultState {
    let s = &hub.secrets;
    VaultState { exists: s.vault_exists(), open: s.vault_open(), manager_found: s.manager_found(), manager_open: s.manager_open() }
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
fn relocate(hub: &Hub, credential: Id, to: SecretPlace) -> Result<()> {
    let c = known(hub, credential)?;
    let from = c.auth.secret_place();
    if to == SecretPlace::Ask {
        return Err("Use Forget to stop saving this password.".into());
    }
    if from == to {
        return Ok(());
    }
    let secret = hub.secrets.load(c.id, from).map_err(words)?.ok_or("There is no saved password to move.")?;
    hub.secrets.save(c.id, to, &secret).map_err(words)?;
    set_place(hub, c.id, to);
    note(hub, format!("moved the password of {} to {}", c.name, if to == SecretPlace::Vault { "the vault" } else { "Windows Credential Manager" }));
    hub.secrets.remove(c.id, from).map_err(words)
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
pub fn move_secret(app: AppHandle, hub: Hubs, credential: Id, place: SecretPlace) -> Result<()> {
    let done = relocate(&hub, credential, place);
    announce(&app, &hub);
    done
}

#[tauri::command(async)]
pub fn set_keep_new(hub: Hubs, place: SecretPlace) {
    if place != SecretPlace::Ask {
        hub.update_settings(|s| s.vault.keep_new = place);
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

// ---------- password manager ----------

/// Give the password manager's master password, and from now on sync with it.
#[tauri::command(async)]
pub fn sync_connect(app: AppHandle, hub: Hubs, password: Secret) -> Result<()> {
    hub.secrets.open_manager(&password).map_err(|e| format!("{e}."))?;
    hub.update_settings(|s| s.vault.sync_with = Some("bitwarden".into()));
    announce(&app, &hub);
    Ok(())
}

#[tauri::command(async)]
pub fn sync_stop(app: AppHandle, hub: Hubs) {
    hub.secrets.close_manager();
    hub.update_settings(|s| s.vault.sync_with = None);
    announce(&app, &hub);
}

#[tauri::command(async)]
pub fn sync_vault(app: AppHandle, hub: Hubs) -> Result<SyncReport> {
    let logins: Vec<Login> = {
        let s = hub.settings.lock().unwrap_or_else(|e| e.into_inner());
        if s.vault.sync_with.is_none() {
            return Err("Connect a password manager first.".into());
        }
        s.library.credentials.iter().filter(|c| c.auth.secret_place() == SecretPlace::Vault).map(|c| Login { id: c.id, name: c.name.clone(), user: c.user.clone() }).collect()
    };
    let done = hub.secrets.sync(&logins).map_err(|e| format!("{e}."));
    if let Ok(r) = &done {
        hub.update_settings(|s| s.vault.last_sync = Some(chrono::Local::now().to_rfc3339()));
        note(&hub, format!("synced the vault with Bitwarden: {} sent, {} received", r.sent.len(), r.received.len()));
    }
    announce(&app, &hub);
    done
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
            settings.library.credentials.push(Credential { id, name: name.into(), user: "u".into(), auth });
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
        let errors = [save(&hub, a, &one), forget(&hub, a), relocate(&hub, a, SecretPlace::System)].map(|r| r.unwrap_err());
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
    fn a_password_moves_as_a_whole() {
        let mut settings = Settings::default();
        let id = settings.library.new_id();
        settings.library.credentials.push(Credential { id, name: "Admin".into(), user: "u".into(), auth: Auth::Password { secret: SecretPlace::System } });
        let (hub, s) = (Hub::new(settings, "t".into()), random_secret());
        assert!(relocate(&hub, id, SecretPlace::Vault).is_err(), "nothing to move");
        save(&hub, id, &s).unwrap();
        // There is no open vault, so the password must stay where it is.
        let failed = relocate(&hub, id, SecretPlace::Vault);
        let kept = hub.secrets.load(id, SecretPlace::System);
        let place = known(&hub, id).unwrap().auth.secret_place();
        forget(&hub, id).unwrap();
        assert!(failed.is_err() && kept == Ok(Some(s)) && place == SecretPlace::System);
        assert_eq!(look(&hub, &known(&hub, id).unwrap()), SecretState::None);
    }
}
