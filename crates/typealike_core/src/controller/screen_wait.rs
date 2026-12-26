//! Follows the wait before the reads of a user who clicks around, for the suggestion log.

use std::mem;

use crate::log_facts::{LogFact, ScreenWait, ScreenWaitEnd};
use crate::suggestion_log::SuggestionLog;

use super::shell::Shell;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
enum WaitState {
    #[default]
    NoWait,
    Waiting,
    /// An input ended the wait, and the controller does not know yet what the input is.
    Interrupted,
}

/// The wait that runs ([`SettledWork::Wait`](crate::app::SettledWork::Wait)), while the suggestion
/// log is on.
#[derive(Debug)]
pub(super) struct FollowedWait {
    suggestion_log: SuggestionLog,
    state: WaitState,
}

impl FollowedWait {
    pub(super) fn new(suggestion_log: SuggestionLog) -> Self {
        Self {
            suggestion_log,
            state: WaitState::default(),
        }
    }

    pub(super) fn start(&mut self, shell: &mut dyn Shell) {
        if self.suggestion_log.is_on() {
            self.state = WaitState::Waiting;
            shell.record_fact(&LogFact::ScreenWait(ScreenWait::Started), None);
        }
    }

    /// Notes an input, which ends a wait. The next event tells what the input is.
    pub(super) fn interrupt(&mut self) {
        if self.state == WaitState::Waiting {
            self.state = WaitState::Interrupted;
        }
    }

    /// Ends the wait with `end`, when one runs or an input interrupted one.
    pub(super) fn end(&mut self, end: ScreenWaitEnd, shell: &mut dyn Shell) {
        if mem::take(&mut self.state) != WaitState::NoWait {
            shell.record_fact(&LogFact::ScreenWait(ScreenWait::Ended(end)), None);
        }
    }

    /// Ends the wait with `end`, when an input interrupted it.
    pub(super) fn end_interrupted(&mut self, end: ScreenWaitEnd, shell: &mut dyn Shell) {
        if self.state == WaitState::Interrupted {
            self.end(end, shell);
        }
    }
}
