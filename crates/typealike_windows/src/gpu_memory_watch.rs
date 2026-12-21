//! Reads the memory of the graphics card every few seconds, and sends each read to the thread of
//! the controller, which decides whether the card is full.
//!
//! - The budget comes from DXGI: the memory that Windows lets TypeAlike use. Windows makes it
//!   smaller while the apps need more memory than the card has.
//! - The memory that all apps use and the memory of TypeAlike come from the performance counters
//!   of the GPU (`GPU Adapter Memory` and `GPU Process Memory`). The free memory that llama.cpp
//!   reads is the budget of TypeAlike alone, and it does not see the memory of other apps.
//! - The card is the hardware adapter with the most memory of its own that has a counter. DXGI
//!   can list a second adapter for one card, and that adapter has no counter.

use std::cmp::Reverse;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use typealike_core::desktop::GpuMemory;
use typealike_core::hub::ByteSize;
use windows::Win32::Foundation::LUID;
use windows::Win32::Graphics::Dxgi::{
    CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, DXGI_MEMORY_SEGMENT_GROUP_LOCAL,
    DXGI_QUERY_VIDEO_MEMORY_INFO, IDXGIAdapter1, IDXGIAdapter3, IDXGIFactory1,
};
use windows::Win32::System::Performance::{
    PDH_CSTATUS_NEW_DATA, PDH_CSTATUS_VALID_DATA, PDH_FMT_COUNTERVALUE, PDH_FMT_LARGE, PDH_HCOUNTER,
    PDH_HQUERY, PdhAddEnglishCounterW, PdhCloseQuery, PdhCollectQueryData, PdhGetFormattedCounterValue,
    PdhOpenQueryW, PdhRemoveCounter,
};
use windows::core::{HSTRING, Interface, PCWSTR};

use crate::mailbox::Mailbox;

const THREAD_NAME: &str = "gpu memory watch";
/// The time between two reads. A game takes seconds to fill the card, and core waits for several
/// low reads in a row before it unloads the model.
const READ_INTERVAL: Duration = Duration::from_secs(5);
/// The status of a performance counter call that worked.
const PDH_SUCCESS: u32 = 0;

/// The thread that reads the memory of the graphics card. Drop stops the thread and waits for it.
#[derive(Debug)]
pub(crate) struct GpuMemoryWatch {
    stop: Option<mpsc::Sender<()>>,
    thread: Option<JoinHandle<()>>,
}

impl GpuMemoryWatch {
    /// Starts the thread, which sends a read of the memory of the graphics card to `reads` at the
    /// start and then each [`READ_INTERVAL`]. Without a graphics card that has memory counters,
    /// the thread sends nothing and stops.
    pub(crate) fn start(reads: Mailbox<GpuMemory>) -> std::io::Result<Self> {
        let (stop, stopped) = mpsc::channel();
        let thread = thread::Builder::new()
            .name(THREAD_NAME.to_owned())
            .spawn(move || watch_gpu_memory(&reads, &stopped))?;
        Ok(Self {
            stop: Some(stop),
            thread: Some(thread),
        })
    }
}

impl Drop for GpuMemoryWatch {
    fn drop(&mut self) {
        drop(self.stop.take());
        if self.thread.take().is_some_and(|thread| thread.join().is_err()) {
            tracing::warn!("the gpu memory watch panicked");
        }
    }
}

/// Reads the memory of the graphics card until `stopped` gets a message or loses its sender.
fn watch_gpu_memory(reads: &Mailbox<GpuMemory>, stopped: &mpsc::Receiver<()>) {
    let Some(mut reader) = GpuMemoryReader::open() else {
        return;
    };
    loop {
        if let Some(read) = reader.read() {
            reads.send(read);
        }
        match stopped.recv_timeout(READ_INTERVAL) {
            Err(RecvTimeoutError::Timeout) => {}
            Ok(()) | Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

/// Why a read of a performance counter failed.
#[derive(Debug, thiserror::Error)]
enum CounterError {
    #[error("a performance counter call failed with status {0:#010x}")]
    Call(u32),
    #[error("a performance counter has no value, status {0:#010x}")]
    NoValue(u32),
    #[error("a performance counter has a negative value")]
    Negative,
}

/// Turns the status of a performance counter call into a result.
fn check(status: u32) -> Result<(), CounterError> {
    if status == PDH_SUCCESS {
        Ok(())
    } else {
        Err(CounterError::Call(status))
    }
}

/// A query of performance counters. Drop closes it with its counters.
#[derive(Debug)]
struct CounterQuery(PDH_HQUERY);

impl CounterQuery {
    fn open() -> Result<Self, CounterError> {
        let mut query = PDH_HQUERY::default();
        // SAFETY: a null data source reads the counters of this computer. `query` outlives the
        // call.
        check(unsafe { PdhOpenQueryW(PCWSTR::null(), 0, &raw mut query) })?;
        Ok(Self(query))
    }

    /// Adds the counter at `path`, in the English names of the counters, so that it works in each
    /// language of Windows.
    fn add_counter(&self, path: &HSTRING) -> Result<PDH_HCOUNTER, CounterError> {
        let mut counter = PDH_HCOUNTER::default();
        // SAFETY: the query is open, and `path` and `counter` outlive the call.
        check(unsafe { PdhAddEnglishCounterW(self.0, path, 0, &raw mut counter) })?;
        Ok(counter)
    }

    /// Takes a new value for each counter of the query.
    fn collect(&self) -> Result<(), CounterError> {
        // SAFETY: the query is open.
        check(unsafe { PdhCollectQueryData(self.0) })
    }
}

impl Drop for CounterQuery {
    fn drop(&mut self) {
        // SAFETY: the query is open, and nothing uses it or its counters after the drop.
        if let Err(error) = check(unsafe { PdhCloseQuery(self.0) }) {
            tracing::warn!(%error, "failed to close the query of the gpu memory counters");
        }
    }
}

/// The value of `counter` at the last collection of its query, as bytes.
fn counter_bytes(counter: PDH_HCOUNTER) -> Result<ByteSize, CounterError> {
    let mut value = PDH_FMT_COUNTERVALUE::default();
    // SAFETY: the counter belongs to an open query, and `value` outlives the call.
    check(unsafe { PdhGetFormattedCounterValue(counter, PDH_FMT_LARGE, None, &raw mut value) })?;
    if value.CStatus != PDH_CSTATUS_VALID_DATA && value.CStatus != PDH_CSTATUS_NEW_DATA {
        return Err(CounterError::NoValue(value.CStatus));
    }
    // SAFETY: `PDH_FMT_LARGE` fills the `largeValue` field of the union.
    let bytes = unsafe { value.Anonymous.largeValue };
    u64::try_from(bytes)
        .map(ByteSize)
        .map_err(|_negative| CounterError::Negative)
}

/// Removes `counter` from its query.
fn remove_counter(counter: PDH_HCOUNTER) {
    // SAFETY: the counter belongs to an open query, and nothing uses it after this call.
    if let Err(error) = check(unsafe { PdhRemoveCounter(counter) }) {
        tracing::debug!(%error, "failed to remove a gpu memory counter");
    }
}

/// The name of the counters of the graphics card with `luid` in the performance counters.
fn adapter_instance(luid: LUID) -> String {
    format!("luid_0x{:08x}_0x{:08x}_phys_0", luid.HighPart, luid.LowPart)
}

/// Reads the memory of one graphics card.
struct GpuMemoryReader {
    adapter: IDXGIAdapter3,
    query: CounterQuery,
    used: PDH_HCOUNTER,
    /// The counter of the memory of TypeAlike. Windows makes it after TypeAlike first uses the
    /// card, so the reader adds it again until it has a value.
    own: Option<PDH_HCOUNTER>,
    own_path: HSTRING,
}

impl GpuMemoryReader {
    /// Opens the reader of the hardware adapter with the most memory of its own that has a
    /// counter, or `None` when no adapter has one.
    fn open() -> Option<Self> {
        let query = CounterQuery::open()
            .inspect_err(|error| tracing::warn!(%error, "failed to open the gpu memory counters"))
            .ok()?;
        for (adapter, luid) in hardware_adapters() {
            let Some(used) = used_counter(&query, luid) else {
                continue;
            };
            let Ok(adapter) = adapter.cast::<IDXGIAdapter3>() else {
                remove_counter(used);
                continue;
            };
            tracing::info!(
                instance = adapter_instance(luid),
                "watching the memory of the graphics card"
            );
            return Some(Self {
                adapter,
                query,
                used,
                own: None,
                own_path: HSTRING::from(format!(
                    "\\GPU Process Memory(pid_{}_{})\\Dedicated Usage",
                    std::process::id(),
                    adapter_instance(luid)
                )),
            });
        }
        tracing::warn!("found no graphics card with memory counters");
        None
    }

    /// Reads the memory of the card, or `None` when the budget or the memory of all apps has no
    /// value. Before TypeAlike first uses the card, its memory is zero.
    fn read(&mut self) -> Option<GpuMemory> {
        if self.own.is_none() {
            self.own = self.query.add_counter(&self.own_path).ok();
        }
        if let Err(error) = self.query.collect() {
            tracing::debug!(%error, "failed to read the gpu memory counters");
            return None;
        }
        let used = counter_bytes(self.used)
            .inspect_err(|error| tracing::debug!(%error, "failed to read the used gpu memory"))
            .ok()?;
        let own = self.own_memory();
        let budget = self.budget()?;
        Some(GpuMemory { budget, used, own })
    }

    /// The memory of TypeAlike, or zero while its counter has no value. A counter without a value
    /// goes, and the next read adds it again.
    fn own_memory(&mut self) -> ByteSize {
        let Some(counter) = self.own else {
            return ByteSize(0);
        };
        counter_bytes(counter).unwrap_or_else(|_no_value| {
            remove_counter(counter);
            self.own = None;
            ByteSize(0)
        })
    }

    fn budget(&self) -> Option<ByteSize> {
        let mut info = DXGI_QUERY_VIDEO_MEMORY_INFO::default();
        // SAFETY: plain call. `info` outlives it.
        let result = unsafe {
            self.adapter
                .QueryVideoMemoryInfo(0, DXGI_MEMORY_SEGMENT_GROUP_LOCAL, &raw mut info)
        };
        result
            .inspect_err(|error| tracing::debug!(%error, "failed to read the gpu memory budget"))
            .ok()?;
        Some(ByteSize(info.Budget))
    }
}

/// The counter of the memory that all apps use on the adapter with `luid`, or `None` when it has
/// no value.
fn used_counter(query: &CounterQuery, luid: LUID) -> Option<PDH_HCOUNTER> {
    let path = HSTRING::from(format!(
        "\\GPU Adapter Memory({})\\Dedicated Usage",
        adapter_instance(luid)
    ));
    let counter = query.add_counter(&path).ok()?;
    if query.collect().is_ok() && counter_bytes(counter).is_ok() {
        Some(counter)
    } else {
        remove_counter(counter);
        None
    }
}

/// The hardware adapters with memory of their own and their ids, the most memory first.
fn hardware_adapters() -> Vec<(IDXGIAdapter1, LUID)> {
    // SAFETY: plain call.
    let factory = match unsafe { CreateDXGIFactory1::<IDXGIFactory1>() } {
        Ok(factory) => factory,
        Err(error) => {
            tracing::warn!(%error, "failed to list the graphics cards");
            return Vec::new();
        }
    };
    let mut adapters = Vec::new();
    for index in 0_u32.. {
        // SAFETY: plain call. The list ends with an error after the last adapter.
        let Ok(adapter) = (unsafe { factory.EnumAdapters1(index) }) else {
            break;
        };
        // SAFETY: plain call.
        let Ok(description) = (unsafe { adapter.GetDesc1() }) else {
            continue;
        };
        let is_software = description.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0.cast_unsigned() != 0;
        if !is_software && description.DedicatedVideoMemory > 0 {
            adapters.push((adapter, description.AdapterLuid, description.DedicatedVideoMemory));
        }
    }
    adapters.sort_by_key(|&(_, _, memory)| Reverse(memory));
    adapters
        .into_iter()
        .map(|(adapter, luid, _)| (adapter, luid))
        .collect()
}
