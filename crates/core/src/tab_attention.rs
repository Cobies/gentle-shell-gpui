//! The one status slot a tab shows for its agent: which state owns it
//! (needs you > running > finished unseen), and when a run that ended while
//! nobody was looking stays marked until its pane is seen.

/// The states that can own a tab's status slot, in priority order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabStatus {
    /// A dialog only the user can answer.
    NeedsYou,
    /// A run in progress.
    Running,
    /// A run ended while the pane was not on screen, and hasn't been seen.
    DoneUnseen,
}

/// Which state owns the slot: needs you > running > finished unseen.
/// `None` for an idle tab whose last run was seen.
pub fn tab_status(needs_you: bool, running: bool, done_unseen: bool) -> Option<TabStatus> {
    if needs_you {
        Some(TabStatus::NeedsYou)
    } else if running {
        Some(TabStatus::Running)
    } else if done_unseen {
        Some(TabStatus::DoneUnseen)
    } else {
        None
    }
}

/// What an expanded navigator row's status slot shows when it also knows
/// whether its agent stopped failing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowStatus {
    /// One of the tab's own states ([`tab_status`]).
    Tab(TabStatus),
    /// The agent stopped, failing.
    Failed,
}

/// The row's slot: needs you > running > failed > finished unseen. A
/// failure outranks an unseen completion: the run's end is old news once
/// the agent died after it. `None` for an idle row with nothing to report.
pub fn row_status(
    needs_you: bool,
    running: bool,
    failed: bool,
    done_unseen: bool,
) -> Option<RowStatus> {
    match tab_status(needs_you, running, false) {
        Some(status) => Some(RowStatus::Tab(status)),
        None if failed => Some(RowStatus::Failed),
        None => done_unseen.then_some(RowStatus::Tab(TabStatus::DoneUnseen)),
    }
}

/// The tab's own state for a slot that draws no failure (compact tiles,
/// split-pane rows): [`row_status`]'s priority, so a failed agent's unseen
/// completion shows nothing rather than success.
pub fn tile_status(
    needs_you: bool,
    running: bool,
    failed: bool,
    done_unseen: bool,
) -> Option<TabStatus> {
    match row_status(needs_you, running, failed, done_unseen)? {
        RowStatus::Tab(status) => Some(status),
        RowStatus::Failed => None,
    }
}

/// The "finished, unseen" flag after re-reading an agent's state: a run
/// that just ended marks it, and it stays until the window sees the pane
/// (which clears it directly). A new run keeps the flag; the spinner
/// outranks it meanwhile, and a question outranks both.
pub fn finished_unseen(was_running: bool, running: bool, unseen: bool) -> bool {
    unseen || (was_running && !running)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_slot_follows_needs_you_running_done_priority() {
        // Every combination of the three states, in the issue's priority.
        assert_eq!(tab_status(false, false, false), None);
        assert_eq!(tab_status(false, false, true), Some(TabStatus::DoneUnseen));
        assert_eq!(tab_status(false, true, false), Some(TabStatus::Running));
        assert_eq!(tab_status(false, true, true), Some(TabStatus::Running));
        assert_eq!(tab_status(true, false, false), Some(TabStatus::NeedsYou));
        assert_eq!(tab_status(true, false, true), Some(TabStatus::NeedsYou));
        assert_eq!(tab_status(true, true, false), Some(TabStatus::NeedsYou));
        assert_eq!(tab_status(true, true, true), Some(TabStatus::NeedsYou));
    }

    #[test]
    fn a_failure_outranks_an_unseen_completion() {
        use RowStatus::{Failed, Tab};
        // Needs you and running still come first.
        assert_eq!(
            row_status(true, false, true, true),
            Some(Tab(TabStatus::NeedsYou))
        );
        assert_eq!(
            row_status(false, true, true, true),
            Some(Tab(TabStatus::Running))
        );
        // A failure is shown ahead of a completion nobody saw.
        assert_eq!(row_status(false, false, true, true), Some(Failed));
        assert_eq!(row_status(false, false, true, false), Some(Failed));
        // Without a failure, the unseen completion keeps its dot.
        assert_eq!(
            row_status(false, false, false, true),
            Some(Tab(TabStatus::DoneUnseen))
        );
        assert_eq!(row_status(false, false, false, false), None);
    }

    #[test]
    fn a_slot_without_a_failure_mark_drops_a_failed_completion() {
        // Needs you and running keep their priority over a failure.
        assert_eq!(
            tile_status(true, false, true, true),
            Some(TabStatus::NeedsYou)
        );
        assert_eq!(
            tile_status(false, true, true, true),
            Some(TabStatus::Running)
        );
        // A failed agent's unseen completion shows no success.
        assert_eq!(tile_status(false, false, true, true), None);
        assert_eq!(tile_status(false, false, true, false), None);
        // Without a failure the completion keeps its mark.
        assert_eq!(
            tile_status(false, false, false, true),
            Some(TabStatus::DoneUnseen)
        );
        assert_eq!(tile_status(false, false, false, false), None);
    }

    #[test]
    fn a_run_that_ends_marks_the_tab_and_the_mark_stays() {
        // The falling edge of a run marks it finished unseen.
        assert!(finished_unseen(true, false, false));
        // Still idle, still unseen: the mark stays.
        assert!(finished_unseen(false, false, true));
        // A new run keeps the mark (the spinner outranks it meanwhile).
        assert!(finished_unseen(false, true, true));
        assert!(finished_unseen(true, true, true));
    }

    #[test]
    fn nothing_else_marks_the_tab() {
        // Idle all along: nothing finished.
        assert!(!finished_unseen(false, false, false));
        // A run in progress, or just started: not finished.
        assert!(!finished_unseen(false, true, false));
        assert!(!finished_unseen(true, true, false));
    }
}
