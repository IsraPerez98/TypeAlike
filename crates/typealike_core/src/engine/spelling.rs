//! Cuts a suggestion before a word that the model made up: a word that the dictionary of the OS
//! does not know and that the writer did not write. Also tells the typed letters that the typo
//! rule must not take for a typo, and fixes the accents of a finished word.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::ops::Bound;

use unicode_normalization::UnicodeNormalization;
use unicode_normalization::char::is_combining_mark;

use crate::inference::{Correction, WordBias};
use crate::prompt::Preface;
use crate::spelling::{SpellChecker, checked_words, edit_distance, keeps_start};

use super::Engine;
use super::session::Session;
use super::suggestion::{delimiter_at_end, word_starts, words};

/// The most answers of the dictionary that the engine keeps. Each answer costs a call to the OS.
const MAX_KEPT_ANSWERS: usize = 10_000;
/// The fewest checked words that the writer finished before the caret that tell whether the
/// dictionary fits the language of the writer.
const MIN_FIT_WORDS: usize = 3;
/// The most checked words that the writer finished before the caret, from the last, that tell
/// whether the dictionary fits the language of the writer.
const MAX_FIT_WORDS: usize = 30;
/// The fewest typed letters that only the dictionaries of the language of the text check after a
/// fix. Fewer letters that another language knows as a word are often the start of a longer word
/// of the text, such as "hart" for "harto" in a Spanish text.
const MIN_LANGUAGE_LETTERS: usize = 5;
/// The most guesses of the dictionary that a request gives the runner. The runner decodes the
/// letters of each guess, so each guess costs a few decodes.
const MAX_TYPO_GUESSES: usize = 3;
/// The fewest typed letters that get the guesses of the dictionary after a stop for a typo. Fewer
/// letters have many words one edit away, and the model can continue a short guess into another
/// word, such as "pge" through "pre" to "preterir".
const MIN_GUESSED_LETTERS: usize = 5;
/// The fewest typed letters at the caret whose fix shows when the dictionary knows them as the
/// start of a word. The runner fixes fewer letters only after a stop for a typo, which often takes
/// the correct start of a longer word for a typo, such as "pag" for "pase".
const MIN_FIXED_START_LETTERS: usize = 5;

/// The dictionaries of the languages that the user writes, with the answers that they gave. A
/// word is known when the dictionary of any language knows it. Without a dictionary, it knows each
/// word and no start of a word, as a platform that cannot check them.
pub(super) struct Dictionary {
    languages: Vec<LanguageDictionary>,
    word_starts: HashMap<String, bool>,
    /// Whether the dictionary knew most words of the last text of the writer that had enough of
    /// them ([`Dictionary::fits_writer`]).
    fits_writer: bool,
}

/// The dictionary of one language that the user writes, with the answers and the guesses that it
/// gave.
struct LanguageDictionary {
    spell_checker: Box<dyn SpellChecker>,
    answers: HashMap<String, bool>,
    guesses: HashMap<String, Vec<String>>,
}

impl LanguageDictionary {
    fn knows(&mut self, word: &str) -> bool {
        let spell_checker = &self.spell_checker;
        kept_answer(&mut self.answers, word, |word| spell_checker.is_known_word(word))
    }

    fn guesses(&mut self, word: &str) -> Vec<String> {
        let spell_checker = &self.spell_checker;
        kept_answer(&mut self.guesses, word, |word| spell_checker.guesses(word))
    }

    /// Whether the dictionary knows at least half of `words`.
    fn knows_most(&mut self, words: &[&str]) -> bool {
        let known = words.iter().filter(|word| self.knows(word)).count();
        known * 2 >= words.len()
    }
}

impl Dictionary {
    fn new(spell_checkers: Vec<Box<dyn SpellChecker>>) -> Self {
        Self {
            languages: spell_checkers
                .into_iter()
                .map(|spell_checker| LanguageDictionary {
                    spell_checker,
                    answers: HashMap::new(),
                    guesses: HashMap::new(),
                })
                .collect(),
            word_starts: HashMap::new(),
            fits_writer: true,
        }
    }

    /// Whether the dictionary fits the language of the writer: it knows at least half of the last
    /// [`MAX_FIT_WORDS`] checked words that the writer finished in `text_before`. With fewer than
    /// [`MIN_FIT_WORDS`] such words, the answer for the last text with enough of them counts, and
    /// before any such text the dictionary fits. A dictionary of another language does not know
    /// most words of the writer, so its cut would hide good suggestions.
    fn fits_writer(&mut self, text_before: &str) -> bool {
        let typed_words = finished_words(text_before);
        if typed_words.len() >= MIN_FIT_WORDS {
            let known = typed_words.iter().filter(|word| self.knows(word)).count();
            self.fits_writer = known * 2 >= typed_words.len();
        }
        self.fits_writer
    }

    /// The number of the answers, the guesses and the starts of a word that the dictionary keeps.
    pub(super) fn kept_answers(&self) -> usize {
        let language_answers = self
            .languages
            .iter()
            .map(|language| language.answers.len() + language.guesses.len());
        self.word_starts.len() + language_answers.sum::<usize>()
    }

    fn knows(&mut self, word: &str) -> bool {
        self.languages.is_empty() || self.languages.iter_mut().any(|language| language.knows(word))
    }

    fn knows_start(&mut self, letters: &str) -> bool {
        let languages = &self.languages;
        kept_answer(&mut self.word_starts, letters, |letters| {
            languages
                .iter()
                .any(|language| language.spell_checker.is_word_start(letters))
        })
    }

    /// Whether a dictionary of the language of `text_before` checks the typed letters of its last
    /// word and knows them as a word. The dictionary of a language fits the text when it knows at
    /// least half of the last [`MAX_FIT_WORDS`] checked words that the writer finished in
    /// `text_before`. With fewer than [`MIN_FIT_WORDS`] such words, fewer than
    /// [`MIN_LANGUAGE_LETTERS`] typed letters, or when no dictionary fits, the dictionary of each
    /// language counts. Thus "reunion" in a Spanish text is no known word for an English and
    /// Spanish writer.
    pub(super) fn knows_typed_word(&mut self, text_before: &str) -> bool {
        let Some(letters) = typed_letters(text_before) else {
            return false;
        };
        self.languages.is_empty()
            || self
                .languages_of_typed_word(text_before, letters)
                .any(|language| language.knows(letters))
    }

    /// Returns the words that the dictionaries of the language of `text_before` offer in place of
    /// the typed letters of its last word, when they check these letters and none of them knows
    /// them. The language counts as for [`Dictionary::knows_typed_word`].
    fn guesses_for_typed_word(&mut self, text_before: &str) -> Vec<String> {
        let Some((letters, languages)) = self.guessing_languages(text_before) else {
            return Vec::new();
        };
        languages
            .into_iter()
            .flat_map(|language| language.guesses(letters))
            .collect()
    }

    /// Whether [`Dictionary::guesses_for_typed_word`] asks a dictionary for guesses that it did not
    /// give yet.
    fn asks_new_guesses(&mut self, text_before: &str) -> bool {
        self.guessing_languages(text_before)
            .is_some_and(|(letters, languages)| {
                languages
                    .iter()
                    .any(|language| !language.guesses.contains_key(letters))
            })
    }

    /// Returns the typed letters of the last word of `text_before` and the dictionaries of its
    /// language that offer guesses for them, as [`Dictionary::guesses_for_typed_word`] tells.
    /// `None` when they do not check these letters, or when one of them knows them.
    fn guessing_languages<'text>(
        &mut self,
        text_before: &'text str,
    ) -> Option<(&'text str, Vec<&mut LanguageDictionary>)> {
        let letters = typed_letters(text_before)?;
        let mut languages = self
            .languages_of_typed_word(text_before, letters)
            .collect::<Vec<_>>();
        let is_known = languages.iter_mut().any(|language| language.knows(letters));
        (!is_known).then_some((letters, languages))
    }

    /// Returns the dictionaries that fit the language of `text_before` for its typed `letters`, as
    /// [`Dictionary::knows_typed_word`] tells, else the dictionary of each language.
    fn languages_of_typed_word(
        &mut self,
        text_before: &str,
        letters: &str,
    ) -> impl Iterator<Item = &mut LanguageDictionary> {
        let typed_words = finished_words(text_before);
        let has_language =
            typed_words.len() >= MIN_FIT_WORDS && letters.chars().count() >= MIN_LANGUAGE_LETTERS;
        let fits = self
            .languages
            .iter_mut()
            .map(|language| !has_language || language.knows_most(&typed_words))
            .collect::<Vec<_>>();
        let has_fit = fits.contains(&true);
        self.languages
            .iter_mut()
            .zip(fits)
            .filter_map(move |(language, fits)| (fits || !has_fit).then_some(language))
    }

    /// Whether a dictionary that fits the language of `text_before` knows the typed letters of its
    /// last word as a word. A dictionary fits when it knows at least half of the last
    /// [`MAX_FIT_WORDS`] checked words that the writer finished there. With fewer than
    /// [`MIN_FIT_WORDS`] such words, the dictionary of each language counts, as for a fix
    /// ([`Dictionary::knows_typed_word`]), and the fit of an earlier text does not. A request for
    /// such letters needs no typo rule: a stop for a typo or a fix there asks again without the
    /// rule. A short word of another language, such as "como" in an English text, keeps the rule,
    /// because its fix can still show.
    pub(super) fn needs_no_typo_check(&mut self, text_before: &str) -> bool {
        let Some(letters) = typed_letters(text_before) else {
            return false;
        };
        let typed_words = finished_words(text_before);
        let has_language = typed_words.len() >= MIN_FIT_WORDS;
        self.languages
            .iter_mut()
            .any(|language| (!has_language || language.knows_most(&typed_words)) && language.knows(letters))
    }

    /// Whether the dictionary knows the typed letters of the last word of `text_before` as a word
    /// or the start of a word. Letters that it does not check ([`checked_words`]), such as a word
    /// with fewer than 3 letters, count as known.
    pub(super) fn knows_typed_start(&mut self, text_before: &str) -> bool {
        typed_letters(text_before).is_none_or(|letters| self.knows_start(letters))
    }

    /// Whether the dictionary knows the typed letters of the last word of `text_before` as a word
    /// or the start of a word, as [`Dictionary::knows_typed_start`] tells, from its kept answers and
    /// the check of a whole word only. `None` when only a new question about the start can tell,
    /// which takes some milliseconds on macOS. Letters after a kept start that starts no word start
    /// no word either.
    pub(super) fn kept_typed_start(&mut self, text_before: &str) -> Option<bool> {
        let Some(letters) = typed_letters(text_before) else {
            return Some(true);
        };
        if let Some(&is_start) = self.word_starts.get(letters) {
            return Some(is_start);
        }
        if self.languages.iter_mut().any(|language| language.knows(letters)) {
            return Some(true);
        }
        let follows_unknown_start = letters
            .char_indices()
            .skip(1)
            .any(|(end, _)| self.word_starts.get(&letters[..end]) == Some(&false));
        follows_unknown_start.then_some(false)
    }

    /// Whether the dictionary checks the typed letters of the last word of `text_before`, they are
    /// fewer than [`MIN_FIXED_START_LETTERS`], and it knows them as a word or the start of a word.
    pub(super) fn knows_short_typed_start(&mut self, text_before: &str) -> bool {
        typed_letters(text_before).is_some_and(|letters| {
            letters.chars().count() < MIN_FIXED_START_LETTERS && self.knows_start(letters)
        })
    }
}

/// Returns the last [`MAX_FIT_WORDS`] checked words that the writer finished in `text_before`,
/// from the last.
fn finished_words(text_before: &str) -> Vec<&str> {
    let finished = text_before.trim_end_matches(|character: char| !character.is_whitespace());
    finished
        .split_whitespace()
        .rev()
        .flat_map(checked_words)
        .take(MAX_FIT_WORDS)
        .collect()
}

/// Returns the typed letters of the last word of `text_before` that the dictionary checks.
fn typed_letters(text_before: &str) -> Option<&str> {
    let run = text_before.rsplit(char::is_whitespace).next().unwrap_or_default();
    checked_words(run).last()
}

/// Returns the answer in `answers` for `text`, else asks for it and keeps it.
fn kept_answer<T: Clone>(answers: &mut HashMap<String, T>, text: &str, ask: impl FnOnce(&str) -> T) -> T {
    if answers.len() >= MAX_KEPT_ANSWERS {
        answers.clear();
    }
    answers
        .entry(text.to_owned())
        .or_insert_with(|| ask(text))
        .clone()
}

/// What the dictionary gives a request for a typo in the word before the caret.
#[derive(Default)]
pub(super) enum DictionaryFix {
    #[default]
    None,
    /// The fix of the accents of the finished word before a typed space, whose fixed text the
    /// prompt of the request holds.
    Accent(Correction),
    /// The guesses one edit away from the typed letters of the last word, which the runner can take
    /// as a fix, after a stop for a typo without a fix.
    Guesses(Vec<String>),
}

/// Returns the fix of the accents of the finished word before the space that the user typed at
/// the end of `text_before`, with one of `, ; : ! ?` before that space or none. The fix comes when
/// the dictionaries of the language of the text do not know the word, and they offer one word
/// that differs from it only in the marks on its letters ([`accented_guess`]). The typed and the
/// fixed text of the fix end with that space and its sign.
pub(super) fn accent_fix(dictionary: &mut Dictionary, text_before: &str) -> Option<Correction> {
    let (before_space, after_word) = split_at_typed_space(text_before)?;
    let word = before_space.rsplit(char::is_whitespace).next()?;
    let fixed = accented_guess(word, &dictionary.guesses_for_typed_word(before_space))?;
    Some(Correction {
        typed: format!("{word}{after_word}"),
        fixed: format!("{fixed}{after_word}"),
    })
}

/// Whether [`accent_fix`] for `text_before` asks the dictionary for guesses that it did not give
/// yet, which can take a long time.
pub(super) fn accent_fix_asks_new_guesses(dictionary: &mut Dictionary, text_before: &str) -> bool {
    split_at_typed_space(text_before)
        .is_some_and(|(before_space, _)| dictionary.asks_new_guesses(before_space))
}

/// Splits `text_before` before the space that the user typed at its end, with one of
/// `, ; : ! ?` before that space or none, when one checked word comes before them. `None` for
/// another end.
fn split_at_typed_space(text_before: &str) -> Option<(&str, &str)> {
    let after_word = delimiter_at_end(text_before);
    let is_one_delimiter = match after_word.as_bytes() {
        [b' '] => true,
        [sign, b' '] => *sign != b' ',
        _ => false,
    };
    if !is_one_delimiter {
        return None;
    }
    let before_space = &text_before[..text_before.len() - after_word.len()];
    let word = before_space.rsplit(char::is_whitespace).next()?;
    checked_words(word)
        .eq([word])
        .then_some((before_space, after_word))
}

/// Returns the guesses of the dictionaries of the language of `text_before` for the typed letters
/// of its last word, when they do not know these letters: at most [`MAX_TYPO_GUESSES`] words one
/// edit away from them that keep their start. Fewer than [`MIN_GUESSED_LETTERS`] typed letters
/// get none.
pub(super) fn typed_letters_fix(dictionary: &mut Dictionary, text_before: &str) -> DictionaryFix {
    let Some(letters) =
        typed_letters(text_before).filter(|letters| letters.chars().count() >= MIN_GUESSED_LETTERS)
    else {
        return DictionaryFix::None;
    };
    let guesses = one_edit_guesses(letters, dictionary.guesses_for_typed_word(text_before));
    if guesses.is_empty() {
        DictionaryFix::None
    } else {
        DictionaryFix::Guesses(guesses)
    }
}

/// Returns the first [`MAX_TYPO_GUESSES`] of `guesses` that are one edit away from `word` and keep
/// its start ([`keeps_start`]), each once.
fn one_edit_guesses(word: &str, guesses: Vec<String>) -> Vec<String> {
    let typed = word.chars().collect::<Vec<_>>();
    let mut seen = HashSet::new();
    let mut kept = guesses
        .into_iter()
        .filter(|guess| {
            edit_distance(&typed, &guess.chars().collect::<Vec<_>>()) == 1 && keeps_start(&typed, guess)
        })
        .filter(|guess| seen.insert(guess.clone()))
        .collect::<Vec<_>>();
    kept.truncate(MAX_TYPO_GUESSES);
    kept
}

/// Returns the one word of `guesses` that differs from `word` only in more marks on its letters,
/// such as an accent or the tilde of "ñ", with the capital letters of `word`. `None` when no guess
/// or more than one guess differs in this way, or when `word` has a mark. A typed mark is often
/// right in a form that the dictionary does not know, such as the voseo "tenís", and the guess
/// "tenis" would remove it.
fn accented_guess(word: &str, guesses: &[String]) -> Option<String> {
    let lowercase = word.to_lowercase();
    if without_marks(&lowercase) != lowercase {
        return None;
    }
    let mut accented = guesses
        .iter()
        .map(|guess| guess.nfc().collect::<String>().to_lowercase())
        .filter(|guess| {
            *guess != lowercase
                && guess.chars().count() == lowercase.chars().count()
                && without_marks(guess) == lowercase
        })
        .collect::<Vec<_>>();
    accented.sort_unstable();
    accented.dedup();
    let [guess] = accented.as_slice() else {
        return None;
    };
    let with_case = word.chars().zip(guess.chars()).map(|(typed, guessed)| {
        if typed.is_uppercase() {
            guessed.to_uppercase().collect()
        } else {
            guessed.to_string()
        }
    });
    Some(with_case.collect())
}

/// Returns `text` without the marks on its letters, such as accents.
fn without_marks(text: &str) -> String {
    text.nfd()
        .filter(|&character| !is_combining_mark(character))
        .collect()
}

/// The words that the writer wrote or prefers: the words of the prompt and of the text after the
/// caret of a session, the words of its word bias, and the words of the earlier writing.
pub(super) struct WrittenWords<'session> {
    pub(super) session: &'session Session,
    pub(super) word_bias: Option<&'session WordBias>,
    /// The words of the earlier writing in lowercase.
    pub(super) history_words: &'session BTreeSet<String>,
}

impl WrittenWords<'_> {
    /// Whether the writer wrote or prefers `word`, in any case.
    fn holds(&self, word: &str) -> bool {
        let lowercase = word.to_lowercase();
        let session = self.session;
        let is_in_session = [&session.preface.text, &session.text_before, &session.text_after]
            .into_iter()
            .any(|text| words(text).any(|written| written == lowercase));
        is_in_session
            || self.history_words.contains(&lowercase)
            || self.word_bias.is_some_and(|bias| {
                bias.words
                    .iter()
                    .any(|(written, _)| written.to_lowercase() == lowercase)
            })
    }
}

impl Engine {
    /// Cuts each suggestion of the model before a word that no one of `spell_checkers`, the
    /// dictionary of each language that the user writes, knows, and that the writer did not
    /// write. Where the typo rule took typed letters that they know for a typo, asks again without
    /// the rule.
    pub(crate) fn use_spell_checkers(&mut self, spell_checkers: Vec<Box<dyn SpellChecker>>) {
        self.dictionary = Some(Dictionary::new(spell_checkers));
    }

    /// Whether the typed letters of the last word before the caret start a word that the
    /// dictionary or the earlier writing knows, without a new question about a start
    /// ([`Dictionary::kept_typed_start`]). Letters that the dictionary does not check count as
    /// known. `None` when only that question can tell, or without a dictionary or a session.
    pub(super) fn kept_typed_start(&mut self) -> Option<bool> {
        let (dictionary, session) = (self.dictionary.as_mut()?, self.session.as_ref()?);
        let text_before = &session.text_before;
        match dictionary.kept_typed_start(text_before) {
            Some(true) => Some(true),
            _ if starts_history_word(&self.history_words, text_before) => Some(true),
            kept => kept,
        }
    }
}

/// Whether the typed letters of the last word of `text_before` start a word of `history_words`, the
/// words of the earlier writing in lowercase.
fn starts_history_word(history_words: &BTreeSet<String>, text_before: &str) -> bool {
    let Some(start) = typed_letters(text_before).map(str::to_lowercase) else {
        return false;
    };
    history_words
        .range::<str, _>((Bound::Included(start.as_str()), Bound::Unbounded))
        .next()
        .is_some_and(|word| word.starts_with(&start))
}

/// Whether the typed letters of the last word of `text_before` start a longer word of the lines
/// around the field that `preface` shows. A word that ends with these letters does not count,
/// because a terminal shows the typed letters again, and each typo would then be a known word.
pub(super) fn starts_screen_word(preface: &Preface, text_before: &str) -> bool {
    let Some(start) = typed_letters(text_before).map(str::to_lowercase) else {
        return false;
    };
    preface
        .screen_lines()
        .iter()
        .flat_map(|line| words(line))
        .any(|word| word.len() > start.len() && word.starts_with(&start))
}

/// Returns `suggestion`, the ghost text after `text_before`, up to its first word that the
/// `dictionary` does not know and that the `written` words do not hold, without the whitespace
/// before that word. A first word that finishes the last word of `text_before` counts with its
/// typed letters. Without a dictionary, or with one that does not fit the language of the writer
/// ([`Dictionary::fits_writer`]), it returns all of `suggestion`.
pub(super) fn known_start<'text>(
    dictionary: Option<&mut Dictionary>,
    text_before: &str,
    suggestion: &'text str,
    written: &WrittenWords<'_>,
) -> &'text str {
    let Some(dictionary) = dictionary else {
        return suggestion;
    };
    if !dictionary.fits_writer(text_before) {
        return suggestion;
    }
    let typed_letters = if suggestion.starts_with(char::is_whitespace) {
        ""
    } else {
        text_before.rsplit(char::is_whitespace).next().unwrap_or_default()
    };
    before_unknown_word(typed_letters, suggestion, |word| {
        dictionary.knows(word) || written.holds(word)
    })
}

/// Returns `suggestion` up to the run without whitespace that holds its first word that `is_known`
/// does not accept, without the whitespace before that run. The first run also has the
/// `typed_letters` before it.
fn before_unknown_word<'text>(
    typed_letters: &str,
    suggestion: &'text str,
    mut is_known: impl FnMut(&str) -> bool,
) -> &'text str {
    let text = format!("{typed_letters}{suggestion}");
    let cut = word_starts(&text)
        .find(|&start| {
            let run = text[start..]
                .split(char::is_whitespace)
                .next()
                .unwrap_or_default();
            checked_words(run).any(|word| !is_known(word))
        })
        .map(|start| start.saturating_sub(typed_letters.len()));
    cut.map_or(suggestion, |end| suggestion[..end].trim_end())
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;
    use crate::test_support::FakeSpellChecker;

    fn dictionary_of(spell_checker: FakeSpellChecker) -> Dictionary {
        Dictionary::new(vec![Box::new(spell_checker)])
    }

    #[test]
    fn dictionaries_know_a_word_that_any_of_them_knows() {
        let mut dictionary = Dictionary::new(vec![
            Box::new(FakeSpellChecker::without(&["casa", "zorbly"])),
            Box::new(FakeSpellChecker::without(&["house", "zorbly"])),
        ]);

        let answers = ["casa", "house", "zorbly"].map(|word| dictionary.knows(word));

        assert_eq!(answers, [true, true, false]);
    }

    #[test]
    fn no_dictionary_knows_each_word_and_no_start_of_a_word() {
        let mut dictionary = Dictionary::new(Vec::new());

        let answers = (dictionary.knows("zorbly"), dictionary.knows_start("zor"));

        assert_eq!(answers, (true, false));
    }

    #[test]
    fn typed_start_is_the_last_checked_word_of_the_last_run() {
        let mut dictionary = dictionary_of(FakeSpellChecker {
            unknown_starts: vec!["kno", "Frid"],
            ..FakeSpellChecker::default()
        });
        let texts = [
            "a well-kno",
            "on (Frid",
            "on Friday?",
            "the 15t",
            "on Fr",
            "a known-word",
        ];

        let answers = texts.map(|text| dictionary.knows_typed_start(text));

        assert_eq!(answers, [false, false, true, true, true, true]);
    }

    #[test]
    fn typed_word_is_known_only_when_the_dictionary_checks_it() {
        let mut dictionary = dictionary_of(FakeSpellChecker::without(&["teh"]));
        let texts = ["the ope", "the teh", "the B", "the 15t"];

        let answers = texts.map(|text| dictionary.knows_typed_word(text));

        assert_eq!(answers, [true, false, false, false]);
    }

    #[test]
    fn dictionary_counts_each_kept_answer_and_start() {
        let mut dictionary = Dictionary::new(vec![
            Box::new(FakeSpellChecker::without(&["casa"])),
            Box::new(FakeSpellChecker::default()),
        ]);
        dictionary.knows("casa");
        dictionary.knows("zorbly");
        dictionary.knows_start("zor");

        let kept = dictionary.kept_answers();

        assert_eq!(kept, 4);
    }

    #[test]
    fn dictionary_forgets_its_answers_when_it_keeps_the_most() {
        let mut dictionary = dictionary_of(FakeSpellChecker::default());
        (0..MAX_KEPT_ANSWERS).for_each(|word| _ = dictionary.knows(&format!("word{word}")));

        dictionary.knows("zorbly");

        assert_eq!(dictionary.kept_answers(), 1);
    }

    #[test]
    fn dictionary_asks_about_the_same_start_once() {
        let checked_words = Rc::new(Cell::new(0));
        let mut dictionary = dictionary_of(FakeSpellChecker {
            checked_words: Rc::clone(&checked_words),
            ..FakeSpellChecker::default()
        });
        dictionary.knows_typed_start("before Frid");

        dictionary.knows_typed_start("before Frid");

        assert_eq!(checked_words.get(), 1);
    }

    #[test]
    fn kept_typed_start_needs_a_question_only_for_a_new_start_that_is_no_word() {
        let mut dictionary = dictionary_of(FakeSpellChecker {
            unknown: vec!["Zorb", "Zorbl", "Frid"],
            unknown_starts: vec!["Zorb"],
            ..FakeSpellChecker::default()
        });
        dictionary.knows_typed_start("at Zorb");
        let texts = ["at Zorb", "at Zorbl", "the ope", "the 15t", "on Frid"];

        let answers = texts.map(|text| dictionary.kept_typed_start(text));

        assert_eq!(answers, [Some(false), Some(false), Some(true), Some(true), None]);
    }

    fn guesses(words: &[&str]) -> Vec<String> {
        words.iter().map(|&word| word.to_owned()).collect()
    }

    #[test]
    fn one_guess_with_only_more_marks_on_the_letters_is_the_accented_word() {
        let cases = [
            ("comi", &["como", "comí", "comió", "Comí"][..]),
            ("pequeno", &["pequeño", "pequeña"]),
            ("corazon", &["corazón", "Corazon"]),
            ("mas", &["más", "mas", "mes"]),
        ];

        let accented = cases.map(|(word, words)| accented_guess(word, &guesses(words)));

        assert_eq!(
            accented,
            [
                Some("comí".to_owned()),
                Some("pequeño".to_owned()),
                Some("corazón".to_owned()),
                Some("más".to_owned())
            ]
        );
    }

    #[test]
    fn accented_word_keeps_the_capital_letters_of_the_typed_word() {
        let accented = ["Tambien", "TAMBIEN"].map(|word| accented_guess(word, &guesses(&["también"])));

        assert_eq!(accented, [Some("También".to_owned()), Some("TAMBIÉN".to_owned())]);
    }

    #[test]
    fn guesses_with_other_letters_or_two_accented_guesses_give_no_accented_word() {
        let cases = [
            ("sabis", &["sabes", "sabía", "sabías"][..]),
            ("ano", &["año", "anó"]),
        ];

        let accented = cases.map(|(word, words)| accented_guess(word, &guesses(words)));

        assert_eq!(accented, [None, None]);
    }

    #[test]
    fn typed_word_with_a_mark_gives_no_accented_word() {
        let cases = [("tenís", &["tenis", "teñís"][..]), ("sabés", &["sabes"])];

        let accented = cases.map(|(word, words)| accented_guess(word, &guesses(words)));

        assert_eq!(accented, [None, None]);
    }

    #[test]
    fn guesses_one_edit_away_that_keep_the_start_come_once_in_their_order_up_to_three() {
        let words = [
            "goverments",
            "government",
            "governed",
            "foverment",
            "government",
            "goverment",
            "governmint",
            "goveRment",
        ];

        let kept = one_edit_guesses("goverment", guesses(&words));

        assert_eq!(kept, guesses(&["goverments", "government", "goveRment"]));
    }

    fn cut_without(unknown: &[&str], typed_letters: &str, suggestion: &str) -> String {
        before_unknown_word(typed_letters, suggestion, |word| !unknown.contains(&word)).to_owned()
    }

    #[test]
    fn suggestion_ends_before_the_run_with_the_first_unknown_word() {
        let cases = [
            (&["prostu"][..], "", " prostu nie", ""),
            (&["prostu"], "", "vamos prostu nie", "vamos"),
            (&["Turjal"], "Tu", "rjal.", ""),
            (&["Turjal"], "", "call (Turjal) today", "call"),
            (&["knwn"], "", "a well-knwn fact", "a"),
            (&["Turjal"], "", "all known words", "all known words"),
        ];

        let cuts = cases
            .map(|(unknown, typed_letters, suggestion, _)| cut_without(unknown, typed_letters, suggestion));

        assert_eq!(cuts, cases.map(|(_, _, _, expected)| expected.to_owned()));
    }
}
