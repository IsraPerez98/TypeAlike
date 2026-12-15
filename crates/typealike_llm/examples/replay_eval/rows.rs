//! Finds the rows of the replay: the key requests at the start of a word, each with the word that
//! the user typed next.

use std::collections::HashMap;
use std::collections::hash_map::Entry;

use crate::suggestion_log::KeyRequest;

/// The heading before the text before the caret, with the signs around it, as `prompt` of
/// `typealike_core` writes it. The prompt module of core is private, so this copy must follow it.
const TEXT_HEADING_JOIN: &str = "\n\nThe part of my writing that I am typing now:\n";
/// The later requests in a row that do not continue the typed text, after which the user typed
/// something else.
const MAX_MISSES: usize = 3;
/// The app of a request after no read of the field, as in a log of Windows.
pub const UNKNOWN_APP: &str = "(unknown)";

/// A key request at the start of a word, and the word that the user typed there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    /// The id of the key request.
    pub id: usize,
    pub app: String,
    pub prompt: String,
    /// The whole word after the typed text of the prompt.
    pub target: String,
}

/// Returns the preface of `prompt` and the text before the caret: the parts before and after the
/// last heading. The preface ends before the blank line of the heading.
pub fn split_prompt(prompt: &str) -> Option<(&str, &str)> {
    let start = prompt.rfind(TEXT_HEADING_JOIN)?;
    Some((&prompt[..start], &prompt[start + TEXT_HEADING_JOIN.len()..]))
}

/// Returns a row for each of `requests` whose typed text ends with a space and whose next word is
/// known.
///
/// The text that the user really typed is the longest typed text of the later requests in the
/// same app that starts with the typed text of the request. The scan stops at another app, or
/// after [`MAX_MISSES`] requests in a row that do not continue it. Of the rows with the same typed
/// text and the same word, only the last one stays, because a later request with the same text
/// holds the newer screen text.
pub fn find_rows(requests: &[KeyRequest]) -> Vec<Row> {
    let mut rows = Vec::<Row>::new();
    let mut row_of_text = HashMap::new();
    for (index, request) in requests.iter().enumerate() {
        let Some((_, typed)) = split_prompt(&request.prompt) else {
            continue;
        };
        if !typed.ends_with(' ') {
            continue;
        }
        let typed_later = typed_continuation(typed, request.app.as_deref(), &requests[index + 1..]);
        let Some(target) = first_whole_word(&typed_later[typed.len()..]) else {
            continue;
        };
        let row = Row {
            id: request.id,
            app: request.app.clone().unwrap_or_else(|| UNKNOWN_APP.to_owned()),
            prompt: request.prompt.clone(),
            target: target.to_owned(),
        };
        match row_of_text.entry((typed, target)) {
            Entry::Occupied(entry) => rows[*entry.get()] = row,
            Entry::Vacant(entry) => {
                entry.insert(rows.len());
                rows.push(row);
            }
        }
    }
    rows
}

/// Returns the longest typed text of the `later` requests in `app` that starts with `typed`, or
/// `typed` when none does.
fn typed_continuation<'text>(typed: &'text str, app: Option<&str>, later: &'text [KeyRequest]) -> &'text str {
    let mut longest = typed;
    let mut misses = 0;
    for request in later.iter().take_while(|request| request.app.as_deref() == app) {
        let Some((_, later_typed)) =
            split_prompt(&request.prompt).filter(|(_, text)| text.starts_with(typed))
        else {
            misses += 1;
            if misses == MAX_MISSES {
                break;
            }
            continue;
        };
        misses = 0;
        if later_typed.len() > longest.len() {
            longest = later_typed;
        }
    }
    longest
}

/// Returns the first word of `text` without the signs at its end, when the word is whole: a space
/// or a sign comes after it. A word at the end of `text` without a sign can go on.
fn first_whole_word(text: &str) -> Option<&str> {
    let end = text.find(char::is_whitespace);
    let run = &text[..end.unwrap_or(text.len())];
    let word = run.trim_end_matches(|character: char| !character.is_alphanumeric());
    let is_whole = end.is_some() || word.len() < run.len();
    (is_whole && !word.is_empty()).then_some(word)
}

/// Keeps the rows of `apps`, or each row when `apps` is empty.
pub fn keep_apps(rows: &mut Vec<Row>, apps: &[String]) {
    if !apps.is_empty() {
        rows.retain(|row| apps.contains(&row.app));
    }
}

/// Keeps `max_rows` of `rows`, picked at random with `seed`, in the order of the log.
pub fn pick_rows(rows: &mut Vec<Row>, max_rows: usize, seed: u64) {
    rows.sort_by_key(|row| shuffle_key(seed, row.id));
    rows.truncate(max_rows);
    rows.sort_by_key(|row| row.id);
}

/// Returns the place of the row `id` in the random order of `seed`: the `SplitMix64` mix of both.
fn shuffle_key(seed: u64, id: usize) -> u64 {
    let id = u64::try_from(id).unwrap_or(u64::MAX);
    let mut key = seed.wrapping_add(id.wrapping_mul(0x9E37_79B9_7F4A_7C15));
    key = (key ^ (key >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    key = (key ^ (key >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    key ^ (key >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(id: usize, app: &str, typed: &str) -> KeyRequest {
        KeyRequest {
            id,
            app: Some(app.to_owned()),
            prompt: format!("I type the text below.{TEXT_HEADING_JOIN}{typed}"),
        }
    }

    fn targets(rows: &[Row]) -> Vec<(usize, &str)> {
        rows.iter().map(|row| (row.id, row.target.as_str())).collect()
    }

    fn row(id: usize, app: &str) -> Row {
        Row {
            id,
            app: app.to_owned(),
            prompt: String::new(),
            target: String::new(),
        }
    }

    #[test]
    fn heading_join_is_the_join_of_the_prompt_of_core() {
        let core_prompt = include_str!("../../../typealike_core/src/prompt.rs");

        let has_join = [
            format!("\"{}\"", TEXT_HEADING_JOIN.trim()),
            r#""{preface}\n\n{TEXT_HEADING}\n{text_before}""#.to_owned(),
        ]
        .map(|source| core_prompt.contains(&source));

        assert_eq!(has_join, [true, true]);
    }

    #[test]
    fn split_prompt_divides_the_preface_from_the_typed_text_at_the_last_heading() {
        let prompt = format!("Frame{TEXT_HEADING_JOIN}old{TEXT_HEADING_JOIN}Hi Lou ");

        let parts = split_prompt(&prompt);

        assert_eq!(
            parts,
            Some((format!("Frame{TEXT_HEADING_JOIN}old").as_str(), "Hi Lou "))
        );
    }

    #[test]
    fn first_whole_word_needs_a_space_or_a_sign_after_it() {
        let cases = [
            ("dock at", Some("dock")),
            ("dock.", Some("dock")),
            ("don't, ", Some("don't")),
            ("doc", None),
            ("\nnext", None),
            ("?! ", None),
        ];

        let words = cases.map(|(text, _)| first_whole_word(text));

        assert_eq!(words, cases.map(|(_, word)| word));
    }

    #[test]
    fn target_is_the_first_word_of_the_longest_later_text_of_the_same_app() {
        let requests = [
            request(1, "Chatter", "See you at the "),
            request(2, "Chatter", "See you at the d"),
            request(3, "Chatter", "See you at the dock "),
            request(4, "Chatter", "See you at the dock at "),
        ];

        let rows = find_rows(&requests);

        assert_eq!(targets(&rows), [(1, "dock"), (3, "at")]);
    }

    #[test]
    fn later_text_in_another_app_is_no_continuation() {
        let requests = [
            request(1, "Chatter", "See you at the "),
            request(2, "Inkpad", "See you at the dock "),
        ];

        let rows = find_rows(&requests);

        assert_eq!(targets(&rows), []);
    }

    #[test]
    fn scan_stops_after_three_requests_in_a_row_that_do_not_continue_the_text() {
        let requests = [
            request(1, "Chatter", "Lunch at "),
            request(2, "Chatter", "Lunch a"),
            request(3, "Chatter", "Lunch "),
            request(4, "Chatter", "Lunch"),
            request(5, "Chatter", "Lunch at noon "),
        ];

        let rows = find_rows(&requests);

        assert_eq!(targets(&rows), [(3, "at")]);
    }

    #[test]
    fn two_misses_then_a_continuation_still_count() {
        let requests = [
            request(1, "Chatter", "Lunch at "),
            request(2, "Chatter", "Lunch a"),
            request(3, "Chatter", "Lunch "),
            request(4, "Chatter", "Lunch at noon "),
        ];

        let rows = find_rows(&requests);

        assert_eq!(targets(&rows), [(1, "noon"), (3, "at")]);
    }

    #[test]
    fn same_typed_text_and_word_keep_the_last_request() {
        let requests = [
            request(1, "Chatter", "Thanks for the "),
            request(2, "Chatter", "Thanks for the "),
            request(3, "Chatter", "Thanks for the map "),
        ];

        let rows = find_rows(&requests);

        assert_eq!(targets(&rows), [(2, "map")]);
    }

    #[test]
    fn request_without_an_app_gets_the_unknown_app() {
        let requests = [
            KeyRequest {
                app: None,
                ..request(1, "", "Ok ")
            },
            KeyRequest {
                app: None,
                ..request(2, "", "Ok then ")
            },
        ];

        let rows = find_rows(&requests);

        assert_eq!(rows.first().map(|row| row.app.as_str()), Some(UNKNOWN_APP));
    }

    #[test]
    fn keep_apps_keeps_only_the_named_apps() {
        let mut rows = vec![row(1, "Chatter"), row(2, "Inkpad"), row(3, UNKNOWN_APP)];

        keep_apps(&mut rows, &["Inkpad".to_owned()]);

        assert_eq!(rows, [row(2, "Inkpad")]);
    }

    #[test]
    fn pick_rows_keeps_the_same_rows_for_the_same_seed_in_the_order_of_the_log() {
        let all = (1..=50).map(|id| row(id, "Chatter")).collect::<Vec<_>>();
        let (mut first, mut second, mut other) = (all.clone(), all.clone(), all);

        pick_rows(&mut first, 5, 7);
        pick_rows(&mut second, 5, 7);
        pick_rows(&mut other, 5, 8);

        let ids = |rows: &[Row]| rows.iter().map(|row| row.id).collect::<Vec<_>>();
        assert!(
            ids(&first) == ids(&second)
                && ids(&first) != ids(&other)
                && ids(&first).is_sorted()
                && first.len() == 5,
            "{:?} {:?}",
            ids(&first),
            ids(&other)
        );
    }
}
