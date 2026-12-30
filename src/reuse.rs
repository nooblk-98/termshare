//! Decides when an AI `connect` can use a session that is already open instead
//! of opening another terminal to the same place.

use crate::hub::{HOOK_INSTALLING, HOOK_LEGACY, HOOK_NONE, HOOK_READY, Shell, split_args};
use std::time::Duration;

/// A session stays with the agent that last used it for this long, so two
/// agents working at the same time do not type into each other's shell.
pub const HOLD: Duration = Duration::from_secs(120);

/// Where an ssh command line leads, without the parts that do not change the
/// machine (key files, timeouts, verbosity).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Target {
    Local,
    Host { user: Option<String>, host: String, port: String, jump: Option<String> },
    /// Tunnels, remote commands, custom config and anything else that is not a
    /// plain login: only the very same arguments count as the same target.
    Exact(Vec<String>),
}

/// ssh options that take a value (as in `getopt`).
const VALUE_OPTS: &str = "BbcDEeFIiJLlmOoPpQRSWw";
/// Flags that do not change where a plain login goes.
const PLAIN_FLAGS: &str = "46aCkqTtvx";
/// `-o` settings that do not change where a plain login goes.
const PLAIN_SETTINGS: [&str; 14] = [
    "addkeystoagent",
    "batchmode",
    "compression",
    "connectionattempts",
    "connecttimeout",
    "identitiesonly",
    "identityfile",
    "loglevel",
    "passwordauthentication",
    "preferredauthentications",
    "serveralivecountmax",
    "serveraliveinterval",
    "stricthostkeychecking",
    "userknownhostsfile",
];

pub fn target(ssh_args: Option<&str>) -> Target {
    let Some(args) = ssh_args.map(str::trim).filter(|a| !a.is_empty()) else {
        return Target::Local;
    };
    let words = split_args(args);
    parse(&words).unwrap_or(Target::Exact(words))
}

fn parse(words: &[String]) -> Option<Target> {
    let (mut user, mut host, mut port, mut jump) = (None, None, None, None);
    let mut it = words.iter();
    while let Some(w) = it.next() {
        let Some(flags) = w.strip_prefix('-') else {
            // A second plain word starts a remote command.
            if host.is_some() || w.contains("://") {
                return None;
            }
            match w.rsplit_once('@') {
                Some((u, h)) => {
                    user.get_or_insert(u.to_string());
                    host = Some(h.to_lowercase());
                }
                None => host = Some(w.to_lowercase()),
            }
            continue;
        };
        if flags.is_empty() {
            return None;
        }
        for (i, c) in flags.char_indices() {
            if PLAIN_FLAGS.contains(c) {
                continue;
            }
            if !VALUE_OPTS.contains(c) {
                return None;
            }
            let rest = &flags[i + c.len_utf8()..];
            let value = if rest.is_empty() { it.next()?.clone() } else { rest.to_string() };
            match c {
                'i' => {}
                'p' => {
                    port.get_or_insert(value);
                }
                'l' => {
                    user.get_or_insert(value);
                }
                'J' => {
                    jump.get_or_insert(value);
                }
                'o' => {
                    let (k, v) = value.split_once(['=', ' '])?;
                    let v = v.trim().to_string();
                    match k.trim().to_lowercase().as_str() {
                        "port" => {
                            port.get_or_insert(v);
                        }
                        "user" => {
                            user.get_or_insert(v);
                        }
                        "proxyjump" => {
                            jump.get_or_insert(v);
                        }
                        k if PLAIN_SETTINGS.contains(&k) => {}
                        _ => return None,
                    }
                }
                _ => return None,
            }
            break;
        }
    }
    let host = host.filter(|h| !h.is_empty())?;
    Some(Target::Host { user, host, port: port.unwrap_or_else(|| "22".into()), jump })
}

/// What has been typed into a session, seen from its input side.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InputState {
    /// Output offset at the last Enter (or Ctrl-D). None: nothing submitted yet.
    pub submitted_at: Option<u64>,
    /// Text was typed after that and is still on the command line.
    pub unsent: bool,
}

impl InputState {
    pub fn note(&mut self, data: &[u8], offset: u64) {
        for b in data {
            match b {
                b'\r' | b'\n' | 0x04 => {
                    self.submitted_at = Some(offset);
                    self.unsent = false;
                }
                0x03 => self.unsent = false,
                _ => self.unsent = true,
            }
        }
    }
}

/// True when the session's own shell waits at an empty prompt. A command, an
/// editor, or another shell started inside it (ssh, wsl) makes this false.
pub fn at_prompt(
    shell: Shell,
    is_ssh: bool,
    hook: u8,
    input: InputState,
    last_prompt: Option<u64>,
    cursor_line: &str,
) -> bool {
    if input.unsent {
        return false;
    }
    let Some(submitted) = input.submitted_at else {
        return true; // just opened, nothing has run in it
    };
    let line = cursor_line.trim_end();
    match (hook, shell) {
        // The shell reports every prompt, so a missing report means it is busy.
        (HOOK_READY, _) => last_prompt.is_some_and(|at| at >= submitted),
        (HOOK_INSTALLING, _) => false,
        (HOOK_NONE, Shell::PowerShell) => line.starts_with("PS ") && line.ends_with('>'),
        // The PowerShell hook failed: some other shell was running in the tab.
        (HOOK_LEGACY, Shell::PowerShell) => false,
        (_, Shell::Posix) if is_ssh => {
            let mut end = line.chars().rev();
            match end.next() {
                Some('$' | '#' | '❯') => true,
                Some('%') => !end.next().is_some_and(|c| c.is_ascii_digit()),
                _ => false,
            }
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn same(a: &str, b: &str) -> bool {
        target(Some(a)) == target(Some(b))
    }

    #[test]
    fn same_server_matches_despite_key_port_and_option_differences() {
        assert!(same("ubuntu@10.0.0.5", "-i \"F:/my keys/id\" ubuntu@10.0.0.5"));
        assert!(same("ubuntu@Host -p 22", "-o StrictHostKeyChecking=no -l ubuntu host"));
        assert!(same("-p2222 me@box", "me@box -o Port=2222"));
        assert!(same("-J hop me@box", "-o ProxyJump=hop -tt me@box"));
        assert_eq!(target(None), Target::Local);
        assert_eq!(target(Some("  ")), Target::Local);
    }

    #[test]
    fn different_servers_and_special_connections_do_not_match() {
        assert!(!same("ubuntu@10.0.0.5", "ubuntu@10.0.0.6"));
        assert!(!same("ubuntu@box", "root@box"));
        assert!(!same("ubuntu@box", "box"));
        assert!(!same("me@box", "me@box -p 2222"));
        assert!(!same("me@10.0.0.5", "-J hop me@10.0.0.5"), "same private address behind another jump host");
        assert!(!same("me@box", "-L 80:localhost:80 me@box"));
        assert!(!same("me@box", "me@box top"));
        assert!(!same("me@box", "-F other me@box"));
        assert!(!same("me@box", "-o HostName=other me@box"));
        assert!(same("-N -L 80:localhost:80 me@box", "-N  -L 80:localhost:80 me@box"));
        assert_ne!(target(Some("me@box")), Target::Local);
    }

    #[test]
    fn input_state_tracks_enter_and_unsent_text() {
        let mut i = InputState::default();
        i.note(b"ls", 5);
        assert!(i.unsent && i.submitted_at.is_none());
        i.note(b"\r", 7);
        assert_eq!(i, InputState { submitted_at: Some(7), unsent: false });
        i.note(b"rm", 9);
        assert!(i.unsent);
        i.note(b"\x03", 9);
        assert_eq!(i, InputState { submitted_at: Some(7), unsent: false });
    }

    #[test]
    fn prompt_detection_excludes_busy_and_nested_shells() {
        let ran = InputState { submitted_at: Some(100), unsent: false };
        let ps = |hook, last, line| at_prompt(Shell::PowerShell, false, hook, ran, last, line);
        assert!(at_prompt(Shell::PowerShell, false, HOOK_NONE, InputState::default(), None, ""));
        assert!(!at_prompt(Shell::PowerShell, false, HOOK_READY, InputState { unsent: true, ..ran }, Some(200), "PS C:\\> rm"));
        assert!(ps(HOOK_READY, Some(140), ""));
        assert!(!ps(HOOK_READY, Some(90), ""), "no prompt since the last Enter: still running, or inside ssh or wsl");
        assert!(ps(HOOK_NONE, None, "PS C:\\Users\\me> "));
        assert!(!ps(HOOK_NONE, None, "ubuntu@prod:~$ "), "ssh typed into a local tab");
        assert!(!ps(HOOK_LEGACY, None, "PS C:\\Users\\me> "));
        assert!(!ps(HOOK_INSTALLING, Some(140), ""));

        let ssh = |line| at_prompt(Shell::Posix, true, HOOK_NONE, ran, None, line);
        assert!(ssh("ubuntu@prod:~$ ") && ssh("root@prod:/# ") && ssh("host% "));
        assert!(!ssh("ubuntu@prod's password: ") && !ssh("downloading 45%") && !ssh("mysql> ") && !ssh(""));
        assert!(!at_prompt(Shell::Posix, false, HOOK_NONE, ran, None, "me@pc:~$ "));
    }
}
