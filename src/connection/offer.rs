//! Keeping a password that has worked. Until the user answers, it is held here and
//! nowhere else: never in the page, settings, logs or anything an agent can read.

use super::{Conn, Phase, lock};
use crate::hub::{Hub, Session};
use crate::library::{Auth, Credential, Host, Id, Library, SecretPlace, Target};
use crate::secrets::Secret;
use serde::Serialize;
use std::sync::Arc;
use std::time::{Duration, Instant};
use ts_rs::TS;

const HELD_FOR: Duration = Duration::from_secs(120);

/// The question whether to keep the password, as the window shows it.
#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[ts(export)]
pub struct Offer {
    pub user: String,
    pub host: String,
    /// The server is not among the saved hosts and would be added.
    pub adds_host: bool,
    /// It would go into the vault, which has to be unlocked.
    pub vault: bool,
    /// It is saved already, as ticked on the question.
    pub saved: bool,
}

/// What the user typed for the server itself.
pub(super) struct Held {
    pub secret: Secret,
    pub passphrase: bool,
    /// "Save this password" was ticked.
    pub save: bool,
    pub at: Instant,
}

impl Conn {
    pub(super) fn forget_typed(&mut self) {
        (self.held, self.view.offer) = (None, None);
    }

    pub(super) fn expire_typed(&mut self) {
        if self.held.as_ref().is_some_and(|h| h.at.elapsed() >= HELD_FOR) {
            self.forget_typed();
        }
    }
}

fn fits(auth: &Auth, passphrase: bool) -> bool {
    matches!((auth, passphrase), (Auth::Password { .. }, false) | (Auth::Key { .. }, true))
}

/// The saved host and login a password of `user` would belong to.
fn belongs(lib: &Library, s: &Session, user: &str, passphrase: bool) -> (Option<Id>, Option<Id>) {
    let mut target = Target::parse(s.ssh_args.as_deref().unwrap_or_default());
    target.user = user.to_string();
    let host = s.host().and_then(|id| lib.host(id)).or_else(|| lib.hosts.iter().find(|h| lib.is_target(h, &target)));
    let same = |c: &&Credential| fits(&c.auth, passphrase) && (c.user == user || c.user.is_empty());
    let login = s.credential().and_then(|id| lib.credential(id)).filter(same).or_else(|| {
        let offers = host.map(|h| lib.offers(h)).unwrap_or_default();
        offers.iter().filter_map(|o| lib.credential(o.id)).find(same)
    });
    (host.map(|h| h.id), login.map(|c| c.id))
}

impl Hub {
    /// Signed in: ask about keeping what was typed, or keep it when that was ticked.
    pub(super) fn offer_typed(&self, s: &Session) {
        let Some(conn) = &s.conn else { return };
        let (user, host, passphrase, save) = {
            let mut c = lock(conn);
            if c.view.phase != Phase::Ready || c.view.offer.is_some() {
                return;
            }
            let Some((passphrase, save)) = c.held.as_ref().map(|h| (h.passphrase, h.save)) else { return };
            // Signed in some other way: what was typed has not been shown to be right.
            let used = c.progress.method.as_deref().is_some_and(|m| if passphrase { m == "publickey" } else { m == "password" || m == "keyboard-interactive" });
            if !used || c.no_offer || c.view.user.is_empty() {
                return c.forget_typed();
            }
            (c.view.user.clone(), c.view.host.clone(), passphrase, save)
        };
        let offer = {
            let st = self.settings.lock().unwrap_or_else(|e| e.into_inner());
            let (host_id, login) = belongs(&st.library, s, &user, passphrase);
            // A passphrase can only be kept with the key it opens.
            if passphrase && login.is_none() {
                None
            } else {
                let place = login.and_then(|id| st.library.credential(id)).map(|c| c.auth.secret_place()).filter(|p| *p != SecretPlace::Ask).unwrap_or(st.vault.keep_new);
                Some(Offer { user: user.clone(), host, adds_host: host_id.is_none(), vault: place == SecretPlace::Vault, saved: false })
            }
        };
        match offer {
            Some(o) => lock(conn).view.offer = Some(o),
            None => return lock(conn).forget_typed(),
        }
        // A failure leaves the offer on screen, where saving says what is wrong.
        if save && self.save_offered(s).is_ok()
            && let Some(o) = lock(conn).view.offer.as_mut()
        {
            o.saved = true;
        }
    }

    /// Keep the held password: with the saved host and login it belongs to, made when missing.
    pub fn save_offered(&self, s: &Session) -> Result<(), String> {
        let gone = || "The password is no longer held. It will be offered again at the next sign-in.".to_string();
        let conn = s.conn.as_ref().ok_or_else(gone)?;
        let (secret, passphrase, user) = {
            let c = lock(conn);
            let h = c.held.as_ref().filter(|_| c.view.offer.is_some()).ok_or_else(gone)?;
            (h.secret.clone(), h.passphrase, c.view.user.clone())
        };
        let target = Target::parse(s.ssh_args.as_deref().unwrap_or_default());

        // What was changed, so that a failed save leaves nothing behind.
        let mut made: Result<(Id, Id, bool, Option<Host>), String> = Err(gone());
        self.update_settings(|st| {
            let mut lib = st.library.clone();
            made = (|| {
                let (host, login) = belongs(&lib, s, &user, passphrase);
                let (login, new_login) = match login {
                    Some(id) => (id, false),
                    None if passphrase => return Err("There is no saved key to keep this passphrase with.".into()),
                    None => {
                        let name = format!("{user}, {}", target.address).chars().take(60).collect();
                        (lib.put_credential(Credential { id: 0, name, user: user.clone(), auth: Auth::Password { secret: SecretPlace::Ask }, global: false })?, true)
                    }
                };
                let before = host.and_then(|id| lib.host(id)).cloned();
                let host = match host {
                    Some(id) => {
                        if !lib.host(id).is_some_and(|h| lib.offers(h).iter().any(|o| o.id == login)) {
                            let h = lib.host_mut(id).ok_or_else(gone)?;
                            h.credentials.push(login);
                        }
                        id
                    }
                    None => {
                        let host = Host {
                            address: target.address.clone(),
                            port: target.port,
                            user: user.clone(),
                            extra_args: target.extra.clone(),
                            credentials: vec![login],
                            default_credential: Some(login),
                            ..Default::default()
                        };
                        lib.put_host(host, &crate::profiles::names(&st.profiles))?
                    }
                };
                Ok((host, login, new_login, before))
            })();
            if made.is_ok() {
                st.library = lib;
            }
        });
        let (host, login, new_login, before) = made?;

        if let Err(e) = crate::commands::vault::save(self, login, &secret) {
            self.update_settings(|st| {
                if new_login {
                    st.library.remove_credential(login);
                }
                match before {
                    Some(old) => {
                        if let Some(h) = st.library.host_mut(host) {
                            *h = old;
                        }
                    }
                    None => st.library.hosts.retain(|h| h.id != host),
                }
            });
            return Err(e);
        }
        s.link_to(host, login);
        self.persist();
        let mut c = lock(conn);
        (c.held, c.no_offer) = (None, true);
        if let Some(o) = c.view.offer.as_mut() {
            o.saved = true;
        }
        drop(c);
        self.wake();
        Ok(())
    }

    /// "Not now", and the end of the note that it was saved. Not asked again in this session.
    pub fn dismiss_offer(&self, s: &Session) {
        if let Some(conn) = &s.conn {
            let mut c = lock(conn);
            c.forget_typed();
            c.no_offer = true;
            drop(c);
            self.wake();
        }
    }

    /// Before the app closes.
    pub fn forget_typed(s: &Arc<Session>) {
        if let Some(conn) = &s.conn {
            lock(conn).forget_typed();
        }
    }
}
