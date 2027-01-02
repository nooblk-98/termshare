//! The activity log and recordings.

use super::{Hubs, Result};
use crate::hub::{Decided, Hub, audit_path, recordings_dir};
use crate::recordings::{self, Recording};
use crate::state::epoch_ms;
use crate::timeline::plain;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::Mutex;
use tauri::{Manager, State};
use ts_rs::TS;

/// Longest text of one line on screen and in an export.
const LONGEST: usize = 4000;
/// Most of a recording that is played.
const PLAYED: u64 = 32 * 1024 * 1024;

#[derive(Serialize, TS, Clone, Copy, Debug, PartialEq)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum Outcome {
    Waiting,
    Allowed,
    YouAllowed,
    Refused,
    YouRefused,
    NoAnswer,
}

/// One line of the activity screen.
#[derive(Serialize, TS, Clone, Debug, PartialEq)]
#[ts(export)]
pub struct LogRow {
    pub id: u32,
    #[ts(type = "number")]
    pub at: i64,
    pub host: String,
    /// Empty for what the user or termshare did.
    pub agent: String,
    pub text: String,
    /// `null` for events that nobody had to decide on.
    pub outcome: Option<Outcome>,
    /// The rule or profile behind the decision, and how the command ended.
    pub why: String,
}

#[derive(Serialize, TS)]
#[ts(export)]
pub struct LogPage {
    /// Newest first.
    pub rows: Vec<LogRow>,
    /// Requests that wait for the user. Only on the first page.
    pub waiting: Vec<LogRow>,
    /// Ask for the next page with this number.
    pub next: Option<u32>,
    pub hosts: Vec<String>,
    pub agents: Vec<String>,
}

#[derive(Deserialize, TS, Clone, Copy, PartialEq)]
#[serde(rename_all = "kebab-case")]
#[ts(export)]
pub enum Show {
    All,
    Allowed,
    Prompted,
    Refused,
}

#[derive(Deserialize, TS)]
#[ts(export)]
pub struct LogFilter {
    pub show: Show,
    pub host: Option<String>,
    /// Empty for all agents.
    pub agents: Vec<String>,
    pub search: String,
}

impl LogFilter {
    /// `search` must be in small letters already.
    fn matches(&self, r: &LogRow) -> bool {
        use Outcome::*;
        let shown = match self.show {
            Show::All => true,
            Show::Allowed => matches!(r.outcome, Some(Allowed)),
            Show::Prompted => matches!(r.outcome, Some(Waiting | YouAllowed)),
            Show::Refused => matches!(r.outcome, Some(Refused | YouRefused | NoAnswer)),
        };
        shown
            && self.host.as_ref().is_none_or(|h| *h == r.host)
            && (self.agents.is_empty() || self.agents.contains(&r.agent))
            && (self.search.is_empty() || r.text.to_lowercase().contains(&self.search))
    }
}

/// "Claude Code 2.1.0" as "Claude Code", so an update does not make it another agent.
fn agent_name(label: &str) -> String {
    let label = plain(label);
    match label.rsplit_once(' ') {
        Some((name, version)) if version.starts_with(|c: char| c.is_ascii_digit()) => name.to_string(),
        _ => label,
    }
}

fn shorten(text: &str) -> String {
    let text = plain(text);
    match text.char_indices().nth(LONGEST) {
        Some((i, _)) => format!("{}…", &text[..i]),
        None => text,
    }
}

fn reason(profile: &str, rule: Option<&str>, command: bool) -> String {
    match rule {
        Some(rule) => format!("Rule: {}", plain(rule)),
        None if profile.is_empty() => String::new(),
        None if command => format!("{}: no rule matches", plain(profile)),
        None => format!("{} profile", plain(profile)),
    }
}

/// A line of the log file: something that happened, or how it ended (`result`).
#[derive(Deserialize)]
#[serde(default)]
#[derive(Default)]
struct Line {
    ts: String,
    id: u64,
    who: String,
    session: u32,
    /// Name of the session at that time.
    place: String,
    event: String,
    result: Option<String>,
    decided: Option<Decided>,
}

/// The log file as rows. Only what was added since the last look is read again.
#[derive(Default)]
struct Log {
    rows: Vec<LogRow>,
    /// Newest row of every log id. Ids start over when termshare does.
    by_id: HashMap<u64, usize>,
    read: u64,
    head: Vec<u8>,
}

#[derive(Default)]
pub struct History(Mutex<Log>);

impl Log {
    fn refresh(&mut self, path: &Path) {
        let mut head = vec![];
        let Ok(mut f) = File::open(path) else { return };
        let _ = (&mut f).take(1024).read_to_end(&mut head);
        // A full file is moved aside and a new one begins. Its first lines tell them apart.
        if self.read == 0 || !head.starts_with(&self.head) {
            *self = Log::default();
            self.add(&std::fs::read(path.with_file_name("audit.1.jsonl")).unwrap_or_default());
        }
        self.head = head;
        let mut new = vec![];
        if f.seek(SeekFrom::Start(self.read)).is_ok() && f.read_to_end(&mut new).is_ok() {
            // The last line may still be on its way.
            let whole = new.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1);
            self.add(&new[..whole]);
            self.read += whole as u64;
        }
    }

    fn add(&mut self, data: &[u8]) {
        for line in data.split(|b| *b == b'\n').filter_map(|l| serde_json::from_slice::<Line>(l).ok()) {
            match &line.result {
                Some(result) => {
                    if let Some(row) = self.by_id.get(&line.id).and_then(|i| self.rows.get_mut(*i)) {
                        end(row, result);
                    }
                }
                None => {
                    if let Some(mut row) = row(&line) {
                        row.id = self.rows.len() as u32;
                        self.by_id.insert(line.id, self.rows.len());
                        self.rows.push(row);
                    }
                }
            }
        }
    }
}

/// Note how a command ended. Logs of older versions say here that it was refused.
fn end(row: &mut LogRow, result: &str) {
    if let Some(rule) = result.strip_prefix("not allowed") {
        if row.why.is_empty() {
            row.why = rule.strip_prefix(": ").map(|r| format!("Rule: {}", plain(r))).unwrap_or_default();
        }
        row.outcome = Some(Outcome::Refused);
        return;
    }
    let ended = match result {
        "exit 0" => "finished".to_string(),
        "exit ?" => "ended".into(),
        "timed out" => "took too long".into(),
        "stopped by user" => "you stopped it".into(),
        // Followed by the real end.
        "waiting for you to press Enter" => return,
        r => r.strip_prefix("exit ").map_or_else(|| plain(r), |code| format!("ended with code {code}")),
    };
    row.why = if row.why.is_empty() { crate::timeline::capitalise(&ended) } else { format!("{}, {ended}", row.why) };
}

fn row(l: &Line) -> Option<LogRow> {
    // The command that follows such a line says that you allowed it.
    if l.session != 0 && l.who == "you" && (l.event.starts_with("you allowed ") || l.event.starts_with("you changed ")) {
        return None;
    }
    let at = chrono::DateTime::parse_from_rfc3339(&l.ts).ok()?.timestamp_millis();
    let host = if l.session == 0 { String::new() } else if l.place.is_empty() { format!("Session {}", l.session) } else { plain(&l.place) };
    let mut agent = if matches!(l.who.as_str(), "you" | "system") { String::new() } else { agent_name(&l.who) };
    let asked = [("you allowed ", Outcome::YouAllowed), ("you denied ", Outcome::YouRefused), ("no answer to ", Outcome::NoAnswer)];
    let (mut text, mut outcome, mut why) = (l.event.as_str(), None, String::new());
    let command = l.event.strip_prefix("$ ");
    if let Some(cmd) = command {
        (text, outcome) = (cmd, Some(Outcome::Allowed));
    } else if let Some((rest, o)) = asked.iter().find_map(|(p, o)| l.event.strip_prefix(p).map(|t| (t, *o))) {
        (text, outcome) = (rest, Some(o));
    }
    if let Some(d) = &l.decided {
        why = reason(&d.profile, d.rule.as_deref(), command.is_some());
        agent = agent_name(&d.agent);
        outcome = outcome.filter(|o| matches!(o, Outcome::NoAnswer)).or(Some(match (d.allowed, d.by_user) {
            (true, false) => Outcome::Allowed,
            (true, true) => Outcome::YouAllowed,
            (false, false) => Outcome::Refused,
            (false, true) => Outcome::YouRefused,
        }));
    }
    let text = match text.strip_prefix("input: ") {
        Some(keys) => format!("Typed {}", shorten(keys)),
        None if outcome.is_some() => shorten(text),
        None => crate::timeline::capitalise(&shorten(text)),
    };
    Some(LogRow { id: 0, at, host, agent, text, outcome, why })
}

fn waiting(hub: &Hub) -> Vec<LogRow> {
    let names: HashMap<u32, String> = hub.sessions().iter().map(|s| (s.id, s.name())).collect();
    let pending = hub.pending.lock().unwrap_or_else(|e| e.into_inner());
    let one = |p: &crate::hub::Pending| LogRow {
        id: p.id,
        at: epoch_ms(p.since) as i64,
        host: p.session.and_then(|s| names.get(&s)).map(|n| plain(n)).unwrap_or_default(),
        agent: agent_name(&p.agent),
        text: shorten(&p.what),
        outcome: Some(Outcome::Waiting),
        why: p.ruling.as_ref().map(|r| reason(&r.profile, r.rule.as_deref(), p.editable)).unwrap_or_default(),
    };
    pending.iter().rev().map(one).collect()
}

/// Different values, in the order they show up.
fn distinct<'a>(values: impl Iterator<Item = &'a String>, most: usize) -> Vec<String> {
    let mut out: Vec<&String> = vec![];
    for v in values.filter(|v| !v.is_empty()) {
        if out.len() < most && !out.contains(&v) {
            out.push(v);
        }
    }
    out.into_iter().cloned().collect()
}

#[tauri::command(async)]
pub fn activity(hub: Hubs, history: State<History>, mut filter: LogFilter, before: Option<u32>, limit: u32) -> LogPage {
    filter.search = filter.search.to_lowercase();
    let first = before.is_none();
    let waiting: Vec<_> = if first { waiting(&hub) } else { vec![] };
    let mut log = history.0.lock().unwrap_or_else(|e| e.into_inner());
    log.refresh(&audit_path());
    let end = before.map_or(log.rows.len(), |b| (b as usize).min(log.rows.len()));
    let mut found = log.rows[..end].iter().rev().filter(|r| filter.matches(r));
    let rows: Vec<LogRow> = found.by_ref().take(limit.clamp(1, 5000) as usize).cloned().collect();
    let next = found.next().map(|r| r.id + 1);
    let all = || waiting.iter().chain(log.rows.iter().rev());
    LogPage { next, hosts: distinct(all().map(|r| &r.host), 50), agents: distinct(all().map(|r| &r.agent), 12), waiting: waiting.iter().filter(|r| filter.matches(r)).cloned().collect(), rows }
}

/// Commands that ran, in order, as text other people can follow.
fn runbook(rows: &[&LogRow]) -> String {
    let day = |at: i64| chrono::DateTime::from_timestamp_millis(at).unwrap_or_default().with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M").to_string();
    let mut out = String::from("# Runbook\n\nCommands that agents ran, from oldest to newest.\n");
    let mut host = None;
    for r in rows {
        if host != Some(&r.host) {
            host = Some(&r.host);
            out.push_str(&format!("\n## {}\n", r.host));
        }
        // The command cannot close a fence that is longer than every run of backticks in it.
        let fence = "`".repeat(r.text.split(|c| c != '`').map(str::len).max().unwrap_or(0).max(2) + 1);
        out.push_str(&format!("\n{}, {}{}{}\n\n{fence}\n{}\n{fence}\n", day(r.at), r.agent, if r.why.is_empty() { "" } else { ". " }, r.why, r.text));
    }
    out
}

/// Save the commands that match the filter as a file. Returns where it is.
#[tauri::command(async)]
pub fn export_runbook(app: tauri::AppHandle, history: State<History>, mut filter: LogFilter) -> Result<String> {
    filter.search = filter.search.to_lowercase();
    let text = {
        let mut log = history.0.lock().unwrap_or_else(|e| e.into_inner());
        log.refresh(&audit_path());
        let ran = |r: &&LogRow| !r.agent.is_empty() && !r.host.is_empty() && matches!(r.outcome, Some(Outcome::Allowed | Outcome::YouAllowed)) && filter.matches(r);
        let rows: Vec<&LogRow> = log.rows.iter().filter(ran).collect();
        if rows.is_empty() {
            return Err("There are no commands to export.".into());
        }
        runbook(&rows)
    };
    // Separate instances keep to their own folder.
    let dir = if std::env::var("TERMSHARE_DATA").is_ok() { crate::settings::data_dir() } else { app.path().document_dir().unwrap_or_else(|_| crate::settings::data_dir()) };
    let path = dir.join(format!("termshare-runbook-{}.md", chrono::Local::now().format("%Y%m%d-%H%M%S")));
    std::fs::write(&path, text).map_err(|e| format!("The runbook was not saved: {e}"))?;
    Ok(path.display().to_string())
}

// ---------- recordings ----------

#[tauri::command(async)]
pub fn list_recordings() -> Vec<Recording> {
    recordings::list(&recordings_dir())
}

/// The start of a recording file, up to a whole line.
#[tauri::command(async)]
pub fn read_recording(file: String) -> Result<tauri::ipc::Response> {
    let gone = || "This recording is no longer there.".to_string();
    let mut data = vec![];
    File::open(recordings::path_of(&file).ok_or_else(gone)?).map_err(|_| gone())?.take(PLAYED).read_to_end(&mut data).map_err(|e| format!("Could not read the recording: {e}"))?;
    data.truncate(data.iter().rposition(|b| *b == b'\n').map_or(0, |i| i + 1));
    Ok(tauri::ipc::Response::new(data))
}

#[tauri::command(async)]
pub fn recordings_folder() -> String {
    recordings_dir().display().to_string()
}

#[tauri::command(async)]
pub fn open_recordings() -> Result<()> {
    let dir = recordings_dir();
    let _ = std::fs::create_dir_all(&dir);
    tauri_plugin_opener::open_path(dir, None::<&str>).map_err(|e| format!("Could not open the folder: {e}"))
}

/// How many recordings would be deleted at once with this setting.
#[tauri::command(async)]
pub fn old_recordings(hub: Hubs, days: u32) -> u32 {
    recordings::old(&recordings_dir(), days, &hub.recording_now()).len() as u32
}

/// Keep recordings this many days. `None` keeps them for good.
#[tauri::command(async)]
pub fn keep_recordings(hub: Hubs, days: Option<u32>) -> Result<()> {
    if days.is_some_and(|d| !(1..=3650).contains(&d)) {
        return Err("Pick between 1 and 3650 days.".into());
    }
    hub.update_settings(|s| s.keep_recordings_days = days);
    recordings::clean_up(&hub);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(v: serde_json::Value) -> String {
        let mut all = serde_json::json!({ "ts": "2027-01-02T03:04:05+00:00", "who": "Claude Code 2.1", "session": 1, "place": "web-01" });
        all.as_object_mut().unwrap().extend(v.as_object().unwrap().clone());
        format!("{all}\n")
    }
    fn decided(allowed: bool, by_user: bool, rule: Option<&str>) -> serde_json::Value {
        serde_json::to_value(Decided { allowed, by_user, profile: "Read-only".into(), rule: rule.map(String::from), agent: "Claude Code 2.1".into() }).unwrap()
    }
    fn all() -> LogFilter {
        LogFilter { show: Show::All, host: None, agents: vec![], search: String::new() }
    }

    #[test]
    fn lines_become_rows_with_their_decision() {
        let mut log = Log::default();
        let text = [
            line(serde_json::json!({ "id": 1, "event": "$ free -m", "decided": decided(true, false, Some("free *")) })),
            line(serde_json::json!({ "id": 1, "result": "exit 0" })),
            line(serde_json::json!({ "id": 2, "who": "you", "event": "you allowed sudo id" })),
            line(serde_json::json!({ "id": 3, "event": "$ sudo id", "decided": decided(true, true, None) })),
            line(serde_json::json!({ "id": 3, "result": "exit 1" })),
            line(serde_json::json!({ "id": 4, "who": "you", "event": "you denied rm x", "decided": decided(false, true, Some("rm *")) })),
            line(serde_json::json!({ "id": 5, "event": "$ old", "place": "" })),
            line(serde_json::json!({ "id": 5, "result": "not allowed: old *" })),
            line(serde_json::json!({ "id": 6, "who": "you", "session": 0, "event": "paused AI\u{1b}[2J \u{202e}access" })),
            "{broken\n".into(),
        ];
        log.add(text.concat().as_bytes());
        let got: Vec<_> = log.rows.iter().map(|r| (r.text.as_str(), r.outcome, r.why.as_str(), r.host.as_str(), r.agent.as_str())).collect();
        use Outcome::*;
        assert_eq!(
            got,
            [
                ("free -m", Some(Allowed), "Rule: free *, finished", "web-01", "Claude Code"),
                ("sudo id", Some(YouAllowed), "Read-only: no rule matches, ended with code 1", "web-01", "Claude Code"),
                ("rm x", Some(YouRefused), "Rule: rm *", "web-01", "Claude Code"),
                ("old", Some(Refused), "Rule: old *", "Session 1", "Claude Code"),
                ("Paused AI[2J access", None, "", "", ""),
            ]
        );
        let count = |f: LogFilter| log.rows.iter().filter(|r| f.matches(r)).count();
        assert_eq!(count(LogFilter { show: Show::Refused, ..all() }), 2);
        assert_eq!(count(LogFilter { search: "sudo".into(), ..all() }), 1);
        assert_eq!(count(LogFilter { agents: vec!["Claude Code".into()], host: Some("web-01".into()), ..all() }), 3);
    }

    #[test]
    fn ids_of_an_earlier_run_do_not_mix() {
        let mut log = Log::default();
        for end in ["exit 0", "exit 2"] {
            log.add((line(serde_json::json!({ "id": 1, "event": "$ x" })) + &line(serde_json::json!({ "id": 1, "result": end }))).as_bytes());
        }
        assert_eq!(log.rows.iter().map(|r| r.why.as_str()).collect::<Vec<_>>(), ["Finished", "Ended with code 2"]);
    }

    #[test]
    fn only_new_lines_are_read_and_a_moved_file_is_noticed() {
        let dir = crate::settings::data_dir().join("history");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("audit.jsonl");
        let mut log = Log::default();
        let one = |n: u32| line(serde_json::json!({ "id": n, "event": format!("$ cmd {n}") }));
        std::fs::write(&path, one(1) + &one(2)[..20]).unwrap();
        log.refresh(&path);
        assert_eq!(log.rows.len(), 1, "half a line waits");
        std::fs::write(&path, one(1) + &one(2)).unwrap();
        log.refresh(&path);
        assert_eq!(log.rows.len(), 2);
        std::fs::rename(&path, dir.join("audit.1.jsonl")).unwrap();
        std::fs::write(&path, one(3) + &one(4) + &one(5)).unwrap();
        log.refresh(&path);
        assert_eq!(log.rows.iter().map(|r| r.text.as_str()).collect::<Vec<_>>(), ["cmd 1", "cmd 2", "cmd 3", "cmd 4", "cmd 5"]);
    }

    #[test]
    fn commands_cannot_break_out_of_the_runbook() {
        let r = LogRow { id: 0, at: 0, host: "web-01".into(), agent: "Codex".into(), text: "echo ```\n# hi".into(), outcome: None, why: String::new() };
        let md = runbook(&[&r]);
        assert!(md.contains("## web-01\n") && md.contains("````\necho ```\n# hi\n````\n"), "{md}");
    }
}
