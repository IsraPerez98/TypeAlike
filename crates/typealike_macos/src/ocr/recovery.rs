//! When the recognizer of the OCR starts its helper process, and when it kills it: after a
//! recognition that hangs, after failures in a row, or after the helper stopped. Vision has no call
//! that cancels a recognition or that resets its state, so the only step is a new process. This
//! module decides, and the recognizer runs the actions.

use std::time::{Duration, Instant};

/// The failures in a row after which the recognizer starts a new helper.
const FAILURES_BEFORE_RESTART: u32 = 3;
/// How long a helper can load the model of Vision before it is ready. The first load of the
/// model of a new program took up to 53 s. A recognition that runs past its deadline before the
/// helper is ready can wait for that load, so the recognizer waits for it up to this limit.
pub(super) const LOAD_LIMIT: Duration = Duration::from_mins(2);
/// The least time from the start of a helper to the start of the next one, while no helper
/// answers. It doubles with each start, up to [`MAX_BACKOFF`].
const FIRST_BACKOFF: Duration = Duration::from_mins(1);
const MAX_BACKOFF: Duration = Duration::from_mins(30);

/// What the recognizer does before the next recognition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RecoveryAction {
    /// Runs the recognition on the current helper.
    Run,
    /// Runs no recognition, because a recognition past its deadline still runs in a helper that
    /// loads its model.
    StayBusy,
    /// Runs no recognition, because no helper runs and the backoff is not over.
    StayDown,
    /// Kills the current helper, if one runs, and starts a new one for the recognition.
    StartHelper(StartReason),
}

/// Why the recognizer starts a helper.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StartReason {
    /// No helper ran before.
    First,
    /// A recognition ran past its deadline, so the recognizer killed the helper.
    Hung,
    /// [`FAILURES_BEFORE_RESTART`] recognitions in a row failed.
    Failing,
    /// The helper stopped by itself, or did not start.
    Stopped,
}

/// What the recognizer does with a recognition past its deadline.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum PastDeadlineStep {
    /// Kills the helper, because it was ready, or it loaded for longer than [`LOAD_LIMIT`].
    KillHelper,
    /// Keeps the helper, because the recognition can wait for the load of the model.
    Wait,
}

/// The state of the helper, and the starts since the last answer of Vision.
#[derive(Debug)]
pub(super) struct Recovery {
    state: State,
    is_ready: bool,
    started: Option<Instant>,
    starts: u32,
    next_start: Option<Instant>,
}

#[derive(Debug, Clone, Copy)]
enum State {
    /// No helper runs, for this reason.
    Down(StartReason),
    /// A helper runs, and the last `failures` recognitions in it failed.
    Running { failures: u32 },
    /// A recognition past its deadline still runs in a helper that loads its model.
    Late,
}

impl Recovery {
    pub(super) fn new() -> Self {
        Self {
            state: State::Down(StartReason::First),
            is_ready: false,
            started: None,
            starts: 0,
            next_start: None,
        }
    }

    /// Decides what the recognizer does at `now` before the next recognition.
    pub(super) fn next_action(&mut self, now: Instant) -> RecoveryAction {
        let is_backoff_over = self.next_start.is_none_or(|next| now >= next);
        match self.state {
            State::Down(reason) if is_backoff_over => self.start(now, reason),
            State::Down(_) => RecoveryAction::StayDown,
            State::Running { failures } if failures >= FAILURES_BEFORE_RESTART && is_backoff_over => {
                self.start(now, StartReason::Failing)
            }
            State::Running { .. } => RecoveryAction::Run,
            State::Late if self.has_loaded_too_long(now) && is_backoff_over => {
                self.start(now, StartReason::Hung)
            }
            State::Late => RecoveryAction::StayBusy,
        }
    }

    /// Notes that the helper told that it is ready.
    pub(super) fn helper_ready(&mut self) {
        self.is_ready = true;
    }

    /// Notes that Vision answered with lines, also with none.
    pub(super) fn answered(&mut self) {
        self.state = State::Running { failures: 0 };
        self.is_ready = true;
        self.starts = 0;
        self.next_start = None;
    }

    /// Notes that a recognition failed within its deadline.
    pub(super) fn failed(&mut self) {
        if let State::Running { failures } = &mut self.state {
            *failures = failures.saturating_add(1);
        }
    }

    /// Notes that a recognition ran past its deadline at `now`, and decides what happens to the
    /// helper.
    pub(super) fn ran_past_deadline(&mut self, now: Instant) -> PastDeadlineStep {
        if self.is_ready || self.has_loaded_too_long(now) {
            self.stopped(StartReason::Hung);
            return PastDeadlineStep::KillHelper;
        }
        self.state = State::Late;
        PastDeadlineStep::Wait
    }

    /// Notes that the recognition past its deadline ended.
    pub(super) fn late_recognition_ended(&mut self) {
        self.state = State::Running { failures: 0 };
    }

    /// Notes that the helper stopped by itself, or did not start.
    pub(super) fn helper_stopped(&mut self) {
        self.stopped(StartReason::Stopped);
    }

    fn stopped(&mut self, reason: StartReason) {
        self.state = State::Down(reason);
        self.is_ready = false;
    }

    fn has_loaded_too_long(&self, now: Instant) -> bool {
        self.started
            .is_some_and(|started| now.duration_since(started) >= LOAD_LIMIT)
    }

    fn start(&mut self, now: Instant, reason: StartReason) -> RecoveryAction {
        self.state = State::Running { failures: 0 };
        self.is_ready = false;
        self.started = Some(now);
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
    fn recognition_past_its_deadline_in_a_ready_helper_kills_it() {
        let start = Instant::now();
        let mut recovery = started_at(start);
        recovery.helper_ready();

        let step = recovery.ran_past_deadline(start + seconds(5));

        assert_eq!(step, PastDeadlineStep::KillHelper);
    }

    #[test]
    fn killed_helper_that_answered_before_starts_again_at_once() {
        let start = Instant::now();
        let mut recovery = started_at(start);
        recovery.answered();
        recovery.ran_past_deadline(start + seconds(5));

        let action = recovery.next_action(start + seconds(5));

        assert_eq!(action, RecoveryAction::StartHelper(StartReason::Hung));
    }

    #[test]
    fn recognition_past_its_deadline_waits_for_a_helper_that_loads_its_model() {
        let start = Instant::now();
        let mut recovery = started_at(start);

        let step = recovery.ran_past_deadline(start + seconds(5));

        assert_eq!(
            (step, recovery.next_action(start + seconds(10))),
            (PastDeadlineStep::Wait, RecoveryAction::StayBusy)
        );
    }

    #[test]
    fn helper_that_loads_past_the_load_limit_is_replaced() {
        let start = Instant::now();
        let mut recovery = started_at(start);
        recovery.ran_past_deadline(start + seconds(5));

        let action = recovery.next_action(start + LOAD_LIMIT);

        assert_eq!(action, RecoveryAction::StartHelper(StartReason::Hung));
    }

    #[test]
    fn recognition_past_its_deadline_after_the_load_limit_kills_the_helper() {
        let start = Instant::now();
        let mut recovery = started_at(start);

        let step = recovery.ran_past_deadline(start + LOAD_LIMIT);

        assert_eq!(step, PastDeadlineStep::KillHelper);
    }

    #[test]
    fn end_of_the_late_recognition_runs_the_next_one() {
        let start = Instant::now();
        let mut recovery = started_at(start);
        recovery.ran_past_deadline(start + seconds(5));
        recovery.late_recognition_ended();

        let action = recovery.next_action(start + seconds(6));

        assert_eq!(action, RecoveryAction::Run);
    }
}
