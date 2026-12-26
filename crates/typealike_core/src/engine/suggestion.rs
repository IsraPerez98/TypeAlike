//! Filters the text of a completion and splits a suggestion into the parts that Tab types.

use crate::history::is_apostrophe;
use crate::inference::{Correction, MIN_FIXED_CHARACTERS};
use crate::prompt::{CLIPBOARD_LABEL, LABEL_TOPIC_WORDS, Preface, is_age_label, is_name_line};

use super::WordFix;

/// The last words before the caret that a suggestion copies when it holds them in a row. Fewer
/// words are often the correct phrase again.
const COPIED_WORDS: usize = 4;
const MAX_PATTERN_WORDS: usize = 3;
const PATTERN_REPEATS: usize = 3;
const CLOSING_PUNCTUATION: [char; 7] = [',', '.', ';', ':', '!', '?', '…'];
/// The words and signs in a row that a suggestion shares with the text after the caret, from where
/// it writes that text again. One shared word often only starts another sentence.
const SHARED_UNITS: usize = 2;
/// The signs that can close a word: closing punctuation, quotes and brackets. The apostrophe is not
/// one, because it also ends a possessive, as in "the students'".
const CLOSING_SIGNS: [char; 13] = [',', '.', ';', ':', '!', '?', '…', '"', '”', ')', ']', '}', '»'];
/// The signs that can follow a word with a typo, before at most one space, and keep its fix.
const FIX_KEEPING_SIGNS: [char; 5] = [',', ';', ':', '!', '?'];

/// The words of a line of the prompt frame in a row that make a copy of the line. Fewer words are
/// often writing, such as "The part of my".
const FRAME_COPY_WORDS: usize = 5;
/// The fewest words of a shorter frame line that count as a copy of it.
const MIN_FRAME_COPY_WORDS: usize = 3;
/// The fewest words of the name of the field that count as a copy of it at the start of an empty
/// field. A name of one word is often the first word of a text, as "Notes" in "Notes for the call".
const MIN_FIELD_NAME_COPY_WORDS: usize = 2;
/// The words of a label of the prompt frame in a row that make a copy of the label when a colon
/// ends their clause, as "I am typing" in "The text I am typing is:". Without the colon, these
/// words are often writing.
const LABEL_COPY_WORDS: usize = 3;
/// The signs that end a label of the prompt frame, such as the colon of "Text on my clipboard:".
const LABEL_ENDS: [char; 2] = [':', '：'];
/// The signs that end a sentence.
const SENTENCE_ENDS: [char; 7] = ['.', '!', '?', '…', '。', '！', '？'];
/// The quotes and brackets that can come after the sign that ends a sentence.
const CLOSING_QUOTES_AND_BRACKETS: [char; 11] = ['"', '\'', ')', ']', '}', '”', '’', '»', '」', '』', '）'];
/// The fewest letters of the word before a period that ends a sentence. A period after one letter
/// often ends an initial, as in "J. Novak".
const MIN_LETTERS_BEFORE_PERIOD: usize = 2;
/// The signs after the first words of a sentence that come before a name in a sign-off on the line
/// of a message, as in "Thanks, Sara".
const SIGN_OFF_COMMAS: [char; 3] = [',', '，', '、'];
/// The most words of a sentence before the comma of a sign-off on the line of a message.
const MAX_SIGN_OFF_WORDS: usize = 2;
/// The quote that opens a text of the preface.
const OPENING_QUOTE: char = '“';
/// The quote that closes a text of the preface.
const CLOSING_QUOTE: char = '”';
/// The brackets that open a note about a text, such as its translation, after the end of a sentence.
const NOTE_BRACKETS: [char; 2] = ['(', '（'];
/// The brackets that close a note.
const NOTE_CLOSING_BRACKETS: [char; 2] = [')', '）'];

/// The signs that end or divide a sentence, which a suggestion without a word can show.
const SENTENCE_SIGNS: [char; 6] = ['.', ',', ';', ':', '!', '?'];

/// Whether `suggestion` has only [`SENTENCE_SIGNS`] before any whitespace at its end.
fn is_only_sentence_signs(suggestion: &str) -> bool {
    let signs = suggestion.trim_end();
    !signs.is_empty() && signs.chars().all(|character| SENTENCE_SIGNS.contains(&character))
}

/// The rule that hid a suggestion of the model. The names are the names of the checks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HidingRule {
    /// The suggestion has no letter and no digit, and is not only signs that end or divide a
    /// sentence.
    NoWord,
    /// The suggestion starts with closing punctuation after a space.
    ClosesAfterSpace,
    /// The suggestion writes the start of the text after the caret again.
    RepeatsTextAfter,
    /// The suggestion copies the last words before the caret.
    CopiesLastWords,
    /// The suggestion repeats a few words in a loop.
    RepeatsAPattern,
    /// The suggestion copies a line of the frame of the prompt.
    CopiesFrameLine,
    /// The suggestion starts an empty field as the name of the field starts.
    CopiesFieldName,
    /// The suggestion names the clipboard label of the prompt.
    NamesTheClipboard,
    /// The suggestion holds the age of an earlier text in brackets.
    HoldsAgeFrame,
    /// The suggestion copies a label of the frame of the prompt before a colon.
    CopiesFrameLabel,
    /// The suggestion puts the name of the writer after a greeting.
    GreetsTheWriter,
    /// The suggestion opens a bracket after the end of a sentence.
    OpensNoteAfterSentence,
    /// The first word of the suggestion is a word that no dictionary knows and that the writer
    /// did not write.
    UnknownWord,
}

/// Returns the first line of `completion` up to a placeholder, up to a note after the end of a
/// sentence, and up to where it writes `text_after` again, as ghost text after `context`, or
/// `None` when it has no text. Spaces that would double the space at the end of `context`, or
/// trail, are dropped, and so is a closing quote at its end that no quote on the line of the caret
/// opens ([`without_lone_closing_quote`]).
pub(super) fn suggestion_after(context: &str, completion: &str, text_after: &str) -> Option<String> {
    let first_line = completion.lines().next().unwrap_or_default();
    let line = if context.ends_with(char::is_whitespace) {
        first_line.trim_start()
    } else {
        first_line
    };
    let caret_line = context.rsplit('\n').next().unwrap_or_default();
    let suggestion =
        before_text_after(before_note(caret_line, before_placeholder(line)), text_after).trim_end();
    let suggestion = without_lone_closing_quote(caret_line, suggestion);
    (!suggestion.is_empty()).then(|| suggestion.to_owned())
}

/// Returns `suggestion` after `caret_line` without the [`CLOSING_QUOTE`] at its end when the
/// line has no [`OPENING_QUOTE`] before it. The preface puts its texts in these quotes, so the
/// model can close the typed text as a text of the preface.
fn without_lone_closing_quote<'text>(caret_line: &str, suggestion: &'text str) -> &'text str {
    let Some(before_quote) = suggestion.strip_suffix(CLOSING_QUOTE) else {
        return suggestion;
    };
    let is_opened = caret_line.contains(OPENING_QUOTE) || before_quote.contains(OPENING_QUOTE);
    if is_opened {
        suggestion
    } else {
        before_quote.trim_end()
    }
}

/// Returns `text` up to where it writes the line of `text_after` again, which the model often does
/// after the words that fill the gap before it. The text on the next lines does not continue the
/// line of the caret, so it does not count.
fn before_text_after<'text>(text: &'text str, text_after: &str) -> &'text str {
    let line_after = text_after.lines().next().unwrap_or_default().trim_start();
    start_of_line_after(text, line_after).map_or(text, |end| &text[..end])
}

/// Returns the index of the first word of `text`, or of the closing punctuation that starts
/// `line_after`, from where `text` writes `line_after` again: their words agree up to the end of
/// the shorter, or in at least [`SHARED_UNITS`] words and signs in a row.
fn start_of_line_after(text: &str, line_after: &str) -> Option<usize> {
    let words_after = words(line_after).collect::<Vec<_>>();
    let first = line_after.chars().next()?;
    let starts_with_sign = CLOSING_PUNCTUATION.contains(&first);
    let writes_line_after_from = |start: usize| {
        let rest = words(&text[start..]).collect::<Vec<_>>();
        let shared_words = rest
            .iter()
            .zip(&words_after)
            .take_while(|(word, word_after)| word == word_after)
            .count();
        let shared_units = shared_words + usize::from(starts_with_sign);
        shared_units > 0
            && (shared_words == rest.len().min(words_after.len()) || shared_units >= SHARED_UNITS)
    };
    if starts_with_sign {
        return text
            .match_indices(first)
            .map(|(index, _)| index)
            .filter(|&index| {
                text[index + first.len_utf8()..]
                    .chars()
                    .next()
                    .is_none_or(char::is_whitespace)
            })
            .find(|&index| writes_line_after_from(index));
    }
    word_starts(text).find(|&start| writes_line_after_from(start))
}

/// Returns the byte index of each run of characters without whitespace in `text`.
pub(super) fn word_starts(text: &str) -> impl Iterator<Item = usize> + '_ {
    text.char_indices()
        .filter(|&(index, character)| {
            !character.is_whitespace() && text[..index].chars().next_back().is_none_or(char::is_whitespace)
        })
        .map(|(index, _)| index)
}

/// Returns `text` up to the first word after an opening square bracket, such as "[Your Name]",
/// which a model writes in place of a fact that it does not know. The token limit can cut the
/// placeholder before its closing bracket.
fn before_placeholder(text: &str) -> &str {
    text.match_indices('[')
        .find(|&(start, _)| text[start + 1..].starts_with(char::is_alphanumeric))
        .map_or(text, |(start, _)| &text[..start])
}

/// Returns `text`, a suggestion after `caret_line`, up to the first bracket that opens a note after
/// the end of a sentence inside `text`, such as a translation of the text. The letters of
/// `caret_line` count for the end of that sentence. A bracket at the start of `text` follows the
/// end of a sentence of the context, which [`opens_note_after_sentence`] checks.
fn before_note<'text>(caret_line: &str, text: &'text str) -> &'text str {
    text.match_indices(NOTE_BRACKETS)
        .map(|(start, _)| text[..start].trim_end())
        .find(|before| !before.is_empty() && ends_sentence(&format!("{caret_line}{before}")))
        .unwrap_or(text)
}

/// Returns the ghost text that `completion` gives after the `typed` text, without a sign-off with
/// the name of the writer on the line of the text, which is empty for a bad suggestion, or `None`
/// when it adds nothing after `typed`. `text_before`, the text before the caret, ends with
/// `typed`, and the request continued the text before `typed` after `preface`.
pub(super) fn suggestion_after_typed(
    text_before: &str,
    text_after: &str,
    typed: &str,
    completion: &str,
    preface: &Preface,
) -> Option<String> {
    let context = text_before.strip_suffix(typed)?;
    let suggestion = suggestion_after(context, completion, text_after)?;
    let suggestion = without_sign_off(&suggestion, context, typed.len(), preface);
    if is_bad_suggestion(suggestion, context, text_after, preface) {
        return Some(String::new());
    }
    let rest = suggestion.strip_prefix(typed).filter(|rest| !rest.is_empty())?;
    Some(rest.to_owned())
}

/// Returns the rule that hides the ghost text of `completion` after the `typed` text, as
/// [`suggestion_after_typed`] finds a bad suggestion, or `None` when no rule hides it.
pub(super) fn hiding_rule_after_typed(
    text_before: &str,
    text_after: &str,
    typed: &str,
    completion: &str,
    preface: &Preface,
) -> Option<HidingRule> {
    let context = text_before.strip_suffix(typed)?;
    let suggestion = suggestion_after(context, completion, text_after)?;
    let suggestion = without_sign_off(&suggestion, context, typed.len(), preface);
    hiding_rule(suggestion, context, text_after, preface)
}

/// Whether `suggestion` after `context` has a shape that is wrong almost each time
/// ([`hiding_rule`]).
pub(super) fn is_bad_suggestion(
    suggestion: &str,
    context: &str,
    text_after: &str,
    preface: &Preface,
) -> bool {
    hiding_rule(suggestion, context, text_after, preface).is_some()
}

/// Returns the first rule of the shapes of `suggestion` after `context` that are wrong almost each
/// time: no letter or digit and not only the signs of a sentence, closing punctuation after a
/// space, the start of `text_after` again, a copy of the last words of `context`, a loop of a few
/// words, a copy of a line or of a label of the frame of `preface`, the name of an empty field at
/// its start, the word of the clipboard label, the name of the writer after a greeting, or a
/// bracket after the end of a sentence, which opens a note about the text and not the text.
pub(super) fn hiding_rule(
    suggestion: &str,
    context: &str,
    text_after: &str,
    preface: &Preface,
) -> Option<HidingRule> {
    let suggested = words(suggestion).collect::<Vec<_>>();
    let rules: [(HidingRule, &dyn Fn() -> bool); 12] = [
        (HidingRule::NoWord, &|| {
            !suggestion.chars().any(char::is_alphanumeric) && !is_only_sentence_signs(suggestion)
        }),
        (HidingRule::ClosesAfterSpace, &|| {
            context.ends_with(char::is_whitespace) && suggestion.starts_with(CLOSING_PUNCTUATION)
        }),
        (HidingRule::RepeatsTextAfter, &|| {
            repeats_text_after(&suggested, text_after)
        }),
        (HidingRule::CopiesLastWords, &|| {
            copies_last_words(&suggested, context)
        }),
        (HidingRule::RepeatsAPattern, &|| repeats_a_pattern(&suggested)),
        (HidingRule::CopiesFrameLine, &|| {
            copies_frame_line(&suggested, suggestion, context, &preface.frame_lines)
        }),
        (HidingRule::CopiesFieldName, &|| {
            copies_field_name(suggestion, context, text_after, preface)
        }),
        (HidingRule::NamesTheClipboard, &|| {
            names_the_clipboard(&suggested, context, text_after, preface)
        }),
        (HidingRule::HoldsAgeFrame, &|| holds_age_frame(suggestion)),
        (HidingRule::CopiesFrameLabel, &|| {
            copies_frame_label(suggestion, context, &preface.frame_lines)
        }),
        (HidingRule::GreetsTheWriter, &|| {
            greets_the_writer(suggestion, context, preface)
        }),
        (HidingRule::OpensNoteAfterSentence, &|| {
            opens_note_after_sentence(suggestion, context)
        }),
    ];
    rules
        .into_iter()
        .find_map(|(rule, applies)| applies().then_some(rule))
}

/// Whether `suggested`, the words of a suggestion after `context`, holds the last word of the
/// [`CLIPBOARD_LABEL`] while `preface` has that label, and no text that the writer wrote or saw
/// holds that word: `context`, `text_after` and the texts of `preface` (the clipboard text, the
/// screen text, the earlier writing, the notes and the place). The model then names the label and
/// not the text, as in "the environment variables in the clipboard".
fn names_the_clipboard(suggested: &[String], context: &str, text_after: &str, preface: &Preface) -> bool {
    let Some(word) = words(CLIPBOARD_LABEL).next_back() else {
        return false;
    };
    let has_clipboard = preface
        .frame_lines
        .iter()
        .any(|line| line.trim_end() == CLIPBOARD_LABEL);
    if !has_clipboard || !suggested.contains(&word) {
        return false;
    }
    let count_in = |text: &str| words(text).filter(|text_word| *text_word == word).count();
    let in_frame = preface
        .frame_lines
        .iter()
        .map(|line| count_in(line))
        .sum::<usize>();
    let is_written = count_in(context) + count_in(text_after) > 0 || count_in(&preface.text) > in_frame;
    !is_written
}

/// Whether `suggestion` holds the age of an earlier text in brackets, in any case, as the preface
/// writes it before each earlier text: "(today)", "(yesterday)" or "(4 days ago)". Without the
/// brackets, the age is often writing, as in "I sent it 4 days ago".
fn holds_age_frame(suggestion: &str) -> bool {
    let text = suggestion.to_lowercase();
    text.match_indices('(').any(|(start, _)| {
        let inside = &text[start + 1..];
        inside.find(')').is_some_and(|end| is_age_label(&inside[..end]))
    })
}

/// Whether `suggestion` after `context` makes a word of the name of the writer of `preface` the
/// second word of the text, after a first word that is not a part of that name, as after "Hi". A
/// greeting addresses the reader, who is not the writer. The suggestion must add that second word.
fn greets_the_writer(suggestion: &str, context: &str, preface: &Preface) -> bool {
    let Some(name) = preface.writer_name() else {
        return false;
    };
    let name_words = name_words(name);
    let text_words = words(&format!("{context}{suggestion}")).collect::<Vec<_>>();
    words(context).count() < 2
        && text_words.first().is_some_and(|word| !name_words.contains(word))
        && text_words.get(1).is_some_and(|word| name_words.contains(word))
}

/// Returns the words of `name`, the name of the writer, in lowercase, that can name the writer in a
/// text. In a name with a capital letter, these are the words that start with a capital letter or
/// with a letter of a script without case, so "de" in "Ana de la Cruz" and "for" in "Sara Novak (Sari
/// for short)" are no names. In a name without capital letters, they are its words outside the
/// [`NOTE_BRACKETS`].
fn name_words(name: &str) -> Vec<String> {
    let first_letter = |word: &str| word.chars().find(|character| character.is_alphabetic());
    let all_words = word_spans(name)
        .map(|(start, end)| &name[start..end])
        .collect::<Vec<_>>();
    let has_capital = all_words
        .iter()
        .any(|word| first_letter(word).is_some_and(char::is_uppercase));
    if !has_capital {
        return words(&outside_notes(name)).collect();
    }
    all_words
        .into_iter()
        .filter(|word| !first_letter(word).is_some_and(char::is_lowercase))
        .map(str::to_lowercase)
        .collect()
}

/// Returns `text` without its notes in brackets, from one of the [`NOTE_BRACKETS`] up to one of
/// the [`NOTE_CLOSING_BRACKETS`].
fn outside_notes(text: &str) -> String {
    let mut depth = 0_usize;
    text.chars()
        .filter(|character| {
            if NOTE_BRACKETS.contains(character) {
                depth += 1;
            } else if NOTE_CLOSING_BRACKETS.contains(character) {
                depth = depth.saturating_sub(1);
                return false;
            }
            depth == 0
        })
        .collect()
}

/// Returns `suggestion` after `context` without the name of the writer of `preface` at its end,
/// when that name signs off a message on the line of the text: the end of a sentence comes just
/// before it, or the first one or two words of a sentence and a comma, as in "Thanks, Sara". A
/// writer signs on a line of their own. The name stays when the user typed its start, the first
/// `typed` bytes of `suggestion`, and on a line without the end of a sentence before it.
pub(super) fn without_sign_off<'text>(
    suggestion: &'text str,
    context: &str,
    typed: usize,
    preface: &Preface,
) -> &'text str {
    let Some(name) = preface.writer_name() else {
        return suggestion;
    };
    let name_words = name_words(name);
    let caret_line = context.rsplit('\n').next().unwrap_or_default();
    let line = format!("{caret_line}{suggestion}");
    let spans = word_spans(&line).collect::<Vec<_>>();
    let name_start = spans
        .iter()
        .rev()
        .take_while(|&&(start, end)| name_words.contains(&line[start..end].to_lowercase()))
        .last()
        .map(|&(start, _)| start)
        .filter(|&start| start >= caret_line.len() + typed);
    let Some(name_start) = name_start else {
        return suggestion;
    };
    let before_name = line[..name_start].trim_end();
    if ends_sentence(before_name) || ends_with_sign_off_words(before_name) {
        suggestion[..name_start - caret_line.len()].trim_end()
    } else {
        suggestion
    }
}

/// Whether `text` ends a sentence: it ends with one of the [`SENTENCE_ENDS`], before any of the
/// [`CLOSING_QUOTES_AND_BRACKETS`]. A period ends it only after a word of at least
/// [`MIN_LETTERS_BEFORE_PERIOD`] letters, so that an initial or a number does not end it.
fn ends_sentence(text: &str) -> bool {
    let closed = text.trim_end_matches(CLOSING_QUOTES_AND_BRACKETS);
    match closed.strip_suffix('.') {
        Some(before_period) => {
            let letters = before_period
                .chars()
                .rev()
                .take_while(|character| character.is_alphabetic())
                .count();
            letters >= MIN_LETTERS_BEFORE_PERIOD
        }
        None => closed.ends_with(SENTENCE_ENDS),
    }
}

/// Whether `text` ends with the first one to [`MAX_SIGN_OFF_WORDS`] words of a sentence and one of
/// the [`SIGN_OFF_COMMAS`], as "Thanks," in "See you. Thanks,", after the end of an earlier
/// sentence on its line.
fn ends_with_sign_off_words(text: &str) -> bool {
    let Some(before_comma) = text.strip_suffix(SIGN_OFF_COMMAS) else {
        return false;
    };
    let Some((sentence_end, end_sign)) = before_comma
        .char_indices()
        .rev()
        .find(|(_, character)| SENTENCE_ENDS.contains(character))
    else {
        return false;
    };
    let (earlier, sign_off) = before_comma.split_at(sentence_end + end_sign.len_utf8());
    let sign_off_words = word_spans(sign_off).count();
    ends_sentence(earlier) && (1..=MAX_SIGN_OFF_WORDS).contains(&sign_off_words)
}

fn opens_note_after_sentence(suggestion: &str, context: &str) -> bool {
    context.trim_end().ends_with(SENTENCE_ENDS) && suggestion.trim_start().starts_with(NOTE_BRACKETS)
}

/// Whether `suggestion` after `context` copies one of the `frame_lines` of the preface: it holds a
/// run of the line ([`copy_run_words`]), or it starts the line of the caret as the line starts,
/// with its first [`FRAME_COPY_WORDS`] words or with all the words of a shorter line of at least
/// [`MIN_FRAME_COPY_WORDS`]. In the second case, the suggestion must add one of these words.
fn copies_frame_line(suggested: &[String], suggestion: &str, context: &str, frame_lines: &[String]) -> bool {
    let caret_line = context.rsplit('\n').next().unwrap_or_default();
    let typed_words = words(caret_line).count();
    let line = words(&format!("{caret_line}{suggestion}")).collect::<Vec<_>>();
    frame_lines.iter().any(|frame_line| {
        if is_name_line(frame_line) {
            return starts_field_as(&line, typed_words, context, frame_line);
        }
        let frame_words = words(frame_line).collect::<Vec<_>>();
        let start = frame_words.len().min(FRAME_COPY_WORDS);
        let starts_as_frame_line =
            start >= MIN_FRAME_COPY_WORDS && typed_words < start && line.starts_with(&frame_words[..start]);
        let run_words = copy_run_words(frame_line, frame_words.len());
        starts_as_frame_line
            || frame_words
                .windows(run_words)
                .any(|run| suggested.windows(run_words).any(|copy| copy == run))
    })
}

/// Whether `line`, the words of the line of the caret with a suggestion after `typed_words` typed
/// words, starts as `start_line` starts at the start of the field, after `context`, with its first
/// [`FRAME_COPY_WORDS`] words. The suggestion must add one of these words. A writer can type the
/// name line in a letter or after a greeting, as in "Dear Tom,\n\nMy name is Sara Novak", so it
/// hides only as the first text of the field.
fn starts_field_as(line: &[String], typed_words: usize, context: &str, start_line: &str) -> bool {
    let start_words = words(start_line).collect::<Vec<_>>();
    let start = start_words.len().min(FRAME_COPY_WORDS);
    !context.contains('\n') && typed_words < start && line.starts_with(&start_words[..start])
}

/// Whether `suggestion` after `context` starts an empty field as the name of the field of `preface`
/// starts ([`starts_field_as`]), as "Message #planning" after "M". Some apps give the placeholder as
/// the name of the field. The field is empty when `text_after` has no text and the line of the caret
/// starts as the name starts. The name needs [`MIN_FIELD_NAME_COPY_WORDS`].
fn copies_field_name(suggestion: &str, context: &str, text_after: &str, preface: &Preface) -> bool {
    let Some(name) = preface
        .field_name
        .as_deref()
        .filter(|name| words(name).count() >= MIN_FIELD_NAME_COPY_WORDS)
    else {
        return false;
    };
    let caret_line = context.rsplit('\n').next().unwrap_or_default();
    let typed_words = words(caret_line).count();
    let line = words(&format!("{caret_line}{suggestion}")).collect::<Vec<_>>();
    text_after.trim().is_empty() && starts_field_as(&line, typed_words, context, name)
}

/// Returns the words of `frame_line`, which has `frame_words` words, that make a copy of it when a
/// suggestion holds them in a row: [`FRAME_COPY_WORDS`], or all the words of a shorter label of at
/// least [`MIN_FRAME_COPY_WORDS`], which ends with one of the [`LABEL_ENDS`]. The other short lines hold text
/// that the writer can type, such as the name of the writer or the age of an earlier text.
fn copy_run_words(frame_line: &str, frame_words: usize) -> usize {
    let is_short_label = frame_line.trim_end().ends_with(LABEL_ENDS) && frame_words >= MIN_FRAME_COPY_WORDS;
    if is_short_label {
        frame_words.min(FRAME_COPY_WORDS)
    } else {
        FRAME_COPY_WORDS
    }
}

/// Returns `completion`, a part of a completion after `context`, without its last words while more
/// words can make it a copy of one of the frame lines of `preface` for [`copies_frame_line`]: they
/// start the line of the caret as a frame line starts, or they start a run of a frame line
/// ([`copy_run_words`]). The words that start the field as the name of the field starts
/// ([`copies_field_name`]) also wait. A part with a line break keeps its words, because its first
/// line is complete.
pub(super) fn before_frame_copy_start<'text>(
    context: &str,
    completion: &'text str,
    preface: &Preface,
) -> &'text str {
    let spans = word_spans(completion).collect::<Vec<_>>();
    if spans.is_empty() || completion.contains('\n') {
        return completion;
    }
    let suggested = spans
        .iter()
        .map(|&(start, end)| completion[start..end].to_lowercase())
        .collect::<Vec<_>>();
    let caret_line = context.rsplit('\n').next().unwrap_or_default();
    let line = words(&format!("{caret_line}{completion}")).collect::<Vec<_>>();
    let starts_field_name = !context.contains('\n')
        && preface.field_name.as_deref().is_some_and(|name| {
            let name_words = words(name).collect::<Vec<_>>();
            let start = name_words.len().min(FRAME_COPY_WORDS);
            start >= MIN_FIELD_NAME_COPY_WORDS && line.len() < start && name_words.starts_with(&line)
        });
    let first_held_word = starts_field_name.then_some(0).or_else(|| {
        preface
            .frame_lines
            .iter()
            .filter(|frame_line| !is_name_line(frame_line) || !context.contains('\n'))
            .filter_map(|frame_line| {
                let frame_words = words(frame_line).collect::<Vec<_>>();
                let start = frame_words.len().min(FRAME_COPY_WORDS);
                if start >= MIN_FRAME_COPY_WORDS && line.len() < start && frame_words.starts_with(&line) {
                    return Some(0);
                }
                let run_words = copy_run_words(frame_line, frame_words.len());
                (suggested.len().saturating_sub(run_words - 1)..suggested.len()).find(|&index| {
                    frame_words
                        .windows(run_words)
                        .any(|run| run.starts_with(&suggested[index..]))
                })
            })
            .min()
    });
    first_held_word.map_or(completion, |index| &completion[..spans[index].0])
}

/// Whether `suggestion` after `context` adds a colon that ends a clause with [`LABEL_COPY_WORDS`]
/// words in a row of a label of the prompt frame: a line of `frame_lines` that ends with one of the
/// [`LABEL_ENDS`]. These words must hold one of the [`LABEL_TOPIC_WORDS`], because other runs of a
/// label, such as "the part of", often end a clause of a text before a colon. The clause starts
/// after the last end of a sentence before the colon on its line.
fn copies_frame_label(suggestion: &str, context: &str, frame_lines: &[String]) -> bool {
    let labels = frame_lines
        .iter()
        .filter(|frame_line| frame_line.trim_end().ends_with(LABEL_ENDS))
        .map(|label| words(label).collect::<Vec<_>>())
        .collect::<Vec<_>>();
    let caret_line = context.rsplit('\n').next().unwrap_or_default();
    let line = format!("{caret_line}{suggestion}");
    line.match_indices(LABEL_ENDS)
        .filter(|&(colon, _)| colon >= caret_line.len())
        .any(|(colon, _)| {
            let before_colon = &line[..colon];
            let clause_start = before_colon
                .char_indices()
                .rev()
                .find(|(_, character)| SENTENCE_ENDS.contains(character))
                .map_or(0, |(index, character)| index + character.len_utf8());
            let clause = words(&before_colon[clause_start..]).collect::<Vec<_>>();
            labels.iter().any(|label| {
                label
                    .windows(LABEL_COPY_WORDS)
                    .filter(|run| run.iter().any(|word| LABEL_TOPIC_WORDS.contains(&word.as_str())))
                    .any(|run| clause.windows(LABEL_COPY_WORDS).any(|copy| copy == run))
            })
        })
}

/// Returns the words of `text` in lowercase: its runs of letters, digits and apostrophes.
pub(super) fn words(text: &str) -> impl DoubleEndedIterator<Item = String> + '_ {
    word_spans(text).map(|(start, end)| text[start..end].to_lowercase())
}

/// Returns the start and the end of each word of `text`, as byte indices: its runs of letters,
/// digits and apostrophes.
pub(super) fn word_spans(text: &str) -> impl DoubleEndedIterator<Item = (usize, usize)> {
    let mut spans = Vec::new();
    let mut word_start = None;
    for (index, character) in text.char_indices() {
        match (word_start, is_word_character(character)) {
            (None, true) => word_start = Some(index),
            (Some(start), false) => {
                spans.push((start, index));
                word_start = None;
            }
            _ => {}
        }
    }
    spans.extend(word_start.map(|start| (start, text.len())));
    spans.into_iter()
}

pub(super) fn is_word_character(character: char) -> bool {
    character.is_alphanumeric() || is_apostrophe(character)
}

/// Whether `suggested`, the words of a suggestion, and the words of `text_after` are the same up to
/// the end of the shorter.
fn repeats_text_after(suggested: &[String], text_after: &str) -> bool {
    let after = words(text_after).take(suggested.len()).collect::<Vec<_>>();
    !after.is_empty() && suggested.starts_with(&after)
}

fn copies_last_words(suggested: &[String], context: &str) -> bool {
    let mut last_words = words(context).rev().take(COPIED_WORDS).collect::<Vec<_>>();
    last_words.reverse();
    last_words.len() == COPIED_WORDS
        && suggested
            .windows(COPIED_WORDS)
            .any(|run| run == last_words.as_slice())
}

/// Whether `suggested`, the words of a suggestion, has a pattern of one to [`MAX_PATTERN_WORDS`]
/// words [`PATTERN_REPEATS`] times in a row.
fn repeats_a_pattern(suggested: &[String]) -> bool {
    (1..=MAX_PATTERN_WORDS).any(|pattern_words| {
        suggested
            .windows(pattern_words * PATTERN_REPEATS)
            .any(|run| run[pattern_words..] == run[..run.len() - pattern_words])
    })
}

/// Returns `text` up to its last whitespace, without the word after it, which can still grow.
pub(super) fn complete_words(text: &str) -> &str {
    text.rfind(char::is_whitespace).map_or("", |end| &text[..end])
}

/// Returns the fix of the typo that `correction` gives, with `fixed_text`, the fixed letters and
/// the ghost text after them. The fixed word ends at the first whitespace after the fixed letters,
/// before the [`CLOSING_SIGNS`] at its end. When the typed letters end with a space that the user
/// typed after the word ([`typed_after_word`]), the typo and the fixed word end with that space
/// and its sign, as [`fix_after_delimiter`] keeps them. `None` when `fixed_text` does not start
/// with the fixed letters, or when [`fix_after_delimiter`] does not keep what the user typed.
pub(super) fn word_fix(correction: &Correction, fixed_text: &str) -> Option<WordFix> {
    let after_word = typed_after_word(&correction.typed);
    let typed = &correction.typed[..correction.typed.len() - after_word.len()];
    let fixed = correction.fixed.strip_suffix(after_word)?;
    let after_fixed = fixed_text.strip_prefix(fixed)?;
    let word_end = after_fixed.find(char::is_whitespace).unwrap_or(after_fixed.len());
    let unclosed_end = after_fixed[..word_end].trim_end_matches(CLOSING_SIGNS).len();
    let (word_rest, rest) = after_fixed.split_at(unclosed_end);
    let fix = WordFix {
        typo: typed.trim_start().to_owned(),
        word: format!("{}{word_rest}", fixed.trim_start()),
        rest: rest.to_owned(),
    };
    after_word.chars().try_fold(fix, |fix, character| {
        fix_after_delimiter(&fix, character).or_else(|| fix_after_next_letter(&fix, character))
    })
}

/// Returns the typed text after the word with the typo in the `typed` letters of a correction: a
/// space, with the [`FIX_KEEPING_SIGNS`] before it, and the typed start of the next word after
/// it. It is empty when `typed` has no space after its word.
pub(super) fn typed_after_word(typed: &str) -> &str {
    let word = typed.trim_start();
    let Some(space) = word.find(' ') else {
        return "";
    };
    let letters_end = word[..space].trim_end_matches(FIX_KEEPING_SIGNS).len();
    &word[letters_end..]
}

/// Returns `text` up to the end of its finished word before the last typed space, when only that
/// space, or that space and the typed start of the next word, follow that word, with at most one of
/// the [`FIX_KEEPING_SIGNS`] before the space. The word ends with a letter or a digit and has at
/// least [`MIN_FIXED_CHARACTERS`] characters, as the runner fixes. `None` otherwise.
pub(super) fn through_finished_word(text: &str) -> Option<&str> {
    let before_space = text
        .trim_end_matches(|character: char| !character.is_whitespace())
        .strip_suffix(' ')?;
    let through_word = before_space
        .strip_suffix(FIX_KEEPING_SIGNS)
        .unwrap_or(before_space);
    let word = through_word
        .rsplit(char::is_whitespace)
        .next()
        .unwrap_or_default();
    let is_fixable = word.ends_with(char::is_alphanumeric) && word.chars().count() >= MIN_FIXED_CHARACTERS;
    is_fixable.then_some(through_word)
}

/// Returns `fix` after the user typed `character` after its typo, or `None` when `character` does
/// not keep it. A space or one of [`FIX_KEEPING_SIGNS`] keeps it, but only one sign and then one
/// space. The typo and the word then end with `character`, so that Tab deletes it and types it
/// again. The rest keeps its text after `character`, and a rest that does not start with it goes.
pub(super) fn fix_after_delimiter(fix: &WordFix, character: char) -> Option<WordFix> {
    let is_sign = FIX_KEEPING_SIGNS.contains(&character);
    let is_open = !fix.typo.contains(' ');
    let is_kept = is_open && (character == ' ' || (is_sign && !fix.typo.ends_with(FIX_KEEPING_SIGNS)));
    is_kept.then(|| WordFix {
        typo: format!("{}{character}", fix.typo),
        word: format!("{}{character}", fix.word),
        rest: fix.rest.strip_prefix(character).unwrap_or_default().to_owned(),
    })
}

/// Returns `fix` with `character`, a typed character of the next word after the space that the fix
/// kept, at the end of its typo and its word, when its rest starts with that character. `None`
/// otherwise.
fn fix_after_next_letter(fix: &WordFix, character: char) -> Option<WordFix> {
    let is_next_word = fix.typo.contains(' ') && !character.is_whitespace();
    let rest = fix.rest.strip_prefix(character).filter(|_| is_next_word)?;
    Some(WordFix {
        typo: format!("{}{character}", fix.typo),
        word: format!("{}{character}", fix.word),
        rest: rest.to_owned(),
    })
}

/// Returns the text at the end of the typo of `fix` that the user typed after its letters: the
/// space or the sign that the fix kept, and the typed start of the next word after that space. It
/// is empty when the fix kept none.
pub(super) fn typed_after_letters(fix: &WordFix) -> &str {
    match typed_after_word(&fix.typo) {
        "" => delimiter_at_end(&fix.typo),
        after_word => after_word,
    }
}

/// Returns the spaces at the end of `text`, with the [`FIX_KEEPING_SIGNS`] before them.
pub(super) fn delimiter_at_end(text: &str) -> &str {
    let letters = text.trim_end_matches(' ').trim_end_matches(FIX_KEEPING_SIGNS);
    &text[letters.len()..]
}

/// Whether `before_caret`, a read of the field text before the caret, ends with the typo of `fix`.
/// A read from before the kept space or sign ends with less of them, and still counts.
pub(super) fn ends_with_typo(before_caret: &str, fix: &WordFix) -> bool {
    let letters_end = fix.typo.len() - typed_after_letters(fix).len();
    fix.typo[letters_end..]
        .char_indices()
        .map(|(index, _)| letters_end + index)
        .chain([fix.typo.len()])
        .any(|end| before_caret.ends_with(&fix.typo[..end]))
}

/// Splits `suggestion` into the part that Tab types and the rest. The part is the first word with
/// the whitespace before it, without the [`CLOSING_SIGNS`] at its end, which the next Tab types.
/// A word of only signs is one part.
pub(crate) fn split_next_part(suggestion: &str) -> (&str, &str) {
    let rest = suggestion
        .trim_start()
        .trim_start_matches(|character: char| !character.is_whitespace());
    let word = &suggestion[..suggestion.len() - rest.len()];
    let unclosed_word = word.trim_end_matches(CLOSING_SIGNS);
    let part = if unclosed_word.trim().is_empty() {
        word
    } else {
        unclosed_word
    };
    suggestion.split_at(part.len())
}

#[cfg(test)]
mod tests;
