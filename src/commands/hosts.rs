//! Changes to the host library.

use super::{Hubs, Result};
use crate::keys::{KeyInfo, KeyKind};
use crate::library::{Auth, Credential, Folder, Host, Id, Library, SecretPlace, Target};
use crate::secrets::Secret;
use crate::paste::{self, Pasted};
use crate::ssh_config::{self, Found};
use crate::{keys, library, profiles};

/// Change the library. Nothing is saved when `change` refuses.
fn edit<T>(hub: &Hubs, change: impl FnOnce(&mut Library, &[String]) -> Result<T>) -> Result<T> {
    let mut out = Err(String::new());
    hub.update_settings(|st| {
        let mut lib = st.library.clone();
        out = change(&mut lib, &profiles::names(&st.profiles));
        if out.is_ok() {
            st.library = lib;
        }
    });
    out
}

fn library(hub: &Hubs) -> Library {
    hub.settings.lock().unwrap_or_else(|e| e.into_inner()).library.clone()
}

/// Save a host. Id 0 adds a new one. `key` is a key file to sign in with, from a typed address.
#[tauri::command(async)]
pub fn save_host(hub: Hubs, mut host: Host, key: Option<String>) -> Result<Id> {
    edit(&hub, |lib, profiles| {
        if let Some(path) = key.filter(|k| !k.is_empty()) {
            let id = lib.ensure_key(&library::clean_user(&host.user)?, &path);
            host.credentials.insert(0, id);
            host.default_credential = Some(id);
        }
        lib.put_host(host, profiles)
    })
}

/// Private keys in the user's .ssh folder, to pick from. Only their names are read.
#[tauri::command(async)]
pub fn key_files() -> Vec<String> {
    let Some(dir) = keys::ssh_dir() else { return vec![] };
    let mut found: Vec<String> = std::fs::read_dir(&dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|n| !n.ends_with(".pub") && (n.starts_with("id_") || n.ends_with(".pem") || dir.join(format!("{n}.pub")).is_file()))
        .map(|n| format!("~/.ssh/{n}"))
        .collect();
    found.sort();
    found
}

/// Ask for a private key file with the system's file window. `None` when the user cancels.
#[tauri::command(async)]
pub fn pick_key_file(app: tauri::AppHandle, window: tauri::WebviewWindow) -> Option<String> {
    use tauri_plugin_dialog::DialogExt;
    let mut dialog = app.dialog().file().set_title("Choose a private key file").set_parent(&window);
    if let Some(dir) = keys::ssh_dir().filter(|d| d.is_dir()) {
        dialog = dialog.set_directory(dir);
    }
    dialog.blocking_pick_file().and_then(|f| f.into_path().ok()).map(|p| p.display().to_string())
}

/// Keep a pasted private key as a file. Returns its path.
#[tauri::command(async)]
pub fn save_key_file(name: String, text: String) -> Result<String> {
    let text = zeroize::Zeroizing::new(text);
    let dir = keys::ssh_dir().ok_or("Your user folder was not found.")?;
    let file = keys::write(&dir.join("termshare"), &name, &text)?;
    Ok(format!("~/.ssh/termshare/{file}"))
}

/// What a private key is: a file by its path, or pasted text.
#[tauri::command(async)]
pub fn inspect_key(path: Option<String>, text: Option<String>) -> Result<KeyInfo> {
    match text.map(zeroize::Zeroizing::new) {
        Some(text) => keys::inspect(&text),
        None => keys::inspect_file(&path.unwrap_or_default()),
    }
}

/// Make a key pair and a credential for it. Without a `passphrase` a strong one is made,
/// which only makes sense when `place` keeps it.
#[tauri::command(async)]
#[allow(clippy::too_many_arguments)] // One per field of the form.
pub fn generate_key(app: tauri::AppHandle, hub: Hubs, name: String, user: String, kind: KeyKind, place: SecretPlace, passphrase: Option<Secret>, global: bool) -> Result<Id> {
    let dir = keys::ssh_dir().ok_or("Your user folder was not found.")?;
    let made = make_key(&hub, &dir.join("termshare"), Credential { id: 0, name, user, auth: Auth::Key { path: "new".into(), passphrase: place }, global }, kind, passphrase);
    super::vault::announce(&app, &hub);
    made
}

/// `credential` says everything but the file, which is made here.
fn make_key(hub: &Hubs, dir: &std::path::Path, mut credential: Credential, kind: KeyKind, passphrase: Option<Secret>) -> Result<Id> {
    let place = credential.auth.secret_place();
    let passphrase = match (passphrase, place) {
        (Some(p), _) if p.expose().chars().count() >= 8 => p,
        (None, SecretPlace::System | SecretPlace::Vault) => keys::new_passphrase(),
        _ => return Err("Use a passphrase of at least 8 characters.".into()),
    };
    if place == SecretPlace::Vault && !hub.secrets.vault_open() {
        return Err("Unlock the vault first.".into());
    }
    // Everything is checked before a file is made.
    library(hub).put_credential(credential.clone())?;
    let file = keys::generate(dir, &credential.name, kind, &format!("{}@termshare", credential.user.trim()), &passphrase)?;
    credential.auth = Auth::Key { path: format!("~/.ssh/termshare/{file}"), passphrase: place };
    let id = edit(hub, |lib, _| lib.put_credential(credential))?;
    if place != SecretPlace::Ask
        && let Err(e) = super::vault::save(hub, id, &passphrase)
    {
        // A key nobody has the passphrase of is of no use.
        edit(hub, |lib, _| {
            lib.remove_credential(id);
            Ok(())
        })?;
        let _ = std::fs::remove_file(dir.join(&file));
        let _ = std::fs::remove_file(dir.join(format!("{file}.pub")));
        return Err(e);
    }
    Ok(id)
}

/// Put the public key of a credential on a host, signing in the way the host does now.
#[tauri::command(async)]
pub fn put_key(hub: Hubs, credential: Id, host: Id) -> Result<()> {
    let lib = library(&hub);
    let (Some(key), Some(host)) = (lib.credential(credential), lib.host(host)) else { return Err("This is no longer saved.".into()) };
    let Auth::Key { path, .. } = &key.auth else { return Err("This credential has no key.".into()) };
    let public = keys::inspect_file(path)?.public.ok_or("The public half of this key is not known.")?;
    // Not with the new key itself: the server does not have it yet.
    let offers = lib.offers(host);
    let mut others = offers.iter().filter(|o| o.id != credential);
    let with = others.clone().find(|o| o.default).or_else(|| others.next()).and_then(|o| lib.credential(o.id));
    let user = lib.login(host, with.map(|c| c.id));
    // The key goes to the account that signs in, which must be the one the key is for.
    if !key.user.is_empty() && !user.is_empty() && user != key.user {
        return Err(format!("It signs in as {user}, not {}", key.user));
    }
    let answer = match with.map(|c| (c, &c.auth)) {
        Some((c, Auth::Password { secret: place })) => {
            let secret = saved(&hub, c.id, *place)?.ok_or("Signs in with a password that is not saved")?;
            Some(keys::Answer { secret, question: format!("{user}@{}", host.address) })
        }
        Some((c, Auth::Key { path, passphrase })) => saved(&hub, c.id, *passphrase)?.map(|secret| {
            let file = keys::expand(path).file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            keys::Answer { secret, question: file }
        }),
        _ => None,
    };
    let args = crate::hub::split_args(&lib.ssh_args(host, with.map(|c| c.id)));
    keys::install(&hub.ssh_program, &args, &public, answer)?;
    hub.log(crate::hub::Source::System, "you", 0, format!("added the key of {} to {}", key.name, host.name));
    Ok(())
}

fn saved(hub: &Hubs, id: Id, place: SecretPlace) -> Result<Option<Secret>> {
    if place == SecretPlace::Ask {
        return Ok(None);
    }
    hub.secrets.load(id, place).map_err(|e| e.to_string())
}

#[tauri::command(async)]
pub fn delete_host(hub: Hubs, id: Id) -> Result<()> {
    edit(&hub, |lib, _| {
        lib.hosts.retain(|h| h.id != id);
        Ok(())
    })
}

#[tauri::command(async)]
pub fn save_folder(hub: Hubs, folder: Folder) -> Result<Id> {
    edit(&hub, |lib, profiles| lib.put_folder(folder, profiles))
}

/// Delete a folder. What is inside moves up one level, or goes too with `contents`.
#[tauri::command(async)]
pub fn delete_folder(hub: Hubs, id: Id, contents: bool) -> Result<()> {
    edit(&hub, |lib, _| {
        if contents { lib.remove_folder_with_contents(id) } else { lib.remove_folder(id) }
        Ok(())
    })
}

/// Save a credential. Id 0 adds a new one. When the way to sign in changes, the password
/// that was kept for the old one is forgotten first.
#[tauri::command(async)]
pub fn save_credential(hub: Hubs, credential: Credential) -> Result<Id> {
    // Compare what would be saved, which is tidied up, not what was typed.
    let mut next = library(&hub);
    let id = next.put_credential(credential.clone())?;
    if library(&hub).credential(id).is_some_and(|old| next.credential(id).is_some_and(|new| old.auth != new.auth)) {
        forget(&hub, id)?;
    }
    edit(&hub, |lib, _| lib.put_credential(credential))
}

#[tauri::command(async)]
pub fn delete_credential(hub: Hubs, id: Id) -> Result<()> {
    forget(&hub, id)?;
    edit(&hub, |lib, _| {
        lib.remove_credential(id);
        Ok(())
    })
}

fn forget(hub: &Hubs, id: Id) -> Result<()> {
    let Some(place) = library(hub).credential(id).map(|c| c.auth.secret_place()) else { return Ok(()) };
    hub.secrets.remove(id, place).map_err(|e| format!("The saved password could not be removed: {e}."))
}

/// What pasted or typed text says about one or more hosts.
#[tauri::command(async)]
pub fn read_paste(hub: Hubs, text: String) -> Option<Pasted> {
    let mut pasted = paste::read(&text)?;
    let lib = library(&hub);
    for h in &mut pasted.hosts {
        let t = Target { user: h.user.clone(), address: h.address.clone(), port: h.port, key: String::new(), extra: String::new() };
        h.known = lib.hosts.iter().any(|x| lib.is_target(x, &t));
    }
    Some(pasted)
}

/// Hosts in the SSH config of this user. The file is only read when the user asks for it.
#[tauri::command(async)]
pub fn ssh_config_hosts(hub: Hubs) -> Result<Vec<Found>> {
    ssh_config::read(&ssh_config::path(), &library(&hub))
}

/// Add the named hosts from the SSH config. Returns how many were added.
#[tauri::command(async)]
pub fn import_ssh_hosts(hub: Hubs, names: Vec<String>, folder: Option<Id>) -> Result<usize> {
    let found = ssh_config::read(&ssh_config::path(), &library(&hub))?;
    edit(&hub, |lib, profiles| ssh_config::add(lib, &found, &names, folder, profiles))
}

/// The last lines on the screen of a session, for the small picture on a host's card.
#[tauri::command(async)]
pub fn session_peek(hub: Hubs, id: u32) -> Result<String> {
    let s = super::find(&hub, id)?;
    let p = s.parser.lock().unwrap_or_else(|e| e.into_inner());
    Ok(last_lines(&p.screen().contents(), 4))
}

fn last_lines(text: &str, count: usize) -> String {
    let lines: Vec<&str> = text.lines().map(str::trim_end).filter(|l| !l.is_empty()).collect();
    lines[lines.len().saturating_sub(count)..].join("\n")
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_peek_shows_the_last_lines_with_text() {
        assert_eq!(super::last_lines("a\n\nb  \nc\n \n\n", 2), "b\nc");
        assert_eq!(super::last_lines("", 4), "");
    }
}

/// A key pair that is shown and then gone: saved nowhere and linked to nothing.
#[derive(serde::Serialize, ts_rs::TS)]
#[ts(export)]
pub struct KeyPair {
    pub private: String,
    pub public: String,
}

#[tauri::command(async)]
pub fn generate_pair(kind: crate::keys::KeyKind, comment: String, passphrase: Option<crate::secrets::Secret>) -> Result<KeyPair, String> {
    let (private, public) = crate::keys::pair(kind, comment.trim(), passphrase.as_ref().filter(|p| !p.is_empty()))?;
    Ok(KeyPair { private: private.to_string(), public })
}
