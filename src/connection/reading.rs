//! Reads what ssh reports: its own log (`-E`), and the line it waits at in the terminal.
//!
//! The log is written by ssh itself, so it decides how far a connection is. The terminal
//! also shows text the server chose, so a prompt there only counts when the log says ssh
//! is at a point where it asks.

use serde::Serialize;
use ts_rs::TS;

/// How many steps a connection has: reach, check identity, encrypt, sign in, open the shell.
pub const STEPS: usize = 5;
/// Most lines kept for "What SSH reported".
const REPORT: usize = 30;

/// What the log of one connection said so far.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Progress {
    /// The way leads over another program or server.
    pub proxied: bool,
    /// The server answered as an SSH server.
    pub reached: bool,
    /// The address ssh dials, and its port.
    pub addr: Option<String>,
    pub port: Option<u16>,
    /// Name and login as ssh uses them, after its config file was read.
    pub host: Option<String>,
    pub user: Option<String>,
    /// Type and fingerprint of the key the server showed.
    pub key: Option<(String, String)>,
    /// That key is the saved one.
    pub known: bool,
    pub encrypted: bool,
    /// Sign-in method ssh tries now.
    pub method: Option<String>,
    pub signed_in: bool,
    /// ssh's report also carries the server's banner, so it cannot say alone that the
    /// sign-in worked. `proven` has to say so too.
    pub needs_proof: bool,
    /// ssh ran our command on this PC, which it only does after a sign-in.
    pub proven: bool,
    /// The terminal part has begun.
    pub interactive: bool,
    /// Set when the remote side ended by itself. Not set when the line broke.
    pub exit: Option<i32>,
    /// Counts connection tries, one for each address of the host.
    pub dials: u32,
    /// Messages meant for the user.
    pub report: Vec<String>,
    /// The server said goodbye: what follows may be its own text.
    over: bool,
}

/// `host` and `port` from "web:22" or "fe80::1:22".
fn host_port(s: &str) -> Option<(String, u16)> {
    let (h, p) = s.rsplit_once(':')?;
    Some((h.to_string(), p.parse().ok()?))
}

/// The text between two marks.
fn between<'a>(s: &'a str, from: &str, to: &str) -> Option<&'a str> {
    let rest = &s[s.find(from)? + from.len()..];
    Some(&rest[..rest.find(to)?])
}

impl Progress {
    pub fn new(needs_proof: bool) -> Progress {
        Progress { needs_proof, ..Default::default() }
    }

    /// Take one line of the log. Returns the text when ssh would have shown it on screen.
    pub fn read(&mut self, line: &str) -> Option<String> {
        let line = line.trim_end();
        if self.over || line.is_empty() {
            return None;
        }
        let Some(note) = line.strip_prefix("debug1: ") else {
            // The rest is only there because the log is more talkative than the screen.
            if line.starts_with("debug") || ["Transferred: ", "Bytes per second: ", "Pseudo-terminal "].iter().any(|x| line.starts_with(x)) {
                return None;
            }
            if line.starts_with("Authenticated to ") {
                self.accept_sign_in();
                return None;
            }
            self.note(line);
            self.over = line.starts_with("Received disconnect from ");
            return Some(line.chars().filter(|c| !c.is_control()).collect());
        };
        self.progress(note);
        None
    }

    /// Keep a message for "What SSH reported".
    pub fn note(&mut self, line: &str) {
        let text: String = line.trim_matches(['@', ' ']).chars().filter(|c| !c.is_control()).take(400).collect();
        if !text.is_empty() && self.report.len() < REPORT && !self.report.contains(&text) {
            self.report.push(text);
        }
    }

    fn progress(&mut self, note: &str) {
        if let Some(rest) = note.strip_prefix("Connecting to ") {
            // "Connecting to web-02 [10.20.1.12] port 22."
            self.addr = between(rest, "[", "]").map(str::to_string);
            self.port = rest.rsplit(' ').next().and_then(|p| p.trim_end_matches('.').parse().ok());
            self.dials += 1;
        } else if note.starts_with("Executing proxy command") || note.starts_with("Setting implicit ProxyCommand") {
            self.proxied = true;
        } else if note.starts_with("Remote protocol version") {
            self.reached = true;
        } else if let Some(rest) = note.strip_prefix("Authenticating to ") {
            // "Authenticating to web-02:22 as 'deploy'"
            if let Some((at, user)) = rest.split_once(" as '") {
                self.user = Some(user.trim_end_matches('\'').to_string());
                if let Some((h, p)) = host_port(at) {
                    self.host = Some(h);
                    self.port = Some(p);
                }
            }
        } else if let Some(rest) = note.strip_prefix("Server host key: ") {
            let mut words = rest.split(' ');
            if let (Some(kind), Some(print)) = (words.next(), words.next()) {
                self.key = Some((key_name(kind), print.to_string()));
            }
        } else if note.contains(" is known and matches the ") {
            self.known = true;
        } else if note.starts_with("SSH2_MSG_NEWKEYS received") {
            self.encrypted = true;
        } else if let Some(m) = note.strip_prefix("Next authentication method: ") {
            self.method = Some(m.to_string());
        } else if note.starts_with("Authentication succeeded (") {
            self.accept_sign_in();
        } else if note.starts_with("Entering interactive session") {
            // "Authenticated to" may have been read before the proof was there.
            if self.proven {
                self.accept_sign_in();
            }
            self.interactive = self.signed_in;
        } else if note.contains("mux_client_request_session: master session id") && !self.needs_proof {
            // A connection that was already open is shared.
            (self.reached, self.encrypted, self.signed_in, self.interactive) = (true, true, true, true);
        } else if let Some(code) = note.strip_prefix("Exit status ") {
            self.exit = code.parse().ok().filter(|c| *c >= 0);
        }
    }

    fn accept_sign_in(&mut self) {
        self.signed_in = self.encrypted && (self.proven || !self.needs_proof);
    }

    /// Steps that are finished, without the last one.
    pub fn done(&self) -> usize {
        if self.signed_in {
            4
        } else if self.encrypted {
            3
        } else if self.known {
            2
        } else {
            self.reached as usize
        }
    }

    fn says(&self, text: &str) -> bool {
        self.report.iter().any(|l| l.contains(text))
    }

    /// Why ssh gave up before the shell was open.
    pub fn failure(&self) -> Kind {
        if self.signed_in {
            Kind::Shell
        } else if !self.encrypted && self.says("HOST IDENTIFICATION HAS CHANGED") {
            Kind::Changed
        } else if self.says("Too many authentication failures") || self.says("Not allowed at this time") {
            Kind::Locked
        } else if self.says("no matching ") && self.says("Their offer:") {
            Kind::Cipher
        } else if self.encrypted && self.says("Permission denied") {
            // ssh only warns about a key file it cannot find, then fails to sign in.
            if self.says("not accessible: No such file") { Kind::NoKey } else { Kind::Credential }
        } else if self.says("Host key verification failed") {
            Kind::NotTrusted
        } else if self.says("Could not resolve hostname") {
            Kind::NotFound
        } else if self.says("Connection refused") {
            Kind::Refused
        } else if self.says("etwork is unreachable") || self.says("Network is down") {
            Kind::Offline
        } else if self.says("timed out") || self.says("No route to host") {
            Kind::Timeout
        } else if self.proxied && !self.reached {
            Kind::Jump
        } else {
            Kind::Other
        }
    }

    /// The option that would allow what an old server offers, such as
    /// ("KexAlgorithms", "diffie-hellman-group14-sha1"). Only methods ssh still knows.
    pub fn weak_option(&self) -> Option<(&'static str, &'static str)> {
        /// Best first. ssh has these built in, but turned off.
        const KEX: &[&str] = &["diffie-hellman-group14-sha1", "diffie-hellman-group-exchange-sha1", "diffie-hellman-group1-sha1"];
        const HOST_KEY: &[&str] = &["ssh-rsa"];
        const CIPHER: &[&str] = &["aes256-cbc", "aes192-cbc", "aes128-cbc", "3des-cbc"];
        const MAC: &[&str] = &["hmac-sha1", "hmac-sha1-96", "hmac-md5", "hmac-md5-96"];
        let line = self.report.iter().find(|l| l.contains("no matching "))?;
        let (what, offer) = between(line, "no matching ", " found").zip(line.split_once("Their offer:"))?;
        let (option, known) = match what {
            "key exchange method" => ("KexAlgorithms", KEX),
            "host key type" => ("HostKeyAlgorithms", HOST_KEY),
            "cipher" => ("Ciphers", CIPHER),
            "MAC" => ("MACs", MAC),
            _ => return None,
        };
        let offered: Vec<&str> = offer.1.trim().split(',').collect();
        known.iter().find(|k| offered.contains(*k)).map(|k| (option, *k))
    }

    /// File and host name under which the changed key was saved.
    pub fn saved_key(&self) -> Option<(String, String)> {
        let spot = self.report.iter().find(|l| l.starts_with("Offending ") && l.contains(" key in "))?;
        let (file, _line) = spot.split_once(" key in ")?.1.rsplit_once(':')?;
        let name = self.report.iter().find_map(|l| between(l, "-R \"", "\"")).map(str::to_string).or_else(|| {
            let host = self.host.clone()?;
            Some(match self.port {
                Some(p) if p != 22 => format!("[{host}]:{p}"),
                _ => host,
            })
        })?;
        Some((file.to_string(), name))
    }

    /// Fingerprint of a changed key as the warning states it.
    pub fn received(&self) -> Option<String> {
        self.key.as_ref().map(|k| k.1.clone()).or_else(|| self.report.iter().find(|l| l.starts_with("SHA256:")).map(|l| l.trim_end_matches('.').to_string()))
    }
}

/// "ED25519" for "ssh-ed25519".
fn key_name(kind: &str) -> String {
    let k = kind.trim_start_matches("ssh-").trim_start_matches("sk-").split("-cert").next().unwrap_or(kind);
    if k.starts_with("ecdsa") || k.starts_with("ssh-ecdsa") { "ECDSA".into() } else { k.split('@').next().unwrap_or(k).trim_start_matches("ssh-").to_uppercase() }
}

/// Why a connection did not come up.
#[derive(Serialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum Kind {
    Offline,
    NotFound,
    Timeout,
    Refused,
    /// The server shows another key than the saved one.
    Changed,
    /// The user did not trust the key.
    NotTrusted,
    Cipher,
    Credential,
    /// The key file is not there.
    NoKey,
    /// Too many tries.
    Locked,
    Shell,
    /// A server on the way did not let ssh through.
    Jump,
    Other,
}

impl Kind {
    /// The network is to blame, so trying again later can help.
    pub fn passes(self) -> bool {
        matches!(self, Kind::Offline | Kind::NotFound | Kind::Timeout | Kind::Refused | Kind::Jump | Kind::Other)
    }
}

/// What ssh waits for.
#[derive(Serialize, TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum Ask {
    /// Is this the right server?
    Trust,
    Password,
    /// Passphrase of a key file.
    Passphrase,
    /// PIN of a security key.
    Pin,
    Code,
    /// Anything else the server asks at sign-in, in its own words.
    Other,
}

/// A question ssh asks right now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    pub ask: Ask,
    /// The line on screen.
    pub line: String,
    /// It comes from a server on the way, not from the one the user wants.
    pub on_the_way: bool,
    /// Who asks: login and host when ssh names them.
    pub user: Option<String>,
    pub host: Option<String>,
    /// The server's own words, for `Code` and `Other`.
    pub words: String,
    /// Type and fingerprint, for `Trust`.
    pub key: Option<(String, String)>,
    /// ssh takes the fingerprint itself as the answer.
    pub takes_fingerprint: bool,
    pub key_file: Option<String>,
}

/// The question at `line`, where the cursor waits. `above` is the text over it.
pub fn asked(p: &Progress, line: &str, above: &[String]) -> Option<Asked> {
    let line = line.trim();
    if p.signed_in || line.is_empty() {
        return None;
    }
    // Until the server itself answered, only the ssh of a server on the way can ask.
    let on_the_way = !p.reached;
    if on_the_way && !p.proxied {
        return None;
    }
    let base = Asked {
        ask: Ask::Other,
        line: line.to_string(),
        on_the_way,
        user: None,
        host: None,
        words: String::new(),
        key: None,
        takes_fingerprint: false,
        key_file: None,
    };

    let sure = line.starts_with("Are you sure you want to continue connecting (yes/no");
    if sure || line.starts_with("Please type 'yes', 'no'") {
        let text = above.join("\n");
        let on_screen = || {
            let print = text.split_whitespace().rev().find(|w| w.starts_with("SHA256:"))?.trim_end_matches('.').to_string();
            let kind = above.iter().rev().find_map(|l| l.split_once(" key fingerprint is").map(|k| k.0.trim().to_string()))?;
            Some((kind, print))
        };
        let key = if on_the_way { on_screen() } else { p.key.clone().filter(|_| !p.known && !p.encrypted) };
        let host = between(&text, "The authenticity of host '", "'").map(|h| h.split(" (").next().unwrap_or(h).to_string());
        return key.map(|key| Asked { ask: Ask::Trust, host, key: Some(key), takes_fingerprint: line.contains("fingerprint"), ..base });
    }

    let signing_in = on_the_way || (p.encrypted && p.method.is_some());
    if !signing_in {
        return None;
    }
    let method = p.method.as_deref().unwrap_or("");
    if on_the_way || method == "publickey" {
        if let Some(file) = between(line, "Enter passphrase for key '", "':").or_else(|| between(line, "Enter passphrase for ", ":")) {
            return Some(Asked { ask: Ask::Passphrase, key_file: Some(file.to_string()), ..base });
        }
        if line.starts_with("Enter PIN for ") && line.ends_with(':') {
            return Some(Asked { ask: Ask::Pin, key_file: between(line, " key ", ":").map(str::to_string), ..base });
        }
    }
    if (on_the_way || method == "password")
        && let Some((user, host)) = line.strip_suffix("'s password:").and_then(|who| who.rsplit_once('@'))
    {
        return Some(Asked { ask: Ask::Password, user: Some(user.to_string()), host: Some(host.to_string()), ..base });
    }
    // Newer versions put "(user@host) " before whatever the server wants to ask.
    let named = line.strip_prefix('(').and_then(|r| r.split_once(") ")).and_then(|(who, words)| Some((who.rsplit_once('@')?, words)));
    let interactive = method == "keyboard-interactive" && !on_the_way && line.ends_with([':', '?']);
    // Changing an expired password asks "... old password:" and the like.
    if !interactive && !(on_the_way && named.is_some()) && !(method == "password" && line.ends_with("password:")) {
        return None;
    }
    let (who, words) = match named {
        Some((who, words)) => (Some(who), words),
        None => (None, line),
    };
    Some(Asked {
        ask: kind_of(words),
        user: who.map(|w| w.0.to_string()),
        host: who.map(|w| w.1.to_string()),
        words: words.chars().filter(|c| !c.is_control()).take(200).collect(),
        ..base
    })
}

/// Sort the server's own words. Only a plain request for the password counts as one.
fn kind_of(words: &str) -> Ask {
    let w = words.to_lowercase();
    let any = |list: &[&str]| list.iter().any(|x| w.contains(x));
    if any(&["code", "token", "otp", "verification", "one-time", "authenticator", "2fa", "two-factor"]) {
        Ask::Code
    } else if any(&["password"]) && !any(&["new", "old", "current", "retype", "again", "change", "expired"]) {
        Ask::Password
    } else {
        Ask::Other
    }
}

/// True when the terminal waits for hidden typing, where no echo is normal.
pub fn hides_typing(line: &str) -> bool {
    line.trim_end().ends_with(':')
}

/// Takes the typed answer out of the output, in case the other end echoes it. Everything
/// printed before the line ends is the echo; escape sequences pass through.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hush {
    #[default]
    Off,
    Text,
    Escape,
    Sequence,
}

impl Hush {
    pub fn filter(&mut self, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(data.len());
        for &b in data {
            *self = match (*self, b) {
                (Hush::Off, _) | (Hush::Text, b'\r' | b'\n') => Hush::Off,
                (Hush::Text, 0x1b) => Hush::Escape,
                // Backspaces redraw the echo.
                (Hush::Text, _) => continue,
                (Hush::Escape, b'[') => Hush::Sequence,
                (Hush::Escape, _) => Hush::Text,
                // The cursor moves elsewhere: the line is over.
                (Hush::Sequence, b'H' | b'f') => Hush::Off,
                (Hush::Sequence, 0x40..=0x7e) => Hush::Text,
                (Hush::Sequence, _) => Hush::Sequence,
            };
            out.push(b);
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HELLO: &str = "debug1: Connecting to web-02 [10.20.1.12] port 2222.\ndebug1: Connection established.\ndebug1: Remote protocol version 2.0, remote software version OpenSSH_9.6p1\ndebug1: Authenticating to web-02:2222 as 'deploy'\ndebug1: Server host key: ssh-ed25519 SHA256:q7Jx1vTnR0bWm4KcUe82sYpLd6HgZaQf3iMoXt5Nw9E\n";
    const KNOWN: &str = "debug1: Host '[web-02]:2222' is known and matches the ED25519 host key.\ndebug1: SSH2_MSG_NEWKEYS sent\ndebug1: SSH2_MSG_NEWKEYS received\n";

    fn read(parts: &[&str]) -> Progress {
        let mut p = Progress::default();
        parts.iter().flat_map(|t| t.lines()).for_each(|l| {
            p.read(l);
        });
        p
    }

    fn ask(p: &Progress, line: &str) -> Option<Ask> {
        asked(p, line, &[]).map(|a| a.ask)
    }

    #[test]
    fn steps_follow_the_log() {
        let p = read(&[HELLO]);
        assert_eq!((p.done(), p.addr.as_deref(), p.port), (1, Some("10.20.1.12"), Some(2222)));
        assert_eq!((p.user.as_deref(), p.host.as_deref()), (Some("deploy"), Some("web-02")));
        assert_eq!(p.key.as_ref().unwrap().0, "ED25519");
        assert_eq!(read(&[HELLO, KNOWN]).done(), 3);
        let p = read(&[HELLO, KNOWN, "debug1: Next authentication method: publickey\nAuthenticated to web-02 ([10.20.1.12]:2222) using \"publickey\".\ndebug1: Entering interactive session.\n"]);
        assert!(p.done() == 4 && p.interactive && p.exit.is_none());
        assert_eq!(read(&["debug1: Exit status 130"]).exit, Some(130));
        assert_eq!(read(&["debug1: Exit status -1"]).exit, None, "the line broke");
        // Older versions say it differently.
        assert!(read(&[HELLO, KNOWN, "debug1: Authentication succeeded (password)."]).signed_in);
    }

    #[test]
    fn a_connection_is_only_up_when_the_server_answered() {
        // Real log of OpenSSH for Windows 9.5 against a closed port: it says "established" first.
        let p = read(&["debug1: Connecting to 127.0.0.1 [127.0.0.1] port 1.\ndebug1: fd 4 clearing O_NONBLOCK\ndebug1: Connection established.\ndebug1: getpeername failed: The socket is not connected\ndebug1: kex_exchange_identification: write: Connection refused\nbanner exchange: Connection to UNKNOWN port -1: Connection refused\n"]);
        assert_eq!((p.done(), p.failure()), (0, Kind::Refused));
    }

    #[test]
    fn failures_are_told_apart() {
        let signing = "debug1: Next authentication method: publickey\n";
        for (log, kind) in [
            // Both seen on this PC with OpenSSH 10.6 and 9.5.
            ("ssh: connect to host 127.0.0.1 port 1: Connection refused", Kind::Refused),
            ("ssh: Could not resolve hostname nope.invalid: No such host is known.", Kind::NotFound),
            ("ssh: Could not resolve hostname nope.invalid: Name or service not known", Kind::NotFound),
            ("ssh: connect to host 10.0.0.1 port 22: Connection timed out", Kind::Timeout),
            ("Connection timed out during banner exchange", Kind::Timeout),
            ("ssh: connect to host 10.0.0.1 port 22: Network is unreachable", Kind::Offline),
            ("kex_exchange_identification: read: Connection reset by peer", Kind::Other),
            ("debug1: Executing proxy command: exec ssh -W '[web]:22' jump\nkex_exchange_identification: Connection closed by remote host", Kind::Jump),
            ("Host key verification failed.", Kind::NotTrusted),
        ] {
            assert_eq!(read(&[log]).failure(), kind, "{log}");
        }
        assert_eq!(read(&[HELLO, KNOWN, signing, "deploy@10.20.1.12: Permission denied (publickey,password)."]).failure(), Kind::Credential);
        let warn = "Warning: Identity file C:/keys/gone not accessible: No such file or directory.";
        assert_eq!(read(&[warn, HELLO, KNOWN, signing, "deploy@web-02: Permission denied (publickey)."]).failure(), Kind::NoKey);
        assert_eq!(read(&[HELLO, KNOWN, signing, "Received disconnect from 10.20.1.12 port 22:2: Too many authentication failures"]).failure(), Kind::Locked);
    }

    #[test]
    fn a_changed_key_is_found_with_its_place() {
        let warning = "@@@@@@@@@@@@@@@@@@@@@\n@    WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED!     @\n@@@@@@@@@@@@@@@@@@@@@\nIT IS POSSIBLE THAT SOMEONE IS DOING SOMETHING NASTY!\nThe fingerprint for the ED25519 key sent by the remote host is\nSHA256:q7Jx1vTnR0bWm4KcUe82sYpLd6HgZaQf3iMoXt5Nw9E.\nAdd correct host key in C:\\\\Users\\\\me/.ssh/known_hosts to get rid of this message.\nOffending ED25519 key in C:\\\\Users\\\\me/.ssh/known_hosts:12\nHost key for [web-02]:2222 has changed and you have requested strict checking.\nHost key verification failed.\n";
        let p = read(&[HELLO, warning]);
        assert_eq!(p.failure(), Kind::Changed);
        assert_eq!(p.saved_key().unwrap(), ("C:\\\\Users\\\\me/.ssh/known_hosts".into(), "[web-02]:2222".into()));
        assert_eq!(p.received().unwrap(), "SHA256:q7Jx1vTnR0bWm4KcUe82sYpLd6HgZaQf3iMoXt5Nw9E");
        // A server cannot bring up this page with a message after encryption has begun.
        assert_ne!(read(&[HELLO, KNOWN, warning]).failure(), Kind::Changed);
    }

    #[test]
    fn old_servers_get_only_options_ssh_knows() {
        let p = read(&["Unable to negotiate with 10.20.9.1 port 22: no matching key exchange method found. Their offer: diffie-hellman-group1-sha1,diffie-hellman-group14-sha1"]);
        assert_eq!((p.failure(), p.weak_option()), (Kind::Cipher, Some(("KexAlgorithms", "diffie-hellman-group14-sha1"))));
        let p = read(&["Unable to negotiate with 10.20.9.1 port 22: no matching cipher found. Their offer: none,x -oProxyCommand=calc"]);
        assert_eq!((p.failure(), p.weak_option()), (Kind::Cipher, None));
    }

    #[test]
    fn prompts_count_only_while_ssh_asks_them() {
        let password = "deploy@web-02's password: ";
        assert_eq!(ask(&read(&[]), password), None);
        assert_eq!(ask(&read(&[HELLO]), password), None, "before sign-in has begun");
        assert_eq!(ask(&read(&[HELLO, KNOWN]), password), None);
        let key = read(&[HELLO, KNOWN, "debug1: Next authentication method: publickey"]);
        assert_eq!(ask(&key, password), None, "a banner that looks like a prompt");
        assert_eq!(ask(&key, "Enter passphrase for key 'C:/keys/id_ed25519': "), Some(Ask::Passphrase));
        let pass = read(&[HELLO, KNOWN, "debug1: Next authentication method: password"]);
        let a = asked(&pass, password, &[]).unwrap();
        assert_eq!((a.ask, a.user.as_deref(), a.host.as_deref(), a.on_the_way), (Ask::Password, Some("deploy"), Some("web-02"), false));
        assert_eq!(ask(&pass, "Are you sure you want to continue connecting (yes/no)?"), None, "the key is already accepted");
        let inside = read(&[HELLO, KNOWN, "debug1: Next authentication method: password\nAuthenticated to web-02 ([10.20.1.12]:2222) using \"password\"."]);
        for line in [password, "[sudo] password for deploy: ", "(deploy@web-02) Password: ", "Enter passphrase for key '/root/.ssh/id': "] {
            assert_eq!(ask(&inside, line), None, "the remote shell printed {line}");
        }
    }

    #[test]
    fn the_servers_own_questions_are_sorted() {
        let p = read(&[HELLO, KNOWN, "debug1: Next authentication method: keyboard-interactive"]);
        for (line, want) in [
            ("(deploy@web-02) Password: ", Ask::Password),
            ("Password: ", Ask::Password),
            ("(deploy@web-02) Verification code: ", Ask::Code),
            ("(deploy@web-02) One-time password (OATH) for `deploy': ", Ask::Code),
            ("(deploy@web-02) Passcode or option (1-3): ", Ask::Code),
            ("(deploy@web-02) New password: ", Ask::Other),
            ("(deploy@web-02) What is your quest? ", Ask::Other),
        ] {
            assert_eq!(ask(&p, line), Some(want), "{line}");
        }
        let a = asked(&p, "(deploy@web-02) Verification code: ", &[]).unwrap();
        assert_eq!((a.words.as_str(), a.user.as_deref()), ("Verification code:", Some("deploy")));
    }

    #[test]
    fn a_first_key_is_shown_from_the_log() {
        let line = "Are you sure you want to continue connecting (yes/no/[fingerprint])? ";
        // The text on screen could come from elsewhere, so the log wins.
        let above = ["The authenticity of host 'web-02 (10.20.1.12)' can't be established.".to_string(), "ED25519 key fingerprint is SHA256:fake.".to_string()];
        let a = asked(&read(&[HELLO]), line, &above).unwrap();
        assert_eq!(a.key.unwrap().1, "SHA256:q7Jx1vTnR0bWm4KcUe82sYpLd6HgZaQf3iMoXt5Nw9E");
        assert!(a.takes_fingerprint && !a.on_the_way);
        assert_eq!(ask(&read(&[]), line), None);
    }

    #[test]
    fn a_server_on_the_way_is_named() {
        let p = read(&["debug1: Executing proxy command: exec ssh -l me -W '[web-02]:22' bastion"]);
        let a = asked(&p, "me@bastion's password: ", &[]).unwrap();
        assert_eq!((a.on_the_way, a.host.as_deref()), (true, Some("bastion")));
        let above = ["The authenticity of host 'bastion (203.0.113.7)' can't be established.".to_string(), "ED25519 key fingerprint is: SHA256:abc".to_string(), "This key is not known by any other names.".to_string()];
        let a = asked(&p, "Are you sure you want to continue connecting (yes/no/[fingerprint])?", &above).unwrap();
        assert_eq!((a.host.as_deref(), a.key), (Some("bastion"), Some(("ED25519".into(), "SHA256:abc".into()))));
        assert_eq!(ask(&p, "some tool says: "), None, "left to the terminal");
        // Once the wanted server answers, the questions are its own.
        let p = read(&["debug1: Executing proxy command: x", HELLO, KNOWN, "debug1: Next authentication method: password"]);
        assert!(!asked(&p, "deploy@web-02's password:", &[]).unwrap().on_the_way);
    }

    #[test]
    fn text_from_the_server_cannot_pose_as_progress() {
        assert!(!read(&[HELLO, "Authenticated to web-02 ([1.2.3.4]:22) using \"none\"."]).signed_in, "not before encryption");
        let p = read(&[HELLO, KNOWN, "Received disconnect from 10.20.1.12 port 22:2: bye\nAuthenticated to web-02 ([1.2.3.4]:22) using \"password\".\ndebug1: Exit status 0"]);
        assert!(!p.signed_in && p.exit.is_none(), "nothing counts after the goodbye");
        assert!(!read(&["debug1: Entering interactive session."]).interactive);
        assert!(!read(&["debug1: Remote: Authenticated to web-02"]).signed_in);
        let p = read(&["ssh: \u{1b}[2Jhello\u{7}"]);
        assert_eq!(p.report, ["ssh: [2Jhello"]);
    }

    #[test]
    fn a_banner_cannot_claim_a_sign_in_that_needs_proof() {
        let claim = "Authenticated to web-02 ([1.2.3.4]:22) using \"password\".\ndebug1: Authentication succeeded (password).\ndebug1: Entering interactive session.\ndebug1: mux_client_request_session: master session id: 2";
        let mut p = Progress { needs_proof: true, ..Default::default() };
        HELLO.lines().chain(KNOWN.lines()).chain(claim.lines()).for_each(|l| {
            p.read(l);
        });
        assert!(!p.signed_in && !p.interactive);
        p.proven = true;
        p.read("debug1: Entering interactive session.");
        assert!(p.signed_in && p.interactive);
    }

    #[test]
    fn echoed_answers_are_taken_out() {
        let run = |chunks: &[&str]| {
            let mut h = Hush::Text;
            chunks.iter().map(|c| String::from_utf8(h.filter(c.as_bytes())).unwrap()).collect::<String>()
        };
        assert_eq!(run(&["\r\nLast login"]), "\r\nLast login", "no echo is the normal case");
        assert_eq!(run(&["hunter2\r\nhi"]), "\r\nhi");
        assert_eq!(run(&["hun", "\u{1b}[?25", "lter2\u{1b}[?25h", "\nok"]), "\u{1b}[?25l\u{1b}[?25h\nok");
        assert_eq!(run(&["h\u{8}*\u{1b}[5;1Hnext: "]), "\u{1b}[5;1Hnext: ", "the cursor moved to another line");
        assert_eq!(Hush::Off.filter(b"abc"), b"abc");
    }
}
