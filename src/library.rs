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

/// Longest name of a host, folder or credential.
const MAX_NAME: usize = 60;
/// Longest time a join code may last: 30 days.
const MAX_SHARE: u32 = 60 * 24 * 30;
/// Far above the counted ids, and still exact as a number in the page.
const RANDOM_IDS: std::ops::Range<Id> = 1 << 40..1 << 52;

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
    /// Offered to every host. Otherwise only to the folders and hosts that list it.
    #[serde(default)]
    pub global: bool,
}

#[derive(Serialize, Deserialize, ts_rs::TS, Clone, Debug, PartialEq, Eq)]
pub struct Folder {
    pub id: Id,
    pub name: String,
    #[serde(default)]
    pub parent: Option<Id>,
    /// Colour index (see `theme::group_color`). `None`: grey at the top, and inside another
    /// folder the colour of that one.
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
    /// Own colour; `None` follows the folder's.
    pub color: Option<u8>,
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
            color: None,
            last_used: None,
        }
    }
}

/// Where an inherited value comes from.
#[derive(Serialize, ts_rs::TS, Clone, Debug, PartialEq, Eq)]
pub enum Origin {
    Host,
    Folder(String),
    Global,
    App,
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
            .chain(self.credentials.iter().map(|c| c.id).filter(|id| *id < RANDOM_IDS.start))
            .max()
            .unwrap_or(0);
        self.next_id = self.next_id.max(used) + 1;
        self.next_id
    }

    /// An id for a new credential. Saved passwords are found by it, and they can outlive the
    /// settings file: counting from 1 again would hand an old password to a new credential.
    pub fn new_credential_id(&self) -> Id {
        loop {
            let id = rand::random_range(RANDOM_IDS);
            if self.credential(id).is_none() {
                return id;
            }
        }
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

    /// "Production / Data / Replicas".
    pub fn path(&self, folder: Option<Id>) -> String {
        let mut names: Vec<&str> = self.ancestry(folder).iter().map(|f| f.name.as_str()).collect();
        names.reverse();
        names.join(" / ")
    }

    pub fn is_within(&self, folder: Option<Id>, root: Id) -> bool {
        self.ancestry(folder).iter().any(|f| f.id == root)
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

    /// Where a credential sits, as names: "Global", a folder and those around it, or a host
    /// in its folder. Empty for one that nothing lists.
    pub fn home(&self, credential: Id) -> Vec<&str> {
        if self.credential(credential).is_some_and(|c| c.global) {
            return vec!["Global"];
        }
        let (folder, host) = match self.folders.iter().find(|f| f.credentials.contains(&credential)) {
            Some(f) => (Some(f.id), None),
            None => match self.hosts.iter().find(|h| h.credentials.contains(&credential)) {
                Some(h) => (h.folder, Some(h.name.as_str())),
                None => return vec![],
            },
        };
        let mut names: Vec<&str> = self.ancestry(folder).iter().rev().map(|f| f.name.as_str()).collect();
        names.extend(host);
        names
    }

    /// Default credential a folder hands down, and the folder that set it.
    pub fn folder_credential(&self, folder: Option<Id>) -> Option<(Id, String)> {
        self.ancestry(folder)
            .into_iter()
            .find_map(|f| f.credentials.iter().find(|c| self.credential(**c).is_some()).map(|c| (*c, f.name.clone())))
    }

    /// Every credential this host can sign in with: its own first, then each parent folder's,
    /// then the global ones.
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
        for c in self.credentials.iter().filter(|c| c.global) {
            add(c.id, Origin::Global);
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

    pub fn is_target(&self, h: &Host, t: &Target) -> bool {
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
        let (parent, color) = self.folder(id).map_or((None, None), |f| (f.parent, f.color));
        for f in self.folders.iter_mut().filter(|f| f.parent == Some(id)) {
            f.parent = parent;
            f.color = f.color.or(color);
        }
        for h in self.hosts.iter_mut().filter(|h| h.folder == Some(id)) {
            h.folder = parent;
        }
        self.folders.retain(|f| f.id != id);
    }

    /// Remove a folder with every host and folder inside it.
    pub fn remove_folder_with_contents(&mut self, id: Id) {
        let inside: Vec<Id> = self.folders.iter().filter(|f| self.is_within(Some(f.id), id)).map(|f| f.id).collect();
        self.hosts.retain(|h| h.folder.is_none_or(|f| !inside.contains(&f)));
        self.folders.retain(|f| !inside.contains(&f.id));
    }

    // ---------- changes made by the user, checked ----------

    /// Save a host the user filled in. Id 0 adds a new one.
    pub fn put_host(&mut self, mut host: Host, profiles: &[String]) -> Result<Id, String> {
        // "me@web-01" in the address field is what people paste.
        if let Some((user, address)) = host.address.trim().rsplit_once('@') {
            (host.user, host.address) = (user.to_string(), address.to_string());
        }
        host.user = clean_user(&host.user)?;
        host.address = clean_address(&host.address)?;
        host.name = clean_name(if host.name.trim().is_empty() { &host.address } else { &host.name })?;
        host.extra_args = clean_options(&host.extra_args)?;
        if host.port == 0 {
            return Err("The port must be between 1 and 65535.".into());
        }
        if host.share_minutes.is_some_and(|m| m == 0 || m > MAX_SHARE) {
            return Err("A join code can last from 1 minute to 30 days.".into());
        }
        if host.terminal_theme.as_ref().is_some_and(|t| t.len() > MAX_NAME || t.contains(char::is_control)) {
            return Err("This terminal theme does not exist.".into());
        }
        host.color = host.color.filter(|c| *c < 8);
        self.check_links(host.folder, &host.profile, &mut host.credentials, profiles)?;
        // A login picked from a folder is no longer on offer after the host moves away.
        host.default_credential = host.default_credential.filter(|d| self.offers(&host).iter().any(|o| o.id == *d));
        if host.id == 0 {
            let id = self.new_id();
            host.id = id;
            host.last_used = None;
            self.hosts.push(host);
            return Ok(id);
        }
        let old = self.host_mut(host.id).ok_or("This host is no longer saved.")?;
        host.last_used = old.last_used.take();
        *old = host;
        Ok(old.id)
    }

    /// Save a folder the user filled in. Id 0 adds a new one.
    pub fn put_folder(&mut self, mut folder: Folder, profiles: &[String]) -> Result<Id, String> {
        folder.name = clean_name(&folder.name)?;
        self.check_links(folder.parent, &folder.profile, &mut folder.credentials, profiles)?;
        if folder.id != 0 && self.is_within(folder.parent, folder.id) {
            return Err("A folder cannot be inside itself.".into());
        }
        folder.color = folder.color.filter(|c| *c < 8);
        if folder.id == 0 {
            let id = self.add_folder(&folder.name, folder.parent);
            folder.color = folder.color.or(self.folder(id).and_then(|f| f.color));
            folder.id = id;
        }
        let id = folder.id;
        *self.folder_mut(id).ok_or("This folder is no longer saved.")? = folder;
        Ok(id)
    }

    /// Save a credential the user filled in. Id 0 adds a new one.
    pub fn put_credential(&mut self, mut credential: Credential) -> Result<Id, String> {
        credential.name = clean_name(&credential.name)?;
        credential.user = clean_user(&credential.user)?;
        match &mut credential.auth {
            Auth::Key { path, .. } => {
                *path = path.trim().trim_matches('"').to_string();
                if path.is_empty() {
                    return Err("Say where the key file is.".into());
                }
                if path.contains(char::is_control) || path.starts_with('-') {
                    return Err("This is not a path to a key file.".into());
                }
            }
            Auth::Password { .. } if credential.user.is_empty() => return Err("A password needs a user name.".into()),
            _ => {}
        }
        if credential.id == 0 {
            let id = self.new_credential_id();
            credential.id = id;
            self.credentials.push(credential);
            return Ok(id);
        }
        let old = self.credentials.iter_mut().find(|c| c.id == credential.id).ok_or("This credential is no longer saved.")?;
        *old = credential;
        Ok(old.id)
    }

    /// The folder, profile and credentials that a host or folder points at must exist.
    fn check_links(&self, folder: Option<Id>, profile: &Option<String>, credentials: &mut Vec<Id>, profiles: &[String]) -> Result<(), String> {
        if folder.is_some_and(|f| self.folder(f).is_none()) {
            return Err("This folder is no longer saved.".into());
        }
        if let Some(p) = profile.as_ref().filter(|p| !profiles.contains(p)) {
            return Err(format!("There is no permission profile \"{p}\"."));
        }
        if credentials.iter().any(|c| self.credential(*c).is_none()) {
            return Err("This credential is no longer saved.".into());
        }
        let mut seen = vec![];
        credentials.retain(|c| !seen.contains(c) && {
            seen.push(*c);
            true
        });
        Ok(())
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

    /// The credential for this user and key file, added when missing.
    pub fn ensure_key(&mut self, user: &str, path: &str) -> Id {
        let found = self
            .credentials
            .iter()
            .find(|c| c.user == user && matches!(&c.auth, Auth::Key { path: p, .. } if p == path))
            .map(|c| c.id);
        if let Some(id) = found {
            return id;
        }
        let id = self.new_credential_id();
        let file = path.rsplit(['/', '\\']).next().unwrap_or(path);
        self.credentials.push(Credential {
            id,
            name: if user.is_empty() { file.to_string() } else { format!("{user}, {file}") },
            user: user.to_string(),
            auth: Auth::Key { path: path.to_string(), passphrase: SecretPlace::Ask },
            global: false,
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
pub fn quote(v: &str) -> String {
    if !v.is_empty() && !v.contains(|c: char| c.is_whitespace() || c == '"' || c == '\'') {
        return v.to_string();
    }
    v.split('"').map(|part| format!("\"{part}\"")).collect::<Vec<_>>().join("'\"'")
}

fn clean_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Give it a name.".into());
    }
    if name.chars().count() > MAX_NAME {
        return Err(format!("The name is too long. Use {MAX_NAME} letters at most."));
    }
    if name.contains(char::is_control) {
        return Err("The name has characters that cannot be shown.".into());
    }
    Ok(name.to_string())
}

/// ssh reads anything that starts with "-" as an option, even in the place of an address.
pub fn clean_address(address: &str) -> Result<String, String> {
    let a = address.trim();
    if a.is_empty() {
        return Err("Type the address of the server.".into());
    }
    if a.starts_with('-') || a.len() > 255 || a.contains(|c: char| c.is_whitespace() || c.is_control() || "\"'@/\\".contains(c)) {
        return Err("This is not a server address. Use a name such as web-01.example.com, or an IP address.".into());
    }
    Ok(a.to_string())
}

pub fn clean_user(user: &str) -> Result<String, String> {
    let u = user.trim();
    if u.starts_with('-') || u.len() > 255 || u.contains(|c: char| c.is_control() || c == '"' || c == '\'') {
        return Err("This is not a user name.".into());
    }
    Ok(u.to_string())
}

/// Options that take a value, and those that do not, as `ssh` reads them.
pub(crate) const VALUE_OPTS: &str = "BbcDEeFIiJLlmOopQRSWw";
pub(crate) const PLAIN_OPTS: &str = "46AaCfGgKkMNnqsTtVvXxYy";

/// Other ssh options, as typed. Only options are allowed: a stray word or an open quote
/// would take the place of the address.
pub fn clean_options(options: &str) -> Result<String, String> {
    let options = options.trim();
    if options.contains(char::is_control) || options.len() > 2000 {
        return Err("These SSH options cannot be used.".into());
    }
    // With an open quote the extra word would end up inside it.
    if crate::hub::split_args(&format!("{options} end")).last().is_none_or(|w| w != "end") {
        return Err("A quote is not closed in the SSH options.".into());
    }
    let mut words = crate::hub::split_args(options).into_iter();
    while let Some(word) = words.next() {
        let letters = word.strip_prefix('-').filter(|l| !l.is_empty()).ok_or_else(|| format!("\"{word}\" is not an SSH option. Options start with -."))?;
        for (at, c) in letters.char_indices() {
            match c {
                'p' => return Err("Set the port in its own field.".into()),
                'i' => return Err("Add the key file as a credential.".into()),
                'l' => return Err("Set the user in its own field.".into()),
                _ if PLAIN_OPTS.contains(c) => {}
                _ if VALUE_OPTS.contains(c) => {
                    if letters[at + 1..].is_empty() && words.next().is_none_or(|v| v.is_empty() || v.starts_with('-')) {
                        return Err(format!("The SSH option -{c} needs a value."));
                    }
                    break;
                }
                _ => return Err(format!("ssh has no option -{c}.")),
            }
        }
    }
    Ok(options.to_string())
}

/// What a line of ssh arguments points at.
#[derive(Serialize, ts_rs::TS, Clone, Debug, PartialEq, Eq)]
#[ts(export)]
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
        let mut t = Target { user: String::new(), address: String::new(), port: 22, key: String::new(), extra: String::new() };
        let mut extra: Vec<String> = vec![];
        let mut toks = crate::hub::split_args(args).into_iter().peekable();
        if toks.peek().is_some_and(|x| x.eq_ignore_ascii_case("ssh")) {
            toks.next();
        }
        while let Some(tok) = toks.next() {
            let Some(letters) = tok.strip_prefix('-').filter(|l| !l.is_empty()) else {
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
            // Letters written together, such as "-tp 2222": the first that takes a value
            // ends them.
            let Some((at, opt)) = letters.char_indices().find(|(_, c)| VALUE_OPTS.contains(*c) || !PLAIN_OPTS.contains(*c)) else {
                extra.push(tok);
                continue;
            };
            if !VALUE_OPTS.contains(opt) {
                extra.push(tok);
                continue;
            }
            if at > 0 {
                extra.push(format!("-{}", &letters[..at]));
            }
            let rest = &letters[at + opt.len_utf8()..];
            let value = if rest.is_empty() { toks.next().unwrap_or_default() } else { rest.to_string() };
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
        lib.credentials.push(Credential { id, name: name.into(), user: user.into(), auth, global: false });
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
    fn a_global_credential_comes_last_and_is_offered_to_every_host() {
        let (mut lib, db, _) = sample();
        let everywhere = cred(&mut lib, "Company key", "ops", Auth::Agent);
        lib.credentials.last_mut().unwrap().global = true;
        let offers = lib.offers(lib.host(db).unwrap());
        assert_eq!((offers.len(), offers[2].id, offers[2].default), (3, everywhere, false));
        assert_eq!(offers[2].origin, Origin::Global);
        // A host with nothing else signs in with it.
        let alone = lib.new_id();
        lib.hosts.push(Host { id: alone, address: "10.0.0.9".into(), ..Default::default() });
        assert_eq!(lib.default_credential(lib.host(alone).unwrap()).map(|c| c.id), Some(everywhere));
    }

    #[test]
    fn letters_written_together_keep_their_values() {
        let t = Target::parse("ssh -tp 2222 user@host");
        assert_eq!((t.user.as_str(), t.address.as_str(), t.port, t.extra.as_str()), ("user", "host", 2222, "-t"));
        let t = Target::parse("-Ai /k -vL80:a:80 -AC host");
        assert_eq!((t.address.as_str(), t.key.as_str(), t.extra.as_str()), ("host", "/k", "-A -v -L 80:a:80 -AC"));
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

    fn host(address: &str) -> Host {
        Host { name: "web".into(), address: address.into(), ..Default::default() }
    }

    #[test]
    fn hosts_are_checked_before_they_are_saved() {
        let (mut lib, id, admin) = sample();
        let profiles = ["Private".to_string(), "Production".to_string()];
        for bad in ["", "  ", "-oProxyCommand=calc", "a b", "a\tb", "a\nb", "web/01", "me@-oProxyCommand=calc", "-l@web", "web\"01"] {
            assert!(lib.put_host(host(bad), &profiles).is_err(), "{bad:?}");
        }
        assert!(lib.put_host(Host { port: 0, ..host("web") }, &profiles).is_err());
        assert!(lib.put_host(Host { name: "x".repeat(61), ..host("web") }, &profiles).is_err());
        assert!(lib.put_host(Host { folder: Some(999), ..host("web") }, &profiles).is_err());
        assert!(lib.put_host(Host { credentials: vec![999], ..host("web") }, &profiles).is_err());
        assert!(lib.put_host(Host { profile: Some("Nope".into()), ..host("web") }, &profiles).is_err());
        assert!(lib.put_host(Host { id: 999, ..host("web") }, &profiles).is_err());
        assert!(lib.put_host(Host { share_minutes: Some(0), ..host("web") }, &profiles).is_err());

        let new = lib.put_host(Host { name: " ".into(), last_used: Some("x".into()), ..host("deploy@fe80::1%eth0") }, &profiles).unwrap();
        let h = lib.host(new).unwrap();
        assert_eq!((h.name.as_str(), h.user.as_str(), h.address.as_str(), &h.last_used), ("fe80::1%eth0", "deploy", "fe80::1%eth0", &None));

        // The credential picked from Production goes when the host leaves that folder.
        let h = Host { default_credential: Some(admin), ..lib.host(id).unwrap().clone() };
        lib.put_host(h.clone(), &profiles).unwrap();
        assert_eq!(lib.host(id).unwrap().default_credential, Some(admin));
        lib.put_host(Host { folder: None, ..h }, &profiles).unwrap();
        assert_eq!(lib.host(id).unwrap().default_credential, None);
    }

    #[test]
    fn ssh_options_cannot_replace_the_address() {
        for ok in ["", "-J jump", "-A -C", "-tt -o \"ServerAliveInterval 30\"", "-oCompression=yes", "-AJ jump", "-L 8080:localhost:80"] {
            assert!(clean_options(ok).is_ok(), "{ok}");
        }
        for bad in ["other-host", "-J", "-J -A", "-o \"open", "-p 22", "-i key", "-Ap 22", "-l root", "--", "-", "-J jump evil", "-z", "-A\n-C", "-o ''"] {
            assert!(clean_options(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn folders_are_checked_and_cannot_hold_themselves() {
        let (mut lib, id, _) = sample();
        let (prod, data) = (lib.folders[0].clone(), lib.folders[1].clone());
        assert!(lib.put_folder(Folder { parent: Some(data.id), ..prod.clone() }, &["Production".into()]).is_err());
        assert!(lib.put_folder(Folder { parent: Some(prod.id), ..prod.clone() }, &["Production".into()]).is_err());
        assert!(lib.put_folder(Folder { name: " ".into(), ..data.clone() }, &[]).is_err());
        let new = lib.put_folder(Folder { id: 0, name: "Replicas".into(), parent: Some(data.id), ..data.clone() }, &[]).unwrap();
        assert_eq!(lib.path(Some(new)), "Production / Data / Replicas");
        lib.remove_folder_with_contents(data.id);
        assert!(lib.folder(new).is_none() && lib.host(id).is_none());
        assert_eq!(lib.folders.len(), 1);
    }

    #[test]
    fn removing_a_top_folder_keeps_its_colour_for_the_folders_inside() {
        let (mut lib, ..) = sample();
        lib.remove_folder(lib.folders[0].id);
        assert_eq!((lib.folders[0].name.as_str(), lib.folders[0].color), ("Data", Some(0)));
    }

    #[test]
    fn a_new_credential_never_gets_an_old_id() {
        let key = || Credential { id: 0, name: "k".into(), user: "me".into(), auth: Auth::Agent, global: false };
        let (a, b) = (Library::default().put_credential(key()).unwrap(), Library::default().put_credential(key()).unwrap());
        assert!(a != b && RANDOM_IDS.contains(&a));
        let mut lib = Library::default();
        lib.put_credential(key()).unwrap();
        assert_eq!(lib.new_id(), 1, "hosts and folders still count up");
    }

    #[test]
    fn credentials_are_checked() {
        let mut lib = Library::default();
        let key = |path: &str| Credential { id: 0, name: "k".into(), user: "me".into(), auth: Auth::Key { path: path.into(), passphrase: SecretPlace::Ask }, global: false };
        assert!(lib.put_credential(key(" ")).is_err() && lib.put_credential(key("-oX")).is_err());
        let id = lib.put_credential(key("\"C:\\my keys\\O'Brien\"")).unwrap();
        let args = lib.ssh_args(&host("web"), Some(id));
        assert_eq!(crate::hub::split_args(&args)[..2], ["-i", "C:\\my keys\\O'Brien"]);
        assert!(lib.put_credential(Credential { user: "-oX".into(), ..key("k") }).is_err());
        assert!(lib.put_credential(Credential { id: 99, ..key("k") }).is_err());
    }

    #[test]
    fn quoted_values_read_back_whole() {
        for v in ["plain", "two words", "it's", "a\"b c", "", "\"'"] {
            assert_eq!(crate::hub::split_args(&quote(v)), [v]);
        }
    }

    #[test]
    fn library_survives_a_settings_roundtrip() {
        let (lib, _, _) = sample();
        let back: Library = serde_json::from_str(&serde_json::to_string(&lib).unwrap()).unwrap();
        assert_eq!(back, lib);
    }
}
