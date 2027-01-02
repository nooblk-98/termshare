// Pure GUI app on Windows: never opens a console window (debug builds included).
#![cfg_attr(windows, windows_subsystem = "windows")]

mod agent_setup;
mod commands;
mod hub;
mod library;
mod mcp;
mod notify;
mod profiles;
mod recordings;
mod reuse;
mod safety;
mod secrets;
mod settings;
mod ssh_config;
mod state;
mod theme_file;
mod timeline;
mod update;
mod window;

use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock};

fn main() {
    settings::install_panic_hook();
    remove_old_versions();
    let crashed = settings::take_crash_flag();
    let cfg = settings::Settings::load();
    let port: u16 = std::env::var("TERMSHARE_PORT").ok().and_then(|p| p.parse().ok()).unwrap_or(cfg.port);

    // One window per MCP port: a second launch just brings the first one forward.
    let app_handle: Arc<OnceLock<tauri::AppHandle>> = Arc::default();
    if std::env::var("TERMSHARE_MULTI").is_err() {
        match settings::acquire_instance(settings::lock_port(port)) {
            settings::Instance::Primary(l) => {
                let handle = app_handle.clone();
                settings::serve_instance(l, move || {
                    if let Some(app) = handle.get() {
                        window::show(app);
                    }
                });
            }
            settings::Instance::Secondary => return,
        }
    }

    let hub = hub::Hub::new(cfg, mcp::load_or_create_token());
    if std::env::args().any(|a| a == "--no-approval") {
        hub.require_approval.store(false, Ordering::SeqCst);
        hub.no_approval_flag.store(true, Ordering::SeqCst);
        hub.log(hub::Source::System, "system", 0, "approvals are OFF (--no-approval launch flag)");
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

    let for_setup = hub.clone();
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(hub)
        .manage(commands::Crashed(crashed))
        .manage(commands::activity::History::default())
        .invoke_handler(tauri::generate_handler![
            commands::answer,
            commands::attach_terminal,
            commands::boot,
            commands::close_session,
            commands::copy_text,
            commands::open_address,
            commands::open_host,
            commands::open_link,
            commands::open_shell,
            commands::patch_settings,
            commands::pause_agent,
            commands::read_clipboard,
            commands::read_terminal,
            commands::reconnect,
            commands::rename_session,
            commands::resize_terminal,
            commands::session_log,
            commands::set_access,
            commands::set_paused,
            commands::set_profile,
            commands::stop_agent,
            commands::write_terminal,
            window::page_ready,
            // hosts
            commands::hosts::delete_credential,
            commands::hosts::delete_folder,
            commands::hosts::delete_host,
            commands::hosts::import_ssh_hosts,
            commands::hosts::read_address,
            commands::hosts::save_credential,
            commands::hosts::save_folder,
            commands::hosts::save_host,
            commands::hosts::session_peek,
            commands::hosts::ssh_config_hosts,
            // profiles
            // connect
            // vault
            commands::vault::change_vault_password,
            commands::vault::create_vault,
            commands::vault::forget_secret,
            commands::vault::lock_vault,
            commands::vault::move_secret,
            commands::vault::save_secret,
            commands::vault::saved_secrets,
            commands::vault::secret_state,
            commands::vault::set_keep_new,
            commands::vault::set_lock_time,
            commands::vault::start_vault_over,
            commands::vault::sync_connect,
            commands::vault::sync_stop,
            commands::vault::sync_vault,
            commands::vault::unlock_vault,
            commands::vault::vault_state,
            // setup
            commands::setup::agent_setup,
            commands::setup::copy_agent_setup,
            commands::setup::copy_token,
            commands::setup::replace_token,
            commands::setup::disconnect_agent,
            commands::setup::test_agent_server,
            commands::setup::import_theme,
            commands::setup::remove_theme,
            commands::setup::reset_appearance,
            // activity
            commands::activity::activity,
            commands::activity::export_runbook,
            commands::activity::list_recordings,
            commands::activity::read_recording,
            commands::activity::recordings_folder,
            commands::activity::open_recordings,
            commands::activity::old_recordings,
            commands::activity::keep_recordings,
            // launch
        ])
        .setup(move |app| {
            let _ = app_handle.set(app.handle().clone());
            let restore = for_setup.settings.lock().unwrap_or_else(|e| e.into_inner()).restore_sessions && std::env::var("TERMSHARE_NO_RESTORE").is_err();
            if restore {
                for_setup.restore();
            }
            window::create(app, &for_setup)?;
            // Old recordings go now and then, also while the app stays open for days.
            let hub = for_setup.clone();
            std::thread::spawn(move || {
                loop {
                    recordings::clean_up(&hub);
                    std::thread::sleep(std::time::Duration::from_secs(6 * 60 * 60));
                }
            });
            Ok(())
        })
        .run(tauri::generate_context!())
        .expect("the window could not be opened");
}

/// Remove old exe files left behind by a background update.
fn remove_old_versions() {
    let Ok(exe) = std::env::current_exe() else { return };
    let Some(files) = exe.parent().and_then(|d| std::fs::read_dir(d).ok()) else { return };
    for e in files.flatten() {
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with("termshare.old.") && name.ends_with(".exe") && Some(e.file_name().as_os_str()) != exe.file_name() {
            let _ = std::fs::remove_file(e.path());
        }
    }
}
