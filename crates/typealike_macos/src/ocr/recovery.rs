//! When the recognizer of the OCR starts its helper process, and when it kills it: after a
//! recognition that hangs, after failures in a row, or after the helper stopped. Vision has no call
//! that cancels a recognition or that resets its state, so the only step is a new process. This
//! module decides, and the recognizer runs the actions.

use std::time::{Duration, Instant};

/// The failures in a row after which the recognizer starts a new helper.
const FAILURES_BEFORE_RESTART: u32 = 3;
/// How long one recognition can run before the recognizer kills its helper. A recognition can
/// wait for a load of a model of Vision, which took up to 53 s. The warm-up also waits at most
/// this long for the load.
pub(super) const HUNG_LIMIT: Duration = Duration::from_mins(2);
/// The least time from the start of a helper to the start of the next one, while no helper
/// answers. It doubles with each start, up to [`MAX_BACKOFF`].
const FIRST_BACKOFF: Duration = Duration::from_mins(1);
const MAX_BACKOFF: Duration = Duration::from_mins(30);

/// What the recognizer does before the next recognition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RecoveryAction {
    /// Runs the recognition on the current helper.
    Run,
    /// Runs no recognition, because a recognition past its deadline still runs in the helper.
    StayBusy,
    /// Runs no recognition and kills the helper, if one runs, because the backoff is not over.
    StayDown,
    /// Kills the current helper, if one runs, and starts a new one for the recognition.
    StartHelper(StartReason),
}

/// Why the recognizer starts a helper.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StartReason {
    /// No helper ran before.
    First,
    /// A recognition ran past [`HUNG_LIMIT`], so the recognizer killed the helper.
    Hung,
    /// [`FAILURES_BEFORE_RESTART`] recognitions in a row failed.
    Failing,
    /// The helper stopped by itself, or did not start.
    Stopped,
    /// The recognizer ended the helper to free its memory.
    Unloaded,
}

/// The state of the helper, and the starts since the last answer of Vision.
#[derive(Debug)]
pub(super) struct Recovery {
    state: State,
    starts: u32,
    next_start: Option<Instant>,
}

#[derive(Debug, Clone, Copy)]
enum State {
    /// No helper runs, for this reason.
    Down(StartReason),
    /// A helper runs, and the last `failures` recognitions in it failed.
    Running { failures: u32 },
    /// A recognition that started at `since` ran past its deadline and still runs.
    Late { since: Instant },
}

impl Recovery {
    pub(super) fn new() -> Self {
        Self {
            state: State::Down(StartReason::First),
            starts: 0,
            next_start: None,
        }
    }

    /// Decides what the recognizer does at `now` before the next recognition.
    pub(super) fn next_action(&mut self, now: Instant) -> RecoveryAction {
        if let State::Late { since } = self.state
            && now.saturating_duration_since(since) >= HUNG_LIMIT
        {
            self.state = State::Down(StartReason::Hung);
        }
        let is_backoff_over = self.next_start.is_none_or(|next| now >= next);
        match self.state {
            State::Down(reason) if is_backoff_over => self.start(now, reason),
            State::Down(_) => RecoveryAction::StayDown,
            State::Running { failures } if failures >= FAILURES_BEFORE_RESTART && is_backoff_over => {
                self.start(now, StartReason::Failing)
            }
            State::Running { .. } => RecoveryAction::Run,
            State::Late { .. } => RecoveryAction::StayBusy,
        }
    }

    /// Notes that Vision answered with lines, also with none.
    pub(super) fn answered(&mut self) {
        self.state = State::Running { failures: 0 };
        self.starts = 0;
        self.next_start = None;
    }

    /// Notes that a recognition failed within its deadline.
    pub(super) fn failed(&mut self) {
        if let State::Running { failures } = &mut self.state {
            *failures = failures.saturating_add(1);
        }
    }

    /// Notes that the recognition that started at `since` ran past its deadline. The helper keeps
    /// it, because it can wait for a load of a model.
    pub(super) fn ran_past_deadline(&mut self, since: Instant) {
        self.state = State::Late { since };
    }

    /// Notes that the recognition past its deadline ended without lines.
    pub(super) fn late_recognition_ended(&mut self) {
        self.state = State::Running { failures: 0 };
    }

    /// Notes that the helper stopped by itself, or did not start.
    pub(super) fn helper_stopped(&mut self) {
        self.state = State::Down(StartReason::Stopped);
    }

    /// Notes that the recognizer ended the helper to free its memory. The next recognition starts a
    /// new one at once.
    pub(super) fn unloaded(&mut self) {
        *self = Self {
            state: State::Down(StartReason::Unloaded),
            ..Self::new()
        };
    }

    fn start(&mut self, now: Instant, reason: StartReason) -> RecoveryAction {
        self.state = State::Running { failures: 0 };
        self.next_start = Some(now + backoff(self.starts));
        self.starts = self.starts.saturating_add(1);
        RecoveryAction::StartHelper(reason)
    }
}

/// The least time after a start that follows `starts` other starts without an answer.
fn backoff(starts: u32) -> Duration {
    FIRST_BACKOFF
        .saturating_mul(2_u32.saturating_pow(starts))
        .min(MAX_BACKOFF)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seconds(count: u64) -> Duration {
        Duration::from_secs(count)
    }

    /// A recovery with a helper that started at `at`.
    fn started_at(at: Instant) -> Recovery {
        let mut recovery = Recovery::new();
        assert_eq!(
            recovery.next_action(at),
            RecoveryAction::StartHelper(StartReason::First)
        );
        recovery
    }

    fn failed_times(recovery: &mut Recovery, count: u32) {
        (0..count).for_each(|_| recovery.failed());
    }

    #[test]
    fn first_recognition_starts_the_helper_and_the_next_runs_on_it() {
        let start = Instant::now();
        let mut recovery = Recovery::new();

        let actions = [recovery.next_action(start), recovery.next_action(start)];

        assert_eq!(
            actions,
            [
                RecoveryAction::StartHelper(StartReason::First),
                RecoveryAction::Run
            ]
        );
    }

    #[test]
    fn failures_in_a_row_start_a_new_helper() {
        let start = Instant::now();
        let mut fewer = started_at(start);
        let mut enough = started_at(start);
        fewer.answered();
        enough.answered();
        failed_times(&mut fewer, FAILURES_BEFORE_RESTART - 1);
        failed_times(&mut enough, FAILURES_BEFORE_RESTART);

        let actions = [
            fewer.next_action(start + seconds(1)),
            enough.next_action(start + seconds(1)),
        ];

        assert_eq!(
            actions,
            [
                RecoveryAction::Run,
                RecoveryAction::StartHelper(StartReason::Failing)
            ]
        );
    }

    #[test]
    fn answer_ends_the_streak_of_failures() {
        let start = Instant::now();
        let mut recovery = started_at(start);
        failed_times(&mut recovery, FAILURES_BEFORE_RESTART - 1);
        recovery.answered();
        recovery.failed();

        let action = recovery.next_action(start);

        assert_eq!(action, RecoveryAction::Run);
    }

    #[test]
    fn helper_that_stops_before_an_answer_starts_again_after_the_backoff() {
        let start = Instant::now();
        let mut recovery = started_at(start);
        recovery.helper_stopped();

        let actions = [
            recovery.next_action(start + FIRST_BACKOFF.saturating_sub(seconds(1))),
            recovery.next_action(start + FIRST_BACKOFF),
        ];

        assert_eq!(
            actions,
            [
                RecoveryAction::StayDown,
                RecoveryAction::StartHelper(StartReason::Stopped)
            ]
        );
    }

    #[test]
    fn unloaded_helper_starts_again_at_the_next_recognition_without_a_backoff() {
        let start = Instant::now();
        let mut recovery = started_at(start);
        recovery.unloaded();

        let action = recovery.next_action(start + seconds(1));

        assert_eq!(action, RecoveryAction::StartHelper(StartReason::Unloaded));
    }

    #[test]
    fn answer_ends_the_backoff() {
        let start = Instant::now();
        let mut recovery = started_at(start);
        recovery.answered();
        recovery.helper_stopped();

        let action = recovery.next_action(start + seconds(1));

        assert_eq!(action, RecoveryAction::StartHelper(StartReason::Stopped));
    }

    #[test]
    fn backoff_doubles_with_each_start_up_to_its_limit() {
        let starts = [0, 1, 2, 5, u32::MAX];

        let backoffs = starts.map(backoff);

        assert_eq!(
            backoffs,
            [seconds(60), seconds(120), seconds(240), MAX_BACKOFF, MAX_BACKOFF]
        );
    }

    #[test]
    fn recognition_past_its_deadline_keeps_the_next_reads_busy_up_to_the_hung_limit() {
        let start = Instant::now();
        let mut recovery = started_at(start);
        recovery.answered();
        recovery.ran_past_deadline(start + seconds(10));

        let action = recovery.next_action(start + seconds(9) + HUNG_LIMIT);

        assert_eq!(action, RecoveryAction::StayBusy);
    }

    #[test]
    fn end_of_the_late_recognition_runs_the_next_one() {
        let start = Instant::now();
        let mut recovery = started_at(start);
        recovery.ran_past_deadline(start);
        recovery.late_recognition_ended();

        let action = recovery.next_action(start + seconds(6));

        assert_eq!(action, RecoveryAction::Run);
    }

    #[test]
    fn recognition_past_the_hung_limit_replaces_a_helper_that_answered_before_at_once() {
        let start = Instant::now();
        let mut recovery = started_at(start);
        recovery.answered();
        recovery.ran_past_deadline(start + seconds(10));

        let action = recovery.next_action(start + seconds(10) + HUNG_LIMIT);

        assert_eq!(action, RecoveryAction::StartHelper(StartReason::Hung));
    }

    #[test]
    fn recognition_past_the_hung_limit_stops_the_helper_until_the_backoff_is_over() {
        let start = Instant::now();
        let mut recovery = started_at(start);
        recovery.helper_stopped();
        recovery.next_action(start + seconds(60));
        recovery.helper_stopped();
        recovery.next_action(start + seconds(180));
        recovery.ran_past_deadline(start + seconds(180));

        let actions = [
            recovery.next_action(start + seconds(180) + HUNG_LIMIT),
            recovery.next_action(start + seconds(419)),
            recovery.next_action(start + seconds(420)),
        ];

        assert_eq!(
            actions,
            [
                RecoveryAction::StayDown,
                RecoveryAction::StayDown,
                RecoveryAction::StartHelper(StartReason::Hung)
            ]
        );
    }
}
