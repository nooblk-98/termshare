//! Decides where a pending approval is shown, so it appears exactly once.
//!
//! An approval aimed at a session that is on screen is shown inline in that
//! session's terminal. Anything else (a new connection, or a session that is not
//! currently visible) stays in the side panel.

/// Ids of the pending approvals to show inline in a terminal.
///
/// `pending` is `(approval id, target session)` for every pending approval and
/// `visible` is the ids of the sessions currently on screen (one, or two in a
/// split view). The rest are the panel's.
pub fn inline_ids(pending: &[(u32, Option<u32>)], visible: &[u32]) -> Vec<u32> {
    pending
        .iter()
        .filter(|(_, session)| session.is_some_and(|s| visible.contains(&s)))
        .map(|(id, _)| *id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approval_for_a_visible_session_is_inline() {
        assert_eq!(inline_ids(&[(10, Some(1))], &[1]), vec![10]);
    }

    #[test]
    fn approval_for_a_hidden_session_stays_in_the_panel() {
        assert!(inline_ids(&[(10, Some(2))], &[1]).is_empty());
    }

    #[test]
    fn new_connection_approvals_have_no_session_so_stay_in_the_panel() {
        assert!(inline_ids(&[(10, None)], &[1, 2]).is_empty());
    }

    #[test]
    fn split_view_routes_to_whichever_session_is_visible() {
        let pending = [(1, Some(1)), (2, Some(2)), (3, Some(3)), (4, None)];
        assert_eq!(inline_ids(&pending, &[1, 2]), vec![1, 2]);
    }

    #[test]
    fn nothing_visible_means_nothing_inline() {
        assert!(inline_ids(&[(1, Some(1))], &[]).is_empty());
    }
}
