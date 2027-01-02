// Pure GUI app on Windows: never opens a console window (debug builds included).
#![cfg_attr(windows, windows_subsystem = "windows")]

mod agent_setup;
mod closing;
mod commands;
mod connection;
mod hub;
mod keys;
mod library;
mod mcp;
mod notify;
mod paste;
mod shells;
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
mod tunnel;
mod update;
mod window;

use std::sync::atomic::Ordering;
use std::sync::{Arc, OnceLock};

fn main() {
    // Started by ssh for a saved password: hand it over and do nothing else.
    if let Some(code) = keys::askpass(&std::env::args().collect::<Vec<_>>()) {
        std::process::exit(code);
    }
    // Started as the elevated copy for "Use a Windows administrator": answer, and do nothing else.
    if let Some(code) = secrets::admin::elevated_copy(&std::env::args().collect::<Vec<_>>()) {
        std::process::exit(code as i32);
    }
    settings::install_panic_hook();
    remove_old_versions();
    let crashed = settings::take_crash_flag();
    connection::tidy();
    let (cfg, damage) = settings::Settings::load();
    let port = cfg.agent_port();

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
    // With a damaged file the port is not known until the user has chosen what to do.
    let damaged = damage.is_some();
    if !damaged {
        mcp::start(&hub, port);
    }
    let last = {
        let st = hub.settings.lock().unwrap_or_else(|e| e.into_inner());
        if st.restore_sessions && std::env::var("TERMSHARE_NO_RESTORE").is_err() { st.last_sessions.clone() } else { vec![] }
    };
    // After a crash the page asks before it opens them again.
    let (ask, reopen) = if crashed { (last, vec![]) } else { (vec![], last) };

    let for_setup = hub.clone();
    let at_exit = hub.clone();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_opener::init())
        .manage(hub)
        .manage(commands::Crashed(crashed))
        .manage(commands::activity::History::default())
        .manage(commands::launch::Launch { damage: damage.into(), reopen: ask.into() })
        .manage(commands::launch::Updates::default())
        .manage(closing::Question::default())
        .invoke_handler(tauri::generate_handler![
            commands::answer,
            commands::attach_terminal,
            commands::boot,
            commands::close_session,
            commands::copy_text,
            commands::open_address,
            commands::open_host,
            commands::open_link,
            commands::list_shells,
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
            commands::hosts::key_files,
            commands::hosts::pick_key_file,
            commands::hosts::save_key_file,
            commands::hosts::inspect_key,
            commands::hosts::generate_key,
            commands::hosts::put_key,
            commands::hosts::import_ssh_hosts,
            commands::hosts::read_paste,
            commands::hosts::save_credential,
            commands::hosts::save_folder,
            commands::hosts::save_host,
            commands::hosts::session_peek,
            commands::hosts::ssh_config_hosts,
            // profiles
            commands::profiles::profile_new,
            commands::profiles::profile_duplicate,
            commands::profiles::profile_rename,
            commands::profiles::profile_delete,
            commands::profiles::profile_save,
            commands::profiles::profile_try,
            commands::profiles::profile_hints,
            commands::profiles::profile_export,
            commands::profiles::profile_export_file,
            commands::profiles::profile_import,
            commands::profiles::share_session,
            // connect
            commands::connect::allow_weak,
            commands::connect::answer_question,
            commands::connect::replace_key,
            commands::connect::retry_saved,
            commands::connect::stop_retrying,
            commands::connect::save_offered,
            commands::connect::dismiss_offer,
            // vault
            commands::vault::change_vault_password,
            commands::vault::enable_hello_unlock,
            commands::vault::disable_hello_unlock,
            commands::vault::unlock_vault_hello,
            commands::vault::reveal_private_key,
            commands::vault::copy_private_key,
            commands::hosts::generate_pair,
            commands::vault::copy_saved_secret,
            commands::vault::protection,
            commands::vault::protection_off_as_admin,
            commands::vault::reveal_secret,
            commands::vault::set_protection,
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
            // remote access
            commands::remote::copy_remote_token,
            commands::remote::new_remote_token,
            commands::remote::remote_cloudflare_setup,
            commands::remote::remote_cloudflare_cancel,
            commands::remote::remote_install,
            commands::remote::remote_start,
            commands::remote::remote_stop,
            commands::remote::remote_log,
            commands::remote::tunnel_token_saved,
            commands::remote::save_tunnel_token,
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
            closing::close_anyway,
            closing::close_question_shown,
            closing::keep_running,
            commands::launch::check_update,
            commands::launch::diagnostics,
            commands::launch::install_update,
            commands::launch::launch_state,
            commands::launch::open_crash_log,
            commands::launch::open_data_folder,
            commands::launch::open_project,
            commands::launch::platform,
            commands::launch::reopen_sessions,
            commands::launch::replace_settings,
            commands::launch::suggest_port,
            commands::launch::test_notification,
            commands::launch::update_state,
            commands::launch::use_port,
        ])
        .setup(move |app| {
            let _ = app_handle.set(app.handle().clone());
            if !reopen.is_empty() {
                for_setup.restore(reopen);
            }
            for_setup.notify.start(&for_setup, app.handle());
            window::create(app, &for_setup)?;
            if for_setup.settings.lock().unwrap_or_else(|e| e.into_inner()).remote.auto {
                let hub = for_setup.clone();
                tauri::async_runtime::spawn_blocking(move || {
                    if let Err(why) = commands::remote::connect(&hub) {
                        hub.tunnel.fail(why);
                        hub.wake();
                    }
                });
            }
            // Old recordings go now and then, also while the app stays open for days.
            let hub = for_setup.clone();
            std::thread::spawn(move || {
                loop {
                    recordings::clean_up(&hub);
                    std::thread::sleep(std::time::Duration::from_secs(6 * 60 * 60));
                }
            });
            commands::launch::watch_updates(app.handle());
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("the window could not be opened")
        .run(move |_, event| {
            // Every way out passes here, also when Windows shuts down or Setup closes the app.
            if let tauri::RunEvent::Exit = event {
                at_exit.shut_down();
                settings::closed_well();
            }
        });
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
