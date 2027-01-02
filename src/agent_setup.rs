//! Texts that connect an agent: setup commands for each tool, and the instructions
//! that go with them. Also the diagnostics text for bug reports.

use crate::hub::Hub;
use std::sync::atomic::Ordering;

pub fn mask_token(token: &str) -> String {
    let prefix: String = token.chars().take(6).collect();
    format!("{prefix}…")
}

pub fn claude_mcp_command(url: &str, token: &str) -> String {
    format!("claude mcp add --transport http termshare {url} --header \"Authorization: Bearer {token}\"")
}

pub fn codex_toml(url: &str, token: &str) -> String {
    format!(
        "[mcp_servers.termshare]\nurl = {}\nhttp_headers = {{ Authorization = {} }}\n",
        toml_quote(url),
        toml_quote(&format!("Bearer {token}"))
    )
}

pub fn codex_env_toml(url: &str) -> String {
    format!("[mcp_servers.termshare]\nurl = {}\nbearer_token_env_var = \"TERMSHARE_TOKEN\"\n", toml_quote(url))
}

pub fn codex_env_export(token: &str) -> String {
    format!("$env:TERMSHARE_TOKEN = {}", toml_quote(token))
}

pub fn opencode_config(url: &str, token: &str) -> String {
    let v = serde_json::json!({
        "$schema": "https://opencode.ai/config.json",
        "mcp": {
            "servers": {
                "termshare": {
                    "type": "remote",
                    "url": url,
                    "headers": { "Authorization": format!("Bearer {token}") }
                }
            }
        }
    });
    serde_json::to_string_pretty(&v).unwrap_or_default()
}

pub fn opencode_cli(url: &str, token: &str) -> String {
    format!("opencode mcp add termshare --url \"{url}\" --header \"Authorization=Bearer {token}\"")
}

pub fn mcp_servers_json(name: &str, url: &str, token: &str) -> String {
    let v = serde_json::json!({
        "mcpServers": {
            name: {
                "type": "http",
                "url": url,
                "headers": { "Authorization": format!("Bearer {token}") }
            }
        }
    });
    serde_json::to_string_pretty(&v).unwrap_or_default()
}

pub fn toml_quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Plain-text briefing a user can paste into any AI chat so it can join the session over HTTP.
pub fn agent_instructions(url: &str, token: &str, bound: Option<u32>) -> String {
    let (scope, sid) = match bound {
        Some(id) => (
            format!("This endpoint is bound to terminal session {id}: the \"session\" argument is optional and it can only control that session."),
            format!("{id}"),
        ),
        None => (
            "Start with list_sessions to see the terminal sessions I have shared with you, then pass the session id to the other tools.".to_string(),
            "1".to_string(),
        ),
    };
    "You can see and control my live terminal through termshare, a local MCP server (JSON-RPC 2.0 over HTTP).

Endpoint: @URL@
Header:   Authorization: Bearer @TOKEN@

@SCOPE@

Call a tool with an HTTP POST, for example (use curl.exe on Windows):
  curl -s -X POST @URL@ -H \"Authorization: Bearer @TOKEN@\" -H \"Content-Type: application/json\" -d '{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"read_screen\",\"arguments\":{\"session\":@SID@}}}'

Tools (all via method \"tools/call\"):
  list_sessions            - shared sessions (with ssh arguments)
  list_hosts               - saved hosts: name, ssh arguments, group, open
  save_host(ssh_args, name, group) - save an ssh host to Saved hosts; pass session to save an open ssh session
  connect(host | ssh_args, new_session) - get a session from a saved host name or ssh arguments (omit both for a local shell); returns one that is already open there when it is free, new_session=true always opens another
  read_screen(session)     - what is on screen right now
  read_output(session, since) - raw output since a byte cursor (returns the next cursor)
  run_command(session, command, timeout_secs) - run a command and get output + exit code (needs a POSIX shell)
  send_input(session, text) - raw keystrokes (use \\r for Enter, \\u0003 for Ctrl-C), for prompts/editors
  wait_for(session, pattern, timeout_secs)
  close_session(session)

Rules: it is the same shell I am typing in, so read_screen first and do not interrupt what I am doing. Ask before anything destructive. I may have to approve each action in the app, so wait for it; in Auto mode your commands run directly. Never print or store the token."
        .replace("@URL@", url)
        .replace("@TOKEN@", token)
        .replace("@SCOPE@", &scope)
        .replace("@SID@", &sid)
}

/// Titled code box with a Copy button; `shown` may mask secrets, `full` is what gets copied.
/// Plain-text report for bug reports. It never contains the MCP token.
pub fn diagnostics_text(hub: &Hub) -> String {
    let status = hub.mcp_status.lock().unwrap_or_else(|e| e.into_inner()).clone();
    let port = std::fs::read_to_string(crate::settings::port_file()).unwrap_or_else(|_| "unknown".into());
    let token = hub.token.lock().unwrap_or_else(|e| e.into_inner()).clone();
    format!(
        "termshare {}\nOS: {} {}\nMCP: {}\nMCP port: {}\nApprovals required: {}\nAI paused: {}\nAI clients connected: {}\nToken file: {} (token length {})\nData folder: {}\n",
        env!("CARGO_PKG_VERSION"),
        std::env::consts::OS,
        std::env::consts::ARCH,
        status,
        port.trim(),
        hub.require_approval.load(Ordering::SeqCst),
        hub.paused.load(Ordering::SeqCst),
        hub.client_snapshot().len(),
        crate::mcp::token_path().display(),
        token.len(),
        crate::settings::data_dir().display(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    const TOK: &str = "0123456789abcdef0123456789abcdef";

    #[test]
    fn token_is_masked_and_never_shown_in_full() {
        let m = mask_token(TOK);
        assert_eq!(m, "012345…");
        assert!(!m.contains("6789abcdef"));
        assert!(mask_token("short").ends_with('…'));
    }

    #[test]
    fn claude_snippet_has_command_url_and_header() {
        let url = "http://127.0.0.1:47821/mcp";
        let full = claude_mcp_command(url, TOK);
        assert!(full.contains("claude mcp add --transport http termshare"));
        assert!(full.contains(url));
        assert!(full.contains(&format!("\"Authorization: Bearer {TOK}\"")));
        let shown = claude_mcp_command(url, &mask_token(TOK));
        assert!(!shown.contains(TOK) && shown.contains("012345…"));
    }

    #[test]
    fn codex_snippets_are_valid_toml_shapes_and_escape_values() {
        let url = "http://127.0.0.1:47821/mcp";
        let full = codex_toml(url, TOK);
        assert!(full.lines().any(|l| l == "[mcp_servers.termshare]"));
        assert!(full.contains(&format!("url = \"{url}\"")));
        assert!(full.contains(&format!("http_headers = {{ Authorization = \"Bearer {TOK}\" }}")));
        let env = codex_env_toml(url);
        assert!(env.contains("bearer_token_env_var = \"TERMSHARE_TOKEN\""));
        let ex = codex_env_export(TOK);
        assert_eq!(ex, format!("$env:TERMSHARE_TOKEN = \"{TOK}\""));
        // Quoting helper escapes backslash, quote and control characters.
        assert_eq!(toml_quote("a\"b\\c\n"), "\"a\\\"b\\\\c\\n\"");
        assert!(codex_toml(url, &mask_token(TOK)).contains("Bearer 012345…"));
        assert!(!codex_toml(url, &mask_token(TOK)).contains(TOK));
    }

    #[test]
    fn opencode_and_other_json_snippets_parse_and_match_schema() {
        let url = "http://127.0.0.1:47821/mcp/session/7";
        let full = opencode_config(url, TOK);
        let v: serde_json::Value = serde_json::from_str(&full).expect("valid OpenCode JSON");
        assert_eq!(v["$schema"], "https://opencode.ai/config.json");
        let srv = &v["mcp"]["servers"]["termshare"];
        assert_eq!(srv["type"], "remote");
        assert_eq!(srv["url"], url);
        assert_eq!(srv["headers"]["Authorization"], format!("Bearer {TOK}"));
        assert!(v["mcp"].get("termshare").is_none(), "must use the v2 mcp.servers layout");
        let shown = opencode_config(url, &mask_token(TOK));
        assert!(!shown.contains(TOK) && shown.contains("012345…"));
        let cli = opencode_cli(url, TOK);
        assert!(cli.starts_with("opencode mcp add termshare --url \""));
        assert!(cli.contains(&format!("\"Authorization=Bearer {TOK}\"")));

        let other = mcp_servers_json("termshare-session-7", url, TOK);
        let v: serde_json::Value = serde_json::from_str(&other).expect("valid mcpServers JSON");
        let srv = &v["mcpServers"]["termshare-session-7"];
        assert_eq!(srv["type"], "http");
        assert_eq!(srv["url"], url);
        assert_eq!(srv["headers"]["Authorization"], format!("Bearer {TOK}"));
        let other_shown = mcp_servers_json("termshare-session-7", url, &mask_token(TOK));
        assert!(!other_shown.contains(TOK));
    }

    #[test]
    fn briefing_fills_placeholders_and_has_valid_json_example() {
        let t = agent_instructions("http://127.0.0.1:47821/mcp", "TOKEN123", None);
        assert!(t.contains("http://127.0.0.1:47821/mcp") && t.contains("TOKEN123"));
        assert!(!t.contains('@'), "unreplaced placeholder: {t}");
        let body = t.split("-d '").nth(1).unwrap().split('\'').next().unwrap();
        let v: serde_json::Value = serde_json::from_str(body).expect("example body must be valid JSON");
        assert_eq!(v["params"]["name"], "read_screen");
    }

    #[test]
    fn bound_briefing_mentions_the_session() {
        let t = agent_instructions("http://127.0.0.1:47821/mcp/session/7", "T", Some(7));
        assert!(t.contains("bound to terminal session 7"));
        assert!(t.contains("\"session\":7"));
    }
}
