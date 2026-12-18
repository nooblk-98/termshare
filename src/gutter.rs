//! Who typed which visible terminal rows, grouped into runs.
//!
//! The terminal view draws one bar per run in a left margin column and a short
//! label ("You" or "AI") on the row where the run starts. Everything about
//! *which* rows belong to *whom* lives here, so the painter only draws what it
//! is given.

use crate::hub::Mark;

/// Who a run of rows belongs to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Who {
    /// The person typed it.
    You,
    /// An AI agent ran it (the agent's name, used for its colour).
    Agent(String),
}

/// A block of consecutive visible rows that belong to one command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GutterRun {
    /// First visible row of the run (0 = top of the screen).
    pub first_row: u16,
    /// Last visible row of the run, inclusive.
    pub last_row: u16,
    pub who: Who,
    /// True when the command itself begins on `first_row`. False when the
    /// command started above the top of the screen and is only continuing here.
    pub starts_here: bool,
}

/// Group the visible rows into runs.
///
/// `marks` are AI commands and `human_rows` are absolute rows where the person
/// pressed Enter. `first_abs` is the absolute row (scrollback included) shown at
/// the top of the screen and `rows` is how many rows are visible. Where AI marks
/// overlap, the most recently recorded one wins; an AI mark beats a human row on
/// the same line. A mark whose end is not after its start covers exactly its
/// start row.
pub fn runs(marks: &[Mark], human_rows: &[usize], first_abs: usize, rows: u16) -> Vec<GutterRun> {
    // An owner for each row: Some((key, who, starts_here)). Runs split when the key changes.
    let mut out: Vec<GutterRun> = Vec::new();
    let mut current: Option<((u8, usize), GutterRun)> = None;

    for r in 0..rows {
        let abs = first_abs + r as usize;
        let hit = marks
            .iter()
            .enumerate()
            .rev()
            .find(|(_, m)| abs >= m.start && (abs < m.end || (m.end <= m.start && abs == m.start)));
        let owner: Option<((u8, usize), Who, bool)> = match hit {
            Some((i, m)) => Some(((0, i), Who::Agent(m.agent.clone()), abs == m.start)),
            None if human_rows.contains(&abs) => Some(((1, abs), Who::You, true)),
            None => None,
        };
        match (owner, current.as_mut()) {
            (Some((key, _, _)), Some((cur_key, run))) if key == *cur_key => run.last_row = r,
            (Some((key, who, starts_here)), _) => {
                if let Some((_, done)) = current.take() {
                    out.push(done);
                }
                current = Some((key, GutterRun { first_row: r, last_row: r, who, starts_here }));
            }
            (None, _) => {
                if let Some((_, done)) = current.take() {
                    out.push(done);
                }
            }
        }
    }
    if let Some((_, done)) = current.take() {
        out.push(done);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mark(start: usize, end: usize, agent: &str) -> Mark {
        Mark { start, end, agent: agent.to_string() }
    }
    fn agent(name: &str) -> Who {
        Who::Agent(name.to_string())
    }

    #[test]
    fn nothing_recorded_means_no_runs() {
        assert!(runs(&[], &[], 0, 10).is_empty());
    }

    #[test]
    fn a_mark_becomes_one_run_that_starts_on_its_first_row() {
        let got = runs(&[mark(3, 6, "a")], &[], 0, 10);
        assert_eq!(got, vec![GutterRun { first_row: 3, last_row: 5, who: agent("a"), starts_here: true }]);
    }

    #[test]
    fn a_zero_length_mark_covers_only_its_start_row() {
        let got = runs(&[mark(4, 4, "a")], &[], 0, 10);
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].first_row, got[0].last_row), (4, 4));
    }

    #[test]
    fn scrolled_off_start_is_a_continuation() {
        let got = runs(&[mark(2, 8, "a")], &[], 5, 10);
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].first_row, got[0].last_row), (0, 2));
        assert!(!got[0].starts_here);
    }

    #[test]
    fn later_mark_wins_where_marks_overlap() {
        let got = runs(&[mark(0, 6, "a"), mark(3, 5, "b")], &[], 0, 8);
        let shape: Vec<_> = got.iter().map(|g| (g.first_row, g.last_row, g.who.clone())).collect();
        assert_eq!(shape, vec![(0, 2, agent("a")), (3, 4, agent("b")), (5, 5, agent("a"))]);
    }

    #[test]
    fn back_to_back_commands_by_one_agent_stay_separate_runs() {
        let got = runs(&[mark(0, 2, "a"), mark(2, 4, "a")], &[], 0, 6);
        assert_eq!(got.len(), 2);
        assert!(got.iter().all(|g| g.starts_here));
    }

    #[test]
    fn marks_outside_the_screen_are_ignored() {
        assert!(runs(&[mark(50, 60, "a")], &[], 0, 10).is_empty());
    }

    #[test]
    fn rows_you_typed_are_single_row_runs_labelled_you() {
        let got = runs(&[], &[2, 3], 0, 6);
        assert_eq!(got.len(), 2);
        assert!(got.iter().all(|g| g.who == Who::You && g.first_row == g.last_row && g.starts_here));
    }

    #[test]
    fn an_ai_mark_beats_a_row_you_pressed_enter_on() {
        // type-only mode: the AI typed it, you pressed Enter.
        let got = runs(&[mark(4, 5, "a")], &[4], 0, 8);
        assert_eq!(got.len(), 1);
        assert_eq!(got[0].who, agent("a"));
    }

    #[test]
    fn your_rows_scrolled_out_of_view_are_ignored() {
        assert!(runs(&[], &[1], 5, 5).is_empty());
    }
}
