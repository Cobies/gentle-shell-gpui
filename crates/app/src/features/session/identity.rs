//! Which conversation a tab shows, and which one its last finished run was
//! of. A tab outlives its conversations (`/new`, `/clone`, `/resume`, a fork,
//! another client's switch), and notices and the "finished" mark must not
//! pass from one to the next.

/// The conversations of one tab, by an id that is never reused.
#[derive(Default)]
#[cfg_attr(test, derive(Clone, Debug, PartialEq))]
pub(super) struct Identity {
    /// The conversation the backend shows, as far as it has said.
    shown: u64,
    /// The switches asked here and not answered yet, oldest first.
    pending: Vec<u64>,
    /// The last id handed out.
    last_id: u64,
    /// The backend's id of `shown`; `None` until it names it.
    session_id: Option<String>,
    /// The last run that finished: its number, counting from 1, and the
    /// conversation shown then.
    finished: (u64, u64),
}

impl Identity {
    /// The conversation of what the backend says now. A switch counts from
    /// when it is asked, not from its answer: what comes in between (the new
    /// session's startup notices) is the new one's.
    pub fn current(&self) -> u64 {
        self.pending.last().copied().unwrap_or(self.shown)
    }

    /// A switch was asked. `same`: to the conversation already shown (resumed
    /// at launch, on a restart), which stays the one it is.
    pub fn ask(&mut self, same: bool) -> u64 {
        if same && self.pending.is_empty() {
            return self.shown;
        }
        let asked = self.next_id();
        self.pending.push(asked);
        asked
    }

    /// The answer to the switch `asked`: whether it happened. One that is no
    /// longer pending ([`Self::identified`] came first) changes nothing.
    pub fn answered(&mut self, asked: u64, happened: bool) {
        let count = self.pending.len();
        self.pending.retain(|id| *id != asked);
        if happened && (self.pending.len() < count || asked == self.shown) {
            self.shown = asked;
            self.session_id = None;
        }
    }

    /// The backend named the session it shows. Another than it last named is
    /// another conversation (another client switched it), whatever was asked
    /// before; the first one it names is the one shown.
    pub fn identified(&mut self, session_id: &str) {
        if self
            .session_id
            .as_deref()
            .is_some_and(|id| id != session_id)
        {
            self.shown = self.next_id();
            self.pending.clear();
        }
        self.session_id = Some(session_id.to_string());
    }

    /// The backend is being replaced: it answers nothing asked before.
    pub fn restarted(&mut self) {
        self.pending.clear();
    }

    /// A run finished. While a switch is pending it is still the run of the
    /// conversation being left.
    pub fn finished(&mut self) {
        self.finished = (self.finished.0 + 1, self.shown);
    }

    /// The last finished run (its number, 0 for none) and its conversation.
    pub fn last_finished(&self) -> (u64, u64) {
        self.finished
    }

    fn next_id(&mut self) -> u64 {
        self.last_id += 1;
        self.last_id
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::Identity;

    #[test]
    fn overlapping_switches_all_cancelled_leave_the_original() {
        let mut tab = Identity::default();
        let (first, second) = (tab.ask(false), tab.ask(false));
        tab.answered(first, false);
        let third = tab.ask(false);
        assert_eq!(tab.current(), third, "the newest one asked");
        tab.answered(second, false);
        tab.answered(third, false);
        assert_eq!(tab.current(), 0);
    }

    #[test]
    fn a_run_finished_while_a_switch_is_pending_is_of_the_one_left() {
        for happened in [true, false] {
            let mut tab = Identity::default();
            let asked = tab.ask(false);
            tab.finished();
            tab.answered(asked, happened);
            assert_eq!(tab.last_finished(), (1, 0));
            assert_eq!(tab.current() == 0, !happened);
        }
    }

    #[test]
    fn resuming_the_conversation_shown_keeps_it() {
        let mut tab = Identity::default();
        tab.identified("blank");
        let asked = tab.ask(true);
        tab.answered(asked, true);
        tab.identified("resumed");
        assert_eq!(tab.current(), 0, "the launch's blank session isn't another");
        let pending = tab.ask(false);
        assert_ne!(tab.ask(true), pending, "not the one shown once it switches");
    }

    #[test]
    fn a_switch_answered_after_another_session_was_named_changes_nothing() {
        for happened in [true, false] {
            let mut tab = Identity::default();
            tab.identified("a");
            let asked = tab.ask(false);
            tab.identified("b");
            let named = tab.current();
            assert!(named != 0 && named != asked);
            tab.answered(asked, happened);
            tab.identified("b");
            assert_eq!(tab.current(), named);
        }
    }

    /// What really happens to a tab, beside what `Identity` makes of it.
    #[derive(Clone, Default)]
    struct Walk {
        tab: Identity,
        /// The conversation the backend shows, and how many there have been.
        real: usize,
        reals: usize,
        /// Whether it named the one it shows.
        named: bool,
        /// The switches asked and not answered, and those superseded.
        pending: Vec<u64>,
        late: Vec<u64>,
        /// The conversation of the last finished run, and how many finished.
        ran: Option<usize>,
        runs: u64,
        /// `current()` whenever nothing was pending, by real conversation.
        ids: Vec<(usize, u64)>,
        /// Every id handed out.
        used: HashSet<u64>,
    }

    impl Walk {
        fn another(&mut self) {
            self.reals += 1;
            self.real = self.reals;
        }

        fn check(&mut self, path: &[String]) {
            let (current, (runs, ran)) = (self.tab.current(), self.tab.last_finished());
            assert_eq!(runs, self.runs, "{path:?}");
            let settled = self.pending.is_empty();
            // 3. The mark is the shown conversation's exactly when it ran.
            assert_eq!(
                runs > 0 && ran == current,
                settled && self.ran == Some(self.real),
                "a run under a conversation that didn't run it: {path:?}"
            );
            if !settled {
                return;
            }
            // 1. One id per real conversation, always the same.
            match self.ids.iter().find(|(real, _)| *real == self.real) {
                Some((_, id)) => assert_eq!(current, *id, "not the one shown: {path:?}"),
                None => {
                    assert!(self.ids.iter().all(|(_, id)| *id != current), "{path:?}");
                    self.ids.push((self.real, current));
                }
            }
            // 2. Nothing happened: the original.
            if self.reals == 0 {
                assert_eq!(current, 0, "{path:?}");
            }
        }

        /// Every sequence of up to `left` more steps; how many there were.
        fn walk(&self, left: usize, path: &mut Vec<String>) -> usize {
            if left == 0 {
                return 0;
            }
            let mut count = 0;
            let mut step = |what: String, act: &dyn Fn(&mut Walk)| {
                let mut next = self.clone();
                path.push(what);
                act(&mut next);
                next.check(path);
                count += 1 + next.walk(left - 1, path);
                path.pop();
            };
            step("ask".into(), &|w| {
                let asked = w.tab.ask(false);
                // 4. Ids are never reused.
                assert!(asked != 0 && w.used.insert(asked), "reused {asked}");
                w.pending.push(asked);
            });
            for (at, asked) in self.pending.iter().copied().enumerate() {
                step(format!("{asked} happened"), &|w| {
                    w.pending.remove(at);
                    w.tab.answered(asked, true);
                    w.another();
                    w.named = false;
                });
                step(format!("{asked} cancelled"), &|w| {
                    w.pending.remove(at);
                    w.tab.answered(asked, false);
                });
            }
            for (at, asked) in self.late.iter().copied().enumerate() {
                for happened in [true, false] {
                    step(format!("{asked} late, {happened}"), &|w| {
                        w.late.remove(at);
                        w.tab.answered(asked, happened);
                        assert_eq!(w.tab, self.tab, "a late answer changed it");
                    });
                }
            }
            step("same session named".into(), &|w| {
                w.tab.identified(&w.real.to_string());
                w.named = true;
            });
            // Before it named the first, another can't be told from it.
            if self.named {
                step("another session named".into(), &|w| {
                    w.another();
                    w.tab.identified(&w.real.to_string());
                    assert!(w.used.insert(w.tab.current()), "reused");
                    w.late.append(&mut w.pending);
                });
            }
            step("finished".into(), &|w| {
                w.tab.finished();
                w.ran = Some(w.real);
                w.runs += 1;
            });
            step("restarted".into(), &|w| {
                w.tab.restarted();
                w.pending.clear();
            });
            count
        }
    }

    /// Every sequence of what can happen to a tab, up to `STEPS` long, against
    /// what the backend really showed and ran.
    #[test]
    fn every_sequence_names_the_conversation_really_shown() {
        const STEPS: usize = 8;
        let started = std::time::Instant::now();
        let count = Walk::default().walk(STEPS, &mut Vec::new());
        println!("{count} sequences in {:?}", started.elapsed());
    }
}
