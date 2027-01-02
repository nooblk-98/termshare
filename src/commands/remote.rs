//! Remote access: install the tunnel program, turn the tunnel on and off, and hand
//! out what a remote agent needs.

use crate::hub::Hub;
use std::sync::Arc;
use super::{Hubs, Result, setup::copy_secret};
use crate::hub::Source;
use crate::secrets::{self, Secret};
use crate::settings::TunnelKind;
use crate::tunnel::{Provider, SetupStep, TunnelState, cloudflared, install, setup};
use std::sync::atomic::Ordering;

/// Remote agents have a token of their own.
fn token_path() -> std::path::PathBuf {
    crate::settings::data_dir().join("remote-token")
}

pub(super) fn token() -> String {
    crate::mcp::load_or_create_token_from(&token_path())
}

#[tauri::command(async)]
pub fn copy_remote_token(bearer: bool) -> Result<()> {
    copy_secret(if bearer { format!("Bearer {}", token()) } else { token() })
}

/// A new token. Every remote agent is cut off.
#[tauri::command(async)]
pub fn new_remote_token(hub: Hubs) -> Result<()> {
    let new = crate::mcp::new_token();
    crate::mcp::save_token_to(&token_path(), &new).map_err(|e| format!("The token was not replaced: {e}"))?;
    if let Some(live) = hub.remote_token.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
        *live = new;
    }
    hub.drop_remote_agents();
    hub.log(Source::System, "you", 0, "replaced the remote access token");
    Ok(())
}

#[tauri::command]
pub async fn remote_install(hub: Hubs<'_>) -> Result<()> {
    let hub = hub.inner().clone();
    if hub.tunnel.installing.swap(true, Ordering::SeqCst) {
        return Ok(());
    }
    hub.wake();
    let worker = tauri::async_runtime::spawn_blocking(install::install).await;
    hub.tunnel.installing.store(false, Ordering::SeqCst);
    hub.wake();
    worker.map_err(|e| format!("The installation stopped: {e}"))?
}

#[tauri::command(async)]
pub fn remote_start(hub: Hubs) -> Result<()> {
    connect(&hub)
}

/// Turn remote access on with the saved choices.
pub fn connect(hub: &Arc<Hub>) -> Result<()> {
    let (prefs, local_port) = {
        let s = hub.settings.lock().unwrap_or_else(|e| e.into_inner());
        (s.remote.clone(), s.agent_port())
    };
    if prefs.port == local_port {
        return Err("The remote port must differ from the port of local agents.".into());
    }
    let provider: Box<dyn Provider> = match prefs.kind {
        TunnelKind::Quick => Box::new(cloudflared::Quick { config: install::empty_config() }),
        TunnelKind::Named => {
            let hostname = cloudflared::hostname(&prefs.hostname).ok_or("Enter the host name of your tunnel, such as term.example.com.")?;
            let dir = crate::settings::data_dir();
            match setup::own(&dir).filter(|o| o.hostname == hostname) {
                Some(own) => Box::new(cloudflared::Own { config: setup::run_config(&dir, &own, prefs.port)?, hostname }),
                None => {
                    let token = secrets::tunnel_token().map_err(|e| e.to_string())?.ok_or("Set up the tunnel with Cloudflare, or save its token, first.")?;
                    Box::new(cloudflared::Named { hostname, token })
                }
            }
        }
    };
    let program = install::checked()?;
    hub.tunnel.start(hub, provider, &program, prefs.port, token())?;
    hub.update_settings(|s| s.remote.used = true);
    hub.wake();
    Ok(())
}

#[tauri::command(async)]
pub fn remote_stop(hub: Hubs) {
    hub.tunnel.stop(&hub);
}

#[tauri::command(async)]
pub fn remote_log(hub: Hubs) -> Vec<String> {
    hub.tunnel.log()
}

#[tauri::command(async)]
pub fn tunnel_token_saved() -> Result<bool> {
    Ok(secrets::tunnel_token().map_err(|e| e.to_string())?.is_some())
}

/// Keep the token of the user's tunnel; an empty text forgets it.
#[tauri::command(async)]
pub fn save_tunnel_token(hub: Hubs, token: Secret) -> Result<()> {
    if matches!(hub.tunnel.view().state, TunnelState::Starting | TunnelState::On) {
        return Err("Turn remote access off first.".into());
    }
    let new = match token.expose().trim() {
        "" => None,
        pasted => Some(Secret::new(cloudflared::token(pasted).ok_or("This is not a tunnel token. It starts with eyJ.")?)),
    };
    secrets::keep_tunnel_token(new.as_ref()).map_err(|e| e.to_string())?;
    // A token that was pasted now takes the place of a tunnel made before.
    if new.is_some() {
        setup::forget(&crate::settings::data_dir());
    }
    hub.wake();
    Ok(())
}

/// Sign in to Cloudflare in the browser, then make the tunnel and its DNS record.
#[tauri::command]
pub async fn remote_cloudflare_setup(hub: Hubs<'_>, hostname: String) -> Result<()> {
    let hub = hub.inner().clone();
    let hostname = cloudflared::hostname(&hostname).ok_or("Type an address like agents.example.com.")?;
    if matches!(hub.tunnel.view().state, TunnelState::Starting | TunnelState::On) {
        return Err("Turn remote access off first.".into());
    }
    let program = install::checked()?;
    {
        let mut running = hub.tunnel.setup.lock().unwrap_or_else(|e| e.into_inner());
        if running.is_some() {
            return Err("The setup is already running.".into());
        }
        *running = Some(SetupStep { step: "Starting".into(), url: None });
        hub.tunnel.cancel_setup.store(false, Ordering::SeqCst);
    }
    hub.wake();
    let (worker, name) = (hub.clone(), hostname.clone());
    let done = tauri::async_runtime::spawn_blocking(move || {
        let config = install::empty_config();
        let mut run = setup::cloudflared(&program, &config, &worker.tunnel.cancel_setup);
        setup::make(&crate::settings::data_dir(), &name, &mut run, &mut |step, url| {
            *worker.tunnel.setup.lock().unwrap_or_else(|e| e.into_inner()) = Some(SetupStep { step: step.into(), url: url.map(str::to_string) });
            worker.wake();
        })
    })
    .await;
    *hub.tunnel.setup.lock().unwrap_or_else(|e| e.into_inner()) = None;
    hub.wake();
    done.map_err(|e| format!("The setup stopped: {e}"))??;
    hub.log(Source::System, "you", 0, format!("set up a Cloudflare tunnel for {hostname}"));
    Ok(())
}

#[tauri::command(async)]
pub fn remote_cloudflare_cancel(hub: Hubs) {
    hub.tunnel.cancel_setup.store(true, Ordering::SeqCst);
}
