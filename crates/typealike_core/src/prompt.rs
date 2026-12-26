//! Builds the text the model continues: a preface about the writing, then a heading and the
//! text before the caret. The preface describes and does not give orders, because a base model
//! continues text and does not follow orders. It speaks as the writer, so the model takes the
//! text as the writing of one person and not as a task about a user. It goes from the part that
//! changes least to the part that changes most.

use std::collections::HashSet;
use std::{fmt, iter};

use crate::desktop::{ScreenText, Surroundings};
use crate::excerpt::{estimated_tokens, first_tokens, from_word, last_tokens, one_line};
use crate::inference::{Prompt, TokenCount};
use crate::log_facts::PromptPart;
use crate::place::{self, Format};
use crate::screen::{self, FieldContent, LineScope, NearbyLines};
use crate::settings::{NotesExample, WriterNotes};

/// The start of each preface. The labels of the lines after it depend on it, so the user does not
/// change it. The user writes [`WriterNotes`](crate::settings::WriterNotes) instead.
const FRAME: &str = "I type the text below on my computer, for example an email, a chat \
     message, a note or a document. My writing is clear, natural and correct. It keeps my \
     language, tone and style.";
/// The line just before the text before the caret. Without it, the model reads one or two typed
/// characters as the start of one more line of the preface, and writes a label.
const TEXT_HEADING: &str = "The part of my writing that I am typing now:";
/// The label of the notes of the writer, before the notes in quotes.
const NOTES_LABEL: &str = "Notes about me:";
/// The start of the line that gives the name of the writer, before the name and a period.
const NAME_LINE_START: &str = "My name is ";
/// The label of the line that tells where the user types, before the parts of the place
/// ([`PLACE_PART_LABELS`]).
const PLACE_LABEL: &str = "Where I am typing:";
/// The label of the screen text of the app that the user used just before the app of the field,
/// before the name of that app and its lines in quotes.
const PREVIOUS_APP_LABEL: &str = "The screen of the app that I used just before:";
/// The label of the screen text of each app that the user used before the app of the part above it,
/// before the name of that app and its lines in quotes.
const EARLIER_APP_LABEL: &str = "The screen of the app that I used before that:";
/// The label of the earlier texts of the writer, which come on the lines after it, each with its
/// age ([`age_frame`]).
const EARLIER_WRITING_LABEL: &str = "My earlier writing:";
/// The label of the text on the clipboard, before the text in quotes.
pub(crate) const CLIPBOARD_LABEL: &str = "Text on my clipboard:";
/// The label of the screen text below the field, which comes on the lines after it.
const BELOW_FIELD_LABEL: &str = "Below the field on my screen:";
/// The label of the screen text above the field, which comes on the lines after it.
const ABOVE_FIELD_LABEL: &str = "Above the field on my screen:";
/// The label of the last line above the field that holds a letter, which the preface shows one more
/// time. That line is often the message that the user answers, and its second copy gives it more
/// weight than the older text of the preface. A line without a letter, such as the count of the
/// reactions to a message, tells no topic.
const LAST_LINE_LABEL: &str = "The last line above the field on my screen:";
/// The label of the text after the caret, before the text in quotes.
const AFTER_CARET_LABEL: &str = "The text that comes right after the part that I am typing now:";
/// Each fixed label of the prompt, in the order of the prompt: the labels of the parts of the
/// preface, then the [`TEXT_HEADING`]. Each one starts a frame line ([`Preface::frame_lines`]).
pub(crate) const LABELS: [&str; 11] = [
    NOTES_LABEL,
    PLACE_LABEL,
    PREVIOUS_APP_LABEL,
    EARLIER_APP_LABEL,
    EARLIER_WRITING_LABEL,
    CLIPBOARD_LABEL,
    BELOW_FIELD_LABEL,
    ABOVE_FIELD_LABEL,
    LAST_LINE_LABEL,
    AFTER_CARET_LABEL,
    TEXT_HEADING,
];
/// The words of the labels that name what a part of the preface is about. A text seldom has one of
/// them with two other words of a label in a clause before a colon, as in "The part of my plan:",
/// so only a copy of a label with one of them hides.
pub(crate) const LABEL_TOPIC_WORDS: [&str; 6] =
    ["typing", "screen", "clipboard", "field", "writing", "notes"];
/// The labels of the parts of the place line, in their order: the format of the place, the app,
/// the window title, the name of the field and its hint. Each part is its label,
/// [`PLACE_VALUE_START`] and its value, and [`PLACE_PART_SEPARATOR`] divides the parts.
pub(crate) const PLACE_PART_LABELS: [&str; 5] = ["Format", "App", "Title", "Field", "Hint"];
/// The signs between the label of a part of the place line and its value.
pub(crate) const PLACE_VALUE_START: &str = ": ";
/// The signs between two parts of the place line.
pub(crate) const PLACE_PART_SEPARATOR: &str = "; ";
/// The most estimated tokens of the preface. The text before the caret can use the rest of the
/// context, so a long preface never pushes it out.
const PREFACE_TOKENS: TokenCount = TokenCount(2000);
/// The most estimated tokens of new words, about 3 words, that can wait for a pause of the user. A
/// new prompt while the user types delays the next suggestions by the decode of the prompt.
const FEW_NEW_TOKENS: TokenCount = TokenCount(6);
const NOTES_TOKENS: TokenCount = TokenCount(300);
const NAME_TOKENS: TokenCount = TokenCount(20);
const WINDOW_TITLE_TOKENS: TokenCount = TokenCount(40);
const FIELD_LABEL_TOKENS: TokenCount = TokenCount(40);
const AFTER_CARET_TOKENS: TokenCount = TokenCount(100);
/// In an email reply, the text after the caret holds the quoted message that the user answers.
const EMAIL_AFTER_CARET_TOKENS: TokenCount = TokenCount(300);
const CLIPBOARD_TOKENS: TokenCount = TokenCount(170);
const HISTORY_TOKENS: TokenCount = TokenCount(320);

/// An earlier text of the writer that a prompt shows.
#[derive(Clone)]
pub(crate) struct Example {
    pub(crate) text: String,
    /// The days since the writer wrote the text, if known.
    pub(crate) days_ago: Option<u64>,
}

/// Where the notes of the writer come from.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum NotesOrigin {
    /// The writer wrote the notes or changed them.
    #[default]
    Own,
    /// The notes are the text of an example of the settings in a language of the UI, such as the
    /// default notes ([`NotesExample`](crate::settings::NotesExample)). The writer did not write
    /// them, so they are a part of the frame of the prompt, which a suggestion must not copy.
    Example,
}

impl NotesOrigin {
    /// Returns where `notes` come from.
    pub(crate) fn of(notes: &WriterNotes) -> Self {
        if NotesExample::is_example_text(notes) {
            Self::Example
        } else {
            Self::Own
        }
    }
}

/// What TypeAlike knows about the person who writes. `Debug` shows only the length of each text
/// and the number of examples, so logs never hold what the user wrote.
#[derive(Clone, Default)]
pub(crate) struct Writer<'text> {
    /// The notes that the writer gives about themself.
    pub(crate) notes: &'text str,
    /// Where the `notes` come from.
    pub(crate) notes_origin: NotesOrigin,
    /// The name of the writer.
    pub(crate) name: &'text str,
    /// Earlier texts of the writer, oldest first.
    pub(crate) examples: Vec<Example>,
}

impl fmt::Debug for Writer<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("Writer")
            .field("notes", &self.notes.chars().count())
            .field("name", &self.name.chars().count())
            .field("examples", &self.examples.len())
            .field("notes_origin", &self.notes_origin)
            .finish()
    }
}

/// The text near the field on the screen that a preface shows, and the most estimated tokens that
/// it can use.
#[derive(Clone, Copy)]
pub(crate) struct ScreenPart<'text> {
    pub(crate) text: &'text ScreenText,
    pub(crate) max_tokens: TokenCount,
    /// The lines above the field that the last preface in the field showed, in reading order.
    pub(crate) shown_above: &'text [String],
    /// The text that the user typed before the caret, which the lines of a field that hides its
    /// text can show again.
    pub(crate) typed: &'text str,
}

/// The lines of the screen of an app that the user used before the app of the field, which a preface
/// shows after the place. `Debug` shows only the length of each text, so logs never hold the text
/// on the screen.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct PreviousScreen {
    /// The name of that app, as the user knows it.
    pub(crate) app_name: Option<String>,
    /// The lines of its window nearest to its field, in reading order.
    pub(crate) lines: String,
}

impl fmt::Debug for PreviousScreen {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("PreviousScreen")
            .field(
                "app_name",
                &self.app_name.as_ref().map(|name| name.chars().count()),
            )
            .field("lines", &self.lines.chars().count())
            .finish()
    }
}

/// What the model reads before the text.
#[derive(PartialEq, Eq)]
pub(crate) struct Preface {
    pub(crate) text: String,
    /// The lines that the prompt writes itself around the texts of `text`, such as the [`FRAME`]
    /// and the labels, then the [`TEXT_HEADING`]. A text of the preface holds what the writer
    /// wrote or saw, so no line holds it. The notes of an example ([`NotesOrigin::Example`]) are
    /// the exception, because the writer did not write them. The place line keeps only its
    /// [`PLACE_LABEL`], because the window title and the labels of the field are text that the
    /// writer can type. The placeholder of the field is the exception, because the field shows it
    /// only while it is empty.
    pub(crate) frame_lines: Vec<String>,
    /// The name of the field when the place line shows it. Some apps give their placeholder as the
    /// name of the field, so a suggestion must not start an empty field as the name starts.
    pub(crate) field_name: Option<String>,
    /// The screens of the other apps that the preface got, the newest first. Each new preface of the
    /// session gets them again, so that this part of the prompt stays the same for the whole
    /// session.
    pub(crate) previous_screens: Vec<PreviousScreen>,
    /// The last line above the field that the preface shows on its own.
    last_line_above: Option<String>,
    /// The lines above and below the field that the preface shows.
    screen_lines: Vec<String>,
    /// The words of the parts of the preface without the earlier texts, in lowercase.
    words_outside_examples: HashSet<String>,
}

/// Whether `frame_line` is the line that gives the name of the writer ([`NAME_LINE_START`]).
pub(crate) fn is_name_line(frame_line: &str) -> bool {
    frame_line.starts_with(NAME_LINE_START) && frame_line.ends_with('.')
}

impl Preface {
    /// Returns the name of the writer that the frame gives, if any.
    pub(crate) fn writer_name(&self) -> Option<&str> {
        self.frame_lines
            .iter()
            .find_map(|line| line.strip_prefix(NAME_LINE_START)?.strip_suffix('.'))
    }

    /// Whether the preface tells the model more than `older` does, where the user typed `typed`
    /// before the caret: a new last line above the field ([`Self::has_new_last_line_since`]), or
    /// more than [`FEW_NEW_TOKENS`] of new words. The words of the earlier texts do not count.
    pub(crate) fn has_news_since(&self, older: &Self, typed: &str) -> bool {
        let new_tokens = self
            .words_outside_examples
            .difference(&older.words_outside_examples)
            .map(|word| estimated_tokens(word).0)
            .sum::<u32>();
        self.has_new_last_line_since(older, typed) || new_tokens > FEW_NEW_TOKENS.0
    }

    /// Whether the last line above the field is new, as after a new message: it is not the last line
    /// of `older`, and `older` shows its text fewer times. Thus a last line that goes away or comes
    /// back is not new, but a new message with the text of an older message is. A line is also new
    /// when `older` has the typed line of a terminal in its place.
    fn has_new_last_line_since(&self, older: &Self, typed: &str) -> bool {
        self.last_line_above.as_ref().is_some_and(|line| {
            older.last_line_above.as_ref() != Some(line)
                && (self.times_on_screen(line) > older.times_on_screen(line)
                    || older.shows_as_last_line(typed))
        })
    }

    /// Whether the last line above the field is a part of `typed`, without its prompt mark.
    fn shows_as_last_line(&self, typed: &str) -> bool {
        self.last_line_above
            .as_ref()
            .is_some_and(|line| one_line(typed).contains(screen::without_prompt_mark(line)))
    }

    /// The lines above and below the field that the preface shows.
    pub(crate) fn screen_lines(&self) -> &[String] {
        &self.screen_lines
    }

    /// The number of the lines of the screen part that hold the text of `line`.
    fn times_on_screen(&self, line: &str) -> usize {
        self.screen_lines
            .iter()
            .filter(|shown| shown.as_str() == line)
            .count()
    }
}

/// The text of the preface of [`preface_with_screen_lines`].
#[cfg(test)]
pub(crate) fn preface(
    writer: &Writer<'_>,
    surroundings: &Surroundings,
    clipboard: Option<&str>,
    screen: Option<ScreenPart<'_>>,
) -> String {
    preface_with_screen_lines(writer, surroundings, clipboard, screen, Vec::new())
        .0
        .text
}

/// Returns what the model reads before the text, with its frame lines, and the lines above the
/// field on the screen that it shows, in reading order. The preface has the [`FRAME`], the notes
/// of the `writer` on one line, the place where the user types, the `previous_screens`, the newest
/// first, the earlier texts of the `writer` with their age, the `clipboard` text, the text below
/// the field on the `screen`, the text above the field, its last line one more time and the text
/// after the caret. The previous screens come before the parts that change while the user types.
/// The text above the field comes late, so the messages of a chat come just before the reply. The
/// text after the caret comes last, next to the heading, so that the model writes text that leads
/// into it. Each part that is empty is left out. The parts fill [`PREFACE_TOKENS`] in the order of
/// their priority: the frame, the notes, the text after the caret, the place, the whole newest
/// previous screen or none of it, the screen, the earlier texts and the clipboard. The other
/// previous screens come on top of [`PREFACE_TOKENS`], so that they take no text from another part.
pub(crate) fn preface_with_screen_lines(
    writer: &Writer<'_>,
    surroundings: &Surroundings,
    clipboard: Option<&str>,
    screen: Option<ScreenPart<'_>>,
    previous_screens: Vec<PreviousScreen>,
) -> (Preface, Vec<String>) {
    let parts = budgeted_parts(writer, surroundings, clipboard, screen, &previous_screens);
    let screen_lines_above = parts.above.clone();
    let mut preface = preface_of(parts);
    preface.previous_screens = previous_screens;
    (preface, screen_lines_above)
}

/// Returns the text of each part of the preface that [`preface_with_screen_lines`] builds from the
/// same arguments, in the order of the prompt, without the labels and without the empty parts.
pub(crate) fn part_texts(
    writer: &Writer<'_>,
    surroundings: &Surroundings,
    clipboard: Option<&str>,
    screen: Option<ScreenPart<'_>>,
    previous_screens: &[PreviousScreen],
) -> Vec<(PromptPart, String)> {
    let parts = budgeted_parts(writer, surroundings, clipboard, screen, previous_screens);
    let writer_name = parts
        .name
        .as_deref()
        .and_then(|line| line.strip_prefix(NAME_LINE_START)?.strip_suffix('.'));
    let examples = parts.examples.iter().map(|&(text, _)| text).collect::<Vec<_>>();
    let other_apps = (1..)
        .map(PromptPart::OtherApp)
        .zip(parts.previous_screens.into_iter().map(Some));
    let own_parts = [
        (PromptPart::Frame, Some(FRAME.to_owned())),
        (PromptPart::Notes, parts.notes),
        (PromptPart::WriterName, writer_name.map(str::to_owned)),
        (PromptPart::Place, parts.place),
    ];
    let later_parts = [
        (PromptPart::EarlierWriting, Some(examples.join("\n"))),
        (PromptPart::Clipboard, parts.clipboard.map(str::to_owned)),
        (PromptPart::BelowField, Some(parts.below)),
        (PromptPart::AboveField, Some(parts.above.join("\n"))),
        (PromptPart::LastLineAbove, parts.last_line_above),
        (PromptPart::AfterCaret, parts.after_caret.map(str::to_owned)),
    ];
    own_parts
        .into_iter()
        .chain(other_apps)
        .chain(later_parts)
        .filter_map(|(part, text)| Some((part, text.filter(|text| !text.is_empty())?)))
        .collect()
}

/// Returns the window title of `surroundings` as the place line shows it, if any.
pub(crate) fn shown_title(surroundings: &Surroundings) -> Option<String> {
    budgeted_line(surroundings.window_title.as_deref(), WINDOW_TITLE_TOKENS)
}

/// The parts of a preface after their cut to the budget, before their layout.
struct PrefaceParts<'text> {
    notes: Option<String>,
    /// The notes again when they are a part of the frame ([`NotesOrigin::Example`]).
    frame_notes: Option<String>,
    /// The placeholder of the field when the place line shows it ([`shown_label`]). A field shows
    /// its placeholder only while it is empty, so the writer does not type it, and a copy of it is
    /// no writing.
    placeholder: Option<String>,
    /// The name of the field when the place line shows it.
    field_name: Option<String>,
    name: Option<String>,
    place: Option<String>,
    previous_screens: Vec<String>,
    examples: Vec<(&'text str, Option<u64>)>,
    clipboard: Option<&'text str>,
    below: String,
    after_caret: Option<&'text str>,
    above: Vec<String>,
    last_line_above: Option<String>,
}

impl PrefaceParts<'_> {
    /// Returns the words of the parts that can change during a session, without the examples.
    fn words_outside_examples(&self) -> HashSet<String> {
        [
            self.place.as_deref(),
            self.clipboard,
            Some(&self.below),
            self.after_caret,
        ]
        .into_iter()
        .flatten()
        .chain(self.above.iter().map(String::as_str))
        .flat_map(|text| text.split(|character: char| !character.is_alphanumeric()))
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
        .collect()
    }
}

/// Returns the parts of the preface, each cut to its cap and to what is left of
/// [`PREFACE_TOKENS`]. The parts take the budget in the order of their priority.
fn budgeted_parts<'text>(
    writer: &'text Writer<'_>,
    surroundings: &'text Surroundings,
    clipboard: Option<&'text str>,
    screen: Option<ScreenPart<'_>>,
    previous_screens: &[PreviousScreen],
) -> PrefaceParts<'text> {
    let mut budget = Budget(PREFACE_TOKENS);
    budget.spend(FRAME);
    let notes = budgeted_line(Some(writer.notes), NOTES_TOKENS)
        .map(|line| budget.take_start(&line, NOTES_TOKENS).to_owned());
    let name = budgeted_line(Some(writer.name), NAME_TOKENS).map(|name| {
        let line = format!("{NAME_LINE_START}{name}.");
        budget.spend(&line);
        line
    });
    let after_caret = surroundings
        .field_text
        .as_ref()
        .map(|field_text| budget.take_start(field_text.after_caret.trim(), after_caret_tokens(surroundings)));
    let place = place_line(surroundings).map(|line| budget.take_start(&line, PREFACE_TOKENS).to_owned());
    let mut previous_screens = previous_screens
        .iter()
        .filter_map(previous_line)
        .collect::<Vec<_>>();
    let has_room = previous_screens
        .first()
        .is_some_and(|newest| budget.take_whole(newest).is_some());
    if !has_room {
        previous_screens.clear();
    }
    let placeholder = shown_label(
        surroundings,
        surroundings.field_labels.placeholder.as_deref(),
        place.as_deref(),
    );
    let field_name = shown_label(
        surroundings,
        surroundings.field_labels.name.as_deref(),
        place.as_deref(),
    );
    let nearby = screen
        .map(|screen| nearby_lines(screen, surroundings, budget.left(screen.max_tokens)))
        .unwrap_or_default();
    let below = nearby.below.join("\n");
    budget.spend(&nearby.above.join("\n"));
    budget.spend(&below);
    let knows_caret_row = screen.is_some_and(|screen| {
        screen::knows_caret_row(screen.text, FieldContent::of(surroundings, screen.typed))
    });
    let last_line_above = nearby
        .above
        .iter()
        .rev()
        .find(|line| line.chars().any(char::is_alphabetic))
        .filter(|_| knows_caret_row)
        .and_then(|line| budget.take_whole(line))
        .map(str::to_owned);
    let examples = budget.take_examples(&writer.examples);
    let clipboard = clipboard.map(|text| budget.take_start(text.trim(), CLIPBOARD_TOKENS));
    let frame_notes = notes
        .clone()
        .filter(|_| writer.notes_origin == NotesOrigin::Example);
    PrefaceParts {
        notes,
        frame_notes,
        placeholder,
        field_name,
        name,
        place,
        previous_screens,
        examples,
        clipboard,
        below,
        after_caret,
        above: nearby.above,
        last_line_above,
    }
}

/// Returns the lines of the `screen` part around the field of `surroundings` that fit in `budget`.
/// In a chat or an email app, the lines that the last preface in the field showed above it stay
/// first while they can.
fn nearby_lines(screen: ScreenPart<'_>, surroundings: &Surroundings, budget: TokenCount) -> NearbyLines {
    let field = FieldContent::of(surroundings, screen.typed);
    match LineScope::of(surroundings) {
        LineScope::Column => screen::nearby_lines_from(screen.shown_above, screen.text, field, budget),
        LineScope::Window => screen::nearby_lines(screen.text, field, budget, LineScope::Window),
    }
}

/// Returns the most estimated tokens of the text after the caret in the field of `surroundings`.
fn after_caret_tokens(surroundings: &Surroundings) -> TokenCount {
    if Format::of(surroundings) == Some(Format::Email) {
        EMAIL_AFTER_CARET_TOKENS
    } else {
        AFTER_CARET_TOKENS
    }
}

/// Returns the preface of the `parts` in reading order after the [`FRAME`], without the empty
/// parts. Each line starts with the part that the prompt writes itself, its frame line.
fn preface_of(parts: PrefaceParts<'_>) -> Preface {
    let words_outside_examples = parts.words_outside_examples();
    let last_line_above = parts.last_line_above.clone();
    let screen_lines = parts
        .above
        .iter()
        .map(String::as_str)
        .chain(parts.below.lines())
        .map(str::to_owned)
        .collect();
    let quoted = |label: &str, text: &str| (format!("{label} "), format!("“{text}”"));
    // A closing quote of the screen text before the heading makes the model close the typed text.
    let under = |label: &str, text: &str| (label.to_owned(), format!("\n{text}"));
    // A quote just after an earlier text makes the model end the typed text with a quote.
    let examples = parts.examples.iter().map(|&(text, days_ago)| {
        (
            days_ago.map_or_else(String::new, age_frame),
            format!("“{text}\n”"),
        )
    });
    let lines = [(FRAME.to_owned(), String::new())]
        .into_iter()
        .chain(parts.notes.map(|text| quoted(NOTES_LABEL, &text)))
        .chain(parts.name.map(|line| (line, String::new())))
        .chain(
            parts
                .place
                .filter(|line| !line.is_empty())
                .map(|line| (PLACE_LABEL.to_owned(), format!(" {line}"))),
        )
        .chain(
            parts
                .previous_screens
                .into_iter()
                .zip(iter::once(PREVIOUS_APP_LABEL).chain(iter::repeat(EARLIER_APP_LABEL)))
                .map(|(line, label)| (label.to_owned(), line)),
        )
        .chain((!parts.examples.is_empty()).then(|| (EARLIER_WRITING_LABEL.to_owned(), String::new())))
        .chain(examples)
        .chain(
            parts
                .clipboard
                .and_then(non_empty)
                .map(|text| quoted(CLIPBOARD_LABEL, text)),
        )
        .chain(non_empty(&parts.below).map(|text| under(BELOW_FIELD_LABEL, text)))
        .chain(non_empty(&parts.above.join("\n")).map(|text| under(ABOVE_FIELD_LABEL, text)))
        .chain(parts.last_line_above.map(|line| under(LAST_LINE_LABEL, &line)))
        .chain(
            parts
                .after_caret
                .and_then(non_empty)
                .map(|text| quoted(AFTER_CARET_LABEL, text)),
        )
        .collect::<Vec<_>>();
    let text = lines
        .iter()
        .map(|(frame, rest)| format!("{frame}{rest}"))
        .collect::<Vec<_>>()
        .join("\n");
    let frame_lines = lines
        .into_iter()
        .map(|(frame, _)| frame)
        .filter(|frame| !frame.is_empty())
        .chain(parts.frame_notes)
        .chain(parts.placeholder)
        .chain([TEXT_HEADING.to_owned()])
        .collect();
    Preface {
        text,
        frame_lines,
        field_name: parts.field_name,
        previous_screens: Vec::new(),
        last_line_above,
        screen_lines,
        words_outside_examples,
    }
}

/// Returns the text after the label of the screen of an app: the name of the app, then the lines of
/// `previous` in quotes, with the closing quote on its own line as after an earlier text. `None`
/// when it has no lines.
fn previous_line(previous: &PreviousScreen) -> Option<String> {
    let lines = non_empty(previous.lines.trim())?;
    let app_name = budgeted_line(previous.app_name.as_deref(), WINDOW_TITLE_TOKENS)
        .map_or_else(String::new, |name| format!(" {name}"));
    Some(format!("{app_name}\n“{lines}\n”"))
}

/// Returns the frame of an earlier text of `days_ago` days before the text: its age in brackets and
/// a space.
fn age_frame(days_ago: u64) -> String {
    format!("({}) ", age_label(days_ago))
}

/// Whether `text` is how long ago an earlier text is, as the preface writes it ([`age_label`]),
/// such as "today" or "4 days ago".
pub(crate) fn is_age_label(text: &str) -> bool {
    let number = text
        .split(' ')
        .next()
        .and_then(|first_word| first_word.parse::<u64>().ok());
    let weeks_in_days = number.map(|weeks| weeks.saturating_mul(7));
    [Some(0), Some(1), number, weeks_in_days]
        .into_iter()
        .flatten()
        .any(|days_ago| age_label(days_ago) == text)
}

/// Returns how long ago a text of `days_ago` days is, in words.
fn age_label(days_ago: u64) -> String {
    match days_ago {
        0 => "today".to_owned(),
        1 => "yesterday".to_owned(),
        2..14 => format!("{days_ago} days ago"),
        _ => format!("{} weeks ago", days_ago / 7),
    }
}

/// The estimated tokens that the preface can still use.
struct Budget(TokenCount);

impl Budget {
    /// Returns the tokens that a part with the most tokens `cap` can use.
    fn left(&self, cap: TokenCount) -> TokenCount {
        cap.min(self.0)
    }

    /// Returns the start of `text` that fits in `cap` and in the budget, and spends its tokens.
    fn take_start<'text>(&mut self, text: &'text str, cap: TokenCount) -> &'text str {
        let kept = first_tokens(text, self.left(cap));
        self.spend(kept);
        kept
    }

    /// Returns all of `text` when it fits in the budget, and spends its tokens.
    fn take_whole<'text>(&mut self, text: &'text str) -> Option<&'text str> {
        let fits = estimated_tokens(text) <= self.0;
        fits.then(|| {
            self.spend(text);
            text
        })
    }

    /// Returns the ends of `examples` that fit in [`HISTORY_TOKENS`] and in the budget, each from
    /// the start of a word with its days ago, and spends their tokens. The newest examples keep
    /// the most text.
    fn take_examples<'text>(&mut self, examples: &'text [Example]) -> Vec<(&'text str, Option<u64>)> {
        let mut left = self.left(HISTORY_TOKENS);
        let mut kept = examples
            .iter()
            .rev()
            .map(|example| {
                let end = from_word(&example.text, last_tokens(&example.text, left));
                left = TokenCount(left.0.saturating_sub(estimated_tokens(end).0));
                self.spend(end);
                (end, example.days_ago)
            })
            .filter(|(end, _)| !end.is_empty())
            .collect::<Vec<_>>();
        kept.reverse();
        kept
    }

    fn spend(&mut self, text: &str) {
        self.0 = TokenCount(self.0.0.saturating_sub(estimated_tokens(text).0));
    }
}

/// Returns the prompt that continues `text_before` after `preface`, with a blank line and the
/// [`TEXT_HEADING`] between them.
pub(crate) fn prompt(preface: &str, text_before: &str) -> Prompt {
    Prompt(format!("{preface}\n\n{TEXT_HEADING}\n{text_before}"))
}

/// Where the user types, as one line of labeled parts. A window title that names the app stands
/// without the app. The first label of the field names it, and its other labels give a hint.
fn place_line(surroundings: &Surroundings) -> Option<String> {
    let app = budgeted_line(surroundings.app_name.as_deref(), PREFACE_TOKENS);
    let title = shown_title(surroundings);
    let names_app = matches!((&app, &title), (Some(app), Some(title))
        if title.to_lowercase().contains(&app.to_lowercase()));
    let mut labels = place::field_labels(surroundings).into_iter();
    let field = labels.next();
    let hint = labels.collect::<Vec<_>>().join(", ");
    let values = [
        Format::of(surroundings).map(|format| format.name().to_owned()),
        app.filter(|_| !names_app),
        title,
        budgeted_line(field.as_deref(), FIELD_LABEL_TOKENS),
        budgeted_line(Some(&hint), FIELD_LABEL_TOKENS),
    ];
    let line = PLACE_PART_LABELS
        .into_iter()
        .zip(values)
        .filter_map(|(label, value)| Some(format!("{label}{PLACE_VALUE_START}{}", value?)))
        .collect::<Vec<_>>()
        .join(PLACE_PART_SEPARATOR);
    (!line.is_empty()).then_some(line)
}

/// Returns `label`, a label of the field in `surroundings`, on one line, when the `place` line
/// shows it.
fn shown_label(surroundings: &Surroundings, label: Option<&str>, place: Option<&str>) -> Option<String> {
    let label = budgeted_line(label, FIELD_LABEL_TOKENS)?;
    let is_shown = place.is_some_and(|place| place.contains(&label))
        && place::field_labels(surroundings).contains(&label);
    is_shown.then_some(label)
}

/// Returns the start of `text` that fits in `budget`, with each run of whitespace as one space, or
/// `None` when it has no other characters.
fn budgeted_line(text: Option<&str>, budget: TokenCount) -> Option<String> {
    let line = one_line(text?);
    non_empty(first_tokens(&line, budget)).map(str::to_owned)
}

fn non_empty(text: &str) -> Option<&str> {
    (!text.is_empty()).then_some(text)
}

/// Returns the prompt with the [`FRAME`], the default notes and the `lines` of the preface, then
/// `text_before`.
#[cfg(test)]
pub(crate) fn framed_prompt(lines: &[&str], text_before: &str) -> Prompt {
    prompt_with_notes(&WriterNotes::default().0, lines, text_before)
}

/// Returns the prompt with the [`FRAME`], the `notes` and the `lines` of the preface, then
/// `text_before`.
#[cfg(test)]
pub(crate) fn prompt_with_notes(notes: &str, lines: &[&str], text_before: &str) -> Prompt {
    let notes_line = format!("{NOTES_LABEL} “{notes}”");
    let preface = [FRAME, notes_line.as_str()]
        .into_iter()
        .chain(lines.iter().copied())
        .collect::<Vec<_>>();
    prompt(&preface.join("\n"), text_before)
}

#[cfg(test)]
mod tests;
