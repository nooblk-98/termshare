//! Bitwarden, through its own command line program `bw` when the user has it. The master
//! password and the session key go to it in its environment and items through its input,
//! never as arguments, which every program on the PC can see.

use super::sync::{FOLDER, Item, Login, Manager, ours};
use super::Secret;
use serde::Deserialize;
use serde_json::{Value, json};
use std::io::{Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};
use zeroize::{Zeroize, Zeroizing};

pub const MISSING: &str = "The Bitwarden program \"bw\" was not found on this PC";
pub const LOCKED: &str = "Bitwarden is locked. Enter its master password again";
const SIGNED_OUT: &str = "Bitwarden is not signed in. Run \"bw login\" in a terminal first";
const UNCLEAR: &str = "Bitwarden did not answer as expected. Nothing was changed by this step";

pub struct Bitwarden {
    program: PathBuf,
}

/// Look for `bw` where the system looks for programs, but never in the current folder.
pub fn find() -> Option<Bitwarden> {
    let names: &[&str] = if cfg!(windows) { &["bw.exe", "bw.cmd"] } else { &["bw"] };
    std::env::split_paths(&std::env::var_os("PATH")?)
        .filter(|d| d.is_absolute())
        .flat_map(|d| names.iter().map(move |n| d.join(n)))
        .find(|p| p.is_file())
        .map(|program| Bitwarden { program })
}

impl Bitwarden {
    /// Run `bw` and return what it printed.
    fn run(&self, args: &[&str], secret: Option<(&str, &Secret)>, input: Option<&Value>) -> Result<Zeroizing<Vec<u8>>, String> {
        const PATIENCE: Duration = Duration::from_secs(90);
        let mut cmd = Command::new(&self.program);
        cmd.args(args).env("BW_NOINTERACTION", "true").stdout(Stdio::piped()).stderr(Stdio::piped());
        // A "bw.cmd" starts "node", which Windows would first look for in the current folder.
        if let Some(dir) = self.program.parent() {
            cmd.current_dir(dir);
        }
        cmd.stdin(if input.is_some() { Stdio::piped() } else { Stdio::null() });
        if let Some((name, value)) = secret {
            cmd.env(name, value.expose());
        }
        crate::update::hide_console(&mut cmd);
        let mut child = cmd.spawn().map_err(|e| format!("Bitwarden could not be started: {e}"))?;
        if let (Some(mut pipe), Some(v)) = (child.stdin.take(), input) {
            let mut json = Zeroizing::new(Vec::with_capacity(64 << 10));
            serde_json::to_writer(&mut *json, v).map_err(|_| UNCLEAR)?;
            let text = base64(&json);
            // On its own thread, so a program that never reads cannot hold us up either.
            // When it stops reading early, its own message says why.
            std::thread::spawn(move || pipe.write_all(text.as_bytes()));
        }
        // Read on other threads, so a program that hangs cannot hold us up.
        let (tx, rx) = mpsc::channel();
        let pipes: [(bool, Option<Box<dyn Read + Send>>); 2] = [(true, child.stdout.take().map(|p| Box::new(p) as _)), (false, child.stderr.take().map(|p| Box::new(p) as _))];
        for (is_out, pipe) in pipes {
            let tx = tx.clone();
            std::thread::spawn(move || {
                let mut all = Zeroizing::new(Vec::with_capacity(256 << 10));
                let _ = pipe.map(|mut p| p.read_to_end(&mut all));
                let _ = tx.send((is_out, all));
            });
        }
        let (mut out, mut err) = (Zeroizing::default(), Zeroizing::default());
        let end = Instant::now() + PATIENCE;
        for _ in 0..2 {
            match rx.recv_timeout(end.saturating_duration_since(Instant::now())) {
                Ok((true, text)) => out = text,
                Ok((false, text)) => err = text,
                Err(_) => {
                    let _ = child.kill();
                    return Err("Bitwarden took too long to answer".into());
                }
            }
        }
        match child.wait() {
            Ok(s) if s.success() => Ok(out),
            _ => Err(problem(&err).into()),
        }
    }

    fn read<T: serde::de::DeserializeOwned>(&self, key: &Secret, args: &[&str], input: Option<&Value>) -> Result<T, String> {
        let out = self.run(args, Some(("BW_SESSION", key)), input)?;
        // The reason could quote what it read, so it is left out.
        serde_json::from_slice(&out).map_err(|_| UNCLEAR.into())
    }

    /// Our folders, as `(name, id)`.
    fn folders(&self, key: &Secret) -> Result<Vec<(String, String)>, String> {
        let all: Vec<Folder> = self.read(key, &["list", "folders"], None)?;
        all.into_iter().filter(|f| ours(&f.name)).filter_map(|f| f.id.map(|id| checked(id).map(|id| (f.name, id)))).collect()
    }

    /// The id of one of our folders. It is made when missing, and so are those above it:
    /// Bitwarden only shows a folder as nested when its parents exist.
    fn folder_id(&self, key: &Secret, name: &str) -> Result<String, String> {
        let have = self.folders(key)?;
        let mut found = None;
        let ends = name.match_indices('/').map(|(at, _)| at).chain([name.len()]);
        for level in ends.map(|end| &name[..end]).filter(|level| level.starts_with(FOLDER)) {
            found = Some(match have.iter().find(|(n, _)| n == level) {
                Some((_, id)) => id.clone(),
                None => checked(self.read::<Created>(key, &["create", "folder"], Some(&json!({ "name": level })))?.id)?,
            });
        }
        found.ok_or_else(|| UNCLEAR.into())
    }

    /// Change one part of an item, as `bw` wants it: the whole item goes back.
    fn edit(&self, key: &Secret, item: &str, change: impl FnOnce(&mut Value) -> Option<()>) -> Result<(), String> {
        let mut all = Wiped(self.read(key, &["get", "item", item], None)?);
        change(&mut all.0).ok_or(UNCLEAR)?;
        self.read::<Created>(key, &["edit", "item", item], Some(&all.0)).map(|_| ())
    }
}

/// The user's words for a message from `bw`. The message itself is never shown or kept.
fn problem(message: &[u8]) -> &'static str {
    let m = String::from_utf8_lossy(message).to_lowercase();
    let says = |words: &[&str]| words.iter().any(|w| m.contains(w));
    if says(&["invalid master password", "cryptography error"]) {
        "This is not the master password of Bitwarden"
    } else if says(&["not logged in"]) {
        SIGNED_OUT
    } else if says(&["vault is locked", "mac failed", "session key"]) {
        LOCKED
    } else {
        "Bitwarden reported a problem. Check in a terminal that \"bw sync\" works, then try again"
    }
}

/// Ids end up as arguments, so they must not look like anything else.
fn checked(id: String) -> Result<String, String> {
    let plain = id.starts_with(|c: char| c.is_ascii_alphanumeric()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if plain { Ok(id) } else { Err(UNCLEAR.into()) }
}

#[derive(Deserialize)]
struct Status {
    status: String,
}

#[derive(Deserialize)]
struct Folder {
    id: Option<String>,
    name: String,
}

#[derive(Deserialize)]
struct Created {
    id: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawItem {
    id: String,
    name: String,
    login: Option<RawLogin>,
    creation_date: Option<String>,
    revision_date: Option<String>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct RawLogin {
    username: Option<String>,
    password: Option<Secret>,
    password_revision_date: Option<String>,
}

fn item(raw: RawItem, folder: &str) -> Option<Result<Item, String>> {
    let login = raw.login?;
    // The date of the password itself. The item's own date also moves when only its name changes.
    let date = login.password_revision_date.or(raw.creation_date).or(raw.revision_date);
    let changed = date.and_then(|d| chrono::DateTime::parse_from_rfc3339(&d).ok()).map(|d| d.timestamp_millis());
    Some(match (checked(raw.id), changed) {
        (Ok(id), Some(changed)) => Ok(Item { folder: folder.into(), id, name: raw.name, user: login.username.unwrap_or_default(), password: login.password.unwrap_or_default(), changed }),
        _ => Err(UNCLEAR.into()),
    })
}

/// JSON with passwords in it. Wiped when it is dropped.
struct Wiped(Value);

impl Drop for Wiped {
    fn drop(&mut self) {
        fn wipe(v: &mut Value) {
            match v {
                Value::String(s) => s.zeroize(),
                Value::Array(a) => a.iter_mut().for_each(wipe),
                Value::Object(o) => o.values_mut().for_each(wipe),
                _ => {}
            }
        }
        wipe(&mut self.0);
    }
}

impl Manager for Bitwarden {
    fn unlock(&self, password: &Secret) -> Result<Secret, String> {
        let out = self.run(&["status"], None, None)?;
        let status: Status = serde_json::from_slice(&out).map_err(|_| UNCLEAR)?;
        if status.status == "unauthenticated" {
            return Err(SIGNED_OUT.into());
        }
        const NAME: &str = "TERMSHARE_BW_PASSWORD";
        let out = self.run(&["unlock", "--passwordenv", NAME, "--raw"], Some((NAME, password)), None)?;
        let key = std::str::from_utf8(&out).map_err(|_| UNCLEAR)?.trim();
        if key.is_empty() || key.contains(char::is_whitespace) { Err(UNCLEAR.into()) } else { Ok(Secret::new(key)) }
    }

    fn items(&self, key: &Secret) -> Result<Vec<Item>, String> {
        self.run(&["sync"], Some(("BW_SESSION", key)), None)?;
        let mut out = vec![];
        for (name, id) in self.folders(key)? {
            let all: Vec<RawItem> = self.read(key, &["list", "items", "--folderid", &id], None)?;
            for found in all.into_iter().filter_map(|raw| item(raw, &name)) {
                out.push(found?);
            }
        }
        Ok(out)
    }

    fn add(&self, key: &Secret, login: &Login, password: &Secret) -> Result<String, String> {
        let folder = self.folder_id(key, &login.folder)?;
        let new = Wiped(json!({
            "organizationId": null, "collectionIds": null, "folderId": folder, "type": 1, "name": login.name,
            "notes": null, "favorite": false, "fields": [], "secureNote": null, "card": null, "identity": null, "reprompt": 0,
            "login": { "uris": [], "username": login.user, "password": password.expose(), "totp": null },
        }));
        checked(self.read::<Created>(key, &["create", "item"], Some(&new.0))?.id)
    }

    fn set_password(&self, key: &Secret, item: &str, password: &Secret) -> Result<(), String> {
        // Seen by `bw` as a change of the password only, so the old one stays in the item's history.
        self.edit(key, item, |all| {
            let login = all.get_mut("login")?.as_object_mut()?;
            if let Some(Value::String(old)) = login.get_mut("password") {
                old.zeroize();
            }
            login.insert("password".into(), password.expose().into());
            Some(())
        })
    }

    fn move_item(&self, key: &Secret, item: &str, folder: &str) -> Result<(), String> {
        let folder = self.folder_id(key, folder)?;
        self.edit(key, item, |all| {
            all.as_object_mut()?.insert("folderId".into(), folder.into());
            Some(())
        })
    }
}

/// `bw` takes items in this form.
fn base64(text: &[u8]) -> Zeroizing<String> {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = Zeroizing::new(String::with_capacity(text.len() / 3 * 4 + 4));
    for part in text.chunks(3) {
        let n = (0..3).fold(0, |n, i| n << 8 | *part.get(i).unwrap_or(&0) as usize);
        for i in 0..4 {
            out.push(if i <= part.len() { LETTERS[n >> (18 - 6 * i) & 63] as char } else { '=' });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::tests::random_secret;
    use super::*;

    #[test]
    fn base64_matches_the_standard() {
        for (text, code) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foob", "Zm9vYg=="), ("é?>", "w6k/Pg==")] {
            assert_eq!(*base64(text.as_bytes()), code);
        }
    }

    #[test]
    fn items_are_read_with_the_date_of_the_password() {
        let read = |json: Value| item(serde_json::from_value(json).unwrap(), "TermShare");
        let login = json!({"id":"a-1","name":"web","creationDate":"2026-01-01T00:00:00.000Z","revisionDate":"2026-03-01T00:00:00.000Z",
            "login":{"username":null,"password":"x","passwordRevisionDate":"2026-02-01T00:00:00.000Z"}});
        let i = read(login.clone()).unwrap().unwrap();
        assert_eq!((i.user.as_str(), i.changed), ("", 1769904000000));
        let mut never = login.clone();
        never["login"]["passwordRevisionDate"] = Value::Null;
        assert_eq!(read(never).unwrap().unwrap().changed, 1767225600000);
        let mut odd = login.clone();
        odd["id"] = json!("--help");
        assert!(read(odd).unwrap().is_err());
        let mut note = login;
        note["login"] = Value::Null;
        assert!(read(note).is_none(), "notes and cards are skipped");
    }

    #[test]
    fn messages_from_the_program_are_not_passed_on() {
        let s = random_secret();
        assert_eq!(problem(b"Vault is locked."), LOCKED);
        assert_eq!(problem(b"You are not logged in."), SIGNED_OUT);
        assert!(!problem(s.expose().as_bytes()).contains(s.expose()));
    }

    /// A stand-in for `bw`: answers from files and writes down how it was called.
    #[cfg(windows)]
    fn stand_in(answers: &[(&str, Value)]) -> (Bitwarden, PathBuf) {
        let dir = super::super::tests::temp_dir("bw");
        let script = "@echo off\r\n>>\"%~dp0args.txt\" echo %*\r\n\
            if \"%1\"==\"create\" findstr \"^\" >\"%~dp0input.txt\"\r\n\
            if \"%1\"==\"edit\" findstr \"^\" >\"%~dp0input.txt\"\r\n\
            if \"%1\"==\"unlock\" (echo %TERMSHARE_BW_PASSWORD%) else if not \"%1\"==\"status\" if not \"%BW_SESSION%\"==\"KEY\" (echo Vault is locked. 1>&2& exit /b 1)\r\n\
            if exist \"%~dp0%1-%2.json\" type \"%~dp0%1-%2.json\"\r\nexit /b 0\r\n";
        std::fs::write(dir.join("bw.cmd"), script).unwrap();
        for (name, v) in answers {
            std::fs::write(dir.join(format!("{name}.json")), v.to_string()).unwrap();
        }
        (Bitwarden { program: dir.join("bw.cmd") }, dir)
    }

    #[cfg(windows)]
    #[test]
    fn secrets_never_appear_as_arguments() {
        let old = json!({"id":"i-1","name":"web","notes":"keep me","creationDate":"2026-01-01T00:00:00.000Z","login":{"username":"deploy","password":"old","totp":"keep"}});
        let (bw, dir) = stand_in(&[
            ("status-", json!({"status":"locked"})),
            ("list-folders", json!([{"id":null,"name":"No Folder"},{"id":"f-1","name":"TermShare"}])),
            ("list-items", json!([old])),
            ("get-item", old.clone()),
            ("edit-item", json!({"id":"i-1"})),
            ("create-item", json!({"id":"i-2"})),
        ]);
        let (password, key) = (Secret::new(format!("{:x}", rand::random::<u128>())), Secret::new("KEY"));
        assert!(bw.unlock(&password).unwrap() == password, "the stand-in hands it back as its key");
        assert_eq!(bw.items(&key).unwrap().len(), 1);

        let input = || std::fs::read_to_string(dir.join("input.txt")).unwrap().trim().to_string();
        let mut want = old.clone();
        want["login"]["password"] = password.expose().into();
        bw.set_password(&key, "i-1", &password).unwrap();
        assert!(input() == *base64(want.to_string().as_bytes()), "only the password differs");
        let login = Login { id: 1, name: "web".into(), user: "deploy".into(), folder: "TermShare".into() };
        assert_eq!(bw.add(&key, &login, &password).unwrap(), "i-2");
        assert!(!input().is_empty());

        let args = std::fs::read_to_string(dir.join("args.txt")).unwrap();
        assert!(!args.contains(password.expose()) && !args.contains("KEY"));
        assert!(args.contains("list items --folderid f-1"));
        assert_eq!(bw.items(&password).unwrap_err(), LOCKED, "a wrong key");
    }
}
