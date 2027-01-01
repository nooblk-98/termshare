// Pure GUI app on Windows: never opens a console window (debug builds included).
#![cfg_attr(windows, windows_subsystem = "windows")]

mod approval_routing;
mod hub;
mod library;
mod icon_svg;
mod icons;
mod mcp;
mod notify;
mod profiles;
mod reuse;
mod safety;
mod secrets;
mod settings;
mod shortcuts;
mod theme;
mod timeline;
mod tray;
mod ui;
mod update;

use std::sync::atomic::Ordering;

fn main() -> eframe::Result {
    settings::install_panic_hook();
    // Remove old exe files left behind by a background update.
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
        && let Ok(rd) = std::fs::read_dir(dir)
    {
        let me = exe.file_name().map(|n| n.to_os_string());
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with("termshare.old.") && name.ends_with(".exe") && Some(e.file_name()) != me {
                let _ = std::fs::remove_file(e.path());
            }
        }
    }
    let crashed = settings::take_crash_flag();
    let cfg = settings::Settings::load();
    let saved_pos = cfg.window_pos;
    let saved_size = cfg.window_size.unwrap_or(settings::DEFAULT_WINDOW_SIZE);
    let saved_maximized = cfg.window_maximized;
    let port: u16 = std::env::var("TERMSHARE_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(cfg.port);

    // One window per MCP port: a second launch just brings the first one forward.
    let mut show_listener = None;
    if std::env::var("TERMSHARE_MULTI").is_err() {
        match settings::acquire_instance(settings::lock_port(port)) {
            settings::Instance::Primary(l) => show_listener = Some(l),
            settings::Instance::Secondary => return Ok(()),
        }
    }

    let token = mcp::load_or_create_token();
    let hub = hub::Hub::new(cfg, token);
    if std::env::args().any(|a| a == "--no-approval") {
        hub.require_approval.store(false, Ordering::SeqCst);
        hub.no_approval_flag.store(true, Ordering::SeqCst);
        hub.log(hub::Source::System, "system", 0, "approvals are OFF (--no-approval launch flag)");
    }
    if let Some(l) = show_listener {
        let hub = hub.clone();
        settings::serve_instance(l, move || {
            let ctx = hub.repaint.lock().unwrap_or_else(|e| e.into_inner()).clone();
            if let Some(ctx) = ctx {
                tray::show_window(&ctx, &hub);
            }
        });
    }

    {
        let hub = hub.clone();
        std::thread::spawn(move || {
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(mcp::serve(hub, port));
        });
    }

    let mut viewport = eframe::egui::ViewportBuilder::default()
        .with_inner_size(saved_size)
        .with_min_inner_size(settings::MIN_WINDOW_SIZE)
        .with_title("termshare")
        // The app draws its own title bar with the session tabs in it.
        .with_decorations(false)
        .with_icon(
            eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))
                .expect("valid icon"),
        );
    if let Some([x, y]) = saved_pos {
        viewport = viewport.with_position([x, y]);
    }
    if saved_maximized {
        viewport = viewport.with_maximized(true);
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "termshare",
        options,
        Box::new(move |cc| Ok(Box::new(ui::App::new(cc, hub, crashed)))),
    )
}
