//! Collects the records that a test writes, as text.

use std::fmt::{Debug, Write as _};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Dispatch, Event, Metadata, Subscriber, subscriber};

/// With one live dispatcher, `tracing` turns a record off for all threads when one without it writes first.
static SECOND_DISPATCH: LazyLock<Dispatch> = LazyLock::new(|| Dispatch::new(Collector(Arc::default())));

/// Returns the records that `write` writes, each as its message and its fields, after the name of
/// its span and a colon when it names one.
pub(super) fn written_by(write: impl FnOnce()) -> Vec<String> {
    LazyLock::force(&SECOND_DISPATCH);
    let written = Arc::<Mutex<Written>>::default();
    subscriber::with_default(Collector(Arc::clone(&written)), write);
    let mut written = written.lock().unwrap_or_else(PoisonError::into_inner);
    std::mem::take(&mut written.records)
}

#[derive(Default)]
struct Written {
    spans: Vec<&'static str>,
    records: Vec<String>,
}

struct Collector(Arc<Mutex<Written>>);

#[derive(Default)]
struct RecordText {
    message: String,
    fields: String,
}

impl Visit for RecordText {
    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        let written = if field.name() == "message" {
            write!(self.message, "{value:?}")
        } else {
            write!(self.fields, " {}={value:?}", field.name())
        };
        written.expect("a string takes each text");
    }
}

impl Subscriber for Collector {
    fn enabled(&self, _metadata: &Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, span: &Attributes<'_>) -> Id {
        let mut written = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        written.spans.push(span.metadata().name());
        Id::from_u64(u64::try_from(written.spans.len()).expect("a test has few spans"))
    }

    fn record(&self, _span: &Id, _values: &Record<'_>) {}

    fn record_follows_from(&self, _span: &Id, _follows: &Id) {}

    fn event(&self, event: &Event<'_>) {
        let mut text = RecordText::default();
        event.record(&mut text);
        let mut written = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let span = event
            .parent()
            .and_then(|parent| usize::try_from(parent.into_u64() - 1).ok())
            .map_or_else(String::new, |index| format!("{}: ", written.spans[index]));
        written
            .records
            .push(format!("{span}{}{}", text.message, text.fields));
    }

    fn enter(&self, _span: &Id) {}

    fn exit(&self, _span: &Id) {}
}
