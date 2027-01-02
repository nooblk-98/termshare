//! Changes to the host library.

use super::{Hubs, Result};
use crate::library::{Credential, Folder, Host, Id, Library, Target};
use crate::paste::{self, Pasted};
use crate::ssh_config::{self, Found};
use crate::{library, profiles};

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
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    let Some(dir) = home.map(|h| std::path::PathBuf::from(h).join(".ssh")) else { return vec![] };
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
