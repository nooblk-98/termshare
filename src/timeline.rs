//! Turns the raw activity log into the story of a session, for the Agent view.
//! The window never has to know how the log words things (`$ cmd`, `exit 0`, ...).

use crate::hub::{Detail, LogEntry, Source};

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

/// Text from agents and servers, safe to show: no control characters and nothing that
/// changes the direction of the writing.
pub(crate) fn plain(s: &str) -> String {
    let hidden = |c: char| (c.is_control() && c != '\n' && c != '\t') || matches!(c, '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    s.chars().filter(|c| !hidden(*c)).collect()
}

/// One step in the story of a session: a command an agent sent with how it was
/// decided and what came back, or something that happened.
#[derive(serde::Serialize, ts_rs::TS, Clone, Debug, PartialEq, Eq)]
#[ts(export)]
pub struct Turn {
    /// Id of the log entry.
    pub id: u64,
    pub time: String,
    pub agent: Option<String>,
    /// The command or typed keys. `null` when `text` says what happened.
    pub cmd: Option<String>,
    pub text: String,
    pub tone: Tone,
    /// How it was decided, such as "Allowed" or "You denied".
    pub mark: String,
    /// What to know about the result.
    pub note: String,
    pub output: String,
}

const NOT_SENT: &str = "Never reached the server.";

/// The activity log of one session as its story, oldest first. An approval and the
/// command that ran after it become one step.
pub fn turns(log: &[LogEntry], details: &[Detail]) -> Vec<Turn> {
    let mut out: Vec<Turn> = vec![];
    // Steps the user allowed that have not run yet, with the text of the answer.
    let mut allowed: Vec<(usize, &str)> = vec![];
    for e in log {
        let detail = details.iter().find(|d| d.entry == e.id);
        let mut turn = Turn {
            id: e.id,
            time: e.time.clone(),
            agent: detail.map(|d| d.agent.clone()).or((e.source == Source::Ai).then(|| e.agent.clone())),
            cmd: None,
            text: String::new(),
            tone: Tone::Info,
            mark: String::new(),
            note: String::new(),
            output: detail.map(|d| d.output.clone()).unwrap_or_default(),
        };
        let (cmd, typed) = match (e.text.strip_prefix("$ "), e.text.strip_prefix("input: ")) {
            (Some(c), _) => (Some(c), false),
            (_, Some(c)) => (Some(c), true),
            _ => (None, false),
        };
        if let Some(cmd) = cmd.filter(|_| e.source == Source::Ai) {
            (turn.tone, turn.mark, turn.note) = result(e.status.as_deref(), typed);
            turn.cmd = Some(cmd.to_string());
            let edited = format!(" to {cmd} and allowed it");
            if let Some(i) = allowed.iter().position(|(_, said)| *said == cmd || said.ends_with(&edited)) {
                let (at, _) = allowed.remove(i);
                let old = out.remove(at);
                for a in &mut allowed {
                    a.0 -= (a.0 > at) as usize;
                }
                if turn.mark == "Allowed" {
                    turn.mark = old.mark;
                }
            }
        } else if let Some((said, tone, mark)) = answer(&e.text) {
            turn.cmd = Some(said.to_string());
            (turn.tone, turn.mark) = (tone, mark.to_string());
            if tone == Tone::Done {
                allowed.push((out.len(), said));
            } else {
                turn.note = NOT_SENT.to_string();
            }
        } else if e.text.starts_with("stopped ") && e.source == Source::System {
            continue; // The stopped command says so itself.
        } else {
            turn.text = match (e.source, e.agent.as_str()) {
                (Source::Ai, _) if e.text.starts_with("joined session") => "joined".to_string(),
                (Source::Ai, _) => e.text.clone(),
                (_, "you") => format!("You {}", e.text),
                _ => capitalise(&e.text),
            };
        }
        out.push(turn);
    }
    out
}

/// What the log says about an answer of the user: the command, and how to show it.
fn answer(text: &str) -> Option<(&str, Tone, &'static str)> {
    const ANSWERS: [(&str, Tone, &str); 5] = [
        ("you allowed for this session: ", Tone::Done, "You allowed for this session"),
        ("you allowed ", Tone::Done, "You allowed"),
        ("you changed ", Tone::Done, "You changed and allowed"),
        ("you denied ", Tone::Failed, "You denied"),
        ("no answer to ", Tone::Failed, "No answer"),
    ];
    ANSWERS.iter().find_map(|(start, tone, mark)| Some((text.strip_prefix(start)?, *tone, *mark)))
}

fn result(status: Option<&str>, typed: bool) -> (Tone, String, String) {
    let r = |tone, mark: &str, note: &str| (tone, mark.to_string(), note.to_string());
    match status {
        None if typed => r(Tone::Done, "Allowed", "Typed into the running program."),
        None => r(Tone::Info, "Running", ""),
        Some("exit 0") => r(Tone::Done, "Allowed", ""),
        Some("stopped by user") => r(Tone::Failed, "You stopped it", ""),
        Some("timed out") => r(Tone::Done, "Allowed", "The agent stopped waiting for it to end."),
        Some(s) if s.starts_with("waiting for you") => r(Tone::Waiting, "Press Enter in the terminal to run it", ""),
        Some(s) => match (s.strip_prefix("not allowed"), s.strip_prefix("exit ")) {
            (Some(rule), _) => {
                let rule = rule.trim_start_matches([':', ' ']);
                let why = if rule.is_empty() { String::new() } else { format!(" Rule: {rule}") };
                (Tone::Failed, "Not allowed".to_string(), format!("{NOT_SENT}{why}"))
            }
            (_, Some(code)) => (Tone::Done, "Allowed".to_string(), format!("Ended with code {code}.")),
            _ => r(Tone::Done, "Allowed", ""),
        },
    }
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
    fn an_answer_and_its_command_are_one_step() {
        let mut log = vec![
            entry(Source::Ai, "joined session via code (web-01)", None),
            entry(Source::System, "you allowed make", None),
            entry(Source::System, "you changed rm a to rm b and allowed it", None),
            entry(Source::Ai, "$ rm b", Some("exit 1")),
            entry(Source::Ai, "$ make", Some("exit 0")),
            entry(Source::Ai, "$ make", Some("exit 0")),
            entry(Source::System, "you denied reboot", None),
            entry(Source::Ai, "$ cat x.env", Some("not allowed: cat *.env")),
            entry(Source::System, "stopped a (Ctrl-C): sleep 9", None),
        ];
        for (i, e) in log.iter_mut().enumerate() {
            e.id = i as u64;
        }
        let details = [Detail { entry: 4, agent: "a".into(), output: "built".into() }, Detail { entry: 6, agent: "Codex".into(), output: String::new() }];
        let got = turns(&log, &details);
        let short: Vec<_> = got.iter().map(|t| (t.cmd.as_deref().unwrap_or(&t.text), t.mark.as_str())).collect();
        assert_eq!(
            short,
            [("joined", ""), ("rm b", "You changed and allowed"), ("make", "You allowed"), ("make", "Allowed"), ("reboot", "You denied"), ("cat x.env", "Not allowed")]
        );
        assert_eq!((got[1].note.as_str(), got[2].output.as_str()), ("Ended with code 1.", "built"));
        assert_eq!(got[4].agent.as_deref(), Some("Codex"), "the agent that asked, not the user");
        assert_eq!(got[5].note, "Never reached the server. Rule: cat *.env");
    }

    #[test]
    fn every_state_of_a_command_has_its_own_words() {
        let states = [
            (None, Tone::Info, "Running"),
            (Some("exit 0"), Tone::Done, "Allowed"),
            (Some("stopped by user"), Tone::Failed, "You stopped it"),
            (Some("timed out"), Tone::Done, "Allowed"),
            (Some("waiting for you to press Enter"), Tone::Waiting, "Press Enter in the terminal to run it"),
        ];
        for (status, tone, mark) in states {
            let got = turns(&[entry(Source::Ai, "$ ls", status)], &[]);
            assert_eq!((got[0].tone, got[0].mark.as_str()), (tone, mark), "{status:?}");
        }
        let got = turns(&[entry(Source::System, "paused AI access", None)], &[]);
        assert_eq!((got[0].text.as_str(), &got[0].cmd), ("Paused AI access", &None));
    }
}
