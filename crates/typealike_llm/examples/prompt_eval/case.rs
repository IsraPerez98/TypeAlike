//! The format of a case file and of the stores of the writers, and the field of a case.

use std::collections::{BTreeMap, BTreeSet};
use std::iter;
use std::path::Path;
use std::time::Duration;

use anyhow::Context;
use serde::Deserialize;
use typealike_core::desktop::{
    Confidence, CopiedText, CursorLook, Desktop, Field, FieldLabels, FieldText, ScreenLine, ScreenRect,
    ScreenText, Surroundings, Timestamp,
};
use typealike_core::history::{HistoryEntry, reply_words_of, typing_context};
use typealike_core::key::Key;
use typealike_core::settings::{HistoryApp, HistoryScope, PersonalizationSettings, Settings};

use crate::arguments::{Replay, SharedHistory};
use crate::read_json_lines;
use crate::score::{CaseKind, WordCounts};

/// The seconds between two reads of the screen of a case that does not give them.
const SCREEN_GAP_SECONDS: u64 = 20;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub id: String,
    app: Option<String>,
    app_id: Option<String>,
    window_title: Option<String>,
    domain: Option<String>,
    field_caption: Option<String>,
    field_name: Option<String>,
    field_placeholder: Option<String>,
    field_help: Option<String>,
    pub before: String,
    #[serde(default)]
    before_enter: Option<String>,
    after: String,
    clipboard: Option<String>,
    pub screen: Option<CaseScreen>,
    /// The screen of the read when the field got the focus, when the read at the first key shows
    /// another screen.
    #[serde(default)]
    focus_screen: Option<CaseScreen>,
    /// The reads of the screen of the same window before `screen`, oldest first.
    #[serde(default)]
    earlier_screens: Vec<CaseScreen>,
    /// The window of the app that the writer used just before the app of the case.
    #[serde(default)]
    previous_screen: Option<CasePreviousScreen>,
    /// The windows of the apps that the writer used before the app of `previous_screen`, oldest
    /// first.
    #[serde(default)]
    older_screens: Vec<CasePreviousScreen>,
    /// The seconds between two reads of the screen, [`SCREEN_GAP_SECONDS`] when the case does not
    /// give them.
    #[serde(default)]
    screen_gap_seconds: Option<u64>,
    /// Whether the field can show text that the platform cannot read, as the editor of VS Code
    /// does while its screen reader mode is off.
    #[serde(default)]
    has_unreadable_text: bool,
    /// Whether the platform reads no text of the field, so that its text shows only on the screen,
    /// as a terminal of Ghostty or Herdr without a caret. The field then hides its text, and the
    /// session takes the typed text from the keys.
    #[serde(default)]
    shows_text_only_on_screen: bool,
    /// The start of `before` that a field that shows its text only on the screen held before the
    /// session, as the input line of `screen` shows it. With the first key as the start of the
    /// session, the eval types only the rest of `before`.
    #[serde(default)]
    typed_before_session: Option<String>,
    #[serde(default)]
    writer: Option<String>,
    #[serde(default)]
    left_out: Option<usize>,
    /// The seconds since the Unix epoch when the user types the case. The history leaves out the
    /// texts of the store that the writer wrote later. Without it, the case is at the time of the
    /// newest text of its history.
    #[serde(default)]
    now: Option<u64>,
    history: Vec<CaseEntry>,
    #[serde(default)]
    pub words: BTreeMap<String, u32>,
    pub next: String,
    #[serde(default)]
    typo: bool,
    #[serde(default)]
    pub fixed: Option<String>,
    /// The texts that no suggestion of a leak case shows. A case with leaks is a leak case.
    #[serde(default)]
    pub leaks: Vec<String>,
    /// The id of the case whose `next` a replay types up to this checkpoint, or `None` when the
    /// eval does not replay the case.
    #[serde(skip)]
    pub reference: Option<String>,
}

impl Case {
    pub fn kind(&self) -> CaseKind {
        if !self.leaks.is_empty() {
            CaseKind::Leak
        } else if self.typo {
            CaseKind::Typo
        } else if self.is_without_new_line() {
            CaseKind::NoNewLine
        } else {
            CaseKind::of(&self.before, &self.next)
        }
    }

    /// Returns the words of `suggestion` against `next`. When text follows the caret on its line,
    /// `next` is all the text up to it, so a word after `next` is wrong.
    pub fn word_counts(&self, suggestion: &str) -> WordCounts {
        let is_caret_inside_line = self
            .after
            .lines()
            .next()
            .is_some_and(|line| !line.trim().is_empty());
        if is_caret_inside_line {
            WordCounts::in_gap(suggestion, &self.next)
        } else {
            WordCounts::of(suggestion, &self.next)
        }
    }

    /// Returns the checkpoints of the case for `replay`: the case itself, then a case for each
    /// place in `next` that `replay` asks at, with the text of `next` up to that place at the end
    /// of `before`. The id of such a case adds `@` and the count of the characters that it moved.
    /// Each checkpoint has text to type after it, and names the case in `reference`. A typo case, a
    /// case with a text before Enter and a case without a next word keep only the case itself,
    /// without a reference.
    pub fn checkpoints(&self, replay: Replay) -> Vec<Self> {
        let is_replayed = replay != Replay::Off
            && !self.typo
            && self.before_enter.is_none()
            && !self.next.trim().is_empty();
        if !is_replayed {
            return vec![self.clone()];
        }
        let reference = Some(self.id.clone());
        let checkpoint_at = |place: Place| Self {
            id: format!("{}@{}", self.id, place.typed),
            before: format!("{}{}", self.before, &self.next[..place.offset]),
            next: self.next[place.offset..].to_owned(),
            reference: reference.clone(),
            ..self.clone()
        };
        iter::once(Self {
            reference: reference.clone(),
            ..self.clone()
        })
        .chain(replay_places(&self.next, replay).map(checkpoint_at))
        .collect()
    }

    /// Whether the case has a text before Enter, and `before` has no line break after that text.
    fn is_without_new_line(&self) -> bool {
        self.before_enter.as_deref().is_some_and(|before_enter| {
            self.before
                .strip_prefix(before_enter)
                .is_none_or(|added| !added.contains('\n'))
        })
    }

    /// Returns the case at its time: its `now`, else the time of the newest text of `history`.
    pub fn at_time_of(&self, history: &[HistoryEntry]) -> Self {
        let newest = history.iter().filter_map(|entry| entry.written_at).max();
        Self {
            now: self.now.or(newest.map(|written_at| written_at.0)),
            ..self.clone()
        }
    }

    /// Returns the screen of the read when the field got the focus.
    pub fn screen_at_focus(&self) -> Option<&CaseScreen> {
        self.focus_screen.as_ref().or(self.screen.as_ref())
    }

    /// Returns the text that the field held before the session, empty when it held none.
    pub fn typed_before_session(&self) -> &str {
        self.typed_before_session.as_deref().unwrap_or_default()
    }

    /// Returns the text before the caret before the last key, and the last key.
    pub fn last_key(&self) -> anyhow::Result<(String, Key)> {
        if let Some(before_enter) = &self.before_enter {
            return Ok((before_enter.clone(), Key::Enter));
        }
        if let Some(before_enter) = self.before.strip_suffix('\n') {
            return Ok((before_enter.to_owned(), Key::Enter));
        }
        let mut before = self.before.clone();
        let last_character = before
            .pop()
            .with_context(|| format!("case {} has no text before the caret", self.id))?;
        Ok((before, Key::Char(last_character)))
    }

    /// Returns the field of the case with `before_caret` as the text before the caret.
    pub fn field(&self, before_caret: String) -> CaseField {
        CaseField {
            surroundings: Surroundings {
                app_name: self.app.clone(),
                app_id: self.app_id.clone(),
                window_title: self.window_title.clone(),
                field_labels: FieldLabels {
                    caption: self.field_caption.clone(),
                    name: self.field_name.clone(),
                    placeholder: self.field_placeholder.clone(),
                    help: self.field_help.clone(),
                },
                domain: self.domain.clone(),
                is_outside_web_pages: false,
                app_path: None,
                field_text: (!self.shows_text_only_on_screen).then(|| FieldText {
                    before_caret,
                    after_caret: self.after.clone(),
                }),
                is_caret_line_hidden: false,
                is_search_field: false,
                has_unreadable_text: self.has_unreadable_text || self.shows_text_only_on_screen,
                shows_text_only_on_screen: self.shows_text_only_on_screen,
                is_window_without_field: false,
            },
            clipboard: self.clipboard.clone(),
            now: self.now.map(Timestamp),
            access: Field::Open,
        }
    }

    /// Returns each earlier screen of the case, oldest first, with `field` at the time of its read.
    /// The reads come one gap of the case apart, and the newest one comes one gap before `field`.
    pub fn earlier_reads(&self, field: &CaseField) -> Vec<(&CaseScreen, CaseField)> {
        let gap = self.screen_gap_seconds.unwrap_or(SCREEN_GAP_SECONDS);
        let mut reads = self
            .earlier_screens
            .iter()
            .rev()
            .zip(1..)
            .map(|(screen, reads_back)| (screen, field.earlier_by(gap.saturating_mul(reads_back))))
            .collect::<Vec<_>>();
        reads.reverse();
        reads
    }

    /// Returns the screen of each app that the writer used before the app of the case, oldest first,
    /// with the field of that app at the time of its read, `age_seconds` before `field`. A web page
    /// has no text field, and the platform gives [`Field::Excluded`] there.
    pub fn previous_reads(&self, field: &CaseField) -> Vec<(&CaseScreen, CaseField)> {
        self.previous_apps()
            .map(|previous| {
                let is_page = previous.domain.is_some();
                let previous_field = CaseField {
                    surroundings: Surroundings {
                        app_name: Some(previous.app.clone()),
                        app_id: Some(previous.app_id.clone()),
                        domain: previous.domain.clone(),
                        field_text: (!is_page).then(FieldText::default),
                        ..Surroundings::default()
                    },
                    clipboard: None,
                    now: field.now,
                    access: if is_page { Field::Excluded } else { Field::Open },
                };
                (&previous.screen, previous_field.earlier_by(previous.age_seconds))
            })
            .collect()
    }

    /// Returns the screen of the window of the app with `app_id` that the writer used before the
    /// app of the case, if any.
    pub fn window_of(&self, app_id: &str) -> Option<&CaseScreen> {
        self.previous_apps()
            .find(|previous| previous.app_id == app_id)
            .map(|previous| &previous.screen)
    }

    /// Whether the case has a previous app, and the app of the case and all its previous apps share
    /// their earlier writing with all apps in `settings`, as the screens of the previous apps need.
    pub fn shares_with_previous_apps(&self, settings: &Settings) -> bool {
        let shares = |app_id: &str| settings.personalization.scope_of(app_id) == HistoryScope::AllApps;
        self.previous_screen.is_some()
            && self.previous_apps().all(|previous| shares(&previous.app_id))
            && self.app_id.as_deref().is_some_and(shares)
    }

    /// The apps that the writer used before the app of the case, oldest first.
    fn previous_apps(&self) -> impl Iterator<Item = &CasePreviousScreen> {
        self.older_screens.iter().chain(&self.previous_screen)
    }
}

/// A place inside the `next` text of a case.
#[derive(Debug, Clone, Copy)]
struct Place {
    /// The characters of `next` before the place.
    typed: usize,
    /// The byte offset of the place in `next`.
    offset: usize,
}

/// Returns the places inside `next` where `replay` asks for a suggestion. Each place has text
/// after it that is not only whitespace.
fn replay_places(next: &str, replay: Replay) -> impl Iterator<Item = Place> {
    next.char_indices().zip(next.chars().skip(1)).zip(1..).filter_map(
        move |(((offset, before), after), typed)| {
            let place = Place {
                typed,
                offset: offset + before.len_utf8(),
            };
            let has_text_after = !next[place.offset..].trim().is_empty();
            (has_text_after && asks_between(replay, before, after)).then_some(place)
        },
    )
}

/// Whether `replay` asks for a suggestion between `before` and `after`, two characters next to
/// each other in `next`.
fn asks_between(replay: Replay, before: char, after: char) -> bool {
    match replay {
        Replay::Off => false,
        Replay::Word => before.is_whitespace() && !after.is_whitespace(),
        Replay::Character => true,
    }
}

/// An earlier text of the writer.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaseEntry {
    text: String,
    app_id: String,
    domain: Option<String>,
    /// The seconds since the Unix epoch when the writer wrote the text, if known.
    #[serde(default)]
    written_at: Option<u64>,
    /// The message that the text answers, if any.
    #[serde(default)]
    reply_to: Option<String>,
    /// The name of the app where the writer wrote the text, which the typing context leaves out.
    #[serde(default)]
    app: Option<String>,
    /// The title of the window where the writer wrote the text, which gives its typing context.
    #[serde(default)]
    window_title: Option<String>,
}

impl CaseEntry {
    fn to_history_entry(&self) -> HistoryEntry {
        HistoryEntry {
            text: self.text.clone(),
            app_id: self.app_id.clone(),
            domain: self.domain.clone(),
            written_at: self.written_at.map(Timestamp),
            reply_to: self.reply_to.as_deref().map(reply_words_of).unwrap_or_default(),
            typing_context: typing_context(self.app.as_deref(), self.window_title.as_deref()),
        }
    }

    /// Whether the writer wrote the text after `now`.
    fn is_after(&self, now: Option<u64>) -> bool {
        self.written_at
            .zip(now)
            .is_some_and(|(written_at, now)| written_at > now)
    }
}

/// Returns the earlier texts of `case`: the texts of its writer in `writers` without the text that
/// it leaves out and the texts written after the time of the case, then its own.
pub fn history_of(
    case: &Case,
    writers: &BTreeMap<String, Vec<CaseEntry>>,
) -> anyhow::Result<Vec<HistoryEntry>> {
    let store = match &case.writer {
        Some(name) => writers
            .get(name)
            .with_context(|| format!("case {} names the unknown writer {name}", case.id))?
            .as_slice(),
        None => &[],
    };
    Ok(store
        .iter()
        .enumerate()
        .filter(|&(index, entry)| Some(index) != case.left_out && !entry.is_after(case.now))
        .map(|(_, entry)| entry)
        .chain(&case.history)
        .map(CaseEntry::to_history_entry)
        .collect())
}

/// Returns `settings` where the app of `case`, its previous app and each app of `history` have the
/// scope that `shared` gives.
pub fn settings_for_case(
    settings: &Settings,
    case: &Case,
    history: &[HistoryEntry],
    shared: SharedHistory,
) -> Settings {
    let scope = match shared {
        SharedHistory::On => HistoryScope::AllApps,
        SharedHistory::Off => HistoryScope::ThisApp,
    };
    let app_ids = history
        .iter()
        .map(|entry| entry.app_id.as_str())
        .chain(case.app_id.as_deref())
        .chain(case.previous_apps().map(|previous| previous.app_id.as_str()))
        .collect::<BTreeSet<_>>();
    let apps = app_ids
        .into_iter()
        .map(|app_id| HistoryApp {
            app_id: app_id.to_owned(),
            app_name: app_id.to_owned(),
            app_path: None,
            scope,
        })
        .collect();
    Settings {
        personalization: PersonalizationSettings {
            apps,
            ..settings.personalization.clone()
        },
        ..settings.clone()
    }
}

/// Reads the store of each writer that `cases` name, from the `writers` folder in `directory`.
pub fn read_writers(directory: &Path, cases: &[Case]) -> anyhow::Result<BTreeMap<String, Vec<CaseEntry>>> {
    let mut writers = BTreeMap::new();
    for name in cases.iter().filter_map(|case| case.writer.as_ref()) {
        if !writers.contains_key(name) {
            let entries = read_json_lines(&directory.join("writers").join(format!("{name}.jsonl")))?;
            writers.insert(name.clone(), entries);
        }
    }
    Ok(writers)
}

/// The window of an app that the writer used before the app of a case.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct CasePreviousScreen {
    app: String,
    app_id: String,
    /// The host of the web page that the writer read there, in no text field.
    #[serde(default)]
    domain: Option<String>,
    /// The text of the window, with the field that had the focus in it.
    screen: CaseScreen,
    /// The seconds between the read of the window and the time of the case.
    age_seconds: u64,
}

/// A frame as `[left, top, right, bottom]`.
type CaseFrame = [i32; 4];

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CaseScreen {
    field: CaseFrame,
    caret: Option<CaseFrame>,
    lines: Vec<CaseLine>,
    /// The blocks that a look at the pixels of the field finds, such as the block cursor of a
    /// terminal. `None` when the read does not look at the pixels.
    #[serde(default)]
    cursor: Option<Vec<CaseFrame>>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct CaseLine {
    text: String,
    frame: CaseFrame,
}

impl CaseScreen {
    pub fn to_screen_text(&self) -> ScreenText {
        ScreenText {
            lines: self
                .lines
                .iter()
                .map(|line| ScreenLine {
                    text: line.text.clone(),
                    confidence: Confidence::CERTAIN,
                    frame: screen_rect(line.frame),
                })
                .collect(),
            caret: self.caret.map(screen_rect),
            field: screen_rect(self.field),
        }
    }

    pub fn to_cursor_look(&self) -> Option<CursorLook> {
        self.cursor.as_ref().map(|blocks| CursorLook {
            field: screen_rect(self.field),
            blocks: blocks.iter().copied().map(screen_rect).collect(),
        })
    }
}

fn screen_rect([left, top, right, bottom]: CaseFrame) -> ScreenRect {
    ScreenRect {
        left,
        top,
        right,
        bottom,
    }
}

/// The focused field of a case.
#[derive(Debug, Clone)]
pub struct CaseField {
    surroundings: Surroundings,
    clipboard: Option<String>,
    now: Option<Timestamp>,
    access: Field,
}

impl CaseField {
    fn earlier_by(&self, seconds: u64) -> Self {
        Self {
            now: self.now.map(|now| Timestamp(now.0.saturating_sub(seconds))),
            ..self.clone()
        }
    }
}

impl Desktop for CaseField {
    fn field(&self) -> Field {
        self.access
    }

    fn surroundings(&self) -> Surroundings {
        self.surroundings.clone()
    }

    fn copied_text(&self) -> Option<CopiedText> {
        Some(CopiedText {
            text: self.clipboard.clone()?,
            age: Some(Duration::ZERO),
        })
    }

    fn now(&self) -> Option<Timestamp> {
        self.now
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn case_of(writer: Option<&str>, texts: &[&str]) -> Case {
        let history = texts
            .iter()
            .map(|text| format!(r#"{{"text": "{text}", "app_id": "mail", "domain": null}}"#))
            .collect::<Vec<_>>()
            .join(",");
        let writer = writer.map_or("null".to_owned(), |name| format!(r#""{name}""#));
        serde_json::from_str(&format!(
            r#"{{"id": "case", "app": null, "app_id": null, "window_title": null, "domain": null,
                "before": "a", "after": "", "clipboard": null, "screen": null, "writer": {writer},
                "history": [{history}], "next": "b"}}"#
        ))
        .unwrap()
    }

    fn texts(entries: &[HistoryEntry]) -> Vec<&str> {
        entries.iter().map(|entry| entry.text.as_str()).collect()
    }

    #[test]
    fn older_apps_come_before_the_previous_app_each_at_its_age() {
        let window = |app_id: &str, domain: &str, age: u64| {
            format!(
                r#"{{"app": "{app_id}", "app_id": "{app_id}", "domain": {domain},
                    "screen": {{"field": [0, 0, 1, 1], "caret": null, "lines": []}}, "age_seconds": {age}}}"#
            )
        };
        let case = serde_json::from_str::<Case>(&format!(
            r#"{{"id": "case", "app": null, "app_id": "chat", "window_title": null, "domain": null,
                "before": "a", "after": "", "clipboard": null, "screen": null, "history": [],
                "older_screens": [{}, {}], "previous_screen": {}, "now": 1000, "next": "b"}}"#,
            window("sheet", "null", 300),
            window("browser", r#""news.example""#, 200),
            window("terminal", "null", 100),
        ))
        .unwrap();

        let reads = case
            .previous_reads(&case.field(String::new()))
            .into_iter()
            .map(|(_, field)| (field.surroundings.app_id.unwrap(), field.access, field.now))
            .collect::<Vec<_>>();

        assert_eq!(
            reads,
            [
                ("sheet".to_owned(), Field::Open, Some(Timestamp(700))),
                ("browser".to_owned(), Field::Excluded, Some(Timestamp(800))),
                ("terminal".to_owned(), Field::Open, Some(Timestamp(900))),
            ]
        );
    }

    #[test]
    fn history_of_a_case_adds_its_texts_after_the_store_of_its_writer() {
        let store = case_of(None, &["old one", "old two"]).history;
        let writers = BTreeMap::from([("ana".to_owned(), store)]);

        let history = history_of(&case_of(Some("ana"), &["new"]), &writers).unwrap();

        assert_eq!(texts(&history), ["old one", "old two", "new"]);
    }

    #[test]
    fn history_of_a_case_leaves_out_the_text_of_the_store_that_it_names() {
        let store = case_of(None, &["old one", "old two", "old three"]).history;
        let writers = BTreeMap::from([("ana".to_owned(), store)]);
        let case = Case {
            left_out: Some(1),
            ..case_of(Some("ana"), &[])
        };

        let history = history_of(&case, &writers).unwrap();

        assert_eq!(texts(&history), ["old one", "old three"]);
    }

    #[test]
    fn history_of_a_case_leaves_out_the_texts_of_the_store_written_after_its_time() {
        let store = dated_texts(&[("before", 100), ("at", 200), ("after", 300)]);
        let writers = BTreeMap::from([("ana".to_owned(), store)]);
        let case = Case {
            now: Some(200),
            ..case_of(Some("ana"), &[])
        };

        let history = history_of(&case, &writers).unwrap();

        assert_eq!(texts(&history), ["before", "at"]);
    }

    #[test]
    fn case_without_a_time_is_at_the_time_of_the_newest_text_of_its_history() {
        let store = dated_texts(&[("older", 300), ("newer", 200)]);
        let writers = BTreeMap::from([("ana".to_owned(), store)]);
        let cases = [
            case_of(Some("ana"), &[]),
            Case {
                now: Some(250),
                ..case_of(Some("ana"), &[])
            },
        ];

        let times = cases.map(|case| case.at_time_of(&history_of(&case, &writers).unwrap()).now);

        assert_eq!(times, [Some(300), Some(250)]);
    }

    fn dated_texts(texts: &[(&str, u64)]) -> Vec<CaseEntry> {
        texts
            .iter()
            .map(|&(text, written_at)| CaseEntry {
                text: text.to_owned(),
                app_id: "mail".to_owned(),
                domain: None,
                written_at: Some(written_at),
                reply_to: None,
                app: None,
                window_title: None,
            })
            .collect()
    }

    fn case_with_earlier_screens(gap: Option<u64>) -> Case {
        let screen = |text: &str| {
            format!(
                r#"{{"field": [0, 200, 500, 240], "caret": null,
                    "lines": [{{"text": "{text}", "frame": [0, 100, 500, 120]}}]}}"#
            )
        };
        let gap = gap.map_or(String::new(), |seconds| {
            format!(r#""screen_gap_seconds": {seconds},"#)
        });
        serde_json::from_str(&format!(
            r#"{{"id": "case", "app": null, "app_id": null, "window_title": null, "domain": null,
                "before": "a", "after": "", "clipboard": null, "screen": null, "now": 10000, {gap}
                "earlier_screens": [{}, {}], "history": [], "next": "b"}}"#,
            screen("older"),
            screen("newer")
        ))
        .unwrap()
    }

    #[test]
    fn earlier_screens_are_read_oldest_first_before_the_case_with_the_gap_of_the_case() {
        let cases = [None, Some(900)].map(case_with_earlier_screens);

        let reads = cases.each_ref().map(|case| {
            case.earlier_reads(&case.field(String::new()))
                .into_iter()
                .map(|(screen, field)| (screen.lines[0].text.as_str(), field.now))
                .collect::<Vec<_>>()
        });

        assert_eq!(
            reads,
            [
                vec![
                    ("older", Some(Timestamp(9_960))),
                    ("newer", Some(Timestamp(9_980)))
                ],
                vec![
                    ("older", Some(Timestamp(8_200))),
                    ("newer", Some(Timestamp(9_100)))
                ],
            ]
        );
    }

    #[test]
    fn earlier_text_keeps_the_words_of_its_answered_message() {
        let case: Case = serde_json::from_str(
            r#"{"id": "case", "app": null, "app_id": null, "window_title": null, "domain": null,
                "before": "a", "after": "", "clipboard": null, "screen": null, "next": "b",
                "history": [{"text": "omw", "app_id": "chat", "domain": null, "reply_to": "Standup in 5?"}]}"#,
        )
        .unwrap();

        let history = history_of(&case, &BTreeMap::new()).unwrap();

        assert_eq!(history[0].reply_to, ["standup"]);
    }

    #[test]
    fn history_of_a_case_without_a_writer_is_its_own() {
        let history = history_of(&case_of(None, &["only"]), &BTreeMap::new()).unwrap();

        assert_eq!(texts(&history), ["only"]);
    }

    #[test]
    fn suggestion_word_after_next_is_wrong_only_with_text_after_the_caret_on_its_line() {
        let cases = [(" of the shade?", 1), ("\nBest,\nNora", 0), ("", 0)];

        let wrong = cases.map(|(after, _)| {
            let case = Case {
                after: after.to_owned(),
                ..case_of(None, &[])
            };
            case.word_counts("b and").wrong
        });

        assert_eq!(wrong, cases.map(|(_, wrong)| wrong));
    }

    #[test]
    fn case_with_leaks_is_a_leak_case_wherever_the_caret_is() {
        let case = Case {
            leaks: vec!["above the field".to_owned()],
            ..case_before("- milk\n- ", Some("- milk"))
        };

        assert_eq!(case.kind(), CaseKind::Leak);
    }

    #[test]
    fn case_with_a_typo_is_a_typo_case_wherever_the_caret_is() {
        let case = Case {
            typo: true,
            ..case_of(None, &[])
        };

        assert_eq!(case.kind(), CaseKind::Typo);
    }

    fn case_before(before: &str, before_enter: Option<&str>) -> Case {
        Case {
            before: before.to_owned(),
            before_enter: before_enter.map(str::to_owned),
            ..case_of(None, &[])
        }
    }

    #[test]
    fn case_that_ends_with_a_line_break_presses_enter_after_the_text_before_it() {
        let case = case_before("Best regards,\n", None);

        assert_eq!(case.last_key().unwrap(), ("Best regards,".to_owned(), Key::Enter));
    }

    #[test]
    fn case_with_the_text_before_enter_presses_enter_after_that_text() {
        let case = case_before("- milk\n- ", Some("- milk"));

        assert_eq!(case.last_key().unwrap(), ("- milk".to_owned(), Key::Enter));
    }

    #[test]
    fn other_case_types_its_last_character() {
        let case = case_before("Best", None);

        assert_eq!(case.last_key().unwrap(), ("Bes".to_owned(), Key::Char('t')));
    }

    #[test]
    fn case_whose_enter_adds_no_line_break_expects_no_suggestion() {
        let cases = [
            case_before("", Some("See you at 8")),
            case_before("- milk\n- ", Some("- milk")),
        ];

        let kinds = cases.map(|case| case.kind());

        assert_eq!(kinds, [CaseKind::NoNewLine, CaseKind::NextWord]);
    }

    fn case_with_next(before: &str, next: &str) -> Case {
        Case {
            before: before.to_owned(),
            next: next.to_owned(),
            ..case_of(None, &[])
        }
    }

    fn places(checkpoints: &[Case]) -> Vec<(&str, &str, &str)> {
        checkpoints
            .iter()
            .map(|checkpoint| {
                (
                    checkpoint.id.as_str(),
                    checkpoint.before.as_str(),
                    checkpoint.next.as_str(),
                )
            })
            .collect()
    }

    #[test]
    fn word_replay_asks_at_the_caret_of_the_case_and_at_the_start_of_each_word_of_next() {
        let case = case_with_next("Thanks for the", " meeting at noon");

        let checkpoints = case.checkpoints(Replay::Word);

        assert_eq!(
            places(&checkpoints),
            [
                ("case", "Thanks for the", " meeting at noon"),
                ("case@1", "Thanks for the ", "meeting at noon"),
                ("case@9", "Thanks for the meeting ", "at noon"),
                ("case@12", "Thanks for the meeting at ", "noon"),
            ]
        );
    }

    #[test]
    fn character_replay_asks_after_each_character_of_next_that_leaves_text_to_type() {
        let case = case_with_next("Se", "ñor ");

        let checkpoints = case.checkpoints(Replay::Character);

        assert_eq!(
            places(&checkpoints),
            [
                ("case", "Se", "ñor "),
                ("case@1", "Señ", "or "),
                ("case@2", "Seño", "r "),
            ]
        );
    }

    #[test]
    fn each_checkpoint_of_a_replay_names_the_case_that_it_replays() {
        let case = case_with_next("a", " b c");

        let checkpoints = case.checkpoints(Replay::Word);

        assert_eq!(
            checkpoints
                .iter()
                .map(|checkpoint| checkpoint.reference.as_deref())
                .collect::<Vec<_>>(),
            [Some("case"), Some("case"), Some("case")]
        );
    }

    #[test]
    fn case_that_the_eval_does_not_replay_is_its_only_checkpoint() {
        let cases = [
            (Replay::Off, case_with_next("a", " b c")),
            (
                Replay::Character,
                Case {
                    typo: true,
                    ..case_with_next("the dle", "ivery soon")
                },
            ),
            (Replay::Character, case_before("- milk\n- ", Some("- milk"))),
            (Replay::Character, case_with_next("See you", " ")),
        ];

        let checkpoints = cases.each_ref().map(|(replay, case)| {
            case.checkpoints(*replay)
                .into_iter()
                .map(|checkpoint| (checkpoint.id, checkpoint.reference))
                .collect::<Vec<_>>()
        });

        assert_eq!(
            checkpoints,
            cases.each_ref().map(|_| vec![("case".to_owned(), None)])
        );
    }

    #[test]
    fn case_with_an_unknown_writer_is_an_error() {
        let history = history_of(&case_of(Some("bob"), &[]), &BTreeMap::new());

        assert!(history.is_err());
    }

    #[test]
    fn each_app_of_a_case_and_of_its_history_gets_the_scope_of_the_option() {
        let mut case = case_of(None, &["one", "two"]);
        case.app_id = Some("com.apple.mail".to_owned());
        let history = [
            HistoryEntry {
                app_id: "com.apple.Notes".to_owned(),
                ..case.history[0].to_history_entry()
            },
            case.history[1].to_history_entry(),
        ];

        let settings = settings_for_case(&Settings::default(), &case, &history, SharedHistory::Off);

        assert_eq!(
            settings
                .personalization
                .apps
                .iter()
                .map(|app| (app.app_id.as_str(), app.scope))
                .collect::<Vec<_>>(),
            [
                ("com.apple.Notes", HistoryScope::ThisApp),
                ("com.apple.mail", HistoryScope::ThisApp),
                ("mail", HistoryScope::ThisApp)
            ]
        );
    }
}
