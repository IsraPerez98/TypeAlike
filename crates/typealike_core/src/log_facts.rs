//! The facts that only the suggestion log needs: what the prompts were made of, what the suggestions
//! copied from them, what became of each suggestion, how long the reads of the screen waited, and
//! what the searches for a terminal found. Core collects them only while the log is on, and gives
//! them to the shell, which writes their records. No fact changes a suggestion or a prompt.

use std::time::Duration;

use crate::desktop::ScreenReadId;
use crate::inference::TokenCount;

/// A fact for the suggestion log.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LogFact {
    /// The engine built a new preface for a session.
    NewPreface(NewPreface),
    /// The suggestion of a completion has words of its prompt.
    SuggestionCopy(SuggestionCopy),
    /// A read of the screen waits because the user clicks around, or that wait ended.
    ScreenWait(ScreenWait),
    /// The search for a terminal in a window without a field ended.
    TerminalSearch(TerminalSearch),
    /// A suggestion ended.
    SuggestionOutcome(SuggestionOutcome),
}

/// The wait before a read of the screen or a preparation of the prompt, for a user who clicks around
/// in one app without a key. It gives one fact at its start and one at its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenWait {
    /// The wait started.
    Started,
    /// The wait ended.
    Ended(ScreenWaitEnd),
}

/// What ended the wait before a read of the screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ScreenWaitEnd {
    /// The wait ran to its end, and its read or its preparation started.
    Read,
    /// The wait ran to its end, and nothing was left to read or to prepare.
    NoRead,
    /// The stop of a scroll read the screen in place of the read that waited.
    Scroll,
    /// The user typed or deleted a character, so the first request had no prepared prompt.
    Key,
    /// A click, a change of the space, or another event that moved the caret somewhere unknown.
    ContextLost,
    /// Another window or app has the focus after an input that is no key and no click.
    FocusChange,
    /// Another input: the release of a key, a modifier key alone, or a key that types no text, such
    /// as a shortcut or an arrow key.
    OtherInput,
}

/// How a session in a window without a field ended its search for a terminal that the app draws
/// there. A session gives it once. A session whose field gets no suggestions, and a session that
/// later finds a field with text, give none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalSearch {
    /// How the search ended.
    pub end: TerminalSearchEnd,
    /// The looks at the window that core got, the look with the proof included.
    pub looks: usize,
    /// The characters that the user typed in the session until the end of the search.
    pub typed_chars: usize,
}

/// How the search for a terminal ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalSearchEnd {
    /// A look found a block cursor that moved with the typed characters.
    Proven,
    /// No look gave a proof, and the session made no more looks.
    LooksUsedUp,
    /// The session ended before a proof and before its last look. Without a look, core got none in
    /// time, or the settings or the permissions allow none.
    SessionEnded,
}

/// The number of a preface in the run, which other facts name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PrefaceNumber(pub u64);

/// What a new preface of a session is made of, without its text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewPreface {
    /// The number of the preface.
    pub number: PrefaceNumber,
    /// Why the engine built the preface.
    pub cause: PrefaceCause,
    /// Whether the session uses the preface now.
    pub state: PrefaceState,
    /// The estimated tokens of each part that has text, without the label of the part, in the order
    /// of the prompt.
    pub sizes: Vec<(PromptPart, TokenCount)>,
    /// The other apps that the user used in the last minutes before the session.
    pub other_apps: OtherAppFacts,
    /// The earlier texts that the engine picked, in the order of the prompt. The budget can leave
    /// out one of them.
    pub examples: Vec<ExampleFact>,
    /// The read that gave the screen text, or `None` without screen text. In a chat or an email
    /// app, the screen text can also have lines that earlier reads showed.
    pub screen_read: Option<ScreenReadId>,
    /// The time since the answer of that read, in whole seconds.
    pub screen_age: Option<Duration>,
}

impl NewPreface {
    /// The estimated tokens of `part`, or 0 without the part.
    #[must_use]
    pub fn tokens_of(&self, part: PromptPart) -> u32 {
        self.sizes
            .iter()
            .find(|(sized, _)| *sized == part)
            .map_or(0, |(_, size)| size.0)
    }
}

/// Why the engine built a new preface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrefaceCause {
    /// A session started, at a key or at the preparation of the prompt before the first key.
    SessionStart,
    /// A read of the screen answered during the session.
    ScreenText,
    /// The input settled while a preface with few new words waited for it.
    WaitingPreface,
    /// The input settled after the text before the caret grew enough for a new pick of the
    /// examples.
    ExampleStep,
    /// The input settled after the user typed a word that is also on the screen of another app, which
    /// the preface did not show yet.
    RelatedApp,
}

/// Whether a session uses a new preface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrefaceState {
    /// The next requests of the session use the preface.
    InUse,
    /// The preface has few new words, so the session keeps the older one until the input settles,
    /// and then builds a new preface.
    WaitsForSettle,
}

/// A part of a prompt.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PromptPart {
    /// The fixed sentences at the start.
    Frame,
    /// The label of a part, or of a value of the place line. Only the facts of copies name it.
    Label,
    /// The notes of the writer.
    Notes,
    /// The name of the writer.
    WriterName,
    /// The place line: the format, the app, the window title and the labels of the field.
    Place,
    /// The window title in the place line. Only the facts of copies name it.
    WindowTitle,
    /// The screen of another app that the user used in the last minutes. The first one of a prompt
    /// is 1, the newest.
    OtherApp(usize),
    /// The earlier texts of the writer.
    EarlierWriting,
    /// The text on the clipboard.
    Clipboard,
    /// The screen text below the field.
    BelowField,
    /// The screen text above the field.
    AboveField,
    /// The last line above the field, one more time.
    LastLineAbove,
    /// The text after the caret.
    AfterCaret,
    /// The text before the caret, which comes after the preface. Only the facts of copies name it.
    TextBeforeCaret,
}

/// The words of a prompt that the suggestion of a completion has, without the words. The fact makes
/// no judgement, because a copy can be right, as the name of a contact on the screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SuggestionCopy {
    /// The preface in the prompt of the completion.
    pub preface: PrefaceNumber,
    /// The words of the whole suggestion, with the word that it finishes.
    pub suggested_words: usize,
    /// The longest run of at least 3 words that the prompt also has.
    pub run: Option<CopiedRun>,
    /// The parts that the suggestion has as a whole, however short: the writer name, the window
    /// title, or the label of a value of the place line with its colon.
    pub whole_copies: Vec<PromptPart>,
}

/// A run of words of a suggestion that the prompt also has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CopiedRun {
    /// The number of its words.
    pub words: usize,
    /// The characters from its first to its last word in the suggestion.
    pub chars: usize,
    /// Each part of the prompt that has the run.
    pub parts: Vec<PromptPart>,
}

/// The other apps that the user used in the last minutes before a session, at its start.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct OtherAppFacts {
    /// The apps whose screens the session got, in the order of the prompt.
    pub in_prompt: Vec<OtherAppFact>,
    /// The apps whose screens the session did not get, in the order of use.
    pub left_out: Vec<LeftOutApp>,
}

/// Another app whose screen a session did not get, without its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LeftOutApp {
    /// The place of the app in the order of use, where 1 is the app that the user used last.
    pub rank: usize,
    /// Why the session did not get the screen.
    pub reason: NoScreenReason,
}

/// Why a session did not get the screen of another app. When more than one reason applies, it is
/// the first one that the engine found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoScreenReason {
    /// The app of the session gets no screens, because it does not share its earlier writing with
    /// all apps.
    SessionScope,
    /// The prompt has the screens of enough newer apps.
    MoreAppsThanLimit,
    /// The screen text of other apps is off, or the app is off in the list of the screen text or a
    /// password manager.
    ScreenTextOff,
    /// Suggestions are off on the website of the app.
    WebsiteOff,
    /// The app does not share its earlier writing with all apps.
    HistoryScope,
    /// The app is a terminal, and the text of terminals does not go to other apps.
    TerminalTextOff,
    /// The user typed a secret in the app, so the engine dropped its screen.
    TypedSecret,
    /// The window of the app was a private window, or a terminal panel whose text does not go to
    /// other apps.
    HiddenWindow,
    /// The read of the window of the app did not answer before the session started.
    ReadNotAnswered,
    /// The read of the window of the app gave no text.
    ReadWithoutText,
    /// The engine has no read of the app and asked for none, for example because the session started
    /// before the input settled.
    NoRead,
    /// The read of the app is too old.
    TooOld,
    /// The read of the app has no line that a prompt can show.
    NoLines,
    /// The screens of the newer apps left no room in the budget.
    NoRoom,
    /// The app is not the newest one, and its screen shares no topic word with the text of the user
    /// or the screen of the field.
    Unrelated,
}

/// The screen of another app in a preface, without its text and the name of the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OtherAppFact {
    /// The place of the app in the order of use, where 1 is the app that the user used last.
    pub rank: usize,
    /// The estimated tokens of the lines of the screen.
    pub tokens: TokenCount,
    /// The time from the read of the screen to the start of the session, in whole seconds.
    pub read_age: Duration,
    /// Whether the budget of all the other apps left out lines of the screen.
    pub is_cut: bool,
}

/// Where an earlier text of a preface comes from, without the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ExampleFact {
    /// The days since the writer wrote the text, if known.
    pub days_ago: Option<u64>,
    /// Whether the writer wrote the text in the app of the field.
    pub is_same_app: bool,
    /// The rule that picked the text, which also tells whether the text is of the same place.
    pub rule: ExampleRule,
    /// The place of the text in the order of the pick, where 1 is the best.
    pub rank: usize,
}

/// The rule that picked an earlier text for a preface. The place of a text is its website, else its
/// app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExampleRule {
    /// A text of the place shares topic words with the field.
    TopicInPlace,
    /// A new text of the place has the typing context of the window, such as the same contact.
    ContextInPlace,
    /// A new text of the place, when the place has few texts or no text matches.
    NewestInPlace,
    /// A text of another place shares topic words with the field.
    TopicElsewhere,
    /// A new text of another place has the format of the field, when the place has no text.
    FormatElsewhere,
}

/// What became of the suggestion of one completion, from its first ghost text to its end. The parts
/// of a completion and its answer give one outcome. A phrase of the writer and a suggestion that a
/// Backspace shows again come without a completion, so they give none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SuggestionOutcome {
    /// The preface in the prompt of the completion.
    pub preface: Option<PrefaceNumber>,
    /// Whether the suggestion added text or fixed a typo.
    pub kind: SuggestionKind,
    /// Whether the first word of the suggestion was the word of the user.
    pub first_word: FirstWord,
    /// The characters of the whole suggestion.
    pub suggested_chars: usize,
    /// The characters of the suggestion that the user typed after the request and before the first
    /// ghost text.
    pub early_chars: usize,
    /// The characters of the suggestion that the user typed after its first ghost text.
    pub typed_chars: usize,
    /// The characters of the suggestion that Tab typed.
    pub accepted_chars: usize,
    /// Whether the suggestion was on the screen.
    pub was_visible: bool,
    /// Whether the completion answered before the end. Else the suggestion had only parts of it.
    pub is_answered: bool,
}

/// What a suggestion does to the text before the caret.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SuggestionKind {
    /// It adds text.
    Text,
    /// It replaces a typo.
    Fix,
}

/// What the user did with the first word of a suggestion, or with the rest of the word at the caret
/// when the suggestion starts inside that word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FirstWord {
    /// The user typed the word to its end or took it with Tab, and the next typed character did not
    /// make it longer. When the suggestion ends with the word, no later character counts.
    Right,
    /// The user typed another character in the word, or one that made it longer. A letter in the
    /// other case is another character.
    TypedOtherwise,
    /// The suggestion ended before one of these, such as at a Backspace, a click or a new prompt. A
    /// fix that Tab did not take also counts here.
    NotFinished,
}
