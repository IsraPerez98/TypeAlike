//! Whether the graphics card that runs the suggestion model is full: the reads of its memory decide
//! when other apps, such as a game, need the memory of the model.

use crate::desktop::GpuMemory;
use crate::hub::ByteSize;
use crate::inference::GPU_MEMORY_MARGIN;

/// The free memory below which a read finds the card full while the model is in memory. When the
/// apps need more memory than the card has, the OS cuts the budget of TypeAlike far below the
/// memory that the apps use, so a full card has no free memory.
pub const LOW_GPU_MEMORY: ByteSize = ByteSize(512 * 1024 * 1024);

/// The reads in a row with less than [`LOW_GPU_MEMORY`] free that make the card full. A game that
/// loads a level takes memory for a short time, and one low read must not unload the model.
pub const LOW_GPU_MEMORY_READS: u32 = 3;

/// Whether the suggestion model is in the memory of the graphics card.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ModelPresence {
    /// The model loaded and is in memory.
    InMemory,
    /// No model is in memory: none is selected, or it is unloaded or failed to load.
    NotInMemory,
}

/// Whether the graphics card has room for the suggestion model.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum GpuMemoryState {
    /// The card has room for the model, or TypeAlike cannot tell.
    #[default]
    HasRoom,
    /// Other apps need the memory of the model.
    Full,
}

/// Follows the reads of the memory of the graphics card and decides whether the card is full.
///
/// - While the model is in memory, the card is full after [`LOW_GPU_MEMORY_READS`] reads in a row
///   with less than [`LOW_GPU_MEMORY`] free. A low read counts only after a read with at least
///   [`GPU_MEMORY_MARGIN`] free since the load, because the model itself can fill a small card.
///   This is the free memory that the card needs again before the model loads again.
/// - While the model is not in memory, a card with room becomes full when its free memory is less
///   than the memory of the model. A full card has room again when its free memory is at least the
///   memory of the model and [`GPU_MEMORY_MARGIN`]. Before a read with the model in memory, the
///   watch does not know that memory, and the card has room.
/// - The memory of the model is the largest memory of TypeAlike since the load, less the memory
///   of TypeAlike now. Windows can move the memory of a background app off a full card, and the
///   memory that the model needs stays the same.
/// - A read without memory of TypeAlike while the model is in memory changes nothing: the OS did
///   not count the memory of TypeAlike.
#[derive(Debug, Default)]
pub(super) struct GpuMemoryWatch {
    state: GpuMemoryState,
    has_had_room_since_load: bool,
    low_reads: u32,
    /// The largest memory that TypeAlike used with the model in memory since the load.
    memory_with_model: Option<ByteSize>,
}

impl GpuMemoryWatch {
    /// Whether the card has room for the model, as the last read decided.
    pub(super) fn state(&self) -> GpuMemoryState {
        self.state
    }

    /// Starts again after a load of the model: the card has room, and the memory of the model is
    /// not known until the next read.
    pub(super) fn on_load(&mut self) {
        *self = Self::default();
    }

    /// Decides whether the card is full after `read`, with the model of `model`.
    pub(super) fn on_read(&mut self, read: GpuMemory, model: ModelPresence) {
        self.state = match model {
            ModelPresence::InMemory => self.state_with_model(read),
            ModelPresence::NotInMemory => self.state_without_model(read),
        };
    }

    fn state_with_model(&mut self, read: GpuMemory) -> GpuMemoryState {
        if read.own == ByteSize(0) {
            return self.state;
        }
        self.memory_with_model = self.memory_with_model.max(Some(read.own));
        if read.free() >= GPU_MEMORY_MARGIN {
            self.has_had_room_since_load = true;
        }
        if read.free() >= LOW_GPU_MEMORY {
            self.low_reads = 0;
            return GpuMemoryState::HasRoom;
        }
        if !self.has_had_room_since_load {
            return GpuMemoryState::HasRoom;
        }
        self.low_reads = self.low_reads.saturating_add(1);
        if self.low_reads >= LOW_GPU_MEMORY_READS {
            GpuMemoryState::Full
        } else {
            GpuMemoryState::HasRoom
        }
    }

    fn state_without_model(&self, read: GpuMemory) -> GpuMemoryState {
        let Some(memory_with_model) = self.memory_with_model else {
            return GpuMemoryState::HasRoom;
        };
        let model_memory = memory_with_model.0.saturating_sub(read.own.0);
        let needed = match self.state {
            GpuMemoryState::HasRoom => model_memory,
            GpuMemoryState::Full => model_memory.saturating_add(GPU_MEMORY_MARGIN.0),
        };
        if read.free().0 >= needed {
            GpuMemoryState::HasRoom
        } else {
            GpuMemoryState::Full
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MEBIBYTE: u64 = 1024 * 1024;
    const BUDGET: ByteSize = ByteSize(15_000 * MEBIBYTE);
    const MODEL: ByteSize = ByteSize(4_000 * MEBIBYTE);
    /// The memory that TypeAlike keeps after an unload: the context of the GPU driver.
    const DRIVER: ByteSize = ByteSize(200 * MEBIBYTE);

    /// A read with `free_mebibytes` free and the model in memory.
    fn read_with_model(free_mebibytes: u64) -> GpuMemory {
        GpuMemory {
            budget: BUDGET,
            used: ByteSize(BUDGET.0 - free_mebibytes * MEBIBYTE),
            own: ByteSize(MODEL.0 + DRIVER.0),
        }
    }

    /// A read with `free_mebibytes` free after the model left memory.
    fn read_without_model(free_mebibytes: u64) -> GpuMemory {
        GpuMemory {
            own: DRIVER,
            ..read_with_model(free_mebibytes)
        }
    }

    fn watch_after_reads(reads: &[GpuMemory]) -> GpuMemoryWatch {
        let mut watch = GpuMemoryWatch::default();
        for read in reads {
            watch.on_read(*read, ModelPresence::InMemory);
        }
        watch
    }

    /// A watch whose card became full with the model in memory.
    fn full_watch() -> GpuMemoryWatch {
        watch_after_reads(&[
            read_with_model(3000),
            read_with_model(100),
            read_with_model(100),
            read_with_model(100),
        ])
    }

    #[test]
    fn card_has_room_before_any_read() {
        let watch = GpuMemoryWatch::default();

        assert_eq!(watch.state(), GpuMemoryState::HasRoom);
    }

    #[test]
    fn card_is_full_after_three_low_reads_in_a_row() {
        let watch = full_watch();

        assert_eq!(watch.state(), GpuMemoryState::Full);
    }

    #[test]
    fn two_low_reads_keep_room() {
        let watch = watch_after_reads(&[read_with_model(3000), read_with_model(100), read_with_model(100)]);

        assert_eq!(watch.state(), GpuMemoryState::HasRoom);
    }

    #[test]
    fn read_with_room_starts_the_count_of_low_reads_again() {
        let watch = watch_after_reads(&[
            read_with_model(3000),
            read_with_model(100),
            read_with_model(100),
            read_with_model(600),
            read_with_model(100),
            read_with_model(100),
        ]);

        assert_eq!(watch.state(), GpuMemoryState::HasRoom);
    }

    #[test]
    fn low_reads_after_a_load_that_filled_the_card_keep_room() {
        let watch = watch_after_reads(&[read_with_model(100), read_with_model(100), read_with_model(100)]);

        assert_eq!(watch.state(), GpuMemoryState::HasRoom);
    }

    #[test]
    fn low_reads_after_a_load_that_left_less_than_the_margin_keep_room() {
        let watch = watch_after_reads(&[
            read_with_model(800),
            read_with_model(100),
            read_with_model(100),
            read_with_model(100),
        ]);

        assert_eq!(watch.state(), GpuMemoryState::HasRoom);
    }

    #[test]
    fn read_without_the_memory_of_typealike_keeps_the_state() {
        let mut watch = full_watch();

        watch.on_read(
            GpuMemory {
                own: ByteSize(0),
                ..read_with_model(5100)
            },
            ModelPresence::InMemory,
        );

        assert_eq!(watch.state(), GpuMemoryState::Full);
    }

    #[test]
    fn read_without_the_memory_of_typealike_keeps_the_memory_of_the_model() {
        let mut watch = full_watch();
        watch.on_read(
            GpuMemory {
                own: ByteSize(0),
                ..read_with_model(3000)
            },
            ModelPresence::InMemory,
        );

        watch.on_read(read_without_model(2000), ModelPresence::NotInMemory);

        assert_eq!(watch.state(), GpuMemoryState::Full);
    }

    #[test]
    fn load_starts_the_count_of_low_reads_again() {
        let mut watch =
            watch_after_reads(&[read_with_model(3000), read_with_model(100), read_with_model(100)]);
        watch.on_load();

        watch.on_read(read_with_model(100), ModelPresence::InMemory);

        assert_eq!(watch.state(), GpuMemoryState::HasRoom);
    }

    #[test]
    fn card_stays_full_while_the_free_memory_does_not_fit_the_model_and_the_margin() {
        let mut watch = full_watch();

        watch.on_read(read_without_model(4800), ModelPresence::NotInMemory);

        assert_eq!(watch.state(), GpuMemoryState::Full);
    }

    #[test]
    fn card_has_room_again_when_the_free_memory_fits_the_model_and_the_margin() {
        let mut watch = full_watch();

        watch.on_read(read_without_model(5100), ModelPresence::NotInMemory);

        assert_eq!(watch.state(), GpuMemoryState::HasRoom);
    }

    #[test]
    fn card_without_a_known_model_memory_has_room() {
        let mut watch = GpuMemoryWatch::default();

        watch.on_read(read_without_model(0), ModelPresence::NotInMemory);

        assert_eq!(watch.state(), GpuMemoryState::HasRoom);
    }

    #[test]
    fn card_that_cannot_fit_the_last_model_is_full_after_another_stop() {
        let mut watch = watch_after_reads(&[read_with_model(3000)]);

        watch.on_read(read_without_model(3500), ModelPresence::NotInMemory);

        assert_eq!(watch.state(), GpuMemoryState::Full);
    }

    #[test]
    fn card_that_fits_the_last_model_without_the_margin_has_room_after_another_stop() {
        let mut watch = watch_after_reads(&[read_with_model(800)]);

        watch.on_read(read_without_model(4500), ModelPresence::NotInMemory);

        assert_eq!(watch.state(), GpuMemoryState::HasRoom);
    }

    #[test]
    fn smaller_memory_of_typealike_keeps_the_largest_memory_of_the_model() {
        let mut watch = watch_after_reads(&[
            read_with_model(3000),
            GpuMemory {
                own: ByteSize(1000 * MEBIBYTE),
                ..read_with_model(3000)
            },
        ]);

        watch.on_read(read_without_model(3500), ModelPresence::NotInMemory);

        assert_eq!(watch.state(), GpuMemoryState::Full);
    }
}
