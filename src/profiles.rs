//! Permission profiles: ordered command rules that decide what an agent may run.
//!
//! A profile is a list of patterns (`sudo *`, `cat *.env`), each allowing, prompting
//! for, or refusing a command, plus an answer for everything else. A line with
//! several commands is split, every part is checked, and the strictest answer wins.
//! This decides when to ask the human. It is not a sandbox.

use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, ts_rs::TS, Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
pub enum Verdict {
    // Ordered from loosest to strictest, so `max` picks the strictest.
    Allow,
    Prompt,
    Deny,
}

impl Verdict {
    /// Display order used by the three-way control in the design.
    pub const ALL: [Verdict; 3] = [Verdict::Deny, Verdict::Prompt, Verdict::Allow];

    pub fn label(self) -> &'static str {
        match self {
            Verdict::Allow => "Allow",
            Verdict::Prompt => "Prompt",
            Verdict::Deny => "Not allowed",
        }
    }

    pub fn past(self) -> &'static str {
        match self {
            Verdict::Allow => "Allowed",
            Verdict::Prompt => "Prompted",
            Verdict::Deny => "Not allowed",
        }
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

/// How one part of a command line was judged.
#[derive(Serialize, ts_rs::TS, Clone, Debug, PartialEq, Eq)]
pub struct Part {
    pub cmd: String,
    pub verdict: Verdict,
    /// Index of the rule that decided, or `None` when none matched.
    pub rule: Option<usize>,
    /// Other matching rules with a different answer that lost.
    pub beaten: Vec<usize>,
}

#[derive(Serialize, ts_rs::TS, Clone, Debug, PartialEq, Eq)]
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

    /// For the rule editor: the earlier (or stricter) rule that makes rule `i` unreachable.
    pub fn shadowed_by(&self, i: usize) -> Option<usize> {
        let r = self.rules.get(i)?;
        self.conflicts(i).into_iter().find(|o| {
            let other = &self.rules[*o];
            let covers = other.agents.is_empty() || (!r.agents.is_empty() && r.agents.iter().all(|a| other.agents.contains(a)));
            self.wins(*o, i) && covers && pattern_matches(&other.pattern, &r.pattern)
        })
    }

    /// Rules that can match the same command as rule `i`, give another answer, and lose to it.
    pub fn beats(&self, i: usize) -> Vec<usize> {
        self.conflicts(i).into_iter().filter(|o| self.wins(i, *o) && self.shadowed_by(*o) != Some(i)).collect()
    }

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

// ---------- export ----------

pub fn export_json(profiles: &[Profile]) -> String {
    let one = |p: &Profile| {
        serde_json::json!({
            "profile": p.name,
            "whenRulesConflict": if p.strictest { "strictest" } else { "highest-priority" },
            "rules": p.rules.iter().enumerate().map(|(i, r)| serde_json::json!({
                "priority": i + 1,
                "command": r.pattern,
                "agents": if r.agents.is_empty() { serde_json::json!("all") } else { serde_json::json!(r.agents) },
                "decision": r.verdict.label(),
            })).collect::<Vec<_>>(),
            "everythingElse": p.everything_else.label(),
        })
    };
    let v = match profiles {
        [p] => one(p),
        many => serde_json::Value::Array(many.iter().map(one).collect()),
    };
    serde_json::to_string_pretty(&v).unwrap_or_default()
}

pub fn export_csv(profiles: &[Profile]) -> String {
    let cell = |s: &str| {
        if s.contains(['"', ',', '\n', '\r']) { format!("\"{}\"", s.replace('"', "\"\"")) } else { s.to_string() }
    };
    let mut rows = vec!["profile,priority,command,agents,decision".to_string()];
    for p in profiles {
        for (i, r) in p.rules.iter().enumerate() {
            let who = if r.agents.is_empty() { "All".to_string() } else { r.agents.join("; ") };
            rows.push([&p.name, &(i + 1).to_string(), &r.pattern, &who, r.verdict.label()].map(cell_ref(&cell)).join(","));
        }
        rows.push([p.name.as_str(), "last", "Everything else", "All", p.everything_else.label()].map(cell).join(","));
    }
    rows.join("\n")
}

fn cell_ref<'a>(f: &'a impl Fn(&str) -> String) -> impl Fn(&str) -> String + 'a {
    move |s| f(s)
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
        assert_eq!(p.shadowed_by(1), Some(0), "never reached after sudo *");
        assert_eq!(p.shadowed_by(2), None);
        p.rules.swap(0, 1);
        assert_eq!(p.shadowed_by(1), None);
        assert_eq!(p.beats(0), [1]);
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
