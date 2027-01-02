//! Connecting agents: setup text, the token and the local server. Also themes from files.

use super::{Hubs, Result};
use crate::agent_setup;
use crate::hub::{Decision, Hub, Source};
use crate::settings::Settings;
use crate::theme_file;
use crate::tunnel::TunnelState;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::Duration;

#[derive(Deserialize, ts_rs::TS, Clone, Copy)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum AgentKind {
    ClaudeCode,
    Codex,
    Opencode,
    Other,
    /// Any chat that can run commands: a briefing to paste.
    Chat,
}

#[derive(Serialize, ts_rs::TS)]
#[ts(export)]
pub struct AgentSetup {
    pub help: String,
    /// What to paste, with dots in place of the token.
    pub text: String,
}

fn setup_text(kind: AgentKind, url: &str, token: &str) -> String {
    match kind {
        AgentKind::ClaudeCode => agent_setup::claude_mcp_command(url, token),
        AgentKind::Codex => agent_setup::codex_toml(url, token),
        AgentKind::Opencode => agent_setup::opencode_config(url, token),
        AgentKind::Other => agent_setup::mcp_servers_json("termshare", url, token),
        AgentKind::Chat => agent_setup::agent_instructions(url, token),
    }
}

fn local_url(hub: &Hub) -> Result<String> {
    let status = hub.mcp_status.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if status.starts_with("http://") { Ok(status) } else { Err("The local server is not running.".into()) }
}

fn token(hub: &Hub) -> String {
    hub.token.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The address and token an agent is set up with. While remote access is on that is
/// the public address, which works from this PC too.
fn endpoint(hub: &Hub) -> Result<(String, String)> {
    let remote = hub.tunnel.view();
    match remote.url.filter(|_| remote.state == TunnelState::On) {
        Some(url) => Ok((format!("{url}/mcp"), super::remote::token())),
        None => Ok((local_url(hub)?, token(hub))),
    }
}

/// Copy a token or password. Windows leaves it out of the clipboard history and other PCs.
pub fn copy_secret(text: String) -> Result<()> {
    let failed = |e| format!("Could not copy: {e}");
    let mut clipboard = arboard::Clipboard::new().map_err(failed)?;
    let set = clipboard.set();
    #[cfg(windows)]
    let set = {
        use arboard::SetExtWindows;
        set.exclude_from_history().exclude_from_cloud()
    };
    set.text(text).map_err(failed)
}

#[tauri::command(async)]
pub fn agent_setup(hub: Hubs, kind: AgentKind) -> Result<AgentSetup> {
    let help = match kind {
        AgentKind::ClaudeCode => "Run this once in any terminal.",
        AgentKind::Codex => "Add this to the file .codex/config.toml in your home folder.",
        AgentKind::Opencode => "Add this to the file .config/opencode/opencode.json in your home folder.",
        AgentKind::Other => "Most other agents take this in their MCP settings file.",
        AgentKind::Chat => "Paste this into an AI chat that can run commands on this PC. Your token goes along, so use a chat you trust.",
    };
    Ok(AgentSetup { help: help.into(), text: setup_text(kind, &endpoint(&hub)?.0, "••••••") })
}

#[tauri::command(async)]
pub fn copy_agent_setup(hub: Hubs, kind: AgentKind) -> Result<()> {
    let (url, token) = endpoint(&hub)?;
    copy_secret(setup_text(kind, &url, &token))
}

#[tauri::command(async)]
pub fn copy_token(hub: Hubs) -> Result<()> {
    copy_secret(token(&hub))
}

/// A new token. Every agent is cut off.
#[tauri::command(async)]
pub fn replace_token(hub: Hubs) -> Result<()> {
    hub.rotate_token().map_err(|e| format!("The token was not replaced: {e}"))?;
    // Nothing an agent asked for before can still be allowed.
    let waiting: Vec<u32> = hub.pending.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|p| p.id).collect();
    for id in waiting {
        hub.resolve(id, Decision::Deny);
    }
    hub.log(Source::System, "you", 0, "replaced the secret token");
    Ok(())
}

/// Cut one agent off. What it asked for is refused, so it cannot run later.
#[tauri::command(async)]
pub fn disconnect_agent(hub: Hubs, sid: String) {
    let clients = hub.client_snapshot();
    let Some((_, gone)) = clients.iter().find(|(s, _)| *s == sid) else { return };
    let name = gone.name.clone();
    hub.revoke_client(&sid);
    // Requests carry the name only. Another agent of that name keeps them.
    if !clients.iter().any(|(s, c)| *s != sid && c.name == name) {
        let waiting: Vec<u32> = hub.pending.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|p| p.agent == name).map(|p| p.id).collect();
        for id in waiting {
            hub.resolve(id, Decision::Deny);
        }
    }
    hub.log(Source::System, "you", 0, format!("disconnected {name}"));
}

/// Ask the local server something the way an agent would, token included.
#[tauri::command(async)]
pub fn test_agent_server(hub: Hubs) -> Result<()> {
    let url = local_url(&hub)?;
    let address = url.trim_start_matches("http://").trim_end_matches("/mcp");
    ping(address, &token(&hub)).map_err(|e| format!("The local server does not answer: {e}"))
}

fn ping(address: &str, token: &str) -> std::io::Result<()> {
    let body = r#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#;
    let mut s = TcpStream::connect(address)?;
    s.set_read_timeout(Some(Duration::from_secs(5)))?;
    s.write_all(
        format!("POST /mcp HTTP/1.1\r\nHost: {address}\r\nAuthorization: Bearer {token}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len())
            .as_bytes(),
    )?;
    let mut answer = String::new();
    s.take(64 * 1024).read_to_string(&mut answer)?;
    let first = answer.lines().next().unwrap_or_default();
    if first.contains(" 200 ") { Ok(()) } else { Err(std::io::Error::other(format!("it said \"{first}\""))) }
}

// ---------- appearance ----------

/// Save the themes of a file. Returns the id of the first one.
#[tauri::command(async)]
pub fn import_theme(hub: Hubs, text: String, file: String) -> Result<String> {
    const MOST: usize = 100;
    if text.len() > 2 * 1024 * 1024 {
        return Err("This file is too large for a theme.".into());
    }
    let new = theme_file::read(&text, &file)?;
    let first = new[0].id.clone();
    let mut full = false;
    hub.update_settings(|s| {
        let kept: Vec<_> = s.terminal_themes.iter().filter(|t| new.iter().all(|n| n.id != t.id)).cloned().collect();
        full = kept.len() + new.len() > MOST;
        if !full {
            s.terminal_themes = kept.into_iter().chain(new).collect();
        }
    });
    if full { Err("There are too many imported themes. Remove some first.".into()) } else { Ok(first) }
}

/// Places that used the theme follow the app again.
#[tauri::command(async)]
pub fn remove_theme(hub: Hubs, id: String) {
    hub.update_settings(|s| {
        s.terminal_themes.retain(|t| t.id != id);
        if s.theme == id {
            s.theme = "app".into();
        }
        for h in &mut s.library.hosts {
            h.terminal_theme.take_if(|t| *t == id);
        }
    });
}

fn with_default_look(s: &Settings) -> Settings {
    let d = Settings::default();
    Settings {
        app_theme: d.app_theme,
        theme: d.theme,
        agent_color: d.agent_color,
        font_family: d.font_family,
        font_size: d.font_size,
        line_spacing: d.line_spacing,
        cursor_style: d.cursor_style,
        hosts_side: d.hosts_side,
        hosts_collapsed: d.hosts_collapsed,
        panel_side: d.panel_side,
        panel_collapsed: d.panel_collapsed,
        tabs_on_side: d.tabs_on_side,
        compact: d.compact,
        ..s.clone()
    }
}

#[tauri::command(async)]
pub fn reset_appearance(hub: Hubs) {
    hub.update_settings(|s| *s = with_default_look(s));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resetting_the_look_keeps_everything_else() {
        let s = with_default_look(&Settings { font_size: 20.0, port: 5000, app_theme: "paper".into(), ..Default::default() });
        assert_eq!((s.font_size, s.port, s.app_theme.as_str()), (14.0, 5000, "graphite"));
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_connection_test_notices_a_wrong_token() {
        let hub = Hub::new(Settings::default(), "right".into());
        crate::mcp::start(&hub, 48110);
        let url = loop {
            if let Ok(u) = local_url(&hub) {
                break u;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        };
        let address = url.trim_start_matches("http://").trim_end_matches("/mcp").to_string();
        let try_with = |token: &'static str| {
            let address = address.clone();
            tokio::task::spawn_blocking(move || ping(&address, token))
        };
        assert!(try_with("right").await.unwrap().is_ok());
        assert!(try_with("wrong").await.unwrap().unwrap_err().to_string().contains("401"));
    }
}
