//! The level of the OCR for the automatic choice: the Accurate level while its reads on the user's
//! own computer stay fast enough, else the Fast level.

use std::collections::VecDeque;
use std::time::Duration;

use crate::desktop::OcrTime;
use crate::settings::{OcrLevel, OcrLevelChoice};

/// The highest 90th percentile of the times of the Accurate reads at which the automatic choice
/// still reads at the Accurate level.
const ACCURATE_BUDGET: Duration = Duration::from_millis(250);
/// How many of the newest Accurate reads count for the percentile.
const KEPT_ACCURATE_TIMES: usize = 10;
/// While the Accurate reads are too slow, the automatic choice reads once at the Accurate level
/// after this many Fast reads, so that a busy period of the computer does not keep the Fast level.
const FAST_READS_BEFORE_TRIAL: usize = 20;

/// Whether a time ended the warm-up of the Accurate level, with its success or its failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WarmUp {
    /// A warm-up that ran ended now.
    Ended,
    /// No warm-up ended now.
    Unchanged,
}

/// The times of the OCR on this computer, which give the level of the automatic choice.
#[derive(Debug, Default)]
pub(crate) struct OcrSpeed {
    accurate: AccurateSpeed,
}

/// What the automatic choice knows about the Accurate level on this computer.
#[derive(Debug, Default)]
enum AccurateSpeed {
    /// No warm-up of the Accurate level started, so no load makes a Fast read wait.
    #[default]
    Unloaded,
    /// The warm-up loads the model of the Accurate level. Vision makes each other recognition of
    /// the process wait for that load, which can take seconds, so the automatic choice reads no
    /// OCR until it ends.
    Loading,
    /// The warm-up failed, so the automatic choice reads at the Fast level.
    Unavailable,
    /// The newest times of its reads, at most [`KEPT_ACCURATE_TIMES`], are within the budget.
    WithinBudget(VecDeque<Duration>),
    /// Its reads were over the budget. Counts the Fast reads since the last Accurate read.
    OverBudget { fast_reads: usize },
}

impl OcrSpeed {
    /// The level of the next OCR read for `choice`, or `None` when the automatic choice reads no
    /// OCR now: while the warm-up of the Accurate level runs.
    pub(crate) fn level(&self, choice: OcrLevelChoice) -> Option<OcrLevel> {
        let OcrLevelChoice::Fixed(level) = choice else {
            return match self.accurate {
                AccurateSpeed::Loading => None,
                AccurateSpeed::WithinBudget(_) => Some(OcrLevel::Accurate),
                AccurateSpeed::OverBudget { fast_reads } if fast_reads >= FAST_READS_BEFORE_TRIAL => {
                    Some(OcrLevel::Accurate)
                }
                AccurateSpeed::Unloaded | AccurateSpeed::Unavailable | AccurateSpeed::OverBudget { .. } => {
                    Some(OcrLevel::Fast)
                }
            };
        };
        Some(level)
    }

    /// Starts the warm-up of the Accurate level for the automatic choice, when no warm-up started
    /// yet, and returns the level to load.
    pub(crate) fn start_warm_up(&mut self, choice: OcrLevelChoice) -> Option<OcrLevel> {
        let is_due = choice == OcrLevelChoice::Automatic && matches!(self.accurate, AccurateSpeed::Unloaded);
        if is_due {
            self.accurate = AccurateSpeed::Loading;
        }
        is_due.then_some(OcrLevel::Accurate)
    }

    /// Keeps a time that the platform measured, and tells whether it ended a warm-up that ran. An
    /// Accurate read before the end of the warm-up does not count, because its time can include
    /// the load of the model.
    pub(crate) fn on_time(&mut self, time: OcrTime) -> WarmUp {
        let was_loading = matches!(self.accurate, AccurateSpeed::Loading);
        self.keep(time);
        if was_loading && !matches!(self.accurate, AccurateSpeed::Loading) {
            WarmUp::Ended
        } else {
            WarmUp::Unchanged
        }
    }

    fn keep(&mut self, time: OcrTime) {
        match (&mut self.accurate, time) {
            (AccurateSpeed::Unloaded | AccurateSpeed::Loading, OcrTime::AccurateWarmedUp) => {
                self.accurate = AccurateSpeed::WithinBudget(VecDeque::new());
            }
            (AccurateSpeed::Unloaded | AccurateSpeed::Loading, OcrTime::AccurateWarmUpFailed) => {
                self.accurate = AccurateSpeed::Unavailable;
            }
            (
                AccurateSpeed::OverBudget { fast_reads },
                OcrTime::Read {
                    level: OcrLevel::Fast,
                    ..
                },
            ) => *fast_reads += 1,
            (
                AccurateSpeed::WithinBudget(times),
                OcrTime::Read {
                    level: OcrLevel::Accurate,
                    duration,
                },
            ) => {
                if times.len() == KEPT_ACCURATE_TIMES {
                    times.pop_front();
                }
                times.push_back(duration);
                if ninetieth_percentile(times) > ACCURATE_BUDGET {
                    self.accurate = AccurateSpeed::OverBudget { fast_reads: 0 };
                }
            }
            (
                AccurateSpeed::OverBudget { .. },
                OcrTime::Read {
                    level: OcrLevel::Accurate,
                    duration,
                },
            ) => {
                self.accurate = if duration <= ACCURATE_BUDGET {
                    AccurateSpeed::WithinBudget(VecDeque::from([duration]))
                } else {
                    AccurateSpeed::OverBudget { fast_reads: 0 }
                };
            }
            _ => {}
        }
    }
}

/// The 90th percentile of `times`, rounded down to a kept time: one slow time among the 10 newest
/// does not count, nor the slower of 2 times.
fn ninetieth_percentile(times: &VecDeque<Duration>) -> Duration {
    let mut sorted = times.iter().copied().collect::<Vec<_>>();
    sorted.sort_unstable();
    let index = sorted.len().saturating_sub(1) * 9 / 10;
    sorted.get(index).copied().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Times of Vision on an Apple M5 in milliseconds, 2026-11-28, while other programs compiled:
    /// the median and the slowest warm read of 5 captures (Ghostty windows and chat pages in
    /// Chrome) at each level.
    const M5_FAST_TIMES: [u64; 10] = [141, 74, 76, 28, 28, 142, 74, 78, 29, 31];
    const M5_ACCURATE_TIMES: [u64; 10] = [140, 96, 94, 81, 85, 148, 98, 97, 85, 87];
    /// The same captures with `taskpolicy -b`, which keeps the process on the slow cores.
    const BACKGROUND_FAST_TIMES: [u64; 10] = [807, 404, 429, 153, 150, 833, 449, 458, 169, 171];
    const BACKGROUND_ACCURATE_TIMES: [u64; 10] = [566, 407, 394, 320, 308, 705, 447, 415, 335, 350];

    fn read(level: OcrLevel, milliseconds: u64) -> OcrTime {
        OcrTime::Read {
            level,
            duration: Duration::from_millis(milliseconds),
        }
    }

    fn warm_speed_with(accurate_milliseconds: &[u64]) -> OcrSpeed {
        let mut speed = OcrSpeed::default();
        speed.on_time(OcrTime::AccurateWarmedUp);
        for &milliseconds in accurate_milliseconds {
            speed.on_time(read(OcrLevel::Accurate, milliseconds));
        }
        speed
    }

    fn with_fast_reads(mut speed: OcrSpeed, count: usize) -> OcrSpeed {
        for _ in 0..count {
            speed.on_time(read(OcrLevel::Fast, 80));
        }
        speed
    }

    fn automatic_level(speed: &OcrSpeed) -> Option<OcrLevel> {
        speed.level(OcrLevelChoice::Automatic)
    }

    /// Replays 210 OCR reads of the automatic choice after its warm-up. Each read takes the next
    /// time of its level, in turn, from `fast` or `accurate`. Returns the count of Accurate reads.
    fn accurate_reads_in_replay(fast: &[u64], accurate: &[u64]) -> usize {
        let mut speed = warm_speed_with(&[]);
        let mut fast_times = fast.iter().cycle();
        let mut accurate_times = accurate.iter().cycle();
        (0..210)
            .filter(|_| {
                let level = automatic_level(&speed).expect("a warm automatic choice reads");
                let times = match level {
                    OcrLevel::Fast => &mut fast_times,
                    OcrLevel::Accurate => &mut accurate_times,
                };
                speed.on_time(read(level, *times.next().expect("the times repeat")));
                level == OcrLevel::Accurate
            })
            .count()
    }

    #[test]
    fn fixed_choice_reads_at_its_level() {
        let speeds = [OcrSpeed::default(), warm_speed_with(&[900; 10])];

        let levels = speeds.map(|speed| {
            [OcrLevel::Fast, OcrLevel::Accurate].map(|level| speed.level(OcrLevelChoice::Fixed(level)))
        });

        assert_eq!(levels, [[Some(OcrLevel::Fast), Some(OcrLevel::Accurate)]; 2]);
    }

    #[test]
    fn automatic_choice_reads_no_ocr_while_the_accurate_warm_up_runs() {
        let mut speed = OcrSpeed::default();
        let unloaded = automatic_level(&speed);
        speed.start_warm_up(OcrLevelChoice::Automatic);
        speed.on_time(read(OcrLevel::Accurate, 24_000));
        let loading = automatic_level(&speed);

        speed.on_time(OcrTime::AccurateWarmedUp);

        assert_eq!(
            [unloaded, loading, automatic_level(&speed)],
            [Some(OcrLevel::Fast), None, Some(OcrLevel::Accurate)]
        );
    }

    #[test]
    fn only_the_end_of_a_running_warm_up_counts_as_its_end() {
        let mut speed = OcrSpeed::default();
        let without_start = speed.on_time(OcrTime::AccurateWarmUpFailed);
        let mut speed_after_start = OcrSpeed::default();
        speed_after_start.start_warm_up(OcrLevelChoice::Automatic);

        let ends = [
            speed_after_start.on_time(OcrTime::AccurateWarmedUp),
            speed_after_start.on_time(OcrTime::AccurateWarmedUp),
        ];

        assert_eq!(
            [without_start, ends[0], ends[1]],
            [WarmUp::Unchanged, WarmUp::Ended, WarmUp::Unchanged]
        );
        assert_eq!(automatic_level(&speed), Some(OcrLevel::Fast));
    }

    #[test]
    fn failed_warm_up_keeps_the_fast_level() {
        let mut speed = OcrSpeed::default();
        speed.start_warm_up(OcrLevelChoice::Automatic);

        speed.on_time(OcrTime::AccurateWarmUpFailed);

        assert_eq!(automatic_level(&speed), Some(OcrLevel::Fast));
    }

    #[test]
    fn warm_up_starts_once_and_only_for_the_automatic_choice() {
        let mut speed = OcrSpeed::default();

        let starts = [
            OcrLevelChoice::Fixed(OcrLevel::Accurate),
            OcrLevelChoice::Fixed(OcrLevel::Fast),
            OcrLevelChoice::Automatic,
            OcrLevelChoice::Automatic,
        ]
        .map(|choice| speed.start_warm_up(choice));

        assert_eq!(starts, [None, None, Some(OcrLevel::Accurate), None]);
    }

    #[test]
    fn automatic_choice_reads_accurate_while_the_90th_percentile_is_within_the_budget() {
        let speeds = [
            warm_speed_with(&[120, 900]),
            warm_speed_with(&[120, 140, 130, 250, 900, 110, 150, 160, 140, 130]),
        ];

        let levels = speeds.map(|speed| automatic_level(&speed));

        assert_eq!(levels, [Some(OcrLevel::Accurate); 2]);
    }

    #[test]
    fn automatic_choice_reads_fast_when_the_90th_percentile_is_over_the_budget() {
        let speeds = [warm_speed_with(&[300]), warm_speed_with(&[120, 260, 900])];

        let levels = speeds.map(|speed| automatic_level(&speed));

        assert_eq!(levels, [Some(OcrLevel::Fast); 2]);
    }

    #[test]
    fn slow_automatic_choice_reads_accurate_once_after_twenty_fast_reads() {
        let speed = with_fast_reads(warm_speed_with(&[900]), FAST_READS_BEFORE_TRIAL - 1);
        let before_trial = automatic_level(&speed);
        let mut speed = with_fast_reads(speed, 1);
        let trial = automatic_level(&speed);

        speed.on_time(read(OcrLevel::Accurate, 900));

        assert_eq!(
            [before_trial, trial, automatic_level(&speed)],
            [
                Some(OcrLevel::Fast),
                Some(OcrLevel::Accurate),
                Some(OcrLevel::Fast)
            ]
        );
    }

    #[test]
    fn trial_within_the_budget_brings_back_the_accurate_level() {
        let mut speed = with_fast_reads(warm_speed_with(&[900, 900]), FAST_READS_BEFORE_TRIAL);

        speed.on_time(read(OcrLevel::Accurate, 140));

        assert_eq!(automatic_level(&speed), Some(OcrLevel::Accurate));
    }

    #[test]
    fn measured_times_of_a_fast_mac_keep_the_accurate_level() {
        let accurate_reads = accurate_reads_in_replay(&M5_FAST_TIMES, &M5_ACCURATE_TIMES);

        assert_eq!(accurate_reads, 210);
    }

    #[test]
    fn times_on_the_slow_cores_read_accurate_once_in_twenty_one_reads() {
        let accurate_reads = accurate_reads_in_replay(&BACKGROUND_FAST_TIMES, &BACKGROUND_ACCURATE_TIMES);

        assert_eq!(accurate_reads, 210 / 21);
    }
}
