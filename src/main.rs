// Pure GUI app on Windows: never opens a console window (debug builds included).
#![cfg_attr(windows, windows_subsystem = "windows")]

mod hub;
mod mcp;
mod ui;

fn main() -> eframe::Result {
    let hub = hub::Hub::new();
    if std::env::args().any(|a| a == "--no-approval") {
        hub.require_approval.store(false, std::sync::atomic::Ordering::SeqCst);
    }
    let token = mcp::load_or_create_token();
    let port: u16 = std::env::var("TERMSHARE_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(47821);

    {
        let (hub, token) = (hub.clone(), token.clone());
        std::thread::spawn(move || {
            tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
                .unwrap()
                .block_on(mcp::serve(hub, token, port));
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
        Box::new(move |cc| Ok(Box::new(ui::App::new(cc, hub, token)))),
    )
}
