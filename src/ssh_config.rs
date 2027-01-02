//! Hosts from an OpenSSH config file, for the import the user asks for.

use crate::library::{self, Host, Id, Library, Target, quote};
use serde::Serialize;
use std::path::{Path, PathBuf};

/// A config file and everything it includes stay below this.
const MAX_BYTES: u64 = 1024 * 1024;

/// One host of the file, as it would be saved.
#[derive(Serialize, ts_rs::TS, Clone, Debug, PartialEq, Eq)]
#[ts(export)]
pub struct Found {
    /// The name after "Host" in the file.
    pub name: String,
    pub target: Target,
    /// The file has settings for this host that cannot be copied. Its name stays the
    /// address, so that ssh keeps applying them.
    pub needs_file: bool,
    /// This host is in the library already.
    pub known: bool,
}

pub fn path() -> PathBuf {
    if cfg!(debug_assertions)
        && let Ok(p) = std::env::var("TERMSHARE_SSH_CONFIG")
    {
        return p.into();
    }
    home().join(".ssh").join("config")
}

fn home() -> PathBuf {
    std::env::var("USERPROFILE").or_else(|_| std::env::var("HOME")).unwrap_or_default().into()
}

/// Every host of the file with a name of its own.
pub fn read(path: &Path, lib: &Library) -> Result<Vec<Found>, String> {
    if !path.is_file() {
        return Err(format!("There is no SSH config at {}.", path.display()));
    }
    let mut blocks = vec![];
    let mut left = MAX_BYTES;
    load(path, path.parent().unwrap_or(Path::new("")), &["*".into()], 0, &mut left, &mut blocks)?;
    Ok(hosts(&blocks, lib))
}

/// The lines below one "Host". With no patterns it applies to nothing.
struct Block {
    patterns: Vec<String>,
    settings: Vec<(String, Vec<String>)>,
}

fn load(path: &Path, dir: &Path, patterns: &[String], depth: u8, left: &mut u64, out: &mut Vec<Block>) -> Result<(), String> {
    let cannot = |e: &dyn std::fmt::Display| format!("Could not read {}: {e}", path.display());
    let size = std::fs::metadata(path).map_err(|e| cannot(&e))?.len();
    *left = left.checked_sub(size).ok_or_else(|| cannot(&"the file is too large"))?;
    let bytes = std::fs::read(path).map_err(|e| cannot(&e))?;
    let text = String::from_utf8_lossy(&bytes);
    let mut now = patterns.to_vec();
    out.push(Block { patterns: now.clone(), settings: vec![] });
    for line in text.trim_start_matches('\u{feff}').lines() {
        let Some((key, values)) = setting(line) else { continue };
        match key.as_str() {
            "host" | "match" => {
                // "Match" depends on things only ssh knows when it connects.
                now = if key == "host" { values } else { vec![] };
                out.push(Block { patterns: now.clone(), settings: vec![] });
            }
            // As many levels as ssh itself follows.
            "include" if depth < 16 => {
                for file in values.iter().flat_map(|v| included(v, dir)) {
                    load(&file, dir, &now, depth + 1, left, out)?;
                }
                out.push(Block { patterns: now.clone(), settings: vec![] });
            }
            _ => out.last_mut().expect("there is always a block").settings.push((key, values)),
        }
    }
    Ok(())
}

/// A line as its key, in small letters, and its values.
fn setting(line: &str) -> Option<(String, Vec<String>)> {
    let line = line.trim();
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let end = line.find(|c: char| c.is_whitespace() || c == '=').unwrap_or(line.len());
    let (key, rest) = (line[..end].to_lowercase(), line[end..].trim_start());
    Some((key, crate::hub::split_args(rest.strip_prefix('=').unwrap_or(rest))))
}

/// Every named host of a pasted config, with the settings that count for it. No file is
/// read: an "Include" stays a setting like any other.
pub fn from_text(text: &str) -> Vec<(String, Vec<(String, String)>)> {
    let mut blocks = vec![Block { patterns: vec!["*".into()], settings: vec![] }];
    for (key, values) in text.trim_start_matches('\u{feff}').lines().filter_map(setting) {
        match key.as_str() {
            "host" => blocks.push(Block { patterns: values, settings: vec![] }),
            "match" => blocks.push(Block { patterns: vec![], settings: vec![] }),
            _ => blocks.last_mut().expect("there is always a block").settings.push((key, values)),
        }
    }
    let mut out: Vec<(String, Vec<(String, String)>)> = vec![];
    for name in blocks.iter().flat_map(|b| &b.patterns).filter(|p| !p.contains(['*', '?', '!'])) {
        if out.iter().any(|(n, _)| n == name) {
            continue;
        }
        let mut mine: Vec<(String, String)> = vec![];
        for (key, values) in blocks.iter().filter(|b| b.applies(name)).flat_map(|b| &b.settings) {
            // As in ssh, the first value counts, except where each line adds one more.
            let adds = matches!(key.as_str(), "localforward" | "remoteforward" | "dynamicforward" | "sendenv" | "setenv");
            if adds || !mine.iter().any(|(k, _)| k == key) {
                mine.push((key.clone(), values.join(" ")));
            }
        }
        out.push((name.clone(), mine));
    }
    out
}

/// Files an "Include" names. The last part of the path may have wildcards.
fn included(value: &str, dir: &Path) -> Vec<PathBuf> {
    let full = dir.join(expand_home(value));
    let (Some(folder), Some(name)) = (full.parent(), full.file_name().map(|n| n.to_string_lossy().to_string())) else { return vec![] };
    if !name.contains(['*', '?']) {
        return if full.is_file() { vec![full] } else { vec![] };
    }
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
        .into_iter()
        .flat_map(|d| d.flatten())
        .filter(|e| e.path().is_file() && glob(&name, &e.file_name().to_string_lossy()))
        .map(|e| e.path())
        .collect();
    files.sort();
    files
}

fn expand_home(path: &str) -> String {
    match path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")) {
        Some(rest) => home().join(rest).to_string_lossy().to_string(),
        None => path.to_string(),
    }
}

/// `*` is any text, `?` is one character.
fn glob(pattern: &str, text: &str) -> bool {
    let (p, t): (Vec<char>, Vec<char>) = (pattern.to_lowercase().chars().collect(), text.to_lowercase().chars().collect());
    let (mut i, mut j, mut star) = (0, 0, None);
    while j < t.len() {
        if i < p.len() && p[i] == '*' {
            star = Some((i, j));
            i += 1;
        } else if i < p.len() && (p[i] == '?' || p[i] == t[j]) {
            (i, j) = (i + 1, j + 1);
        } else if let Some((s, from)) = star {
            // Let the last star take one more character.
            star = Some((s, from + 1));
            (i, j) = (s + 1, from + 1);
        } else {
            return false;
        }
    }
    p[i..].iter().all(|c| *c == '*')
}

impl Block {
    fn applies(&self, host: &str) -> bool {
        let refused = self.patterns.iter().filter_map(|p| p.strip_prefix('!')).any(|p| glob(p, host));
        !refused && self.patterns.iter().any(|p| !p.starts_with('!') && glob(p, host))
    }
}

fn hosts(blocks: &[Block], lib: &Library) -> Vec<Found> {
    let mut out: Vec<Found> = vec![];
    for name in blocks.iter().flat_map(|b| &b.patterns).filter(|p| !p.contains(['*', '?', '!'])) {
        if out.iter().any(|f| f.name == *name) || library::clean_address(name).is_err() {
            continue;
        }
        let (target, needs_file) = resolve(blocks, name);
        let known = lib.hosts.iter().any(|h| lib.is_target(h, &target));
        out.push(Found { name: name.clone(), target, needs_file, known });
    }
    out
}

/// What the file says about one host. As in ssh, the first value of a setting counts.
fn resolve(blocks: &[Block], name: &str) -> (Target, bool) {
    let mine: Vec<&Block> = blocks.iter().filter(|b| b.applies(name)).collect();
    let first = |key: &str| mine.iter().flat_map(|b| &b.settings).find(|(k, _)| k == key).and_then(|(_, v)| v.first()).map(String::as_str);

    let hostname = first("hostname").map(|h| h.replace("%h", name));
    let address = hostname.as_deref().and_then(|h| library::clean_address(h).ok()).filter(|h| !h.contains('%'));
    let user = first("user").and_then(|u| library::clean_user(u).ok()).filter(|u| !u.contains('%'));
    let key = first("identityfile").map(expand_home).filter(|k| !k.contains(['%', '$']) && !k.starts_with('-') && k != "none");
    let jump = first("proxyjump").filter(|j| *j != "none").map(|j| format!("-J {}", quote(j)));
    let extra = jump.as_deref().and_then(|j| library::clean_options(j).ok());

    // With the real address in place of the name, ssh would no longer find these settings.
    let lost = |b: &&&Block| !address.as_deref().is_some_and(|a| b.applies(a));
    let left_out = mine.iter().filter(lost).flat_map(|b| &b.settings).any(|(k, v)| match k.as_str() {
        "hostname" => address.is_none(),
        "user" => user.is_none(),
        "identityfile" => key.is_none() || first("identityfile") != v.first().map(String::as_str),
        "proxyjump" => jump.is_some() && extra.is_none(),
        "port" => false,
        _ => true,
    });
    let needs_file = hostname.is_some() && left_out;
    let target = Target {
        address: address.filter(|_| !needs_file).unwrap_or_else(|| name.to_string()),
        port: first("port").and_then(|p| p.parse().ok()).filter(|p| *p != 0).unwrap_or(22),
        user: user.unwrap_or_default(),
        key: key.unwrap_or_default(),
        extra: extra.unwrap_or_default(),
    };
    (target, needs_file)
}

/// Save the chosen hosts of the file. Those already in the library stay as they are.
pub fn add(lib: &mut Library, found: &[Found], names: &[String], folder: Option<Id>, profiles: &[String]) -> Result<usize, String> {
    let mut added = 0;
    for f in found.iter().filter(|f| names.contains(&f.name)) {
        if lib.hosts.iter().any(|h| lib.is_target(h, &f.target)) {
            continue;
        }
        let t = &f.target;
        let key = (!t.key.is_empty()).then(|| lib.ensure_key(&t.user, &t.key));
        let name = f.name.chars().take(60).collect();
        let host = Host { name, address: t.address.clone(), port: t.port, user: t.user.clone(), folder, credentials: key.into_iter().collect(), default_credential: key, extra_args: t.extra.clone(), ..Default::default() };
        lib.put_host(host, profiles)?;
        added += 1;
    }
    Ok(added)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(name: &str, text: &str) -> PathBuf {
        let dir = crate::settings::data_dir().join("ssh-config");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(name);
        std::fs::write(&path, text).unwrap();
        path
    }

    fn target(user: &str, address: &str, port: u16, key: &str, extra: &str) -> Target {
        Target { user: user.into(), address: address.into(), port, key: key.into(), extra: extra.into() }
    }

    #[test]
    fn hosts_are_read_as_ssh_reads_them() {
        write("more-1.conf", "Host included\n  HostName 10.0.0.9\n");
        let path = write(
            "config",
            "# comment\nUser nobody\nInclude more-*.conf\nHost web web-old\n\tHostName=10.0.0.1\n\tUser deploy\n\tPort 2222\n\tIdentityFile \"/keys/my key\"\n\
             Host db-* !db-9\n  User postgres\nHost db-1\n  HostName %h.example.com\n  ProxyJump jump\nHost tunnel\n  HostName 10.0.0.3\n  LocalForward 80 localhost:80\n\
             Host plain\nHost -oProxyCommand=calc\nMatch exec \"true\"\n  HostName 6.6.6.6\nHost *\n  ServerAliveInterval 5\n",
        );
        let found = read(&path, &Library::default()).unwrap();
        let of = |name: &str| found.iter().find(|f| f.name == name).unwrap_or_else(|| panic!("{name}"));
        assert_eq!(found.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(), ["included", "web", "web-old", "db-1", "tunnel", "plain"]);
        // The user at the top of the file comes first, so it counts for every host.
        assert_eq!(of("web").target, target("nobody", "10.0.0.1", 2222, "/keys/my key", ""));
        assert_eq!(of("included").target.address, "10.0.0.9");
        assert_eq!(of("db-1").target, target("nobody", "db-1.example.com", 22, "", "-J jump"));
        assert!(!of("db-1").needs_file && !of("web").needs_file);
        assert_eq!((of("tunnel").target.address.as_str(), of("tunnel").needs_file), ("tunnel", true), "ssh keeps the forward");
        assert_eq!((of("plain").target.address.as_str(), of("plain").needs_file), ("plain", false));
    }

    #[test]
    fn known_hosts_stay_as_they_are() {
        let path = write("config-2", "Host web\n  HostName 10.0.0.1\n  User me\n  IdentityFile /k\nHost db\n  HostName 10.0.0.2\n  User me\n  IdentityFile /k\nHost skipped\n");
        let mut lib = Library::default();
        lib.save_ssh_args("me@10.0.0.1", Some("my web"), None);
        let found = read(&path, &lib).unwrap();
        assert!(found[0].known && !found[1].known);
        assert_eq!(add(&mut lib, &found, &["web".into(), "db".into()], None, &[]), Ok(1));
        assert_eq!(lib.hosts.iter().map(|h| h.name.as_str()).collect::<Vec<_>>(), ["my web", "db"]);
        assert_eq!(lib.default_credential(&lib.hosts[1]).map(|c| c.user.as_str()), Some("me"));
    }

    #[test]
    fn files_that_include_themselves_or_are_missing_are_handled() {
        let path = write("loop", "Include loop\nHost a\n");
        assert_eq!(read(&path, &Library::default()).unwrap().len(), 1);
        assert!(read(Path::new("no such file"), &Library::default()).is_err());
    }

    #[test]
    fn patterns_match_like_in_ssh() {
        assert!(glob("*.example.com", "a.Example.com") && glob("db-?", "db-1") && glob("*", "") && glob("a*b*c", "aXbYbZc"));
        assert!(!glob("db-?", "db-10") && !glob("a", "ab") && !glob("*.com", "a.org"));
    }
}
