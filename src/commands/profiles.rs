//! Changes to permission profiles, and sharing a session with an agent.
//!
//! Nothing here may widen access by accident: a name that stops existing is replaced
//! with Private wherever it is used.

use crate::hub::{Hub, Source};
use crate::profiles::{self, Hint, Judgement, PRIVATE, Profile};
use crate::settings::Settings;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::State;

type Hubs<'a> = State<'a, Arc<Hub>>;
type Result<T, E = String> = std::result::Result<T, E>;

/// Largest text that is read as rules.
const MAX_IMPORT: usize = 1024 * 1024;

fn saved(hub: &Hub) -> Vec<Profile> {
    hub.settings.lock().unwrap_or_else(|e| e.into_inner()).profiles.clone()
}

fn note(hub: &Hub, text: String) {
    hub.log(Source::System, "you", 0, text);
}

/// Change the settings; on an error nothing is changed.
fn change<T>(hub: &Hub, f: impl FnOnce(&mut Settings) -> Result<T>) -> Result<T> {
    let mut out = None;
    hub.update_settings(|s| out = Some(f(s)));
    out.unwrap_or_else(|| Err("The settings could not be changed.".into()))
}

/// Everything that names the profile `from` names `to` from now on.
fn repoint(s: &mut Settings, from: &str, to: &str) {
    let swap = |p: &mut String| {
        if p == from {
            *p = to.to_string();
        }
    };
    s.library.folders.iter_mut().filter_map(|f| f.profile.as_mut()).for_each(swap);
    s.library.hosts.iter_mut().filter_map(|h| h.profile.as_mut()).for_each(swap);
    swap(&mut s.default_profile);
    swap(&mut s.agent_session_profile);
    swap(&mut s.remote.share);
}

/// Where the user's profile `name` is in the list.
fn own(s: &Settings, name: &str) -> Result<usize> {
    if profiles::is_built_in(name) {
        return Err("Built-in profiles cannot be changed. Duplicate it to make your own.".into());
    }
    s.profiles.iter().position(|p| p.name == name).ok_or_else(|| format!("There is no profile named \"{name}\"."))
}

/// Add a profile under a name that is already checked.
fn add(s: &mut Settings, p: Profile) {
    // Something may still name a profile that is long gone: it must not pick this one up.
    repoint(s, &p.name, PRIVATE);
    s.profiles.push(p);
}

fn create(hub: &Hub, name: &str) -> Result<String> {
    let name = change(hub, |s| {
        let name = profiles::check_name(&s.profiles, name, None)?;
        add(s, Profile { name: name.clone(), ..Default::default() });
        Ok(name)
    })?;
    note(hub, format!("made the permission profile {name}"));
    Ok(name)
}

fn duplicate(hub: &Hub, name: &str) -> Result<String> {
    // A copy would let agents see the screen, which the name would not suggest.
    if name == PRIVATE {
        return Err("Private cannot be copied. Start a new profile instead.".into());
    }
    let copy = change(hub, |s| {
        let mut p = profiles::resolve(&s.profiles, name);
        if p.name != name {
            return Err(format!("There is no profile named \"{name}\"."));
        }
        p.name = profiles::free_name(&s.profiles, &format!("{name} copy"));
        let copy = p.name.clone();
        add(s, p);
        Ok(copy)
    })?;
    note(hub, format!("copied the permission profile {name} to {copy}"));
    Ok(copy)
}

fn rename(hub: &Hub, name: &str, to: &str) -> Result<String> {
    let to = change(hub, |s| {
        let at = own(s, name)?;
        let to = profiles::check_name(&s.profiles, to, Some(name))?;
        if to != name {
            repoint(s, &to, PRIVATE);
            repoint(s, name, &to);
            s.profiles[at].name = to.clone();
        }
        Ok(to)
    })?;
    if to != name {
        hub.profiles_changed(&[(name.to_string(), to.clone())]);
        note(hub, format!("renamed the permission profile {name} to {to}"));
    }
    Ok(to)
}

fn delete(hub: &Hub, name: &str) -> Result<()> {
    change(hub, |s| {
        let at = own(s, name)?;
        s.profiles.remove(at);
        repoint(s, name, PRIVATE);
        Ok(())
    })?;
    hub.profiles_changed(&[(name.to_string(), PRIVATE.to_string())]);
    note(hub, format!("deleted the permission profile {name}"));
    Ok(())
}

fn save(hub: &Hub, profile: Profile) -> Result<()> {
    let p = profiles::checked(profile)?;
    let name = p.name.clone();
    let changed = change(hub, |s| {
        let at = own(s, &name)?;
        let changed = s.profiles[at] != p;
        s.profiles[at] = p;
        Ok(changed)
    })?;
    if changed {
        hub.profiles_changed(&[(name.clone(), name.clone())]);
        note(hub, format!("changed the permission profile {name}"));
    }
    Ok(())
}

/// The profile `name`, or all of the user's when there is none, as text.
fn export(hub: &Hub, name: Option<&str>, csv: bool) -> String {
    let saved = saved(hub);
    let list = match name {
        Some(n) => vec![profiles::resolve(&saved, n)],
        None => saved,
    };
    if csv { profiles::export_csv(&list) } else { profiles::export_json(&list) }
}

/// Add the profiles in `text`. None replaces one that exists, and none is used anywhere yet.
fn import(hub: &Hub, text: &str) -> Result<Vec<String>> {
    if text.len() > MAX_IMPORT {
        return Err("This text is too large to be a list of rules.".into());
    }
    let found = profiles::import(text)?;
    let names = change(hub, |s| {
        Ok(found
            .into_iter()
            .map(|mut p| {
                p.name = profiles::free_name(&s.profiles, &p.name);
                let name = p.name.clone();
                add(s, p);
                name
            })
            .collect::<Vec<_>>())
    })?;
    note(hub, format!("imported the permission profiles {}", names.join(", ")));
    Ok(names)
}

/// Let agents into a session under `profile`, for `minutes` or until the user ends it.
/// `earlier`: they may also read what was on screen before.
fn share(hub: &Hub, session: u32, profile: &str, minutes: Option<u32>, earlier: bool) -> Result<()> {
    let s = hub.get(session).ok_or("This session is closed.")?;
    let p = hub.profile(profile);
    if p.name != profile || p.name == PRIVATE {
        return Err("Choose what agents may do here.".into());
    }
    s.put_under(&p, earlier);
    if !earlier {
        s.hide_earlier();
    }
    let until = minutes.map(|m| Instant::now() + Duration::from_secs(60 * m.min(60 * 24 * 30) as u64));
    *s.access_until.lock().unwrap_or_else(|e| e.into_inner()) = until;
    let time = minutes.map_or("until you end it".to_string(), |m| format!("for {m} minutes"));
    hub.log(Source::System, "you", s.id, format!("shared the session with the {} profile {time}", p.name));
    Ok(())
}

// ---------- commands ----------

#[tauri::command(async)]
pub fn profile_new(hub: Hubs, name: String) -> Result<String> {
    create(&hub, &name)
}

#[tauri::command(async)]
pub fn profile_duplicate(hub: Hubs, name: String) -> Result<String> {
    duplicate(&hub, &name)
}

#[tauri::command(async)]
pub fn profile_rename(hub: Hubs, name: String, to: String) -> Result<String> {
    rename(&hub, &name, &to)
}

#[tauri::command(async)]
pub fn profile_delete(hub: Hubs, name: String) -> Result<()> {
    delete(&hub, &name)
}

#[tauri::command(async)]
pub fn profile_save(hub: Hubs, profile: Profile) -> Result<()> {
    save(&hub, profile)
}

/// What the profile would say about a command line, by the same judge agents meet.
#[tauri::command(async)]
pub fn profile_try(hub: Hubs, name: String, command: String, agent: String) -> Judgement {
    let line: String = command.chars().take(4000).collect();
    hub.profile(&name).judge(&line, &agent)
}

#[tauri::command(async)]
pub fn profile_hints(hub: Hubs, name: String) -> Vec<Hint> {
    hub.profile(&name).hints()
}

#[tauri::command(async)]
pub fn profile_export(hub: Hubs, name: Option<String>, csv: bool) -> String {
    export(&hub, name.as_deref(), csv)
}

/// Write the export into the Downloads folder, never over a file that is there. Returns its path.
#[tauri::command(async)]
pub fn profile_export_file(hub: Hubs, name: Option<String>, csv: bool) -> Result<String> {
    use std::io::Write;
    let text = export(&hub, name.as_deref(), csv);
    let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" });
    let dir = home.map(|h| std::path::PathBuf::from(h).join("Downloads")).filter(|d| d.is_dir()).unwrap_or_else(crate::settings::data_dir);
    let stem: String = name.as_deref().unwrap_or("termshare").to_lowercase().chars().map(|c| if c.is_alphanumeric() { c } else { '-' }).collect();
    let end = if csv { "csv" } else { "json" };
    let failed = |e: std::io::Error| format!("The file could not be written: {e}");
    for n in 1..100 {
        let more = if n == 1 { String::new() } else { format!("-{n}") };
        let path = dir.join(format!("{stem}-rules{more}.{end}"));
        match std::fs::File::create_new(&path) {
            Ok(mut f) => return f.write_all(text.as_bytes()).map(|()| path.display().to_string()).map_err(failed),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(failed(e)),
        }
    }
    Err("There are too many exported files in Downloads already.".into())
}

#[tauri::command(async)]
pub fn profile_import(hub: Hubs, text: String) -> Result<Vec<String>> {
    import(&hub, &text)
}

#[tauri::command(async)]
pub fn share_session(hub: Hubs, id: u32, profile: String, minutes: Option<u32>, earlier: bool) -> Result<()> {
    share(&hub, id, &profile, minutes, earlier)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profiles::{Rule, Verdict};

    fn hub() -> Arc<Hub> {
        let mut s = Settings { default_profile: "Production".into(), agent_session_profile: "Production".into(), ..Default::default() };
        let folder = s.library.add_folder("Servers", None);
        s.library.folder_mut(folder).unwrap().profile = Some("Production".into());
        Hub::new(s, "t".into())
    }

    fn uses(hub: &Hub) -> [String; 3] {
        let s = hub.settings.lock().unwrap();
        [s.default_profile.clone(), s.agent_session_profile.clone(), s.library.folders[0].profile.clone().unwrap()]
    }

    #[test]
    fn renaming_carries_over_and_deleting_falls_back_to_private() {
        let hub = hub();
        let s = hub.spawn(None, false).unwrap();
        assert_eq!(s.profile_name(), "Production");
        assert!(rename(&hub, "Production", "Auto").is_err() && rename(&hub, "Auto", "x").is_err());
        rename(&hub, "Production", "Live").unwrap();
        assert_eq!(uses(&hub), ["Live", "Live", "Live"]);
        assert_eq!(s.profile_name(), "Live");
        delete(&hub, "Live").unwrap();
        assert_eq!(uses(&hub), [PRIVATE, PRIVATE, PRIVATE]);
        assert_eq!(s.profile_name(), PRIVATE);
        assert!(!s.shared.load(std::sync::atomic::Ordering::SeqCst));
        assert!(delete(&hub, PRIVATE).is_err());
        hub.remove(s.id);
    }

    #[test]
    fn a_new_name_does_not_pick_up_what_pointed_at_a_gone_one() {
        let hub = hub();
        hub.update_settings(|s| s.default_profile = "Ghost".into());
        create(&hub, "Ghost").unwrap();
        assert_eq!(uses(&hub)[0], PRIVATE);
        assert!(duplicate(&hub, PRIVATE).is_err() && duplicate(&hub, "Nothing here").is_err());
        assert_eq!(duplicate(&hub, "Auto").unwrap(), "Auto copy");
    }

    #[test]
    fn edits_apply_at_once_but_never_show_output_that_was_hidden() {
        let hub = hub();
        let s = hub.spawn(None, false).unwrap();
        // Production hides what was on screen before.
        let hidden = || s.hidden_before.lock().unwrap().is_some();
        assert!(hidden());
        let mut p = hub.profile("Production");
        p.rules = vec![Rule::new("make", Verdict::Allow)];
        p.actions.earlier_output = Verdict::Allow;
        s.allowed.lock().unwrap().insert("sudo x".into());
        save(&hub, p).unwrap();
        assert!(hidden() && s.allowed.lock().unwrap().is_empty());
        assert_eq!(hub.profile(&s.profile_name()).judge("make", "x").verdict, Verdict::Allow);
        assert!(save(&hub, hub.profile("Auto")).is_err());
        share(&hub, s.id, "Auto", Some(15), true).unwrap();
        assert!(!hidden() && s.access_left().is_some());
        assert!(share(&hub, s.id, PRIVATE, None, true).is_err() && share(&hub, s.id, "Gone", None, true).is_err());
        share(&hub, s.id, "Auto", None, false).unwrap();
        assert!(hidden() && s.access_left().is_none(), "from now on means from now on");
        hub.remove(s.id);
    }

    #[test]
    fn imports_never_replace_a_profile() {
        let hub = hub();
        let text = export(&hub, Some("Production"), false);
        assert_eq!(import(&hub, &text).unwrap(), ["Production 2"]);
        assert!(import(&hub, "nonsense").is_err());
        assert!(export(&hub, None, true).contains("Production 2,last,Everything else"));
    }
}
