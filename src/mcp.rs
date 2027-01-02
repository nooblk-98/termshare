//! Minimal MCP server (streamable HTTP, JSON responses) on 127.0.0.1.
//! Protected by a bearer token and an Origin check.

use crate::hub::{Ask, ClientAccess, Decided, Hub, Opening, Request, Ruling, Session, Source, clean};
use crate::library::Target;
use crate::profiles::{self, Verdict};
use crate::settings::default_host_name;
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
    /// This is the listener the tunnel points at: another token, and always ask.
    remote: bool,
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

/// Run the agent server on a thread of its own.
pub fn start(hub: &Arc<Hub>, port: u16) {
    let hub = hub.clone();
    std::thread::spawn(move || {
        tokio::runtime::Builder::new_multi_thread().enable_all().build().unwrap().block_on(serve(hub, port));
    });
}

/// Serve agents on `port` only. Agents know one address: on another port they would fail
/// without a word, so the window asks the user instead.
async fn serve(hub: Arc<Hub>, port: u16) {
    let state = AppState { hub: hub.clone(), remote: false };
    let app = Router::new()
        .route("/mcp", post(handle_all).get(|| async { StatusCode::METHOD_NOT_ALLOWED }).delete(handle_delete))
        .route("/mcp/session/{id}", post(handle_bound).get(|| async { StatusCode::METHOD_NOT_ALLOWED }).delete(handle_delete))
        .with_state(state);
    match tokio::net::TcpListener::bind(("127.0.0.1", port)).await {
        Ok(listener) => {
            *hub.mcp_status.lock().unwrap_or_else(|e| e.into_inner()) = format!("http://127.0.0.1:{port}/mcp");
            if let Err(e) = std::fs::write(crate::settings::port_file(), port.to_string()) {
                crate::settings::log_error(format!("could not write port file: {e}"));
            }
            hub.wake();
            let _ = axum::serve(listener, app).await;
        }
        Err(e) => {
            let failed = format!("FAILED to open 127.0.0.1:{port}: {e}");
            crate::settings::log_error(&failed);
            *hub.mcp_status.lock().unwrap_or_else(|e| e.into_inner()) = failed;
            hub.wake();
        }
    }
}

/// The listener the tunnel points at. It stops taking connections when dropped.
pub struct RemoteServer {
    _stop: tokio::sync::oneshot::Sender<()>,
}

/// Serve agents that come through the tunnel, on a port of their own. It has no
/// session-bound endpoint, and it answers nobody while `hub.remote_token` is `None`.
pub fn start_remote(hub: &Arc<Hub>, port: u16) -> Result<RemoteServer, String> {
    // Kept for the life of the app: a call that waits for an answer finishes on it.
    static RUNTIME: std::sync::OnceLock<tokio::runtime::Runtime> = std::sync::OnceLock::new();
    let runtime = RUNTIME.get_or_init(|| tokio::runtime::Builder::new_multi_thread().worker_threads(2).enable_all().build().unwrap());
    let failed = |e: std::io::Error| format!("Could not open the remote port 127.0.0.1:{port}: {e}");
    let listener = std::net::TcpListener::bind(("127.0.0.1", port)).map_err(failed)?;
    listener.set_nonblocking(true).map_err(failed)?;
    let app = Router::new()
        .route("/mcp", post(handle_all).get(|| async { StatusCode::METHOD_NOT_ALLOWED }).delete(handle_delete))
        .with_state(AppState { hub: hub.clone(), remote: true });
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let _inside = runtime.enter();
    let listener = tokio::net::TcpListener::from_std(listener).map_err(failed)?;
    runtime.spawn(async move {
        let _ = axum::serve(listener, app).with_graceful_shutdown(async { let _ = stopped.await; }).await;
    });
    Ok(RemoteServer { _stop: stop })
}

/// Browsers are turned away on both listeners. The local one also refuses what came
/// through Cloudflare, so a tunnel pointed at the wrong port gets nothing.
fn came_the_right_way(st: &AppState, headers: &HeaderMap) -> bool {
    match headers.get("origin") {
        Some(o) if st.remote || !origin_allowed(o.to_str().unwrap_or("")) => false,
        _ => st.remote || !(headers.contains_key("cf-connecting-ip") || headers.contains_key("cf-ray")),
    }
}

fn has_token(st: &AppState, headers: &HeaderMap) -> bool {
    let auth = headers.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or("");
    if st.remote {
        st.hub.remote_token.lock().unwrap_or_else(|e| e.into_inner()).as_deref().is_some_and(|t| auth_ok(auth, t))
    } else {
        auth_ok(auth, &st.hub.token.lock().unwrap_or_else(|e| e.into_inner()))
    }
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
    if !came_the_right_way(&st, &headers) {
        return StatusCode::FORBIDDEN;
    }
    if !has_token(&st, &headers) {
        return StatusCode::UNAUTHORIZED;
    }
    // Neither side may end the other's agents.
    if st.hub.client_snapshot().iter().any(|(sid, c)| sid == get("mcp-session-id") && c.remote != st.remote) {
        return StatusCode::NOT_FOUND;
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
    if !came_the_right_way(&st, &headers) {
        return StatusCode::FORBIDDEN.into_response();
    }
    handle_inner(st, headers, body, bound).await
}

async fn handle_inner(st: AppState, headers: HeaderMap, body: String, bound: Option<u32>) -> Response {
    if !has_token(&st, &headers) {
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
        let mut label: String = label.chars().take(40).collect();
        if st.remote {
            // Shown on approval cards and in the activity log.
            label.push_str(" (remote)");
        }
        st.hub.client_connected(&sid, &label, st.remote);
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
            ClientAccess::Active { remote, .. } if remote != st.remote => return StatusCode::NOT_FOUND.into_response(),
            ClientAccess::Active { name, paused, .. } => {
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
    // An approval can take minutes, and Cloudflare gives up on a silent request.
    if st.remote && method == "tools/call" && !client_paused {
        let (hub, params) = (st.hub.clone(), req["params"].clone());
        return patient(tokio::spawn(async move {
            let result = call_tool(&hub, &params, bound, &agent, &sid_header, true).await;
            json!({ "jsonrpc": "2.0", "id": id, "result": result }).to_string()
        }));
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
            "tools/call" => Ok(call_tool(&st.hub, &req["params"], bound, &agent, &sid_header, false).await),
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

/// Send a space now and then until the answer is there. JSON allows them in front.
fn patient(mut job: tokio::task::JoinHandle<String>) -> Response {
    const EVERY: Duration = Duration::from_secs(15);
    let (send, receive) = tokio::sync::mpsc::channel::<String>(1);
    tokio::spawn(async move {
        loop {
            // The call itself goes on when the agent has gone, so its card is cleared.
            if send.send(" ".into()).await.is_err() {
                return;
            }
            tokio::select! {
                answer = &mut job => {
                    let _ = send.send(answer.unwrap_or_default()).await;
                    return;
                }
                _ = tokio::time::sleep(EVERY) => {}
            }
        }
    });
    let stream = futures_util::stream::unfold(receive, |mut receive| async move {
        receive.recv().await.map(|piece| (Ok::<_, std::convert::Infallible>(piece), receive))
    });
    ([("content-type", "application/json")], axum::body::Body::from_stream(stream)).into_response()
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

/// Tell an agent its request was refused, and why, so it does not retry blindly.
fn refused(r: &Ruling) -> Value {
    let why = r.rule.as_ref().map(|p| format!(" (rule: {p})")).unwrap_or_default();
    text(
        format!("Not allowed by the user's \"{}\" profile{why}. It was not sent to the server. Do not try to get around this; ask the user if you need it.", r.profile),
        true,
    )
}

/// Put a request through the session's profile and, when it says so, past the user.
/// Gives back the text to go ahead with and whether the user just allowed it, or the
/// answer for the agent.
async fn gate(hub: &Arc<Hub>, s: &Arc<Session>, agent: &str, remote: bool, request: Request<'_>, what: String, class: Class) -> Result<(String, bool), Value> {
    let ruling = hub.rule_on(s, agent, &request);
    let closing = matches!(request, Request::Close);
    // The activity log names the profile and rule behind the line that follows.
    let decide = |what: &str, allowed: bool, by_user: bool| {
        let event = match request {
            Request::Run(_) => format!("$ {what}"),
            Request::Type(_) => format!("input: {what}"),
            Request::Close => "closed session".to_string(),
        };
        s.decide(event, Decided { allowed, by_user, profile: ruling.profile.clone(), rule: ruling.rule.clone(), agent: agent.to_string() });
    };
    match ruling.verdict {
        Verdict::Deny => {
            decide(&what, false, false);
            let id = hub.log(Source::Ai, agent, s.id, format!("$ {what}"));
            hub.set_status(id, match &ruling.rule {
                Some(p) => format!("not allowed: {p}"),
                None => "not allowed".to_string(),
            });
            hub.notify.stopped(hub, s, agent, &what, ruling.rule.as_deref());
            Err(refused(&ruling))
        }
        // What a profile allows outright still asks a remote agent's user.
        Verdict::Allow if !hub.strict(remote) => {
            decide(&what, true, false);
            Ok((what, false))
        }
        // Hand-off: the text is only typed. The user decides by pressing Enter.
        Verdict::Prompt if !hub.strict(remote) && !closing && !matches!(class, Class::Dangerous(_)) && hub.profile(&ruling.profile).hand_off => {
            decide(&what, true, false);
            Ok((what, false))
        }
        Verdict::Allow | Verdict::Prompt => {
            s.asked.store(false, Ordering::SeqCst);
            let ask = Ask { session: Some(s.id), what, class, editable: matches!(request, Request::Run(_)), ruling: Some(ruling.clone()), remote };
            let what = hub.approve(agent, ask).await.ok_or_else(|| text("Denied by user (or timed out).", true))?;
            let by_user = s.asked.swap(false, Ordering::SeqCst);
            decide(&what, true, by_user);
            Ok((what, by_user))
        }
    }
}

async fn call_tool(hub: &Arc<Hub>, params: &Value, bound: Option<u32>, agent: &str, client: &str, remote: bool) -> Value {
    let name = params["name"].as_str().unwrap_or("");
    let args = &params["arguments"];
    // `session` may be a numeric id or the join code the user pasted
    let mut coded: Option<u32> = None;
    if let Some(c) = args["session"].as_str().or(if name == "join_session" { args["code"].as_str() } else { None }) {
        if let Some(s) = hub.by_code(c) {
            hub.end_expired_access();
            if !s.shared.load(Ordering::SeqCst) {
                return text("That session is private. Ask the user to choose what agents may do there first: Share with agent, in termshare.", true);
            }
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
    // Passwords, codes and "is this the right server?" are for the user alone.
    if matches!(name, "run_command" | "send_input" | "read_screen" | "read_output" | "wait_for") && session.as_ref().is_some_and(|s| s.signing_in()) {
        return text("termshare is not signed in to this server yet, so you cannot read or type here. Only the user can answer what ssh asks. Wait, then try again.", true);
    }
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
                        "idle": s.is_idle(), "in_use_by_other_agent": !s.free_for(client),
                        "signing_in": s.signing_in(), "prompt": if s.signing_in() { String::new() } else { s.cursor_line() }
                    })
                })
                .collect();
            text(serde_json::to_string_pretty(&list).unwrap(), false)
        }
        "list_hosts" => {
            let st = hub.settings.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let lib = &st.library;
            let sessions = hub.sessions();
            let list: Vec<Value> = lib
                .hosts
                .iter()
                .map(|h| {
                    let args = lib.ssh_args(h, lib.default_credential(h).map(|c| c.id));
                    let open = sessions
                        .iter()
                        .any(|s| s.alive.load(Ordering::SeqCst) && (s.host() == Some(h.id) || s.ssh_args.as_deref() == Some(args.as_str())));
                    let profile = hub.host_profile_name(Some(h.id), &st.agent_session_profile);
                    json!({ "name": h.name, "ssh_args": args, "group": lib.path(h.folder), "profile": profile, "open": open })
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
            let title = default_host_name(&title, &ssh_args);
            // Folders hand permissions down, and ssh options can start programs on this
            // PC. An agent may not change either on its own.
            let (before, after) = {
                let mut lib = hub.settings.lock().unwrap_or_else(|e| e.into_inner()).library.clone();
                // The login counts too: a folder would hand its saved password to the new server.
                fn rights(lib: &crate::library::Library, h: &crate::library::Host) -> (String, Option<crate::library::Id>) {
                    (lib.host_profile(h).0, lib.default_credential(h).map(|c| c.id))
                }
                let before = lib.find(&ssh_args).map(|h| rights(&lib, h));
                let (id, _) = lib.save_ssh_args(&ssh_args, name, group);
                (before, lib.host(id).map(|h| rights(&lib, h)))
            };
            let unset = (profiles::PRIVATE.to_string(), None);
            let moved = after.as_ref().is_some_and(|a| a != before.as_ref().unwrap_or(&unset));
            if hub.strict(remote) || moved || (before.is_none() && !Target::parse(&ssh_args).extra.is_empty()) {
                let what = format!("save host {} (ssh {ssh_args}) in folder \"{}\"", name.unwrap_or(&title), group.unwrap_or(""));
                let ask = Ask { session: None, what, class: Class::Normal, ruling: None, editable: false, remote };
                if hub.approve(agent, ask).await.is_none() {
                    return denied();
                }
            }
            let mut saved_name = String::new();
            let mut updated = false;
            hub.update_settings(|st| {
                let fresh = name.is_none() && st.library.find(&ssh_args).is_none();
                let (id, u) = st.library.save_ssh_args(&ssh_args, if fresh { Some(&title) } else { name }, group);
                saved_name = st.library.host(id).map(|h| h.name.clone()).unwrap_or_default();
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
                    hub.notify.joined(hub, &s, client, agent);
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
            let st = hub.settings.lock().unwrap_or_else(|e| e.into_inner()).clone();
            let raw = args["ssh_args"].as_str().map(str::trim).filter(|s| !s.is_empty());
            // Plain arguments that lead to a saved host fall under that host's profile too.
            let host = host_key.or(raw).and_then(|k| st.library.find(k));
            if let (Some(key), None) = (host_key, host) {
                return text(
                    format!("Unknown saved host \"{key}\". Call list_hosts to see saved hosts, or pass ssh_args."),
                    true,
                );
            }
            let ssh_owned: Option<String> = match host {
                Some(h) if host_key.is_some() => Some(st.library.ssh_args(h, st.library.default_credential(h).map(|c| c.id))),
                _ => raw.map(str::to_string),
            };
            let ssh = ssh_owned.as_deref();
            let mut profile = hub.profile(&hub.host_profile_name(host.map(|h| h.id), &st.agent_session_profile));
            let own_profile = host.is_some_and(|h| st.library.host_profile(h).1 != crate::library::Origin::App);
            if profile.name == profiles::PRIVATE {
                return text("The user keeps this private from agents. Ask them to choose what agents may do there in termshare.", true);
            }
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
            if !hub.strict(remote) && !own_profile && hub.is_unrestricted(None) {
                profile = hub.profile(profiles::UNRESTRICTED);
            }
            // Options such as ProxyCommand start programs on this PC, so they always ask.
            let risky = host_key.is_none() && ssh.is_some_and(|a| !Target::parse(a).extra.is_empty());
            let ruling = Ruling { verdict: profile.actions.open_connection, profile: profile.name.clone(), rule: None };
            match ruling.verdict {
                Verdict::Deny => return refused(&ruling),
                Verdict::Allow if !hub.strict(remote) && (!risky || profile.name == profiles::UNRESTRICTED) => {}
                _ => {
                    let ask = Ask { session: None, what, class: Class::Normal, ruling: Some(ruling), editable: false, remote };
                    if hub.approve(agent, ask).await.is_none() {
                        return denied();
                    }
                }
            }
            let opened = match host {
                Some(h) if host_key.is_some() => hub.open_host(h.id, None, Some(profile.name.clone())),
                _ => hub.open(Opening {
                    ssh_args: ssh_owned.clone(),
                    title: None,
                    host: host.map(|h| h.id),
                    credential: None,
                    profile: profile.name.clone(),
                    local: None,
                }),
            };
            match opened {
                Ok(s) => {
                    s.hold(client);
                    if let Some(a) = ssh {
                        hub.update_settings(|st| {
                            st.recent_hosts.retain(|x| x != a);
                            st.recent_hosts.insert(0, a.to_string());
                            st.recent_hosts.truncate(6);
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
                    let (cmd, allowed) = match gate(hub, &s, agent, remote, Request::Run(&cmd), cmd.clone(), class).await {
                        Ok(c) => c,
                        Err(answer) => return answer,
                    };
                    let Ok(_running) = s.run_lock.try_lock() else {
                        return text("Not sent: another agent command is still running in this session. Wait for it, or call connect for another session.", true);
                    };
                    s.hold(client);
                    let r = hub.run_command(&s, agent, &cmd, Duration::from_secs(secs), allowed).await;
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
                    // raw keystrokes can't be vetted: never auto-allowed as "read-only"
                    let class = match safety::classify(&t.replace(['\r', '\n'], " ")) {
                        Class::Dangerous(w) => Class::Dangerous(w),
                        _ => Class::Normal,
                    };
                    let what = t.escape_debug().to_string();
                    let allowed = match gate(hub, &s, agent, remote, Request::Type(&t), what, class).await {
                        Ok((_, allowed)) => allowed,
                        Err(answer) => return answer,
                    };
                    s.hold(client);
                    hub.note_typed(&s, &t);
                    hub.send_input(&s, agent, &t, allowed).await;
                    text("sent", false)
                }
                "read_screen" => text(s.agent_screen_text(), false),
                "read_output" => {
                    let hidden = s.hidden_before.lock().unwrap_or_else(|e| e.into_inner()).unwrap_or(0);
                    let since = args["since"].as_u64().unwrap_or(0).max(hidden);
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
                    let what = format!("close session {} ({})", s.id, s.name());
                    let class = Class::Dangerous("closes the terminal session".to_string());
                    if let Err(answer) = gate(hub, &s, agent, remote, Request::Close, what, class).await {
                        return answer;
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

    fn hub_with(f: impl FnOnce(&mut crate::settings::Settings)) -> Arc<Hub> {
        let mut st = crate::settings::Settings { default_profile: "Private".into(), ..Default::default() };
        f(&mut st);
        Hub::new(st, "tok".into())
    }

    /// Answer the next approval as soon as it shows up, and give back what it said.
    async fn answer(hub: &Arc<Hub>, d: crate::hub::Decision) -> (String, Option<String>) {
        for _ in 0..400 {
            let next = hub.pending.lock().unwrap().first().map(|p| (p.id, p.what.clone(), p.ruling.clone().and_then(|r| r.rule)));
            if let Some((id, what, rule)) = next {
                hub.resolve(id, d);
                return (what, rule);
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        panic!("nothing asked for approval");
    }

    fn close_all(hub: &Arc<Hub>) {
        for s in hub.sessions() {
            s.closed.store(true, Ordering::SeqCst);
            s.kill();
        }
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn profile_rules_decide_before_anything_reaches_the_shell() {
        let hub = hub_with(|_| {});
        let s = hub.spawn(None, false).unwrap();
        hub.set_profile(&s, "Production");
        let run = |cmd: &str| {
            let (hub, s, cmd) = (hub.clone(), s.clone(), cmd.to_string());
            async move { gate(&hub, &s, "claude-code 1.0", false, Request::Run(&cmd), cmd.clone(), safety::classify(&cmd)).await.map(|(c, _)| c) }
        };
        assert_eq!(run("df -h").await.unwrap(), "df -h", "allowed without asking");
        let no = run("cat /srv/app.env").await.unwrap_err();
        assert!(no["isError"] == true && no.to_string().contains("cat *.env"), "{no}");
        assert!(hub.pending.lock().unwrap().is_empty());

        // Asks, and the user may change the command.
        let (got, (what, rule)) = tokio::join!(run("sudo systemctl restart api"), answer(&hub, crate::hub::Decision::Edited("sudo systemctl reload api".into())));
        assert_eq!((got.unwrap().as_str(), what.as_str(), rule.as_deref()), ("sudo systemctl reload api", "sudo systemctl restart api", Some("sudo *")));
        let (got, _) = tokio::join!(run("sudo id"), answer(&hub, crate::hub::Decision::Deny));
        assert!(got.is_err());

        // "Allow for this session" covers that command only, until the profile changes.
        let (got, _) = tokio::join!(run("sudo id"), answer(&hub, crate::hub::Decision::Session));
        assert!(got.is_ok() && run("sudo id").await.is_ok());
        let (other, _) = tokio::join!(run("sudo id -u"), answer(&hub, crate::hub::Decision::Deny));
        assert!(other.is_err());
        close_all(&hub);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn an_allow_is_enough_where_the_user_would_press_enter() {
        let hub = hub_with(|_| {});
        let s = hub.spawn(None, false).unwrap();
        hub.set_profile(&s, "Hand-off");
        assert!(s.manual_enter.load(Ordering::SeqCst));
        let typed = |remote: bool| {
            let (hub, s) = (hub.clone(), s.clone());
            async move { gate(&hub, &s, "a", remote, Request::Run("echo hi"), "echo hi".into(), Class::Normal).await.unwrap().1 }
        };
        assert!(!typed(false).await, "no card: the user presses Enter");
        *hub.remote_token.lock().unwrap() = Some("remote".into());
        let (allowed, _) = tokio::join!(typed(true), answer(&hub, crate::hub::Decision::Once));
        assert!(allowed, "the Allow counts as the Enter");
        close_all(&hub);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn typed_keys_cannot_smuggle_a_refused_command() {
        let hub = hub_with(|st| {
            st.profiles = vec![profiles::Profile {
                name: "Loose".into(),
                rules: vec![profiles::Rule::new("rm *", Verdict::Deny)],
                everything_else: Verdict::Allow,
                actions: profiles::Actions { answer_program: Verdict::Allow, ..Default::default() },
                ..Default::default()
            }]
        });
        let s = hub.spawn(None, false).unwrap();
        hub.set_profile(&s, "Loose");
        let ask = |t: &str| hub.rule_on(&s, "codex", &Request::Type(t)).verdict;
        assert_eq!(ask("y\r"), Verdict::Allow);
        assert_eq!(ask("ls\rrm -rf x\r"), Verdict::Deny);
        assert_eq!(ask("r"), Verdict::Allow);
        hub.note_typed(&s, "r");
        assert_eq!(ask("m -rf x\r"), Verdict::Deny, "a command sent in pieces is judged whole");
        hub.note_typed(&s, "\r");
        assert_eq!(ask("m\r"), Verdict::Allow);
        hub.set_profile(&s, "Read-only");
        assert_eq!(ask("ls\r"), Verdict::Deny, "read-only agents do not type");
        close_all(&hub);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn access_ends_on_time_and_earlier_output_stays_hidden() {
        let hub = hub_with(|_| {});
        let s = hub.spawn(None, false).unwrap();
        for _ in 0..200 {
            if s.raw.lock().unwrap().total() > 0 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        assert!(hub.get_shared(s.id).is_none(), "private by default");
        let join = json!({ "name": "join_session", "arguments": { "code": s.code } });
        assert_eq!(call_tool(&hub, &join, None, "a", "a", false).await["isError"], true, "a code does not open a private session");
        hub.set_profile(&s, "Production");
        assert!(s.hidden_before.lock().unwrap().is_some_and(|n| n > 0), "Production hides what was there before");
        assert_eq!(call_tool(&hub, &join, None, "a", "a", false).await["isError"], false);
        *s.access_until.lock().unwrap() = Some(std::time::Instant::now());
        assert!(hub.get_shared(s.id).is_none(), "time is up");
        assert_eq!(s.profile_name(), "Private");
        close_all(&hub);
    }

    /// An agent must not answer ssh's questions, read them, or type before the shell is open.
    #[tokio::test(flavor = "multi_thread")]
    async fn agents_are_kept_out_until_the_user_has_signed_in() {
        let hub = crate::connection::tests::fake_hub(crate::settings::Settings { require_approval: false, ..Default::default() });
        let s = hub.spawn(Some("deploy@password.agent"), false).unwrap();
        hub.set_profile(&s, "Unrestricted");
        crate::connection::tests::until(&s, "the password question", |v| v.question.is_some());
        let call = |name: &'static str, args: Value| {
            let hub = hub.clone();
            async move { call_tool(&hub, &json!({ "name": name, "arguments": args }), None, "a", "a", false).await }
        };
        for (name, args) in [
            ("read_screen", json!({ "session": s.id })),
            ("read_output", json!({ "session": s.id })),
            ("wait_for", json!({ "session": s.id, "pattern": "password", "timeout_secs": 1 })),
            ("send_input", json!({ "session": s.id, "text": "letmein\r" })),
            ("run_command", json!({ "session": s.id, "command": "id" })),
        ] {
            let r = call(name, args).await;
            assert!(r["isError"] == true && r.to_string().contains("not signed in"), "{name}: {r}");
        }
        let list = call("list_sessions", json!({})).await.to_string();
        assert!(!list.contains("password:") && list.contains("signing_in"), "{list}");
        // Not even past the tool checks: nothing an agent types reaches ssh now.
        hub.send_input(&s, "a", "letmein\r", false).await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(s.signing_in() && s.screen_text().trim_end().contains("password:"));
        close_all(&hub);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn agents_cannot_change_what_a_saved_host_allows() {
        let hub = hub_with(|st| {
            let (_, _) = st.library.save_ssh_args("u@prod", Some("prod"), Some("Locked"));
            let id = st.library.ensure_folder("Open").unwrap();
            st.library.folder_mut(id).unwrap().profile = Some("Unrestricted".into());
            let id = st.library.ensure_folder("Locked").unwrap();
            st.library.folder_mut(id).unwrap().profile = Some("Private".into());
        });
        for args in [json!({ "host": "prod" }), json!({ "ssh_args": "u@prod -p 22" })] {
            let r = call_tool(&hub, &json!({ "name": "connect", "arguments": args }), None, "a", "a", false).await;
            assert!(r["isError"] == true && r.to_string().contains("private"), "{r}");
        }
        let mv = json!({ "name": "save_host", "arguments": { "ssh_args": "u@prod", "group": "Open" } });
        let (r, (what, _)) = tokio::join!(call_tool(&hub, &mv, None, "a", "a", false), answer(&hub, crate::hub::Decision::Deny));
        assert!(r["isError"] == true && what.contains("Open"), "{what}");
        let st = hub.settings.lock().unwrap();
        assert_eq!(st.library.path(st.library.find("prod").unwrap().folder), "Locked");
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
                let r = call_tool(&hub, &p, None, "agent", client, false).await;
                assert_eq!(r["isError"], false, "{r}");
                hub.sessions().len()
            }
        };
        assert_eq!(connect("a", false).await, 1);
        assert_eq!(connect("a", false).await, 1, "the same agent gets its session back");
        assert_eq!(connect("b", false).await, 2, "another agent does not walk into it");
        assert_eq!(connect("a", true).await, 3, "new_session always opens one");
        let first = hub.sessions()[0].clone();
        hub.set_profile(&first, "Private");
        hub.sessions()[2].write(b"half a command");
        assert_eq!(connect("a", false).await, 4, "private and half-typed sessions are left alone");
        // An Unrestricted session does not raise the mode of a session that is
        // reused, only of one that is newly opened.
        hub.set_profile(&hub.sessions()[2], "Unrestricted");
        let auto = hub.sessions()[3].clone();
        assert_eq!(connect("a", false).await, 4);
        assert!(auto.held_by("a") && auto.profile_name() == "Auto", "a reused session keeps its mode");
        assert_eq!(connect("a", true).await, 5);
        assert_eq!(hub.sessions()[4].profile_name(), "Unrestricted");
        for s in hub.sessions() {
            s.closed.store(true, Ordering::SeqCst);
            s.kill();
        }
    }

    /// One request to a listener on this PC: status line, headers and body.
    async fn post(port: u16, token: &str, extra: &str, body: Value) -> String {
        let (token, extra, body) = (token.to_string(), extra.to_string(), body.to_string());
        tokio::task::spawn_blocking(move || {
            use std::io::{Read, Write};
            let mut s = std::net::TcpStream::connect(("127.0.0.1", port)).unwrap();
            s.set_read_timeout(Some(Duration::from_secs(30))).unwrap();
            write!(s, "POST /mcp HTTP/1.1\r\nHost: x\r\nAuthorization: Bearer {token}\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{body}", body.len()).unwrap();
            let mut answer = String::new();
            s.read_to_string(&mut answer).unwrap();
            answer
        })
        .await
        .unwrap()
    }

    #[tokio::test]
    async fn sessions_are_shared_only_while_remote_access_is_on() {
        let hub = Hub::new(Default::default(), "local".into());
        hub.settings.lock().unwrap().remote.share = "Hand-off".into();
        let mine = hub.spawn(None, false).unwrap();
        assert_eq!(mine.profile_name(), "Private", "nothing is shared while it is off");
        *hub.remote_token.lock().unwrap() = Some("remote".into());
        hub.share_for_remote(&mine);
        let new = hub.spawn(None, false).unwrap();
        assert_eq!((mine.profile_name(), new.profile_name()), ("Hand-off".into(), "Hand-off".into()));
        hub.set_profile(&new, "Read-only");
        *hub.remote_token.lock().unwrap() = None;
        hub.drop_remote_agents();
        assert_eq!(mine.profile_name(), "Private");
        assert_eq!(new.profile_name(), "Read-only", "what the user set stays");
        close_all(&hub);
    }

    #[tokio::test]
    async fn remote_agents_follow_the_normal_rules_when_chosen() {
        let hub = Hub::new(Default::default(), "local".into());
        let s = hub.spawn(None, false).unwrap();
        *hub.remote_token.lock().unwrap() = Some("remote".into());
        hub.set_profile(&s, "Hand-off");
        assert!(hub.strict(true) && !hub.strict(false), "off unless the user switches it on");
        hub.settings.lock().unwrap().remote.unattended = true;
        // Hand-off types it and leaves Enter to the user, as for a local agent.
        let typed = gate(&hub, &s, "a", true, Request::Run("echo hi"), "echo hi".into(), Class::Normal).await;
        assert!(!typed.unwrap().1 && hub.pending.lock().unwrap().is_empty());
        hub.set_profile(&s, "Unrestricted");
        let run = gate(&hub, &s, "a", true, Request::Run("rm -rf /tmp/x"), "rm -rf /tmp/x".into(), Class::Dangerous("deletes files".into()));
        assert!(run.await.is_ok() && hub.pending.lock().unwrap().is_empty());
        close_all(&hub);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn remote_agents_always_ask_and_have_their_own_token() {
        let hub = Hub::new(crate::settings::Settings { require_approval: false, ..Default::default() }, "local".into());
        let s = hub.spawn(None, false).unwrap();
        hub.set_profile(&s, "Unrestricted");
        let _server = start_remote(&hub, 48130).unwrap();
        let init = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "clientInfo": { "name": "claude-code" } } });
        let off = post(48130, "remote", "", init.clone()).await;
        assert!(off.contains(" 401 "), "nobody gets in while remote access is off: {off}");
        *hub.remote_token.lock().unwrap() = Some("remote".into());
        assert!(post(48130, "local", "", init.clone()).await.contains(" 401 "), "the local token does not work here");
        assert!(post(48130, "remote", "Origin: http://localhost\r\n", init.clone()).await.contains(" 403 "));
        let hello = post(48130, "remote", "cf-ray: 1\r\n", init.clone()).await;
        assert!(hello.contains(" 200 "), "{hello}");
        let sid = hello.lines().find_map(|l| l.strip_prefix("mcp-session-id: ")).unwrap().trim().to_string();
        assert_eq!(hub.client_snapshot()[0].1.name, "claude-code (remote)");

        // No approvals, an Unrestricted session and a harmless command: it still asks.
        let session = format!("Mcp-Session-Id: {sid}\r\n");
        for (name, arguments) in [
            ("run_command", json!({ "session": s.id, "command": "ls" })),
            ("send_input", json!({ "session": s.id, "text": "y" })),
            ("close_session", json!({ "session": s.id })),
            ("connect", json!({ "new_session": true })),
            ("save_host", json!({ "ssh_args": "u@somewhere" })),
        ] {
            let call = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": name, "arguments": arguments } });
            let (answered, (what, _)) = tokio::join!(post(48130, "remote", &session, call), async {
                let got = answer(&hub, crate::hub::Decision::Deny).await;
                got
            });
            assert!(answered.contains("Denied by user"), "{name} ({what}): {answered}");
        }
        assert!(hub.sessions().len() == 1, "nothing was opened or closed");

        // What is still waiting when remote access ends is refused.
        let call = json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "run_command", "arguments": { "session": s.id, "command": "ls" } } });
        let (answered, ()) = tokio::join!(post(48130, "remote", &session, call), async {
            while hub.pending.lock().unwrap().is_empty() {
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            hub.tunnel.stop(&hub);
        });
        assert!(answered.contains("Denied by user"), "{answered}");
        assert!(hub.client_snapshot().is_empty() && !hub.remote_on());
        assert!(post(48130, "remote", &session, init).await.contains(" 401 "));
        close_all(&hub);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn the_local_listener_refuses_what_came_through_cloudflare() {
        let hub = hub_with(|_| {});
        crate::mcp::start(&hub, 48131);
        while !hub.mcp_status.lock().unwrap().starts_with("http://") {
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let ping = json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" });
        assert!(post(48131, "tok", "", ping.clone()).await.contains(" 200 "));
        assert!(post(48131, "tok", "Cf-Connecting-Ip: 1.2.3.4\r\n", ping).await.contains(" 403 "));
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
