//! Keeping the vault in line with a password manager.
//!
//! What syncs: the password of every login that is kept in the vault, as one item each in
//! a folder named "TermShare" in the password manager, or in a folder below it that matches
//! where the login sits here: "TermShare/Global", "TermShare/Production/Data" and so on.
//! Nothing outside these folders is read or changed.
//! Direction: both ways. When the two differ, the password that was changed last wins.
//! Nothing is ever deleted on the other side: a password forgotten here stays in the
//! password manager, and one that is missing there is added again.

use super::vault::{Entry, Vault};
use super::{Secret, now};
use crate::library::Id;
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::Mutex;

/// Folder in the password manager that holds our items, itself or in folders below it.
pub const FOLDER: &str = "TermShare";

/// The folder for an item, from the names of the folders it sits in here.
pub fn folder_name<'a>(parts: impl IntoIterator<Item = &'a str>) -> String {
    // A "/" in a name would read as one more level.
    parts.into_iter().fold(FOLDER.to_string(), |path, part| format!("{path}/{}", part.replace('/', "-")))
}

/// Is this one of our folders?
pub fn ours(folder: &str) -> bool {
    folder.strip_prefix(FOLDER).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// A password manager. Errors are words for the user and never hold a secret.
pub trait Manager {
    /// Returns the key for the other calls.
    fn unlock(&self, password: &Secret) -> Result<Secret, String>;
    /// Every login in our folders.
    fn items(&self, key: &Secret) -> Result<Vec<Item>, String>;
    /// Add a login to its folder. Returns the id of the new item.
    fn add(&self, key: &Secret, login: &Login, password: &Secret) -> Result<String, String>;
    /// Replace the password of an item and leave the rest of it alone.
    fn set_password(&self, key: &Secret, item: &str, password: &Secret) -> Result<(), String>;
    /// Put an item in another of our folders and leave the rest of it alone.
    fn move_item(&self, key: &Secret, item: &str, folder: &str) -> Result<(), String>;
}

/// A login of the library whose password belongs in the vault.
#[derive(Clone, Debug)]
pub struct Login {
    pub id: Id,
    pub name: String,
    pub user: String,
    /// Where its item belongs, see `folder_name`.
    pub folder: String,
}

#[derive(Clone, Debug)]
pub struct Item {
    /// The folder it is in now.
    pub folder: String,
    pub id: String,
    pub name: String,
    pub user: String,
    /// Empty when the item has none.
    pub password: Secret,
    /// When the password was last changed, in milliseconds since 1970.
    pub changed: i64,
}

/// What a sync did, as names of logins.
#[derive(Serialize, ts_rs::TS, Clone, Debug, Default, PartialEq)]
#[ts(export)]
pub struct SyncReport {
    /// Saved in the password manager.
    pub sent: Vec<String>,
    /// Updated in the vault.
    pub received: Vec<String>,
    /// Forgotten here but still in the password manager.
    pub left: Vec<String>,
    /// Put in another folder in the password manager, to match where they are here.
    pub moved: Vec<String>,
}

enum Step<'a> {
    Same,
    /// Same password on both sides, but not known yet to belong together.
    Link(&'a str),
    Add(&'a Secret),
    Send(&'a str, &'a Secret),
    Receive(&'a Item),
    Left,
}

fn step<'a>(login: &Login, logins: &[Login], here: &'a BTreeMap<Id, Entry>, there: &'a [Item]) -> Step<'a> {
    let entry = here.get(&login.id);
    let item = entry.and_then(|e| e.item.as_ref()).and_then(|id| there.iter().find(|i| i.id == *id));
    // An item that is not linked yet fits only when nothing else has the same name and user.
    // With any doubt it is left alone: a password must never end up with another login.
    let twin = || {
        let same = |name: &str, user: &str| name == login.name && user == login.user;
        // When several logins look alike, the folder has to tell them apart.
        let alike = logins.iter().filter(|l| same(&l.name, &l.user)).count() > 1;
        let placed = |folder: &str| !alike || folder == login.folder;
        let mut fits = there.iter().filter(|i| same(&i.name, &i.user) && placed(&i.folder) && !i.password.is_empty() && !here.values().any(|e| e.item.as_ref() == Some(&i.id)));
        let only = logins.iter().filter(|l| same(&l.name, &l.user) && placed(&l.folder)).count() == 1;
        fits.next().filter(|_| only && fits.next().is_none())
    };
    match (entry, item) {
        (None, _) => twin().map_or(Step::Same, Step::Receive),
        (Some(Entry { secret: Some(s), .. }), None) => twin().filter(|i| i.password == *s).map_or(Step::Add(s), |i| Step::Link(&i.id)),
        (Some(Entry { secret: Some(s), changed, .. }), Some(i)) => {
            if i.password == *s {
                Step::Same
            } else if i.password.is_empty() || *changed >= i.changed {
                Step::Send(&i.id, s)
            } else {
                Step::Receive(i)
            }
        }
        (Some(Entry { secret: None, changed, .. }), Some(i)) if !i.password.is_empty() => {
            if i.changed > *changed { Step::Receive(i) } else { Step::Left }
        }
        (Some(Entry { secret: None, .. }), _) => Step::Same,
    }
}

pub fn run(vault: &Mutex<Vault>, logins: &[Login], manager: &dyn Manager, key: &Secret) -> Result<SyncReport, String> {
    let vault = || vault.lock().unwrap_or_else(|e| e.into_inner());
    // The password manager can take long, so the vault is free in the meantime.
    let here = vault().read().map_err(|e| e.to_string())?.entries;
    let there = manager.items(key)?;
    let mut report = SyncReport::default();
    let mut links: Vec<(Id, String)> = vec![];
    let mut received: Vec<(&Login, &Item)> = vec![];
    let mut failed = None;
    for login in logins {
        let mut done = Ok(());
        let next = step(login, logins, &here, &there);
        // The item this login belongs to, if the password manager has it.
        let linked = match &next {
            Step::Link(id) => Some(*id),
            _ => here.get(&login.id).and_then(|e| e.item.as_deref()),
        };
        let misplaced = linked.and_then(|id| there.iter().find(|i| i.id == id)).filter(|i| i.folder != login.folder);
        match next {
            Step::Same => {}
            Step::Link(item) => links.push((login.id, item.into())),
            Step::Add(s) => match manager.add(key, login, s) {
                Ok(item) => {
                    links.push((login.id, item));
                    report.sent.push(login.name.clone());
                }
                Err(e) => done = Err(e),
            },
            Step::Send(item, s) => done = manager.set_password(key, item, s).map(|()| report.sent.push(login.name.clone())),
            Step::Receive(item) => received.push((login, item)),
            Step::Left => report.left.push(login.name.clone()),
        }
        if let Some(item) = misplaced.filter(|_| done.is_ok()) {
            done = manager.move_item(key, &item.id, &login.folder).map(|()| report.moved.push(login.name.clone()));
        }
        if let Err(e) = done {
            failed = Some(e);
            break;
        }
    }
    // Also after a failure: an item that was made must be known, or the next sync makes it twice.
    if !links.is_empty() || !received.is_empty() {
        vault()
            .change(|c| {
                for (id, item) in links {
                    if let Some(e) = c.entries.get_mut(&id) {
                        e.item = Some(item);
                    }
                }
                for (login, item) in received {
                    // Changed here while the sync was running: that one is newer.
                    if c.entries.get(&login.id).map(|e| e.changed) == here.get(&login.id).map(|e| e.changed) {
                        c.entries.insert(login.id, Entry { secret: Some(item.password.clone()), changed: item.changed.min(now()), item: Some(item.id.clone()) });
                        report.received.push(login.name.clone());
                    }
                }
            })
            .map_err(|e| e.to_string())?;
    }
    failed.map_or(Ok(report), Err)
}

#[cfg(test)]
mod tests {
    use super::super::tests::{random_secret, temp_dir};
    use super::super::vault::Cost;
    use super::*;

    /// A password manager in memory.
    #[derive(Default)]
    struct Fake {
        items: Mutex<Vec<Item>>,
        full: bool,
    }

    impl Manager for Fake {
        fn unlock(&self, _: &Secret) -> Result<Secret, String> {
            Ok(random_secret())
        }
        fn items(&self, _: &Secret) -> Result<Vec<Item>, String> {
            Ok(self.items.lock().unwrap().clone())
        }
        fn add(&self, _: &Secret, login: &Login, password: &Secret) -> Result<String, String> {
            let mut items = self.items.lock().unwrap();
            if self.full && !items.is_empty() {
                return Err("full".into());
            }
            let id = format!("item-{}", items.len());
            items.push(Item { folder: login.folder.clone(), id: id.clone(), name: login.name.clone(), user: login.user.clone(), password: password.clone(), changed: now() });
            Ok(id)
        }
        fn move_item(&self, _: &Secret, item: &str, folder: &str) -> Result<(), String> {
            let mut items = self.items.lock().unwrap();
            items.iter_mut().find(|i| i.id == item).ok_or("gone")?.folder = folder.into();
            Ok(())
        }
        fn set_password(&self, _: &Secret, item: &str, password: &Secret) -> Result<(), String> {
            let mut items = self.items.lock().unwrap();
            let i = items.iter_mut().find(|i| i.id == item).ok_or("gone")?;
            (i.password, i.changed) = (password.clone(), now());
            Ok(())
        }
    }

    #[test]
    fn items_follow_their_login_into_its_folder() {
        assert_eq!(folder_name(["Production", "a/b"]), "TermShare/Production/a-b");
        assert!(ours("TermShare") && ours("TermShare/Global") && !ours("TermShare2") && !ours("Work/TermShare"));

        let (one, two) = (random_secret(), random_secret());
        let v = vault("folders", &[(1, &one, now()), (2, &two, now())]);
        let manager = Fake::default();
        let at = |id, folder: &[&str]| Login { folder: folder_name(folder.iter().copied()), ..login(id, "web") };
        // Two logins with the same name and user, in different folders.
        let mut logins = [at(1, &["Global"]), at(2, &["Production"])];
        let report = run(&v, &logins, &manager, &random_secret()).unwrap();
        assert_eq!((report.sent.len(), report.moved.len()), (2, 0));

        logins[1] = at(2, &["Production", "Data"]);
        let report = run(&v, &logins, &manager, &random_secret()).unwrap();
        assert_eq!((report.sent.len(), report.moved.clone()), (0, vec!["web".to_string()]));
        let folders: Vec<String> = manager.items.lock().unwrap().iter().map(|i| i.folder.clone()).collect();
        assert_eq!(folders, ["TermShare/Global", "TermShare/Production/Data"]);
        assert_eq!(run(&v, &logins, &manager, &random_secret()).unwrap(), SyncReport::default());
    }

    fn login(id: Id, name: &str) -> Login {
        Login { id, name: name.into(), user: "deploy".into(), folder: FOLDER.into() }
    }

    fn vault(name: &str, entries: &[(Id, &Secret, i64)]) -> Mutex<Vault> {
        let mut v = Vault::at(temp_dir(name).join("vault.bin"));
        v.create(&random_secret(), Cost::LEAST).unwrap();
        v.change(|c| c.entries.extend(entries.iter().map(|(id, s, changed)| (*id, Entry { secret: Some((*s).clone()), changed: *changed, item: None })))).unwrap();
        Mutex::new(v)
    }

    fn sync(v: &Mutex<Vault>, logins: &[Login], m: &Fake) -> SyncReport {
        run(v, logins, m, &Secret::default()).unwrap()
    }

    fn secret(v: &Mutex<Vault>, id: Id) -> Option<Secret> {
        v.lock().unwrap().read().unwrap().entries.get(&id).and_then(|e| e.secret.clone())
    }

    #[test]
    fn the_newest_password_wins_in_both_directions() {
        let (a, b, newer) = (random_secret(), random_secret(), random_secret());
        let v = vault("sync", &[(1, &a, 10), (2, &b, 10), (9, &b, 10)]);
        let (m, logins) = (Fake::default(), [login(1, "web"), login(2, "db")]);
        assert_eq!(sync(&v, &logins, &m).sent, ["web", "db"]);
        assert_eq!(m.items.lock().unwrap().len(), 2, "only logins of the library are sent");
        assert_eq!(sync(&v, &logins, &m), SyncReport::default(), "nothing left to do");

        m.set_password(&a, "item-0", &newer).unwrap();
        m.items.lock().unwrap()[1].changed = 20;
        v.lock().unwrap().change(|c| { let e = c.entries.get_mut(&2).unwrap(); (e.secret, e.changed) = (Some(newer.clone()), 30) }).unwrap();
        let r = sync(&v, &logins, &m);
        assert_eq!((r.sent, r.received), (vec!["db".to_string()], vec!["web".to_string()]));
        assert!(secret(&v, 1) == Some(newer.clone()) && m.items.lock().unwrap()[1].password == newer);
    }

    #[test]
    fn nothing_is_deleted_on_either_side() {
        let s = random_secret();
        let v = vault("sync-del", &[(1, &s, 10), (2, &s, 10)]);
        let (m, logins) = (Fake::default(), [login(1, "web"), login(2, "db")]);
        sync(&v, &logins, &m);
        // Forgotten here: it stays there and does not come back.
        v.lock().unwrap().change(|c| { let e = c.entries.get_mut(&1).unwrap(); (e.secret, e.changed) = (None, now() + 1) }).unwrap();
        // Gone there, or emptied there: it stays here.
        m.items.lock().unwrap().remove(1);
        let r = sync(&v, &logins, &m);
        assert_eq!((r.left, r.sent), (vec!["web".to_string()], vec!["db".to_string()]));
        assert_eq!(secret(&v, 1), None);
        m.items.lock().unwrap()[1].password = Secret::default();
        m.items.lock().unwrap()[1].changed = i64::MAX;
        assert_eq!(sync(&v, &logins, &m).sent, ["db"]);
        assert!(secret(&v, 2) == Some(s));
    }

    #[test]
    fn an_unknown_item_is_used_only_when_it_surely_fits() {
        let (mine, theirs) = (random_secret(), random_secret());
        let item = |id: &str, name: &str| Item { folder: FOLDER.into(), id: id.into(), name: name.into(), user: "deploy".into(), password: theirs.clone(), changed: now() };
        let v = vault("sync-fit", &[(3, &mine, 10)]);
        let logins = [login(1, "web"), login(2, "twice"), login(3, "db"), login(4, "two items"), login(5, "twice")];
        let m = Fake { items: Mutex::new(vec![item("a", "web"), item("b", "twice"), item("c", "db"), item("d", "two items"), item("e", "two items")]), full: false };
        let r = sync(&v, &logins, &m);
        assert_eq!((r.received, r.sent), (vec!["web".to_string()], vec!["db".to_string()]));
        assert!(secret(&v, 1) == Some(theirs.clone()) && secret(&v, 3) == Some(mine));
        assert!(secret(&v, 2).is_none() && secret(&v, 4).is_none() && secret(&v, 5).is_none());
        assert!(m.items.lock().unwrap()[2].password == theirs, "an item of someone else is not replaced");
    }

    #[test]
    fn a_sync_that_breaks_off_does_not_add_an_item_twice() {
        let s = random_secret();
        let v = vault("sync-stop", &[(1, &s, 10), (2, &s, 10)]);
        let (mut m, logins) = (Fake { full: true, ..Default::default() }, [login(1, "web"), login(2, "db")]);
        assert_eq!(run(&v, &logins, &m, &s), Err("full".into()));
        m.full = false;
        assert_eq!(sync(&v, &logins, &m).sent, ["db"]);
        assert_eq!(m.items.lock().unwrap().len(), 2);

        v.lock().unwrap().lock();
        assert!(run(&v, &logins, &m, &s).is_err());
    }
}
