//! Collects what each new preface of a session is made of, for the suggestion log.

use std::rc::Rc;
use std::time::Duration;

use crate::desktop::{ScreenReadId, Timestamp};
use crate::excerpt::estimated_tokens;
use crate::history::PickedExample;
use crate::log_facts::{
    ExampleFact, LogFact, NewPreface, OtherAppFact, PrefaceCause, PrefaceNumber, PrefaceState, PromptPart,
};
use crate::prompt::Preface;

use super::Engine;
use super::copied_run::CopySources;

/// A preface that the engine built, with its contents for the suggestion log while the log is on.
pub(super) struct BuiltPreface {
    pub(super) preface: Preface,
    pub(super) contents: Option<PrefaceContents>,
}

/// What a preface is made of.
pub(super) struct PrefaceContents {
    /// The text of each part ([`crate::prompt::part_texts`]).
    pub(super) parts: Vec<(PromptPart, String)>,
    /// The window title in the place part.
    pub(super) window_title: Option<String>,
    pub(super) other_apps: Vec<OtherAppFact>,
    pub(super) examples: Vec<ExampleFact>,
    /// The read that gave the screen text.
    pub(super) screen: Option<AnsweredRead>,
    pub(super) built_at: Option<Timestamp>,
}

impl PrefaceContents {
    /// The time from the answer of the read of the screen to the build of the preface.
    fn screen_age(&self) -> Option<Duration> {
        let answered_at = self.screen?.answered_at?;
        Some(Duration::from_secs(
            self.built_at?.0.saturating_sub(answered_at.0),
        ))
    }
}

/// What the suggestion log needs of a preface after the fact of it.
pub(super) struct LoggedPreface {
    pub(super) number: PrefaceNumber,
    pub(super) other_apps: Vec<OtherAppFact>,
    pub(super) sources: CopySources,
}

/// What the suggestion log needs of a request for a suggestion.
pub(super) struct LoggedRequest {
    pub(super) preface: Rc<LoggedPreface>,
    /// The text before the caret in the prompt.
    pub(super) text_before: String,
}

/// The read whose text is the newest screen text, and when its answer came.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct AnsweredRead {
    pub(super) id: ScreenReadId,
    pub(super) answered_at: Option<Timestamp>,
}

/// Returns how the engine picked `example`, a text of `days_ago` days before the preface.
pub(super) fn example_fact(example: &PickedExample, days_ago: Option<u64>) -> ExampleFact {
    ExampleFact {
        days_ago,
        is_same_app: example.is_same_app,
        rule: example.rule,
        rank: example.rank,
    }
}

impl Engine {
    /// Notes the `contents` of a new preface, which the engine built for `cause`, and returns what
    /// the suggestion log needs of it later. `None` while the suggestion log is off.
    pub(super) fn note_new_preface(
        &mut self,
        contents: Option<PrefaceContents>,
        cause: PrefaceCause,
        state: PrefaceState,
    ) -> Option<Rc<LoggedPreface>> {
        let contents = contents?;
        let sources = CopySources::of(&contents);
        let number = PrefaceNumber(self.newest_preface_number.0.wrapping_add(1));
        self.newest_preface_number = number;
        let sizes = contents
            .parts
            .iter()
            .map(|(part, text)| (*part, estimated_tokens(text)))
            .collect();
        self.log_facts.push(LogFact::NewPreface(NewPreface {
            number,
            cause,
            state,
            sizes,
            screen_read: contents.screen.map(|read| read.id),
            screen_age: contents.screen_age(),
            other_apps: contents.other_apps.clone(),
            examples: contents.examples,
        }));
        Some(Rc::new(LoggedPreface {
            number,
            other_apps: contents.other_apps,
            sources,
        }))
    }
}
