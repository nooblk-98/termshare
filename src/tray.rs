//! System tray icon (Windows). Closing the window hides it here so sessions keep running.

use crate::hub::Hub;
use eframe::egui;
use std::sync::Arc;
use std::sync::atomic::Ordering;

#[cfg(windows)]
pub struct Tray {
    _icon: tray_icon::TrayIcon,
}
#[cfg(not(windows))]
pub struct Tray;

#[cfg(windows)]
pub fn create(ctx: &egui::Context, hub: &Arc<Hub>) -> Option<Tray> {
    use tray_icon::menu::{Menu, MenuEvent, MenuItem};
    use tray_icon::{Icon, MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};

    let png = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png")).ok()?;
    let icon = Icon::from_rgba(png.rgba, png.width, png.height).ok()?;
    let show = MenuItem::new("Show termshare", true, None);
    let quit = MenuItem::new("Quit", true, None);
    let menu = Menu::new();
    menu.append_items(&[&show, &quit]).ok()?;
    let tray = TrayIconBuilder::new()
        .with_icon(icon)
        .with_tooltip("termshare")
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .build()
        .ok()?;

    let (show_id, quit_id) = (show.id().clone(), quit.id().clone());
    let (ctx, hub) = (ctx.clone(), hub.clone());
    std::thread::spawn(move || {
        let menu_rx = MenuEvent::receiver();
        let tray_rx = TrayIconEvent::receiver();
        loop {
            std::thread::sleep(std::time::Duration::from_millis(120));
            while let Ok(ev) = menu_rx.try_recv() {
                if ev.id == show_id {
                    show_window(&ctx, &hub);
                } else if ev.id == quit_id {
                    hub.quit_requested.store(true, Ordering::SeqCst);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
            while let Ok(ev) = tray_rx.try_recv() {
                if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
                    show_window(&ctx, &hub);
                }
            }
        }
    });
    Some(Tray { _icon: tray })
}

#[cfg(not(windows))]
pub fn create(_ctx: &egui::Context, _hub: &Arc<Hub>) -> Option<Tray> {
    None
}

pub fn show_window(ctx: &egui::Context, hub: &Arc<Hub>) {
    hub.show_requested.store(false, Ordering::SeqCst);
    ctx.send_viewport_cmd(egui::ViewportCommand::Visible(true));
    ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
    ctx.request_repaint();
}
