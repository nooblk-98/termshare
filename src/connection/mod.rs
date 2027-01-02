//! How an ssh connection is doing. The system `ssh` stays the transport; its log says
//! how far it is, and the terminal shows what it asks. Nothing here replaces the
//! terminal: what is not understood is answered there, as always.

pub mod offer;
pub mod reading;

use crate::hub::{Hub, Session, split_args};
use crate::library::{Auth, Id, SecretPlace};
use crate::reuse;
use crate::secrets::{Secret, SecretError};
use crate::settings;
use crate::state::epoch_ms;
use reading::{Ask, Asked, Hush, Kind, Progress, STEPS};
use serde::Serialize;
use std::collections::HashSet;
use std::io::{Read, Seek};
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicU32, Ordering};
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
    /// Whether to keep the password that just worked.
    pub offer: Option<offer::Offer>,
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
    /// ssh runs through `termshare-ssh`, which writes the log for it.
    pub helped: bool,
    /// The line of a question that is left to the terminal, while it waits there.
    unclear_line: Option<String>,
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
    resized_at: Option<Instant>,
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
    held: Option<offer::Held>,
    /// The user said not now, or it is saved.
    no_offer: bool,
    /// Fingerprint the user already accepted, answered by itself when asked.
    accept: Option<String>,
    /// Connect once: accept the key without saving it, in a file of its own.
    once: bool,
    once_keys: PathBuf,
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

/// The fingerprint of the key saved for `name` in a known_hosts file.
fn fingerprint(file: &str, name: &str) -> Option<String> {
    let out = quiet("ssh-keygen").args(["-l", "-F", name, "-f", file]).output().ok()?;
    String::from_utf8_lossy(&out.stdout).split_whitespace().find(|w| w.starts_with("SHA256:")).map(str::to_string)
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
        static COUNT: AtomicU32 = AtomicU32::new(1);
        let once_keys = dir().join(format!("{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
        Conn {
            once_keys,
            view: ConnectionView { host, user, port, ..Default::default() },
            progress: Progress::default(),
            log: PathBuf::new(),
            helped: false,
            unclear_line: None,
            own_log: true,
            read_to: 0,
            partial: vec![],
            echo_all: false,
            round: 0,
            born: now,
            step_at: now,
            output_at: now,
            resized_at: None,
            typed_at: None,
            typed: false,
            ready_at: now,
            asked: None,
            next_question: 0,
            answered: None,
            tried: HashSet::new(),
            hush: Hush::Off,
            used_saved: false,
            held: None,
            no_offer: false,
            accept: None,
            once: false,
            extra: vec![],
            restart: false,
            tries: 0,
        }
    }

    /// Remove the files of this connection.
    pub fn remove_files(&self) {
        if self.own_log {
            let _ = std::fs::remove_file(&self.log);
        }
        let _ = std::fs::remove_file(self.proof());
        let _ = std::fs::remove_file(&self.once_keys);
    }

    /// The file ssh makes, through `LocalCommand`, once the server let the user in.
    fn proof(&self) -> PathBuf {
        self.once_keys.with_extension("in")
    }

    /// The log file to give to `termshare-ssh`.
    pub fn log_file(&self) -> &std::path::Path {
        &self.log
    }

    /// Start over for a new ssh process, and give its arguments. `helper` says that
    /// `termshare-ssh` is there to write the log.
    pub fn begin(&mut self, ssh_args: &str, helper: bool) -> Vec<String> {
        let mut user = split_args(ssh_args);
        // Quiet would silence the log too.
        user.retain(|a| a != "-q");
        let has = |name: &str| user.iter().any(|a| a.to_ascii_lowercase().contains(name));
        let named = user.iter().position(|a| a == "-E").and_then(|i| user.get(i + 1)).map(PathBuf::from);
        self.own_log = named.is_none();
        self.log = named.unwrap_or_else(|| self.once_keys.with_extension("log"));
        // A log the user asked for is left to ssh.
        self.helped = helper && self.own_log;
        if self.own_log {
            let _ = std::fs::create_dir_all(dir());
            let _ = std::fs::remove_file(&self.log);
            let _ = std::fs::remove_file(self.proof());
        }
        self.read_to = std::fs::metadata(&self.log).map_or(0, |m| m.len());
        self.echo_all = user.iter().any(|a| a.starts_with("-v"));

        let mut args: Vec<String> = vec!["-o".into(), "LogLevel=DEBUG1".into()];
        if self.helped {
            // ssh reads % as the start of a name to fill in. These come before the user's
            // options, as the first value of an option counts.
            let proof = self.proof().to_string_lossy().replace('%', "%%");
            args.extend(["-o".into(), "PermitLocalCommand=yes".into(), "-o".into(), format!("LocalCommand=echo 1>\"{proof}\"")]);
        } else if self.own_log {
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
            args.extend(["-o".into(), format!("UserKnownHostsFile=\"{}\"", self.once_keys.display())]);
        }
        args.extend(user);

        let now = Instant::now();
        self.progress = Progress::new(self.helped);
        self.unclear_line = None;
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
        let failed = f.seek(std::io::SeekFrom::Start(self.read_to)).is_err() || f.read_to_end(&mut new).is_err();
        // Looked at after reading: the proof is made before ssh reports the shell.
        if self.helped && !self.progress.proven {
            self.progress.proven = self.proof().exists();
        }
        if failed || new.is_empty() {
            return;
        }
        self.read_to += new.len() as u64;
        self.partial.extend_from_slice(&new);
        let Some(end) = self.partial.iter().rposition(|b| *b == b'\n') else { return };
        let whole: Vec<u8> = self.partial.drain(..=end).collect();
        for line in String::from_utf8_lossy(&whole).lines() {
            let shown = self.progress.read(line);
            // `termshare-ssh` has put them on screen itself. Added here they would not be
            // known to the console, which then writes the shell's prompt in the wrong place.
            if !self.helped
                && let Some(text) = shown.or_else(|| self.echo_all.then(|| line.to_string()))
            {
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
            // A repaint after a resize comes from this PC, not from the server.
            if c.resized_at.is_none_or(|t| t.elapsed() > Duration::from_millis(500)) {
                c.output_at = Instant::now();
            }
            if c.hush != Hush::Off {
                return c.hush.filter(data).into();
            }
        }
        data.into()
    }

    /// The user typed into the terminal.
    pub fn resized(&self) {
        if let Some(c) = &self.conn {
            lock(c).resized_at = Some(Instant::now());
        }
    }

    pub fn human_typed(&self, data: &[u8]) {
        // Only keys that a healthy shell shows or answers.
        if let Some(c) = &self.conn
            && data.iter().any(|b| *b == b'\r' || (*b >= b' ' && *b != 0x7f))
            && !data.starts_with(b"\x1b")
        {
            let mut c = lock(c);
            c.typed = true;
            // Typed by hand: what is held may not be what signs in.
            if c.signing_in() {
                c.held = None;
            }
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
        c.expire_typed();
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
        self.offer_typed(s);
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
            let nothing = Progress::new(c.helped);
            let silent_log = c.progress == nothing && c.born.elapsed() > Duration::from_secs(8);
            // Typing an answer makes the screen busy again. It is still the same question.
            let still = c.unclear_line.as_ref().is_some_and(|asked| line.starts_with(asked));
            c.view.unclear = !c.progress.signed_in && (still || quiet && (line.ends_with([':', '?']) || silent_log && !line.is_empty()));
            if !still {
                c.unclear_line = c.view.unclear.then_some(line);
            }
            return;
        };
        if c.asked.as_ref() == Some(&a) {
            return;
        }
        (c.view.unclear, c.unclear_line) = (false, None);
        if a.ask == Ask::Trust && !a.on_the_way && c.accept.is_some() && a.key.as_ref().map(|k| &k.1) == c.accept.as_ref() {
            let answer = if a.takes_fingerprint { c.accept.clone().unwrap_or_default() } else { "yes".into() };
            c.view.trusted = true;
            return c.send(s, &a, &answer);
        }
        let mut locked = false;
        if !c.used_saved && matches!(a.ask, Ask::Password | Ask::Passphrase) {
            match self.saved_secret(s.credential(), &c.progress, &a) {
                Ok(Some(secret)) => {
                    c.used_saved = true;
                    return c.send(s, &a, secret.expose());
                }
                Err(SecretError::Locked) => locked = true,
                _ => {}
            }
        }
        // Asked again, or for something else: what was typed before did not do it.
        if matches!(a.ask, Ask::Password | Ask::Passphrase) {
            c.held = None;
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
        c.forget_typed();
        // The once-only key file is needed again by the restart.
        if c.own_log {
            let _ = std::fs::remove_file(&c.log);
        }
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
        self.wake();
    }

    fn fail(&self, s: &Session, c: &mut Conn, kind: Kind) {
        c.view.phase = Phase::Failed;
        // The shell counted as open until the server closed it.
        if kind == Kind::Shell {
            c.view.done = 4;
            c.view.times.truncate(4);
        }
        let p = &c.progress;
        c.view.failure = Some(Failure {
            kind,
            saved: (kind == Kind::Changed).then(|| p.saved_key()).flatten().and_then(|(file, name)| fingerprint(&file, &name)),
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
            if c.tries > 0 {
                self.notify.lost(self, s, c.tries as u32);
            }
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
        drop(c);
        s.kill();
        self.remove_files(s);
        self.wake();
    }

    /// Type the user's answer, if ssh still asks exactly that question.
    pub fn answer_question(&self, s: &Session, question: u32, answer: &str, once: bool, save: bool) -> Result<(), String> {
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
            if matches!(asked.ask, Ask::Password | Ask::Passphrase) && !asked.on_the_way {
                let passphrase = asked.ask == Ask::Passphrase;
                c.held = Some(offer::Held { secret: Secret::new(answer), passphrase, save, at: Instant::now() });
            }
        }
        drop(c);
        self.wake();
        Ok(())
    }

    /// The vault was unlocked: answer every question that was waiting for it.
    pub fn retry_locked(&self) {
        for s in self.sessions() {
            if s.conn.as_ref().is_some_and(|c| lock(c).view.question.as_ref().is_some_and(|q| q.locked)) {
                self.retry_saved(&s);
            }
        }
    }

    /// Try the saved password for the question on screen.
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
        if let Some(id) = s.host() {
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

impl Hub {
    /// Delete what a connection kept on disk.
    pub fn remove_files(&self, s: &Session) {
        if let Some(c) = &s.conn {
            let mut c = lock(c);
            c.forget_typed();
            c.remove_files();
        }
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

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::settings::Settings;

    /// A hub whose ssh is the pretend one from `examples/fakessh.rs`, built by `cargo test`.
    pub(crate) fn fake_hub(settings: Settings) -> Arc<Hub> {
        let mut hub = Hub::new(settings, "t".into());
        let exe = std::env::current_exe().unwrap();
        // How deep the test program sits under target/debug depends on the Cargo version.
        let name = format!("examples/fakessh{}", std::env::consts::EXE_SUFFIX);
        let fake = exe.ancestors().map(|d| d.join(&name)).find(|f| f.exists()).expect("build it first: cargo build --example fakessh");
        Arc::get_mut(&mut hub).unwrap().ssh_program = fake.to_string_lossy().into_owned();
        hub
    }

    pub(crate) fn until(s: &Session, what: &str, f: impl Fn(&ConnectionView) -> bool) -> ConnectionView {
        let from = Instant::now();
        loop {
            let view = s.connection().unwrap();
            if f(&view) {
                return view;
            }
            assert!(from.elapsed() < Duration::from_secs(40), "waited for {what}: {view:?}\n{}", s.screen_text());
            std::thread::sleep(Duration::from_millis(40));
        }
    }

    /// As `fake_hub`, with ssh run through `termshare-ssh` as on Windows.
    #[cfg(windows)]
    fn helped_hub() -> Arc<Hub> {
        let mut hub = fake_hub(Settings::default());
        let exe = std::env::current_exe().unwrap();
        let helper = exe.ancestors().map(|d| d.join("termshare-ssh.exe")).find(|f| f.exists()).expect("build it first: cargo build --bin termshare-ssh");
        Arc::get_mut(&mut hub).unwrap().ssh_helper = Some(helper);
        hub
    }

    #[cfg(windows)]
    #[test]
    fn through_the_helper_questions_are_asked_and_the_sign_in_is_proven() {
        let hub = helped_hub();
        forget_key("first.helper");
        let s = hub.spawn(Some("me@first.helper"), false).unwrap();
        let q = asks(&s, Ask::Trust, 0);
        hub.answer_question(&s, q.id, "", false, false).unwrap();
        assert!(ready(&s).trusted);
        assert!(s.screen_text().contains("Permanently added"), "the helper shows it: {}", s.screen_text());
        hub.remove(s.id);

        let s = hub.spawn(Some("deploy@password.test"), false).unwrap();
        let q = asks(&s, Ask::Password, 0);
        hub.answer_question(&s, q.id, "letmein", false, false).unwrap();
        assert_eq!(ready(&s).done, 5);
        s.write_human(b"exit\r");
        until(&s, "the end", |v| v.phase == Phase::Ended);
        hub.remove(s.id);
    }

    #[cfg(windows)]
    #[test]
    fn a_banner_that_claims_a_sign_in_is_not_believed() {
        let hub = helped_hub();
        let s = hub.spawn(Some("me@impostor.test"), false).unwrap();
        let q = asks(&s, Ask::Password, 0);
        std::thread::sleep(Duration::from_millis(800));
        assert!(s.signing_in(), "agents stay out: {}", s.screen_text());
        hub.answer_question(&s, q.id, "letmein", false, false).unwrap();
        ready(&s);
        hub.remove(s.id);
    }

    /// The pretend ssh remembers keys in the folder of this test run. An earlier run with
    /// the same process number may have left one there.
    fn forget_key(host: &str) {
        let _ = std::fs::remove_file(settings::data_dir().join(format!("fake-known-{host}")));
    }

    fn asks(s: &Session, ask: Ask, after: u32) -> Question {
        until(s, "a question", |v| v.question.as_ref().is_some_and(|q| q.ask == ask && q.id > after)).question.unwrap()
    }

    fn fails(s: &Session) -> Failure {
        until(s, "a failure", |v| v.phase == Phase::Failed).failure.unwrap()
    }

    fn ready(s: &Session) -> ConnectionView {
        until(s, "the shell", |v| v.phase == Phase::Ready)
    }

    #[test]
    fn a_password_is_asked_typed_once_and_never_kept() {
        let hub = fake_hub(Settings::default());
        let s = hub.spawn(Some("deploy@password.test"), false).unwrap();
        let q = asks(&s, Ask::Password, 0);
        assert_eq!((q.user.as_deref(), q.host.as_deref(), q.again), (Some("deploy"), Some("password.test"), false));
        assert!(s.signing_in() && !s.is_idle());
        assert_eq!(s.connection().unwrap().done, 3);

        hub.answer_question(&s, q.id, "wrong-one", false, false).unwrap();
        assert!(hub.answer_question(&s, q.id, "twice", false, false).is_err(), "one answer for each question");
        let q = asks(&s, Ask::Password, q.id);
        assert!(q.again);
        assert!(hub.answer_question(&s, q.id, "line\rbreak", false, false).is_err());
        hub.answer_question(&s, q.id, "letmein", false, false).unwrap();
        let v = ready(&s);
        assert_eq!((v.done, v.times.len()), (5, 5));
        assert!(!s.signing_in());
        // The pretend server echoes what it reads, so this also checks the echo filter.
        let (bytes, _) = s.raw.lock().unwrap().since(0);
        let seen = String::from_utf8_lossy(&bytes).into_owned();
        assert!(!seen.contains("letmein") && !seen.contains("wrong-one"), "{seen}");
        assert!(seen.contains("Permission denied, please try again."), "what ssh logs for the user is on screen");
        assert!(hub.activity.lock().unwrap().iter().all(|e| !e.text.contains("letmein")));
        hub.remove(s.id);
    }

    #[test]
    fn a_new_key_can_be_trusted_once_or_for_good() {
        let hub = fake_hub(Settings::default());
        forget_key("first.test");
        let open = || hub.spawn(Some("me@first.test"), false).unwrap();
        let s = open();
        let q = asks(&s, Ask::Trust, 0);
        assert!(q.fingerprint.as_deref().unwrap().starts_with("SHA256:") && q.key_kind.as_deref() == Some("ED25519"));
        hub.answer_question(&s, q.id, "", true, false).unwrap();
        assert!(ready(&s).trusted);
        hub.remove(s.id);
        // "Once" did not save the key, so it is asked again.
        let s = open();
        let q = asks(&s, Ask::Trust, 0);
        hub.answer_question(&s, q.id, "", false, false).unwrap();
        ready(&s);
        hub.remove(s.id);
        let s = open();
        assert!(!ready(&s).trusted);
        hub.remove(s.id);
    }

    #[test]
    fn a_changed_key_is_only_replaced_by_typing_the_name() {
        let hub = fake_hub(Settings::default());
        let s = hub.spawn(Some("me@changed.test"), false).unwrap();
        let f = fails(&s);
        assert_eq!(f.kind, Kind::Changed);
        assert!(f.saved.is_some() && f.received.is_some() && f.saved != f.received, "{f:?}");
        assert!(hub.replace_key(&s, "yes").is_err());
        hub.replace_key(&s, "changed.test").unwrap();
        assert!(ready(&s).trusted, "the key that was shown is accepted by itself");
        hub.remove(s.id);
    }

    #[test]
    fn failures_come_with_their_kind() {
        let hub = fake_hub(Settings { auto_reconnect: false, ..Default::default() });
        for (host, kind) in [
            ("refused", Kind::Refused),
            ("notfound", Kind::NotFound),
            ("offline", Kind::Offline),
            ("credential", Kind::Credential),
            ("nokey", Kind::NoKey),
            ("locked", Kind::Locked),
            ("shell", Kind::Shell),
        ] {
            let s = hub.spawn(Some(&format!("me@{host}.test")), false).unwrap();
            assert_eq!(fails(&s).kind, kind, "{host}");
            assert!(s.signing_in(), "agents stay out after a failure");
            hub.remove(s.id);
        }
    }

    #[test]
    fn an_old_server_can_be_allowed() {
        let hub = fake_hub(Settings::default());
        let s = hub.spawn(Some("me@cipher.test"), false).unwrap();
        assert_eq!(fails(&s).weak.as_deref(), Some("KexAlgorithms=+diffie-hellman-group14-sha1"));
        hub.allow_weak(&s).unwrap();
        ready(&s);
        hub.remove(s.id);
    }

    #[test]
    fn a_lost_line_comes_back_and_an_exit_does_not() {
        let hub = fake_hub(Settings::default());
        let s = hub.spawn(Some("me@ok.test"), false).unwrap();
        ready(&s);
        s.write_human(b"drop\r");
        let v = until(&s, "the loss", |v| v.phase == Phase::Lost);
        assert!(v.attempt == 1 && v.retry_at.is_some());
        ready(&s);
        s.write_human(b"exit\r");
        until(&s, "the end", |v| v.phase == Phase::Ended);
        hub.reconnect(s.id);
        ready(&s);

        s.write_human(b"freeze\r");
        std::thread::sleep(Duration::from_millis(700));
        s.write_human(b"ls\r");
        until(&s, "frozen", |v| v.phase == Phase::Frozen);
        hub.stop_retrying(&s);
        assert_eq!(s.connection().unwrap().phase, Phase::Down);
        std::thread::sleep(Duration::from_millis(600));
        assert_eq!(s.connection().unwrap().phase, Phase::Down, "nothing starts again by itself");
        hub.remove(s.id);
    }

    fn offered(s: &Session) -> offer::Offer {
        until(s, "the offer", |v| v.offer.is_some()).offer.unwrap()
    }

    fn sign_in(hub: &Arc<Hub>, args: &str, save: bool) -> Arc<Session> {
        let s = hub.spawn(Some(args), false).unwrap();
        let q = asks(&s, Ask::Password, 0);
        hub.answer_question(&s, q.id, "wrong-one", false, save).unwrap();
        let q = asks(&s, Ask::Password, q.id);
        assert!(s.connection().unwrap().offer.is_none(), "a refused password is not offered");
        hub.answer_question(&s, q.id, "letmein", false, save).unwrap();
        ready(&s);
        std::thread::sleep(Duration::from_millis(300));
        assert!(!s.screen_text().contains("letmein"), "the password is on screen: {}", s.screen_text());
        s
    }

    #[test]
    fn a_typed_password_is_kept_only_when_the_user_says_so() {
        let mut settings = Settings::default();
        settings.vault.keep_new = SecretPlace::Vault;
        let mut hub = fake_hub(settings);
        // A vault of its own: other tests make and remove the usual one.
        let dir = crate::secrets::tests::temp_dir("offer");
        Arc::get_mut(&mut hub).unwrap().secrets = crate::secrets::Secrets::at(dir);
        let library = || lock(&hub.settings).library.clone();

        let s = sign_in(&hub, "me@password.test", false);
        let o = offered(&s);
        assert_eq!((o.user.as_str(), o.host.as_str(), o.adds_host, o.vault, o.saved), ("me", "password.test", true, true, false));
        // There is no vault yet: nothing is made.
        assert!(hub.save_offered(&s).is_err());
        assert!(library().hosts.is_empty() && library().credentials.is_empty(), "no half-made login");

        let master = crate::secrets::tests::random_secret();
        hub.secrets.create_vault(&master).unwrap();
        hub.save_offered(&s).unwrap();
        let lib = library();
        let (host, login) = (&lib.hosts[0], &lib.credentials[0]);
        assert_eq!((lib.hosts.len(), lib.credentials.len(), host.address.as_str(), host.user.as_str()), (1, 1, "password.test", "me"));
        assert_eq!((s.host(), s.credential(), host.default_credential), (Some(host.id), Some(login.id), Some(login.id)));
        assert_eq!(login.auth, Auth::Password { secret: SecretPlace::Vault });
        assert_eq!(hub.secrets.load(login.id, SecretPlace::Vault).unwrap().unwrap().expose(), "letmein");
        assert!(!format!("{:?} {:?}", s.connection(), lib).contains("letmein"));
        hub.remove(s.id);

        // The same server again signs in by itself, with no offer and no second host.
        let s = hub.spawn(Some("me@password.test"), false).unwrap();
        let q = asks(&s, Ask::Password, 0);
        hub.answer_question(&s, q.id, "letmein", false, false).unwrap();
        ready(&s);
        offered(&s);
        hub.dismiss_offer(&s);
        assert!(s.connection().unwrap().offer.is_none() && hub.save_offered(&s).is_err(), "not now drops it");
        assert_eq!(library().hosts.len(), 1);
        hub.remove(s.id);
    }

    #[cfg(windows)]
    #[test]
    fn a_ticked_password_is_kept_for_the_saved_host_once_it_works() {
        let mut settings = Settings::default();
        let lib = &mut settings.library;
        let host = lib.put_host(crate::library::Host { address: "password.test".into(), port: 22, user: "me".into(), ..Default::default() }, &[]).unwrap();
        let login = lib.put_credential(crate::library::Credential { id: 0, name: "Admin".into(), user: "me".into(), auth: Auth::Password { secret: SecretPlace::Ask }, global: false }).unwrap();
        lib.host_mut(host).unwrap().credentials.push(login);
        let hub = fake_hub(settings);

        let s = sign_in(&hub, "me@password.test", true);
        until(&s, "saved", |v| v.offer.as_ref().is_some_and(|o| o.saved));
        let lib = lock(&hub.settings).library.clone();
        let place = lib.credential(login).unwrap().auth.secret_place();
        let kept = hub.secrets.load(login, SecretPlace::System);
        hub.secrets.remove(login, SecretPlace::System).unwrap();
        assert_eq!((lib.hosts.len(), lib.credentials.len(), place), (1, 1, SecretPlace::System), "nothing new was made");
        assert_eq!(kept.unwrap().unwrap().expose(), "letmein");
        assert_eq!((s.host(), s.credential()), (Some(host), Some(login)));
        hub.remove(s.id);
    }

    #[test]
    fn a_question_that_is_not_understood_is_left_to_the_terminal() {
        let hub = fake_hub(Settings::default());
        let s = hub.spawn(Some("me@weird.test"), false).unwrap();
        until(&s, "the terminal", |v| v.unclear);
        assert!(s.signing_in());
        for key in [b"f", b"i", b"s", b"h"] {
            s.write_human(key);
            std::thread::sleep(Duration::from_millis(400));
            assert!(s.connection().unwrap().unclear, "typing keeps the terminal: {}", s.screen_text());
        }
        s.write_human(b"\r");
        ready(&s);
        hub.remove(s.id);
    }

    #[test]
    fn saved_passwords_answer_only_their_own_server() {
        let mut p = Progress::default();
        p.read("debug1: Authenticating to web-02:22 as 'deploy'");
        p.read("debug1: SSH2_MSG_NEWKEYS received");
        let ask = |ask, user: Option<&str>, host: Option<&str>, on_the_way| Asked {
            ask,
            line: String::new(),
            on_the_way,
            user: user.map(Into::into),
            host: host.map(Into::into),
            words: String::new(),
            key: None,
            takes_fingerprint: false,
            key_file: Some("C:\\keys\\id_ed25519".into()),
        };
        let password = Auth::Password { secret: SecretPlace::System };
        assert!(saved_may_answer(&p, &ask(Ask::Password, Some("deploy"), Some("web-02"), false), &password));
        assert!(saved_may_answer(&p, &ask(Ask::Password, None, None, false), &password), "the server's plain 'Password:'");
        assert!(!saved_may_answer(&p, &ask(Ask::Password, Some("deploy"), Some("bastion"), false), &password));
        assert!(!saved_may_answer(&p, &ask(Ask::Password, Some("root"), Some("web-02"), false), &password));
        assert!(!saved_may_answer(&p, &ask(Ask::Password, Some("deploy"), Some("web-02"), true), &password), "a server on the way");
        assert!(!saved_may_answer(&p, &ask(Ask::Code, None, None, false), &password));
        let key = |path: &str| Auth::Key { path: path.into(), passphrase: SecretPlace::System };
        assert!(saved_may_answer(&p, &ask(Ask::Passphrase, None, None, false), &key("C:/keys/id_ed25519")));
        assert!(!saved_may_answer(&p, &ask(Ask::Passphrase, None, None, false), &key("C:/keys/other")));
    }
}
