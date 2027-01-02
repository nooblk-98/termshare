//! Session hub: owns PTY sessions (ssh.exe or a local shell) that are shared
//! between the human (GUI) and AI agents (MCP). Every session keeps a vt100
//! screen model plus a raw output log so both sides see the same shell.

use crate::connection::Conn;
use crate::reuse::{self, HOLD, InputState};
use crate::safety::Class;
use crate::library::{Id, Origin};
use crate::profiles::{self, Profile, Verdict};
use crate::settings::{self, SavedSession, Settings};
use portable_pty::{Child, CommandBuilder, MasterPty, PtySize, native_pty_system};
use std::collections::{HashMap, HashSet, VecDeque};
use std::io::{Read, Write};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

pub const SCROLLBACK: usize = 5000;
const RAW_CAP: usize = 4 * 1024 * 1024;
/// Number of the escape code that marks a command typed by an agent. The page reads it.
const MARK_OSC: u32 = 7717;
/// Oldest activity entries are dropped when the list grows past this.
const MAX_ACTIVITY: usize = 5000;

fn nz(v: u16) -> std::num::NonZeroU16 {
    std::num::NonZeroU16::new(v.max(1)).unwrap()
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    Ai,
    System,
}

#[derive(Clone)]
pub struct LogEntry {
    /// Stable id, so status updates still find the entry after old ones are dropped.
    pub id: u64,
    pub source: Source,
    pub agent: String,
    pub session: u32,
    pub text: String,
    pub time: String,
    pub status: Option<String>,
}

/// One MCP client session (keyed by its `Mcp-Session-Id`). Kept small and
/// human-facing: name, times, call count, sessions it touched, paused flag.
#[derive(Clone, Debug)]
pub struct ClientInfo {
    pub name: String,
    pub first_seen: Instant,
    pub last_seen: Instant,
    pub last_seen_text: String,
    pub calls: u64,
    pub sessions: Vec<u32>,
    pub paused: bool,
    /// It came in over the internet, through the remote access tunnel.
    pub remote: bool,
}

/// Agents never say goodbye reliably, so one that was silent this long is
/// counted as idle, not live.
pub const CLIENT_IDLE: Duration = Duration::from_secs(10 * 60);

impl ClientInfo {
    pub fn is_idle(&self) -> bool {
        self.last_seen.elapsed() >= CLIENT_IDLE
    }

    pub fn new(name: &str) -> Self {
        let now = Instant::now();
        let text = chrono::Local::now().format("%H:%M:%S").to_string();
        ClientInfo {
            name: name.to_string(),
            first_seen: now,
            last_seen: now,
            last_seen_text: text,
            calls: 0,
            sessions: vec![],
            paused: false,
            remote: false,
        }
    }

    pub fn record_call(&mut self, session: Option<u32>) {
        self.calls = self.calls.saturating_add(1);
        self.last_seen = Instant::now();
        self.last_seen_text = chrono::Local::now().format("%H:%M:%S").to_string();
        if let Some(id) = session
            && !self.sessions.contains(&id)
        {
            self.sessions.push(id);
            self.sessions.sort_unstable();
        }
    }
}

/// What the MCP server should do with an incoming `Mcp-Session-Id`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClientAccess {
    Active { name: String, paused: bool, remote: bool },
    Revoked,
    Unknown,
}

/// An agent command currently running on a session (drives the tab's running
/// indicator and Stop button).
#[derive(Clone, Debug)]
pub struct RunningCmd {
    pub agent: String,
    pub cmd: String,
    pub started: Instant,
    pub stopped_at: Option<Instant>,
}

/// One per-session AI mode. Mapping onto the existing flags:
///   Private      => shared=false, read_only=false, manual_enter=false
///   Read-only    => shared=true,  read_only=true,  manual_enter=false
///   Type-only    => shared=true,  read_only=false, manual_enter=true
///   Auto         => shared=true,  read_only=false, manual_enter=false (commands and input never ask)
///   Unrestricted => Auto plus unrestricted=true (closing and new connections never ask either)
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessionMode {
    Private,
    ReadOnly,
    TypeOnly,
    Auto,
    Unrestricted,
}

impl SessionMode {
    /// The most restrictive flag wins, so a stale flag never widens access.
    pub fn from_flags(shared: bool, read_only: bool, manual_enter: bool, unrestricted: bool) -> SessionMode {
        if !shared {
            SessionMode::Private
        } else if read_only {
            SessionMode::ReadOnly
        } else if manual_enter {
            SessionMode::TypeOnly
        } else if unrestricted {
            SessionMode::Unrestricted
        } else {
            SessionMode::Auto
        }
    }

    /// Returns `(shared, read_only, manual_enter, unrestricted)`.
    pub fn flags(self) -> (bool, bool, bool, bool) {
        match self {
            SessionMode::Private => (false, false, false, false),
            SessionMode::ReadOnly => (true, true, false, false),
            SessionMode::TypeOnly => (true, false, true, false),
            SessionMode::Auto => (true, false, false, false),
            SessionMode::Unrestricted => (true, false, false, true),
        }
    }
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
    pub     fn since(&self, offset: u64) -> (Vec<u8>, u64) {
        let from = offset.saturating_sub(self.start) as usize;
        let from = from.min(self.buf.len());
        (self.buf[from..].to_vec(), self.total())
    }
    /// Same as `since`, but return at most `max` bytes. The next cursor only
    /// moves past the bytes that were returned.
    pub fn since_capped(&self, offset: u64, max: usize) -> (Vec<u8>, u64) {
        let from = (offset.saturating_sub(self.start) as usize).min(self.buf.len());
        let end = from.saturating_add(max).min(self.buf.len());
        (self.buf[from..end].to_vec(), self.start + end as u64)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Shell {
    Posix,
    PowerShell,
}

pub const HOOK_NONE: u8 = 0;
pub const HOOK_INSTALLING: u8 = 1;
pub const HOOK_READY: u8 = 2;
pub const HOOK_LEGACY: u8 = 3;

#[derive(Clone, Copy, Debug)]
pub struct PromptEvent {
    /// Absolute raw offset where the OSC 133;D marker starts.
    pub at: u64,
    pub code: i32,
}

/// Rows of the terminal (absolute, including scrollback) touched by an AI command.
#[derive(Clone)]
#[allow(dead_code)]
pub struct Mark {
    pub start: usize,
    pub end: usize,
    pub agent: String,
}

/// What the activity log does not say about one of its entries.
#[derive(Clone)]
pub struct Detail {
    /// Id of the log entry.
    pub entry: u64,
    /// Agent that ran the command, or that the user's answer was for.
    pub agent: String,
    /// The end of what the command printed.
    pub output: String,
}

/// Details kept for each session, and how much output each one holds.
const MAX_DETAILS: usize = 80;
const DETAIL_OUTPUT: usize = 3000;

/// Which agent works in a session, so another one does not walk into it.
#[derive(Default)]
struct Holder {
    /// `Mcp-Session-Id` of the agent that used the session last, and when.
    current: Option<(String, Instant)>,
    /// Earlier agents that have not been told yet that someone else took over.
    displaced: HashSet<String>,
}

impl Holder {
    fn free_for(&self, client: &str) -> bool {
        self.current.as_ref().is_none_or(|(c, at)| c == client || at.elapsed() >= HOLD)
    }

    fn take(&mut self, client: &str) {
        if let Some((old, _)) = self.current.replace((client.to_string(), Instant::now()))
            && old != client
        {
            self.displaced.insert(old);
        }
        self.displaced.remove(client);
    }
}

struct Io {
    writer: Box<dyn Write + Send>,
    master: Box<dyn MasterPty + Send>,
    child: Box<dyn Child + Send + Sync>,
}

/// Who let an agent's request through or stopped it, for the activity log.
#[derive(serde::Serialize, serde::Deserialize, Clone, Debug, PartialEq)]
pub struct Decided {
    pub allowed: bool,
    pub by_user: bool,
    /// Empty when no profile was asked.
    pub profile: String,
    pub rule: Option<String>,
    pub agent: String,
}

/// asciicast v2 writer (output only, so typed passwords are never recorded).
struct Recorder {
    path: std::path::PathBuf,
    file: std::fs::File,
    t0: Instant,
}

impl Recorder {
    fn open(id: u32, title: &str, cols: u16, rows: u16) -> Option<Recorder> {
        let dir = recordings_dir();
        std::fs::create_dir_all(&dir).ok()?;
        let safe: String = title.chars().map(|c| if c.is_alphanumeric() { c } else { '_' }).take(30).collect();
        let name = format!("{}-{}-{}.cast", chrono::Local::now().format("%Y%m%d-%H%M%S"), id, safe);
        let path = dir.join(name);
        // A name taken a moment ago is left alone; the next output tries again.
        let mut file = std::fs::OpenOptions::new().write(true).create_new(true).open(&path).ok()?;
        let header = serde_json::json!({
            "version": 2, "width": cols, "height": rows,
            "timestamp": chrono::Utc::now().timestamp(), "title": title,
            "env": { "TERM": "xterm-256color" }
        });
        writeln!(file, "{header}").ok()?;
        Some(Recorder { path, file, t0: Instant::now() })
    }

    fn output(&mut self, data: &[u8]) {
        let ev = serde_json::json!([self.t0.elapsed().as_secs_f64(), "o", String::from_utf8_lossy(data)]);
        let _ = writeln!(self.file, "{ev}");
    }
}

pub fn recordings_dir() -> std::path::PathBuf {
    settings::data_dir().join("recordings")
}

pub struct Session {
    pub id: u32,
    /// Random join code the user pastes to an AI so it can attach to exactly this session.
    pub code: String,
    pub title: Mutex<String>,
    /// Library host and credential. Saving a password can add them later.
    link: Mutex<(Option<Id>, Option<Id>)>,
    /// Name of the permission profile agents work under. The flags below follow it.
    profile: Mutex<String>,
    /// Agents cannot read output from before this raw offset. `None` = they see everything.
    pub hidden_before: Mutex<Option<u64>>,
    /// Agent access ends at this time. `None` = until the user ends it.
    pub access_until: Mutex<Option<Instant>>,
    pub ssh_args: Option<String>,
    pub shell: Shell,
    /// Visible to / controllable by AI agents over MCP. Manual sessions start private.
    /// The local shell the user chose, if not the usual one.
    pub local: Option<String>,
    pub shared: AtomicBool,
    /// AI may read but not type.
    pub read_only: AtomicBool,
    /// Shared because remote access is on, so it turns private again when that ends.
    auto_shared: AtomicBool,
    /// Exact commands the user chose "Allow for this session" for.
    pub allowed: Mutex<HashSet<String>>,
    /// What agents typed since the last Enter, so a command sent in pieces is judged whole.
    agent_line: Mutex<String>,
    pub ai_waiting: AtomicBool,
    /// Per-session "type only: the human presses Enter" flag (seeded from the
    /// global default setting when a session opens).
    pub manual_enter: AtomicBool,
    /// Never ask for approval, not even to close the session or open another one.
    pub unrestricted: AtomicBool,
    /// True while an agent is actively typing into this session.
    pub ai_typing: AtomicBool,
    pub typing_agent: Mutex<String>,
    /// Agent command currently running in this session, if any.
    pub running: Mutex<Option<RunningCmd>>,
    pub closed: AtomicBool,
    pub hook: AtomicU8,
    pub parser: Mutex<vt100::Parser>,
    pub raw: Mutex<RawLog>,
    /// Total bytes of output so far, for readers that wait for more.
    pub written: tokio::sync::watch::Sender<u64>,
    /// Output up to here was on screen once, so the terminal answered what it asks.
    pub drawn: AtomicU64,
    pub alive: AtomicBool,
    pub marks: Mutex<Vec<Mark>>,
    pub details: Mutex<VecDeque<Detail>>,
    events: Mutex<Vec<PromptEvent>>,
    io: Mutex<Option<Io>>,
    size: Mutex<(u16, u16)>,
    last_human: Mutex<Instant>,
    /// When Enter was pressed last, until the prompt comes back.
    entered: Mutex<Option<Instant>>,
    input: Mutex<InputState>,
    holder: Mutex<Holder>,
    /// Held while an agent command runs, so two agents cannot mix their input.
    pub run_lock: tokio::sync::Mutex<()>,
    born: Mutex<Instant>,
    recorder: Mutex<Option<Recorder>>,
    /// `None` for a local shell.
    pub conn: Option<Mutex<Conn>>,
    /// Recording was on when this session started.
    record: AtomicBool,
    /// The decision for the next activity line with this text.
    decided: Mutex<Option<(String, Decided)>>,
    /// The user answered the last question about this session.
    pub asked: AtomicBool,
}

impl Session {
    pub fn name(&self) -> String {
        self.title.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Keep a decision for the log line of what it is about.
    pub fn decide(&self, event: String, decided: Decided) {
        *self.decided.lock().unwrap_or_else(|e| e.into_inner()) = Some((event, decided));
    }

    pub fn host(&self) -> Option<Id> {
        self.link.lock().unwrap_or_else(|e| e.into_inner()).0
    }

    pub fn credential(&self) -> Option<Id> {
        self.link.lock().unwrap_or_else(|e| e.into_inner()).1
    }

    pub fn link_to(&self, host: Id, credential: Id) {
        *self.link.lock().unwrap_or_else(|e| e.into_inner()) = (Some(host), Some(credential));
    }

    /// Typed input (AI side and internal use).
    pub fn write(&self, data: &[u8]) {
        let offset = self.raw.lock().unwrap_or_else(|e| e.into_inner()).total();
        self.input.lock().unwrap_or_else(|e| e.into_inner()).note(data, offset);
        if data.contains(&b'\r') {
            *self.entered.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
        }
        self.write_reply(data);
    }

    /// Bytes the terminal itself answers with; nobody typed them.
    pub fn write_reply(&self, data: &[u8]) {
        if let Some(io) = self.io.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            let _ = io.writer.write_all(data);
            let _ = io.writer.flush();
        }
    }

    /// Keystrokes typed by the human: also marks "the human is typing".
    pub fn write_human(&self, data: &[u8]) {
        *self.last_human.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
        self.human_typed(data);
        self.write(data);
    }

    /// Typed for an agent: never while ssh is signing in, as it would answer its questions.
    fn write_agent(&self, data: &[u8]) -> bool {
        let ok = !self.signing_in();
        if ok {
            self.write(data);
        }
        ok
    }

    pub fn resize(&self, cols: u16, rows: u16) {
        let mut size = self.size.lock().unwrap_or_else(|e| e.into_inner());
        if *size == (cols, rows) || cols < 2 || rows < 2 {
            return;
        }
        *size = (cols, rows);
        self.resized();
        if let Some(io) = self.io.lock().unwrap_or_else(|e| e.into_inner()).as_ref() {
            let _ = io.master.resize(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 });
        }
        self.parser.lock().unwrap_or_else(|e| e.into_inner()).screen_mut().set_size(nz(rows), nz(cols));
    }

    pub fn kill(&self) {
        if let Some(io) = self.io.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
            let _ = io.child.kill();
        }
        self.alive.store(false, Ordering::SeqCst);
    }

    /// Visible screen as plain text (trailing blanks trimmed).
    pub fn screen_text(&self) -> String {
        let p = self.parser.lock().unwrap_or_else(|e| e.into_inner());
        describe_screen(p.screen(), self.alive.load(Ordering::SeqCst))
    }

    /// Absolute row of the cursor (scrollback length + visible row).
    pub fn abs_cursor(&self) -> usize {
        let mut p = self.parser.lock().unwrap_or_else(|e| e.into_inner());
        p.screen_mut().set_scrollback(usize::MAX);
        let len = p.screen().scrollback();
        p.screen_mut().set_scrollback(0);
        len + p.screen().cursor_position().0 as usize
    }

    /// Store output and tell the readers. Returns the offset it starts at.
    fn push_output(&self, data: &[u8]) -> u64 {
        let mut raw = self.raw.lock().unwrap_or_else(|e| e.into_inner());
        let at = raw.total();
        raw.push(data);
        let total = raw.total();
        drop(raw);
        self.written.send_replace(total);
        at
    }

    pub(crate) fn feed_local(&self, text: &str) {
        self.push_output(text.as_bytes());
        self.parser.lock().unwrap_or_else(|e| e.into_inner()).process(text.as_bytes());
    }

    /// Text of the line the cursor is on (usually the prompt).
    pub fn cursor_line(&self) -> String {
        let p = self.parser.lock().unwrap_or_else(|e| e.into_inner());
        let s = p.screen();
        let row = s.cursor_position().0 as usize;
        s.rows(0, s.size().1.get()).nth(row).unwrap_or_default().trim_end().to_string()
    }

    /// Nothing runs here: the session's own shell waits at an empty prompt.
    pub fn is_idle(&self) -> bool {
        if !self.alive.load(Ordering::SeqCst) || self.run_lock.try_lock().is_err() || self.is_typing() || self.signing_in() {
            return false;
        }
        let line = self.cursor_line();
        let last = self.events.lock().unwrap_or_else(|e| e.into_inner()).last().map(|e| e.at);
        let input = *self.input.lock().unwrap_or_else(|e| e.into_inner());
        // A chosen Linux shell shows its prompt the way a server does.
        reuse::at_prompt(self.shell, self.ssh_args.is_some() || self.local.is_some(), self.hook.load(Ordering::SeqCst), input, last, &line)
    }

    /// Take the session for `client` unless another agent used it recently.
    fn claim(&self, client: &str) -> bool {
        let mut h = self.holder.lock().unwrap_or_else(|e| e.into_inner());
        let free = h.free_for(client);
        if free {
            h.take(client);
        }
        free
    }

    /// Note that `client` works here now.
    pub fn hold(&self, client: &str) {
        self.holder.lock().unwrap_or_else(|e| e.into_inner()).take(client);
    }

    pub fn held_by(&self, client: &str) -> bool {
        self.holder.lock().unwrap_or_else(|e| e.into_inner()).current.as_ref().is_some_and(|(c, _)| c == client)
    }

    pub fn free_for(&self, client: &str) -> bool {
        self.holder.lock().unwrap_or_else(|e| e.into_inner()).free_for(client)
    }

    /// True once for an agent whose session was taken over by another agent.
    pub fn take_displaced(&self, client: &str) -> bool {
        self.holder.lock().unwrap_or_else(|e| e.into_inner()).displaced.remove(client)
    }

    pub fn is_typing(&self) -> bool {
        self.last_human.lock().unwrap_or_else(|e| e.into_inner()).elapsed() < Duration::from_millis(700)
    }

    pub fn mode(&self) -> SessionMode {
        SessionMode::from_flags(
            self.shared.load(Ordering::SeqCst),
            self.read_only.load(Ordering::SeqCst),
            self.manual_enter.load(Ordering::SeqCst),
            self.unrestricted.load(Ordering::SeqCst),
        )
    }

    pub fn profile_name(&self) -> String {
        self.profile.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Put the session under a permission profile. Approvals given under the old one end.
    pub fn set_profile(&self, p: &Profile) {
        self.put_under(p, p.actions.earlier_output == Verdict::Allow);
    }

    /// The rules of the session's own profile were edited. Output an agent could not
    /// see stays hidden: only choosing so for this session shows it.
    pub fn profile_edited(&self, p: &Profile) {
        let seen = self.hidden_before.lock().unwrap_or_else(|e| e.into_inner()).is_none();
        self.put_under(p, seen && p.actions.earlier_output == Verdict::Allow);
    }

    /// `earlier`: agents may read what was on screen before they got access.
    pub fn put_under(&self, p: &Profile, earlier: bool) {
        self.auto_shared.store(false, Ordering::SeqCst);
        let was_private = self.mode() == SessionMode::Private;
        let mode = match p.name.as_str() {
            profiles::PRIVATE => SessionMode::Private,
            profiles::READ_ONLY => SessionMode::ReadOnly,
            profiles::UNRESTRICTED => SessionMode::Unrestricted,
            _ if p.hand_off => SessionMode::TypeOnly,
            _ => SessionMode::Auto,
        };
        let (shared, read_only, manual_enter, unrestricted) = mode.flags();
        {
            let mut hidden = self.hidden_before.lock().unwrap_or_else(|e| e.into_inner());
            if earlier {
                *hidden = None;
            } else if was_private || hidden.is_none() {
                *hidden = Some(self.raw.lock().unwrap_or_else(|e| e.into_inner()).total());
            }
        }
        *self.profile.lock().unwrap_or_else(|e| e.into_inner()) = p.name.clone();
        self.unrestricted.store(unrestricted, Ordering::SeqCst);
        self.shared.store(shared, Ordering::SeqCst);
        self.read_only.store(read_only, Ordering::SeqCst);
        self.manual_enter.store(manual_enter, Ordering::SeqCst);
        self.allowed.lock().unwrap_or_else(|e| e.into_inner()).clear();
        if mode == SessionMode::Private {
            *self.access_until.lock().unwrap_or_else(|e| e.into_inner()) = None;
        }
    }

    /// Agents read only what comes from now on.
    pub fn hide_earlier(&self) {
        *self.hidden_before.lock().unwrap_or_else(|e| e.into_inner()) = Some(self.raw.lock().unwrap_or_else(|e| e.into_inner()).total());
    }

    /// Keep what a log entry does not say, for the Agent view.
    pub fn note_detail(&self, entry: u64, agent: &str, output: &str) {
        let skip = output.chars().count().saturating_sub(DETAIL_OUTPUT);
        let mut d = self.details.lock().unwrap_or_else(|e| e.into_inner());
        if d.len() >= MAX_DETAILS {
            d.pop_front();
        }
        d.push_back(Detail { entry, agent: agent.to_string(), output: output.chars().skip(skip).collect() });
    }

    /// Time left until agent access ends by itself.
    pub fn access_left(&self) -> Option<Duration> {
        self.access_until.lock().unwrap_or_else(|e| e.into_inner()).map(|t| t.saturating_duration_since(Instant::now()))
    }

    /// The screen as an agent may see it: without anything from before it got access.
    pub fn agent_screen_text(&self) -> String {
        let Some(from) = *self.hidden_before.lock().unwrap_or_else(|e| e.into_inner()) else {
            return self.screen_text();
        };
        let (bytes, _) = self.raw.lock().unwrap_or_else(|e| e.into_inner()).since(from);
        let (cols, rows) = *self.size.lock().unwrap_or_else(|e| e.into_inner());
        let mut p = vt100::Parser::new(nz(rows), nz(cols), 0);
        p.process(&bytes);
        describe_screen(p.screen(), self.alive.load(Ordering::SeqCst))
    }

    pub fn running(&self) -> Option<RunningCmd> {
        self.running.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// When the process behind the session started.
    pub fn started(&self) -> Instant {
        *self.born.lock().unwrap_or_else(|e| e.into_inner())
    }
}

fn describe_screen(s: &vt100::Screen, alive: bool) -> String {
    let (row, col) = s.cursor_position();
    let state = if alive { "alive" } else { "exited" };
    format!("{}\n--- cursor: row {row}, col {col} | {state} ---", s.contents().trim_end())
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Decision {
    Once,
    /// This exact command may run again in this session without asking.
    Session,
    /// Run this text instead of what the agent sent.
    Edited(String),
    Deny,
}

/// What an agent wants to do in a session, as far as its profile is concerned.
pub enum Request<'a> {
    Run(&'a str),
    Type(&'a str),
    Close,
}

/// A profile's answer to a request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ruling {
    pub verdict: Verdict,
    /// Profile that decided, and its rule pattern when one matched.
    pub profile: String,
    pub rule: Option<String>,
}

/// Something that waits for the user's answer.
pub struct Ask {
    pub session: Option<u32>,
    pub what: String,
    pub class: Class,
    pub ruling: Option<Ruling>,
    /// The user may change the text before it runs.
    pub editable: bool,
    /// Asked over the internet: nothing may answer it but the user.
    pub remote: bool,
}

pub struct Pending {
    pub id: u32,
    pub session: Option<u32>,
    pub agent: String,
    pub what: String,
    pub class: Class,
    pub ruling: Option<Ruling>,
    pub editable: bool,
    pub remote: bool,
    pub since: Instant,
    tx: Option<oneshot::Sender<Decision>>,
}

/// How to open a session.
pub struct Opening {
    /// Passed to the system ssh client. `None` starts a local shell.
    pub ssh_args: Option<String>,
    pub title: Option<String>,
    pub host: Option<Id>,
    pub credential: Option<Id>,
    /// Permission profile name.
    pub profile: String,
    /// Which local shell. `None` is the usual one.
    pub local: Option<String>,
}

pub struct RunResult {
    pub output: String,
    pub code: Option<i32>,
    pub done: bool,
    /// The human pressed Stop (Ctrl-C was sent) while this command ran.
    pub stopped: bool,
}

pub struct Hub {
    sessions: Mutex<Vec<Arc<Session>>>,
    next_id: AtomicU32,
    pub require_approval: AtomicBool,
    /// Manual mode: AI text is typed but Enter is left to the human.
    pub manual_enter: AtomicBool,
    /// Kill switch: while set, every AI tool call is refused.
    pub paused: AtomicBool,
    pub secrets: crate::secrets::Secrets,
    pub pending: Mutex<Vec<Pending>>,
    pub activity: Mutex<Vec<LogEntry>>,
    /// Signalled after every change, so the window can read the new state.
    pub changed: tokio::sync::Notify,
    pub mcp_status: Mutex<String>,
    pub settings: Mutex<Settings>,
    /// MCP client sessions: Mcp-Session-Id -> client info.
    pub clients: Mutex<HashMap<String, ClientInfo>>,
    /// Revoked Mcp-Session-Ids: refused until the client re-initializes.
    pub revoked_clients: Mutex<HashSet<String>>,
    /// Current MCP bearer token (rotatable from the connect wizard).
    pub token: Mutex<String>,
    /// Token of agents that come over the internet. `None` while remote access is off.
    pub remote_token: Mutex<Option<String>>,
    /// The tunnel that makes this PC reachable for them.
    pub tunnel: crate::tunnel::Tunnel,
    pub quit_requested: AtomicBool,
    pub window_focused: AtomicBool,
    /// True when the app was started with `--no-approval`.
    pub no_approval_flag: AtomicBool,
    /// Goes up with every saved change to the settings.
    pub settings_version: AtomicU64,
    /// Goes up with every new line in the activity log and every change to one.
    pub log_version: AtomicU64,
    next_log_id: AtomicU64,
    next_approval: AtomicU32,
    /// The list of open sessions is not saved now: they are being opened again, or the app is closing.
    restoring: AtomicBool,
    /// The ssh client. Debug builds may name another one in TERMSHARE_SSH, for tests.
    pub ssh_program: String,
    /// Runs ssh on Windows so that what it reports can be read. It sits next to termshare.
    pub ssh_helper: Option<std::path::PathBuf>,
    pub notify: crate::notify::Notifier,
}

impl Hub {
    pub fn new(settings: Settings, token: String) -> Arc<Hub> {
        Arc::new(Hub {
            sessions: Mutex::new(vec![]),
            next_id: AtomicU32::new(1),
            require_approval: AtomicBool::new(settings.require_approval),
            manual_enter: AtomicBool::new(settings.manual_enter),
            paused: AtomicBool::new(false),
            secrets: Default::default(),
            pending: Mutex::new(vec![]),
            activity: Mutex::new(vec![]),
            changed: tokio::sync::Notify::new(),
            mcp_status: Mutex::new("starting".into()),
            settings: Mutex::new(settings),
            clients: Mutex::new(HashMap::new()),
            revoked_clients: Mutex::new(HashSet::new()),
            token: Mutex::new(token),
            remote_token: Mutex::new(None),
            tunnel: Default::default(),
            quit_requested: AtomicBool::new(false),
            window_focused: AtomicBool::new(true),
            no_approval_flag: AtomicBool::new(false),
            settings_version: AtomicU64::new(0),
            log_version: AtomicU64::new(0),
            next_log_id: AtomicU64::new(1),
            next_approval: AtomicU32::new(1),
            restoring: AtomicBool::new(false),
            ssh_program: std::env::var("TERMSHARE_SSH").ok().filter(|p| cfg!(debug_assertions) && !p.is_empty()).unwrap_or_else(|| "ssh".into()),
            ssh_helper: std::env::current_exe().ok().map(|exe| exe.with_file_name("termshare-ssh.exe")).filter(|p| cfg!(windows) && p.is_file()),
            notify: Default::default(),
        })
    }

    // ---------- connected MCP clients ----------

    pub fn client_connected(&self, sid: &str, name: &str, remote: bool) {
        let mut clients = self.clients.lock().unwrap_or_else(|e| e.into_inner());
        if clients.len() >= 200
            && let Some(oldest) = clients.iter().min_by_key(|(_, c)| c.last_seen).map(|(k, _)| k.clone())
        {
            clients.remove(&oldest);
        }
        clients.insert(sid.to_string(), ClientInfo { remote, ..ClientInfo::new(name) });
        drop(clients);
        self.revoked_clients.lock().unwrap_or_else(|e| e.into_inner()).remove(sid);
        self.wake();
    }

    /// Look up an incoming session id, recording the request as client activity.
    pub fn client_request(&self, sid: &str, session: Option<u32>) -> ClientAccess {
        if sid.is_empty() {
            return ClientAccess::Unknown;
        }
        if self.revoked_clients.lock().unwrap_or_else(|e| e.into_inner()).contains(sid) {
            return ClientAccess::Revoked;
        }
        let access = {
            let mut clients = self.clients.lock().unwrap_or_else(|e| e.into_inner());
            match clients.get_mut(sid) {
                Some(info) => {
                    info.record_call(session);
                    ClientAccess::Active { name: info.name.clone(), paused: info.paused, remote: info.remote }
                }
                None => ClientAccess::Unknown,
            }
        };
        if matches!(access, ClientAccess::Active { .. }) {
            self.wake();
        }
        access
    }

    /// Pause or resume every agent at once.
    pub fn set_paused(&self, on: bool) {
        if self.paused.swap(on, Ordering::SeqCst) != on {
            self.log(Source::System, "you", 0, if on { "paused AI access" } else { "resumed AI access" });
        }
    }

    pub fn set_client_paused(&self, sid: &str, paused: bool) -> bool {
        let changed = {
            let mut clients = self.clients.lock().unwrap_or_else(|e| e.into_inner());
            match clients.get_mut(sid) {
                Some(info) => {
                    info.paused = paused;
                    true
                }
                None => false,
            }
        };
        if changed {
            self.wake();
        }
        changed
    }

    /// Disconnect/revoke a client session id. The id is refused (404) until the
    /// client re-initializes and gets a fresh Mcp-Session-Id.
    pub fn revoke_client(&self, sid: &str) -> bool {
        let removed = self.clients.lock().unwrap_or_else(|e| e.into_inner()).remove(sid).is_some();
        self.revoked_clients.lock().unwrap_or_else(|e| e.into_inner()).insert(sid.to_string());
        self.wake();
        removed
    }

    /// The client closed its connection on its own.
    pub fn client_gone(&self, sid: &str) -> bool {
        let removed = self.clients.lock().unwrap_or_else(|e| e.into_inner()).remove(sid).is_some();
        self.wake();
        removed
    }

    pub fn client_snapshot(&self) -> Vec<(String, ClientInfo)> {
        let mut v: Vec<_> = self.clients.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|(k, c)| (k.clone(), c.clone())).collect();
        v.sort_by_key(|(_, c)| c.first_seen);
        v
    }

    /// Rotate the MCP token: write the token file, update server auth, and clear
    /// live client sessions (old tokens are refused immediately).
    pub fn rotate_token(&self) -> std::io::Result<()> {
        let t = crate::mcp::new_token();
        // Saved first: a token that cannot be kept would be lost at the next start.
        crate::mcp::save_token(&t)?;
        *self.token.lock().unwrap_or_else(|e| e.into_inner()) = t;
        self.clients.lock().unwrap_or_else(|e| e.into_inner()).clear();
        self.revoked_clients.lock().unwrap_or_else(|e| e.into_inner()).clear();
        self.wake();
        Ok(())
    }

    /// Stop the agent command running on a session: send Ctrl-C and log it.
    pub fn stop_agent(&self, s: &Arc<Session>) -> bool {
        let Some(run) = s.running() else { return false };
        if let Some(r) = s.running.lock().unwrap_or_else(|e| e.into_inner()).as_mut()
            && r.stopped_at.is_none()
        {
            r.stopped_at = Some(Instant::now());
        }
        s.write(b"\x03");
        let cmd = run.cmd.lines().next().unwrap_or("").chars().take(80).collect::<String>();
        self.log(Source::System, "you", s.id, format!("stopped {} (Ctrl-C): {cmd}", run.agent));
        true
    }

    pub fn wake(&self) {
        self.changed.notify_one();
    }

    // ---------- settings ----------

    pub fn update_settings(&self, f: impl FnOnce(&mut Settings)) {
        let mut s = self.settings.lock().unwrap_or_else(|e| e.into_inner());
        f(&mut s);
        s.save();
        drop(s);
        self.settings_version.fetch_add(1, Ordering::SeqCst);
        self.wake();
    }

    // ---------- activity + audit ----------

    pub fn log(&self, source: Source, agent: &str, session: u32, text: impl Into<String>) -> u64 {
        let text = text.into();
        let decided = self.get(session).and_then(|s| s.decided.lock().unwrap_or_else(|e| e.into_inner()).take_if(|(event, _)| *event == text)).map(|(_, d)| d);
        self.log_decided(source, agent, session, text, decided)
    }

    fn log_decided(&self, source: Source, agent: &str, session: u32, text: String, decided: Option<Decided>) -> u64 {
        // The activity screen still names the session after it is closed.
        let place = self.get(session).map(|s| s.name());
        let time = chrono::Local::now().format("%H:%M:%S").to_string();
        let idx = {
            let mut a = self.activity.lock().unwrap_or_else(|e| e.into_inner());
            let id = self.next_log_id.fetch_add(1, Ordering::SeqCst);
            if a.len() >= MAX_ACTIVITY {
                let drop_n = a.len() - MAX_ACTIVITY / 2;
                a.drain(..drop_n);
            }
            a.push(LogEntry { id, source, agent: agent.to_string(), session, text: text.clone(), time, status: None });
            id
        };
        audit(serde_json::json!({
            "ts": chrono::Local::now().to_rfc3339(), "id": idx, "who": agent, "session": session, "place": place.unwrap_or_default(), "event": text, "decided": decided
        }));
        self.log_version.fetch_add(1, Ordering::SeqCst);
        self.wake();
        idx
    }

    pub fn set_status(&self, id: u64, status: String) {
        if let Some(e) = self.activity.lock().unwrap_or_else(|e| e.into_inner()).iter_mut().find(|e| e.id == id) {
            e.status = Some(status.clone());
        }
        audit(serde_json::json!({ "ts": chrono::Local::now().to_rfc3339(), "id": id, "result": status }));
        self.log_version.fetch_add(1, Ordering::SeqCst);
        self.wake();
    }

    // ---------- sessions ----------

    pub fn sessions(&self) -> Vec<Arc<Session>> {
        self.sessions.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn get(&self, id: u32) -> Option<Arc<Session>> {
        self.sessions.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|s| s.id == id).cloned()
    }

    /// Find a session by its join code (case-insensitive, dashes/spaces ignored).
    pub fn by_code(&self, code: &str) -> Option<Arc<Session>> {
        let want: String = code.chars().filter(|c| c.is_ascii_alphanumeric()).collect::<String>().to_uppercase();
        if want.len() < 4 {
            return None;
        }
        self.sessions.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|s| s.code == want).cloned()
    }

    /// Session lookup for AI agents: only sessions the user has shared.
    pub fn get_shared(&self, id: u32) -> Option<Arc<Session>> {
        self.end_expired_access();
        self.get(id).filter(|s| s.shared.load(Ordering::SeqCst))
    }

    /// Make sessions private again whose agent access ran out. Returns their ids.
    pub fn end_expired_access(&self) -> Vec<u32> {
        let Some(private) = profiles::built_in(profiles::PRIVATE) else { return vec![] };
        let over: Vec<_> = self.sessions().into_iter().filter(|s| s.access_left() == Some(Duration::ZERO)).collect();
        for s in &over {
            s.set_profile(&private);
            self.drop_waiting(s.id);
            self.log(Source::System, "system", s.id, "agent access ended: the time you set is over");
        }
        over.iter().map(|s| s.id).collect()
    }

    /// The rules of a profile by name, as they are right now.
    pub fn profile(&self, name: &str) -> Profile {
        profiles::resolve(&self.settings.lock().unwrap_or_else(|e| e.into_inner()).profiles, name)
    }

    /// Put a session under another profile and note it in the activity log.
    pub fn set_profile(&self, s: &Arc<Session>, name: &str) {
        let p = self.profile(name);
        if s.profile_name() != p.name {
            s.set_profile(&p);
            if p.name == profiles::PRIVATE {
                self.drop_waiting(s.id);
            }
            self.log(Source::System, "you", s.id, format!("set the agent profile to {}", p.name));
        }
    }

    /// Refuse what still waits for an answer in a session that agents lost.
    pub fn drop_waiting(&self, session: u32) {
        self.pending.lock().unwrap_or_else(|e| e.into_inner()).retain(|p| p.session != Some(session));
        self.wake();
    }

    /// Profiles were edited, renamed or deleted: put every session that uses one of
    /// `names` under its new rules. `names` holds the old name and the one to use now.
    pub fn profiles_changed(&self, names: &[(String, String)]) {
        for s in self.sessions() {
            let Some((_, now)) = names.iter().find(|(old, _)| *old == s.profile_name()) else { continue };
            let p = self.profile(now);
            s.profile_edited(&p);
            if p.name == profiles::PRIVATE {
                self.drop_waiting(s.id);
            }
        }
        self.wake();
    }

    /// The profile a host's sessions open with: its own, its folder's, or `fallback`.
    pub fn host_profile_name(&self, host: Option<Id>, fallback: &str) -> String {
        let st = self.settings.lock().unwrap_or_else(|e| e.into_inner());
        match host.and_then(|id| st.library.host(id)).map(|h| st.library.host_profile(h)) {
            Some((_, Origin::App)) | None => fallback.to_string(),
            Some((name, _)) => name,
        }
    }

    /// What the session's profile says about a request from `agent`.
    pub fn rule_on(&self, s: &Session, agent: &str, request: &Request) -> Ruling {
        let p = self.profile(&s.profile_name());
        let plain = |verdict| Ruling { verdict, profile: p.name.clone(), rule: None };
        let judged = |text: &str| {
            let j = p.judge(text, profiles::agent_family(agent));
            let rule = j.deciding().and_then(|d| d.rule).map(|i| p.rules[i].pattern.clone());
            Ruling { verdict: j.verdict, profile: p.name.clone(), rule }
        };
        match request {
            Request::Close => plain(p.actions.close_session),
            Request::Run(cmd) => judged(cmd),
            Request::Type(text) => {
                let line = s.agent_line.lock().unwrap_or_else(|e| e.into_inner()).clone() + text;
                let line: String = line.chars().map(|c| if c == '\r' { '\n' } else { c }).filter(|c| *c == '\n' || !c.is_control()).collect();
                let typed = plain(p.actions.answer_program);
                if line.trim().is_empty() {
                    return typed;
                }
                let r = judged(&line);
                if r.verdict >= typed.verdict { r } else { typed }
            }
        }
    }

    /// Remember what an agent typed on the current line.
    pub fn note_typed(&self, s: &Session, text: &str) {
        let mut line = s.agent_line.lock().unwrap_or_else(|e| e.into_inner());
        match text.rfind(['\r', '\n', '\u{3}']) {
            Some(i) => *line = text[i + 1..].to_string(),
            None => line.push_str(text),
        }
        // Keep the start: it holds the command name.
        if line.len() > 4096 {
            *line = line.chars().take(1024).collect();
        }
    }

    /// Find an open shared session that already is where `ssh_args` leads, waits
    /// at its prompt and is not in use by another agent, and take it for `client`.
    pub fn claim_open(&self, ssh_args: Option<&str>, client: &str) -> Option<Arc<Session>> {
        let want = reuse::target(ssh_args);
        let mut open: Vec<_> = self
            .sessions()
            .into_iter()
            .filter(|s| s.shared.load(Ordering::SeqCst) && !s.read_only.load(Ordering::SeqCst))
            .filter(|s| reuse::target(s.ssh_args.as_deref()) == want && s.is_idle())
            .collect();
        open.sort_by_key(|s| !s.held_by(client));
        open.into_iter().find(|s| s.claim(client))
    }

    /// The user closes a tab.
    pub fn remove(&self, id: u32) {
        if let Some(s) = self.get(id) {
            s.closed.store(true, Ordering::SeqCst);
            s.kill();
            // A connection that is closed half way would leave its log behind.
            self.remove_files(&s);
        }
        self.sessions.lock().unwrap_or_else(|e| e.into_inner()).retain(|s| s.id != id);
        self.persist();
    }

    pub fn remote_on(&self) -> bool {
        self.remote_token.lock().unwrap_or_else(|e| e.into_inner()).is_some()
    }

    /// While remote access is on, share a private session under the profile the user
    /// chose for that. A host or folder with a profile of its own keeps that one.
    pub fn share_for_remote(&self, s: &Arc<Session>) {
        let chosen = self.settings.lock().unwrap_or_else(|e| e.into_inner()).remote.share.clone();
        if chosen.is_empty() || !self.remote_on() || s.mode() != SessionMode::Private {
            return;
        }
        let host = s.link.lock().unwrap_or_else(|e| e.into_inner()).0;
        let p = self.profile(&self.host_profile_name(host, &chosen));
        if p.name == profiles::PRIVATE {
            return;
        }
        s.put_under(&p, false);
        s.hide_earlier();
        s.auto_shared.store(true, Ordering::SeqCst);
        self.log(Source::System, "system", s.id, format!("shared the session with the {} profile while remote access is on", p.name));
    }

    /// Cut off every agent that came over the internet, refuse what it waits for and
    /// take back what was shared only because remote access was on.
    pub fn drop_remote_agents(&self) {
        if let Some(private) = profiles::built_in(profiles::PRIVATE) {
            for s in self.sessions().into_iter().filter(|s| s.auto_shared.load(Ordering::SeqCst)) {
                s.set_profile(&private);
                self.drop_waiting(s.id);
                self.log(Source::System, "system", s.id, "made the session private again: remote access ended");
            }
        }
        let sids: Vec<String> = self.client_snapshot().into_iter().filter(|(_, c)| c.remote).map(|(sid, _)| sid).collect();
        for sid in sids {
            self.revoke_client(&sid);
        }
        let waiting: Vec<u32> = self.pending.lock().unwrap_or_else(|e| e.into_inner()).iter().filter(|p| p.remote).map(|p| p.id).collect();
        for id in waiting {
            self.resolve(id, Decision::Deny);
        }
    }

    /// End everything before the app closes. The list of open sessions stays saved.
    pub fn shut_down(&self) {
        self.tunnel.stop(self);
        self.restoring.store(true, Ordering::SeqCst);
        self.paused.store(true, Ordering::SeqCst);
        self.pending.lock().unwrap_or_else(|e| e.into_inner()).clear();
        self.clients.lock().unwrap_or_else(|e| e.into_inner()).clear();
        for s in self.sessions() {
            s.closed.store(true, Ordering::SeqCst);
            Hub::forget_typed(&s);
            s.kill();
        }
        self.secrets.lock_vault();
        self.secrets.uncopy(None);
        self.notify.clear();
    }

    pub fn rename(&self, id: u32, title: &str) {
        if let Some(s) = self.get(id) {
            let t = title.trim();
            if !t.is_empty() {
                *s.title.lock().unwrap_or_else(|e| e.into_inner()) = t.chars().take(60).collect();
            }
        }
        self.persist();
    }

    /// Remember open sessions so they can be restored on the next start.
    pub fn persist(&self) {
        if self.restoring.load(Ordering::SeqCst) {
            return;
        }
        let list: Vec<SavedSession> = self
            .sessions()
            .iter()
            .filter(|s| !s.closed.load(Ordering::SeqCst))
            .map(|s| SavedSession { args: s.ssh_args.clone(), shell: s.local.clone(), title: Some(s.name()), host: s.host(), credential: s.credential() })
            .collect();
        self.update_settings(|st| st.last_sessions = list);
    }

    /// Re-open the sessions of the previous run, under the profile their host has now.
    pub fn restore(self: &Arc<Self>, list: Vec<SavedSession>) {
        self.restoring.store(true, Ordering::SeqCst);
        for s in list {
            // Older builds saved the raw ssh arguments as the title; treat that as
            // "no custom name" so the session gets the readable default name.
            let custom = s.title.filter(|t| {
                let t = t.trim();
                !t.is_empty() && Some(t) != s.args.as_deref().map(str::trim)
            });
            let profile = self.opening_profile(s.host);
            let _ = self.open(Opening { ssh_args: s.args, title: custom, host: s.host, credential: s.credential, profile, local: s.shell });
        }
        self.restoring.store(false, Ordering::SeqCst);
        self.persist();
    }

    /// `ssh_args` is passed to the system ssh client (e.g. "user@host -p 2222").
    /// `None` starts a local shell.
    pub fn spawn(self: &Arc<Self>, ssh_args: Option<&str>, shared: bool) -> anyhow::Result<Arc<Session>> {
        let profile = {
            let st = self.settings.lock().unwrap_or_else(|e| e.into_inner());
            if shared { st.agent_session_profile.clone() } else { st.default_profile.clone() }
        };
        self.open(Opening { ssh_args: ssh_args.map(str::to_string), title: None, host: None, credential: None, profile, local: None })
    }

    /// A local shell of the user's choice.
    pub fn open_local(self: &Arc<Self>, shell: String) -> anyhow::Result<Arc<Session>> {
        if crate::shells::command(&shell).is_none() {
            anyhow::bail!("This shell is not on this PC any more.");
        }
        let profile = self.settings.lock().unwrap_or_else(|e| e.into_inner()).default_profile.clone();
        self.open(Opening { ssh_args: None, title: None, host: None, credential: None, profile, local: Some(shell) })
    }

    /// Profile a session the user opens starts with.
    pub fn opening_profile(&self, host: Option<Id>) -> String {
        let fallback = self.settings.lock().unwrap_or_else(|e| e.into_inner()).default_profile.clone();
        self.host_profile_name(host, &fallback)
    }

    /// Open a host from the library. `credential` picks another login than its default.
    pub fn open_host(self: &Arc<Self>, host: Id, credential: Option<Id>, profile: Option<String>) -> anyhow::Result<Arc<Session>> {
        let (args, title, credential) = {
            let mut st = self.settings.lock().unwrap_or_else(|e| e.into_inner());
            let Some(h) = st.library.host(host) else { anyhow::bail!("This host is no longer saved.") };
            let credential = credential.or_else(|| st.library.default_credential(h).map(|c| c.id));
            let found = (st.library.ssh_args(h, credential), h.name.clone(), credential);
            if let Some(h) = st.library.host_mut(host) {
                h.last_used = Some(chrono::Local::now().to_rfc3339());
            }
            found
        };
        let profile = profile.unwrap_or_else(|| self.opening_profile(Some(host)));
        self.open(Opening { ssh_args: Some(args), title: Some(title), host: Some(host), credential, profile, local: None })
    }

    pub fn open(self: &Arc<Self>, o: Opening) -> anyhow::Result<Arc<Session>> {
        let (cols, rows) = (120u16, 32u16);
        let title = o.title;
        let ssh_args = o.ssh_args.map(|a| a.trim().to_string()).filter(|a| !a.is_empty());
        let local = o.local.filter(|_| ssh_args.is_none());
        let chosen = local.as_deref().and_then(crate::shells::command).map(|(name, ..)| name);
        let override_shell = std::env::var("TERMSHARE_SHELL").ok().filter(|_| local.is_none());
        let powershell = match &local {
            Some(id) => crate::shells::is_powershell(id),
            None => override_shell.is_none() && cfg!(windows),
        };
        let shell = if ssh_args.is_none() && powershell {
            Shell::PowerShell
        } else {
            Shell::Posix
        };
        let default_title = chosen.unwrap_or_else(|| match (&ssh_args, &override_shell) {
            (Some(a), _) => {
                // Name the session after the ssh destination (user@host), not the raw
                // arguments with key paths such as -i C:\Users\...\.ssh\key.
                let dest = crate::settings::default_host_name("", a);
                if dest.is_empty() { a.clone() } else { dest }
            }
            (None, Some(sh)) => format!(
                "local · {}",
                std::path::Path::new(sh).file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| sh.clone())
            ),
            (None, None) if cfg!(windows) => "PowerShell".to_string(),
            _ => "local shell".to_string(),
        });
        let id = self.next_id.fetch_add(1, Ordering::SeqCst);
        let conn = ssh_args.as_deref().map(|a| Mutex::new(Conn::new(a)));
        let long_ago = Instant::now().checked_sub(Duration::from_secs(60)).unwrap_or_else(Instant::now);
        let session = Arc::new(Session {
            id,
            code: new_code(),
            title: Mutex::new(title.unwrap_or(default_title)),
            ssh_args,
            local,
            link: Mutex::new((o.host, o.credential)),
            profile: Mutex::new(profiles::PRIVATE.to_string()),
            hidden_before: Mutex::new(None),
            access_until: Mutex::new(None),
            shell,
            shared: AtomicBool::new(false),
            read_only: AtomicBool::new(false),
            allowed: Mutex::new(HashSet::new()),
            agent_line: Mutex::new(String::new()),
            ai_waiting: AtomicBool::new(false),
            manual_enter: AtomicBool::new(false),
            unrestricted: AtomicBool::new(false),
            ai_typing: AtomicBool::new(false),
            typing_agent: Mutex::new(String::new()),
            running: Mutex::new(None),
            closed: AtomicBool::new(false),
            hook: AtomicU8::new(HOOK_NONE),
            parser: Mutex::new(vt100::Parser::new(nz(rows), nz(cols), SCROLLBACK)),
            raw: Mutex::new(RawLog::default()),
            written: tokio::sync::watch::Sender::new(0),
            drawn: AtomicU64::new(0),
            alive: AtomicBool::new(false),
            marks: Mutex::new(vec![]),
            details: Mutex::new(VecDeque::new()),
            events: Mutex::new(vec![]),
            io: Mutex::new(None),
            size: Mutex::new((cols, rows)),
            last_human: Mutex::new(long_ago),
            entered: Mutex::new(None),
            input: Mutex::new(InputState::default()),
            holder: Mutex::new(Holder::default()),
            run_lock: tokio::sync::Mutex::new(()),
            born: Mutex::new(Instant::now()),
            recorder: Mutex::new(None),
            conn,
            record: AtomicBool::new(false),
            decided: Mutex::new(None),
            asked: AtomicBool::new(false),
            auto_shared: AtomicBool::new(false),
        });
        session.set_profile(&self.profile(&o.profile));
        self.attach(&session)?;
        self.sessions.lock().unwrap_or_else(|e| e.into_inner()).push(session.clone());
        self.share_for_remote(&session);
        self.persist();
        Ok(session)
    }

    /// Manual "Reconnect" for a session whose process ended.
    pub fn reconnect(self: &Arc<Self>, id: u32) {
        if let Some(s) = self.get(id)
            && s.conn.is_some()
        {
            return self.reconnect_now(&s);
        }
        if let Some(s) = self.get(id)
            && !s.alive.load(Ordering::SeqCst)
        {
            s.feed_local("\r\n\x1b[2m[termshare] starting again…\x1b[0m\r\n");
            if let Err(e) = self.attach(&s) {
                s.feed_local(&format!("\x1b[31m[termshare] reconnect failed: {e}\x1b[0m\r\n"));
            }
            self.wake();
        }
    }

    fn build_cmd(&self, s: &Session) -> CommandBuilder {
        let ssh = s.ssh_args.as_deref().zip(s.conn.as_ref());
        let mut cmd = match ssh {
            Some((args, conn)) => {
                let mut conn = conn.lock().unwrap_or_else(|e| e.into_inner());
                let args = conn.begin(args, self.ssh_helper.is_some());
                let mut c = match self.ssh_helper.as_ref().filter(|_| conn.helped) {
                    Some(helper) => {
                        let mut c = CommandBuilder::new(helper);
                        c.arg(conn.log_file());
                        c.arg(&self.ssh_program);
                        c
                    }
                    None => CommandBuilder::new(&self.ssh_program),
                };
                c.args(args);
                c
            }
            None => {
                if let Some((_, program, args)) = s.local.as_deref().and_then(crate::shells::command) {
                    let mut c = CommandBuilder::new(program);
                    c.args(args);
                    c
                } else if let Ok(sh) = std::env::var("TERMSHARE_SHELL") {
                    // TERMSHARE_SHELL = program path; TERMSHARE_SHELL_ARGS = space-separated args
                    let mut c = CommandBuilder::new(&sh);
                    if let Ok(args) = std::env::var("TERMSHARE_SHELL_ARGS") {
                        for a in split_args(&args) {
                            c.arg(a);
                        }
                    }
                    c
                } else if cfg!(windows) {
                    let mut c = CommandBuilder::new("powershell.exe");
                    c.arg("-NoLogo");
                    c
                } else {
                    CommandBuilder::new(std::env::var("SHELL").unwrap_or_else(|_| "/bin/sh".into()))
                }
            }
        };
        cmd.env("TERM", "xterm-256color");
        cmd
    }

    /// Start (or restart) the process behind a session and its reader thread.
    pub(crate) fn attach(self: &Arc<Self>, s: &Arc<Session>) -> anyhow::Result<()> {
        let (cols, rows) = *s.size.lock().unwrap_or_else(|e| e.into_inner());
        let pair = native_pty_system().openpty(PtySize { rows, cols, pixel_width: 0, pixel_height: 0 })?;
        let child = pair.slave.spawn_command(self.build_cmd(s))?;
        drop(pair.slave);
        let mut reader = pair.master.try_clone_reader()?;
        let writer = pair.master.take_writer()?;
        let pid = child.process_id();
        *s.io.lock().unwrap_or_else(|e| e.into_inner()) = Some(Io { writer, master: pair.master, child });
        s.alive.store(true, Ordering::SeqCst);
        *s.born.lock().unwrap_or_else(|e| e.into_inner()) = Instant::now();
        s.hook.store(HOOK_NONE, Ordering::SeqCst);
        s.events.lock().unwrap_or_else(|e| e.into_inner()).clear();
        *s.input.lock().unwrap_or_else(|e| e.into_inner()) = InputState::default();
        s.record.store(self.settings.lock().unwrap_or_else(|e| e.into_inner()).record_sessions, Ordering::SeqCst);
        // A new recording for every start of the session.
        *s.recorder.lock().unwrap_or_else(|e| e.into_inner()) = None;

        self.close_when_ended(s, pid);
        let hub = self.clone();
        let s = s.clone();
        let round = s.round();
        std::thread::spawn(move || {
            let mut buf = [0u8; 8192];
            let mut carry: Vec<u8> = Vec::new();
            loop {
                match reader.read(&mut buf) {
                    Ok(0) | Err(_) => break,
                    Ok(n) => {
                        // ssh writes its log before it shows a prompt, so read that first.
                        if s.signing_in() {
                            hub.observe(&s);
                        }
                        let shown = s.screened(&buf[..n]);
                        let data: &[u8] = &shown;
                        let before = s.push_output(data);
                        hub.record(&s, data);
                        // prompt-completion markers (OSC 133;D) may straddle reads
                        let mut joined = carry.clone();
                        joined.extend_from_slice(data);
                        let base = before.saturating_sub(carry.len() as u64);
                        for (start, end, code) in scan_prompt_events(&joined) {
                            if end > carry.len() {
                                let mut ev = s.events.lock().unwrap_or_else(|e| e.into_inner());
                                ev.push(PromptEvent { at: base + start as u64, code });
                                if ev.len() > 64 {
                                    ev.remove(0);
                                }
                                drop(ev);
                                // Agent commands are reported by `run_command`, with their text.
                                if let Some(at) = s.entered.lock().unwrap_or_else(|e| e.into_inner()).take()
                                    && s.running().is_none()
                                {
                                    hub.notify.finished(&hub, &s, None, at.elapsed(), Some(code));
                                }
                            }
                        }
                        let keep = joined.len().min(24);
                        carry = joined[joined.len() - keep..].to_vec();

                        let mut p = s.parser.lock().unwrap_or_else(|e| e.into_inner());
                        p.process(data);
                        // ConPTY asks for the cursor position and waits for an answer.
                        if data.windows(4).any(|w| w == b"\x1b[6n") {
                            let (r, c) = p.screen().cursor_position();
                            drop(p);
                            s.write_reply(format!("\x1b[{};{}R", r + 1, c + 1).as_bytes());
                        } else {
                            drop(p);
                        }
                        if s.signing_in() {
                            hub.observe(&s);
                        }
                        hub.wake();
                    }
                }
            }
            // Not when another process took over in the meantime.
            if s.round() == round {
                s.alive.store(false, Ordering::SeqCst);
                hub.on_exit(&s);
                hub.wake();
            }
        });
        Ok(())
    }

    /// Write output to the recording, starting or ending one as the settings say.
    fn record(&self, s: &Session, data: &[u8]) {
        let (on, only_agent) = {
            let st = self.settings.lock().unwrap_or_else(|e| e.into_inner());
            (st.record_sessions, st.record_only_with_agent)
        };
        let wanted = on && s.record.load(Ordering::SeqCst) && (!only_agent || self.has_agent(s));
        let mut recorder = s.recorder.lock().unwrap_or_else(|e| e.into_inner());
        if !wanted {
            *recorder = None;
            return;
        }
        if recorder.is_none() {
            let (cols, rows) = *s.size.lock().unwrap_or_else(|e| e.into_inner());
            *recorder = Recorder::open(s.id, &s.name(), cols, rows);
        }
        if let Some(r) = recorder.as_mut() {
            r.output(data);
        }
    }

    /// An agent works here and still has access.
    fn has_agent(&self, s: &Session) -> bool {
        s.shared.load(Ordering::SeqCst) && self.clients.lock().unwrap_or_else(|e| e.into_inner()).values().any(|c| c.sessions.contains(&s.id))
    }

    /// Files that are being written.
    pub fn recording_now(&self) -> Vec<std::path::PathBuf> {
        self.sessions().iter().filter_map(|s| s.recorder.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|r| r.path.clone())).collect()
    }

    /// Close the terminal once its process has ended. ConPTY keeps the output open
    /// after that, so the reader alone would never learn that a connection is lost.
    fn close_when_ended(self: &Arc<Self>, s: &Arc<Session>, pid: Option<u32>) {
        let s = Arc::downgrade(s);
        let hub = self.clone();
        std::thread::spawn(move || {
            loop {
                std::thread::sleep(Duration::from_millis(250));
                let Some(s) = s.upgrade() else { return };
                hub.observe(&s);
                // Another process means the session was started again in the meantime.
                let ours = |io: &Io| io.child.process_id() == pid || io.child.process_id().is_none();
                let mut io = s.io.lock().unwrap_or_else(|e| e.into_inner());
                let Some(now) = io.as_mut().filter(|io| ours(io)) else { return };
                if matches!(now.child.try_wait(), Ok(None)) {
                    continue;
                }
                drop(io);
                // Let the last output through first.
                std::thread::sleep(Duration::from_millis(150));
                // On Unix the reader sees the end at once, and a restart may already have put
                // a new process here: that one is not ours to close.
                // Closing waits for the reader, which may need the lock: take it out, then drop.
                let ended = {
                    let mut io = s.io.lock().unwrap_or_else(|e| e.into_inner());
                    if io.as_ref().is_some_and(ours) { io.take() } else { None }
                };
                drop(ended);
                return;
            }
        });
    }

    fn on_exit(self: &Arc<Self>, s: &Arc<Session>) {
        if s.closed.load(Ordering::SeqCst) {
            return;
        }
        if s.conn.is_some() {
            return self.connection_ended(s);
        }
        s.feed_local("\r\n\x1b[2m[termshare] session ended\x1b[0m\r\n");
    }

    // ---------- approvals ----------

    /// True when AI actions on this session never need approval. `None` means an
    /// action with no session yet (a new connection): it is covered while any
    /// live session is Unrestricted.
    pub fn is_unrestricted(&self, session: Option<u32>) -> bool {
        match session {
            Some(id) => self.get(id).is_some_and(|s| s.mode() == SessionMode::Unrestricted),
            None => self
                .sessions()
                .iter()
                .any(|s| s.alive.load(Ordering::SeqCst) && s.mode() == SessionMode::Unrestricted),
        }
    }

    /// Remote agents are asked about everything, unless the user lets them run
    /// without asking. Then the same rules hold for them as for agents on this PC.
    pub fn strict(&self, remote: bool) -> bool {
        remote && !self.settings.lock().unwrap_or_else(|e| e.into_inner()).remote.unattended
    }

    /// Ask the human to approve an AI action. Dangerous commands always ask,
    /// except in Unrestricted sessions, where nothing does. Remote agents are
    /// `strict`ly asked, whatever the mode or setting, unless the user chose otherwise.
    /// Returns the text to go ahead with (the user may have edited it), or `None`.
    pub async fn approve(&self, agent: &str, ask: Ask) -> Option<String> {
        let Ask { session, what, class, ruling, editable, remote } = ask;
        if self.paused.load(Ordering::SeqCst) || (remote && !self.remote_on()) {
            return None;
        }
        let strict = self.strict(remote);
        if !strict && self.is_unrestricted(session) {
            return Some(what);
        }
        let dangerous = matches!(class, Class::Dangerous(_));
        if !strict && !dangerous && !self.require_approval.load(Ordering::SeqCst) {
            return Some(what);
        }
        let target = session.and_then(|id| self.get(id));
        if !strict && target.as_ref().is_some_and(|s| s.allowed.lock().unwrap_or_else(|e| e.into_inner()).contains(&what)) {
            return Some(what);
        }
        let (tx, rx) = oneshot::channel();
        // Never used twice, so a late answer cannot hit another request.
        let id = self.next_approval.fetch_add(1, Ordering::SeqCst);
        self.pending.lock().unwrap_or_else(|e| e.into_inner()).push(Pending { id, session, agent: agent.to_string(), what: what.clone(), class, ruling, editable, remote, since: Instant::now(), tx: Some(tx) });
        self.wake();
        let decision = match tokio::time::timeout(Duration::from_secs(180), rx).await {
            Ok(Ok(d)) => d,
            Ok(Err(_)) => Decision::Deny,
            Err(_) => {
                let waiting = self.pending.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|p| p.id == id).map(|p| decided_for(p, false, false));
                let entry = self.log_decided(Source::System, "system", session.unwrap_or(0), format!("no answer to {what}"), waiting);
                if let Some(s) = &target {
                    s.note_detail(entry, agent, "");
                }
                Decision::Deny
            }
        };
        if !matches!(decision, Decision::Deny)
            && let Some(s) = &target
        {
            s.asked.store(true, Ordering::SeqCst);
        }
        self.pending.lock().unwrap_or_else(|e| e.into_inner()).retain(|p| p.id != id);
        self.wake();
        match decision {
            Decision::Deny => None,
            Decision::Once => Some(what),
            Decision::Edited(text) => Some(text),
            Decision::Session => {
                if let Some(s) = target.filter(|_| !strict) {
                    s.allowed.lock().unwrap_or_else(|e| e.into_inner()).insert(what.clone());
                }
                Some(what)
            }
        }
    }

    pub fn resolve(&self, id: u32, d: Decision) {
        let taken = {
            let mut pending = self.pending.lock().unwrap_or_else(|e| e.into_inner());
            match pending.iter().position(|p| p.id == id) {
                Some(i) if pending[i].tx.is_some() => {
                    let mut p = pending.remove(i);
                    let decided = decided_for(&p, !matches!(d, Decision::Deny), true);
                    p.tx.take().map(|tx| (tx, p.what, p.session, decided))
                }
                _ => None,
            }
        };
        if let Some((tx, what, session, decided)) = taken {
            let said = match &d {
                Decision::Deny => format!("denied {what}"),
                Decision::Once => format!("allowed {what}"),
                Decision::Session => format!("allowed for this session: {what}"),
                Decision::Edited(text) => format!("changed {what} to {text} and allowed it"),
            };
            // Logged first, so it comes before what the agent does next.
            let agent = decided.agent.clone();
            let entry = self.log_decided(Source::System, "you", session.unwrap_or(0), format!("you {said}"), Some(decided));
            if let Some(s) = session.and_then(|id| self.get(id)) {
                s.note_detail(entry, &agent, "");
            }
            let _ = tx.send(d);
            self.wake();
        }
    }

    // ---------- AI-side operations ----------

    /// Wait (briefly) while the human is typing so the two inputs don't interleave.
    pub async fn wait_idle(&self, s: &Session) {
        let mut waited = 0;
        while s.is_typing() && waited < 10_000 {
            s.ai_waiting.store(true, Ordering::SeqCst);
            self.wake();
            tokio::time::sleep(Duration::from_millis(100)).await;
            waited += 100;
        }
        if s.ai_waiting.swap(false, Ordering::SeqCst) {
            self.wake();
        }
    }

    /// Type text one character at a time so the human watches the AI type (capped at ~2.5 s).
    pub async fn type_live(&self, s: &Session, agent: &str, text: &str) {
        struct TypingGuard<'a>(&'a AtomicBool);
        impl Drop for TypingGuard<'_> {
            fn drop(&mut self) {
                self.0.store(false, Ordering::SeqCst);
            }
        }
        s.ai_typing.store(true, Ordering::SeqCst);
        *s.typing_agent.lock().unwrap_or_else(|e| e.into_inner()) = agent.to_string();
        let _guard = TypingGuard(&s.ai_typing);
        let n = text.chars().count().max(1) as u64;
        let delay = (2500 / n).clamp(2, 28);
        let mut buf = [0u8; 4];
        for ch in text.chars() {
            if !s.write_agent(ch.encode_utf8(&mut buf).as_bytes()) {
                break;
            }
            if ch != '\r' && ch != '\n' {
                tokio::time::sleep(Duration::from_millis(delay)).await;
            }
        }
        self.wake();
    }

    /// `allowed`: the user just allowed this text, so their Enter is not needed too.
    pub async fn send_input(&self, s: &Arc<Session>, agent: &str, text: &str, allowed: bool) {
        self.wait_idle(s).await;
        let manual = !allowed && s.manual_enter.load(Ordering::SeqCst);
        let text = if manual { text.trim_end_matches(['\r', '\n']) } else { text };
        self.log(Source::Ai, agent, s.id, format!("input: {}", text.escape_debug()));
        self.type_live(s, agent, text).await;
    }

    /// Install the invisible prompt hook (OSC 133) once per session. Returns whether it is active.
    pub async fn ensure_hook(&self, s: &Arc<Session>) -> bool {
        let t0 = Instant::now();
        loop {
            match s.hook.load(Ordering::SeqCst) {
                HOOK_READY => return true,
                HOOK_LEGACY => return false,
                HOOK_INSTALLING if t0.elapsed() < Duration::from_secs(8) => {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
                HOOK_INSTALLING => return false,
                _ => {
                    if s
                        .hook
                        .compare_exchange(HOOK_NONE, HOOK_INSTALLING, Ordering::SeqCst, Ordering::SeqCst)
                        .is_ok()
                    {
                        break;
                    }
                }
            }
        }
        self.wait_idle(s).await;
        let start = s.raw.lock().unwrap_or_else(|e| e.into_inner()).total();
        if !s.write_agent(format!("{}\r", init_line(s.shell)).as_bytes()) {
            s.hook.store(HOOK_NONE, Ordering::SeqCst);
            return false;
        }
        let deadline = Instant::now() + Duration::from_secs(4);
        let mut ok = false;
        while Instant::now() < deadline {
            if s.events.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|e| e.at >= start) {
                ok = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        if ok {
            tokio::time::sleep(Duration::from_millis(200)).await;
            hide_init(&mut s.parser.lock().unwrap_or_else(|e| e.into_inner()));
            s.hook.store(HOOK_READY, Ordering::SeqCst);
        } else {
            s.hook.store(HOOK_LEGACY, Ordering::SeqCst);
        }
        self.wake();
        ok
    }

    /// Run a command in the shared shell and wait for it to finish.
    /// `allowed` as in `send_input`.
    pub async fn run_command(&self, s: &Arc<Session>, agent: &str, cmd: &str, timeout: Duration, allowed: bool) -> RunResult {
        let log_idx = self.log(Source::Ai, agent, s.id, format!("$ {cmd}"));
        self.wait_idle(s).await;
        let hooked = self.ensure_hook(s).await;
        // For the terminal on screen: an agent types from here on.
        s.push_output(format!("\x1b]{MARK_OSC};{}\x07", cmd.lines().next().unwrap_or("").chars().count()).as_bytes());
        let mark_start = s.abs_cursor();
        let start = s.raw.lock().unwrap_or_else(|e| e.into_inner()).total();
        let manual = !allowed && s.manual_enter.load(Ordering::SeqCst);
        let timeout = if manual { timeout.max(Duration::from_secs(180)) } else { timeout };
        let deadline = Instant::now() + timeout;
        let stop_grace_over = || {
            s.running
                .lock()
                .unwrap()
                .as_ref()
                .is_some_and(|r| r.stopped_at.is_some_and(|t| t.elapsed() > Duration::from_secs(1)))
        };
        *s.running.lock().unwrap_or_else(|e| e.into_inner()) = Some(RunningCmd {
            agent: agent.to_string(),
            cmd: cmd.to_string(),
            started: Instant::now(),
            stopped_at: None,
        });
        self.wake();

        let result = if manual && !hooked {
            self.type_live(s, agent, cmd.trim_end_matches(['\r', '\n'])).await;
            RunResult {
                output: "Typed into the terminal; the user must press Enter. No exit code is available in this shell.".into(),
                code: None,
                done: false,
                stopped: false,
            }
        } else if hooked {
            if manual {
                self.set_status(log_idx, "waiting for you to press Enter".into());
                self.type_live(s, agent, cmd.trim_end_matches(['\r', '\n'])).await;
            } else {
                self.type_live(s, agent, &format!("{cmd}\r")).await;
            }
            loop {
                let ev = s.events.lock().unwrap_or_else(|e| e.into_inner()).iter().find(|e| e.at >= start).copied();
                if let Some(ev) = ev {
                    let (bytes, _) = s.raw.lock().unwrap_or_else(|e| e.into_inner()).since(start);
                    let upto = (ev.at - start) as usize;
                    let text = clean(&bytes[..upto.min(bytes.len())]);
                    break RunResult { output: trim_echo(&text, "", cmd), code: Some(ev.code), done: true, stopped: false };
                }
                if Instant::now() > deadline || !s.alive.load(Ordering::SeqCst) || s.signing_in() || stop_grace_over() {
                    let (bytes, _) = s.raw.lock().unwrap_or_else(|e| e.into_inner()).since(start);
                    // What shows while ssh signs in again is not the agent's to read.
                    let bytes = if s.signing_in() { vec![] } else { bytes };
                    break RunResult { output: trim_echo(&clean(&bytes), "", cmd), code: None, done: false, stopped: false };
                }
                tokio::time::sleep(Duration::from_millis(60)).await;
            }
        } else {
            // Legacy path: type a printf marker after the command (POSIX shells only).
            let tag = format!("{:08x}", rand::random::<u32>());
            self.type_live(s, agent, &format!("{cmd}\r")).await;
            s.write_agent(format!(" printf '\\n__TS_END_%s_%d__\\n' {tag} $?\r").as_bytes());
            let needle = format!("__TS_END_{tag}_");
            loop {
                let (bytes, _) = s.raw.lock().unwrap_or_else(|e| e.into_inner()).since(start);
                let text = clean(&bytes);
                if let Some((before, code)) = find_marker(&text, &needle) {
                    break RunResult { output: trim_echo(&before, &tag, cmd), code, done: true, stopped: false };
                }
                if Instant::now() > deadline || !s.alive.load(Ordering::SeqCst) || s.signing_in() || stop_grace_over() {
                    let text = if s.signing_in() { String::new() } else { text };
                    break RunResult { output: trim_echo(&text, &tag, cmd), code: None, done: false, stopped: false };
                }
                tokio::time::sleep(Duration::from_millis(80)).await;
            }
        };
        if let Some(r) = s.running().filter(|r| result.done && r.stopped_at.is_none()) {
            self.notify.finished(self, s, Some(cmd), r.started.elapsed(), result.code);
        }
        let was_stopped = s.running.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|r| r.stopped_at.is_some());
        *s.running.lock().unwrap_or_else(|e| e.into_inner()) = None;
        let mut result = result;
        if was_stopped {
            result.stopped = true;
        }

        let mark_end = s.abs_cursor();
        {
            let mut marks = s.marks.lock().unwrap_or_else(|e| e.into_inner());
            marks.push(Mark { start: mark_start, end: mark_end.max(mark_start), agent: agent.to_string() });
            if marks.len() > 200 {
                marks.remove(0);
            }
        }
        s.note_detail(log_idx, agent, &result.output);
        self.set_status(
            log_idx,
            if result.stopped {
                "stopped by user".into()
            } else if result.done {
                format!("exit {}", result.code.map(|c| c.to_string()).unwrap_or_else(|| "?".into()))
            } else {
                "timed out".into()
            },
        );
        result
    }

    /// Poll until `pattern` shows up in output produced after now.
    pub async fn wait_for(&self, s: &Arc<Session>, pattern: &str, timeout: Duration) -> (bool, String) {
        let start = s.raw.lock().unwrap_or_else(|e| e.into_inner()).total();
        let deadline = Instant::now() + timeout;
        loop {
            let (bytes, _) = s.raw.lock().unwrap_or_else(|e| e.into_inner()).since(start);
            let text = clean(&bytes);
            if s.signing_in() {
                return (false, String::new());
            }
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

// ---------- helpers ----------

/// Split an argument string like a shell does: spaces separate words, and
/// single or double quotes keep spaces inside one word.
pub(crate) fn split_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    let mut has_word = false;
    for ch in s.chars() {
        match quote {
            Some(q) if ch == q => quote = None,
            Some(_) => cur.push(ch),
            None if ch == '\'' || ch == '"' => {
                quote = Some(ch);
                has_word = true;
            }
            None if ch.is_whitespace() => {
                if has_word {
                    out.push(std::mem::take(&mut cur));
                    has_word = false;
                }
            }
            None => {
                cur.push(ch);
                has_word = true;
            }
        }
    }
    if has_word {
        out.push(cur);
    }
    out
}

fn decided_for(p: &Pending, allowed: bool, by_user: bool) -> Decided {
    let (profile, rule) = p.ruling.as_ref().map_or_else(Default::default, |r| (r.profile.clone(), r.rule.clone()));
    Decided { allowed, by_user, profile, rule, agent: p.agent.clone() }
}

/// 6 characters from an alphabet without look-alikes (no 0/O/1/I).
fn new_code() -> String {
    const A: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZ23456789";
    (0..6).map(|_| A[(rand::random::<u32>() as usize) % A.len()] as char).collect()
}

fn audit(v: serde_json::Value) {
    let path = settings::data_dir().join("audit.jsonl");
    if std::fs::metadata(&path).map(|m| m.len() > 5 * 1024 * 1024).unwrap_or(false) {
        let _ = std::fs::rename(&path, settings::data_dir().join("audit.1.jsonl"));
    }
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "{v}");
    }
}

pub fn audit_path() -> std::path::PathBuf {
    settings::data_dir().join("audit.jsonl")
}

/// One-line, history-free command that makes the shell emit `OSC 133;D;<exit>` before each prompt.
fn init_line(shell: Shell) -> String {
    match shell {
        Shell::Posix => concat!(
            " : __ts_init; ",
            "[ -n \"$BASH_VERSION\" ] && { __ts_pc() { local e=$?; printf '\\033]133;D;%s\\007' \"$e\"; return $e; }; ",
            "PROMPT_COMMAND=\"__ts_pc${PROMPT_COMMAND:+;$PROMPT_COMMAND}\"; }; ",
            "[ -n \"$ZSH_VERSION\" ] && { __ts_pc() { local e=$?; printf '\\033]133;D;%s\\007' \"$e\"; }; precmd_functions+=(__ts_pc); }; ",
            "true"
        )
        .to_string(),
        Shell::PowerShell => concat!(
            "$__ts_init=1; function global:prompt { $ok=$?; ",
            "$c= if ($ok) {0} elseif ($LASTEXITCODE -is [int] -and $LASTEXITCODE -ne 0) {$LASTEXITCODE} else {1}; ",
            "[Console]::Out.Write([string][char]27 + ']133;D;' + $c + [char]7); ",
            "'PS ' + $executionContext.SessionState.Path.CurrentLocation + '> ' }"
        )
        .to_string(),
    }
}

/// Find `ESC ] 133 ; D ; <code> (BEL | ESC \)`; returns (start, end, code).
fn scan_prompt_events(buf: &[u8]) -> Vec<(usize, usize, i32)> {
    const PAT: &[u8] = b"\x1b]133;D;";
    let mut out = vec![];
    let mut i = 0;
    while i + PAT.len() < buf.len() {
        if &buf[i..i + PAT.len()] == PAT {
            let mut j = i + PAT.len();
            let ds = j;
            while j < buf.len() && (buf[j].is_ascii_digit() || (j == ds && buf[j] == b'-')) {
                j += 1;
            }
            let code = std::str::from_utf8(&buf[ds..j]).ok().and_then(|t| t.parse::<i32>().ok()).unwrap_or(0);
            if j < buf.len() && buf[j] == 0x07 {
                out.push((i, j + 1, code));
                i = j + 1;
                continue;
            }
            if j + 1 < buf.len() && buf[j] == 0x1b && buf[j + 1] == b'\\' {
                out.push((i, j + 2, code));
                i = j + 2;
                continue;
            }
        }
        i += 1;
    }
    out
}

/// Remove the echoed init line from the local screen model (the remote shell is
/// unaffected: it only uses relative cursor movement at a prompt).
pub fn hide_init(p: &mut vt100::Parser) {
    let (r1, c1) = p.screen().cursor_position();
    let cols = p.screen().size().1.get();
    let rows: Vec<String> = p.screen().rows(0, cols).collect();
    let first = (0..=r1 as usize).rev().find(|&i| rows.get(i).is_some_and(|t| t.contains("__ts_init")));
    if let Some(first) = first {
        let n = r1 as usize - first;
        if n > 0 {
            let seq = format!("\x1b[{};1H\x1b[{}M\x1b[{};{}H", first + 1, n, r1 as usize - n + 1, c1 + 1);
            p.process(seq.as_bytes());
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
/// and, in legacy mode, the printf marker line (which may carry a prompt prefix).
fn trim_echo(text: &str, tag: &str, cmd: &str) -> String {
    let first_cmd_line = cmd.lines().next().unwrap_or("").trim();
    let mut dropped_cmd = first_cmd_line.is_empty();
    let kept: Vec<&str> = text
        .lines()
        .filter(|l| {
            if !tag.is_empty() && l.contains(tag) && l.contains("%d__") {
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
    fn session_mode_maps_to_existing_flags() {
        assert_eq!(SessionMode::Private.flags(), (false, false, false, false));
        assert_eq!(SessionMode::ReadOnly.flags(), (true, true, false, false));
        assert_eq!(SessionMode::TypeOnly.flags(), (true, false, true, false));
        assert_eq!(SessionMode::Auto.flags(), (true, false, false, false));
        assert_eq!(SessionMode::Unrestricted.flags(), (true, false, false, true));
        for m in [SessionMode::Private, SessionMode::ReadOnly, SessionMode::TypeOnly, SessionMode::Auto, SessionMode::Unrestricted] {
            let (shared, ro, manual, unrestricted) = m.flags();
            assert_eq!(SessionMode::from_flags(shared, ro, manual, unrestricted), m);
        }
        // The most restrictive mode wins if several flags are somehow set.
        assert_eq!(SessionMode::from_flags(true, true, true, true), SessionMode::ReadOnly);
        assert_eq!(SessionMode::from_flags(true, false, true, true), SessionMode::TypeOnly);
        assert_eq!(SessionMode::from_flags(false, false, false, true), SessionMode::Private);
    }

    #[test]
    fn client_registry_tracks_activity_pause_and_revoke() {
        let hub = Hub::new(Settings::default(), "tok".into());
        assert_eq!(hub.client_request("sid-1", None), ClientAccess::Unknown);
        hub.client_connected("sid-1", "Claude Code", false);
        assert_eq!(hub.client_request("sid-1", Some(2)), ClientAccess::Active { name: "Claude Code".into(), paused: false, remote: false });
        assert_eq!(hub.client_request("sid-1", Some(2)), ClientAccess::Active { name: "Claude Code".into(), paused: false, remote: false });
        assert_eq!(hub.client_request("sid-1", Some(4)), ClientAccess::Active { name: "Claude Code".into(), paused: false, remote: false });
        {
            let clients = hub.clients.lock().unwrap_or_else(|e| e.into_inner());
            let c = clients.get("sid-1").unwrap();
            assert_eq!(c.calls, 3);
            assert_eq!(c.sessions, vec![2, 4]);
            assert!(c.last_seen >= c.first_seen);
        }
        assert!(hub.set_client_paused("sid-1", true));
        assert_eq!(hub.client_request("sid-1", None), ClientAccess::Active { name: "Claude Code".into(), paused: true, remote: false });
        assert!(hub.set_client_paused("sid-1", false));
        assert_eq!(hub.client_snapshot().len(), 1);

        assert!(hub.revoke_client("sid-1"));
        assert!(hub.client_snapshot().is_empty());
        assert_eq!(hub.client_request("sid-1", Some(1)), ClientAccess::Revoked);
        // Re-initializing under the same id clears the revoked marker.
        hub.client_connected("sid-1", "Claude Code", false);
        assert_eq!(hub.client_request("sid-1", None), ClientAccess::Active { name: "Claude Code".into(), paused: false, remote: false });
    }

    #[test]
    fn a_session_stays_with_its_agent_until_the_hold_ends() {
        let mut h = Holder::default();
        assert!(h.free_for("a"));
        h.take("a");
        assert!(h.free_for("a") && !h.free_for("b"));
        // Taking over explicitly leaves a note for the first agent.
        h.take("b");
        assert!(h.displaced.contains("a") && !h.free_for("a"));
        h.take("a");
        assert!(!h.displaced.contains("a") && h.displaced.contains("b"));
        if let Some(past) = Instant::now().checked_sub(HOLD) {
            h.current = Some(("a".into(), past));
            assert!(h.free_for("b"));
        }
    }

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
        assert_eq!(trim_echo("bash$ ls\na\nb\n", "", "ls"), "a\nb");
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

    #[test]
    fn raw_log_capped_reads_advance_in_parts() {
        let mut r = RawLog::default();
        r.push(b"0123456789");
        let (d, next) = r.since_capped(0, 4);
        assert_eq!(d, b"0123");
        assert_eq!(next, 4);
        let (d, next) = r.since_capped(next, 4);
        assert_eq!(d, b"4567");
        assert_eq!(next, 8);
        let (d, next) = r.since_capped(next, 1024);
        assert_eq!(d, b"89");
        assert_eq!(next, 10);
        let (d, next) = r.since_capped(next, 1024);
        assert!(d.is_empty());
        assert_eq!(next, 10);
    }

    #[test]
    fn args_split_keeps_quoted_spaces_together() {
        assert_eq!(split_args("user@host -p 22"), ["user@host", "-p", "22"]);
        assert_eq!(split_args("\"my host\" -i 'C:\\Program Files\\key'"), ["my host", "-i", "C:\\Program Files\\key"]);
        assert!(split_args("   ").is_empty());
        assert_eq!(split_args("a\"b c\"d"), ["ab cd"]);
    }

    #[test]
    fn prompt_events_bel_and_st_terminators() {
        let ev = scan_prompt_events(b"out\x1b]133;D;3\x07$ \x1b]133;D;0\x1b\\x");
        assert_eq!(ev.len(), 2);
        assert_eq!((ev[0].0, ev[0].2), (3, 3));
        assert_eq!(ev[1].2, 0);
        assert!(scan_prompt_events(b"\x1b]133;D;").is_empty());
    }

    #[test]
    fn hide_init_removes_the_echoed_line_and_keeps_the_prompt() {
        let mut p = vt100::Parser::new(nz(8), nz(60), 100);
        p.process(b"bash$ echo old\r\nold\r\nbash$  : __ts_init; long hook text\r\nbash$ ");
        hide_init(&mut p);
        let text = p.screen().contents();
        assert!(!text.contains("__ts_init"), "{text}");
        assert!(text.contains("echo old") && text.trim_end().ends_with("bash$"), "{text}");
        assert_eq!(p.screen().cursor_position().0, 2);
    }

    #[test]
    fn a_shell_that_exits_is_noticed_and_can_start_again() {
        let hub = Hub::new(Settings { auto_reconnect: false, ..Default::default() }, "t".into());
        let s = hub.spawn(None, false).unwrap();
        let wait = |alive: bool| {
            let from = Instant::now();
            while s.alive.load(Ordering::SeqCst) != alive {
                assert!(from.elapsed() < Duration::from_secs(30), "alive should be {alive}");
                std::thread::sleep(Duration::from_millis(50));
            }
        };
        s.write_human(b"exit\r");
        wait(false);
        assert!(s.screen_text().contains("session ended"));
        hub.reconnect(s.id);
        wait(true);
        hub.remove(s.id);
    }
}
