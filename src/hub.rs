//! Session hub: owns PTY sessions (ssh.exe or a local shell) that are shared
//! between the human (GUI) and AI agents (MCP). Every session keeps a vt100
//! screen model plus a raw output log so both sides see the same shell.

use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

fn nz(v: u16) -> std::num::NonZeroU16 {
    std::num::NonZeroU16::new(v.max(1)).unwrap()
}

pub const SCROLLBACK: usize = 5000;
const RAW_CAP: usize = 4 * 1024 * 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Source {
    Ai,
    System,
}

pub struct LogEntry {
    pub source: Source,
    pub session: u32,
    pub text: String,
    pub time: String,
    pub status: Option<String>,
}

/// Raw output with absolute offsets so readers can ask "everything since N".
#[derive(Default)]
pub struct RawLog {
    buf: Vec<u8>,
    start: u64,
}

impl RawLog {
    fn push(&mut self, data: &[u8]) {
        self.buf.extend_from_slice(data);
        if self.buf.len() > RAW_CAP {
            let drop = self.buf.len() - RAW_CAP / 2;
            self.buf.drain(..drop);
            self.start += drop as u64;
        }
    }
    pub fn total(&self) -> u64 {
        self.start + self.buf.len() as u64
    }
    pub fn since(&self, offset: u64) -> (Vec<u8>, u64) {
        let from = offset.saturating_sub(self.start) as usize;
        let from = from.min(self.buf.len());
        (self.buf[from..].to_vec(), self.total())
    }
}

pub struct Session {
    pub id: u32,
    pub name: String,
    /// Visible to / controllable by AI agents over MCP. Manual sessions start private.
    pub shared: AtomicBool,
    pub parser: Mutex<vt100::Parser>,
    pub raw: Mutex<RawLog>,
    pub alive: AtomicBool,
    pub scroll: Mutex<usize>,
    writer: Mutex<Box<dyn Write + Send>>,
    master: Mutex<Box<dyn MasterPty + Send>>,
    child: Mutex<Box<dyn Child + Send + Sync>>,
    size: Mutex<(u16, u16)>,
}

impl Session {
    pub fn write(&self, data: &[u8]) {
        if let Ok(mut w) = self.writer.lock() {
            let _ = w.write_all(data);
            let _ = w.flush();
        }
    }

    pub fn resize(&self, cols: u16, rows: u16) {
        let mut size = self.size.lock().unwrap();
        if *size == (cols, rows) || cols < 2 || rows < 2 {
            return;
        }
        *size = (cols, rows);
        let _ = self.master.lock().unwrap().resize(PtySize {
            rows,
            cols,
            pixel_width: 0,
            pixel_height: 0,
        });
        self.parser.lock().unwrap().screen_mut().set_size(nz(rows), nz(cols));
    }

    pub fn kill(&self) {
        let _ = self.child.lock().unwrap().kill();
        self.alive.store(false, Ordering::SeqCst);
    }

    /// Visible screen as plain text (trailing blanks trimmed).
    pub fn screen_text(&self) -> String {
        let p = self.parser.lock().unwrap();
        let s = p.screen();
        let text = s.contents();
        let (row, col) = s.cursor_position();
        format!(
            "{}\n--- cursor: row {}, col {} | {} ---",
            text.trim_end(),
            row,
            col,
            if self.alive.load(Ordering::SeqCst) { "alive" } else { "exited" }
        )
    }
}

pub struct Pending {
    pub id: u32,
    pub session: Option<u32>,
    pub what: String,
    tx: Option<oneshot::Sender<bool>>,
}

pub struct Hub {
    sessions: Mutex<Vec<Arc<Session>>>,
    next_id: AtomicU32,
    pub require_approval: AtomicBool,
    pub pending: Mutex<Vec<Pending>>,
    pub activity: Mutex<Vec<LogEntry>>,
    pub repaint: Mutex<Option<eframe::egui::Context>>,
    pub mcp_status: Mutex<String>,
}

impl Hub {
    pub fn new() -> Arc<Hub> {
        Arc::new(Hub {
            sessions: Mutex::new(vec![]),
            next_id: AtomicU32::new(1),
            require_approval: AtomicBool::new(true),
            pending: Mutex::new(vec![]),
            activity: Mutex::new(vec![]),
            repaint: Mutex::new(None),
            mcp_status: Mutex::new("starting".into()),
        })
    }

    pub fn wake(&self) {
        if let Some(c) = self.repaint.lock().unwrap().as_ref() {
            c.request_repaint();
        }
    }

    pub fn log(&self, source: Source, session: u32, text: impl Into<String>) -> usize {
        let idx = {
            let mut a = self.activity.lock().unwrap();
            a.push(LogEntry {
                source,
                session,
                text: text.into(),
                time: chrono::Local::now().format("%H:%M:%S").to_string(),
                status: None,
            });
            a.len() - 1
        };
        self.wake();
        idx
    }

    pub fn set_status(&self, idx: usize, status: String) {
        if let Some(e) = self.activity.lock().unwrap().get_mut(idx) {
            e.status = Some(status);
        }
        self.wake();
    }

    pub fn sessions(&self) -> Vec<Arc<Session>> {
        self.sessions.lock().unwrap().clone()
    }

    pub fn get(&self, id: u32) -> Option<Arc<Session>> {
        self.sessions.lock().unwrap().iter().find(|s| s.id == id).cloned()
    }

    /// Session lookup for AI agents: only sessions the user has shared.
    pub fn get_shared(&self, id: u32) -> Option<Arc<Session>> {
        self.get(id).filter(|s| s.shared.load(Ordering::SeqCst))
    }

    pub fn remove(&self, id: u32) {
        if let Some(s) = self.get(id) {
            s.kill();
        }
        self.sessions.lock().unwrap().retain(|s| s.id != id);
    }

    /// `ssh_args` is passed to the system ssh client (e.g. "user@host -p 2222").
    /// `None` starts a local shell.
    pub fn spawn(self: &Arc<Self>, ssh_args: Option<&str>, shared: bool) -> anyhow::Result<Arc<Session>> {
        let (cols, rows) = (120u16, 32u16);
        let pair = native_pty_system().openpty(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 })?;

        let (name, mut cmd) = match ssh_args {
            Some(args) => {
                let mut c = CommandBuilder::new("ssh");
                for a in args.split_whitespace() {
                    c.arg(a);
                }
                (args.trim().to_string(), c)
            }
            None => {
                if let Ok(sh) = std::env::var("TERMSHARE_SHELL") {
                    // TERMSHARE_SHELL = program path; TERMSHARE_SHELL_ARGS = space-separated args
                    let mut c = CommandBuilder::new(&sh);
                    if let Ok(args) = std::env::var("TERMSHARE_SHELL_ARGS") {
                        for a in args.split_whitespace() {
                            c.arg(a);
                        }
                    }
                    let stem = std::path::Path::new(&sh)
                        .file_stem()
                        .map(|s| s.to_string_lossy().to_string())
                        .unwrap_or_else(|| sh.clone());
                    (format!("local · {stem}"), c)
                } else if cfg!(windows) {
                    let mut c = CommandBuilder::new("powershell.exe");
                    c.arg("-NoLogo");
                    ("PowerShell".to_string(), c)
                } else {
                    let sh = std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into());
                    ("local shell".to_string(), CommandBuilder::new(sh))
                }
            }
        };
        cmd.env("TERM", "xterm-256color");

        let child = pair.slave.spawn_command(cmd)?;
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader()?;
        let writer = pair.master.take_writer()?;

        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let session = Arc::new(Session {
            id,
            name,
            shared: AtomicBool::new(shared),
            parser: Mutex::new(vt100::Parser::new(nz(rows), nz(cols), SCROLLBACK)),
            raw: Mutex::new(RawLog::default()),
            alive: AtomicBool::new(true),
            scroll: Mutex::new(0),
            writer: Mutex::new(writer),
            master: Mutex::new(pair.master),
            child: Mutex::new(child),
            size: Mutex::new((cols, rows)),
        });
        self.sessions.lock().unwrap().push(session.clone());

        let hub = self.clone();
        let s = session.clone();
        std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        let data = &buf[..n];
                        s.raw.lock().unwrap().push(data);
                        let mut p = s.parser.lock().unwrap();
                        p.process(data);
                        // ConPTY asks for the cursor position and waits for an answer.
                        if data.windows(4).any(|w| w == b"\x1b[6n") {
                            let (r, c) = p.screen().cursor_position();
                            drop(p);
                            s.write(format!("\x1b[{};{}R", r + 1, c + 1).as_bytes());
                        }
                        hub.wake();
                    }
                }
            }
            s.alive.store(false, Ordering::SeqCst);
            hub.wake();
        });
        Ok(session)
    }

    // ---------- AI-side operations ----------

    /// Ask the human to approve an AI action (no-op when approval is off).
    pub async fn approve(&self, session: Option<u32>, what: String) -> bool {
        if !self.require_approval.load(Ordering::SeqCst) {
            return true;
        }
        let (tx, rx) = oneshot::channel();
        let id = {
            let mut p = self.pending.lock().unwrap();
            let id = p.iter().map(|x| x.id).max().unwrap_or(0) + 1;
            p.push(Pending { id, session, what, tx: Some(tx) });
            id
        };
        self.wake();
        let ok = matches!(tokio::time::timeout(Duration::from_secs(180), rx).await, Ok(Ok(true)));
        self.pending.lock().unwrap().retain(|p| p.id != id);
        self.wake();
        ok
    }

    pub fn resolve(&self, id: u32, allow: bool) {
        let tx = self
            .pending
            .lock()
            .unwrap()
            .iter_mut()
            .find(|p| p.id == id)
            .and_then(|p| p.tx.take());
        if let Some(tx) = tx {
            let _ = tx.send(allow);
        }
    }

    pub fn send_input(&self, s: &Session, text: &str) {
        self.log(Source::Ai, s.id, format!("input: {}", text.escape_debug()));
        s.write(text.as_bytes());
    }

    /// Run a command in the shared shell and wait for it to finish. Assumes a
    /// POSIX shell on the other side (the marker uses printf and `$?`).
    pub async fn run_command(&self, s: &Arc<Session>, cmd: &str, timeout: Duration) -> (String, Option<i32>, bool) {
        let log_idx = self.log(Source::Ai, s.id, format!("$ {cmd}"));
        let tag = format!("{:08x}", rand::random::<u32>());
        let start = s.raw.lock().unwrap().total();
        s.write(format!("{cmd}\r").as_bytes());
        s.write(format!(" printf '\\n__TS_END_%s_%d__\\n' {tag} $?\r").as_bytes());

        let needle = format!("__TS_END_{tag}_");
        let deadline = Instant::now() + timeout;
        loop {
            let (bytes, _) = s.raw.lock().unwrap().since(start);
            let text = clean(&bytes);
            if let Some(pos) = find_marker(&text, &needle) {
                let (before, code) = pos;
                self.set_status(log_idx, format!("exit {}", code.map(|c| c.to_string()).unwrap_or("?".into())));
                return (trim_echo(&before, &tag, cmd), code, true);
            }
            if Instant::now() > deadline || !s.alive.load(Ordering::SeqCst) {
                self.set_status(log_idx, "timed out".into());
                return (trim_echo(&text, &tag, cmd), None, false);
            }
            tokio::time::sleep(Duration::from_millis(80)).await;
        }
    }

    /// Poll until `pattern` shows up in output produced after now.
    pub async fn wait_for(&self, s: &Arc<Session>, pattern: &str, timeout: Duration) -> (bool, String) {
        let start = s.raw.lock().unwrap().total();
        let deadline = Instant::now() + timeout;
        loop {
            let (bytes, _) = s.raw.lock().unwrap().since(start);
            let text = clean(&bytes);
            if text.contains(pattern) {
                return (true, text);
            }
            if Instant::now() > deadline || !s.alive.load(Ordering::SeqCst) {
                return (false, text);
            }
            tokio::time::sleep(Duration::from_millis(80)).await;
        }
    }
}

/// Strip ANSI sequences and carriage returns.
pub fn clean(bytes: &[u8]) -> String {
    let stripped = strip_ansi_escapes::strip(bytes);
    String::from_utf8_lossy(&stripped).replace("\r\n", "\n").replace('\r', "")
}

/// Find the resolved marker `__TS_END_<tag>_<code>__`; returns text before it and the code.
fn find_marker(text: &str, needle: &str) -> Option<(String, Option<i32>)> {
    let mut from = 0;
    while let Some(i) = text[from..].find(needle) {
        let at = from + i;
        let rest = &text[at + needle.len()..];
        let digits: String = rest.chars().take_while(|c| c.is_ascii_digit() || *c == '-').collect();
        // The echoed command line contains "%d", so only a numeric code counts.
        if !digits.is_empty() && rest[digits.len()..].starts_with("__") {
            return Some((text[..at].to_string(), digits.parse().ok()));
        }
        from = at + needle.len();
    }
    None
}

/// Remove the terminal echo of our own input: the first line (the command as typed)
/// and the printf marker line (which may carry a prompt prefix).
fn trim_echo(text: &str, tag: &str, cmd: &str) -> String {
    let first_cmd_line = cmd.lines().next().unwrap_or("").trim();
    let mut dropped_cmd = first_cmd_line.is_empty();
    let kept: Vec<&str> = text
        .lines()
        .filter(|l| {
            if l.contains(tag) && l.contains("%d__") {
                return false;
            }
            if !dropped_cmd && l.contains(first_cmd_line) {
                dropped_cmd = true;
                return false;
            }
            true
        })
        .collect();
    kept.join("\n").trim_matches('\n').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marker_ignores_echoed_printf_and_reads_exit_code() {
        let text = "$ printf '\\n__TS_END_%s_%d__\\n' abc123 $?\nout\n__TS_END_abc123_3__\n";
        let (before, code) = find_marker(text, "__TS_END_abc123_").expect("marker");
        assert_eq!(code, Some(3));
        assert!(before.contains("out"));
        assert!(find_marker("echo __TS_END_abc123_%d__", "__TS_END_abc123_").is_none());
    }

    #[test]
    fn trim_echo_drops_command_and_marker_lines() {
        let text = "bash$ echo hi\nhi\nbash$  printf '\\n__TS_END_%s_%d__\\n' abc $?\n";
        assert_eq!(trim_echo(text, "abc", "echo hi"), "hi");
    }

    #[test]
    fn raw_log_returns_data_since_offset() {
        let mut r = RawLog::default();
        r.push(b"hello ");
        r.push(b"world");
        let (d, next) = r.since(6);
        assert_eq!(d, b"world");
        assert_eq!(next, 11);
    }
}
