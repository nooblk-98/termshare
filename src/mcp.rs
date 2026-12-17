//! Minimal MCP server (streamable HTTP, JSON responses) on 127.0.0.1.
//! Protected by a bearer token and an Origin check.

use crate::hub::{Hub, Source, clean};
use axum::{
    Router,
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::post,
};
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;

#[derive(Clone)]
struct AppState {
    hub: Arc<Hub>,
    token: String,
}

pub fn token_path() -> std::path::PathBuf {
    let base = std::env::var("APPDATA")
        .or_else(|_| std::env::var("HOME").map(|h| format!("{h}/.config")))
        .unwrap_or_else(|_| ".".into());
    std::path::PathBuf::from(base).join("termshare").join("token")
}

pub fn load_or_create_token() -> String {
    let path = token_path();
    if let Ok(t) = std::fs::read_to_string(&path) {
        let t = t.trim().to_string();
        if t.len() >= 32 {
            return t;
        }
    }
    let t: String = (0..4).map(|_| format!("{:016x}", rand::random::<u64>())).collect();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(&path, &t);
    t
}

pub async fn serve(hub: Arc<Hub>, token: String, port: u16) {
    let state = AppState { hub: hub.clone(), token };
    let app = Router::new()
        .route("/mcp", post(handle_all).get(|| async { StatusCode::METHOD_NOT_ALLOWED }))
        .route("/mcp/session/{id}", post(handle_bound).get(|| async { StatusCode::METHOD_NOT_ALLOWED }))
        .with_state(state);
    match tokio::net::TcpListener::bind(("127.0.0.1", port)).await {
        Ok(listener) => {
            *hub.mcp_status.lock().unwrap() = format!("http://127.0.0.1:{port}/mcp");
            hub.wake();
            let _ = axum::serve(listener, app).await;
        }
        Err(e) => {
            *hub.mcp_status.lock().unwrap() = format!("FAILED to bind port {port}: {e}");
            hub.wake();
        }
    }
}

async fn handle_all(State(st): State<AppState>, headers: HeaderMap, body: String) -> Response {
    handle(st, headers, body, None).await
}

/// Endpoint bound to one session: tools default to it and nothing else is reachable.
async fn handle_bound(State(st): State<AppState>, Path(id): Path<u32>, headers: HeaderMap, body: String) -> Response {
    handle(st, headers, body, Some(id)).await
}

async fn handle(st: AppState, headers: HeaderMap, body: String, bound: Option<u32>) -> Response {
    // Reject browsers (DNS-rebinding / CSRF): MCP clients send no Origin header.
    if let Some(o) = headers.get("origin") {
        let o = o.to_str().unwrap_or("");
        if !(o.starts_with("http://127.0.0.1") || o.starts_with("http://localhost")) {
            return StatusCode::FORBIDDEN.into_response();
        }
    }
    let auth = headers.get("authorization").and_then(|v| v.to_str().ok()).unwrap_or("");
    if auth != format!("Bearer {}", st.token) {
        return StatusCode::UNAUTHORIZED.into_response();
    }
    let Ok(req) = serde_json::from_str::<Value>(&body) else {
        return StatusCode::BAD_REQUEST.into_response();
    };
    let Some(id) = req.get("id").cloned() else {
        return StatusCode::ACCEPTED.into_response(); // notification
    };
    let method = req["method"].as_str().unwrap_or("");
    let result = match method {
        "initialize" => Ok(json!({
            "protocolVersion": req["params"]["protocolVersion"].as_str().unwrap_or("2025-03-26"),
            "capabilities": { "tools": {} },
            "serverInfo": { "name": "termshare", "version": env!("CARGO_PKG_VERSION") },
            "instructions": "Shared terminal: the human sees everything you run, live, and can type in the same shell. Use run_command for normal commands; send_input for interactive programs."
        })),
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools(bound) })),
        "tools/call" => Ok(call_tool(&st.hub, &req["params"], bound).await),
        _ => Err(json!({ "code": -32601, "message": "method not found" })),
    };
    let body = match result {
        Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
        Err(e) => json!({ "jsonrpc": "2.0", "id": id, "error": e }),
    };
    ([("content-type", "application/json")], body.to_string()).into_response()
}

fn tools(bound: Option<u32>) -> Value {
    let sid = json!({ "type": "integer", "description": "Session id from list_sessions" });
    let mut list = json!([
        { "name": "list_sessions", "description": "List open terminal sessions shared with the user.",
          "inputSchema": { "type": "object", "properties": {} } },
        { "name": "connect", "description": "Open a new session. ssh_args are passed to ssh (e.g. \"user@host -p 22\"); omit for a local shell. The user may need to approve and type passwords themselves.",
          "inputSchema": { "type": "object", "properties": { "ssh_args": { "type": "string" } } } },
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
        arr.retain(|t| t["name"] != "connect");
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

async fn call_tool(hub: &Arc<Hub>, params: &Value, bound: Option<u32>) -> Value {
    let name = params["name"].as_str().unwrap_or("");
    let args = &params["arguments"];
    let sid = bound.or(args["session"].as_u64().map(|v| v as u32));
    if bound.is_some_and(|b| args["session"].as_u64().is_some_and(|s| s as u32 != b)) {
        return text("this endpoint is bound to a different session", true);
    }
    let session = sid.and_then(|i| hub.get_shared(i));

    match name {
        "list_sessions" => {
            let list: Vec<Value> = hub
                .sessions()
                .iter()
                .filter(|s| s.shared.load(std::sync::atomic::Ordering::SeqCst) && bound.is_none_or(|b| b == s.id))
                .map(|s| json!({ "id": s.id, "name": s.name, "alive": s.alive.load(std::sync::atomic::Ordering::SeqCst) }))
                .collect();
            text(serde_json::to_string_pretty(&list).unwrap(), false)
        }
        "connect" => {
            if bound.is_some() {
                return text("connect is not available on a session-bound endpoint", true);
            }
            let ssh = args["ssh_args"].as_str().filter(|s| !s.trim().is_empty());
            let what = match ssh {
                Some(a) => format!("AI wants to open: ssh {a}"),
                None => "AI wants to open a local shell".into(),
            };
            if !hub.approve(None, what).await {
                return text("Denied by user (or timed out).", true);
            }
            match hub.spawn(ssh, true) {
                Ok(s) => {
                    hub.log(Source::Ai, s.id, format!("opened {}", s.name));
                    text(format!("Opened session {} ({}). If ssh asks for a password, ask the user to type it in the app.", s.id, s.name), false)
                }
                Err(e) => text(format!("spawn failed: {e}"), true),
            }
        }
        _ => {
            let Some(s) = session else {
                return text("unknown session, or it is not shared with AI (the user can enable 'Share with AI' on its tab)", true);
            };
            match name {
                "run_command" => {
                    let cmd = args["command"].as_str().unwrap_or("").to_string();
                    let secs = args["timeout_secs"].as_u64().unwrap_or(60).min(3600);
                    if !hub.approve(Some(s.id), format!("AI wants to run on [{}]:\n{}", s.name, cmd)).await {
                        return text("Denied by user (or timed out).", true);
                    }
                    let (out, code, done) = hub.run_command(&s, &cmd, Duration::from_secs(secs)).await;
                    if done {
                        text(format!("{out}\n[exit code: {}]", code.map(|c| c.to_string()).unwrap_or("?".into())), false)
                    } else {
                        text(format!("{out}\n[timed out or session ended; command may still be running — use read_screen / send_input]"), true)
                    }
                }
                "send_input" => {
                    let t = args["text"].as_str().unwrap_or("").to_string();
                    if !hub.approve(Some(s.id), format!("AI wants to type into [{}]:\n{}", s.name, t.escape_debug())).await {
                        return text("Denied by user (or timed out).", true);
                    }
                    hub.send_input(&s, &t);
                    text("sent", false)
                }
                "read_screen" => text(s.screen_text(), false),
                "read_output" => {
                    let since = args["since"].as_u64().unwrap_or(0);
                    let (bytes, next) = s.raw.lock().unwrap().since(since);
                    text(format!("{}\n[next cursor: {next}]", clean(&bytes)), false)
                }
                "wait_for" => {
                    let pat = args["pattern"].as_str().unwrap_or("");
                    let secs = args["timeout_secs"].as_u64().unwrap_or(30).min(3600);
                    let (found, out) = hub.wait_for(&s, pat, Duration::from_secs(secs)).await;
                    text(format!("{out}\n[{}]", if found { "pattern found" } else { "timed out" }), !found)
                }
                "close_session" => {
                    hub.log(Source::Ai, s.id, "closed session");
                    hub.remove(s.id);
                    text("closed", false)
                }
                _ => text(format!("unknown tool {name}"), true),
            }
        }
    }
}
