//! SSH keys: reading what one is, making new ones, keeping a pasted one as a file, and
//! putting a public key on a server.

use crate::secrets::Secret;
use rand_core::OsRng;
use serde::{Deserialize, Serialize};
use ssh_key::{Algorithm, EcdsaCurve, LineEnding, PrivateKey};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

const PUTTY: &str = "This is a PuTTY key. In PuTTYgen, use Conversions, Export OpenSSH key, and paste that.";

/// Far above any real private key.
const MAX_KEY: usize = 64 * 1024;

/// The `.ssh` folder of this user.
pub fn ssh_dir() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(|h| PathBuf::from(h).join(".ssh"))
}

/// Keep a pasted private key in `dir` and return the file's name. A file that is already
/// there is never written over.
pub fn write(dir: &Path, name: &str, text: &str) -> Result<String, String> {
    let key = clean(text)?;
    let base = file_name(name);
    let failed = |e: std::io::Error| format!("The key could not be saved: {e}.");
    std::fs::create_dir_all(dir).map_err(failed)?;
    for n in 1..100 {
        let file = if n == 1 { base.clone() } else { format!("{base}-{n}") };
        let mut open = std::fs::OpenOptions::new();
        open.write(true).create_new(true);
        // ssh refuses a key that other users can read.
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut open, 0o600);
        match open.open(dir.join(&file)) {
            Ok(mut f) => return f.write_all(key.as_bytes()).map(|()| file).map_err(failed),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(failed(e)),
        }
    }
    Err("There are too many key files with this name.".into())
}

/// The pasted text as `ssh` wants it: plain line ends, with one after the last line.
fn clean(text: &str) -> Result<zeroize::Zeroizing<String>, String> {
    if text.len() > MAX_KEY {
        return Err("This is too long to be a private key.".into());
    }
    let mut out = zeroize::Zeroizing::new(String::with_capacity(text.len() + 1));
    for line in text.trim().lines() {
        out.push_str(line.trim());
        out.push('\n');
    }
    if out.starts_with("PuTTY-User-Key-File") {
        return Err(PUTTY.into());
    }
    if out.starts_with("ssh-") || out.starts_with("ecdsa-") || out.starts_with("sk-") || out.starts_with("-----BEGIN SSH2 PUBLIC") {
        return Err("This is the public key. Use the private one, usually the file without .pub at the end.".into());
    }
    let first = out.lines().next().unwrap_or_default();
    let last = out.lines().last().unwrap_or_default();
    if !(first.starts_with("-----BEGIN ") && first.ends_with("PRIVATE KEY-----") && last.starts_with("-----END ")) {
        return Err("This is not a private key. Paste all of it, from the BEGIN line to the END line.".into());
    }
    Ok(out)
}

/// A plain file name made from what the user called the key.
fn file_name(name: &str) -> String {
    let safe: String = name.trim().chars().map(|c| if c.is_ascii_alphanumeric() || "-_.".contains(c) { c.to_ascii_lowercase() } else { '-' }).take(40).collect();
    let safe = safe.trim_matches(['-', '.']);
    // The prefix also keeps names that Windows reserves, such as "con", out of the way.
    if safe.is_empty() { "key".into() } else { format!("key-{safe}") }
}

/// What a private key is. Never holds any of the private part.
#[derive(Serialize, ts_rs::TS, Clone, Debug, PartialEq)]
#[ts(export)]
pub struct KeyInfo {
    /// "ED25519", "RSA 4096", ...
    pub kind: String,
    pub protected: bool,
    /// The line for `authorized_keys`, when it can be known without the passphrase.
    pub public: Option<String>,
}

/// Read what the text of a private key is.
pub fn inspect(text: &str) -> Result<KeyInfo, String> {
    let text = clean(text)?;
    let first = text.lines().next().unwrap_or_default();
    if first == "-----BEGIN OPENSSH PRIVATE KEY-----" {
        let key = PrivateKey::from_openssh(text.as_str()).map_err(|_| "This key is damaged. Copy the whole file and try again.")?;
        let public = key.public_key();
        let kind = match public.algorithm() {
            Algorithm::Ed25519 => "ED25519".into(),
            Algorithm::Rsa { .. } => public.key_data().rsa().and_then(|r| r.n.as_positive_bytes()).map_or("RSA".into(), |n| format!("RSA {}", n.len() * 8)),
            Algorithm::Ecdsa { curve } => format!("ECDSA {}", match curve {
                EcdsaCurve::NistP256 => "P-256",
                EcdsaCurve::NistP384 => "P-384",
                EcdsaCurve::NistP521 => "P-521",
            }),
            other => other.as_str().to_string(),
        };
        return Ok(KeyInfo { kind, protected: key.is_encrypted(), public: public.to_openssh().ok() });
    }
    // The older forms only say their kind in the first line.
    let kind = ["RSA", "EC", "DSA"].into_iter().find(|k| first.contains(&format!("BEGIN {k} "))).map_or("Private key", |k| if k == "EC" { "ECDSA" } else { k });
    Ok(KeyInfo { kind: kind.into(), protected: text.contains("ENCRYPTED"), public: None })
}

/// A path as typed, with "~" as the user's folder.
pub fn expand(path: &str) -> PathBuf {
    match (path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")), ssh_dir()) {
        (Some(rest), Some(ssh)) => ssh.parent().unwrap_or(&ssh).join(rest),
        _ => PathBuf::from(path),
    }
}

/// The text of a private key file, for the user to see. Nothing else is read this way.
pub fn read_private(path: &str) -> Result<Secret, String> {
    let path = expand(path);
    let failed = |_| "The key file could not be read.".to_string();
    if std::fs::metadata(&path).map_err(failed)?.len() > MAX_KEY as u64 {
        return Err("This file is too big to be a private key.".into());
    }
    let text = Zeroizing::new(std::fs::read_to_string(&path).map_err(failed)?);
    inspect(&text)?;
    Ok(Secret::new(text.as_str()))
}

/// What the key file at `path` is. A ".pub" file beside it fills in a public key that is not known.
pub fn inspect_file(path: &str) -> Result<KeyInfo, String> {
    let path = expand(path);
    let failed = |_| "The key file could not be read.".to_string();
    if std::fs::metadata(&path).map_err(failed)?.len() > MAX_KEY as u64 {
        return Err("This file is too big to be a private key.".into());
    }
    let mut info = inspect(&Zeroizing::new(std::fs::read_to_string(&path).map_err(failed)?))?;
    // The ".pub" file has the comment too. It must not be that of another key.
    let beside = PathBuf::from(format!("{}.pub", path.display()));
    let beside = std::fs::read_to_string(beside).ok().and_then(|t| t.lines().next().map(str::to_string)).filter(|l| !l.is_empty());
    if let Some(line) = beside.filter(|line| info.public.as_ref().is_none_or(|known| line.starts_with(known.as_str()))) {
        info.public = Some(line);
    }
    Ok(info)
}

/// The kinds of key that can be made.
#[derive(Serialize, Deserialize, ts_rs::TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum KeyKind {
    Ed25519,
    Rsa,
    Ecdsa,
}

/// Make a new key pair in `dir`, protected by `passphrase`. Returns the name of the
/// private key file; the public one is beside it with ".pub".
pub fn generate(dir: &Path, name: &str, kind: KeyKind, comment: &str, passphrase: &Secret) -> Result<String, String> {
    let (private, public) = pair(kind, comment, Some(passphrase))?;
    let file = write(dir, name, &private)?;
    std::fs::write(dir.join(format!("{file}.pub")), format!("{public}\n")).map_err(|e| format!("The public key could not be saved: {e}."))?;
    Ok(file)
}

/// A new key pair that is written nowhere: the private key's text and the public line.
pub fn pair(kind: KeyKind, comment: &str, passphrase: Option<&Secret>) -> Result<(Zeroizing<String>, String), String> {
    let failed = |_| "The key could not be made.".to_string();
    let algorithm = match kind {
        KeyKind::Ed25519 => Algorithm::Ed25519,
        KeyKind::Rsa => Algorithm::Rsa { hash: None },
        KeyKind::Ecdsa => Algorithm::Ecdsa { curve: EcdsaCurve::NistP256 },
    };
    let mut key = PrivateKey::random(&mut OsRng, algorithm).map_err(failed)?;
    key.set_comment(comment);
    let public = key.public_key().to_openssh().map_err(failed)?;
    let private = match passphrase {
        Some(p) => key.encrypt(&mut OsRng, p.expose()).and_then(|k| k.to_openssh(LineEnding::LF)),
        None => key.to_openssh(LineEnding::LF),
    };
    Ok((private.map_err(failed)?, public))
}

/// A passphrase for a key whose owner does not have to type it.
pub fn new_passphrase() -> Secret {
    use rand::RngExt;
    const LETTERS: &[u8] = b"ABCDEFGHJKLMNPQRSTUVWXYZabcdefghijkmnopqrstuvwxyz23456789-_.";
    let mut random = rand::rng();
    Secret::new((0..32).map(|_| LETTERS[random.random_range(0..LETTERS.len())] as char).collect::<String>())
}

// ---------- putting a public key on a server ----------

/// Environment of the copy of termshare that answers `ssh` when it asks for the password.
const ASK_SECRET: &str = "TERMSHARE_ASKPASS_SECRET";
const ASK_FOR: &str = "TERMSHARE_ASKPASS_FOR";

/// Adds the key from the input to `authorized_keys`, once.
const REMOTE: &str = r#"sh -c 'umask 077; mkdir -p "$HOME/.ssh" && f="$HOME/.ssh/authorized_keys" && touch "$f" && read -r k && { grep -qxF -e "$k" "$f" || { [ -z "$(tail -c1 "$f")" ] || echo >> "$f"; printf "%s\n" "$k" >> "$f"; }; }'"#;

/// A saved password for `ssh`, and words its question must hold. So it never goes to
/// another question, such as the password of a server on the way.
pub struct Answer {
    pub secret: Secret,
    pub question: String,
}

fn answers(question: &str, prompt: &str) -> bool {
    let prompt = prompt.to_lowercase();
    !question.is_empty() && prompt.contains(&question.to_lowercase()) && (prompt.contains("password") || prompt.contains("passphrase"))
}

/// When `ssh` started this copy to ask for a password: the exit code to end with.
pub fn askpass(args: &[String]) -> Option<i32> {
    let secret = Zeroizing::new(std::env::var(ASK_SECRET).ok()?);
    let question = std::env::var(ASK_FOR).unwrap_or_default();
    if !args.get(1).is_some_and(|prompt| answers(&question, prompt)) {
        return Some(1);
    }
    let mut out = std::io::stdout();
    Some(i32::from(writeln!(out, "{}", secret.as_str()).and_then(|()| out.flush()).is_err()))
}

/// Why `ssh` failed, in words for the user.
fn problem(message: &str) -> &'static str {
    let m = message.to_lowercase();
    let says = |words: &[&str]| words.iter().any(|w| m.contains(w));
    if says(&["host key verification failed", "authenticity of host"]) {
        "Connect to it once first, to check who it is"
    } else if says(&["permission denied", "too many authentication"]) {
        "Couldn't sign in"
    } else if says(&["could not resolve", "timed out", "refused", "unreachable", "no route"]) {
        "Couldn't reach it"
    } else {
        "The server did not take the key"
    }
}

/// Sign in with `ssh`, using `args`, and add `public` to the account's authorized keys.
/// Nothing is typed: what is needed to sign in is `answer` or a key that needs no passphrase.
pub fn install(ssh: &str, args: &[String], public: &str, answer: Option<Answer>) -> Result<(), String> {
    const PATIENCE: Duration = Duration::from_secs(60);
    let mut cmd = Command::new(ssh);
    cmd.args(["-T", "-o", "NumberOfPasswordPrompts=1", "-o", "ConnectTimeout=15"]);
    match &answer {
        Some(a) => {
            let me = std::env::current_exe().map_err(|_| "TermShare could not answer for the password.")?;
            cmd.env("SSH_ASKPASS", me).env("SSH_ASKPASS_REQUIRE", "force").env(ASK_SECRET, a.secret.expose()).env(ASK_FOR, &a.question);
        }
        None => {
            cmd.args(["-o", "BatchMode=yes"]);
        }
    }
    cmd.args(args).arg(REMOTE).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::piped());
    crate::update::hide_console(&mut cmd);
    let mut child = cmd.spawn().map_err(|_| "ssh could not be started.")?;
    if let Some(mut pipe) = child.stdin.take() {
        let _ = writeln!(pipe, "{}", public.trim());
    }
    let mut errors = child.stderr.take().expect("piped above");
    let said = std::thread::spawn(move || {
        let mut all = vec![];
        let _ = errors.read_to_end(&mut all);
        String::from_utf8_lossy(&all).into_owned()
    });
    let from = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(_)) => return Err(problem(&said.join().unwrap_or_default()).into()),
            Ok(None) if from.elapsed() < PATIENCE => std::thread::sleep(Duration::from_millis(100)),
            _ => {
                let _ = child.kill();
                return Err("It took too long".into());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const KEY: &str = "-----BEGIN OPENSSH PRIVATE KEY-----\r\nabc\r\n-----END OPENSSH PRIVATE KEY-----";

    #[test]
    fn a_pasted_key_is_kept_and_never_written_over() {
        let dir = std::env::temp_dir().join(format!("termshare-keys-{}", rand::random::<u64>()));
        assert_eq!(write(&dir, "Web admin!", KEY).unwrap(), "key-web-admin");
        assert_eq!(write(&dir, "Web admin!", KEY).unwrap(), "key-web-admin-2");
        let kept = std::fs::read_to_string(dir.join("key-web-admin")).unwrap();
        assert_eq!(kept, "-----BEGIN OPENSSH PRIVATE KEY-----\nabc\n-----END OPENSSH PRIVATE KEY-----\n");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_new_key_is_protected_and_its_public_half_is_known() {
        let dir = std::env::temp_dir().join(format!("termshare-gen-{}", rand::random::<u64>()));
        let passphrase = new_passphrase();
        for (kind, name, says) in [(KeyKind::Ed25519, "ed", "ED25519"), (KeyKind::Ecdsa, "ec", "ECDSA P-256")] {
            let file = generate(&dir, name, kind, "deploy@termshare", &passphrase).unwrap();
            let info = inspect_file(&dir.join(&file).display().to_string()).unwrap();
            assert_eq!((info.kind.as_str(), info.protected), (says, true));
            let public = std::fs::read_to_string(dir.join(format!("{file}.pub"))).unwrap();
            assert_eq!(info.public.as_deref(), Some(public.trim()));
            let private = std::fs::read_to_string(dir.join(&file)).unwrap();
            assert!(PrivateKey::from_openssh(&private).unwrap().decrypt(passphrase.expose()).is_ok());
        }
        assert!(inspect("ssh-ed25519 AAAA me@pc").is_err_and(|e| e.contains("public key")));
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_password_only_answers_its_own_question() {
        let q = "me@web.example";
        assert!(answers(q, "me@web.example's password: ") && answers(q, "(me@web.example) Password:"));
        assert!(!answers(q, "me@jump.example's password: "), "a server on the way");
        assert!(!answers(q, "The authenticity of host me@web.example can't be established. (yes/no)?"));
        assert!(!answers("", "anything password"));
    }

    #[cfg(unix)]
    #[test]
    fn the_key_is_added_to_the_server_once() {
        let home = std::env::temp_dir().join(format!("termshare-home-{}", rand::random::<u64>()));
        std::fs::create_dir_all(home.join(".ssh")).unwrap();
        std::fs::write(home.join(".ssh/authorized_keys"), "old").unwrap();
        for _ in 0..2 {
            let mut child = Command::new("sh").args(["-c", REMOTE]).env("HOME", &home).stdin(Stdio::piped()).spawn().unwrap();
            writeln!(child.stdin.take().unwrap(), "ssh-ed25519 AAAA me@pc").unwrap();
            assert!(child.wait().unwrap().success());
        }
        assert_eq!(std::fs::read_to_string(home.join(".ssh/authorized_keys")).unwrap(), "old\nssh-ed25519 AAAA me@pc\n");
        std::fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn only_a_whole_private_key_is_taken() {
        assert!(clean("ssh-ed25519 AAAA me@pc").is_err());
        assert!(clean("-----BEGIN OPENSSH PRIVATE KEY-----\nabc").is_err());
        assert!(clean("PuTTY-User-Key-File-3: ssh-ed25519").is_err());
        assert_eq!(file_name("../.."), "key");
    }
}
