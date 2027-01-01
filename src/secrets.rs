//! Passwords and key passphrases. They are kept in the system's credential store or
//! in the encrypted vault, and never in settings, logs, recordings or exports.

use crate::library::{Id, SecretPlace};
use std::fmt;

/// A password in memory. It does not show up in debug output.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Secret(String);

impl Secret {
    pub fn new(s: impl Into<String>) -> Secret {
        Secret(s.into())
    }

    /// The text itself. Use it only to hand the password to its destination.
    pub fn expose(&self) -> &str {
        &self.0
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret(…)")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SecretError {
    /// The vault must be unlocked first.
    Locked,
    /// This place cannot be used, with the reason in words for the user.
    Unavailable(String),
}

impl fmt::Display for SecretError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SecretError::Locked => f.write_str("The vault is locked"),
            SecretError::Unavailable(why) => f.write_str(why),
        }
    }
}

/// Every place a secret can be stored, behind one interface.
#[derive(Default)]
pub struct Secrets {}

impl Secrets {
    /// The saved secret of a login, or `None` when there is none.
    pub fn load(&self, _credential: Id, _place: SecretPlace) -> Result<Option<Secret>, SecretError> {
        Ok(None)
    }

    pub fn save(&self, _credential: Id, _place: SecretPlace, _secret: &Secret) -> Result<(), SecretError> {
        Err(SecretError::Unavailable("Saving passwords is not ready yet".into()))
    }

    /// Forget a secret. It is fine when there is none.
    pub fn remove(&self, _credential: Id, _place: SecretPlace) -> Result<(), SecretError> {
        Ok(())
    }
}
