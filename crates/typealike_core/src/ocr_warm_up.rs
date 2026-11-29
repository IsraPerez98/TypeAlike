//! The warm-up of an OCR that loads a model at its first read ([`OcrStart::AfterWarmUp`]).
//!
//! [`OcrStart::AfterWarmUp`]: crate::desktop::OcrStart::AfterWarmUp

/// How far the warm-up of the OCR is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum OcrWarmUp {
    /// No warm-up started, so no load makes a read wait. An OCR that reads at once stays here.
    #[default]
    NotStarted,
    /// The warm-up loads the model of the OCR. Each read waits for that load, which can take
    /// seconds, so TypeAlike reads no OCR until it ends.
    Running,
    /// The warm-up ended. A failed warm-up also ends, and then a read can load the model again.
    Ended,
}

impl OcrWarmUp {
    /// Whether TypeAlike can read the screen with OCR now: while no warm-up runs.
    pub(crate) fn allows_reads(self) -> bool {
        self != Self::Running
    }

    /// Starts the warm-up when none started yet, and tells whether it started now.
    pub(crate) fn start(&mut self) -> bool {
        let is_due = *self == Self::NotStarted;
        if is_due {
            *self = Self::Running;
        }
        is_due
    }

    /// Ends the warm-up, and tells whether a running warm-up ended now.
    pub(crate) fn end(&mut self) -> bool {
        let was_running = *self == Self::Running;
        if was_running {
            *self = Self::Ended;
        }
        was_running
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_running_warm_up_stops_the_reads() {
        let mut warm_up = OcrWarmUp::default();
        let not_started = warm_up.allows_reads();
        warm_up.start();
        let running = warm_up.allows_reads();

        warm_up.end();

        assert_eq!(
            [not_started, running, warm_up.allows_reads()],
            [true, false, true]
        );
    }

    #[test]
    fn warm_up_starts_once() {
        let mut warm_up = OcrWarmUp::default();

        let starts = [warm_up.start(), warm_up.start()];
        warm_up.end();

        assert_eq!([starts[0], starts[1], warm_up.start()], [true, false, false]);
    }

    #[test]
    fn only_the_end_of_a_running_warm_up_counts_as_its_end() {
        let mut warm_up = OcrWarmUp::default();
        let without_start = warm_up.end();
        warm_up.start();

        let ends = [warm_up.end(), warm_up.end()];

        assert_eq!([without_start, ends[0], ends[1]], [false, true, false]);
    }
}
