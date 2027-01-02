//! Remote access: install the tunnel program, turn the tunnel on and off, and hand
//! out what a remote agent needs.

use super::{Hubs, Result, setup::copy_secret};
use crate::hub::Source;
use crate::secrets::{self, Secret};
use crate::settings::TunnelKind;
use crate::tunnel::{Provider, TunnelState, cloudflared, install};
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
            let token = secrets::tunnel_token().map_err(|e| e.to_string())?.ok_or("Save the token of your tunnel first.")?;
            Box::new(cloudflared::Named { hostname, token })
        }
    };
    let program = install::checked()?;
    hub.tunnel.start(&hub, provider, &program, prefs.port, token())?;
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
    secrets::keep_tunnel_token(new.as_ref()).map_err(|e| e.to_string())
}
