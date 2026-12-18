//! Persistent settings, crash log, and single-instance helpers.

use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::time::Duration;

pub const DEFAULT_PORT: u16 = 47821;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SavedHost {
    pub name: String,
    /// Arguments passed to ssh, e.g. "user@host -p 2222".
    pub args: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct SavedSession {
    /// ssh arguments, or None for a local shell.
    pub args: Option<String>,
    pub title: Option<String>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default)]
pub struct Settings {
    pub font_size: f32,
    /// "light" or "dark"
    pub ui_theme: String,
    pub terminal_theme: String,
    pub port: u16,
    pub require_approval: bool,
    /// AI commands are only typed into the terminal; the human presses Enter to run them.
    pub manual_enter: bool,
    /// Skip the prompt for clearly read-only commands (ls, df, cat, ...).
    pub auto_allow_readonly: bool,
    pub close_to_tray: bool,
    pub restore_sessions: bool,
    pub auto_reconnect: bool,
    pub record_sessions: bool,
    pub notifications: bool,
    pub hosts: Vec<SavedHost>,
    pub last_sessions: Vec<SavedSession>,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            font_size: 14.0,
            ui_theme: "light".into(),
            terminal_theme: "Termshare".into(),
            port: DEFAULT_PORT,
            require_approval: true,
            manual_enter: false,
            auto_allow_readonly: false,
            close_to_tray: true,
            restore_sessions: true,
            auto_reconnect: true,
            record_sessions: false,
            notifications: true,
            hosts: vec![],
            last_sessions: vec![],
        }
    }
}

pub fn data_dir() -> PathBuf {
    // TERMSHARE_DATA lets test instances use their own settings/token/logs.
    let dir = if let Ok(d) = std::env::var("TERMSHARE_DATA") {
        PathBuf::from(d)
    } else {
        let base = std::env::var("APPDATA")
            .or_else(|_| std::env::var("HOME").map(|h| format!("{h}/.config")))
            .unwrap_or_else(|_| ".".into());
        PathBuf::from(base).join("termshare")
    };
    let _ = std::fs::create_dir_all(&dir);
    dir
}

fn settings_path() -> PathBuf {
    data_dir().join("settings.json")
}

impl Settings {
    pub fn load() -> Settings {
        let mut s: Settings = std::fs::read_to_string(settings_path())
            .ok()
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        s.font_size = s.font_size.clamp(9.0, 32.0);
        s
    }

    pub fn save(&self) {
        if let Ok(t) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(settings_path(), t);
        }
    }
}

// ---------- ~/.ssh/config import ----------

/// Concrete `Host` aliases (wildcards and negations skipped).
pub fn parse_ssh_config(text: &str) -> Vec<SavedHost> {
    let mut out: Vec<SavedHost> = vec![];
    for line in text.lines() {
        let line = line.trim();
        let lower = line.to_ascii_lowercase();
        let Some(rest) = lower.strip_prefix("host") else { continue };
        if !(rest.starts_with(char::is_whitespace) || rest.starts_with('=')) {
            continue;
        }
        let rest = &line[4..];
        for pat in rest.trim_start_matches(|c: char| c == '=' || c.is_whitespace()).split_whitespace() {
            if pat.contains(['*', '?', '!']) || out.iter().any(|h| h.name == pat) {
                continue;
            }
            out.push(SavedHost { name: pat.to_string(), args: pat.to_string() });
        }
    }
    out
}

pub fn import_ssh_config() -> Vec<SavedHost> {
    let home = std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).unwrap_or_default();
    std::fs::read_to_string(PathBuf::from(home).join(".ssh").join("config"))
        .map(|t| parse_ssh_config(&t))
        .unwrap_or_default()
}

// ---------- crash log ----------

pub fn crash_log_path() -> PathBuf {
    data_dir().join("crash.log")
}

fn crash_marker() -> PathBuf {
    data_dir().join("crashed.flag")
}

/// Write panics (with a backtrace) to crash.log; the app has no console.
pub fn install_panic_hook() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let bt = std::backtrace::Backtrace::force_capture();
        let line = format!(
            "---- termshare {} panic ----\n{info}\n{bt}\n",
            env!("CARGO_PKG_VERSION")
        );
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(crash_log_path()) {
            let _ = f.write_all(line.as_bytes());
        }
        let _ = std::fs::write(crash_marker(), "1");
        default(info);
    }));
}

/// True once if the previous run crashed (clears the marker).
pub fn take_crash_flag() -> bool {
    let p = crash_marker();
    let crashed = p.exists();
    if crashed {
        let _ = std::fs::remove_file(p);
    }
    crashed
}

// ---------- single instance ----------

pub fn lock_port(mcp_port: u16) -> u16 {
    mcp_port.saturating_sub(1)
}

pub enum Instance {
    /// We are the first instance; keep the listener alive and poll it.
    Primary(TcpListener),
    /// Another instance is running and has been asked to show its window.
    Secondary,
}

pub fn acquire_instance(port: u16) -> Instance {
    match TcpListener::bind(("127.0.0.1", port)) {
        Ok(l) => Instance::Primary(l),
        Err(_) => match TcpStream::connect_timeout(&([127, 0, 0, 1], port).into(), Duration::from_millis(500)) {
            Ok(mut s) => {
                let _ = s.write_all(b"show\n");
                Instance::Secondary
            }
            // Port taken by something else: run anyway.
            Err(_) => match TcpListener::bind(("127.0.0.1", 0)) {
                Ok(l) => Instance::Primary(l),
                Err(_) => Instance::Secondary,
            },
        },
    }
}

/// Run on a thread: calls `on_show` whenever a second launch pings us.
pub fn serve_instance(listener: TcpListener, on_show: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        for conn in listener.incoming() {
            if let Ok(mut c) = conn {
                let _ = c.set_read_timeout(Some(Duration::from_millis(500)));
                let mut buf = [0u8; 16];
                if c.read(&mut buf).unwrap_or(0) > 0 {
                    on_show();
                }
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_roundtrip_and_defaults() {
        let s: Settings = serde_json::from_str(r#"{"font_size": 18.0, "hosts":[{"name":"a","args":"u@h"}]}"#).unwrap();
        assert_eq!(s.font_size, 18.0);
        assert_eq!(s.port, DEFAULT_PORT);
        assert!(s.require_approval);
        assert_eq!(s.hosts.len(), 1);
    }

    #[test]
    fn ssh_config_hosts_are_imported_without_wildcards() {
        let hosts = parse_ssh_config("Host home nas\n  HostName 1.2.3.4\nHost *\n  User x\nHost=web !bad *.corp\nHostname foo\nhost home\n");
        let names: Vec<_> = hosts.iter().map(|h| h.name.as_str()).collect();
        assert_eq!(names, ["home", "nas", "web"]);
    }

    #[test]
    fn second_instance_pings_the_first() {
        use std::sync::atomic::{AtomicBool, Ordering};
        use std::sync::Arc;
        let first = match acquire_instance(47990) {
            Instance::Primary(l) => l,
            Instance::Secondary => panic!("expected primary"),
        };
        let shown = Arc::new(AtomicBool::new(false));
        let flag = shown.clone();
        serve_instance(first, move || flag.store(true, Ordering::SeqCst));
        assert!(matches!(acquire_instance(47990), Instance::Secondary));
        for _ in 0..40 {
            if shown.load(Ordering::SeqCst) {
                return;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        panic!("primary was never notified");
    }
}
