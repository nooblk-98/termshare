//! How an ssh connection is doing. The system `ssh` stays the transport; its log says
//! how far it is, and the terminal shows what it asks. Nothing here replaces the
//! terminal: what is not understood is answered there, as always.

pub mod reading;

use crate::hub::{Hub, Session, split_args};
use crate::library::{Auth, Id, SecretPlace};
use crate::reuse;
use crate::secrets::SecretError;
use crate::settings;
use crate::state::epoch_ms;
use reading::{Ask, Asked, Hush, Kind, Progress, STEPS};
use serde::Serialize;
use std::collections::HashSet;
use std::io::{Read, Seek};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};
use ts_rs::TS;

/// Waits before the automatic tries to get a lost connection back.
const RETRY_AFTER: [u64; 3] = [3, 5, 10];
/// While the network is gone, try again this often.
const OFFLINE_RETRY: Duration = Duration::from_secs(5);
/// Typing with nothing coming back for this long counts as frozen.
const FROZEN_AFTER: Duration = Duration::from_secs(6);
const TIMEOUT_SECS: u64 = 15;

#[derive(Serialize, TS, Clone, Copy, Debug, Default, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum Phase {
    #[default]
    Connecting,
    Ready,
    /// Connected, but nothing comes back.
    Frozen,
    Failed,
    /// The line broke; another try is coming.
    Lost,
    /// Trying to get a lost connection back.
    Retrying,
    /// The line broke and nothing tries again.
    Down,
    /// The other side ended the session.
    Ended,
}

#[derive(Serialize, TS, Clone, Debug, Default, PartialEq)]
#[ts(export)]
pub struct ConnectionView {
    pub phase: Phase,
    pub host: String,
    pub user: String,
    pub port: u16,
    /// Steps finished, out of five.
    pub done: u8,
    /// Milliseconds each finished step took.
    pub times: Vec<u32>,
    /// The user accepted the server's key during this connection.
    pub trusted: bool,
    pub question: Option<Question>,
    pub failure: Option<Failure>,
    /// Number of the automatic try, from 1.
    pub attempt: u8,
    pub retry_at: Option<u64>,
    /// ssh stops waiting for the server at this time.
    pub give_up_at: Option<u64>,
    /// ssh waits for something that only the terminal shows.
    pub unclear: bool,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[ts(export)]
pub struct Question {
    /// Answers name the question they are for.
    pub id: u32,
    pub ask: Ask,
    pub host: Option<String>,
    pub user: Option<String>,
    /// The server's own words, for a code or another question.
    pub words: String,
    pub key_kind: Option<String>,
    pub fingerprint: Option<String>,
    pub key_file: Option<String>,
    /// A server on the way asks, not the one the user wants.
    pub on_the_way: bool,
    /// The answer before this one was not accepted.
    pub again: bool,
    /// A saved password cannot be read because the vault is locked.
    pub locked: bool,
}

#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[ts(export)]
pub struct Failure {
    pub kind: Kind,
    /// Fingerprints of a changed key: the saved one and the one received now.
    pub saved: Option<String>,
    pub received: Option<String>,
    /// What SSH reported.
    pub report: Vec<String>,
    /// The old method that could be allowed, such as KexAlgorithms=+diffie-hellman-group14-sha1.
    pub weak: Option<String>,
}

/// The connection behind one ssh session.
pub struct Conn {
    pub view: ConnectionView,
    progress: Progress,
    log: PathBuf,
    /// False when the user's own -E names the file.
    own_log: bool,
    read_to: u64,
    partial: Vec<u8>,
    /// The user asked for -v, so the whole log belongs on screen.
    echo_all: bool,
    /// Goes up with every process, so a waiting retry knows it is stale.
    round: u32,
    born: Instant,
    step_at: Instant,
    output_at: Instant,
    typed_at: Option<Instant>,
    typed: bool,
    ready_at: Instant,
    asked: Option<Asked>,
    next_question: u32,
    /// Cursor row of the prompt that was answered, until ssh moves on.
    answered: Option<usize>,
    tried: HashSet<String>,
    hush: Hush,
    used_saved: bool,
    /// Fingerprint the user already accepted, answered by itself when asked.
    accept: Option<String>,
    /// Connect once: accept the key without saving it.
    once: bool,
    /// Options added by "Allow for this host".
    extra: Vec<String>,
    /// Start a new process as soon as this one is gone.
    restart: bool,
    tries: usize,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn dir() -> PathBuf {
    settings::data_dir().join("connect")
}

/// A program without a console window of its own.
fn quiet(program: &str) -> Command {
    #[allow(unused_mut)]
    let mut c = Command::new(program);
    #[cfg(windows)]
    std::os::windows::process::CommandExt::creation_flags(&mut c, 0x0800_0000);
    c
}

impl Conn {
    pub fn new(ssh_args: &str) -> Conn {
        let (mut host, mut user, mut port) = (settings::default_host_name("", ssh_args), String::new(), 22);
        if let reuse::Target::Host { user: u, host: h, port: p, .. } = reuse::target(Some(ssh_args)) {
            (host, user, port) = (h, u.unwrap_or_default(), p.parse().unwrap_or(22));
        } else if let Some((u, h)) = host.clone().split_once('@') {
            (host, user) = (h.to_string(), u.to_string());
        }
        let now = Instant::now();
        Conn {
            view: ConnectionView { host, user, port, ..Default::default() },
            progress: Progress::default(),
            log: PathBuf::new(),
            own_log: true,
            read_to: 0,
            partial: vec![],
            echo_all: false,
            round: 0,
            born: now,
            step_at: now,
            output_at: now,
            typed_at: None,
            typed: false,
            ready_at: now,
            asked: None,
            next_question: 0,
            answered: None,
            tried: HashSet::new(),
            hush: Hush::Off,
            used_saved: false,
            accept: None,
            once: false,
            extra: vec![],
            restart: false,
            tries: 0,
        }
    }

    fn once_file(&self, id: u32) -> PathBuf {
        dir().join(format!("once-{}-{id}", std::process::id()))
    }

    /// Start over for a new ssh process, and give its arguments.
    pub fn begin(&mut self, id: u32, ssh_args: &str) -> Vec<String> {
        let mut user = split_args(ssh_args);
        // Quiet would silence the log too.
        user.retain(|a| a != "-q");
        let has = |name: &str| user.iter().any(|a| a.to_ascii_lowercase().contains(name));
        let named = user.iter().position(|a| a == "-E").and_then(|i| user.get(i + 1)).map(PathBuf::from);
        self.own_log = named.is_none();
        self.log = named.unwrap_or_else(|| dir().join(format!("{}-{id}.log", std::process::id())));
        if self.own_log {
            let _ = std::fs::create_dir_all(dir());
            let _ = std::fs::remove_file(&self.log);
        }
        self.read_to = std::fs::metadata(&self.log).map_or(0, |m| m.len());
        self.echo_all = user.iter().any(|a| a.starts_with("-v"));

        let mut args: Vec<String> = vec!["-o".into(), "LogLevel=DEBUG1".into()];
        if self.own_log {
            args.extend(["-E".into(), self.log.to_string_lossy().into_owned()]);
        }
        let ours_timeout = !has("connecttimeout");
        if ours_timeout {
            args.extend(["-o".into(), format!("ConnectTimeout={TIMEOUT_SECS}")]);
        }
        if !has("serveralive") {
            args.extend(["-o", "ServerAliveInterval=15", "-o", "ServerAliveCountMax=3"].map(String::from));
        }
        args.extend(self.extra.iter().cloned());
        if self.once {
            args.extend(["-o".into(), format!("UserKnownHostsFile=\"{}\"", self.once_file(id).display())]);
        }
        args.extend(user);

        let now = Instant::now();
        self.progress = Progress::default();
        self.partial.clear();
        self.round += 1;
        (self.born, self.step_at, self.output_at, self.typed_at, self.typed) = (now, now, now, None, false);
        (self.asked, self.answered, self.hush, self.used_saved, self.restart) = (None, None, Hush::Off, false, false);
        self.tried.clear();
        let v = &mut self.view;
        v.done = 0;
        v.times.clear();
        (v.question, v.failure, v.retry_at, v.unclear) = (None, None, None, false);
        v.give_up_at = ours_timeout.then(|| epoch_ms(now + Duration::from_secs(TIMEOUT_SECS)));
        args
    }

    /// Take in what ssh wrote to its log since the last time.
    fn read_log(&mut self, s: &Session) {
        let Ok(mut f) = std::fs::File::open(&self.log) else { return };
        let mut new = vec![];
        if f.seek(std::io::SeekFrom::Start(self.read_to)).is_err() || f.read_to_end(&mut new).is_err() || new.is_empty() {
            return;
        }
        self.read_to += new.len() as u64;
        self.partial.extend_from_slice(&new);
        let Some(end) = self.partial.iter().rposition(|b| *b == b'\n') else { return };
        let whole: Vec<u8> = self.partial.drain(..=end).collect();
        for line in String::from_utf8_lossy(&whole).lines() {
            let shown = self.progress.read(line);
            if let Some(text) = shown.or_else(|| self.echo_all.then(|| line.to_string())) {
                s.print_line(&text);
            }
        }
    }

    /// Move the steps along with the log.
    fn advance(&mut self) {
        let p = &self.progress;
        let v = &mut self.view;
        if let Some(h) = &p.host {
            v.host = h.clone();
        }
        if let Some(u) = &p.user {
            v.user = u.clone();
        }
        v.port = p.port.unwrap_or(v.port);
        if p.reached {
            v.give_up_at = None;
        }
        let done = if p.interactive { STEPS } else { p.done() };
        while (v.done as usize) < done {
            v.times.push(self.step_at.elapsed().as_millis() as u32);
            self.step_at = Instant::now();
            v.done += 1;
        }
        if p.interactive {
            v.phase = Phase::Ready;
            (v.question, v.retry_at, v.unclear) = (None, None, false);
            self.ready_at = Instant::now();
            self.typed_at = None;
        }
    }

    fn signing_in(&self) -> bool {
        matches!(self.view.phase, Phase::Connecting | Phase::Retrying)
    }

    /// Type the answer to the prompt at the cursor.
    fn send(&mut self, s: &Session, ask: &Asked, text: &str) {
        self.answered = Some(s.abs_cursor());
        self.tried.insert(ask.line.clone());
        if ask.ask != Ask::Trust {
            self.hush = Hush::Text;
        }
        (self.asked, self.view.question) = (None, None);
        s.write_reply(format!("{text}\r").as_bytes());
    }
}

/// May the saved secret of this login answer the question? Only ssh's own first question
/// for the very login and server the user chose. Never a server on the way.
fn saved_may_answer(p: &Progress, a: &Asked, auth: &Auth) -> bool {
    if a.on_the_way || !p.encrypted && a.ask != Ask::Passphrase {
        return false;
    }
    let same = |x: &Option<String>, y: &Option<String>| x.as_ref().is_none_or(|x| y.as_ref().is_some_and(|y| x.eq_ignore_ascii_case(y)));
    match (a.ask, auth) {
        (Ask::Password, Auth::Password { .. }) => same(&a.user, &p.user) && (same(&a.host, &p.host) || same(&a.host, &p.addr)),
        // ssh may ask about other keys from its config file.
        (Ask::Passphrase, Auth::Key { path, .. }) => {
            let tail = |s: &str| s.replace('\\', "/").rsplit('/').next().unwrap_or("").to_lowercase();
            a.key_file.as_deref().is_some_and(|f| !path.trim().is_empty() && tail(f) == tail(path.trim()))
        }
        _ => false,
    }
}

impl Session {
    /// The terminal is still at ssh's questions, or the session never got past them.
    /// Agents may neither read nor type then.
    pub fn signing_in(&self) -> bool {
        self.conn.as_ref().is_some_and(|c| {
            let c = lock(c);
            c.signing_in() || c.view.phase == Phase::Failed
        })
    }

    /// Which ssh process the session is on, counted from 1.
    pub fn round(&self) -> u32 {
        self.conn.as_ref().map_or(0, |c| lock(c).round)
    }

    pub fn connection(&self) -> Option<ConnectionView> {
        self.conn.as_ref().map(|c| lock(c).view.clone())
    }

    /// A message from ssh on a line of its own.
    fn print_line(&self, text: &str) {
        let col = self.parser.lock().unwrap_or_else(|e| e.into_inner()).screen().cursor_position().1;
        self.feed_local(&format!("{}{text}\r\n", if col == 0 { "" } else { "\r\n" }));
    }

    /// The line the cursor is on, with the rows it wrapped from, and the lines above it.
    fn prompt_lines(&self) -> (String, Vec<String>) {
        let p = self.parser.lock().unwrap_or_else(|e| e.into_inner());
        let s = p.screen();
        let row = s.cursor_position().0;
        let rows: Vec<String> = s.rows(0, s.size().1.get()).collect();
        let mut first = row;
        while first > 0 && s.row_wrapped(first - 1) {
            first -= 1;
        }
        let (first, row) = (first as usize, (row as usize).min(rows.len().saturating_sub(1)));
        let line = rows[first..=row].concat().trim_end().to_string();
        (line, rows[first.saturating_sub(15)..first].iter().map(|l| l.trim_end().to_string()).collect())
    }

    /// Output as it should reach the screen: without the echo of an answer.
    pub fn screened<'a>(&self, data: &'a [u8]) -> std::borrow::Cow<'a, [u8]> {
        if let Some(c) = &self.conn {
            let mut c = lock(c);
            c.output_at = Instant::now();
            if c.hush != Hush::Off {
                return c.hush.filter(data).into();
            }
        }
        data.into()
    }

    /// The user typed into the terminal.
    pub fn human_typed(&self, data: &[u8]) {
        // Only keys that a healthy shell shows or answers.
        if let Some(c) = &self.conn
            && data.iter().any(|b| *b == b'\r' || (*b >= b' ' && *b != 0x7f))
            && !data.starts_with(b"\x1b")
        {
            let mut c = lock(c);
            c.typed = true;
            if c.typed_at.is_none_or(|t| t < c.output_at) {
                c.typed_at = Some(Instant::now());
            }
        }
    }
}

impl Hub {
    /// Look at the log and the screen of a connection and update what it is doing.
    pub fn observe(&self, s: &Session) {
        let Some(conn) = &s.conn else { return };
        let mut c = lock(conn);
        let before = c.view.clone();
        c.read_log(s);
        if c.signing_in() {
            c.advance();
            if c.signing_in() && s.alive.load(Ordering::SeqCst) {
                self.look_for_question(s, &mut c);
            }
        } else if matches!(c.view.phase, Phase::Ready | Phase::Frozen) {
            let waiting = c.typed_at.is_some_and(|t| t > c.output_at && t.elapsed() >= FROZEN_AFTER);
            let frozen = waiting && s.alive.load(Ordering::SeqCst) && !reading::hides_typing(&s.cursor_line());
            c.view.phase = if frozen { Phase::Frozen } else { Phase::Ready };
        }
        let changed = c.view != before;
        drop(c);
        if changed {
            self.wake();
        }
    }

    fn look_for_question(&self, s: &Session, c: &mut Conn) {
        if c.answered == Some(s.abs_cursor()) {
            return;
        }
        let (line, above) = s.prompt_lines();
        let Some(a) = reading::asked(&c.progress, &line, &above) else {
            (c.asked, c.view.question) = (None, None);
            // Something waits that is not understood, or ssh does not write the log we read.
            let quiet = c.output_at.elapsed() > Duration::from_secs(4);
            let silent_log = c.progress == Progress::default() && c.born.elapsed() > Duration::from_secs(8);
            c.view.unclear = !c.progress.signed_in && quiet && (line.ends_with([':', '?']) || silent_log && !line.is_empty());
            return;
        };
        if c.asked.as_ref() == Some(&a) {
            return;
        }
        c.view.unclear = false;
        if a.ask == Ask::Trust && !a.on_the_way && c.accept.is_some() && a.key.as_ref().map(|k| &k.1) == c.accept.as_ref() {
            let answer = if a.takes_fingerprint { c.accept.clone().unwrap_or_default() } else { "yes".into() };
            c.view.trusted = true;
            return c.send(s, &a, &answer);
        }
        let mut locked = false;
        if !c.used_saved && matches!(a.ask, Ask::Password | Ask::Passphrase) {
            match self.saved_secret(s.credential, &c.progress, &a) {
                Ok(Some(secret)) => {
                    c.used_saved = true;
                    return c.send(s, &a, secret.expose());
                }
                Err(SecretError::Locked) => locked = true,
                _ => {}
            }
        }
        c.next_question += 1;
        c.view.question = Some(Question {
            id: c.next_question,
            ask: a.ask,
            host: a.host.clone().or_else(|| (!a.on_the_way).then(|| c.view.host.clone())),
            user: a.user.clone().or_else(|| (!a.on_the_way).then(|| c.view.user.clone())),
            words: a.words.clone(),
            key_kind: a.key.as_ref().map(|k| k.0.clone()),
            fingerprint: a.key.as_ref().map(|k| k.1.clone()),
            key_file: a.key_file.clone(),
            on_the_way: a.on_the_way,
            again: c.tried.contains(&a.line),
            locked,
        });
        c.asked = Some(a);
    }

    fn saved_secret(&self, credential: Option<Id>, p: &Progress, a: &Asked) -> Result<Option<crate::secrets::Secret>, SecretError> {
        let Some(id) = credential else { return Ok(None) };
        let auth = lock(&self.settings).library.credential(id).map(|c| c.auth.clone());
        let Some(auth) = auth.filter(|auth| saved_may_answer(p, a, auth)) else { return Ok(None) };
        match &auth {
            Auth::Password { secret: place } | Auth::Key { passphrase: place, .. } if *place != SecretPlace::Ask => self.secrets.load(id, *place),
            _ => Ok(None),
        }
    }

    /// The ssh process of a session is gone: say why, and what happens next.
    pub fn connection_ended(self: &Arc<Self>, s: &Arc<Session>) {
        let Some(conn) = &s.conn else { return };
        self.observe(s);
        let mut c = lock(conn);
        if c.own_log {
            let _ = std::fs::remove_file(&c.log);
        }
        let _ = std::fs::remove_file(c.once_file(s.id));
        if c.restart {
            drop(c);
            return self.start_again(s);
        }
        let auto = lock(&self.settings).auto_reconnect;
        (c.view.question, c.view.give_up_at, c.view.unclear) = (None, None, false);
        match c.view.phase {
            Phase::Connecting | Phase::Retrying => {
                // What ssh and programs on the way said on screen, not in the log.
                let screen = s.screen_text();
                for line in screen.lines().filter(|l| l.starts_with("ssh: ") || l.starts_with("Warning: ") || l.starts_with("Load key ")) {
                    c.progress.note(line);
                }
                let kind = c.progress.failure();
                // The user ran something that simply finished, such as ssh -V.
                if c.progress.exit == Some(0) {
                    c.view.phase = Phase::Ended;
                } else if c.view.phase == Phase::Retrying && kind.passes() {
                    self.next_try(s, &mut c, auto);
                } else {
                    self.fail(s, &mut c, kind);
                    if kind == Kind::Offline && auto {
                        c.view.retry_at = Some(epoch_ms(Instant::now() + OFFLINE_RETRY));
                        self.try_later(s, c.round, OFFLINE_RETRY);
                    }
                }
            }
            Phase::Ready | Phase::Frozen => {
                if c.ready_at.elapsed() > Duration::from_secs(60) {
                    c.tries = 0;
                }
                match c.progress.exit {
                    // Signed in, and the shell closed at once without a word from the user.
                    Some(code) if code != 0 && !c.typed && c.ready_at.elapsed() < Duration::from_secs(3) => self.fail(s, &mut c, Kind::Shell),
                    Some(_) => c.view.phase = Phase::Ended,
                    None => self.next_try(s, &mut c, auto),
                }
            }
            _ => {}
        }
        drop(c);
        self.fingerprint_saved_key(s);
        self.wake();
    }

    fn fail(&self, s: &Session, c: &mut Conn, kind: Kind) {
        c.view.phase = Phase::Failed;
        let p = &c.progress;
        c.view.failure = Some(Failure {
            kind,
            saved: None,
            received: (kind == Kind::Changed).then(|| p.received()).flatten(),
            report: p.report.clone(),
            weak: p.weak_option().map(|(option, alg)| format!("{option}=+{alg}")),
        });
        self.log(crate::hub::Source::System, "system", s.id, format!("could not connect ({kind:?})"));
    }

    /// Wait and try again, or give up.
    fn next_try(self: &Arc<Self>, s: &Arc<Session>, c: &mut Conn, auto: bool) {
        match RETRY_AFTER.get(c.tries).filter(|_| auto) {
            Some(&secs) => {
                c.tries += 1;
                let wait = Duration::from_secs(secs);
                (c.view.phase, c.view.attempt, c.view.retry_at) = (Phase::Lost, c.tries as u8, Some(epoch_ms(Instant::now() + wait)));
                self.try_later(s, c.round, wait);
            }
            None => (c.view.phase, c.view.retry_at) = (Phase::Down, None),
        }
        if c.view.phase == Phase::Down {
            self.log(crate::hub::Source::System, "system", s.id, "connection lost");
        }
    }

    fn try_later(self: &Arc<Self>, s: &Arc<Session>, round: u32, wait: Duration) {
        let (hub, s) = (self.clone(), s.clone());
        std::thread::spawn(move || {
            std::thread::sleep(wait);
            let Some(conn) = &s.conn else { return };
            {
                let mut c = lock(conn);
                if c.round != round || c.view.retry_at.is_none() || s.closed.load(Ordering::SeqCst) {
                    return;
                }
                c.view.phase = match c.view.phase {
                    Phase::Lost => Phase::Retrying,
                    Phase::Failed => Phase::Connecting,
                    _ => return,
                };
            }
            hub.start_again(&s);
        });
    }

    /// A new ssh process in the same terminal. What was on screen moves up into history.
    fn start_again(self: &Arc<Self>, s: &Arc<Session>) {
        let rows = s.parser.lock().unwrap_or_else(|e| e.into_inner()).screen().size().0.get();
        s.feed_local(&"\r\n".repeat(rows as usize));
        if let Err(e) = self.attach(s) {
            s.feed_local(&format!("[termshare] could not start ssh: {e}\r\n"));
            if let Some(conn) = &s.conn {
                let mut c = lock(conn);
                c.progress.note(&format!("Could not start ssh: {e}"));
                self.fail(s, &mut c, Kind::Other);
            }
        }
        self.wake();
    }

    /// The saved fingerprint of a changed key, read from the file ssh names.
    fn fingerprint_saved_key(&self, s: &Session) {
        let Some(conn) = &s.conn else { return };
        let Some((file, name)) = lock(conn).progress.saved_key() else { return };
        let Ok(out) = quiet("ssh-keygen").args(["-l", "-F", &name, "-f", &file]).output() else { return };
        let found = String::from_utf8_lossy(&out.stdout).split_whitespace().find(|w| w.starts_with("SHA256:")).map(str::to_string);
        if let Some(f) = lock(conn).view.failure.as_mut() {
            f.saved = found;
        }
    }

    // ---------- what the user does ----------

    /// Connect again: after a failure, a lost or a frozen connection.
    pub fn reconnect_now(self: &Arc<Self>, s: &Arc<Session>) {
        let Some(conn) = &s.conn else { return };
        let mut c = lock(conn);
        let alive = s.alive.load(Ordering::SeqCst);
        c.view.phase = match c.view.phase {
            Phase::Lost | Phase::Down | Phase::Frozen => Phase::Retrying,
            Phase::Failed | Phase::Ended => Phase::Connecting,
            _ => return,
        };
        (c.tries, c.view.attempt, c.view.retry_at) = (0, 1, None);
        if alive {
            c.restart = true;
            drop(c);
            s.kill();
        } else {
            drop(c);
            self.start_again(s);
        }
        self.wake();
    }

    pub fn stop_retrying(&self, s: &Session) {
        let Some(conn) = &s.conn else { return };
        let mut c = lock(conn);
        if !matches!(c.view.phase, Phase::Lost | Phase::Retrying | Phase::Frozen) {
            return;
        }
        (c.view.phase, c.view.retry_at, c.view.question) = (Phase::Down, None, None);
        let log = c.own_log.then(|| c.log.clone());
        drop(c);
        s.kill();
        if let Some(log) = log {
            let _ = std::fs::remove_file(log);
        }
        self.wake();
    }

    /// Type the user's answer, if ssh still asks exactly that question.
    pub fn answer_question(&self, s: &Session, question: u32, answer: &str, once: bool) -> Result<(), String> {
        let gone = || "SSH is not asking that any more.".to_string();
        let conn = s.conn.as_ref().ok_or_else(gone)?;
        let mut c = lock(conn);
        let asked = c.asked.clone().filter(|_| c.view.question.as_ref().is_some_and(|q| q.id == question)).ok_or_else(gone)?;
        let (line, above) = s.prompt_lines();
        if reading::asked(&c.progress, &line, &above).as_ref() != Some(&asked) || !s.alive.load(Ordering::SeqCst) {
            return Err(gone());
        }
        if asked.ask == Ask::Trust {
            let print = asked.key.as_ref().map(|k| k.1.clone()).ok_or_else(gone)?;
            c.view.trusted = true;
            if once && !asked.on_the_way {
                // Ask again in a run that saves the key to a file of its own.
                (c.once, c.restart, c.accept) = (true, true, Some(print));
                c.view.question = None;
                s.kill();
            } else {
                c.send(s, &asked, "yes");
            }
        } else {
            if answer.len() > 4096 || answer.chars().any(char::is_control) {
                return Err("That answer has characters that cannot be typed.".into());
            }
            c.send(s, &asked, answer);
        }
        drop(c);
        self.wake();
        Ok(())
    }

    /// The vault was unlocked: try the saved password for the question on screen.
    pub fn retry_saved(&self, s: &Session) {
        if let Some(conn) = &s.conn {
            let mut c = lock(conn);
            (c.used_saved, c.asked, c.view.question) = (false, None, None);
        }
        self.observe(s);
    }

    /// Replace the saved key of a server whose key changed. The user typed its name.
    pub fn replace_key(self: &Arc<Self>, s: &Arc<Session>, typed: &str) -> Result<(), String> {
        let not_now = || "There is no changed key to replace.".to_string();
        let conn = s.conn.as_ref().ok_or_else(not_now)?;
        let (file, name, print) = {
            let c = lock(conn);
            if c.view.failure.as_ref().is_none_or(|f| f.kind != Kind::Changed) {
                return Err(not_now());
            }
            if typed.trim() != c.view.host {
                return Err(format!("Type {} to replace its saved identity.", c.view.host));
            }
            let (file, name) = c.progress.saved_key().ok_or("SSH did not say where the old key is saved. Remove it in the terminal.")?;
            (file, name, c.progress.received())
        };
        let out = quiet("ssh-keygen").args(["-R", &name, "-f", &file]).output().map_err(|e| format!("Could not run ssh-keygen: {e}"))?;
        if !out.status.success() {
            return Err(format!("The old key was not removed: {}", String::from_utf8_lossy(&out.stderr).trim()));
        }
        self.log(crate::hub::Source::System, "you", s.id, format!("replaced the saved key of {name}"));
        lock(conn).accept = print;
        self.reconnect_now(s);
        Ok(())
    }

    /// Allow the old method an outdated server offers, for this host alone.
    pub fn allow_weak(self: &Arc<Self>, s: &Arc<Session>) -> Result<(), String> {
        let conn = s.conn.as_ref().ok_or("There is nothing to allow.")?;
        let option = lock(conn).view.failure.as_ref().and_then(|f| f.weak.clone()).ok_or("There is nothing to allow.")?;
        lock(conn).extra.extend(["-o".to_string(), option.clone()]);
        if let Some(id) = s.host {
            self.update_settings(|st| {
                if let Some(h) = st.library.host_mut(id)
                    && !h.extra_args.contains(&option)
                {
                    h.extra_args = format!("{} -o {option}", h.extra_args).trim().to_string();
                }
            });
        }
        self.log(crate::hub::Source::System, "you", s.id, format!("allowed {option} for this host"));
        self.reconnect_now(s);
        Ok(())
    }
}

/// The files of a session that is closed.
pub fn remove_logs(id: u32) {
    for name in ["", "once-"] {
        let end = if name.is_empty() { ".log" } else { "" };
        let _ = std::fs::remove_file(dir().join(format!("{name}{}-{id}{end}", std::process::id())));
    }
}

/// Remove log files an earlier run could not.
pub fn tidy() {
    let old = |m: std::fs::Metadata| m.modified().ok().and_then(|t| t.elapsed().ok()).is_some_and(|a| a > Duration::from_secs(24 * 60 * 60));
    for e in std::fs::read_dir(dir()).into_iter().flatten().flatten() {
        if e.metadata().is_ok_and(old) {
            let _ = std::fs::remove_file(e.path());
        }
    }
}
