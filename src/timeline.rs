//! Turns the raw activity log and pending approvals into the short, readable
//! list shown in the side panel's "Recent activity".
//!
//! Callers hand in what the hub recorded and get back items that are ready to
//! draw: how to word each event, which state it is in, and the order. The panel
//! never has to know the log's text conventions (`$ cmd`, `exit 0`, ...).

use crate::hub::{LogEntry, Source};

#[derive(serde::Serialize, ts_rs::TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum Tone {
    /// Needs the person's attention right now.
    Waiting,
    /// Finished normally.
    Done,
    /// Failed, was stopped, or timed out.
    Failed,
    /// Neutral information (joined, opened, mode changes).
    Info,
}

#[derive(serde::Serialize, ts_rs::TS, Clone, Debug, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub struct Item {
    pub tone: Tone,
    /// The sentence, e.g. "Ran" or "You stopped the command".
    pub title: String,
    /// A command or target shown in code style after the title.
    pub code: Option<String>,
    /// Wall-clock time as recorded (e.g. "14:03:22"); empty for pending items.
    pub time: String,
}

/// A pending approval, reduced to what the timeline needs.
pub struct Waiting<'a> {
    pub what: &'a str,
}

/// Build at most `limit` items: pending approvals first, then the activity log
/// from newest to oldest.
pub fn items(activity: &[LogEntry], pending: &[Waiting<'_>], limit: usize) -> Vec<Item> {
    let mut out: Vec<Item> = pending
        .iter()
        .map(|p| Item {
            tone: Tone::Waiting,
            title: "Waiting for your OK:".to_string(),
            code: Some(p.what.to_string()),
            time: String::new(),
        })
        .collect();
    for e in activity.iter().rev() {
        if out.len() >= limit {
            break;
        }
        out.push(from_entry(e));
    }
    out.truncate(limit);
    out
}

fn from_entry(e: &LogEntry) -> Item {
    let time = e.time.clone();
    if e.source == Source::Ai {
        if let Some(cmd) = e.text.strip_prefix("$ ") {
            let (tone, title) = match e.status.as_deref() {
                None => (Tone::Info, "Running".to_string()),
                Some("exit 0") => (Tone::Done, "Ran".to_string()),
                Some("stopped by user") => (Tone::Failed, "Stopped".to_string()),
                Some(s) if s.starts_with("not allowed") => (Tone::Failed, "Not allowed:".to_string()),
                Some("timed out") => (Tone::Failed, "Timed out:".to_string()),
                Some(s) if s.starts_with("waiting for you") => (Tone::Waiting, "Typed, press Enter to run:".to_string()),
                Some(s) => match s.strip_prefix("exit ") {
                    Some(code) => (Tone::Failed, format!("Ran (exit {code})")),
                    None => (Tone::Info, "Ran".to_string()),
                },
            };
            return Item { tone, title, code: Some(first_line(cmd)), time };
        }
        if let Some(rest) = e.text.strip_prefix("input: ") {
            return Item { tone: Tone::Info, title: "Typed".to_string(), code: Some(first_line(rest)), time };
        }
    }
    if e.source == Source::System {
        // The person's own approval decisions, logged as "you <verb> <command>".
        const DECISIONS: [(&str, &str, Tone); 5] = [
            ("you changed ", "You changed and allowed", Tone::Done),
            ("you allowed for this session: ", "You allowed for this session:", Tone::Done),
            ("you always allowed read-only: ", "You always allow read-only:", Tone::Done),
            ("you allowed ", "You allowed", Tone::Done),
            ("you denied ", "You denied", Tone::Failed),
        ];
        for (prefix, title, tone) in DECISIONS {
            if let Some(cmd) = e.text.strip_prefix(prefix) {
                return Item { tone, title: title.to_string(), code: Some(first_line(cmd)), time };
            }
        }
    }
    Item { tone: Tone::Info, title: capitalise(&e.text), code: None, time }
}

/// Text from agents and servers, safe to show: no control characters and nothing that
/// changes the direction of the writing.
pub(crate) fn plain(s: &str) -> String {
    let hidden = |c: char| (c.is_control() && c != '\n' && c != '\t') || matches!(c, '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    s.chars().filter(|c| !hidden(*c)).collect()
}

fn first_line(s: &str) -> String {
    s.lines().next().unwrap_or("").to_string()
}

pub(crate) fn capitalise(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        Some(c) => c.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(source: Source, text: &str, status: Option<&str>) -> LogEntry {
        LogEntry {
            id: 0,
            source,
            agent: "a".into(),
            session: 1,
            text: text.into(),
            time: "10:00:00".into(),
            status: status.map(String::from),
        }
    }

    #[test]
    fn pending_approvals_come_first_and_are_marked_waiting() {
        let log = [entry(Source::Ai, "$ ls", Some("exit 0"))];
        let got = items(&log, &[Waiting { what: "docker volume rm x" }], 10);
        assert_eq!(got[0].tone, Tone::Waiting);
        assert_eq!(got[0].code.as_deref(), Some("docker volume rm x"));
        assert_eq!(got[1].title, "Ran");
    }

    #[test]
    fn newest_activity_is_first() {
        let log = [entry(Source::Ai, "$ one", Some("exit 0")), entry(Source::Ai, "$ two", Some("exit 0"))];
        let got = items(&log, &[], 10);
        assert_eq!(got[0].code.as_deref(), Some("two"));
        assert_eq!(got[1].code.as_deref(), Some("one"));
    }

    #[test]
    fn a_command_still_running_has_no_status_yet() {
        let got = items(&[entry(Source::Ai, "$ sleep 5", None)], &[], 5);
        assert_eq!((got[0].tone, got[0].title.as_str()), (Tone::Info, "Running"));
    }

    #[test]
    fn non_zero_exit_is_a_failure_that_names_the_code() {
        let got = items(&[entry(Source::Ai, "$ false", Some("exit 1"))], &[], 5);
        assert_eq!((got[0].tone, got[0].title.as_str()), (Tone::Failed, "Ran (exit 1)"));
    }

    #[test]
    fn stopped_and_timed_out_commands_are_failures() {
        let log = [entry(Source::Ai, "$ a", Some("stopped by user")), entry(Source::Ai, "$ b", Some("timed out"))];
        let got = items(&log, &[], 5);
        assert!(got.iter().all(|i| i.tone == Tone::Failed));
    }

    #[test]
    fn manual_enter_commands_wait_for_the_person() {
        let got = items(&[entry(Source::Ai, "$ ls", Some("waiting for you to press Enter"))], &[], 5);
        assert_eq!(got[0].tone, Tone::Waiting);
    }

    #[test]
    fn plain_events_are_capitalised_and_have_no_code() {
        let got = items(&[entry(Source::System, "paused AI access", None)], &[], 5);
        assert_eq!(got[0].title, "Paused AI access");
        assert!(got[0].code.is_none());
    }

    #[test]
    fn approval_decisions_show_the_command_in_code_style() {
        let log = [
            entry(Source::System, "you allowed ls -la", None),
            entry(Source::System, "you denied docker volume rm x", None),
            entry(Source::System, "you allowed for this session: df -h", None),
        ];
        let got = items(&log, &[], 5);
        assert_eq!((got[0].title.as_str(), got[0].code.as_deref(), got[0].tone), ("You allowed for this session:", Some("df -h"), Tone::Done));
        assert_eq!((got[1].title.as_str(), got[1].code.as_deref(), got[1].tone), ("You denied", Some("docker volume rm x"), Tone::Failed));
        assert_eq!((got[2].title.as_str(), got[2].code.as_deref()), ("You allowed", Some("ls -la")));
    }

    #[test]
    fn only_the_first_line_of_a_multiline_command_is_shown() {
        let got = items(&[entry(Source::Ai, "$ echo a\necho b", Some("exit 0"))], &[], 5);
        assert_eq!(got[0].code.as_deref(), Some("echo a"));
    }

    #[test]
    fn the_limit_applies_to_pending_and_activity_together() {
        let log = [entry(Source::Ai, "$ a", Some("exit 0")), entry(Source::Ai, "$ b", Some("exit 0"))];
        let got = items(&log, &[Waiting { what: "x" }], 2);
        assert_eq!(got.len(), 2);
    }
}
