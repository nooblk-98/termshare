//! Opening and updating the app, and desktop notifications.

use super::{Hubs, Result};
use crate::hub::Hub;
use crate::settings::{self, Damage, SavedSession, Settings};
use crate::{mcp, update};
use serde::Serialize;
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};
use ts_rs::TS;

// ---------- opening ----------

/// What the last run left for the user to decide.
pub struct Launch {
    pub damage: Mutex<Option<Damage>>,
    /// Sessions that were open, when the user is asked about them first.
    pub reopen: Mutex<Vec<SavedSession>>,
}

#[derive(Serialize, TS, Clone, Debug)]
#[ts(export)]
pub struct LaunchView {
    pub damage: Option<Damage>,
    pub reopen: usize,
    /// Where crashes are noted.
    pub log: String,
}

#[tauri::command(async)]
pub fn launch_state(launch: State<Launch>) -> LaunchView {
    LaunchView {
        damage: launch.damage.lock().unwrap_or_else(|e| e.into_inner()).clone(),
        reopen: launch.reopen.lock().unwrap_or_else(|e| e.into_inner()).len(),
        log: settings::crash_log_path().display().to_string(),
    }
}

/// Go on after a damaged settings file: with the copy from an earlier start, or from scratch.
#[tauri::command(async)]
pub fn replace_settings(hub: Hubs, launch: State<Launch>, use_copy: bool) -> Result<()> {
    let mut damage = launch.damage.lock().unwrap_or_else(|e| e.into_inner());
    if damage.is_none() {
        return Ok(());
    }
    let new = if use_copy {
        Settings::backup().ok_or("The copy cannot be read either.")?
    } else {
        // The app was used before, so there is no need for the welcome.
        Settings { welcomed: true, ..Settings::default() }
    };
    let last = if new.restore_sessions { new.last_sessions.clone() } else { vec![] };
    hub.require_approval.store(new.require_approval && !hub.no_approval_flag.load(Ordering::SeqCst), Ordering::SeqCst);
    hub.manual_enter.store(new.manual_enter, Ordering::SeqCst);
    let port = new.agent_port();
    Settings::decided();
    hub.update_settings(|s| *s = new);
    *damage = None;
    mcp::start(&hub, port);
    hub.restore(last);
    Ok(())
}

/// Open the sessions of the last run again, or forget them.
#[tauri::command(async)]
pub fn reopen_sessions(hub: Hubs, launch: State<Launch>, yes: bool) {
    let list = std::mem::take(&mut *launch.reopen.lock().unwrap_or_else(|e| e.into_inner()));
    if yes {
        hub.restore(list);
    } else {
        hub.persist();
    }
}

fn server_failed(hub: &Hub) -> bool {
    hub.mcp_status.lock().unwrap_or_else(|e| e.into_inner()).starts_with("FAILED")
}

/// A port after `taken` for the agent server. The one before it must be free too: it
/// tells a second start of the app that this one is running.
fn free_port(taken: u16, free: impl Fn(u16) -> bool) -> Option<u16> {
    (taken.saturating_add(1)..=taken.saturating_add(40)).find(|p| free(*p) && free(settings::lock_port(*p)))
}

fn is_free(port: u16) -> bool {
    TcpListener::bind(("127.0.0.1", port)).is_ok()
}

#[tauri::command(async)]
pub fn suggest_port(hub: Hubs) -> Option<u16> {
    let taken = hub.settings.lock().unwrap_or_else(|e| e.into_inner()).agent_port();
    free_port(taken, is_free)
}

/// Move the agent server to another port after the wanted one was taken.
#[tauri::command(async)]
pub fn use_port(app: AppHandle, hub: Hubs, port: u16) -> Result<()> {
    if !server_failed(&hub) {
        return Err("The agent server is running already.".into());
    }
    if port < 1024 || !is_free(port) {
        return Err(format!("Port {port} is not free."));
    }
    hub.update_settings(|s| s.port = port);
    *hub.mcp_status.lock().unwrap_or_else(|e| e.into_inner()) = "starting".into();
    mcp::start(&hub, port);
    // The next start looks for this copy beside the new port.
    if let Ok(l) = TcpListener::bind(("127.0.0.1", settings::lock_port(port))) {
        settings::serve_instance(l, move || crate::window::show(&app));
    }
    Ok(())
}

// ---------- updates ----------

#[derive(Serialize, TS, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum UpdateStep {
    #[default]
    Idle,
    Checking,
    /// This is the newest version.
    Latest,
    Available,
    Downloading,
    Verifying,
    Installing,
    /// The new version starts the next time the app is opened.
    Installed,
    Failed,
}

#[derive(Serialize, TS, Clone, Debug, Default, PartialEq)]
#[ts(export)]
pub struct UpdateView {
    pub step: UpdateStep,
    /// The newer version, once one is known.
    pub version: String,
    pub error: String,
    /// Bytes downloaded, and bytes in all.
    pub done: u64,
    pub size: u64,
    /// When GitHub was asked last.
    pub checked: Option<u64>,
}

#[derive(Default)]
pub struct Updates {
    view: Mutex<UpdateView>,
    found: Mutex<Option<update::Update>>,
    /// A check or an installation is going on.
    busy: AtomicBool,
}

fn show(app: &AppHandle, f: impl FnOnce(&mut UpdateView)) {
    let updates = app.state::<Updates>();
    let mut v = updates.view.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut v);
    let _ = app.emit("update", v.clone());
}

/// Run `work` unless something is going on already or the update is in place.
fn work(app: &AppHandle, work: impl FnOnce(&Updates) -> Result<()>) {
    let updates = app.state::<Updates>();
    if updates.view.lock().unwrap_or_else(|e| e.into_inner()).step == UpdateStep::Installed || updates.busy.swap(true, Ordering::SeqCst) {
        return;
    }
    if let Err(e) = work(&updates) {
        settings::log_error(format!("update: {e}"));
        show(app, |v| (v.step, v.error) = (UpdateStep::Failed, e));
    }
    updates.busy.store(false, Ordering::SeqCst);
}

fn check(app: &AppHandle) {
    work(app, |updates| {
        show(app, |v| v.step = UpdateStep::Checking);
        let found = update::latest()?;
        show(app, |v| {
            v.step = if found.is_some() { UpdateStep::Available } else { UpdateStep::Latest };
            (v.version, v.size) = found.as_ref().map_or_else(Default::default, |u| (u.version.clone(), u.size));
            v.checked = Some(chrono::Utc::now().timestamp_millis() as u64);
        });
        *updates.found.lock().unwrap_or_else(|e| e.into_inner()) = found;
        Ok(())
    });
}

fn install(app: &AppHandle) {
    work(app, |updates| {
        let Some(u) = updates.found.lock().unwrap_or_else(|e| e.into_inner()).clone() else { return Ok(()) };
        show(app, |v| (v.step, v.done) = (UpdateStep::Downloading, 0));
        let path = update::download(&u, |done| show(app, |v| v.done = done))?;
        show(app, |v| v.step = UpdateStep::Verifying);
        let installer = update::verify(&u, path)?;
        show(app, |v| v.step = UpdateStep::Installing);
        update::install(&installer)?;
        show(app, |v| v.step = UpdateStep::Installed);
        Ok(())
    });
}

/// Look for updates now and then, and install them if the user wants that.
pub fn watch_updates(app: &AppHandle) {
    // A debug build only rehearses updates, and only when asked to.
    if cfg!(debug_assertions) && std::env::var_os("TERMSHARE_FAKE_UPDATE").is_none() {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(if cfg!(debug_assertions) { 6 } else { 20 }));
        loop {
            check(&app);
            if app.state::<Arc<Hub>>().settings.lock().unwrap_or_else(|e| e.into_inner()).auto_update && cfg!(windows) && (update::installed() || cfg!(debug_assertions)) {
                install(&app);
            }
            std::thread::sleep(Duration::from_secs(12 * 3600));
        }
    });
}

#[tauri::command(async)]
pub fn update_state(updates: State<Updates>) -> UpdateView {
    updates.view.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

#[tauri::command(async)]
pub fn check_update(app: AppHandle) {
    check(&app);
}

#[tauri::command(async)]
pub fn install_update(app: AppHandle) -> Result<()> {
    if !cfg!(windows) {
        return Err("Get the new version from the page of the project.".into());
    }
    install(&app);
    Ok(())
}

// ---------- about ----------

/// Such as "Windows, x64".
#[tauri::command]
pub fn platform() -> String {
    let os = match std::env::consts::OS {
        "windows" => "Windows",
        "linux" => "Linux",
        other => other,
    };
    let arch = match std::env::consts::ARCH {
        "x86_64" => "x64",
        "aarch64" => "ARM64",
        other => other,
    };
    format!("{os}, {arch}")
}

/// A summary for a bug report, without the token.
#[tauri::command(async)]
pub fn diagnostics(hub: Hubs) -> String {
    crate::agent_setup::diagnostics_text(&hub)
}

/// Open the page of the project, or of one of its releases.
#[tauri::command(async)]
pub fn open_project(version: Option<String>) -> Result<()> {
    let mut url = format!("https://github.com/{}", update::REPO);
    if let Some(v) = version.filter(|v| v.chars().all(|c| c.is_ascii_alphanumeric() || ".-+".contains(c))) {
        url += &format!("/releases/tag/v{v}");
    }
    tauri_plugin_opener::open_url(&url, None::<&str>).map_err(|e| format!("Could not open the page: {e}"))
}

#[tauri::command(async)]
pub fn open_crash_log() -> Result<()> {
    let path = settings::crash_log_path();
    if !path.exists() {
        return Err("There is no crash log: termshare has not crashed on this PC.".into());
    }
    tauri_plugin_opener::open_path(&path, None::<&str>).map_err(|e| format!("Could not open the crash log: {e}"))
}

#[tauri::command(async)]
pub fn open_data_folder() -> Result<()> {
    tauri_plugin_opener::open_path(settings::data_dir(), None::<&str>).map_err(|e| format!("Could not open the folder: {e}"))
}

// ---------- notifications ----------

#[tauri::command(async)]
pub fn test_notification(hub: Hubs) -> Result<()> {
    hub.notify.test()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_suggested_port_leaves_room_for_the_lock() {
        assert_eq!(free_port(47821, |p| p != 47821), Some(47823));
        assert_eq!(free_port(47821, |p| p > 47830), Some(47832));
        assert_eq!(free_port(47821, |_| false), None);
        assert_eq!(free_port(65535, |_| false), None);
    }
}
