// Pure GUI app on Windows: never opens a console window (debug builds included).
#![cfg_attr(windows, windows_subsystem = "windows")]

mod approval_routing;
mod hub;
mod icon_svg;
mod icons;
mod mcp;
mod notify;
mod safety;
mod settings;
mod timeline;
mod tray;
mod ui;
mod update;

use std::sync::atomic::Ordering;

fn main() -> eframe::Result {
    settings::install_panic_hook();
    let crashed = settings::take_crash_flag();
    let cfg = settings::Settings::load();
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

    let options = eframe::NativeOptions {
        viewport: eframe::egui::ViewportBuilder::default()
            .with_inner_size([1200.0, 720.0])
            .with_min_inner_size([860.0, 480.0])
            .with_title("termshare")
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))
                    .expect("valid icon"),
            ),
        ..Default::default()
    };
    eframe::run_native(
        "termshare",
        options,
        Box::new(move |cc| Ok(Box::new(ui::App::new(cc, hub, crashed)))),
    )
}
