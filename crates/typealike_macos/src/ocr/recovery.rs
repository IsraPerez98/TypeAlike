//! When the recognizer of the OCR gives up on its worker: after a recognition that hangs past a
//! hard limit, or after failures in a row. Vision has no call that cancels a recognition or that
//! resets its state, so the only step is a new worker. This module decides, and the recognizer
//! runs the actions.

use std::time::{Duration, Instant};

/// The failures in a row after which the recognizer replaces its worker.
const FAILURES_BEFORE_REPLACEMENT: u32 = 3;
/// How long a recognition past its deadline runs before the recognizer gives up on it. A load of a
/// model of Vision took up to 53 s, so a recognition that waits for a load stays below it.
const HUNG_LIMIT: Duration = Duration::from_secs(120);
/// The least time from a replacement to the next one. It doubles with each replacement after the
/// last answer of Vision, up to [`MAX_BACKOFF`].
const FIRST_BACKOFF: Duration = Duration::from_secs(60);
const MAX_BACKOFF: Duration = Duration::from_mins(30);
/// The most workers that the recognizer leaves in a hung recognition. Each one keeps its thread
/// and its image until its recognition ends.
pub(super) const MAX_HUNG_WORKERS: usize = 2;

/// What the recognizer does before the next recognition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RecoveryAction {
    /// Runs the recognition on the current worker.
    Run,
    /// Runs no recognition, because a recognition past its deadline still runs.
    StayBusy,
    /// Runs no recognition, and tells that the recognizer stops to replace the workers that hang,
    /// because [`MAX_HUNG_WORKERS`] already hang. It comes once for each recognition that hangs.
    StayOff,
    /// Replaces the worker, then runs the recognition on the new worker.
    ReplaceWorker(ReplaceReason),
}

/// Why the recognizer replaces its worker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ReplaceReason {
    /// A recognition ran past [`HUNG_LIMIT`].
    Hung,
    /// [`FAILURES_BEFORE_REPLACEMENT`] recognitions in a row failed.
    Failing,
}

/// The state of the recognitions of Vision, and the replacements of the worker since the last
/// answer of Vision.
#[derive(Debug)]
pub(super) struct Recovery {
    state: State,
    replacements: u32,
    next_replacement: Option<Instant>,
}

#[derive(Debug, Clone, Copy)]
enum State {
    /// The last recognitions ended within their deadline, the last `failures` of them with an
    /// error.
    Ending { failures: u32 },
    /// The recognition that started at `since` ran past its deadline and still runs.
    Late { since: Instant, has_told_off: bool },
}

impl Recovery {
    pub(super) fn new() -> Self {
        Self {
            state: State::Ending { failures: 0 },
            replacements: 0,
            next_replacement: None,
        }
    }

    /// Decides what the recognizer does at `now` before the next recognition, while
    /// `hung_workers` workers that it gave up on still run their recognition.
    pub(super) fn next_action(&mut self, now: Instant, hung_workers: usize) -> RecoveryAction {
        let is_backoff_over = self.next_replacement.is_none_or(|next| now >= next);
        match self.state {
            State::Ending { failures } if failures >= FAILURES_BEFORE_REPLACEMENT && is_backoff_over => {
                self.replace(now, ReplaceReason::Failing)
            }
            State::Ending { .. } => RecoveryAction::Run,
            State::Late { since, .. } if now.duration_since(since) < HUNG_LIMIT || !is_backoff_over => {
                RecoveryAction::StayBusy
            }
            State::Late { .. } if hung_workers < MAX_HUNG_WORKERS => self.replace(now, ReplaceReason::Hung),
            State::Late {
                since,
                has_told_off: false,
            } => {
                self.state = State::Late {
                    since,
                    has_told_off: true,
                };
                RecoveryAction::StayOff
            }
            State::Late { .. } => RecoveryAction::StayBusy,
        }
    }

    /// Notes that Vision answered with lines, also with none.
    pub(super) fn answered(&mut self) {
        *self = Self::new();
    }

    /// Notes that a recognition failed within its deadline.
    pub(super) fn failed(&mut self) {
        if let State::Ending { failures } = &mut self.state {
            *failures = failures.saturating_add(1);
        }
    }

    /// Notes that the recognition that started at `started` ran past its deadline.
    pub(super) fn ran_past_deadline(&mut self, started: Instant) {
        self.state = State::Late {
            since: started,
            has_told_off: false,
        };
    }

    /// Notes that the recognition past its deadline ended.
    pub(super) fn late_recognition_ended(&mut self) {
        self.state = State::Ending { failures: 0 };
    }

    fn replace(&mut self, now: Instant, reason: ReplaceReason) -> RecoveryAction {
        self.next_replacement = Some(now + backoff(self.replacements));
        self.replacements = self.replacements.saturating_add(1);
        self.state = State::Ending { failures: 0 };
        RecoveryAction::ReplaceWorker(reason)
    }
}

/// The least time after a replacement that follows `replacements` other replacements.
fn backoff(replacements: u32) -> Duration {
    FIRST_BACKOFF
        .saturating_mul(2_u32.saturating_pow(replacements))
        .min(MAX_BACKOFF)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seconds(count: u64) -> Duration {
        Duration::from_secs(count)
    }

    fn failed_times(recovery: &mut Recovery, count: u32) {
        (0..count).for_each(|_| recovery.failed());
    }

    fn replace_for_failures(recovery: &mut Recovery, at: Instant) {
        failed_times(recovery, FAILURES_BEFORE_REPLACEMENT);
        assert_eq!(
            recovery.next_action(at, 0),
            RecoveryAction::ReplaceWorker(ReplaceReason::Failing)
        );
    }

    #[test]
    fn recognitions_run_while_vision_answers() {
        let start = Instant::now();
        let mut recovery = Recovery::new();
        recovery.answered();

        let action = recovery.next_action(start, 0);

        assert_eq!(action, RecoveryAction::Run);
    }

    #[test]
    fn failures_in_a_row_replace_the_worker() {
        let start = Instant::now();
        let mut fewer = Recovery::new();
        let mut enough = Recovery::new();
        failed_times(&mut fewer, FAILURES_BEFORE_REPLACEMENT - 1);
        failed_times(&mut enough, FAILURES_BEFORE_REPLACEMENT);

        let actions = [fewer.next_action(start, 0), enough.next_action(start, 0)];

        assert_eq!(
            actions,
            [
                RecoveryAction::Run,
                RecoveryAction::ReplaceWorker(ReplaceReason::Failing)
            ]
        );
    }

    #[test]
    fn answer_ends_the_streak_of_failures() {
        let start = Instant::now();
        let mut recovery = Recovery::new();
        failed_times(&mut recovery, FAILURES_BEFORE_REPLACEMENT - 1);
        recovery.answered();
        recovery.failed();

        let action = recovery.next_action(start, 0);

        assert_eq!(action, RecoveryAction::Run);
    }

    #[test]
    fn next_replacement_for_failures_waits_for_the_backoff() {
        let start = Instant::now();
        let mut recovery = Recovery::new();
        replace_for_failures(&mut recovery, start);
        failed_times(&mut recovery, FAILURES_BEFORE_REPLACEMENT);

        let actions = [
            recovery.next_action(start + FIRST_BACKOFF.saturating_sub(seconds(1)), 0),
            recovery.next_action(start + FIRST_BACKOFF, 0),
        ];

        assert_eq!(
            actions,
            [
                RecoveryAction::Run,
                RecoveryAction::ReplaceWorker(ReplaceReason::Failing)
            ]
        );
    }

    #[test]
    fn answer_ends_the_backoff() {
        let start = Instant::now();
        let mut recovery = Recovery::new();
        replace_for_failures(&mut recovery, start);
        recovery.answered();
        failed_times(&mut recovery, FAILURES_BEFORE_REPLACEMENT);

        let action = recovery.next_action(start + seconds(1), 0);

        assert_eq!(action, RecoveryAction::ReplaceWorker(ReplaceReason::Failing));
    }

    #[test]
    fn backoff_doubles_with_each_replacement_up_to_its_limit() {
        let replacements = [0, 1, 2, 5, u32::MAX];

        let backoffs = replacements.map(backoff);

        assert_eq!(
            backoffs,
            [seconds(60), seconds(120), seconds(240), MAX_BACKOFF, MAX_BACKOFF]
        );
    }

    #[test]
    fn late_recognition_keeps_the_recognizer_busy_within_the_hung_limit() {
        let start = Instant::now();
        let mut recovery = Recovery::new();
        recovery.ran_past_deadline(start);

        let action = recovery.next_action(start + HUNG_LIMIT.saturating_sub(seconds(1)), 0);

        assert_eq!(action, RecoveryAction::StayBusy);
    }

    #[test]
    fn recognition_past_the_hung_limit_replaces_the_worker() {
        let start = Instant::now();
        let mut recovery = Recovery::new();
        recovery.ran_past_deadline(start);

        let action = recovery.next_action(start + HUNG_LIMIT, 0);

        assert_eq!(action, RecoveryAction::ReplaceWorker(ReplaceReason::Hung));
    }

    #[test]
    fn replacement_of_a_hung_worker_also_waits_for_the_backoff() {
        let start = Instant::now();
        let mut recovery = Recovery::new();
        let third_replacement = start + seconds(180);
        replace_for_failures(&mut recovery, start);
        replace_for_failures(&mut recovery, start + seconds(60));
        replace_for_failures(&mut recovery, third_replacement);
        recovery.ran_past_deadline(third_replacement);

        let actions = [
            recovery.next_action(third_replacement + HUNG_LIMIT, 0),
            recovery.next_action(third_replacement + backoff(2), 0),
        ];

        assert_eq!(
            actions,
            [
                RecoveryAction::StayBusy,
                RecoveryAction::ReplaceWorker(ReplaceReason::Hung)
            ]
        );
    }

    #[test]
    fn too_many_hung_workers_keep_the_recognizer_off_and_tell_it_once() {
        let start = Instant::now();
        let mut recovery = Recovery::new();
        recovery.ran_past_deadline(start);

        let actions = [
            recovery.next_action(start + HUNG_LIMIT, MAX_HUNG_WORKERS),
            recovery.next_action(start + HUNG_LIMIT, MAX_HUNG_WORKERS),
        ];

        assert_eq!(actions, [RecoveryAction::StayOff, RecoveryAction::StayBusy]);
    }

    #[test]
    fn end_of_the_late_recognition_runs_the_next_one() {
        let start = Instant::now();
        let mut recovery = Recovery::new();
        recovery.ran_past_deadline(start);
        recovery.late_recognition_ended();

        let action = recovery.next_action(start + seconds(1), 0);

        assert_eq!(action, RecoveryAction::Run);
    }
}
