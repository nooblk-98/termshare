//! Permission profiles: ordered command rules that decide what an agent may run.
//!
//! A profile is a list of patterns (`sudo *`, `cat *.env`), each allowing, prompting
//! for, or refusing a command, plus an answer for everything else. A line with
//! several commands is split, every part is checked, and the strictest answer wins.
//! This decides when to ask the human. It is not a sandbox.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

type Result<T, E = String> = std::result::Result<T, E>;

#[derive(Serialize, Deserialize, ts_rs::TS, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
pub enum Verdict {
    // Ordered from loosest to strictest, so `max` picks the strictest.
    Allow,
    Prompt,
    Deny,
}

impl Verdict {
    pub fn label(self) -> &'static str {
        match self {
            Verdict::Allow => "Allow",
            Verdict::Prompt => "Prompt",
            Verdict::Deny => "Not allowed",
        }
    }

    fn from_label(text: &str) -> Option<Verdict> {
        [Verdict::Allow, Verdict::Prompt, Verdict::Deny].into_iter().find(|v| v.label().eq_ignore_ascii_case(text.trim()))
    }
}

/// Agents a rule can be limited to. Anything else counts as `OTHER_AGENTS`.
pub const KNOWN_AGENTS: [&str; 3] = ["Claude Code", "Codex", "OpenCode"];
pub const OTHER_AGENTS: &str = "Other agents";

/// Map the name an MCP client reports ("claude-code", "codex-mcp-client") to the
/// name used in rules.
pub fn agent_family(client: &str) -> &'static str {
    let n: String = client.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
    if n.contains("claude") {
        KNOWN_AGENTS[0]
    } else if n.contains("opencode") {
        KNOWN_AGENTS[2]
    } else if n.contains("codex") {
        KNOWN_AGENTS[1]
    } else {
        OTHER_AGENTS
    }
}

#[derive(Serialize, Deserialize, ts_rs::TS, Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub pattern: String,
    pub verdict: Verdict,
    /// Agents this rule is for. Empty = all.
    #[serde(default)]
    pub agents: Vec<String>,
}

impl Rule {
    pub fn new(pattern: &str, verdict: Verdict) -> Rule {
        Rule { pattern: pattern.into(), verdict, agents: vec![] }
    }

    pub fn is_for(&self, agent: &str) -> bool {
        self.agents.is_empty() || self.agents.iter().any(|a| a == agent)
    }
}

/// Actions that are not commands.
#[derive(Serialize, Deserialize, ts_rs::TS, Clone, Copy, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct Actions {
    pub open_connection: Verdict,
    pub close_session: Verdict,
    pub answer_program: Verdict,
    pub earlier_output: Verdict,
}

impl Default for Actions {
    fn default() -> Self {
        Actions {
            open_connection: Verdict::Prompt,
            close_session: Verdict::Prompt,
            answer_program: Verdict::Prompt,
            earlier_output: Verdict::Allow,
        }
    }
}

#[derive(Serialize, Deserialize, ts_rs::TS, Clone, Debug, PartialEq, Eq)]
#[serde(default)]
pub struct Profile {
    pub name: String,
    pub description: String,
    pub rules: Vec<Rule>,
    /// When rules conflict: false = the first match decides, true = the strictest match does.
    pub strictest: bool,
    pub everything_else: Verdict,
    pub actions: Actions,
    /// Commands known to only read (`ls`, `df`, ...) run even when no rule matches.
    pub allow_known_reads: bool,
    /// The agent only types; the human presses Enter.
    pub hand_off: bool,
}

impl Default for Profile {
    fn default() -> Self {
        Profile {
            name: String::new(),
            description: String::new(),
            rules: vec![],
            strictest: false,
            everything_else: Verdict::Prompt,
            actions: Actions::default(),
            allow_known_reads: false,
            hand_off: false,
        }
    }
}

pub const PRIVATE: &str = "Private";
pub const READ_ONLY: &str = "Read-only";
pub const HAND_OFF: &str = "Hand-off";
pub const AUTO: &str = "Auto";
pub const UNRESTRICTED: &str = "Unrestricted";
pub const BUILT_IN: [&str; 5] = [PRIVATE, READ_ONLY, HAND_OFF, AUTO, UNRESTRICTED];

pub fn is_built_in(name: &str) -> bool {
    BUILT_IN.contains(&name)
}

/// The five profiles that always exist and cannot be edited.
pub fn built_in(name: &str) -> Option<Profile> {
    use Verdict::*;
    let all = |v| Actions { open_connection: v, close_session: v, answer_program: v, earlier_output: v };
    let base = Profile { name: name.to_string(), ..Default::default() };
    Some(match name {
        PRIVATE => Profile {
            description: "Agents cannot see this session.".into(),
            everything_else: Deny,
            actions: all(Deny),
            ..base
        },
        READ_ONLY => Profile {
            description: "Agents look around but change nothing.".into(),
            rules: vec![Rule::new("cat *.env", Deny)],
            everything_else: Deny,
            allow_known_reads: true,
            actions: Actions { answer_program: Deny, ..Default::default() },
            ..base
        },
        HAND_OFF => Profile {
            description: "Agents type the command. You press Enter.".into(),
            rules: vec![Rule::new("rm -rf *", Deny)],
            everything_else: Prompt,
            hand_off: true,
            ..base
        },
        AUTO => Profile {
            description: "Commands run without asking. Closing the session still asks.".into(),
            everything_else: Allow,
            actions: Actions { answer_program: Allow, ..Default::default() },
            ..base
        },
        UNRESTRICTED => Profile {
            description: "Nothing asks, closing the session included.".into(),
            everything_else: Allow,
            actions: all(Allow),
            ..base
        },
        _ => return None,
    })
}

/// Editable profiles a new installation starts with.
pub fn starter() -> Vec<Profile> {
    use Verdict::*;
    let r = Rule::new;
    vec![
        Profile {
            name: "Production".into(),
            description: "Reads freely, prompts for sudo and writes.".into(),
            rules: vec![
                r("cat *.env", Deny),
                r("sudo rm *", Deny),
                r("rm *", Deny),
                r("shutdown *", Deny),
                r("sudo systemctl stop *", Deny),
                r("sudo *", Prompt),
                r("systemctl status *", Allow),
                r("cat *", Allow),
                r("ls *", Allow),
                r("tail *", Allow),
                r("df *", Allow),
                r("free *", Allow),
            ],
            actions: Actions { earlier_output: Deny, ..Default::default() },
            ..Default::default()
        },
        Profile {
            name: "Staging deploy".into(),
            description: "Runs Git and Docker, prompts for sudo.".into(),
            rules: vec![
                r("docker volume rm *", Deny),
                r("rm *", Deny),
                r("npm run migrate*", Prompt),
                r("sudo *", Prompt),
                r("docker compose *", Allow),
                r("git *", Allow),
                r("cat *", Allow),
                r("ls *", Allow),
            ],
            ..Default::default()
        },
    ]
}

/// A built-in or saved profile. Unknown names fall back to Private, so a deleted
/// profile can never widen access.
pub fn resolve(saved: &[Profile], name: &str) -> Profile {
    built_in(name)
        .or_else(|| saved.iter().find(|p| p.name == name).cloned())
        .or_else(|| built_in(PRIVATE))
        .unwrap_or_default()
}

/// Every profile name: built-in ones around the user's own, from least to most access.
pub fn names(saved: &[Profile]) -> Vec<String> {
    let own = saved.iter().map(|p| p.name.clone()).filter(|n| !is_built_in(n));
    let fixed = |list: &[&str]| list.iter().map(|n| n.to_string()).collect::<Vec<_>>();
    fixed(&BUILT_IN[..3]).into_iter().chain(own).chain(fixed(&BUILT_IN[3..])).collect()
}

/// Every rule is compared with every other one, so lists stay at a size that is quick to check.
const MAX_RULES: usize = 200;
const MAX_PATTERN: usize = 300;
const MAX_NAME: usize = 40;

/// A name for a profile of the user that no other profile has. `own` is the name it has now.
pub fn check_name(saved: &[Profile], name: &str, own: Option<&str>) -> Result<String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return Err("Give the profile a name.".into());
    }
    if name.chars().count() > MAX_NAME || name.contains(char::is_control) {
        return Err(format!("A profile name has at most {MAX_NAME} letters."));
    }
    let same = |n: &str| Some(n) != own && n.to_lowercase() == name.to_lowercase();
    if names(saved).iter().any(|n| same(n)) {
        return Err(format!("There already is a profile named \"{name}\"."));
    }
    Ok(name)
}

/// `name`, or `name 2`, `name 3`, ... if it is taken or too long.
pub fn free_name(saved: &[Profile], name: &str) -> String {
    let base: String = name.chars().filter(|c| !c.is_control()).take(MAX_NAME - 4).collect();
    let base = if base.trim().is_empty() { "Imported" } else { base.trim() };
    let more = (2..1000).map(|n| format!("{base} {n}"));
    std::iter::once(name.to_string()).chain(more).find_map(|n| check_name(saved, &n, None).ok()).unwrap_or_default()
}

/// Rules as they are saved: spaces tidied, and "every agent" written one way only.
pub fn checked(mut p: Profile) -> Result<Profile> {
    p.description = p.description.split_whitespace().collect::<Vec<_>>().join(" ");
    if p.description.chars().count() > 200 {
        return Err("The description is too long.".into());
    }
    if p.rules.len() > MAX_RULES {
        return Err(format!("A profile has at most {MAX_RULES} rules."));
    }
    for r in &mut p.rules {
        if r.pattern.trim().contains(char::is_control) {
            return Err("A rule is for one line of text.".into());
        }
        r.pattern = r.pattern.split_whitespace().collect::<Vec<_>>().join(" ");
        if r.pattern.is_empty() {
            return Err("Type a command for the rule.".into());
        }
        if r.pattern.chars().count() > MAX_PATTERN {
            return Err(format!("A command in a rule has at most {MAX_PATTERN} letters."));
        }
        let all = || KNOWN_AGENTS.into_iter().chain([OTHER_AGENTS]);
        if let Some(a) = r.agents.iter().find(|a| all().all(|k| k != a.as_str())) {
            return Err(format!("\"{a}\" is not an agent a rule can be for. Use {}.", all().collect::<Vec<_>>().join(", ")));
        }
        let picked: Vec<String> = all().filter(|k| r.agents.iter().any(|a| a == k)).map(String::from).collect();
        r.agents = if picked.len() == all().count() { vec![] } else { picked };
    }
    Ok(p)
}

/// Simple glob: `*` matches any text. `ls *` also matches a bare `ls`.
pub fn pattern_matches(pattern: &str, cmd: &str) -> bool {
    let norm = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
    let (p, c) = (norm(pattern), norm(cmd));
    if p.strip_suffix(" *").is_some_and(|bare| bare == c) {
        return true;
    }
    glob(p.as_bytes(), c.as_bytes())
}

fn glob(p: &[u8], s: &[u8]) -> bool {
    let (mut i, mut j) = (0, 0);
    let mut back: Option<(usize, usize)> = None;
    while j < s.len() {
        if i < p.len() && p[i] == b'*' {
            back = Some((i, j));
            i += 1;
        } else if i < p.len() && p[i] == s[j] {
            i += 1;
            j += 1;
        } else if let Some((bi, bj)) = back {
            back = Some((bi, bj + 1));
            i = bi + 1;
            j = bj + 1;
        } else {
            return false;
        }
    }
    p[i..].iter().all(|c| *c == b'*')
}

/// True when some command could match both patterns.
pub fn patterns_meet(a: &str, b: &str) -> bool {
    let (a, b) = (a.as_bytes(), b.as_bytes());
    // reach[j]: a[..i] and b[..j] can describe the same text
    let mut reach = vec![false; b.len() + 1];
    reach[0] = true;
    for j in 0..b.len() {
        reach[j + 1] = reach[j] && b[j] == b'*';
    }
    for &x in a {
        let mut next = vec![false; b.len() + 1];
        next[0] = reach[0] && x == b'*';
        for j in 0..b.len() {
            next[j + 1] = if x == b'*' || b[j] == b'*' { reach[j + 1] || next[j] } else { reach[j] && x == b[j] };
            if b[j] == b'*' && x != b'*' {
                next[j + 1] |= reach[j + 1];
            }
        }
        reach = next;
    }
    reach[b.len()]
}

/// What to know about a rule in the editor.
#[derive(Serialize, ts_rs::TS, Clone, Debug, PartialEq, Eq)]
#[ts(export)]
pub struct Hint {
    /// The rule that always decides before this one, which is then never used.
    pub dead: Option<usize>,
    /// It holds several commands. Those are checked one by one, so it never matches.
    pub several: bool,
    /// Rules with another answer that lose to this one.
    pub beats: Vec<usize>,
}

/// How one part of a command line was judged.
#[derive(Serialize, ts_rs::TS, Clone, Debug, PartialEq, Eq)]
#[ts(export)]
pub struct Part {
    pub cmd: String,
    pub verdict: Verdict,
    /// Index of the rule that decided, or `None` when none matched.
    pub rule: Option<usize>,
    /// Other matching rules with a different answer that lost.
    pub beaten: Vec<usize>,
}

#[derive(Serialize, ts_rs::TS, Clone, Debug, PartialEq, Eq)]
#[ts(export)]
pub struct Judgement {
    pub verdict: Verdict,
    pub parts: Vec<Part>,
}

impl Judgement {
    /// The part that decided the whole line.
    pub fn deciding(&self) -> Option<&Part> {
        self.parts.iter().find(|p| p.verdict == self.verdict)
    }
}

impl Profile {
    /// What agents may do, need to ask for, and may not do, each in a few words.
    pub fn summary(&self) -> [String; 3] {
        let fixed = |a: &str, b: &str, c: &str| [a.to_string(), b.to_string(), c.to_string()];
        match self.name.as_str() {
            PRIVATE => return fixed("Nothing", "Nothing", "Everything"),
            READ_ONLY => return fixed("Commands that only read", "Nothing", "Everything else"),
            HAND_OFF => return fixed("Typing only", "Every Enter", "Deleting with rm -rf"),
            AUTO => return fixed("Every command", "Closing the session", "Nothing"),
            UNRESTRICTED => return fixed("Everything", "Nothing", "Nothing"),
            _ => {}
        }
        [Verdict::Allow, Verdict::Prompt, Verdict::Deny].map(|v| {
            let mut all: Vec<&str> = vec![];
            for r in self.rules.iter().filter(|r| r.verdict == v) {
                let p = r.pattern.trim_end_matches(['*', ' ']);
                if !p.is_empty() && !all.contains(&p) {
                    all.push(p);
                }
            }
            let more = all.len().saturating_sub(4);
            let mut text = all.iter().take(4).copied().collect::<Vec<_>>().join(", ");
            if more > 0 {
                text += &format!(" and {more} more");
            }
            match (self.everything_else == v, text.is_empty()) {
                (true, true) => "Everything else".to_string(),
                (true, false) => text + ", and everything else",
                (false, true) => "Nothing".to_string(),
                (false, false) => text,
            }
        })
    }

    /// Judge a whole command line for `agent` (a name from `agent_family`).
    pub fn judge(&self, line: &str, agent: &str) -> Judgement {
        let parts: Vec<Part> = split_commands(line).into_iter().map(|c| self.judge_part(&c, agent)).collect();
        let verdict = parts.iter().map(|p| p.verdict).max().unwrap_or(self.everything_else);
        Judgement { verdict, parts }
    }

    fn judge_part(&self, part: &Command, agent: &str) -> Part {
        let cmd = part.text.as_str();
        // Writing to a file is not "reading": an Allow for `cat *` must not cover `cat a > b`.
        // It still counts when the rule itself spells out the redirect.
        let hits: Vec<usize> = (0..self.rules.len())
            .filter(|i| {
                let r = &self.rules[*i];
                let widens = part.writes_file && r.verdict < self.everything_else && !r.pattern.contains('>');
                r.is_for(agent) && !widens && pattern_matches(&r.pattern, cmd)
            })
            .collect();
        let winner = if self.strictest {
            hits.iter().copied().max_by_key(|i| (self.rules[*i].verdict, std::cmp::Reverse(*i)))
        } else {
            hits.first().copied()
        };
        let verdict = match winner {
            Some(i) => self.rules[i].verdict,
            None if self.allow_known_reads && !part.writes_file && crate::safety::classify(cmd) == crate::safety::Class::ReadOnly => {
                Verdict::Allow
            }
            None => self.everything_else,
        };
        let beaten = hits.into_iter().filter(|i| Some(*i) != winner && self.rules[*i].verdict != verdict).collect();
        Part { cmd: cmd.to_string(), verdict, rule: winner, beaten }
    }

    /// For the rule editor: one hint for each rule.
    pub fn hints(&self) -> Vec<Hint> {
        let dead: Vec<Option<usize>> = (0..self.rules.len()).map(|i| self.shadowed_by(i)).collect();
        let beats = |i: usize| self.conflicts(i).into_iter().filter(|o| self.wins(i, *o) && dead[*o] != Some(i)).collect();
        let several = |i: usize| split_commands(&self.rules[i].pattern).len() > 1;
        (0..self.rules.len()).map(|i| Hint { dead: dead[i], several: several(i), beats: beats(i) }).collect()
    }

    /// The earlier (or stricter) rule that makes rule `i` unreachable.
    fn shadowed_by(&self, i: usize) -> Option<usize> {
        let r = self.rules.get(i)?;
        self.conflicts(i).into_iter().find(|o| {
            let other = &self.rules[*o];
            let covers = other.agents.is_empty() || (!r.agents.is_empty() && r.agents.iter().all(|a| other.agents.contains(a)));
            // An Allow rule steps back when a file is written, so the later rule still counts.
            let steps_back = r.pattern.contains('>') && other.verdict < self.everything_else && !other.pattern.contains('>');
            self.wins(*o, i) && covers && !steps_back && pattern_matches(&other.pattern, &r.pattern)
        })
    }

    /// Rules that can match the same command as rule `i` and give another answer.
    fn conflicts(&self, i: usize) -> Vec<usize> {
        let Some(r) = self.rules.get(i) else { return vec![] };
        (0..self.rules.len())
            .filter(|o| {
                let other = &self.rules[*o];
                let share = r.agents.is_empty() || other.agents.is_empty() || r.agents.iter().any(|a| other.agents.contains(a));
                *o != i && other.verdict != r.verdict && share && patterns_meet(&other.pattern, &r.pattern)
            })
            .collect()
    }

    fn wins(&self, a: usize, b: usize) -> bool {
        if self.strictest { self.rules[a].verdict > self.rules[b].verdict } else { a < b }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Command {
    text: String,
    writes_file: bool,
}

/// Split a shell line into the commands it would run: separators outside quotes,
/// plus anything inside `$( )`, backticks and `( )`.
fn split_commands(line: &str) -> Vec<Command> {
    let mut out = vec![];
    split_into(line, &mut out, 0);
    out
}

fn split_into(line: &str, out: &mut Vec<Command>, depth: usize) {
    let c: Vec<char> = line.chars().collect();
    let mut cur = String::new();
    let mut nested: Vec<String> = vec![];
    let mut writes = false;
    let (mut single, mut double) = (false, false);
    let mut i = 0;
    let flush = |cur: &mut String, writes: &mut bool, out: &mut Vec<Command>| {
        let t = cur.trim();
        if !t.is_empty() {
            out.push(Command { text: t.to_string(), writes_file: *writes });
        }
        cur.clear();
        *writes = false;
    };
    while i < c.len() {
        let ch = c[i];
        let next = c.get(i + 1).copied();
        if single {
            single = ch != '\'';
            cur.push(ch);
            i += 1;
            continue;
        }
        match ch {
            '\\' => {
                cur.push(ch);
                if let Some(n) = next {
                    cur.push(n);
                }
                i += 2;
                continue;
            }
            '\'' if !double => single = true,
            '"' => double = !double,
            '`' => {
                let end = (i + 1..c.len()).find(|j| c[*j] == '`').unwrap_or(c.len());
                nested.push(c[i + 1..end].iter().collect());
                cur.extend(&c[i..(end + 1).min(c.len())]);
                i = end + 1;
                continue;
            }
            // `$( )` runs even inside double quotes; `<( )` and a bare `( )` only outside them.
            '(' if !double || i > 0 && c[i - 1] == '$' => {
                let end = closing(&c, i);
                nested.push(c[i + 1..end.min(c.len())].iter().collect());
                cur.extend(&c[i..(end + 1).min(c.len())]);
                i = end + 1;
                continue;
            }
            '>' if !double => {
                let rest: String = c[i + 1..].iter().collect();
                let target = rest.trim_start_matches(['>', '|']).trim_start();
                let harmless = target.starts_with('&') || target.starts_with("/dev/null") || target.starts_with("$null");
                writes |= !harmless;
                cur.push(ch);
                i += 1;
                // keep `>&1` and `>|` from reading as separators
                while i < c.len() && matches!(c[i], '>' | '&' | '|') {
                    cur.push(c[i]);
                    i += 1;
                }
                continue;
            }
            '&' if !double && next == Some('>') => {
                cur.push(ch);
                i += 1;
                continue;
            }
            ';' | '|' | '&' | '\n' | '\r' if !double => {
                flush(&mut cur, &mut writes, out);
                i += 1;
                continue;
            }
            _ => {}
        }
        cur.push(ch);
        i += 1;
    }
    flush(&mut cur, &mut writes, out);
    for n in nested {
        if depth < 8 {
            split_into(&n, out, depth + 1);
        } else if !n.trim().is_empty() {
            out.push(Command { text: n, writes_file: true });
        }
    }
}

/// Index of the `)` that closes the `(` at `open`, or the end of the text.
fn closing(c: &[char], open: usize) -> usize {
    let mut depth = 0usize;
    let (mut single, mut double) = (false, false);
    let mut i = open;
    while i < c.len() {
        match c[i] {
            '\\' if !single => i += 1,
            '\'' if !double => single = !single,
            '"' if !single => double = !double,
            '(' if !single && !double => depth += 1,
            ')' if !single && !double => {
                depth -= 1;
                if depth == 0 {
                    return i;
                }
            }
            _ => {}
        }
        i += 1;
    }
    c.len()
}

// ---------- export and import ----------

pub fn export_json(profiles: &[Profile]) -> String {
    // Structs, so the fields come out in the order a person reads them.
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Out<'a> {
        profile: &'a str,
        when_rules_conflict: &'static str,
        rules: Vec<Line<'a>>,
        everything_else: &'static str,
        other_actions: Others,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        allow_commands_that_only_read: bool,
        #[serde(skip_serializing_if = "std::ops::Not::not")]
        you_press_enter: bool,
    }
    #[derive(Serialize)]
    struct Line<'a> {
        priority: usize,
        command: &'a str,
        agents: Value,
        decision: &'static str,
    }
    #[derive(Serialize)]
    #[serde(rename_all = "camelCase")]
    struct Others {
        open_connection: &'static str,
        close_session: &'static str,
        answer_program: &'static str,
        earlier_output: &'static str,
    }
    let all: Vec<Out> = profiles
        .iter()
        .map(|p| Out {
            profile: &p.name,
            when_rules_conflict: if p.strictest { "strictest" } else { "highest-priority" },
            rules: (p.rules.iter().enumerate())
                .map(|(i, r)| {
                    let agents = if r.agents.is_empty() { json!("all") } else { json!(r.agents) };
                    Line { priority: i + 1, command: &r.pattern, agents, decision: r.verdict.label() }
                })
                .collect(),
            everything_else: p.everything_else.label(),
            other_actions: Others {
                open_connection: p.actions.open_connection.label(),
                close_session: p.actions.close_session.label(),
                answer_program: p.actions.answer_program.label(),
                earlier_output: p.actions.earlier_output.label(),
            },
            allow_commands_that_only_read: p.allow_known_reads,
            you_press_enter: p.hand_off,
        })
        .collect();
    let v = match all.as_slice() {
        [one] => serde_json::to_string_pretty(one),
        many => serde_json::to_string_pretty(many),
    };
    v.unwrap_or_default()
}

const CSV_HEAD: &str = "profile,priority,command,agents,decision";
/// Row that says how rules are weighed. Without it, a list made for "strictest" would allow more when read back.
const CONFLICT: &str = "conflict";

pub fn export_csv(profiles: &[Profile]) -> String {
    fn row(cells: [&str; 5]) -> String {
        let cell = |s: &str| if s.contains(['"', ',', '\n', '\r']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() };
        cells.map(cell).join(",")
    }
    let mut rows = vec![CSV_HEAD.to_string()];
    for p in profiles {
        if p.strictest {
            rows.push(row([&p.name, CONFLICT, "When rules conflict", "All", "Strictest"]));
        }
        for (i, r) in p.rules.iter().enumerate() {
            let who = if r.agents.is_empty() { "All".to_string() } else { r.agents.join("; ") };
            rows.push(row([&p.name, &(i + 1).to_string(), &r.pattern, &who, r.verdict.label()]));
        }
        rows.push(row([&p.name, "last", "Everything else", "All", p.everything_else.label()]));
    }
    rows.join("\n")
}

/// Read profiles from text made by `export_json` or `export_csv`. What the text does not
/// say gets the careful answer, so reading it back never allows more than it did.
pub fn import(text: &str) -> Result<Vec<Profile>> {
    let text = text.trim_start_matches('\u{feff}').trim();
    if text.is_empty() {
        return Err("There is nothing to import.".into());
    }
    let found = if text.starts_with(['{', '[']) { import_json(text)? } else { import_csv(text)? };
    if found.is_empty() {
        return Err("No profiles were found in this text.".into());
    }
    if found.len() > 50 {
        return Err("Import at most 50 profiles at once.".into());
    }
    found.into_iter().map(|p| checked(p.clone()).map_err(|e| format!("{}: {e}", p.name))).collect()
}

fn careful(name: &str) -> Profile {
    Profile { name: name.trim().to_string(), actions: Actions { earlier_output: Verdict::Deny, ..Default::default() }, ..Default::default() }
}

fn decision(text: Option<&str>, place: &str) -> Result<Verdict> {
    let text = text.unwrap_or("");
    Verdict::from_label(text).ok_or_else(|| format!("{place}: \"{text}\" is not a decision. Use Allow, Prompt or Not allowed."))
}

fn import_json(text: &str) -> Result<Vec<Profile>> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("This is not valid JSON: {e}"))?;
    let list = if let Value::Array(a) = v { a } else { vec![v] };
    list.iter().map(one_from_json).collect()
}

fn one_from_json(v: &Value) -> Result<Profile> {
    let name = v["profile"].as_str().ok_or("A profile has no name.")?;
    let mut p = careful(name);
    p.strictest = match &v["whenRulesConflict"] {
        Value::Null => false,
        x if x == "highest-priority" => false,
        x if x == "strictest" => true,
        x => return Err(format!("{name}: {x} is not a way to weigh rules.")),
    };
    let mut rules: Vec<(u64, Rule)> = vec![];
    for (i, r) in v["rules"].as_array().ok_or_else(|| format!("{name}: the rules are missing."))?.iter().enumerate() {
        let place = format!("{name}, rule {}", i + 1);
        let pattern = r["command"].as_str().ok_or_else(|| format!("{place}: the command is missing."))?;
        let agents = match &r["agents"] {
            Value::Null => vec![],
            Value::String(s) if s.eq_ignore_ascii_case("all") => vec![],
            Value::Array(a) if !a.is_empty() && a.iter().all(Value::is_string) => a.iter().filter_map(|x| x.as_str().map(String::from)).collect(),
            _ => return Err(format!("{place}: say \"all\" or a list of agents.")),
        };
        let verdict = decision(r["decision"].as_str(), &place)?;
        rules.push((r["priority"].as_u64().unwrap_or(i as u64 + 1), Rule { pattern: pattern.into(), verdict, agents }));
    }
    rules.sort_by_key(|(at, _)| *at);
    p.rules = rules.into_iter().map(|(_, r)| r).collect();
    p.everything_else = decision(v["everythingElse"].as_str(), &format!("{name}, everything else"))?;
    let a = &mut p.actions;
    for (key, slot) in [
        ("openConnection", &mut a.open_connection),
        ("closeSession", &mut a.close_session),
        ("answerProgram", &mut a.answer_program),
        ("earlierOutput", &mut a.earlier_output),
    ] {
        if let Some(x) = v["otherActions"].get(key) {
            *slot = decision(x.as_str(), &format!("{name}, {key}"))?;
        }
    }
    p.allow_known_reads = v["allowCommandsThatOnlyRead"] == true;
    p.hand_off = v["youPressEnter"] == true;
    Ok(p)
}

fn import_csv(text: &str) -> Result<Vec<Profile>> {
    let mut rows = csv_rows(text).into_iter();
    let head: Vec<String> = rows.next().unwrap_or_default().iter().map(|h| h.trim().to_lowercase()).collect();
    if head != CSV_HEAD.split(',').collect::<Vec<_>>() {
        return Err(format!("This is not a list of rules. The first line must be: {CSV_HEAD}"));
    }
    // For each profile: its rules with their priority, and whether the last row was there.
    struct Read {
        profile: Profile,
        rules: Vec<(u64, Rule)>,
        ended: bool,
    }
    let mut out: Vec<Read> = vec![];
    for (i, row) in rows.enumerate() {
        let place = format!("Row {}", i + 2);
        let [name, priority, command, agents, answer] = row.as_slice() else { return Err(format!("{place}: 5 values are needed.")) };
        let at = out.iter().position(|r| r.profile.name == name.trim()).unwrap_or_else(|| {
            out.push(Read { profile: careful(name), rules: vec![], ended: false });
            out.len() - 1
        });
        let Read { profile: p, rules, ended } = &mut out[at];
        match priority.trim() {
            "last" => {
                p.everything_else = decision(Some(answer), &place)?;
                *ended = true;
            }
            CONFLICT => p.strictest = answer.trim().eq_ignore_ascii_case("strictest"),
            n => {
                let n: u64 = n.parse().map_err(|_| format!("{place}: the priority must be a number."))?;
                let all = agents.trim().eq_ignore_ascii_case("all");
                let agents: Vec<String> = if all { vec![] } else { agents.split(';').map(|a| a.trim().to_string()).collect() };
                rules.push((n, Rule { pattern: command.clone(), verdict: decision(Some(answer), &place)?, agents }));
            }
        }
    }
    out.into_iter()
        .map(|Read { profile: mut p, mut rules, ended }| {
            if !ended {
                return Err(format!("{}: the row \"Everything else\" is missing.", p.name));
            }
            rules.sort_by_key(|(n, _)| *n);
            p.rules = rules.into_iter().map(|(_, r)| r).collect();
            Ok(p)
        })
        .collect()
}

/// Rows of a CSV text. Quoted cells may hold commas, line breaks and doubled quotes.
fn csv_rows(text: &str) -> Vec<Vec<String>> {
    let mut rows = vec![vec![]];
    let mut cell = String::new();
    let mut quoted = false;
    let mut chars = text.chars().chain(['\n']).peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                cell.push('"');
            }
            '"' => quoted = !quoted,
            ',' | '\n' if !quoted => {
                if let Some(row) = rows.last_mut() {
                    row.push(std::mem::take(&mut cell));
                }
                if c == '\n' {
                    rows.push(vec![]);
                }
            }
            '\r' if !quoted => {}
            _ => cell.push(c),
        }
    }
    rows.retain(|r| r.iter().any(|c| !c.trim().is_empty()));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use Verdict::*;

    fn production() -> Profile {
        starter().remove(0)
    }

    #[test]
    fn first_match_decides_and_the_strictest_part_wins() {
        let p = production();
        assert_eq!(p.judge("ls", "Codex").verdict, Allow);
        assert_eq!(p.judge("sudo systemctl restart api", "Codex").verdict, Prompt);
        assert_eq!(p.judge("cat /etc/api/production.env", "Codex").verdict, Deny);
        assert_eq!(p.judge("make install", "Codex").verdict, Prompt, "no rule: everything else");
        let j = p.judge("sudo systemctl restart api && cat /etc/api/production.env", "Codex");
        assert_eq!(j.verdict, Deny);
        assert_eq!(j.parts.len(), 2);
        assert_eq!(j.deciding().unwrap().rule, Some(0));
        assert_eq!(j.deciding().unwrap().beaten, [7], "cat * lost");
    }

    #[test]
    fn strictest_mode_ignores_order() {
        let rules = vec![Rule::new("git *", Allow), Rule::new("git push *", Deny)];
        let mut p = Profile { rules, ..Default::default() };
        assert_eq!(p.judge("git push origin", "x").verdict, Allow);
        p.strictest = true;
        assert_eq!(p.judge("git push origin", "x").verdict, Deny);
    }

    #[test]
    fn rules_can_be_limited_to_agents() {
        let mut p = Profile { rules: vec![Rule::new("docker *", Allow)], ..Default::default() };
        p.rules[0].agents = vec!["Codex".into()];
        assert_eq!(p.judge("docker ps", "Codex").verdict, Allow);
        assert_eq!(p.judge("docker ps", "Claude Code").verdict, Prompt);
        assert_eq!(agent_family("claude-code"), "Claude Code");
        assert_eq!(agent_family("codex-mcp-client"), "Codex");
        assert_eq!(agent_family("opencode"), "OpenCode");
        assert_eq!(agent_family("Something else"), OTHER_AGENTS);
    }

    #[test]
    fn hidden_commands_are_judged_too() {
        let p = production();
        for sneaky in [
            "ls; rm -rf /srv",
            "ls && rm x",
            "ls | sudo rm x",
            "ls & rm x",
            "ls\nrm x",
            "cat $(rm x)",
            "cat \"$(rm x)\"",
            "cat `rm x`",
            "cat <(rm x)",
            "(rm x)",
            "ls $(cat $(rm x))",
        ] {
            assert_eq!(p.judge(sneaky, "x").verdict, Deny, "{sneaky:?}");
        }
        assert_eq!(p.judge("cat 'a; rm x'", "x").verdict, Allow, "quoted text is not a command");
        assert_eq!(p.judge("ls 2>&1", "x").verdict, Allow);
    }

    #[test]
    fn allow_rules_do_not_cover_writing_to_a_file() {
        let p = production();
        assert_eq!(p.judge("cat a > /etc/passwd", "x").verdict, Prompt);
        assert_eq!(p.judge("cat a >> b", "x").verdict, Prompt);
        assert_eq!(p.judge("cat a 2>/dev/null", "x").verdict, Allow);
        assert_eq!(p.judge("cat prod.env > b.env", "x").verdict, Deny, "refusals still match");
        let ro = built_in(READ_ONLY).unwrap();
        assert_eq!(ro.judge("echo hi > /etc/motd", "x").verdict, Deny);
    }

    #[test]
    fn built_in_profiles_keep_their_promises() {
        let v = |n: &str, c: &str| built_in(n).unwrap().judge(c, "x").verdict;
        assert_eq!(v(PRIVATE, "ls"), Deny);
        assert_eq!(v(READ_ONLY, "df -h"), Allow);
        assert_eq!(v(READ_ONLY, "touch x"), Deny);
        assert_eq!(v(READ_ONLY, "cat app.env"), Deny);
        assert_eq!(v(HAND_OFF, "rm -rf /"), Deny);
        assert_eq!(v(AUTO, "rm -rf /"), Allow);
        assert_eq!(built_in(AUTO).unwrap().actions.close_session, Prompt);
        assert_eq!(built_in(UNRESTRICTED).unwrap().actions.close_session, Allow);
        assert_eq!(resolve(&[], "Deleted profile").name, PRIVATE);
    }

    #[test]
    fn patterns_match_like_the_editor_says() {
        assert!(pattern_matches("ls *", "ls") && pattern_matches("ls *", "ls  -la"));
        assert!(!pattern_matches("ls *", "lsof"));
        assert!(pattern_matches("npm run migrate*", "npm run migrate:up"));
        assert!(pattern_matches("cat *.env", "cat /a/b.env") && !pattern_matches("cat *.env", "cat b.env.txt"));
        assert!(patterns_meet("sudo *", "sudo rm *") && patterns_meet("*.env", "cat *"));
        assert!(!patterns_meet("git *", "docker *"));
        assert!(patterns_meet("a*", "a") && patterns_meet("", "*") && !patterns_meet("", "a"));
    }

    #[test]
    fn editor_hints_find_dead_rules_and_conflicts() {
        let rules = vec![Rule::new("sudo *", Prompt), Rule::new("sudo systemctl stop *", Deny), Rule::new("ls *", Allow)];
        let mut p = Profile { rules, ..Default::default() };
        let hints = p.hints();
        assert_eq!(hints[1].dead, Some(0), "never reached after sudo *");
        assert_eq!((hints[2].dead, hints[0].beats.len()), (None, 0));
        p.rules.swap(0, 1);
        let hints = p.hints();
        assert_eq!((hints[1].dead, hints[0].beats.as_slice()), (None, [1].as_slice()));
        p.rules = vec![Rule::new("cat *", Allow), Rule::new("cat * > *", Deny), Rule::new("cd * && make", Deny)];
        let hints = p.hints();
        assert_eq!(hints[1].dead, None, "Allow for cat * does not cover writing a file");
        assert_eq!(p.judge("cat a > b", "x").verdict, Deny);
        assert!(hints[2].several && !hints[1].several, "a chained command is judged in parts");
    }

    #[test]
    fn names_are_unique_and_rules_are_tidied() {
        let saved = starter();
        assert!(check_name(&saved, " production ", None).is_err() && check_name(&saved, "AUTO", None).is_err() && check_name(&saved, "  ", None).is_err());
        assert_eq!(check_name(&saved, "production", Some("Production")).unwrap(), "production", "its own name in other letters");
        assert_eq!(check_name(&saved, " Data  base ", None).unwrap(), "Data base");
        assert_eq!(free_name(&saved, "Production"), "Production 2");
        assert_eq!(free_name(&saved, ""), "Imported 2");
        let with = |r: Rule| checked(Profile { rules: vec![r], ..Default::default() });
        assert_eq!(with(Rule::new("  ls   * ", Allow)).unwrap().rules[0].pattern, "ls *");
        assert!(with(Rule::new("  ", Allow)).is_err() && with(Rule::new("ls\nrm *", Allow)).is_err());
        let agents = |list: &[&str]| with(Rule { agents: list.iter().map(|a| a.to_string()).collect(), ..Rule::new("ls", Allow) });
        assert_eq!(agents(&["Codex", "Claude Code", "Codex"]).unwrap().rules[0].agents, ["Claude Code", "Codex"]);
        assert!(agents(&["Claude Code", "Codex", "OpenCode", OTHER_AGENTS]).unwrap().rules[0].agents.is_empty());
        assert!(agents(&["Somebody"]).is_err(), "must not silently mean every agent");
    }

    #[test]
    fn exported_rules_can_be_read_back() {
        let mut own = starter();
        own[1].strictest = true;
        own[1].rules[0].agents = vec!["Codex".into(), OTHER_AGENTS.into()];
        own[1].rules[1].pattern = "echo \"a,b\"".into();
        own.push(Profile { name: "Typist".into(), hand_off: true, allow_known_reads: true, everything_else: Deny, ..Default::default() });
        for p in &mut own {
            p.description.clear();
        }
        assert_eq!(import(&export_json(&own)).unwrap(), own);
        assert_eq!(import(&export_json(&own[..1])).unwrap(), own[..1]);
        for (got, was) in import(&export_csv(&own)).unwrap().iter().zip(&own) {
            assert_eq!((&got.name, &got.rules, got.strictest, got.everything_else), (&was.name, &was.rules, was.strictest, was.everything_else));
            assert_eq!(got.actions.earlier_output, Deny, "a CSV does not say, so the careful answer");
        }
    }

    #[test]
    fn bad_imports_are_refused_with_a_reason() {
        let bad = |t: &str, why: &str| assert!(import(t).unwrap_err().contains(why), "{t}: {:?}", import(t));
        bad("", "nothing");
        bad("{", "not valid JSON");
        bad(r#"{"profile":"A","rules":[]}"#, "not a decision");
        bad(r#"{"profile":"A","rules":[{"command":"ls","agents":[],"decision":"Allow"}],"everythingElse":"Prompt"}"#, "list of agents");
        bad(r#"{"profile":"A","rules":[{"command":"ls","decision":"Yes"}],"everythingElse":"Prompt"}"#, "rule 1");
        bad("a,b\n1,2", "first line");
        bad(&format!("{CSV_HEAD}\nA,1,ls,,Allow\nA,last,Everything else,All,Prompt"), "not an agent");
        bad(&format!("{CSV_HEAD}\nA,1,ls,All,Allow"), "Everything else");
    }

    #[test]
    fn exports_are_valid() {
        let p = production();
        let v: serde_json::Value = serde_json::from_str(&export_json(std::slice::from_ref(&p))).unwrap();
        assert_eq!(v["rules"][0]["command"], "cat *.env");
        assert_eq!(v["everythingElse"], "Prompt");
        let mut q = p.clone();
        q.rules = vec![Rule::new("echo \"a,b\"", Allow)];
        assert!(export_csv(&[q]).contains("\"echo \"\"a,b\"\"\""));
        assert_eq!(export_csv(&[p]).lines().count(), 14);
    }
}
