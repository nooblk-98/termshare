//! The check before a saved password is shown or copied. Its state is in a file of its own,
//! so that nothing which resets or edits the settings can turn it off. A state that cannot
//! be read counts as protected, and then only a Windows administrator can turn it off.

use super::admin::{self, Elevator};
use super::system;
use super::vault::{Cost, derive, random};
use super::{Secret, now};
use p256::ecdsa::signature::Verifier as _;
use p256::ecdsa::{Signature, VerifyingKey};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Who the passkey is made for.
pub const RP_ID: &str = "termshare";
const UNREADABLE: &str = "The protection of saved passwords cannot be read, so they stay hidden. A Windows administrator can turn it off under Settings, Passwords";
const REFUSED: &str = "The passkey check did not pass";
/// How long a passed check, or an unlocked vault, counts for showing passwords.
const GRACE: Duration = Duration::from_secs(5 * 60);
/// A Credential Manager entry that says protection is on, in case the file disappears.
/// Logins are numbered from 1, so 0 is free.
const MARKER: u64 = 0;

#[derive(Serialize, Deserialize, ts_rs::TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum Method {
    Off,
    Password,
    Pin,
    Passkey,
}

/// The platform's passkey dialog. Errors are words for the user.
pub trait Passkey {
    /// Make a passkey and return the authenticator data that describes it.
    fn create(&self, client_data: &[u8]) -> Result<Vec<u8>, String>;
    fn sign(&self, id: &[u8], client_data: &[u8]) -> Result<Assertion, String>;
}

pub struct Assertion {
    pub data: Vec<u8>,
    pub signature: Vec<u8>,
}

/// Proof that the check passed, for one view or one copy. Only this module can make one.
#[derive(Debug)]
pub struct Approved(());

#[derive(Serialize, Deserialize)]
struct Verifier {
    salt: [u8; 16],
    hash: [u8; 32],
    cost: Cost,
}

#[derive(Serialize, Deserialize)]
#[serde(tag = "method", rename_all = "kebab-case")]
enum Check {
    Off,
    Password { verifier: Verifier },
    Pin { verifier: Verifier },
    Passkey { id: Vec<u8>, key: Vec<u8> },
}

#[derive(Serialize, Deserialize)]
struct State {
    check: Check,
    /// Wrong tries since the last right one, and when the latest was made.
    wrong: u32,
    since: i64,
}

impl State {
    fn new(check: Check) -> State {
        State { check, wrong: 0, since: 0 }
    }

    /// Seconds until the next try is allowed.
    fn wait(&self) -> u64 {
        let delay = match self.wrong {
            0..=2 => 0,
            3 => 5,
            4 => 15,
            5 => 30,
            6 => 60,
            7 => 300,
            8 => 900,
            _ => 3600,
        };
        // A clock that was set back starts the wait again.
        let passed = u64::try_from(now() - self.since).unwrap_or(0) / 1000;
        u64::saturating_sub(delay, passed)
    }
}

pub struct Guard {
    path: PathBuf,
    marker: system::Store,
    cost: Cost,
    /// When the user last showed who they are.
    passed: Cell<Option<Instant>>,
}

impl Guard {
    pub fn new(dir: &Path) -> Guard {
        Guard { path: dir.join("protect.json"), marker: system::Store::new(dir), cost: Cost::DESKTOP, passed: Cell::new(None) }
    }

    /// The user showed who they are, a moment ago.
    pub fn remember(&self) {
        self.passed.set(Some(Instant::now()));
    }

    pub fn forget(&self) {
        self.passed.set(None);
    }

    pub fn recent(&self) -> bool {
        self.passed.get().is_some_and(|at| at.elapsed() < GRACE)
    }

    /// For showing or copying only: no second check right after one that passed.
    pub fn approve_recent(&self, typed: Option<&Secret>, passkey: &dyn Passkey) -> Result<Approved, String> {
        // A state that cannot be read still keeps everything hidden.
        if self.recent() && self.read().is_some() {
            return Ok(Approved(()));
        }
        let approved = self.approve(typed, passkey)?;
        self.remember();
        Ok(approved)
    }

    #[cfg(all(test, windows))]
    pub fn forget_marker(&self) {
        let _ = self.marker.remove(MARKER);
    }

    /// `None` when the state cannot be trusted.
    fn read(&self) -> Option<State> {
        // Only Windows has the marker. Elsewhere the file stands alone.
        let marked = cfg!(windows) && !matches!(self.marker.load(MARKER), Ok(None));
        let state = match std::fs::read(&self.path) {
            Ok(text) => serde_json::from_slice::<State>(&text).ok()?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => State::new(Check::Off),
            Err(_) => return None,
        };
        match &state.check {
            Check::Off if marked => None,
            Check::Password { verifier } | Check::Pin { verifier } if !verifier.cost.is_sensible() => None,
            _ => Some(state),
        }
    }

    fn write(&self, state: &State) -> Result<(), String> {
        let text = serde_json::to_vec(state).map_err(|_| "The protection could not be saved")?;
        crate::settings::write_atomic(&self.path, &text).map_err(|e| format!("The protection could not be saved: {e}"))
    }

    /// Replace the whole check. The marker is there whenever the file may say "on".
    fn set(&self, check: Check) -> Result<(), String> {
        let on = !matches!(check, Check::Off);
        if cfg!(windows) && on {
            self.marker.save(MARKER, &Secret::new("on")).map_err(|e| e.to_string())?;
        }
        self.write(&State::new(check))?;
        if !on {
            self.marker.remove(MARKER).map_err(|e| e.to_string())?;
        }
        Ok(())
    }

    /// `None` when it cannot be read.
    pub fn method(&self) -> Option<Method> {
        Some(match self.read()?.check {
            Check::Off => Method::Off,
            Check::Password { .. } => Method::Password,
            Check::Pin { .. } => Method::Pin,
            Check::Passkey { .. } => Method::Passkey,
        })
    }

    #[cfg(test)]
    pub fn wait(&self) -> u64 {
        self.read().map_or(0, |s| s.wait())
    }

    /// Run the check that is set. `typed` is the password or PIN, when that is the method.
    pub fn approve(&self, typed: Option<&Secret>, passkey: &dyn Passkey) -> Result<Approved, String> {
        let mut state = self.read().ok_or(UNREADABLE)?;
        let (verifier, word) = match &state.check {
            Check::Off => return Ok(Approved(())),
            Check::Passkey { id, key } => return check_passkey(passkey, id, key).map(|()| Approved(())),
            Check::Password { verifier } => (verifier, "password"),
            Check::Pin { verifier } => (verifier, "PIN"),
        };
        let wait = state.wait();
        if wait > 0 {
            return Err(format!("Too many wrong tries. Wait {wait} seconds"));
        }
        let typed = typed.filter(|t| !t.is_empty()).ok_or(format!("Enter your {word}"))?;
        let (salt, hash, cost) = (verifier.salt, verifier.hash, verifier.cost);
        // Counted before it is looked at, so closing the app during a try does not make it free.
        (state.wrong, state.since) = (state.wrong.saturating_add(1), now());
        self.write(&state)?;
        let got = derive(typed, &salt, cost).map_err(|e| e.to_string())?;
        // Every byte is compared, however early they differ.
        if got.iter().zip(hash).fold(0, |all, (a, b)| all | (a ^ b)) != 0 {
            return Err(format!("This is not your {word}"));
        }
        (state.wrong, state.since) = (0, 0);
        self.write(&state)?;
        Ok(Approved(()))
    }

    /// Choose the check. The present one has to pass first.
    pub fn protect(&self, method: Method, new: Option<&Secret>, typed: Option<&Secret>, passkey: &dyn Passkey) -> Result<(), String> {
        self.approve(typed, passkey)?;
        let verifier = || -> Result<Verifier, String> {
            let new = new.ok_or("Enter the new one")?;
            let text = new.expose();
            if method == Method::Pin && !((6..=64).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit())) {
                return Err("A PIN is 6 or more digits".into());
            }
            if method == Method::Password && text.chars().count() < 8 {
                return Err("Use at least 8 characters".into());
            }
            let salt = random().map_err(|e| e.to_string())?;
            let hash = *derive(new, &salt, self.cost).map_err(|e| e.to_string())?;
            Ok(Verifier { salt, hash, cost: self.cost })
        };
        let check = match method {
            Method::Off => Check::Off,
            Method::Password => Check::Password { verifier: verifier()? },
            Method::Pin => Check::Pin { verifier: verifier()? },
            Method::Passkey => {
                let client = client_data("webauthn.create")?;
                let (id, key) = read_new_passkey(&passkey.create(&client)?).ok_or("This passkey cannot be used")?;
                Check::Passkey { id, key }
            }
        };
        self.set(check)?;
        self.forget();
        Ok(())
    }

    /// The way out for a forgotten password or PIN. It only turns the check off.
    #[cfg_attr(not(windows), allow(dead_code))]
    pub fn off_as_admin(&self, elevator: &dyn Elevator) -> Result<(), String> {
        admin::prove(elevator)?;
        self.set(Check::Off)
    }
}

/// What the passkey signs. The challenge is new every time, so an old answer is worth nothing.
fn client_data(kind: &str) -> Result<Vec<u8>, String> {
    let challenge: [u8; 32] = random().map_err(|e| e.to_string())?;
    let challenge: String = challenge.iter().map(|b| format!("{b:02x}")).collect();
    Ok(format!(r#"{{"type":"{kind}","challenge":"{challenge}","origin":"{RP_ID}"}}"#).into_bytes())
}

/// Authenticator data is ours, and Windows checked that the user is who they say.
fn is_verified(data: &[u8]) -> bool {
    const PRESENT_AND_VERIFIED: u8 = 0x01 | 0x04;
    data.len() >= 37 && data[..32] == Sha256::digest(RP_ID)[..] && data[32] & PRESENT_AND_VERIFIED == PRESENT_AND_VERIFIED
}

/// The id and public key of a new passkey, from its authenticator data.
fn read_new_passkey(data: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    const HAS_KEY: u8 = 0x40;
    if !is_verified(data) || data[32] & HAS_KEY == 0 {
        return None;
    }
    let length = u16::from_be_bytes(data.get(53..55)?.try_into().ok()?) as usize;
    let id = data.get(55..55 + length)?.to_vec();
    // A P-256 key has exactly one form in CBOR as passkeys write it: these bytes, x, these, y.
    let rest = data.get(55 + length..)?.strip_prefix(&[0xA5, 1, 2, 3, 0x26, 0x20, 1, 0x21, 0x58, 32])?;
    let (x, rest) = rest.split_at_checked(32)?;
    let y = rest.strip_prefix(&[0x22, 0x58, 32])?.get(..32)?;
    let key = [&[4], x, y].concat();
    VerifyingKey::from_sec1_bytes(&key).ok()?;
    Some((id, key))
}

fn check_passkey(passkey: &dyn Passkey, id: &[u8], key: &[u8]) -> Result<(), String> {
    let client = client_data("webauthn.get")?;
    let answer = passkey.sign(id, &client)?;
    let signed = [&answer.data[..], &Sha256::digest(&client)].concat();
    let good = is_verified(&answer.data)
        && VerifyingKey::from_sec1_bytes(key).ok().zip(Signature::from_der(&answer.signature).ok()).is_some_and(|(key, sig)| key.verify(&signed, &sig).is_ok());
    if good { Ok(()) } else { Err(REFUSED.into()) }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::super::tests::{random_secret, temp_dir};
    use super::*;
    use p256::ecdsa::SigningKey;
    use p256::ecdsa::signature::Signer;
    use std::cell::{Cell, RefCell};

    /// What a stand-in passkey does wrong.
    #[derive(Clone, Copy, PartialEq)]
    pub enum Fault {
        None,
        Cancel,
        OtherKey,
        OtherChallenge,
        NotVerified,
        OtherSite,
        Replay,
    }

    pub struct FakePasskey {
        key: SigningKey,
        other: SigningKey,
        pub fault: Cell<Fault>,
        last: RefCell<Vec<u8>>,
    }

    fn signing_key() -> SigningKey {
        SigningKey::from_slice(&random::<32>().unwrap()).unwrap()
    }

    impl Default for FakePasskey {
        fn default() -> Self {
            FakePasskey { key: signing_key(), other: signing_key(), fault: Cell::new(Fault::None), last: RefCell::default() }
        }
    }

    fn data(site: &str, flags: u8) -> Vec<u8> {
        [&Sha256::digest(site)[..], &[flags], &[0; 4]].concat()
    }

    impl Passkey for FakePasskey {
        fn create(&self, _: &[u8]) -> Result<Vec<u8>, String> {
            if self.fault.get() == Fault::Cancel {
                return Err("Cancelled".into());
            }
            let point = self.key.verifying_key().to_sec1_point(false);
            let (x, y) = (&point.as_bytes()[1..33], &point.as_bytes()[33..]);
            let flags = if self.fault.get() == Fault::NotVerified { 0x41 } else { 0x45 };
            Ok([&data(RP_ID, flags)[..], &[0; 16], &[0, 3], b"id1", &[0xA5, 1, 2, 3, 0x26, 0x20, 1, 0x21, 0x58, 32], x, &[0x22, 0x58, 32], y].concat())
        }

        fn sign(&self, id: &[u8], client: &[u8]) -> Result<Assertion, String> {
            assert_eq!(id, b"id1");
            let fault = self.fault.get();
            if fault == Fault::Cancel {
                return Err("Cancelled".into());
            }
            let auth = data(if fault == Fault::OtherSite { "example.com" } else { RP_ID }, if fault == Fault::NotVerified { 0x01 } else { 0x05 });
            let seen = match fault {
                Fault::OtherChallenge => b"{}".to_vec(),
                Fault::Replay => self.last.borrow().clone(),
                _ => client.to_vec(),
            };
            if fault != Fault::Replay {
                *self.last.borrow_mut() = client.to_vec();
            }
            let key = if fault == Fault::OtherKey { &self.other } else { &self.key };
            let signature: Signature = key.sign(&[&auth[..], &Sha256::digest(&seen)].concat());
            Ok(Assertion { data: auth, signature: signature.to_der().as_bytes().to_vec() })
        }
    }

    /// An administrator prompt that answers as told.
    pub struct FakeAdmin(pub Result<fn(u32) -> u32, ()>);

    impl Elevator for FakeAdmin {
        fn run(&self, nonce: u32) -> Result<u32, String> {
            self.0.map(|answer| answer(nonce)).map_err(|()| "Cancelled".into())
        }
    }

    /// A guard in a folder of its own, that leaves no marker behind.
    pub struct Test(pub Guard);

    impl Test {
        pub fn new() -> Test {
            let mut guard = Guard::new(&temp_dir("guard"));
            guard.cost = Cost::LEAST;
            Test(guard)
        }

        /// The same state as after a restart.
        fn again(&self) -> Guard {
            Guard { path: self.0.path.clone(), marker: system::Store::new(self.0.path.parent().unwrap()), cost: Cost::LEAST, passed: Cell::new(None) }
        }

        /// Move the last try into the past.
        fn age(&self, seconds: i64) {
            let mut state = self.0.read().unwrap();
            state.since -= seconds * 1000;
            self.0.write(&state).unwrap();
        }
    }

    impl Drop for Test {
        fn drop(&mut self) {
            let _ = self.0.marker.remove(MARKER);
        }
    }

    #[test]
    fn a_password_or_pin_has_to_be_right() {
        let t = Test::new();
        let (g, key) = (&t.0, FakePasskey::default());
        assert_eq!(g.method(), Some(Method::Off));
        assert!(g.approve(None, &key).is_ok());
        for bad in ["12345", "abcdef", "１２３４５６", ""] {
            assert!(g.protect(Method::Pin, Some(&Secret::new(bad)), None, &key).is_err(), "{bad}");
        }
        assert!(g.protect(Method::Password, Some(&Secret::new("short")), None, &key).is_err());
        assert_eq!(g.method(), Some(Method::Off));

        let (pin, password) = (Secret::new("482913"), random_secret());
        g.protect(Method::Pin, Some(&pin), None, &key).unwrap();
        assert_eq!(g.method(), Some(Method::Pin));
        assert!(!std::fs::read_to_string(&g.path).unwrap().contains(pin.expose()));
        for bad in [None, Some(Secret::default()), Some(Secret::new("000000"))] {
            assert!(g.approve(bad.as_ref(), &key).is_err());
        }
        assert!(g.approve(Some(&pin), &key).is_ok());
        // Turning off, or changing it, needs the present one.
        for method in [Method::Off, Method::Password, Method::Pin, Method::Passkey] {
            assert!(g.protect(method, Some(&password), None, &key).is_err());
        }
        g.protect(Method::Password, Some(&password), Some(&pin), &key).unwrap();
        assert!(g.approve(Some(&pin), &key).is_err());
        assert!(g.approve(Some(&password), &key).is_ok());
        g.protect(Method::Off, None, Some(&password), &key).unwrap();
        assert_eq!(g.method(), Some(Method::Off));
    }

    #[test]
    fn wrong_tries_make_the_next_one_wait_also_after_a_restart() {
        let t = Test::new();
        let (key, pin, wrong) = (FakePasskey::default(), Secret::new("482913"), Secret::new("000000"));
        t.0.protect(Method::Pin, Some(&pin), None, &key).unwrap();
        for _ in 0..3 {
            assert_eq!(t.0.wait(), 0);
            t.0.approve(Some(&wrong), &key).unwrap_err();
        }
        let after = t.again();
        assert!((4..=5).contains(&after.wait()));
        assert!(after.approve(Some(&pin), &key).is_err_and(|e| e.starts_with("Too many")), "even the right one waits");
        t.age(6);
        after.approve(Some(&wrong), &key).unwrap_err();
        assert!((14..=15).contains(&after.wait()), "and longer each time");
        // A clock set back does not shorten it.
        t.age(-1000);
        assert!((14..=15).contains(&after.wait()));
        t.age(1016);
        after.approve(Some(&pin), &key).unwrap();
        assert_eq!((after.wait(), after.read().unwrap().wrong), (0, 0));
    }

    #[test]
    fn a_passkey_answer_is_checked_in_full() {
        let t = Test::new();
        let (g, key) = (&t.0, FakePasskey::default());
        for fault in [Fault::Cancel, Fault::NotVerified] {
            key.fault.set(fault);
            assert!(g.protect(Method::Passkey, None, None, &key).is_err());
            assert_eq!(g.method(), Some(Method::Off));
        }
        key.fault.set(Fault::None);
        g.protect(Method::Passkey, None, None, &key).unwrap();
        assert!(g.approve(None, &key).is_ok());
        for fault in [Fault::Cancel, Fault::OtherKey, Fault::OtherChallenge, Fault::NotVerified, Fault::OtherSite, Fault::Replay] {
            key.fault.set(fault);
            assert!(g.approve(None, &key).is_err(), "fault {}", fault as u8);
            assert!(g.protect(Method::Off, None, None, &key).is_err());
        }
        assert_eq!(g.method(), Some(Method::Passkey));
        key.fault.set(Fault::None);
        g.protect(Method::Off, None, None, &key).unwrap();
        assert_eq!(g.method(), Some(Method::Off));
    }

    #[test]
    fn a_state_that_cannot_be_trusted_counts_as_protected() {
        let t = Test::new();
        let (g, key, pin) = (&t.0, FakePasskey::default(), Secret::new("482913"));
        let closed = |g: &Guard| g.method().is_none() && g.approve(Some(&pin), &key).is_err() && g.protect(Method::Off, None, Some(&pin), &key).is_err();
        g.protect(Method::Pin, Some(&pin), None, &key).unwrap();
        let good = std::fs::read_to_string(&g.path).unwrap();
        for bad in ["", "{", "null", "{\"check\":{\"method\":\"gone\"},\"wrong\":0,\"since\":0}", &good.replace("\"passes\":1", "\"passes\":0")] {
            std::fs::write(&g.path, bad).unwrap();
            assert!(closed(g), "{bad}");
        }
        // Deleted, or edited to say off: the marker in Credential Manager still says on.
        #[cfg(windows)]
        {
            std::fs::remove_file(&g.path).unwrap();
            assert!(closed(g));
            std::fs::write(&g.path, "{\"check\":{\"method\":\"off\"},\"wrong\":0,\"since\":0}").unwrap();
            assert!(closed(g));
        }
        for no in [FakeAdmin(Err(())), FakeAdmin(Ok(|_| 0)), FakeAdmin(Ok(|_| 1)), FakeAdmin(Ok(|n| n))] {
            assert!(g.off_as_admin(&no).is_err());
            assert!(g.method() != Some(Method::Off));
        }
        g.off_as_admin(&FakeAdmin(Ok(admin::answer))).unwrap();
        assert_eq!(g.method(), Some(Method::Off));
    }
}
