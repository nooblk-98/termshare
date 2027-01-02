//! The saved host library: nested folders, hosts and reusable credentials.
//!
//! Folders pass their credentials and agent permission profile down to everything
//! inside them. A host can add its own credentials, pick another default, or set
//! its own profile. Secrets are never stored here: a password credential only
//! records *where* its secret lives (see `secrets`).

use crate::settings::SavedHost;
use serde::{Deserialize, Serialize};

pub type Id = u64;

/// Profile used when neither the host nor any parent folder sets one.
pub const FALLBACK_PROFILE: &str = "Private";

#[derive(Serialize, Deserialize, ts_rs::TS, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum HostKind {
    #[default]
    Server,
    Database,
    Layers,
    Container,
    Home,
    Web,
}

impl HostKind {
    pub const ALL: [HostKind; 6] =
        [HostKind::Server, HostKind::Database, HostKind::Layers, HostKind::Container, HostKind::Home, HostKind::Web];

    pub fn label(self) -> &'static str {
        match self {
            HostKind::Server => "Server",
            HostKind::Database => "Database",
            HostKind::Layers => "Cache or worker",
            HostKind::Container => "Container",
            HostKind::Home => "Home",
            HostKind::Web => "Website",
        }
    }
}

/// Which secret store holds a credential's password.
#[derive(Serialize, Deserialize, ts_rs::TS, Clone, Copy, Debug, PartialEq, Eq, Default)]
#[serde(rename_all = "kebab-case")]
pub enum SecretPlace {
    /// Nothing is saved: ask on every connection.
    #[default]
    Ask,
    /// Windows Credential Manager.
    System,
    /// The encrypted TermShare vault.
    Vault,
}

#[derive(Serialize, Deserialize, ts_rs::TS, Clone, Debug, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum Auth {
    /// A private key file. The passphrase, if saved, lives in `passphrase`.
    Key {
        path: String,
        #[serde(default)]
        passphrase: SecretPlace,
    },
    Password {
        #[serde(default)]
        secret: SecretPlace,
    },
    /// Keys offered by the running SSH agent.
    Agent,
}

impl Auth {
    pub fn label(&self) -> &'static str {
        match self {
            Auth::Key { .. } => "SSH key",
            Auth::Password { .. } => "Password",
            Auth::Agent => "SSH agent",
        }
    }

    /// Where this credential's secret is stored.
    pub fn secret_place(&self) -> SecretPlace {
        match self {
            Auth::Key { passphrase, .. } => *passphrase,
            Auth::Password { secret } => *secret,
            Auth::Agent => SecretPlace::Ask,
        }
    }
}

#[derive(Serialize, Deserialize, ts_rs::TS, Clone, Debug, PartialEq, Eq)]
pub struct Credential {
    pub id: Id,
    pub name: String,
    pub user: String,
    pub auth: Auth,
}

#[derive(Serialize, Deserialize, ts_rs::TS, Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    pub id: Id,
    pub name: String,
    #[serde(default)]
    pub parent: Option<Id>,
    /// Tab-group colour index for a top-level folder (see `theme::group_color`).
    #[serde(default)]
    pub color: Option<u8>,
    /// Permission profile inherited by everything inside.
    #[serde(default)]
    pub profile: Option<String>,
    /// Credentials offered to everything inside; the first is the default.
    #[serde(default)]
    pub credentials: Vec<Id>,
}

#[derive(Serialize, Deserialize, ts_rs::TS, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct Host {
    pub id: Id,
    pub name: String,
    pub address: String,
    pub port: u16,
    /// Login used when no credential applies.
    pub user: String,
    pub folder: Option<Id>,
    pub kind: HostKind,
    /// Own permission profile; `None` inherits the folder's.
    pub profile: Option<String>,
    pub credentials: Vec<Id>,
    pub default_credential: Option<Id>,
    /// How long a join code for this host lasts, in minutes. `None` = until ended.
    pub share_minutes: Option<u32>,
    /// Own terminal theme id; `None` follows the app.
    pub terminal_theme: Option<String>,
    /// Other ssh options, passed through unchanged (e.g. `-J jump`).
    pub extra_args: String,
    pub last_used: Option<String>,
}

impl Default for Host {
    fn default() -> Self {
        Host {
            id: 0,
            name: String::new(),
            address: String::new(),
            port: 22,
            user: String::new(),
            folder: None,
            kind: HostKind::Server,
            profile: None,
            credentials: vec![],
            default_credential: None,
            share_minutes: Some(60),
            terminal_theme: None,
            extra_args: String::new(),
            last_used: None,
        }
    }
}

/// Where an inherited value comes from.
#[derive(Serialize, ts_rs::TS, Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    Host,
    Folder(String),
    App,
}

impl Origin {
    pub fn label(&self) -> String {
        match self {
            Origin::Host => "Set on host".into(),
            Origin::Folder(f) => format!("From {f}"),
            Origin::App => "App default".into(),
        }
    }
}

/// One credential a host can use, and where it comes from.
#[derive(Serialize, ts_rs::TS, Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub id: Id,
    pub origin: Origin,
    pub default: bool,
}

#[derive(Serialize, Deserialize, ts_rs::TS, Clone, Debug, PartialEq, Eq, Default)]
#[serde(default)]
pub struct Library {
    pub folders: Vec<Folder>,
    pub hosts: Vec<Host>,
    pub credentials: Vec<Credential>,
    next_id: Id,
}

impl Library {
    /// A new id, unique across folders, hosts and credentials.
    pub fn new_id(&mut self) -> Id {
        let used = self
            .folders
            .iter()
            .map(|f| f.id)
            .chain(self.hosts.iter().map(|h| h.id))
            .chain(self.credentials.iter().map(|c| c.id))
            .max()
            .unwrap_or(0);
        self.next_id = self.next_id.max(used) + 1;
        self.next_id
    }

    pub fn folder(&self, id: Id) -> Option<&Folder> {
        self.folders.iter().find(|f| f.id == id)
    }

    pub fn host(&self, id: Id) -> Option<&Host> {
        self.hosts.iter().find(|h| h.id == id)
    }

    pub fn host_mut(&mut self, id: Id) -> Option<&mut Host> {
        self.hosts.iter_mut().find(|h| h.id == id)
    }

    pub fn folder_mut(&mut self, id: Id) -> Option<&mut Folder> {
        self.folders.iter_mut().find(|f| f.id == id)
    }

    pub fn credential(&self, id: Id) -> Option<&Credential> {
        self.credentials.iter().find(|c| c.id == id)
    }

    /// The folder itself, then its parents up to the top. Safe against loops in a
    /// hand-edited settings file.
    pub fn ancestry(&self, folder: Option<Id>) -> Vec<&Folder> {
        let mut out: Vec<&Folder> = vec![];
        let mut next = folder;
        while let Some(f) = next.and_then(|id| self.folder(id)) {
            if out.iter().any(|x| x.id == f.id) {
                break;
            }
            out.push(f);
            next = f.parent;
        }
        out
    }

    /// The top-level folder that contains `folder` (used for tab groups and colours).
    pub fn root_of(&self, folder: Option<Id>) -> Option<&Folder> {
        self.ancestry(folder).last().copied()
    }

    /// "Production / Data / Replicas".
    pub fn path(&self, folder: Option<Id>) -> String {
        let mut names: Vec<&str> = self.ancestry(folder).iter().map(|f| f.name.as_str()).collect();
        names.reverse();
        names.join(" / ")
    }

    pub fn is_within(&self, folder: Option<Id>, root: Id) -> bool {
        self.ancestry(folder).iter().any(|f| f.id == root)
    }

    pub fn subfolders(&self, parent: Option<Id>) -> Vec<&Folder> {
        self.folders.iter().filter(|f| f.parent == parent).collect()
    }

    pub fn hosts_within(&self, root: Id) -> usize {
        self.hosts.iter().filter(|h| self.is_within(h.folder, root)).count()
    }

    /// Folders in tree order with their depth, parents before children.
    pub fn folder_tree(&self) -> Vec<(usize, &Folder)> {
        fn walk<'a>(lib: &'a Library, parent: Option<Id>, depth: usize, out: &mut Vec<(usize, &'a Folder)>) {
            if depth > 32 {
                return;
            }
            for f in lib.subfolders(parent) {
                out.push((depth, f));
                walk(lib, Some(f.id), depth + 1, out);
            }
        }
        let mut out = vec![];
        walk(self, None, 0, &mut out);
        out
    }

    /// Profile a folder hands down, and the folder that set it.
    pub fn folder_profile(&self, folder: Option<Id>) -> (String, Origin) {
        for f in self.ancestry(folder) {
            if let Some(p) = &f.profile {
                return (p.clone(), Origin::Folder(f.name.clone()));
            }
        }
        (FALLBACK_PROFILE.to_string(), Origin::App)
    }

    pub fn host_profile(&self, host: &Host) -> (String, Origin) {
        match &host.profile {
            Some(p) => (p.clone(), Origin::Host),
            None => self.folder_profile(host.folder),
        }
    }

    /// Default credential a folder hands down, and the folder that set it.
    pub fn folder_credential(&self, folder: Option<Id>) -> Option<(Id, String)> {
        self.ancestry(folder)
            .into_iter()
            .find_map(|f| f.credentials.iter().find(|c| self.credential(**c).is_some()).map(|c| (*c, f.name.clone())))
    }

    /// Every credential this host can sign in with: its own first, then each parent folder's.
    pub fn offers(&self, host: &Host) -> Vec<Offer> {
        let mut out: Vec<Offer> = vec![];
        let mut add = |id: Id, origin: Origin| {
            if self.credential(id).is_some() && !out.iter().any(|o| o.id == id) {
                out.push(Offer { id, origin, default: false });
            }
        };
        for id in &host.credentials {
            add(*id, Origin::Host);
        }
        for f in self.ancestry(host.folder) {
            for id in &f.credentials {
                add(*id, Origin::Folder(f.name.clone()));
            }
        }
        let default = host
            .default_credential
            .filter(|d| out.iter().any(|o| o.id == *d))
            .or_else(|| self.folder_credential(host.folder).map(|(id, _)| id))
            .or_else(|| out.first().map(|o| o.id));
        for o in out.iter_mut() {
            o.default = Some(o.id) == default;
        }
        out
    }

    pub fn default_credential(&self, host: &Host) -> Option<&Credential> {
        self.offers(host).iter().find(|o| o.default).and_then(|o| self.credential(o.id))
    }

    /// The login name for a connection: the credential's user, else the host's own.
    pub fn login(&self, host: &Host, credential: Option<Id>) -> String {
        credential
            .and_then(|c| self.credential(c))
            .map(|c| c.user.trim())
            .filter(|u| !u.is_empty())
            .unwrap_or(host.user.trim())
            .to_string()
    }

    /// Arguments for the system ssh client, quoted for `hub::split_args`.
    pub fn ssh_args(&self, host: &Host, credential: Option<Id>) -> String {
        let mut parts: Vec<String> = vec![];
        if host.port != 22 {
            parts.push(format!("-p {}", host.port));
        }
        match credential.and_then(|c| self.credential(c)).map(|c| &c.auth) {
            // Offer only this key, so a full agent cannot use up the server's sign-in tries.
            Some(Auth::Key { path, .. }) if !path.trim().is_empty() => {
                parts.push(format!("-i {} -o IdentitiesOnly=yes", quote(path.trim())))
            }
            Some(Auth::Password { .. }) => {
                parts.push("-o PreferredAuthentications=keyboard-interactive,password -o PubkeyAuthentication=no".into())
            }
            _ => {}
        }
        if !host.extra_args.trim().is_empty() {
            parts.push(host.extra_args.trim().to_string());
        }
        let user = self.login(host, credential);
        let address = host.address.trim();
        parts.push(quote(&if user.is_empty() { address.to_string() } else { format!("{user}@{address}") }));
        parts.join(" ")
    }

    /// Case-insensitive search over name, address, login and folder path.
    pub fn matches(&self, host: &Host, query: &str) -> bool {
        let hay = format!("{} {} {} {}", host.name, host.address, host.user, self.path(host.folder)).to_lowercase();
        query.to_lowercase().split_whitespace().all(|t| hay.contains(t))
    }

    /// Find a host by name (any letter case), or by what its ssh arguments would be.
    pub fn find(&self, key: &str) -> Option<&Host> {
        let k = key.trim();
        if k.is_empty() {
            return None;
        }
        self.hosts.iter().find(|h| h.name.eq_ignore_ascii_case(k)).or_else(|| {
            let t = Target::parse(k);
            self.hosts.iter().find(|h| self.is_target(h, &t))
        })
    }

    fn is_target(&self, h: &Host, t: &Target) -> bool {
        let same_user = t.user.is_empty()
            || h.user == t.user
            || self.offers(h).iter().any(|o| self.credential(o.id).is_some_and(|c| c.user == t.user));
        !t.address.is_empty() && h.address.eq_ignore_ascii_case(&t.address) && h.port == t.port && same_user
    }

    /// Top-level folder with this name, created when missing.
    pub fn ensure_folder(&mut self, name: &str) -> Option<Id> {
        let name = name.trim();
        if name.is_empty() || name.eq_ignore_ascii_case("ungrouped") {
            return None;
        }
        if let Some(f) = self.folders.iter().find(|f| f.parent.is_none() && f.name.eq_ignore_ascii_case(name)) {
            return Some(f.id);
        }
        Some(self.add_folder(name, None))
    }

    pub fn add_folder(&mut self, name: &str, parent: Option<Id>) -> Id {
        let id = self.new_id();
        let color = parent.is_none().then(|| (self.folders.iter().filter(|f| f.parent.is_none()).count() % 8) as u8);
        self.folders.push(Folder {
            id,
            name: name.trim().to_string(),
            parent,
            color,
            profile: None,
            credentials: vec![],
        });
        id
    }

    /// Remove a folder. Its hosts and subfolders move up to its parent.
    pub fn remove_folder(&mut self, id: Id) {
        let parent = self.folder(id).and_then(|f| f.parent);
        for f in self.folders.iter_mut().filter(|f| f.parent == Some(id)) {
            f.parent = parent;
        }
        for h in self.hosts.iter_mut().filter(|h| h.folder == Some(id)) {
            h.folder = parent;
        }
        self.folders.retain(|f| f.id != id);
    }

    /// Remove a credential and every reference to it.
    pub fn remove_credential(&mut self, id: Id) {
        self.credentials.retain(|c| c.id != id);
        for f in self.folders.iter_mut() {
            f.credentials.retain(|c| *c != id);
        }
        for h in self.hosts.iter_mut() {
            h.credentials.retain(|c| *c != id);
            if h.default_credential == Some(id) {
                h.default_credential = None;
            }
        }
    }

    /// Add a host from ssh arguments, or update the one that already points there.
    /// Returns `(host id, updated an existing host)`.
    pub fn save_ssh_args(&mut self, args: &str, name: Option<&str>, folder: Option<&str>) -> (Id, bool) {
        let t = Target::parse(args);
        let name = name.map(str::trim).filter(|n| !n.is_empty());
        let folder_id = folder.and_then(|f| self.ensure_folder(f));
        if let Some(id) = self.hosts.iter().find(|h| self.is_target(h, &t)).map(|h| h.id) {
            if let Some(h) = self.host_mut(id) {
                if let Some(n) = name {
                    h.name = n.chars().take(60).collect();
                }
                if folder.is_some() {
                    h.folder = folder_id;
                }
            }
            return (id, true);
        }
        let key = (!t.key.is_empty()).then(|| self.ensure_key(&t.user, &t.key));
        let id = self.new_id();
        let fallback = if t.address.is_empty() { args.trim().to_string() } else { t.address.clone() };
        self.hosts.push(Host {
            id,
            name: name.map(str::to_string).unwrap_or(fallback).chars().take(60).collect(),
            address: t.address,
            port: t.port,
            user: t.user,
            folder: folder_id,
            credentials: key.into_iter().collect(),
            default_credential: key,
            extra_args: t.extra,
            ..Default::default()
        });
        (id, false)
    }

    fn ensure_key(&mut self, user: &str, path: &str) -> Id {
        let found = self
            .credentials
            .iter()
            .find(|c| c.user == user && matches!(&c.auth, Auth::Key { path: p, .. } if p == path))
            .map(|c| c.id);
        if let Some(id) = found {
            return id;
        }
        let id = self.new_id();
        let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
        self.credentials.push(Credential {
            id,
            name: if user.is_empty() { file.to_string() } else { format!("{user}, {file}") },
            user: user.to_string(),
            auth: Auth::Key { path: path.to_string(), passphrase: SecretPlace::Ask },
        });
        id
    }

    /// Build a library from the flat host list of older versions.
    pub fn from_legacy(hosts: &[SavedHost], groups: &[String]) -> Library {
        let mut lib = Library::default();
        for g in groups {
            lib.ensure_folder(g);
        }
        for h in hosts {
            let (id, updated) = lib.save_ssh_args(&h.args, Some(&h.name), Some(&h.group));
            if let (false, Some(n)) = (updated, lib.host_mut(id)) {
                n.last_used = h.last_used.clone();
            }
        }
        lib
    }
}

/// Quote a value so `hub::split_args` reads it back as one argument.
fn quote(v: &str) -> String {
    if v.contains(char::is_whitespace) { format!("\"{v}\"") } else { v.to_string() }
}

/// What a line of ssh arguments points at.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub user: String,
    pub address: String,
    pub port: u16,
    pub key: String,
    /// Every option that has no field of its own.
    pub extra: String,
}

impl Target {
    pub fn parse(args: &str) -> Target {
        const VALUE_OPTS: &str = "BbcDEeFIiJLlmOopQRSWw";
        let mut t = Target { user: String::new(), address: String::new(), port: 22, key: String::new(), extra: String::new() };
        let mut extra: Vec<String> = vec![];
        let mut toks = crate::hub::split_args(args).into_iter().peekable();
        if toks.peek().is_some_and(|x| x.eq_ignore_ascii_case("ssh")) {
            toks.next();
        }
        while let Some(tok) = toks.next() {
            let Some(opt) = tok.strip_prefix('-').and_then(|r| r.chars().next()) else {
                if t.address.is_empty() {
                    // ssh splits at the last '@', so a user name may contain one.
                    match tok.rsplit_once('@') {
                        Some((u, a)) => (t.user, t.address) = (u.to_string(), a.to_string()),
                        None => t.address = tok,
                    }
                } else {
                    extra.push(quote(&tok));
                }
                continue;
            };
            if !VALUE_OPTS.contains(opt) {
                extra.push(tok);
                continue;
            }
            let value = if tok.len() > 2 { tok[2..].to_string() } else { toks.next().unwrap_or_default() };
            match opt {
                'p' if value.parse::<u16>().is_ok() => t.port = value.parse().unwrap_or(22),
                'i' if t.key.is_empty() => t.key = value,
                'l' => t.user = value,
                _ => extra.push(format!("-{opt} {}", quote(&value))),
            }
        }
        t.extra = extra.join(" ");
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cred(lib: &mut Library, name: &str, user: &str, auth: Auth) -> Id {
        let id = lib.new_id();
        lib.credentials.push(Credential { id, name: name.into(), user: user.into(), auth });
        id
    }

    /// Production (profile, 2 credentials) / Data / Replicas, as in the design.
    fn sample() -> (Library, Id, Id) {
        let mut lib = Library::default();
        let prod = lib.add_folder("Production", None);
        let data = lib.add_folder("Data", Some(prod));
        let deploy = cred(&mut lib, "Production deploy", "deploy", Auth::Agent);
        let admin = cred(&mut lib, "Production admin", "admin", Auth::Password { secret: SecretPlace::Ask });
        let f = lib.folder_mut(prod).unwrap();
        f.profile = Some("Production".into());
        f.credentials = vec![deploy, admin];
        let id = lib.new_id();
        lib.hosts.push(Host { id, name: "db".into(), address: "10.0.0.5".into(), folder: Some(data), ..Default::default() });
        (lib, id, admin)
    }

    #[test]
    fn hosts_inherit_profile_and_credentials_from_parent_folders() {
        let (mut lib, id, admin) = sample();
        let h = lib.host(id).unwrap().clone();
        assert_eq!(lib.path(h.folder), "Production / Data");
        assert_eq!(lib.host_profile(&h), ("Production".into(), Origin::Folder("Production".into())));
        assert_eq!(lib.offers(&h).len(), 2);
        assert_eq!(lib.default_credential(&h).unwrap().user, "deploy");

        let own = cred(&mut lib, "Database owner", "postgres", Auth::Agent);
        let h = lib.host_mut(id).unwrap();
        h.credentials = vec![own];
        h.profile = Some("Read-only".into());
        let h = h.clone();
        assert_eq!(lib.host_profile(&h).1, Origin::Host);
        assert_eq!(lib.offers(&h).len(), 3);
        assert_eq!(lib.default_credential(&h).unwrap().user, "deploy", "the folder default still wins");
        lib.host_mut(id).unwrap().default_credential = Some(admin);
        let h = lib.host(id).unwrap();
        assert_eq!(lib.default_credential(h).unwrap().user, "admin");
    }

    #[test]
    fn hosts_without_a_profile_are_private() {
        assert_eq!(Library::default().host_profile(&Host::default()), ("Private".into(), Origin::App));
    }

    #[test]
    fn removing_folders_and_credentials_leaves_no_dangling_links() {
        let (mut lib, id, admin) = sample();
        let prod = lib.folders[0].id;
        let data = lib.folders[1].id;
        lib.host_mut(id).unwrap().default_credential = Some(admin);
        lib.remove_credential(admin);
        assert_eq!(lib.folder(prod).unwrap().credentials.len(), 1);
        assert_eq!(lib.host(id).unwrap().default_credential, None);
        lib.remove_folder(data);
        assert_eq!(lib.host(id).unwrap().folder, Some(prod));
        lib.remove_folder(prod);
        assert_eq!(lib.host(id).unwrap().folder, None);
    }

    #[test]
    fn folder_loops_do_not_hang() {
        let mut lib = Library::default();
        let a = lib.add_folder("a", None);
        let b = lib.add_folder("b", Some(a));
        lib.folder_mut(a).unwrap().parent = Some(b);
        assert_eq!(lib.ancestry(Some(a)).len(), 2);
        let _ = lib.folder_tree();
    }

    #[test]
    fn ssh_arguments_parse_into_fields_and_back() {
        let t = Target::parse("-i \"C:\\my keys\\id\" -J jump deploy@web-01 -p 2222 -A");
        assert_eq!((t.user.as_str(), t.address.as_str(), t.port), ("deploy", "web-01", 2222));
        assert_eq!(t.key, "C:\\my keys\\id");
        assert_eq!(t.extra, "-J jump -A");
        assert_eq!(Target::parse("ssh me@nas").address, "nas");

        let mut lib = Library::default();
        let (id, _) = lib.save_ssh_args("-i \"C:\\my keys\\id\" -J jump deploy@web-01 -p 2222", None, None);
        let h = lib.host(id).unwrap();
        let args = lib.ssh_args(h, h.default_credential);
        let back = Target::parse(&args);
        assert_eq!((back.user.as_str(), back.address.as_str(), back.port), ("deploy", "web-01", 2222));
        assert_eq!(back.key, "C:\\my keys\\id");
        assert!(args.contains("-J jump"));
    }

    #[test]
    fn saving_the_same_target_updates_instead_of_duplicating() {
        let mut lib = Library::default();
        let (a, updated) = lib.save_ssh_args("u@h -p 2222", Some("web"), Some("prod"));
        assert!(!updated);
        let (b, updated) = lib.save_ssh_args("-p 2222 u@h", Some("web-01"), None);
        assert!(updated && a == b);
        assert_eq!(lib.host(a).unwrap().name, "web-01");
        assert_eq!(lib.path(lib.host(a).unwrap().folder), "prod");
        assert!(!lib.save_ssh_args("u@h", None, None).1, "another port is another host");
        assert!(lib.find("WEB-01").is_some() && lib.find("u@h -p 2222").is_some() && lib.find("nope").is_none());
    }

    #[test]
    fn legacy_hosts_and_groups_move_into_folders() {
        let mk = |name: &str, args: &str, group: &str| SavedHost {
            name: name.into(),
            args: args.into(),
            group: group.into(),
            last_used: Some("2026-01-01T00:00:00Z".into()),
            order: None,
        };
        let lib = Library::from_legacy(
            &[mk("web", "deploy@web -i k", "prod"), mk("db", "deploy@db -i k", "prod"), mk("nas", "nas", "")],
            &["prod".into(), "empty".into()],
        );
        assert_eq!(lib.hosts.len(), 3);
        assert_eq!(lib.folders.len(), 2, "empty groups are kept");
        assert_eq!(lib.credentials.len(), 1, "one key used twice is one credential");
        assert!(lib.hosts.iter().all(|h| h.last_used.is_some()));
        assert_eq!(lib.find("nas").unwrap().folder, None);
    }

    #[test]
    fn library_survives_a_settings_roundtrip() {
        let (lib, _, _) = sample();
        let back: Library = serde_json::from_str(&serde_json::to_string(&lib).unwrap()).unwrap();
        assert_eq!(back, lib);
    }
}
