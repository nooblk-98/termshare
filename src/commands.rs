//! Everything the page can ask for. Commands that start programs or touch the disk
//! run off the main thread, so the window never freezes.

pub mod activity;
pub mod connect;
pub mod hosts;
pub mod launch;
pub mod profiles;
pub mod remote;
pub mod setup;
pub mod vault;

use crate::hub::{Decision, Hub, Session};
use crate::settings::Settings;
use crate::state::{self, Boot};
use crate::timeline::{self, Turn};
use serde::Deserialize;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};
use tauri::State;
use ts_rs::TS;

type Hubs<'a> = State<'a, Arc<Hub>>;
type Result<T, E = String> = std::result::Result<T, E>;

/// Most output sent to the page in one piece.
const CHUNK: usize = 256 * 1024;

pub struct Crashed(pub bool);

fn find(hub: &Hub, id: u32) -> Result<Arc<Session>> {
    hub.get(id).ok_or_else(|| "This session is closed.".to_string())
}

#[tauri::command(async)]
pub fn boot(hub: Hubs, crashed: State<Crashed>) -> Boot {
    Boot {
        live: state::live(&hub),
        config: state::config(&hub),
        version: env!("CARGO_PKG_VERSION").into(),
        windows: cfg!(windows),
        crashed: crashed.0,
        screen: if cfg!(debug_assertions) { std::env::var("TERMSHARE_SCREEN").ok().filter(|s| !s.is_empty()) } else { None },
    }
}

// ---------- terminal ----------

/// Called when a terminal is about to draw a session from the start. Returns where new
/// output begins: questions to the terminal before that point must not be answered again.
#[tauri::command(async)]
pub fn attach_terminal(hub: Hubs, id: u32) -> Result<u64> {
    let s = find(&hub, id)?;
    // A program that asked long ago has given up; a late answer would land in the shell.
    let fresh = s.started().elapsed() < Duration::from_secs(5);
    Ok(if fresh { s.drawn.load(Ordering::SeqCst) } else { *s.written.borrow() })
}

/// Output of a session from `cursor` on. Waits until there is some. The answer starts
/// with the next cursor in 8 bytes, little endian. Asking for the next piece only after
/// the last one is drawn keeps fast output from piling up in the page.
#[tauri::command]
pub async fn read_terminal(hub: Hubs<'_>, id: u32, cursor: u64) -> Result<tauri::ipc::Response> {
    let s = find(&hub, id)?;
    s.drawn.fetch_max(cursor, Ordering::SeqCst);
    let mut written = s.written.subscribe();
    let _ = tokio::time::timeout(Duration::from_secs(20), written.wait_for(|total| *total > cursor || s.closed.load(Ordering::SeqCst))).await;
    if s.closed.load(Ordering::SeqCst) {
        return Err("This session is closed.".into());
    }
    let (data, next) = s.raw.lock().unwrap_or_else(|e| e.into_inner()).since_capped(cursor, CHUNK);
    let mut out = next.to_le_bytes().to_vec();
    out.extend_from_slice(&data);
    Ok(tauri::ipc::Response::new(out))
}

/// Keys and pastes. `typed` is false for answers the terminal gives by itself.
#[tauri::command(async)]
pub fn write_terminal(hub: Hubs, id: u32, data: String, typed: bool) -> Result<()> {
    let s = find(&hub, id)?;
    if typed { s.write_human(data.as_bytes()) } else { s.write_reply(data.as_bytes()) }
    Ok(())
}

#[tauri::command(async)]
pub fn resize_terminal(hub: Hubs, id: u32, cols: u16, rows: u16) -> Result<()> {
    find(&hub, id)?.resize(cols.clamp(2, 1000), rows.clamp(2, 1000));
    Ok(())
}

// ---------- sessions ----------

#[tauri::command(async)]
pub fn open_shell(hub: Hubs, shell: Option<String>) -> Result<u32> {
    let opened = match shell {
        Some(shell) => hub.open_local(shell),
        None => hub.spawn(None, false),
    };
    opened.map(|s| s.id).map_err(|e| format!("Could not open a shell: {e}"))
}

#[tauri::command(async)]
pub fn list_shells() -> Vec<crate::shells::LocalShell> {
    crate::shells::found()
}

/// Connect to a typed address such as "user@host -p 2222". A saved host opens as itself.
#[tauri::command(async)]
pub fn open_address(hub: Hubs, address: String) -> Result<u32> {
    let typed = address.trim().trim_start_matches("ssh ").trim();
    if typed.is_empty() {
        return Err("Type an address first.".into());
    }
    let saved = hub.settings.lock().unwrap_or_else(|e| e.into_inner()).library.find(typed).map(|h| h.id);
    if let Some(id) = saved {
        return open_host(hub, id, None);
    }
    // Typed text may be a pasted command, so ssh gets only what is harmless.
    let args = crate::paste::typed(typed)?;
    let s = hub.spawn(Some(&args), false).map_err(|e| format!("Could not connect: {e}"))?;
    hub.update_settings(|st| {
        st.recent_hosts.retain(|x| x != &args);
        st.recent_hosts.insert(0, args.clone());
        st.recent_hosts.truncate(6);
    });
    Ok(s.id)
}

#[tauri::command(async)]
pub fn open_host(hub: Hubs, host: u64, credential: Option<u64>) -> Result<u32> {
    hub.open_host(host, credential, None).map(|s| s.id).map_err(|e| format!("Could not connect: {e}"))
}

#[tauri::command(async)]
pub fn close_session(hub: Hubs, id: u32) {
    hub.remove(id);
}

#[tauri::command(async)]
pub fn rename_session(hub: Hubs, id: u32, name: String) {
    hub.rename(id, &name);
}

#[tauri::command(async)]
pub fn reconnect(hub: Hubs, id: u32) {
    hub.reconnect(id);
}

// ---------- agents ----------

#[tauri::command(async)]
pub fn set_profile(hub: Hubs, id: u32, profile: String) -> Result<()> {
    hub.set_profile(&find(&hub, id)?, &profile);
    Ok(())
}

/// Agent access ends after this many minutes from now. `None` = until the user ends it.
#[tauri::command(async)]
pub fn set_access(hub: Hubs, id: u32, minutes: Option<u32>) -> Result<()> {
    let until = minutes.map(|m| Instant::now() + Duration::from_secs(60 * m.min(60 * 24 * 30) as u64));
    *find(&hub, id)?.access_until.lock().unwrap_or_else(|e| e.into_inner()) = until;
    hub.wake();
    Ok(())
}

#[derive(Deserialize, TS)]
#[serde(tag = "kind", content = "text", rename_all = "kebab-case")]
#[ts(export)]
pub enum Answer {
    Once,
    Session,
    Edited(String),
    Deny,
}

#[tauri::command(async)]
pub fn answer(hub: Hubs, id: u32, answer: Answer) {
    hub.resolve(
        id,
        match answer {
            Answer::Once => Decision::Once,
            Answer::Session => Decision::Session,
            Answer::Edited(text) => Decision::Edited(text),
            Answer::Deny => Decision::Deny,
        },
    );
}

#[tauri::command(async)]
pub fn set_paused(hub: Hubs, paused: bool) {
    hub.set_paused(paused);
}

#[tauri::command(async)]
pub fn pause_agent(hub: Hubs, sid: String, paused: bool) {
    hub.set_client_paused(&sid, paused);
}

/// Press Ctrl+C for the command an agent runs here.
#[tauri::command(async)]
pub fn stop_agent(hub: Hubs, id: u32) -> Result<bool> {
    Ok(hub.stop_agent(&find(&hub, id)?))
}

/// What happened in one session, oldest first.
#[tauri::command(async)]
pub fn session_log(hub: Hubs, id: u32) -> Result<Vec<Turn>> {
    const MOST: usize = 80;
    let s = find(&hub, id)?;
    let mine: Vec<_> = {
        let log = hub.activity.lock().unwrap_or_else(|e| e.into_inner());
        let skip = log.iter().filter(|e| e.session == id).count().saturating_sub(MOST);
        log.iter().filter(|e| e.session == id).skip(skip).cloned().collect()
    };
    let details: Vec<_> = s.details.lock().unwrap_or_else(|e| e.into_inner()).iter().cloned().collect();
    Ok(timeline::turns(&mine, &details))
}

// ---------- settings ----------

/// Preferences the page may change directly. Hosts, profiles and the vault have their own commands.
const PREFERENCES: &[&str] = &[
    "agent_color",
    "agent_session_profile",
    "agent_view",
    "app_theme",
    "auto_reconnect",
    "auto_update",
    "check_paste",
    "close_to_tray",
    "compact",
    "cursor_style",
    "default_profile",
    "dismissed_update",
    "folded",
    "font_family",
    "font_size",
    "hosts_collapsed",
    "hosts_side",
    "line_spacing",
    "notifications",
    "notify",
    "panel_collapsed",
    "panel_side",
    "port",
    "record_only_with_agent",
    "record_sessions",
    "remote",
    "restore_sessions",
    "shortcuts",
    "tabs_on_side",
    "theme",
    "welcomed",
];

/// Settings with `patch` applied. Wrong names and values are refused.
fn patched(now: &Settings, patch: serde_json::Map<String, serde_json::Value>) -> Result<Settings> {
    let mut all = serde_json::to_value(now).map_err(|e| e.to_string())?;
    for (k, v) in patch {
        if !PREFERENCES.contains(&k.as_str()) {
            return Err(format!("\"{k}\" cannot be changed here"));
        }
        all[k.as_str()] = v;
    }
    serde_json::from_value::<Settings>(all.clone()).map_err(|e| format!("This setting was not saved: {e}"))?;
    Ok(crate::settings::parse_settings(&all.to_string()))
}

#[tauri::command(async)]
pub fn patch_settings(hub: Hubs, patch: serde_json::Map<String, serde_json::Value>) -> Result<()> {
    let mut out = Ok(());
    hub.update_settings(|s| match patched(s, patch) {
        Ok(new) => *s = new,
        Err(e) => out = Err(e),
    });
    out
}

// ---------- system ----------

#[tauri::command(async)]
pub fn copy_text(text: String) -> Result<()> {
    arboard::Clipboard::new().and_then(|mut c| c.set_text(text)).map_err(|e| format!("Could not copy: {e}"))
}

#[tauri::command(async)]
pub fn read_clipboard() -> String {
    arboard::Clipboard::new().and_then(|mut c| c.get_text()).unwrap_or_default()
}

/// Open a web address from the terminal in the browser.
#[tauri::command(async)]
pub fn open_link(hub: Hubs, id: u32, url: String) -> Result<()> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("Only web addresses can be opened.".into());
    }
    hub.log(crate::hub::Source::System, "you", id, format!("opened link {url}"));
    tauri_plugin_opener::open_url(&url, None::<&str>).map_err(|e| format!("Could not open the link: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_can_save_how_remote_access_connects() {
        let patch = serde_json::json!({ "remote": { "kind": "named", "hostname": "agents.example.com", "port": 47900 } });
        let new = patched(&Settings::default(), patch.as_object().unwrap().clone()).unwrap();
        assert_eq!((new.remote.kind, new.remote.hostname.as_str(), new.remote.port), (crate::settings::TunnelKind::Named, "agents.example.com", 47900));
    }

    fn patch(json: serde_json::Value) -> Result<Settings> {
        patched(&Settings::default(), json.as_object().unwrap().clone())
    }

    #[test]
    fn preferences_are_checked_and_limited() {
        assert_eq!(patch(serde_json::json!({"font_size": 16.0, "compact": true})).unwrap().font_size, 16.0);
        assert!(patch(serde_json::json!({"font_size": "big"})).is_err());
        assert!(patch(serde_json::json!({"require_approval": false})).is_err(), "only through its own command");
        assert!(patch(serde_json::json!({"library": {}})).is_err());
        let all = serde_json::to_value(Settings::default()).unwrap();
        for p in PREFERENCES {
            assert!(all.get(p).is_some(), "{p} is not a setting");
        }
    }
}
