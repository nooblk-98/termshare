//! Reads what people paste into the form for a new host: an address, an ssh command, a
//! block of an SSH config, the details from a provider's email, or a list of addresses.
//!
//! Pasted text comes from anywhere, so only options known to be harmless are taken over.
//! Everything else is named as left out, and the user may add it one by one. Nothing here
//! reads a file or runs a program.

use crate::hub::split_args;
use crate::library::{self, PLAIN_OPTS, VALUE_OPTS, quote};
use crate::ssh_config;
use serde::Serialize;

/// More than this is not something a person meant to paste here.
const MAX_BYTES: usize = 64 * 1024;
const MAX_HOSTS: usize = 200;

#[derive(Serialize, ts_rs::TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum PasteKind {
    Address,
    SshCommand,
    SshConfig,
    Details,
    List,
}

#[derive(Serialize, ts_rs::TS, Clone, Debug, PartialEq, Eq)]
#[ts(export)]
pub struct Pasted {
    pub from: PasteKind,
    pub hosts: Vec<PastedHost>,
}

#[derive(Serialize, ts_rs::TS, Clone, Debug, PartialEq, Eq)]
pub struct PastedHost {
    /// Empty when the text gave none.
    pub name: String,
    pub address: String,
    pub port: u16,
    pub user: String,
    /// Path of a key file, as written.
    pub key: String,
    /// Only a provider's details carry one. It is shown to nobody and saved as a secret.
    pub password: String,
    pub options: Vec<SshOption>,
    pub left_out: Vec<LeftOut>,
    /// This host is in the library already.
    pub known: bool,
}

#[derive(Serialize, ts_rs::TS, Clone, Debug, PartialEq, Eq)]
pub struct SshOption {
    pub name: String,
    pub value: String,
    /// What goes on the ssh command line.
    pub args: String,
}

#[derive(Serialize, ts_rs::TS, Clone, Debug, PartialEq, Eq)]
pub struct LeftOut {
    pub name: String,
    pub value: String,
    pub why: String,
    /// What adding it anyway puts on the command line. Empty when it cannot be added.
    pub args: String,
}

impl PastedHost {
    fn empty() -> PastedHost {
        PastedHost { name: String::new(), address: String::new(), port: 0, user: String::new(), key: String::new(), password: String::new(), options: vec![], left_out: vec![], known: false }
    }

    fn take(&mut self, name: &str, value: &str, args: String) {
        self.options.push(SshOption { name: name.into(), value: value.into(), args });
    }

    fn leave(&mut self, name: &str, value: &str, why: &str, args: String) {
        // Adding must not be refused later by the check of the options.
        let args = if library::clean_options(&args).is_ok() { args } else { String::new() };
        self.left_out.push(LeftOut { name: name.into(), value: value.into(), why: why.into(), args });
    }
}

const RUNS: &str = "Runs a program or loads a file on this PC.";
const CHECK: &str = "Changes how the server's identity is checked.";
const UNKNOWN: &str = "TermShare does not copy this option by itself.";

/// Options that only shape the connection. Everything not named here is left out.
const HARMLESS: &[&str] = &[
    "AddressFamily", "BatchMode", "Ciphers", "Compression", "ConnectTimeout", "ConnectionAttempts", "DynamicForward", "ExitOnForwardFailure",
    "ForwardAgent", "ForwardX11", "HostKeyAlgorithms", "IPQoS", "IdentitiesOnly", "KbdInteractiveAuthentication", "KexAlgorithms", "LocalForward",
    "LogLevel", "MACs", "NumberOfPasswordPrompts", "PasswordAuthentication", "PreferredAuthentications", "PubkeyAcceptedAlgorithms",
    "PubkeyAcceptedKeyTypes", "PubkeyAuthentication", "RekeyLimit", "RemoteCommand", "RemoteForward", "RequestTTY", "SendEnv",
    "ServerAliveCountMax", "ServerAliveInterval", "SetEnv", "TCPKeepAlive",
];

const RUNNERS: &[&str] = &["include", "knownhostscommand", "localcommand", "permitlocalcommand", "pkcs11provider", "proxycommand", "securitykeyprovider", "xauthlocation"];
const CHECKS: &[&str] = &["checkhostip", "globalknownhostsfile", "hostkeyalias", "nohostauthenticationforlocalhost", "stricthostkeychecking", "userknownhostsfile", "verifyhostkeydns"];

/// One setting, by the name an SSH config gives it.
fn option(h: &mut PastedHost, name: &str, value: &str) {
    let value = value.trim();
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric()) || value.chars().any(char::is_control) {
        return;
    }
    let lower = name.to_ascii_lowercase();
    let args = || format!("-o {}", quote(&format!("{name}={value}")));
    match lower.as_str() {
        "hostname" => match address(value) {
            Some(a) => h.address = a,
            None => h.leave("HostName", value, "This is not a server address.", String::new()),
        },
        "user" => match library::clean_user(value) {
            Ok(u) => h.user = u,
            Err(_) => h.leave("User", value, "This is not a user name.", String::new()),
        },
        "port" => match value.parse::<u16>() {
            Ok(p) if p > 0 => h.port = p,
            _ => h.leave("Port", value, "This is not a port.", String::new()),
        },
        "identityfile" => {
            if value.is_empty() || value.eq_ignore_ascii_case("none") {
            } else if value.starts_with('-') || value.contains(['%', '$']) {
                h.leave("IdentityFile", value, "Only ssh can work out where this file is.", args());
            } else if h.key.is_empty() {
                h.key = value.into();
            }
        }
        "proxyjump" => {
            if value.eq_ignore_ascii_case("none") {
            } else if value.is_empty() || value.starts_with('-') {
                h.leave("ProxyJump", value, UNKNOWN, String::new());
            } else {
                h.take("ProxyJump", value, format!("-J {}", quote(value)));
            }
        }
        // Asking is what ssh does anyway; every other answer trusts more.
        "stricthostkeychecking" if value.eq_ignore_ascii_case("yes") || value.eq_ignore_ascii_case("ask") => h.take("StrictHostKeyChecking", value, args()),
        l if RUNNERS.contains(&l) => h.leave(name, value, RUNS, args()),
        l if CHECKS.contains(&l) => h.leave(name, value, CHECK, args()),
        l => match HARMLESS.iter().find(|n| n.eq_ignore_ascii_case(l)) {
            Some(known) => h.take(known, value, format!("-o {}", quote(&format!("{known}={value}")))),
            None => h.leave(name, value, UNKNOWN, args()),
        },
    }
}

/// A server name or IP address, and nothing that ssh could read as something else.
fn address(text: &str) -> Option<String> {
    let name = |c: char| c.is_ascii_alphanumeric() || "_.-".contains(c);
    let v6 = |a: &str| {
        let (ip, zone) = a.split_once('%').unwrap_or((a, ""));
        ip.matches(':').count() >= 2 && ip.chars().all(|c| c.is_ascii_hexdigit() || c == ':' || c == '.') && zone.chars().all(name)
    };
    let plain = !text.starts_with(['-', '.']) && !text.is_empty() && text.chars().all(name);
    (text.len() <= 253 && (plain || v6(text))).then(|| text.to_string())
}

/// "user@address:port", "[address]:port" or "ssh://user@address".
fn login(text: &str) -> Option<PastedHost> {
    let mut s = text.trim();
    for scheme in ["ssh://", "sftp://"] {
        if s.get(..scheme.len()).is_some_and(|x| x.eq_ignore_ascii_case(scheme)) {
            s = &s[scheme.len()..];
        }
    }
    let s = s.strip_suffix('/').unwrap_or(s);
    if s.contains(char::is_whitespace) {
        return None;
    }
    let mut h = PastedHost::empty();
    let place = match s.rsplit_once('@') {
        Some((user, place)) => {
            // A password written into the address is dropped, not kept as part of the name.
            h.user = library::clean_user(user.split(':').next().unwrap_or("")).ok().filter(|u| !u.is_empty())?;
            place
        }
        None => s,
    };
    let (host, port) = match place.strip_prefix('[') {
        Some(rest) => {
            let (host, after) = rest.split_once(']')?;
            (host, if after.is_empty() { None } else { Some(after.strip_prefix(':')?) })
        }
        None if place.matches(':').count() == 1 => place.split_once(':').map(|(a, p)| (a, Some(p)))?,
        None => (place, None),
    };
    if let Some(p) = port {
        h.port = p.parse::<u16>().ok().filter(|p| *p > 0)?;
    }
    h.address = address(host)?;
    Some(h)
}

/// A whole ssh command line.
fn command(text: &str) -> Option<PastedHost> {
    // Lines continued for sh, cmd or PowerShell are one line.
    let mut joined = text.to_string();
    for end in ["\\\r\n", "\\\n", "^\r\n", "^\n", "`\r\n", "`\n"] {
        joined = joined.replace(end, " ");
    }
    let mut line = joined.trim();
    // A copied prompt: "$ ssh …", "PS C:\> ssh …".
    if let Some(at) = line.find("ssh") {
        let before = line[..at].trim_end();
        if before == "$" || before == "#" || before.ends_with('>') {
            line = &line[at..];
        }
    }
    if line.contains('\n') {
        return None;
    }
    let mut words = split_args(line).into_iter();
    let program = words.next()?.to_ascii_lowercase();
    if !matches!(program.rsplit(['/', '\\']).next(), Some("ssh" | "ssh.exe")) {
        return None;
    }

    let mut h = PastedHost::empty();
    let (mut target, mut options_over, mut run) = (None::<PastedHost>, false, vec![]);
    while let Some(word) = words.next() {
        if word == "--" && !options_over {
            options_over = true;
        } else if let Some(letters) = word.strip_prefix('-').filter(|l| !l.is_empty() && !options_over) {
            for (at, c) in letters.char_indices() {
                if VALUE_OPTS.contains(c) {
                    let rest = &letters[at + 1..];
                    let value = if rest.is_empty() { words.next()? } else { rest.to_string() };
                    flag(&mut h, c, &value);
                    break;
                }
                plain(&mut h, c)?;
            }
        } else if target.is_none() {
            target = Some(login(&word)?);
        } else {
            // From here on the words are the command for the server.
            run.push(word);
            run.extend(words.by_ref());
        }
    }

    let target = target?;
    h.address = target.address;
    if !target.user.is_empty() {
        h.user = target.user;
    }
    if h.port == 0 {
        h.port = target.port;
    }
    if !run.is_empty() {
        let run = run.join(" ");
        if !run.chars().any(char::is_control) {
            h.take("RemoteCommand", &run, format!("-t -o {}", quote(&format!("RemoteCommand={run}"))));
        }
    }
    Some(h)
}

/// An option without a value. `None` when ssh has no such letter.
fn plain(h: &mut PastedHost, c: char) -> Option<()> {
    let args = format!("-{c}");
    match c {
        'A' => h.take("ForwardAgent", "yes", args),
        'C' => h.take("Compression", "yes", args),
        '4' | '6' | 'a' | 'k' | 'K' | 'N' | 'q' | 't' | 'T' | 'v' | 'x' | 'X' | 'Y' => h.take(&args.clone(), "", args),
        _ if PLAIN_OPTS.contains(c) => h.leave(&args.clone(), "", UNKNOWN, args),
        _ => return None,
    }
    Some(())
}

/// An option with a value.
fn flag(h: &mut PastedHost, c: char, value: &str) {
    let args = format!("-{c} {}", quote(value));
    let name = format!("-{c}");
    match c {
        'p' => option(h, "Port", value),
        'l' => option(h, "User", value),
        'i' => option(h, "IdentityFile", value),
        'J' => option(h, "ProxyJump", value),
        'o' => {
            let at = value.find(|c: char| c == '=' || c.is_whitespace()).unwrap_or(value.len());
            let (key, rest) = value.split_at(at);
            let rest = rest.trim_start();
            option(h, key, rest.strip_prefix('=').unwrap_or(rest));
        }
        _ if value.is_empty() || value.starts_with('-') || value.chars().any(char::is_control) => h.leave(&name, value, UNKNOWN, String::new()),
        'L' => h.take("LocalForward", value, args),
        'R' => h.take("RemoteForward", value, args),
        'D' => h.take("DynamicForward", value, args),
        'b' | 'B' | 'c' | 'e' | 'm' => h.take(&name, value, args),
        'I' => h.leave(&name, value, RUNS, args),
        _ => h.leave(&name, value, UNKNOWN, args),
    }
}

/// Blocks of an SSH config.
fn config(text: &str) -> Option<Vec<PastedHost>> {
    // "Host web" or "Host=web", and not "Host name: web" from an email.
    let starts = |l: &str| {
        let l = l.trim();
        l.get(..4).is_some_and(|k| k.eq_ignore_ascii_case("host")) && l[4..].starts_with([' ', '\t', '=']) && !l[4..].contains(':')
    };
    if !text.contains('\n') || !text.lines().any(starts) {
        return None;
    }
    let out: Vec<PastedHost> = ssh_config::from_text(text)
        .into_iter()
        .filter_map(|(name, settings)| {
            let mut h = PastedHost::empty();
            for (key, value) in settings {
                option(&mut h, spelled(&key), &value.replace("%h", if key == "hostname" { &name } else { "%h" }));
            }
            if h.address.is_empty() {
                h.address = address(&name)?;
            }
            h.name = name;
            Some(h)
        })
        .collect();
    (!out.is_empty()).then_some(out)
}

/// The usual spelling of a setting that was read in small letters.
fn spelled(key: &str) -> &str {
    const OTHERS: &[&str] = &[
        "HostName", "User", "Port", "IdentityFile", "ProxyJump", "ProxyCommand", "LocalCommand", "PermitLocalCommand", "KnownHostsCommand",
        "PKCS11Provider", "SecurityKeyProvider", "XAuthLocation", "Include", "StrictHostKeyChecking", "UserKnownHostsFile", "GlobalKnownHostsFile",
        "VerifyHostKeyDNS", "HostKeyAlias", "CheckHostIP", "NoHostAuthenticationForLocalhost", "ControlMaster", "ControlPath", "ControlPersist",
        "AddKeysToAgent", "CertificateFile", "IdentityAgent",
    ];
    HARMLESS.iter().chain(OTHERS).find(|n| n.eq_ignore_ascii_case(key)).copied().unwrap_or(key)
}

/// "IP address: …", "Username: …", as a provider's email has them.
fn details(text: &str) -> Option<PastedHost> {
    let mut h = PastedHost::empty();
    let mut found = 0;
    for line in text.lines() {
        let bare = line.trim_start_matches(|c: char| !c.is_ascii_alphanumeric());
        let Some(at) = bare.find([':', '=']) else { continue };
        let key = bare[..at].trim().trim_end_matches('*').to_ascii_lowercase();
        let mut value = bare[at + 1..].trim();
        // "**Password:** x" in a formatted message.
        if line.trim_start().starts_with('*') || line.contains(":**") {
            value = value.trim_start_matches('*').trim();
        }
        let value = value.trim_matches('`');
        if value.is_empty() {
            continue;
        }
        match key.as_str() {
            "ip" | "ipv4" | "ip address" | "ipv4 address" | "address" | "host" | "host name" | "hostname" | "server" | "server ip" | "public ip" => {
                let Some(to) = login(value) else { continue };
                h.address = to.address;
                if to.port != 0 {
                    h.port = to.port;
                }
                if !to.user.is_empty() {
                    h.user = to.user;
                }
            }
            "user" | "username" | "user name" | "login" => match library::clean_user(value) {
                Ok(u) => h.user = u,
                Err(_) => continue,
            },
            "port" | "ssh port" => match value.parse::<u16>() {
                Ok(p) if p > 0 => h.port = p,
                _ => continue,
            },
            "password" | "pass" | "root password" => h.password = value.into(),
            "name" | "server name" | "label" => {
                h.name = value.into();
                continue;
            }
            _ => continue,
        }
        found += 1;
    }
    (!h.address.is_empty() && found > 1).then_some(h)
}

/// Several addresses or ssh commands.
fn list(text: &str) -> Option<Vec<PastedHost>> {
    let mut rows: Vec<&str> = text.lines().map(str::trim).filter(|l| !l.is_empty()).collect();
    if rows.len() == 1 {
        rows = rows[0].split([',', ';']).map(str::trim).filter(|l| !l.is_empty()).collect();
    }
    if rows.len() < 2 {
        return None;
    }
    rows.into_iter().map(|r| command(r).or_else(|| login(r))).collect()
}

fn hosts(text: &str) -> Option<(PasteKind, Vec<PastedHost>)> {
    if let Some(found) = config(text) {
        return Some((PasteKind::SshConfig, found));
    }
    if let Some(one) = command(text) {
        return Some((PasteKind::SshCommand, vec![one]));
    }
    if let Some(one) = details(text) {
        return Some((PasteKind::Details, vec![one]));
    }
    if let Some(found) = list(text) {
        return Some((PasteKind::List, found));
    }
    let word = ["ssh", "sftp", "scp", "host"].iter().any(|w| w.eq_ignore_ascii_case(text));
    login(text).filter(|_| !word).map(|one| (PasteKind::Address, vec![one]))
}

/// The ssh arguments for an address or command typed to connect right away. What a paste
/// would leave out is refused here, and can be added by saving the host.
pub fn typed(text: &str) -> Result<String, String> {
    let text = text.trim();
    let command = text.contains(char::is_whitespace) && !text.starts_with("ssh ");
    let read = if command { read(&format!("ssh {text}")) } else { read(text) };
    let host = match read {
        Some(Pasted { from: PasteKind::Address | PasteKind::SshCommand, mut hosts }) if hosts.len() == 1 => hosts.remove(0),
        _ => return Err("This doesn’t look like an address. Try user@address.".into()),
    };
    if !host.left_out.is_empty() {
        let names: Vec<&str> = host.left_out.iter().map(|l| l.name.as_str()).collect();
        return Err(format!("Not run, to keep you safe: {}. Save it as a host to add it.", names.join(", ")));
    }
    let mut args = vec![];
    if host.port != 22 {
        args.push(format!("-p {}", host.port));
    }
    if !host.key.is_empty() {
        args.push(format!("-i {}", quote(&host.key)));
    }
    args.extend(host.options.into_iter().map(|o| o.args));
    let to = if host.user.is_empty() { host.address } else { format!("{}@{}", host.user, host.address) };
    args.push(quote(&to));
    Ok(args.join(" "))
}

/// What the text is about, or nothing when it is not about a server.
pub fn read(text: &str) -> Option<Pasted> {
    let text = text.trim();
    if text.is_empty() || text.len() > MAX_BYTES {
        return None;
    }
    let (from, mut hosts) = hosts(text)?;
    hosts.truncate(MAX_HOSTS);
    for h in &mut hosts {
        if h.port == 0 {
            h.port = 22;
        }
    }
    Some(Pasted { from, hosts })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_text_reaches_ssh_only_when_harmless() {
        assert_eq!(typed("me@web").unwrap(), "me@web");
        assert_eq!(typed("me@web:2222").unwrap(), "-p 2222 me@web");
        assert_eq!(typed("me@web -p 2222 -A").unwrap(), "-p 2222 -A me@web");
        assert_eq!(typed("ssh -i /k -J hop web").unwrap(), "-i /k -J hop web");
        for bad in ["-o ProxyCommand=calc web", "web -oProxyCommand=calc", "ssh -F other web", "-o StrictHostKeyChecking=no web", "web; calc", "-V"] {
            assert!(typed(bad).is_err(), "{bad}");
        }
    }

    fn one(text: &str) -> PastedHost {
        let mut p = read(text).unwrap_or_else(|| panic!("nothing read from {text:?}"));
        assert_eq!(p.hosts.len(), 1, "{text:?}");
        p.hosts.remove(0)
    }
    fn args(h: &PastedHost) -> String {
        h.options.iter().map(|o| o.args.as_str()).collect::<Vec<_>>().join(" ")
    }
    fn left(h: &PastedHost) -> Vec<&str> {
        h.left_out.iter().map(|l| l.name.as_str()).collect()
    }
    fn target(h: &PastedHost) -> (&str, &str, u16) {
        (h.user.as_str(), h.address.as_str(), h.port)
    }

    #[test]
    fn addresses_are_read_in_their_usual_spellings() {
        for (text, expected) in [
            ("web-01", ("", "web-01", 22)),
            (" deploy@api.example.com ", ("deploy", "api.example.com", 22)),
            ("me@10.0.0.1:2222", ("me", "10.0.0.1", 2222)),
            ("ssh://me@host:2200/", ("me", "host", 2200)),
            ("[2001:db8::1]:23", ("", "2001:db8::1", 23)),
            ("root@fe80::1%eth0", ("root", "fe80::1%eth0", 22)),
            ("me@corp.com@gateway", ("me@corp.com", "gateway", 22)),
            ("me:secret@host", ("me", "host", 22)),
        ] {
            assert_eq!(target(&one(text)), expected, "{text}");
            assert_eq!(read(text).unwrap().from, PasteKind::Address, "{text}");
        }
        for text in ["", "my new server", "@host", "ssh", "host", "a@host:99999", "-oProxyCommand=calc", "what?", "Host web"] {
            assert_eq!(read(text), None, "{text:?}");
        }
    }

    #[test]
    fn an_ssh_command_is_taken_apart() {
        let h = one("ssh -i ~/.ssh/id_ed25519 -p 2222 -J bastion.example.com -L 5432:localhost:5432 deploy@api.example.com");
        assert_eq!(target(&h), ("deploy", "api.example.com", 2222));
        assert_eq!(h.key, "~/.ssh/id_ed25519", "the whole path, not only the file name");
        assert_eq!(args(&h), "-J bastion.example.com -L 5432:localhost:5432");
        assert!(h.left_out.is_empty());
        assert_eq!(target(&one("$ ssh host.example.com -l admin -p22")), ("admin", "host.example.com", 22));
        assert_eq!(target(&one(r"PS C:\Users\me> ssh.exe me@box")), ("me", "box", 22));
        assert_eq!(one("ssh -i \"C:\\my keys\\id\" me@box").key, r"C:\my keys\id");
        assert_eq!(target(&one("ssh -p 2200 \\\n  me@box")), ("me", "box", 2200));
    }

    #[test]
    fn letters_written_together_are_read_one_by_one() {
        let h = one("ssh -tp 2222 user@host");
        assert_eq!(target(&h), ("user", "host", 2222));
        assert_eq!(args(&h), "-t");
        let h = one("ssh -ACp2200 user@host");
        assert_eq!((h.port, args(&h).as_str()), (2200, "-A -C"));
        assert_eq!(read("ssh -Z user@host"), None);
        assert_eq!(read("ssh -p"), None);
    }

    #[test]
    fn a_command_for_the_server_is_kept_as_one() {
        let h = one("ssh me@box 'tmux attach -t work'");
        assert_eq!(args(&h), "-t -o \"RemoteCommand=tmux attach -t work\"");
        assert!(library::clean_options(&args(&h)).is_ok());
    }

    #[test]
    fn options_that_run_something_or_trust_too_much_are_left_out() {
        let h = one("ssh -o ProxyCommand=\"nc %h %p\" -o StrictHostKeyChecking=no -oKnownHostsCommand=calc -o PKCS11Provider=evil.dll -F other -I lib.dll -f -o SomethingNew=1 root@203.0.113.50");
        assert!(h.options.is_empty(), "{:?}", h.options);
        assert_eq!(left(&h), ["ProxyCommand", "StrictHostKeyChecking", "KnownHostsCommand", "PKCS11Provider", "-F", "-I", "-f", "SomethingNew"]);
        assert_eq!(h.left_out[0].args, "-o \"ProxyCommand=nc %h %p\"");
        for l in &h.left_out {
            assert!(l.args.is_empty() || library::clean_options(&l.args).is_ok(), "{l:?}");
        }
        for value in ["no", "off", "accept-new"] {
            assert_eq!(left(&one(&format!("ssh -o stricthostkeychecking={value} a@b"))), ["stricthostkeychecking"], "{value}");
        }
        assert!(one("ssh -o StrictHostKeyChecking=yes a@b").left_out.is_empty());
    }

    #[test]
    fn a_config_is_read_without_following_includes() {
        let p = read(
            "Include ~/.ssh/other\nHost web-01 web-old\n  HostName 10.20.0.11\n  User deploy\n\nHost queue-01\n\tHostName=%h.example.com\n\tProxyJump bastion\n\tLocalForward 80 localhost:80\n\tLocalForward 81 localhost:81\n\n\
             Host reports\n  ProxyCommand nc %h %p\n  IdentityFile ~/keys/%h\n\nHost *\n  ServerAliveInterval 30\n  User fallback\n",
        )
        .unwrap();
        assert_eq!(p.from, PasteKind::SshConfig);
        let names: Vec<&str> = p.hosts.iter().map(|h| h.name.as_str()).collect();
        assert_eq!(names, ["web-01", "web-old", "queue-01", "reports"]);
        assert_eq!(target(&p.hosts[0]), ("deploy", "10.20.0.11", 22));
        assert_eq!(target(&p.hosts[2]), ("fallback", "queue-01.example.com", 22));
        assert_eq!(args(&p.hosts[2]), "-J bastion -o \"LocalForward=80 localhost:80\" -o \"LocalForward=81 localhost:81\" -o ServerAliveInterval=30");
        assert_eq!(left(&p.hosts[2]), ["Include"]);
        assert_eq!(left(&p.hosts[3]), ["Include", "ProxyCommand", "IdentityFile"]);
    }

    #[test]
    fn a_providers_email_gives_the_password_too() {
        let h = one("Your server is ready!\n\n- IP Address: 203.0.113.50\n- Username: root\n- **Password:** p@ss word:1\n- Name: web\n");
        assert_eq!(target(&h), ("root", "203.0.113.50", 22));
        assert_eq!((h.password.as_str(), h.name.as_str()), ("p@ss word:1", "web"));
        assert_eq!(read("Host name: 10.0.0.1\nPort: 2222").unwrap().from, PasteKind::Details);
        assert_eq!(read("Note: hello\nUsername: root"), None);
    }

    #[test]
    fn a_list_needs_every_line_to_be_a_server() {
        let p = read("me@a\nssh -p 2200 me@b\nc.example.com").unwrap();
        assert_eq!(p.from, PasteKind::List);
        assert_eq!(p.hosts.iter().map(|h| h.port).collect::<Vec<_>>(), [22, 2200, 22]);
        assert_eq!(read("a.example.com, b.example.com").unwrap().hosts.len(), 2);
        assert_eq!(read("me@a\nthis is not one"), None);
        assert_eq!(read(&"a".repeat(MAX_BYTES + 1)), None);
    }
}
