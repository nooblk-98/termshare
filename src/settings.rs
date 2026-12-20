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
    /// Optional host group shown in the left sidebar (empty = Ungrouped).
    #[serde(default)]
    pub group: String,
    /// Last time this host was opened, as a local RFC 3339 timestamp.
    #[serde(default)]
    pub last_used: Option<String>,
    /// Position within the group after the user drags hosts to reorder them.
    #[serde(default)]
    pub order: Option<u32>,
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
    /// Named host groups that exist even when they hold no host yet.
    pub host_groups: Vec<String>,
    pub last_sessions: Vec<SavedSession>,
    /// Width of the right-hand Agents/Approvals/Activity panel.
    pub panel_width: f32,
    pub panel_collapsed: bool,
    pub hosts_collapsed: bool,
    /// Recently typed host arguments (newest first) for the empty state.
    pub recent_hosts: Vec<String>,
    /// Terminal colour theme preset id (fallback: harbor).
    pub theme: String,
    /// Interface colours: "light" or "dark".
    pub ui_theme: String,
    /// Terminal font preset id (fallback: cascadia-mono / system monospace).
    pub font_family: String,
    /// Remembered normal window position (outer top-left, logical points).
    pub window_pos: Option<[f32; 2]>,
    /// Remembered normal window inner size (logical points).
    pub window_size: Option<[f32; 2]>,
    /// Reopen the window maximized.
    pub window_maximized: bool,
    /// Host groups folded shut in the sidebar.
    pub collapsed_host_groups: Vec<String>,
    /// New version the user chose to postpone from the update banner.
    pub dismissed_update: String,
}

/// Smallest allowed window inner size, shared by the window builder and settings clamping.
pub const MIN_WINDOW_SIZE: [f32; 2] = [860.0, 480.0];
pub const DEFAULT_WINDOW_SIZE: [f32; 2] = [1200.0, 720.0];

impl Default for Settings {
    fn default() -> Self {
        Settings {
            font_size: 14.0,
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
            host_groups: vec![],
            last_sessions: vec![],
            panel_width: 340.0,
            panel_collapsed: false,
            hosts_collapsed: false,
            recent_hosts: vec![],
            // Match the default light interface.
            theme: "paper-light".to_string(),
            ui_theme: "light".to_string(),
            font_family: "red-hat-mono".to_string(),
            window_pos: None,
            window_size: None,
            window_maximized: false,
            collapsed_host_groups: vec![],
            dismissed_update: String::new(),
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

/// Path of the file that holds the port the MCP server actually bound.
pub fn port_file() -> PathBuf {
    data_dir().join("port")
}

/// Append one error line to `error.log`. Errors are never silently dropped.
pub fn log_error(msg: impl AsRef<str>) {
    let line = format!("[{}] {}\n", chrono::Local::now().format("%Y-%m-%d %H:%M:%S"), msg.as_ref());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(data_dir().join("error.log")) {
        let _ = f.write_all(line.as_bytes());
    }
}

/// Write to a temp file first, then rename over the target. A crash mid-write
/// cannot leave a half-written file behind.
pub fn write_atomic(path: &std::path::Path, data: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    std::fs::write(&tmp, data)?;
    std::fs::rename(&tmp, path).inspect_err(|_| {
        let _ = std::fs::remove_file(&tmp);
    })
}

/// Parse settings text and clamp values to safe ranges. Bad text gives defaults.
fn parse_settings(text: &str) -> Settings {
    let parsed = serde_json::from_str::<serde_json::Value>(text).ok();
    let had_theme = parsed.as_ref().is_some_and(|v| v.get("theme").is_some());
    let mut s: Settings = serde_json::from_str(text).unwrap_or_default();
    // Older settings files have no theme field. Pick the terminal theme that
    // matches their interface colour instead of the new light default.
    if !had_theme && s.ui_theme == "dark" {
        s.theme = "harbor".to_string();
    }
    s.font_size = s.font_size.clamp(9.0, 32.0);
    if !s.panel_width.is_finite() {
        s.panel_width = 340.0;
    }
    s.panel_width = s.panel_width.clamp(280.0, 560.0);
    s.window_size = match s.window_size {
        Some([w, h]) if w.is_finite() && h.is_finite() => Some([
            w.clamp(MIN_WINDOW_SIZE[0], 10_000.0),
            h.clamp(MIN_WINDOW_SIZE[1], 10_000.0),
        ]),
        _ => None,
    };
    if s.window_pos.is_some_and(|[x, y]| !x.is_finite() || !y.is_finite()) {
        s.window_pos = None;
    }
    s.collapsed_host_groups.retain(|g| !g.trim().is_empty());
    s
}

impl Settings {
    pub fn load() -> Settings {
        let path = settings_path();
        match std::fs::read_to_string(&path) {
            Ok(t) => {
                let s = parse_settings(&t);
                if serde_json::from_str::<Settings>(&t).is_err() {
                    log_error(format!("settings file {} is not valid JSON; using defaults", path.display()));
                }
                s
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Settings::default(),
            Err(e) => {
                log_error(format!("could not read {}: {e}; using defaults", path.display()));
                Settings::default()
            }
        }
    }

    pub fn save(&self) {
        match serde_json::to_string_pretty(self) {
            Ok(t) => {
                if let Err(e) = write_atomic(&settings_path(), t.as_bytes()) {
                    log_error(format!("could not save {}: {e}", settings_path().display()));
                }
            }
            Err(e) => log_error(format!("could not encode settings: {e}")),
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
            out.push(SavedHost { name: pat.to_string(), args: pat.to_string(), group: String::new(), last_used: None, order: None });
        }
    }
    out
}

/// Case-insensitive token search across host name, ssh args and group.
pub fn host_matches(h: &SavedHost, query: &str) -> bool {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return true;
    }
    let hay = format!("{} {} {}", h.name, h.args, h.group).to_ascii_lowercase();
    q.split_whitespace().all(|tok| hay.contains(tok))
}

/// Filter saved hosts and group them for the left sidebar. Groups are sorted
/// by name with "Ungrouped" last; within a group, most recently used first.
pub fn grouped_hosts(hosts: &[SavedHost], query: &str) -> Vec<(String, Vec<usize>)> {
    grouped_hosts_with(hosts, &[], query)
}

/// Like [`grouped_hosts`], and also lists saved groups that have no host yet.
pub fn grouped_hosts_with(hosts: &[SavedHost], group_names: &[String], query: &str) -> Vec<(String, Vec<usize>)> {
    let mut groups: std::collections::BTreeMap<String, Vec<usize>> = std::collections::BTreeMap::new();
    for (i, h) in hosts.iter().enumerate() {
        if !host_matches(h, query) {
            continue;
        }
        let g = h.group.trim();
        let key = if g.is_empty() { "Ungrouped".to_string() } else { g.to_string() };
        groups.entry(key).or_default().push(i);
    }
    // Empty groups stay visible until the user deletes them.
    if query.trim().is_empty() {
        for g in group_names {
            let name = g.trim();
            if !name.is_empty() && name != "Ungrouped" {
                groups.entry(name.to_string()).or_default();
            }
        }
    }
    let sort_group = |idxs: &mut Vec<usize>| {
        idxs.sort_by(|&a, &b| {
            let ha = &hosts[a];
            let hb = &hosts[b];
            // Hosts dragged by the user keep their saved order. Hosts without an
            // order yet fall back to most recently used, then name.
            let by_order = match (ha.order, hb.order) {
                (Some(oa), Some(ob)) => oa.cmp(&ob),
                (Some(_), None) => std::cmp::Ordering::Less,
                (None, Some(_)) => std::cmp::Ordering::Greater,
                (None, None) => std::cmp::Ordering::Equal,
            };
            let ua = ha.last_used.as_deref().unwrap_or("");
            let ub = hb.last_used.as_deref().unwrap_or("");
            by_order
                .then_with(|| ub.cmp(ua))
                .then_with(|| ha.name.to_lowercase().cmp(&hb.name.to_lowercase()))
        });
    };
    let ungrouped = groups.remove("Ungrouped");
    let mut out: Vec<(String, Vec<usize>)> = groups.into_iter().collect();
    for (_, idxs) in out.iter_mut() {
        sort_group(idxs);
    }
    if let Some(mut idxs) = ungrouped {
        sort_group(&mut idxs);
        out.push(("Ungrouped".to_string(), idxs));
    }
    out
}

/// Name for a saved host: the custom session name when the user set one, else
/// the ssh destination (the first non-option argument of the ssh arguments,
/// skipping the values of options such as `-i` and `-p`).
pub fn default_host_name(session_name: &str, args: &str) -> String {
    let title = session_name.trim();
    if !title.is_empty() && title != args.trim() {
        return title.chars().take(40).collect();
    }
    const VALUE_OPTS: [&str; 21] = [
        "-B", "-b", "-c", "-D", "-E", "-e", "-F", "-I", "-i", "-J", "-L", "-l", "-m", "-O", "-o", "-p", "-Q", "-R", "-S", "-W", "-w",
    ];
    let mut skip_value = false;
    for tok in crate::hub::split_args(args) {
        if skip_value {
            skip_value = false;
            continue;
        }
        if tok.starts_with('-') {
            skip_value = VALUE_OPTS.contains(&tok.as_str());
            continue;
        }
        return tok.chars().take(40).collect();
    }
    let fallback = if title.is_empty() { args.trim() } else { title };
    fallback.chars().take(40).collect()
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
        for mut c in listener.incoming().flatten() {
            let _ = c.set_read_timeout(Some(Duration::from_millis(500)));
            let mut buf = [0u8; 16];
            if c.read(&mut buf).unwrap_or(0) > 0 {
                on_show();
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_host_name_uses_custom_title_or_ssh_destination() {
        let args = "-i C:\\Users\\ASUS\\.ssh\\sludi_key ubuntu@sludi-prod-wireguard-1";
        assert_eq!(default_host_name(args, args), "ubuntu@sludi-prod-wireguard-1");
        assert_eq!(default_host_name("prod wg", args), "prod wg");
        assert_eq!(default_host_name("user@host -p 2222", "user@host -p 2222"), "user@host");
        assert_eq!(default_host_name("", "-J jump -p 22 'my host'"), "my host");
        assert_eq!(default_host_name("", "\"my host\" -o StrictHostKeyChecking=no"), "my host");
    }

    #[test]
    fn settings_roundtrip_and_defaults() {
        let s: Settings = serde_json::from_str(r#"{"font_size": 18.0, "hosts":[{"name":"a","args":"u@h"}]}"#).unwrap();
        assert_eq!(s.font_size, 18.0);
        assert_eq!(s.port, DEFAULT_PORT);
        assert!(s.require_approval);
        assert_eq!(s.hosts.len(), 1);
    }

    #[test]
    fn old_settings_and_hosts_load_with_new_defaults() {
        let old = r#"{"font_size": 16.0, "hosts":[{"name":"web","args":"u@web"}]}"#;
        let s: Settings = serde_json::from_str(old).unwrap();
        assert_eq!(s.panel_width, 340.0);
        assert!(!s.panel_collapsed && !s.hosts_collapsed);
        assert!(s.recent_hosts.is_empty());
        assert_eq!(s.theme, "paper-light", "new default matches the light interface");
        assert_eq!(s.font_family, "red-hat-mono");
        assert_eq!(s.hosts[0].group, "");
        assert_eq!(s.hosts[0].last_used, None);
        assert_eq!(s.hosts[0].order, None);

        let old_dark = parse_settings(r#"{"ui_theme":"dark","hosts":[]}"#);
        assert_eq!(old_dark.theme, "harbor", "old dark settings keep a matching terminal theme");
        let explicit = parse_settings(r#"{"ui_theme":"dark","theme":"paper-light"}"#);
        assert_eq!(explicit.theme, "paper-light", "a saved theme choice is kept");

        let new = r#"{"panel_width":420.0,"panel_collapsed":true,"hosts_collapsed":true,
            "recent_hosts":["u@a"],"theme":"dracula","font_family":"dejavu-sans-mono",
            "hosts":[{"name":"a","args":"u@a","group":"prod","last_used":"2026-01-01T00:00:00+00:00"}]}"#;
        let s: Settings = serde_json::from_str(new).unwrap();
        assert_eq!(s.panel_width, 420.0);
        assert!(s.panel_collapsed && s.hosts_collapsed);
        assert_eq!(s.recent_hosts, ["u@a"]);
        assert_eq!(s.theme, "dracula");
        assert_eq!(s.font_family, "dejavu-sans-mono");
        assert_eq!(s.hosts[0].group, "prod");
        assert!(s.hosts[0].last_used.is_some());
    }

    #[test]
    fn host_search_and_grouping_use_name_args_group_and_last_used() {
        let mk = |name: &str, args: &str, group: &str, used: Option<&str>| SavedHost {
            name: name.into(),
            args: args.into(),
            group: group.into(),
            last_used: used.map(str::to_string),
            order: None,
        };
        let hosts = vec![
            mk("web", "u@web1", "prod", Some("2026-01-02T00:00:00Z")),
            mk("db", "u@db1", "prod", Some("2026-01-03T00:00:00Z")),
            mk("nas", "u@nas", "", None),
            mk("dev", "u@dev.example.com -p 2222", "dev", None),
        ];
        assert_eq!(grouped_hosts(&hosts, "").len(), 3);
        let groups = grouped_hosts(&hosts, "");
        let names: Vec<&str> = groups.iter().map(|(g, _)| g.as_str()).collect();
        assert_eq!(names, ["dev", "prod", "Ungrouped"]);
        let prod = &groups.iter().find(|(g, _)| g == "prod").unwrap().1;
        assert_eq!(prod, &[1, 0], "most recently used first");
        let only_dev = grouped_hosts(&hosts, "DEV");
        assert_eq!(only_dev.len(), 1);
        assert_eq!(only_dev[0].1, vec![3]);
        let search_args = grouped_hosts(&hosts, "example.com 2222");
        assert_eq!(search_args.len(), 1);
        assert_eq!(search_args[0].1, vec![3]);
        assert!(grouped_hosts(&hosts, "missing").is_empty());

        // Explicit drag order wins over last-used order inside the group.
        let mut hosts = hosts;
        hosts[1].order = Some(0); // db
        hosts[0].order = Some(1); // web
        let prod = &grouped_hosts(&hosts, "").into_iter().find(|(g, _)| g == "prod").unwrap().1;
        assert_eq!(prod, &[1, 0]);
        let mut hosts2 = hosts.clone();
        hosts2[1].order = Some(1);
        hosts2[0].order = Some(0);
        let prod = &grouped_hosts(&hosts2, "").into_iter().find(|(g, _)| g == "prod").unwrap().1;
        assert_eq!(prod, &[0, 1]);
    }

    #[test]
    fn broken_or_empty_settings_fall_back_to_defaults() {
        for bad in ["", "{ not json", "[]", "{\"font_size\": 9999, \"panel_width\": -5}"] {
            let s = parse_settings(bad);
            assert!((9.0..=32.0).contains(&s.font_size), "{bad}");
            assert!((280.0..=560.0).contains(&s.panel_width), "{bad}");
        }
        assert_eq!(parse_settings("").port, DEFAULT_PORT);
        assert!(parse_settings("").require_approval);
        assert_eq!(parse_settings("").theme, "paper-light");

        let clamped = parse_settings(r#"{"window_size":[10.0,99999.0],"window_pos":[120.0,80.0],"collapsed_host_groups":["prod","","  "]}"#);
        assert_eq!(clamped.window_size, Some([MIN_WINDOW_SIZE[0], 10_000.0]));
        assert_eq!(clamped.window_pos, Some([120.0, 80.0]));
        assert_eq!(clamped.collapsed_host_groups, ["prod"]);
        let tiny = parse_settings(r#"{"window_size":[0.0,-3.0]}"#);
        assert_eq!(tiny.window_size, Some(MIN_WINDOW_SIZE));
    }

    #[test]
    fn atomic_write_replaces_existing_file() {
        let dir = std::env::temp_dir().join(format!("termshare-atomic-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let p = dir.join("x.json");
        write_atomic(&p, b"one").unwrap();
        write_atomic(&p, b"two").unwrap();
        assert_eq!(std::fs::read_to_string(&p).unwrap(), "two");
        let _ = std::fs::remove_dir_all(&dir);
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
