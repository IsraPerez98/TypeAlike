//! The wait before the reads of the screen of a user who clicks around in one app without a key. A
//! newer click replaces most of these reads before a key uses them.

use std::mem;

/// The settled reads in a row in one app without a key that start when the input settles. Each
/// later one waits.
const READS_WITHOUT_WAIT: u8 = 2;

/// The settled reads in a row in one app without a key between them, and the wait of the next one.
#[derive(Debug, Default)]
pub(super) struct SettledReads {
    app_id: Option<String>,
    count: u8,
    is_waiting: bool,
}

impl SettledReads {
    /// Notes that the input settled in the app with `app_id`. Another app starts a new count.
    pub(super) fn follow_app(&mut self, app_id: Option<String>) {
        if self.app_id != app_id {
            *self = Self {
                app_id,
                ..Self::default()
            };
        }
    }

    /// Notes a settle that read the screen or prepared a prompt.
    pub(super) fn add(&mut self) {
        self.count = self.count.saturating_add(1);
    }

    /// Whether the next read waits.
    pub(super) fn needs_wait(&self) -> bool {
        self.count >= READS_WITHOUT_WAIT
    }

    pub(super) fn start_wait(&mut self) {
        self.is_waiting = true;
    }

    /// Ends the wait, and returns whether one ran.
    pub(super) fn end_wait(&mut self) -> bool {
        mem::take(&mut self.is_waiting)
    }

    pub(super) fn is_waiting(&self) -> bool {
        self.is_waiting
    }

    /// Starts a new count, as after a key.
    pub(super) fn restart(&mut self) {
        *self = Self::default();
    }
}
