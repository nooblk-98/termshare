//! Minimal MCP server (streamable HTTP, JSON responses) on 127.0.0.1.
//! Protected by a bearer token and an Origin check.

use crate::hub::{ClientAccess, Hub, SessionMode, Source, clean};
use crate::settings::{SavedHost, default_host_name};
use crate::safety::{self, Class};
use axum::{
    Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
};
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

#[derive(Clone)]
struct AppState {
    hub: Arc<Hub>,
}

pub fn token_path() -> std::path::PathBuf {
    crate::settings::data_dir().join("token")
}

pub fn new_token() -> String {
    (0..4).map(|_| format!("{:016x}", rand::random::<u64>())).collect()
}

pub fn save_token_to(path: &std::path::Path, token: &str) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    crate::settings::write_atomic(path, token.as_bytes())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

pub fn save_token(token: &str) -> std::io::Result<()> {
    save_token_to(&token_path(), token)
}

pub fn load_or_create_token_from(path: &std::path::Path) -> String {
    if let Ok(t) = std::fs::read_to_string(path) {
        let t = t.trim().to_string();
        if t.len() >= 32 {
            return t;
        }
    }
    let t = new_token();
    let _ = save_token_to(path, &t);
    t
}

pub fn load_or_create_token() -> String {
    load_or_create_token_from(&token_path())
}

/// Compare two byte strings without leaking where the first difference is.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

/// Check `Authorization: Bearer <token>` in constant time.
pub fn auth_ok(header: &str, token: &str) -> bool {
    let expected = format!("Bearer {token}");
    constant_time_eq(header.as_bytes(), expected.as_bytes())
}

/// Only allow browser origins from loopback. The host must match exactly, so
/// `http://127.0.0.1.evil.com` is rejected.
pub fn origin_allowed(origin: &str) -> bool {
    let Some(rest) = origin.strip_prefix("http://") else {
        return false;
    };
    let (host, port) = match rest.split_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (rest, None),
    };
    if host != "127.0.0.1" && host != "localhost" {
        return false;
    }
    match port {
        None => true,
        Some(p) => !p.is_empty() && p.len() <= 5 && p.chars().all(|c| c.is_ascii_digit()),
    }
}

/// Bind `port`, or the next free one (up to 20 higher) when it is taken.
pub async fn serve(hub: Arc<Hub>, port: u16) {
    let state = AppState { hub: hub.clone() };
    let app = Router::new()
        .route("/mcp", post(handle_all).get(|| async { StatusCode::METHOD_NOT_ALLOWED }).delete(handle_delete))
        .route("/mcp/session/{id}", post(handle_bound).get(|| async { StatusCode::METHOD_NOT_ALLOWED }).delete(handle_delete))
        .with_state(state);
    let mut last_err = String::new();
    for p in port..=port.saturating_add(20) {
        match tokio::net::TcpListener::bind(("127.0.0.1", p)).await {
            Ok(listener) => {
                *hub.mcp_status.lock().unwrap_or_else(|e| e.into_inner()) = format!("http://127.0.0.1:{p}/mcp");
                if let Err(e) = std::fs::write(crate::settings::port_file(), p.to_string()) {
                    crate::settings::log_error(format!("could not write port file: {e}"));
                }
                hub.wake();
                let _ = axum::serve(listener, app).await;
                return;
            }
            Err(e) => last_err = e.to_string(),
        }
    }
    *hub.mcp_status.lock().unwrap_or_else(|e| e.into_inner()) = format!("FAILED to bind ports {port}-{}: {last_err}", port.saturating_add(20));
    crate::settings::log_error(format!("MCP server could not bind ports {port}-{}: {last_err}", port.saturating_add(20)));
    hub.wake();
}

async fn handle_all(State(st): State<AppState>, headers: HeaderMap, body: String) -> Response {
    handle(st, headers, body, None).await
}

/// Endpoint bound to one session: tools default to it and nothing else is reachable.
async fn handle_bound(State(st): State<AppState>, Path(id): Path<u32>, headers: HeaderMap, body: String) -> Response {
    handle(st, headers, body, Some(id)).await
}

/// A client that shuts down cleanly ends its MCP session with DELETE.
async fn handle_delete(State(st): State<AppState>, headers: HeaderMap) -> StatusCode {
    let get = |k: &str| headers.get(k).and_then(|v| v.to_str().ok()).unwrap_or("");
    if headers.contains_key("origin") && !origin_allowed(get("origin")) {
        return StatusCode::FORBIDDEN;
    }
    let token = st.hub.token.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if !auth_ok(get("authorization"), &token) {
        return StatusCode::UNAUTHORIZED;
    }
    if st.hub.client_gone(get("mcp-session-id")) { StatusCode::NO_CONTENT } else { StatusCode::NOT_FOUND }
}

fn touched_session(hub: &Arc<Hub>, bound: Option<u32>, req: &Value) -> Option<u32> {
    if let Some(b) = bound {
        return Some(b);
    }
    let args = &req["params"]["arguments"];
    if let Some(n) = args["session"].as_u64() {
        return Some(n as u32);
    }
    let code = args["session"]
        .as_str()
        .or(if req["params"]["name"] == "join_session" { args["code"].as_str() } else { None });
    code.and_then(|c| c.parse::<u32>().ok().or_else(|| hub.by_code(c).map(|s| s.id)))
}

async fn handle(st: AppState, headers: HeaderMap, body: String, bound: Option<u32>) -> Response {
    // Reject browsers (DNS-rebinding / CSRF): MCP clients send no Origin header.
    if let Some(o) = headers.get("origin") {
        let o = o.to_str().unwrap_or("");
        if !origin_allowed(o) {
            return StatusCode::FORBIDDEN.into_response();
        }
    }
    handle_inner(st, headers, body, bound).await
}

async fn handle_inner(st: AppState, headers: HeaderMap, body: String, bound: Option<u32>) -> Response {
    let auth = headers.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or("");
    let token = st.hub.token.lock().unwrap_or_else(|e| e.into_inner()).clone();
    if !auth_ok(auth, &token) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let sid_header = headers.get("mcp-session-id").and_then(|v| v.to_str().ok()).unwrap_or("").to_string();
    // A revoked Mcp-Session-Id stays refused until the client sends a fresh initialize.
    if !sid_header.is_empty() && st.hub.revoked_clients.lock().unwrap_or_else(|e| e.into_inner()).contains(&sid_header) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let Ok(req) = serde_json::from_str::<Value>(&body) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Some(id) = req.get("id").cloned() else {
        return StatusCode::ACCEPTED.into_response(); // notification
    };
    let method = req["method"].as_str().unwrap_or("");
    let mut new_sid: Option<String> = None;
    let mut agent = "AI agent".to_string();
    let mut client_paused = false;
    if method == "initialize" {
        let name = req["params"]["clientInfo"]["name"].as_str().unwrap_or("AI agent");
        let ver = req["params"]["clientInfo"]["version"].as_str().unwrap_or("");
        let label: String = if ver.is_empty() { name.to_string() } else { format!("{name} {ver}") };
        let sid = new_token();
        st.hub.client_connected(&sid, &label.chars().take(40).collect::<String>());
        new_sid = Some(sid);
    } else {
        // tools/call needs a known Mcp-Session-Id, so per-agent Pause and
        // Disconnect cannot be bypassed by leaving the header out.
        if method == "tools/call" && sid_header.is_empty() {
            return StatusCode::NOT_FOUND.into_response();
        }
        let touched = touched_session(&st.hub, bound, &req);
        match st.hub.client_request(&sid_header, touched) {
            ClientAccess::Revoked => return StatusCode::NOT_FOUND.into_response(),
            ClientAccess::Active { name, paused } => {
                agent = name;
                client_paused = paused;
            }
            ClientAccess::Unknown => {
                if method == "tools/call" {
                    return StatusCode::NOT_FOUND.into_response();
                }
            }
        }
    }
    let result = if client_paused && method == "tools/call" {
        Err(json!({ "code": -32002, "message": "This agent is paused in termshare. Ask the user to resume it." }))
    } else {
        match method {
            "initialize" => Ok(json!({
                "protocolVersion": req["params"]["protocolVersion"].as_str().unwrap_or("2025-03-26"),
                "capabilities": { "tools": {} },
                "serverInfo": { "name": "termshare", "version": env!("CARGO_PKG_VERSION") },
                "instructions": "Shared terminal: the human sees everything you run, live, and can type in the same shell. Use run_command for normal commands; send_input for interactive programs. Work in a session that is already open on the server you need: connect returns one when it is free, so do not ask for a new session unless you need two at once."
            })),
            "ping" => Ok(json!({})),
            "tools/list" => Ok(json!({ "tools": tools(bound) })),
            "tools/call" => Ok(call_tool(&st.hub, &req["params"], bound, &agent, &sid_header).await),
            _ => Err(json!({ "code": -32601, "message": "method not found" })),
        }
    };
    let body = match result {
        Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
        Err(e) => json!({ "jsonrpc": "2.0", "id": id, "error": e }),
    };
    let mut resp = ([("content-type", "application/json")], body.to_string()).into_response();
    if let Some(sid) = new_sid
        && let Ok(v) = sid.parse()
    {
        resp.headers_mut().insert("mcp-session-id", v);
    }
    resp
}

fn tools(bound: Option<u32>) -> Value {
    let sid = json!({ "type": ["integer", "string"], "description": "Session id, or the join code the user gave you" });
    let mut list = json!([
        { "name": "list_sessions", "description": "List open terminal sessions shared with the user. Check this before connect and use a session that is already on the server you need. prompt is the line at the cursor: it shows where a local shell really is when ssh or wsl was started inside it. idle: nothing is running. in_use_by_other_agent: another agent worked there in the last 2 minutes.",
          "inputSchema": { "type": "object", "properties": {} } },
        { "name": "join_session", "description": "Attach to the terminal session whose join code the user gave you (shown on its tab in termshare, e.g. K7QX2M). Returns the session id; this also shares that session with you. Use this first when the user pastes a code.",
          "inputSchema": { "type": "object", "required": ["code"], "properties": { "code": { "type": "string" } } } },
        { "name": "list_hosts", "description": "List the user's saved hosts (name, ssh arguments, group, and whether the host is open in a live session).",
          "inputSchema": { "type": "object", "properties": {} } },
        { "name": "save_host", "description": "Save an ssh host to the user's Saved hosts list. Give ssh_args, or pass session to save an open ssh session. name and group are optional; a host with the same ssh arguments is updated, not duplicated.",
          "inputSchema": { "type": "object", "properties": {
            "ssh_args": { "type": "string", "description": "ssh arguments, e.g. \"user@host -p 2222\"" },
            "session": sid, "name": { "type": "string" }, "group": { "type": "string" } } } },
        { "name": "connect", "description": "Get a session on a server. If one is already open there, idle and not in use by another agent, it is returned instead of opening another terminal. Pass host to open a saved host by name, or ssh_args to pass to ssh directly (e.g. \"user@host -p 22\"); omit both for a local shell. The user may need to approve this and type passwords themselves.",
          "inputSchema": { "type": "object", "properties": { "ssh_args": { "type": "string" }, "host": { "type": "string", "description": "Saved host name (or ssh arguments) from list_hosts" },
            "new_session": { "type": "boolean", "description": "Always open another terminal. Only for work that needs two at once. Default false" } } } },
        { "name": "run_command", "description": "Run a command in the shared shell and wait for it to finish. Returns output and exit code. Assumes a POSIX shell (bash/sh) on the remote.",
          "inputSchema": { "type": "object", "required": ["session", "command"], "properties": {
            "session": sid, "command": { "type": "string" },
            "timeout_secs": { "type": "integer", "description": "default 60" } } } },
        { "name": "send_input", "description": "Send raw keystrokes (use \\r for Enter, \\u0003 for Ctrl-C). For interactive programs, prompts, editors.",
          "inputSchema": { "type": "object", "required": ["session", "text"], "properties": { "session": sid, "text": { "type": "string" } } } },
        { "name": "read_screen", "description": "Current visible screen of the session as text.",
          "inputSchema": { "type": "object", "required": ["session"], "properties": { "session": sid } } },
        { "name": "read_output", "description": "Raw output since a byte cursor (0 = from the start of the retained log). Returns next cursor.",
          "inputSchema": { "type": "object", "required": ["session"], "properties": { "session": sid, "since": { "type": "integer" } } } },
        { "name": "wait_for", "description": "Wait until text appears in new output.",
          "inputSchema": { "type": "object", "required": ["session", "pattern"], "properties": {
            "session": sid, "pattern": { "type": "string" }, "timeout_secs": { "type": "integer" } } } },
        { "name": "close_session", "description": "Close a session.",
          "inputSchema": { "type": "object", "required": ["session"], "properties": { "session": sid } } }
    ]);
    if let Some(b) = bound {
        // Session-bound endpoint: `session` is optional (defaults to the bound one); no new connections.
        let arr = list.as_array_mut().unwrap();
        arr.retain(|t| t["name"] != "connect" && t["name"] != "join_session");
        for t in arr.iter_mut() {
            if let Some(req) = t["inputSchema"]["required"].as_array_mut() {
                req.retain(|r| r != "session");
            }
            if t["inputSchema"]["properties"]["session"].is_object() {
                t["inputSchema"]["properties"]["session"]["description"] =
                    json!(format!("Optional; this endpoint is bound to session {b}"));
            }
        }
    }
    list
}

fn text(t: impl Into<String>, is_error: bool) -> Value {
    json!({ "content": [{ "type": "text", "text": t.into() }], "isError": is_error })
}

/// Auto mode gives the AI full access: commands and input run without asking,
/// even dangerous ones. Type-only skips approval only for non-dangerous input.
/// Unrestricted also covers closing and connecting: see `Hub::approve`.
fn skips_approval(mode: SessionMode, class: &Class) -> bool {
    match mode {
        SessionMode::Auto | SessionMode::Unrestricted => true,
        SessionMode::TypeOnly => !matches!(class, Class::Dangerous(_)),
        _ => false,
    }
}

/// Find a saved host by name (case-insensitive), or by its exact ssh arguments.
fn find_saved_host<'a>(hosts: &'a [SavedHost], key: &str) -> Option<&'a SavedHost> {
    let k = key.trim();
    if k.is_empty() {
        return None;
    }
    hosts
        .iter()
        .find(|h| h.name.eq_ignore_ascii_case(k))
        .or_else(|| hosts.iter().find(|h| h.args == k))
}

/// Add a saved host, or update the existing one with the same ssh arguments.
/// Returns `(name, updated_existing)`.
fn save_host_in(
    hosts: &mut Vec<SavedHost>,
    ssh_args: &str,
    name: Option<&str>,
    group: Option<&str>,
    session_title: &str,
) -> (String, bool) {
    if let Some(h) = hosts.iter_mut().find(|h| h.args == ssh_args) {
        if let Some(n) = name.filter(|n| !n.trim().is_empty()) {
            h.name = n.trim().chars().take(60).collect();
        }
        if let Some(g) = group {
            h.group = g.trim().chars().take(40).collect();
        }
        return (h.name.clone(), true);
    }
    let n: String = match name.filter(|n| !n.trim().is_empty()) {
        Some(n) => n.trim().chars().take(60).collect(),
        None => default_host_name(session_title, ssh_args),
    };
    hosts.push(SavedHost {
        name: n.clone(),
        args: ssh_args.to_string(),
        group: group.map(|g| g.trim().chars().take(40).collect()).unwrap_or_default(),
        last_used: None,
        order: None,
    });
    (n, false)
}

async fn call_tool(hub: &Arc<Hub>, params: &Value, bound: Option<u32>, agent: &str, client: &str) -> Value {
    let name = params["name"].as_str().unwrap_or("");
    let args = &params["arguments"];
    // `session` may be a numeric id or the join code the user pasted
    let mut coded: Option<u32> = None;
    if let Some(c) = args["session"].as_str().or(if name == "join_session" { args["code"].as_str() } else { None }) {
        if let Some(s) = hub.by_code(c) {
            s.shared.store(true, Ordering::SeqCst);
            coded = Some(s.id);
        } else if let Ok(n) = c.trim().parse::<u32>() {
            coded = Some(n);
        } else if bound.is_none() {
            return text("unknown join code; ask the user to copy it from the session tab in termshare", true);
        }
    }
    let sid = bound.or(coded).or(args["session"].as_u64().map(|v| v as u32));
    if bound.is_some_and(|b| args["session"].as_u64().is_some_and(|s| s as u32 != b)) {
        return text("this endpoint is bound to a different session", true);
    }
    if hub.paused.load(Ordering::SeqCst) {
        return text("The user has paused AI access in termshare. Wait for them to resume it.", true);
    }
    let session = sid.and_then(|i| hub.get_shared(i));
    let denied = || text("Denied by user (or timed out).", true);

    match name {
        "list_sessions" => {
            let list: Vec<Value> = hub
                .sessions()
                .iter()
                .filter(|s| s.shared.load(Ordering::SeqCst) && bound.is_none_or(|b| b == s.id))
                .map(|s| {
                    json!({
                        "id": s.id, "name": s.name(), "alive": s.alive.load(Ordering::SeqCst),
                        "read_only": s.read_only.load(Ordering::SeqCst), "ssh_args": s.ssh_args,
                        "idle": s.is_idle(), "in_use_by_other_agent": !s.free_for(client), "prompt": s.cursor_line()
                    })
                })
                .collect();
            text(serde_json::to_string_pretty(&list).unwrap(), false)
        }
        "list_hosts" => {
            let hosts = hub.settings.lock().unwrap_or_else(|e| e.into_inner()).hosts.clone();
            let sessions = hub.sessions();
            let list: Vec<Value> = hosts
                .iter()
                .map(|h| {
                    let open = sessions
                        .iter()
                        .any(|s| s.alive.load(Ordering::SeqCst) && s.ssh_args.as_deref() == Some(h.args.as_str()));
                    json!({ "name": h.name, "ssh_args": h.args, "group": h.group, "open": open })
                })
                .collect();
            text(serde_json::to_string_pretty(&list).unwrap(), false)
        }
        "save_host" => {
            let raw_args = args["ssh_args"].as_str().map(str::trim).unwrap_or("");
            let (ssh_args, title) = if !raw_args.is_empty() {
                (raw_args.to_string(), String::new())
            } else if let Some(s) = &session {
                match &s.ssh_args {
                    Some(a) => (a.clone(), s.name()),
                    None => {
                        return text(
                            "That session is a local shell, not an ssh session. Give ssh_args to save an ssh host.",
                            true,
                        );
                    }
                }
            } else if sid.is_some() {
                return text("unknown session, or it is not shared with AI", true);
            } else {
                return text(
                    "Give ssh_args (for example \"user@host -p 22\"), or pass session to save an open ssh session.",
                    true,
                );
            };
            let name = args["name"].as_str();
            let group = args["group"].as_str();
            let mut saved_name = String::new();
            let mut updated = false;
            hub.update_settings(|st| {
                let (n, u) = save_host_in(&mut st.hosts, &ssh_args, name, group, &title);
                saved_name = n;
                updated = u;
            });
            hub.log(
                Source::Ai,
                agent,
                sid.unwrap_or(0),
                format!("{} saved host \"{saved_name}\" (ssh {ssh_args})", if updated { "updated" } else { "added" }),
            );
            hub.wake();
            text(
                format!(
                    "{} host \"{}\" (ssh {}). Open it with connect(host = \"{}\").",
                    if updated { "Updated" } else { "Saved" },
                    saved_name,
                    ssh_args,
                    saved_name
                ),
                false,
            )
        }
        "join_session" => {
            if bound.is_some() {
                return text("join_session is not available on a session-bound endpoint", true);
            }
            match session {
                Some(s) => {
                    hub.log(Source::Ai, agent, s.id, format!("joined session via code ({})", s.name()));
                    text(format!("Joined session {} ({}). Use session={} with run_command, read_screen, send_input, etc.", s.id, s.name(), s.id), false)
                }
                None => text("unknown join code; ask the user to copy it from the session tab in termshare", true),
            }
        }
        "connect" => {
            if bound.is_some() {
                return text("connect is not available on a session-bound endpoint", true);
            }
            let host_key = args["host"].as_str().map(str::trim).filter(|s| !s.is_empty());
            let ssh_owned: Option<String> = if let Some(key) = host_key {
                let hosts = hub.settings.lock().unwrap_or_else(|e| e.into_inner()).hosts.clone();
                match find_saved_host(&hosts, key) {
                    Some(h) => Some(h.args.clone()),
                    None => {
                        return text(
                            format!("Unknown saved host \"{key}\". Call list_hosts to see saved hosts, or pass ssh_args."),
                            true,
                        );
                    }
                }
            } else {
                args["ssh_args"].as_str().map(str::trim).filter(|s| !s.is_empty()).map(str::to_string)
            };
            let ssh = ssh_owned.as_deref();
            if !args["new_session"].as_bool().unwrap_or(false)
                && let Some(s) = hub.claim_open(ssh, client)
            {
                hub.log(Source::Ai, agent, s.id, format!("reused open session {}", s.name()));
                return text(
                    format!(
                        "Using session {} ({}), which was already open. Its prompt is: {}\nThe directory and variables of earlier work are still set, so check where you are (hostname, pwd) before you change anything. If it waits for a password, ask the user to type it in the app.",
                        s.id,
                        s.name(),
                        s.cursor_line()
                    ),
                    false,
                );
            }
            let what = match ssh {
                Some(a) => format!("ssh {a}"),
                None => "open a local shell".to_string(),
            };
            // Read before asking: only a connection that needed no approval inherits the mode.
            let unrestricted = hub.is_unrestricted(None);
            if !hub.approve(None, agent, what, Class::Normal).await {
                return denied();
            }
            match hub.spawn(ssh, true) {
                Ok(s) => {
                    s.hold(client);
                    if unrestricted {
                        s.set_mode(SessionMode::Unrestricted);
                    }
                    if let Some(a) = ssh {
                        let now = chrono::Local::now().to_rfc3339();
                        hub.update_settings(|st| {
                            st.recent_hosts.retain(|x| x != a);
                            st.recent_hosts.insert(0, a.to_string());
                            st.recent_hosts.truncate(6);
                            for h in st.hosts.iter_mut() {
                                if h.args == a {
                                    h.last_used = Some(now.clone());
                                }
                            }
                        });
                    }
                    hub.log(Source::Ai, agent, s.id, format!("opened {}", s.name()));
                    text(format!("Opened session {} ({}). If ssh asks for a password, ask the user to type it in the app.", s.id, s.name()), false)
                }
                Err(e) => text(format!("spawn failed: {e}"), true),
            }
        }
        _ => {
            let Some(s) = session else {
                return text("unknown session, or it is not shared with AI (the user can enable 'Share with AI' on its tab)", true);
            };
            // Another agent worked here in between: say so once before typing.
            if matches!(name, "run_command" | "send_input") && s.take_displaced(client) {
                return text(
                    "Not sent: another agent has used this session since your last command, so its directory or state may have changed. Read the screen and send this again to continue here, or call connect for another session.",
                    true,
                );
            }
            match name {
                "run_command" => {
                    let cmd = args["command"].as_str().unwrap_or("").to_string();
                    let secs = args["timeout_secs"].as_u64().unwrap_or(60).min(3600);
                    let class = safety::classify(&cmd);
                    if s.read_only.load(Ordering::SeqCst) && class != Class::ReadOnly {
                        return text("This session is read-only for AI: only read-only commands (ls, cat, df, ...) are allowed.", true);
                    }
                    let what = cmd.clone();
                    if !skips_approval(s.mode(), &class) && !hub.approve(Some(s.id), agent, what, class).await {
                        return denied();
                    }
                    let Ok(_running) = s.run_lock.try_lock() else {
                        return text("Not sent: another agent command is still running in this session. Wait for it, or call connect for another session.", true);
                    };
                    s.hold(client);
                    let r = hub.run_command(&s, agent, &cmd, Duration::from_secs(secs)).await;
                    s.hold(client);
                    if r.stopped {
                        text(format!("{}\n[stopped by user (Ctrl-C)]", r.output), true)
                    } else if r.done {
                        text(format!("{}\n[exit code: {}]", r.output, r.code.map(|c| c.to_string()).unwrap_or("?".into())), false)
                    } else {
                        text(format!("{}\n[timed out or session ended; command may still be running — use read_screen / send_input]", r.output), true)
                    }
                }
                "send_input" => {
                    let t = args["text"].as_str().unwrap_or("").to_string();
                    if s.read_only.load(Ordering::SeqCst) {
                        return text("This session is read-only for AI: typing is disabled.", true);
                    }
                    // raw keystrokes can't be vetted: never auto-allowed as "read-only"
                    let class = match safety::classify(&t.replace(['\r', '\n'], " ")) {
                        Class::Dangerous(w) => Class::Dangerous(w),
                        _ => Class::Normal,
                    };
                    let what = t.escape_debug().to_string();
                    if !skips_approval(s.mode(), &class) && !hub.approve(Some(s.id), agent, what, class).await {
                        return denied();
                    }
                    s.hold(client);
                    hub.send_input(&s, agent, &t).await;
                    text("sent", false)
                }
                "read_screen" => text(s.screen_text(), false),
                "read_output" => {
                    let since = args["since"].as_u64().unwrap_or(0);
                    // Cap one reply so a large buffer is not cloned in full.
                    let (bytes, next) = s.raw.lock().unwrap_or_else(|e| e.into_inner()).since_capped(since, 64 * 1024);
                    text(format!("{}\n[next cursor: {next}]", clean(&bytes)), false)
                }
                "wait_for" => {
                    let pat = args["pattern"].as_str().unwrap_or("");
                    let secs = args["timeout_secs"].as_u64().unwrap_or(30).min(3600);
                    let (found, out) = hub.wait_for(&s, pat, Duration::from_secs(secs)).await;
                    text(format!("{out}\n[{}]", if found { "pattern found" } else { "timed out" }), !found)
                }
                "close_session" => {
                    // Closing is destructive: ask the user even when approvals are off, except in Unrestricted.
                    let what = format!("close session {} ({})", s.id, s.name());
                    let class = Class::Dangerous("closes the terminal session".to_string());
                    if !hub.approve(Some(s.id), agent, what, class).await {
                        return denied();
                    }
                    hub.log(Source::Ai, agent, s.id, "closed session");
                    hub.remove(s.id);
                    text("closed", false)
                }
                _ => text(format!("unknown tool {name}"), true),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_mode_runs_commands_and_input_without_asking() {
        let read = Class::ReadOnly;
        let normal = Class::Normal;
        let danger = Class::Dangerous("test".into());
        assert!(skips_approval(SessionMode::Auto, &read));
        assert!(skips_approval(SessionMode::Auto, &normal));
        assert!(skips_approval(SessionMode::Auto, &danger));
        assert!(skips_approval(SessionMode::Unrestricted, &danger));
        assert!(skips_approval(SessionMode::TypeOnly, &normal));
        assert!(!skips_approval(SessionMode::TypeOnly, &danger));
        assert!(!skips_approval(SessionMode::ReadOnly, &read));
        assert!(!skips_approval(SessionMode::Private, &normal));
    }

    fn host(name: &str, args: &str, group: &str) -> SavedHost {
        SavedHost { name: name.into(), args: args.into(), group: group.into(), last_used: None, order: None }
    }

    #[test]
    fn saved_host_lookup_matches_name_or_arguments() {
        let hosts = vec![host("prod wg", "-i key ubuntu@prod", "work"), host("box", "me@box", "")];
        assert_eq!(find_saved_host(&hosts, "PROD WG").map(|h| h.args.as_str()), Some("-i key ubuntu@prod"));
        assert_eq!(find_saved_host(&hosts, " me@box ").map(|h| h.name.as_str()), Some("box"));
        assert!(find_saved_host(&hosts, "missing").is_none());
        assert!(find_saved_host(&hosts, "  ").is_none());
    }

    #[test]
    fn save_host_adds_then_updates_without_duplicates() {
        let mut hosts = vec![];
        let (name, updated) = save_host_in(&mut hosts, "-i key ubuntu@prod", None, Some("work"), "-i key ubuntu@prod");
        assert_eq!(name, "ubuntu@prod");
        assert!(!updated);
        assert_eq!(hosts.len(), 1);
        assert_eq!(hosts[0].group, "work");
        // Same ssh arguments: update the name and group instead of adding a second host.
        let (name, updated) = save_host_in(&mut hosts, "-i key ubuntu@prod", Some("Prod WG"), Some(""), "ignored");
        assert_eq!(name, "Prod WG");
        assert!(updated);
        assert_eq!(hosts.len(), 1);
        assert_eq!(hosts[0].name, "Prod WG");
        assert_eq!(hosts[0].group, "");
        // A new host keeps its custom name and gets the requested group.
        let (name, updated) = save_host_in(&mut hosts, "me@box", Some("Box"), None, "");
        assert_eq!(name, "Box");
        assert!(!updated);
        assert_eq!(hosts.len(), 2);
        assert_eq!(hosts[1].args, "me@box");
    }

    #[test]
    fn tools_include_saved_host_tools_and_bound_endpoints_skip_connect() {
        let all = tools(None);
        let names: Vec<&str> = all.as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        for want in ["list_hosts", "save_host", "connect", "list_sessions"] {
            assert!(names.contains(&want), "missing tool {want}");
        }
        let connect = all.as_array().unwrap().iter().find(|t| t["name"] == "connect").unwrap();
        assert!(connect["inputSchema"]["properties"]["host"].is_object());
        assert!(connect["inputSchema"]["properties"]["new_session"].is_object());
        let bound = tools(Some(1));
        let names: Vec<&str> = bound.as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
        assert!(!names.contains(&"connect") && !names.contains(&"join_session"));
        assert!(names.contains(&"list_hosts") && names.contains(&"save_host"));
    }

    /// Starts real local shells: connect must hand back an open one when it can.
    #[tokio::test(flavor = "multi_thread")]
    async fn connect_reuses_an_open_session() {
        let hub = Hub::new(
            crate::settings::Settings { require_approval: false, ..Default::default() },
            "tok".into(),
        );
        let connect = |client: &'static str, new: bool| {
            let hub = hub.clone();
            async move {
                let p = json!({ "name": "connect", "arguments": { "new_session": new } });
                let r = call_tool(&hub, &p, None, "agent", client).await;
                assert_eq!(r["isError"], false, "{r}");
                hub.sessions().len()
            }
        };
        assert_eq!(connect("a", false).await, 1);
        assert_eq!(connect("a", false).await, 1, "the same agent gets its session back");
        assert_eq!(connect("b", false).await, 2, "another agent does not walk into it");
        assert_eq!(connect("a", true).await, 3, "new_session always opens one");
        let first = hub.sessions()[0].clone();
        first.shared.store(false, Ordering::SeqCst);
        hub.sessions()[2].write(b"half a command");
        assert_eq!(connect("a", false).await, 4, "private and half-typed sessions are left alone");
        // An Unrestricted session does not raise the mode of a session that is
        // reused, only of one that is newly opened.
        hub.sessions()[2].set_mode(SessionMode::Unrestricted);
        let auto = hub.sessions()[3].clone();
        assert_eq!(connect("a", false).await, 4);
        assert!(auto.held_by("a") && auto.mode() == SessionMode::Auto, "a reused session keeps its mode");
        assert_eq!(connect("a", true).await, 5);
        assert_eq!(hub.sessions()[4].mode(), SessionMode::Unrestricted);
        for s in hub.sessions() {
            s.closed.store(true, Ordering::SeqCst);
            s.kill();
        }
    }

    #[test]
    fn token_generation_and_file_roundtrip() {
        let p = std::env::temp_dir().join(format!("termshare-token-test-{}.txt", std::process::id()));
        let _ = std::fs::remove_file(&p);
        let t1 = new_token();
        assert_eq!(t1.len(), 64);
        assert!(t1.chars().all(|c| c.is_ascii_hexdigit()));
        save_token_to(&p, &t1).unwrap();
        assert_eq!(load_or_create_token_from(&p), t1);
        let t2 = new_token();
        assert_ne!(t1, t2);
        save_token_to(&p, &t2).unwrap();
        assert_eq!(load_or_create_token_from(&p), t2);
        std::fs::write(&p, "short").unwrap();
        assert_eq!(load_or_create_token_from(&p).len(), 64);
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn token_auth_requires_exact_bearer_and_origin_check_is_strict() {
        assert!(auth_ok("Bearer abc", "abc"));
        assert!(!auth_ok("Bearer abd", "abc"));
        assert!(!auth_ok("Bearer abc ", "abc"));
        assert!(!auth_ok("abc", "abc"));
        assert!(constant_time_eq(b"same", b"same"));
        assert!(!constant_time_eq(b"same", b"same "));

        for ok in ["http://127.0.0.1", "http://127.0.0.1:47821", "http://localhost", "http://localhost:3000"] {
            assert!(origin_allowed(ok), "{ok}");
        }
        for bad in [
            "http://127.0.0.1.evil.com",
            "http://localhost.evil.com",
            "https://127.0.0.1",
            "http://evil.com",
            "http://127.0.0.1/evil",
            "http://127.0.0.1:",
            "http://127.0.0.1:abc",
            "null",
            "",
        ] {
            assert!(!origin_allowed(bad), "{bad}");
        }
    }
}
