//! The main window: its place on the screen, closing to the tray, and keeping the
//! page up to date.

use crate::hub::Hub;
use crate::{commands, settings, state};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;
use tauri::menu::{Menu, MenuItem};
use tauri::window::Color;
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{App, AppHandle, Emitter, LogicalPosition, LogicalSize, Manager, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

const MAIN: &str = "main";

pub fn create(app: &App, hub: &Arc<Hub>) -> tauri::Result<()> {
    let st = hub.settings.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let [w, h] = st.window_size.unwrap_or(settings::DEFAULT_WINDOW_SIZE);
    let [min_w, min_h] = settings::MIN_WINDOW_SIZE;
    let mut b = WebviewWindowBuilder::new(app, MAIN, WebviewUrl::default())
        .title("termshare")
        .inner_size(w as f64, h as f64)
        .min_inner_size(min_w as f64, min_h as f64)
        // The page draws the title bar, with the session tabs in it.
        .decorations(false)
        .shadow(true)
        .zoom_hotkeys_enabled(false)
        // Shown by the page once it has drawn itself, so there is no white flash.
        .visible(false)
        .background_color(background(&st.app_theme))
        .on_navigation(|url| matches!(url.scheme(), "tauri") || url.host_str().is_some_and(|h| h == "tauri.localhost" || (cfg!(debug_assertions) && h == "localhost")));
    if std::env::var("TERMSHARE_DATA").is_ok() {
        b = b.data_directory(settings::data_dir().join("webview"));
    }
    let win = b.build()?;
    if let Some([x, y]) = st.window_pos
        && on_a_screen(&win, x as f64, y as f64)
    {
        win.set_position(LogicalPosition::new(x as f64, y as f64))?;
    }
    if st.window_maximized {
        win.maximize()?;
    }
    watch_window(&win, hub);
    tray(app, hub)?;
    feed_page(app.handle(), hub);
    // A page that fails to load must not leave an invisible window.
    let app = app.handle().clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(10)).await;
        if !SHOWN.swap(true, Ordering::SeqCst) {
            show(&app);
        }
    });
    Ok(())
}

/// The window was shown once.
static SHOWN: AtomicBool = AtomicBool::new(false);

/// Window background of a theme (see theme.ts), for the moments before the page draws.
fn background(theme: &str) -> Color {
    match theme {
        "paper" => Color(0xEE, 0xF1, 0xF5, 255),
        "spruce" => Color(0x10, 0x21, 0x1F, 255),
        "high-contrast" => Color(0, 0, 0, 255),
        _ => Color(0x17, 0x1A, 0x20, 255),
    }
}

/// A window left on a screen that is no longer connected would be out of reach.
fn on_a_screen(win: &WebviewWindow, x: f64, y: f64) -> bool {
    win.available_monitors().unwrap_or_default().iter().any(|m| {
        let (p, s) = (m.position().to_logical::<f64>(m.scale_factor()), m.size().to_logical::<f64>(m.scale_factor()));
        x >= p.x - 100.0 && x <= p.x + s.width - 200.0 && y >= p.y - 10.0 && y <= p.y + s.height - 100.0
    })
}

pub fn show(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(MAIN) {
        let _ = w.show();
        let _ = w.unminimize();
        let _ = w.set_focus();
    }
}

pub fn hide(app: &AppHandle) {
    if let Some(w) = app.get_webview_window(MAIN) {
        let _ = w.hide();
    }
}

/// The window is on screen.
pub fn is_seen(app: &AppHandle) -> bool {
    app.get_webview_window(MAIN).is_some_and(|w| w.is_visible().unwrap_or(false) && !w.is_minimized().unwrap_or(false))
}

fn watch_window(win: &WebviewWindow, hub: &Arc<Hub>) {
    let (w, hub) = (win.clone(), hub.clone());
    // Number of the last move or resize; the place is saved once they stop.
    let moves = Arc::new(AtomicU64::new(0));
    win.on_window_event(move |ev| match ev {
        WindowEvent::Focused(on) => {
            hub.window_focused.store(*on, Ordering::SeqCst);
            hub.wake();
        }
        WindowEvent::Moved(_) | WindowEvent::Resized(_) => {
            let n = moves.fetch_add(1, Ordering::SeqCst) + 1;
            let (w, hub, moves) = (w.clone(), hub.clone(), moves.clone());
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_millis(700)).await;
                if moves.load(Ordering::SeqCst) == n {
                    save_place(&w, &hub);
                }
            });
        }
        WindowEvent::CloseRequested { api, .. } => {
            save_place(&w, &hub);
            let to_tray = hub.settings.lock().unwrap_or_else(|e| e.into_inner()).close_to_tray;
            // The installer never waits for an answer.
            if hub.quit_requested.load(Ordering::SeqCst) || crate::update::setup_is_closing_apps() {
                return;
            }
            api.prevent_close();
            if to_tray {
                let _ = w.hide();
            } else {
                crate::closing::request(w.app_handle(), &hub);
            }
        }
        _ => {}
    });
}

fn save_place(w: &WebviewWindow, hub: &Hub) {
    if w.is_minimized().unwrap_or(false) || !w.is_visible().unwrap_or(false) {
        return;
    }
    let maximized = w.is_maximized().unwrap_or(false);
    let k = w.scale_factor().unwrap_or(1.0);
    let place = (!maximized).then(|| {
        let p: LogicalPosition<f64> = w.outer_position().ok()?.to_logical(k);
        let s: LogicalSize<f64> = w.inner_size().ok()?.to_logical(k);
        Some(([p.x as f32, p.y as f32], [s.width as f32, s.height as f32]))
    });
    hub.update_settings(|s| {
        s.window_maximized = maximized;
        if let Some((pos, size)) = place.flatten() {
            s.window_pos = Some(pos);
            s.window_size = Some(size);
        }
    });
}

fn tray(app: &App, hub: &Arc<Hub>) -> tauri::Result<()> {
    let menu = Menu::with_items(
        app,
        &[&MenuItem::with_id(app, "show", "Show termshare", true, None::<&str>)?, &MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?],
    )?;
    let hub = hub.clone();
    TrayIconBuilder::with_id("main")
        .icon(tauri::image::Image::from_bytes(include_bytes!("../assets/icon.png"))?)
        .tooltip("termshare")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, ev| match ev.id().as_ref() {
            "show" => show(app),
            _ => crate::closing::request(app, &hub),
        })
        .on_tray_icon_event(|tray, ev| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                show(tray.app_handle());
            }
        })
        .build(app)?;
    Ok(())
}

/// Send the page the new state after changes, at most about 30 times a second.
fn feed_page(app: &AppHandle, hub: &Arc<Hub>) {
    let (app, hub) = (app.clone(), hub.clone());
    tauri::async_runtime::spawn(async move {
        let mut last = None;
        let mut version = None;
        loop {
            // Also wakes by itself: an agent turns idle without any event.
            let _ = tokio::time::timeout(Duration::from_secs(1), hub.changed.notified()).await;
            commands::vault::lock_if_idle(&app, &hub);
            commands::vault::auto_sync(&app, &hub);
            for id in hub.end_expired_access() {
                let _ = app.emit("access-ended", id);
            }
            hub.notify.tick(&hub);
            let v = hub.settings_version.load(Ordering::SeqCst);
            if version != Some(v) {
                version = Some(v);
                let _ = app.emit("config", state::config(&hub));
            }
            let now = state::live(&hub);
            if last.as_ref() != Some(&now) {
                let _ = app.emit("live", &now);
                last = Some(now);
            }
            tokio::time::sleep(Duration::from_millis(30)).await;
        }
    });
}

/// The page is drawn and can be seen.
#[tauri::command]
pub fn page_ready(window: WebviewWindow) {
    SHOWN.store(true, Ordering::SeqCst);
    let _ = window.show();
    let _ = window.set_focus();
}
