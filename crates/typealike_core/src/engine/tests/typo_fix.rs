//! Tests the fix of a typo before the caret and how Tab accepts it.

use crate::engine::{AfterAccept, Engine, NoGhostReason, Reaction, WordFix};
use crate::inference::{Completion, Correction, InferenceError};
use crate::key::{Key, Press};
use crate::settings::{Settings, TypoFix};
use crate::test_support::{ExpectedRequest, completion};

use super::support::{
    FakeDesktop, accept, engine_waiting_for, engine_waiting_with, engine_with, press, request, type_text,
    word_checking_request_for,
};

#[expect(clippy::unnecessary_wraps, reason = "on_completion takes a Result")]
fn correction(typed: &str, fixed: &str, text: &str) -> Result<Completion, InferenceError> {
    Ok(Completion {
        correction: Some(Correction {
            typed: typed.to_owned(),
            fixed: fixed.to_owned(),
        }),
        ..completion(text).expect("the completion has text")
    })
}

fn word_fix(typo: &str, word: &str, rest: &str) -> WordFix {
    WordFix {
        typo: typo.to_owned(),
        word: word.to_owned(),
        rest: rest.to_owned(),
    }
}

fn engine_showing_a_fix() -> Engine {
    engine_showing_a_fix_with("very soon")
}

/// Returns an engine that shows the fix of "dlei" in "the dlei", kept through a typed space.
fn engine_showing_a_fix_after_a_space() -> Engine {
    let mut engine = engine_showing_a_fix();
    press(&mut engine, Key::Char(' '));
    engine
}

/// Presses Tab in a field whose text before the caret is `before_caret`.
fn press_tab_in_field(engine: &mut Engine, before_caret: &str) -> Reaction {
    engine.on_key(
        Key::Tab,
        Press::First,
        &FakeDesktop::with_field_text(before_caret),
    )
}

fn replace_after_the_space() -> Reaction {
    Reaction::Replace {
        deleted: 5,
        text: "delivery ".to_owned(),
        then: AfterAccept::Rest("soon".to_owned()),
    }
}

/// Returns an engine that shows the fix of "dlei" in "the dlei", with `text` after the fixed
/// letters "deli".
fn engine_showing_a_fix_with(text: &str) -> Engine {
    let mut engine = engine_waiting_for("the dlei");
    engine.on_completion(correction(" dlei", " deli", text));
    engine
}

#[test]
fn completion_that_fixes_a_typo_shows_the_fix() {
    let mut engine = engine_waiting_for("the dlei");

    let reaction = engine.on_completion(correction(" dlei", " deli", "very soon"));

    assert_eq!(reaction, Reaction::ShowFix(word_fix("dlei", "delivery", " soon")));
}

#[test]
fn fix_that_finishes_its_word_shows_the_rest_after_it() {
    let mut engine = engine_waiting_for("I will recieve");

    let reaction = engine.on_completion(correction(" recieve", " receive", " the parcel"));

    assert_eq!(
        reaction,
        Reaction::ShowFix(word_fix("recieve", "receive", " the parcel"))
    );
}

#[test]
fn fix_of_a_word_before_a_typed_space_or_sign_keeps_them_after_the_fixed_word() {
    let cases = [
        (
            " recieve ",
            " receive ",
            word_fix("recieve ", "receive ", "the parcel"),
        ),
        (
            " recieve, ",
            " receive, ",
            word_fix("recieve, ", "receive, ", "the parcel"),
        ),
    ];

    let reactions = cases.each_ref().map(|(typed, fixed, _)| {
        let mut engine = engine_waiting_for(&format!("I will{typed}"));
        engine.on_completion(correction(typed, fixed, "the parcel"))
    });

    assert_eq!(reactions, cases.map(|(_, _, fix)| Reaction::ShowFix(fix)));
}

#[test]
fn tab_on_a_fix_replaces_the_typo_with_the_fixed_word() {
    let mut engine = engine_showing_a_fix();

    let reaction = press(&mut engine, Key::Tab);

    assert_eq!(
        reaction,
        Reaction::Replace {
            deleted: 4,
            text: "delivery".to_owned(),
            then: AfterAccept::Rest(" soon".to_owned()),
        }
    );
}

#[test]
fn tab_on_a_fix_without_a_rest_requests_the_next_suggestion() {
    let mut engine = engine_waiting_for("the dlei");
    engine.on_completion(correction(" dlei", " deli", "very"));

    let reaction = press(&mut engine, Key::Tab);

    assert_eq!(
        reaction,
        Reaction::Replace {
            deleted: 4,
            text: "delivery".to_owned(),
            then: AfterAccept::Next(Box::new(request("the delivery"))),
        }
    );
}

#[test]
fn tab_on_a_fix_leaves_the_closing_punctuation_for_the_next_tab() {
    let mut engine = engine_waiting_for("the dlei");
    engine.on_completion(correction(" dlei", " deli", "very, soon"));

    let reaction = press(&mut engine, Key::Tab);

    assert_eq!(
        reaction,
        Reaction::Replace {
            deleted: 4,
            text: "delivery".to_owned(),
            then: AfterAccept::Rest(", soon".to_owned()),
        }
    );
}

#[test]
fn tab_after_a_fix_types_only_its_closing_punctuation() {
    let mut engine = engine_waiting_for("the dlei");
    engine.on_completion(correction(" dlei", " deli", "very, soon then"));
    press(&mut engine, Key::Tab);

    let reaction = press(&mut engine, Key::Tab);

    assert_eq!(reaction, accept(",", " soon then"));
}

#[test]
fn text_before_the_caret_holds_the_fixed_word_after_tab() {
    let mut engine = engine_showing_a_fix();
    press(&mut engine, Key::Tab);
    press(&mut engine, Key::Escape);
    engine.end_field_pause();

    let reaction = press(&mut engine, Key::Backspace);

    assert_eq!(reaction, request("the deliver"));
}

#[test]
fn fix_does_not_show_again_after_a_backspace() {
    let mut engine = engine_showing_a_fix();
    press(&mut engine, Key::Char('x'));

    let reaction = press(&mut engine, Key::Backspace);

    assert_eq!(reaction, request("the dlei"));
}

#[test]
fn typing_while_a_fix_shows_asks_again() {
    let mut engine = engine_showing_a_fix();

    let reaction = press(&mut engine, Key::Char('v'));

    assert_eq!(reaction, request("the dleiv"));
}

#[test]
fn escape_on_a_fix_pauses_the_field() {
    let mut engine = engine_showing_a_fix();

    let reaction = press(&mut engine, Key::Escape);

    assert_eq!(reaction, Reaction::PauseField);
}

#[test]
fn fix_with_a_bad_suggestion_after_it_hides() {
    let mut engine = engine_waiting_for("the dlei");

    let reaction = engine.on_completion(correction(" dlei", " deli", "very very very very"));

    assert_eq!(reaction, Reaction::Hide);
}

#[test]
fn fix_with_only_signs_after_its_word_shows_the_fix_and_the_signs() {
    let mut engine = engine_waiting_for("see you on Wenesday");

    let reaction = engine.on_completion(correction(" Wenesday", " Wednesday", ".\n\n"));

    assert_eq!(
        reaction,
        Reaction::ShowFix(word_fix("Wenesday", "Wednesday", "."))
    );
}

#[test]
fn fix_of_text_that_does_not_end_the_text_before_the_caret_hides() {
    let mut engine = engine_waiting_for("the dlei");

    let reaction = engine.on_completion(correction(" plea", " please", " help"));

    assert_eq!(reaction, Reaction::Hide);
}

#[test]
fn fix_with_typo_fixes_off_hides() {
    let mut engine = engine_with(&Settings {
        typo_fix: TypoFix::Off,
        ..Settings::default()
    });
    type_text(&mut engine, "the dlei");

    let reaction = engine.on_completion(correction(" dlei", " deli", "very soon"));

    assert_eq!(reaction, Reaction::Hide);
}

#[test]
fn fix_with_typo_fixes_off_names_nothing_to_show() {
    let settings = Settings {
        typo_fix: TypoFix::Off,
        ..Settings::default()
    };
    let mut engine = engine_waiting_with(&settings, "the dlei");

    engine.on_completion(correction(" dlei", " deli", "very soon"));

    assert_eq!(engine.take_no_ghost_reason(), Some(NoGhostReason::NothingToShow));
}

#[test]
fn space_after_a_fix_keeps_the_fix_with_the_space() {
    let mut engine = engine_showing_a_fix_with("very");

    let reaction = press(&mut engine, Key::Char(' '));

    assert_eq!(reaction, Reaction::ShowFix(word_fix("dlei ", "delivery ", "")));
}

#[test]
fn each_sign_after_a_fix_keeps_the_fix_with_the_sign() {
    let signs = [',', ';', ':', '!', '?'];

    let reactions = signs.map(|sign| press(&mut engine_showing_a_fix_with("very"), Key::Char(sign)));

    assert_eq!(
        reactions,
        [
            ("dlei,", "delivery,"),
            ("dlei;", "delivery;"),
            ("dlei:", "delivery:"),
            ("dlei!", "delivery!"),
            ("dlei?", "delivery?"),
        ]
        .map(|(typo, word)| Reaction::ShowFix(word_fix(typo, word, "")))
    );
}

#[test]
fn sign_and_then_a_space_after_a_fix_keep_the_fix() {
    let mut engine = engine_showing_a_fix_with("very");

    let reaction = type_text(&mut engine, ", ");

    assert_eq!(reaction, Reaction::ShowFix(word_fix("dlei, ", "delivery, ", "")));
}

#[test]
fn kept_fix_keeps_the_rest_after_the_typed_delimiter() {
    let mut engine = engine_showing_a_fix_with("very, soon");

    let reaction = type_text(&mut engine, ", ");

    assert_eq!(
        reaction,
        Reaction::ShowFix(word_fix("dlei, ", "delivery, ", "soon"))
    );
}

#[test]
fn kept_fix_drops_a_rest_that_does_not_start_with_the_typed_delimiter() {
    let mut engine = engine_showing_a_fix();

    let reaction = press(&mut engine, Key::Char(','));

    assert_eq!(reaction, Reaction::ShowFix(word_fix("dlei,", "delivery,", "")));
}

#[test]
fn tab_after_a_kept_delimiter_replaces_the_typo_and_the_delimiter() {
    let mut engine = engine_showing_a_fix();
    press(&mut engine, Key::Char(' '));

    let reaction = press(&mut engine, Key::Tab);

    assert_eq!(
        reaction,
        Reaction::Replace {
            deleted: 5,
            text: "delivery ".to_owned(),
            then: AfterAccept::Rest("soon".to_owned()),
        }
    );
}

#[test]
fn tab_after_a_kept_delimiter_without_a_rest_requests_the_next_suggestion() {
    let mut engine = engine_showing_a_fix_with("very");
    type_text(&mut engine, ", ");

    let reaction = press(&mut engine, Key::Tab);

    assert_eq!(
        reaction,
        Reaction::Replace {
            deleted: 6,
            text: "delivery, ".to_owned(),
            then: AfterAccept::Next(Box::new(word_checking_request_for("the delivery, "))),
        }
    );
}

#[test]
fn second_space_after_a_fix_asks_again() {
    let mut engine = engine_showing_a_fix();

    let reaction = type_text(&mut engine, "  ");

    assert_eq!(reaction, request("the dlei  "));
}

#[test]
fn second_sign_after_a_fix_asks_again() {
    let mut engine = engine_showing_a_fix();

    let reaction = type_text(&mut engine, ",,");

    assert_eq!(reaction, request("the dlei,,"));
}

#[test]
fn sign_after_a_kept_space_asks_again() {
    let mut engine = engine_showing_a_fix();

    let reaction = type_text(&mut engine, " ,");

    assert_eq!(reaction, word_checking_request_for("the dlei ,"));
}

#[test]
fn letter_after_a_kept_delimiter_asks_again() {
    let mut engine = engine_showing_a_fix();

    let reaction = type_text(&mut engine, " d");

    assert_eq!(reaction, word_checking_request_for("the dlei d"));
}

#[test]
fn backspace_after_a_kept_delimiter_asks_again() {
    let mut engine = engine_showing_a_fix();
    press(&mut engine, Key::Char(' '));

    let reaction = press(&mut engine, Key::Backspace);

    assert_eq!(reaction, request("the dlei"));
}

#[test]
fn space_after_a_typo_with_typo_fixes_off_asks_again() {
    let settings = Settings {
        typo_fix: TypoFix::Off,
        ..Settings::default()
    };
    let mut engine = engine_waiting_with(&settings, "the dlei");
    engine.on_completion(correction(" dlei", " deli", "very soon"));

    let reaction = press(&mut engine, Key::Char(' '));

    let expected = ExpectedRequest {
        typo_check: settings.typo_check(),
        ..ExpectedRequest::framed(&[], "the dlei ")
    };
    assert_eq!(reaction, Reaction::from(expected));
}

#[test]
fn tab_on_a_kept_fix_replaces_the_typo_while_the_field_shows_it() {
    let mut engine = engine_showing_a_fix_after_a_space();

    let reaction = press_tab_in_field(&mut engine, "the dlei ");

    assert_eq!(reaction, replace_after_the_space());
}

#[test]
fn tab_on_a_kept_fix_replaces_the_typo_when_the_field_read_is_older_than_its_delimiter() {
    let reads = ["the dlei", "the dlei,"];

    let reactions = reads.map(|read| {
        let mut engine = engine_showing_a_fix_with("very");
        type_text(&mut engine, ", ");
        press_tab_in_field(&mut engine, read)
    });

    let replace = Reaction::Replace {
        deleted: 6,
        text: "delivery, ".to_owned(),
        then: AfterAccept::Next(Box::new(word_checking_request_for("the delivery, "))),
    };
    assert_eq!(reactions, [replace.clone(), replace]);
}

#[test]
fn tab_on_a_kept_fix_takes_a_no_break_space_of_the_field_for_its_space() {
    let mut engine = engine_showing_a_fix_after_a_space();

    let reaction = press_tab_in_field(&mut engine, "the dlei\u{a0}");

    assert_eq!(reaction, replace_after_the_space());
}

#[test]
fn tab_on_a_kept_fix_replaces_the_typo_when_the_field_text_is_unknown() {
    let mut engine = engine_showing_a_fix_after_a_space();

    let reaction = engine.on_key(Key::Tab, Press::First, &FakeDesktop::default());

    assert_eq!(reaction, replace_after_the_space());
}

#[test]
fn tab_on_a_kept_fix_that_the_app_changed_swallows_the_tab() {
    let mut engine = engine_showing_a_fix_after_a_space();

    let reaction = press_tab_in_field(&mut engine, "the deli ");

    assert_eq!(reaction, Reaction::Swallow);
}

#[test]
fn key_after_a_refused_fix_continues_the_text_of_the_field() {
    let mut engine = engine_showing_a_fix_after_a_space();
    press_tab_in_field(&mut engine, "the deli ");

    let reaction = engine.on_key(
        Key::Char('s'),
        Press::First,
        &FakeDesktop::with_field_text("the deli "),
    );

    assert_eq!(reaction, word_checking_request_for("the deli s"));
}

#[test]
fn tab_on_a_fix_without_a_kept_delimiter_does_not_read_the_field() {
    let mut engine = engine_showing_a_fix();
    let desktop = FakeDesktop::with_field_text("the deli");

    engine.on_key(Key::Tab, Press::First, &desktop);

    assert_eq!(desktop.surroundings_reads.get(), 0);
}

#[test]
fn tab_on_a_fix_after_the_app_changed_the_typo_keeps_one_word_in_the_session() {
    let mut engine = engine_with(&Settings::default());
    engine.prepare(&FakeDesktop::with_field_text("the dle"));
    engine.on_completion(completion(""));
    engine.on_key(
        Key::Char('i'),
        Press::First,
        &FakeDesktop::with_field_text("the dle"),
    );
    engine.on_completion(correction(" dlei", " deli", "very soon"));
    engine.on_key(
        Key::Char(' '),
        Press::First,
        &FakeDesktop::with_field_text("the dlei"),
    );
    engine.follow_field(&FakeDesktop::with_field_text("the deli "));

    engine.on_key(Key::Tab, Press::First, &FakeDesktop::default());

    assert_eq!(engine.text_before_caret(), "the delivery ");
}

#[test]
fn request_after_a_space_or_the_start_of_the_next_word_checks_the_finished_word_before_it() {
    let texts = ["I will chekc ", "I will chekc th", "I will chekc, th"];

    let reactions = texts.map(|text| type_text(&mut engine_with(&Settings::default()), text));

    assert_eq!(reactions, texts.map(word_checking_request_for));
}

#[test]
fn request_after_a_short_word_two_spaces_or_two_signs_checks_no_finished_word() {
    let texts = ["I am th", "I will chekc  th", "I will chekc,, th"];

    let reactions = texts.map(|text| type_text(&mut engine_with(&Settings::default()), text));

    assert_eq!(reactions, texts.map(request));
}

#[test]
fn request_does_not_check_a_finished_word_that_a_completed_request_checked() {
    let mut engine = engine_waiting_for("I will chekc ");
    engine.on_completion(completion("the numbers"));

    let reaction = type_text(&mut engine, "x");

    assert_eq!(reaction, request("I will chekc x"));
}

#[test]
fn request_checks_a_finished_word_again_after_its_fix_showed() {
    let mut engine = engine_waiting_for("I will chekc ");
    engine.on_completion(correction(" chekc ", " check ", "the numbers"));

    let reaction = press(&mut engine, Key::Char('x'));

    assert_eq!(reaction, word_checking_request_for("I will chekc x"));
}

#[test]
fn request_checks_a_finished_word_after_a_completion_that_prepared_the_prompt() {
    let mut engine = engine_with(&Settings::default());
    let desktop = FakeDesktop::with_field_text("I will chekc ");
    engine.prepare(&desktop);
    engine.on_completion(completion(""));

    let reaction = engine.on_key(Key::Char('t'), Press::First, &desktop);

    assert_eq!(reaction, word_checking_request_for("I will chekc t"));
}

#[test]
fn request_with_typo_fixes_off_checks_no_finished_word() {
    let settings = Settings {
        typo_fix: TypoFix::Off,
        ..Settings::default()
    };

    let reaction = type_text(&mut engine_with(&settings), "I will chekc th");

    let expected = ExpectedRequest {
        typo_check: settings.typo_check(),
        ..ExpectedRequest::framed(&[], "I will chekc th")
    };
    assert_eq!(reaction, Reaction::from(expected));
}

#[test]
fn fix_of_a_word_before_the_typed_start_of_the_next_word_keeps_the_typed_letters() {
    let cases = [
        (
            " chekc th",
            " check th",
            word_fix("chekc th", "check th", "e numbers"),
        ),
        (
            " chekc, th",
            " check, th",
            word_fix("chekc, th", "check, th", "e numbers"),
        ),
    ];

    let reactions = cases.each_ref().map(|(typed, fixed, _)| {
        let mut engine = engine_waiting_for(&format!("I will{typed}"));
        engine.on_completion(correction(typed, fixed, "e numbers"))
    });

    assert_eq!(reactions, cases.map(|(_, _, fix)| Reaction::ShowFix(fix)));
}

/// Returns an engine that shows the fix of "chekc" in "I will chekc th".
fn engine_showing_a_fix_before_the_next_word() -> Engine {
    let mut engine = engine_waiting_for("I will chekc th");
    engine.on_completion(correction(" chekc th", " check th", "e numbers"));
    engine
}

#[test]
fn tab_on_a_fix_before_the_next_word_replaces_the_typo_and_the_typed_letters() {
    let reads = ["I will chekc th", "I will chekc t", "I will chekc"];

    let reactions =
        reads.map(|read| press_tab_in_field(&mut engine_showing_a_fix_before_the_next_word(), read));

    let replace = Reaction::Replace {
        deleted: 8,
        text: "check th".to_owned(),
        then: AfterAccept::Rest("e numbers".to_owned()),
    };
    assert_eq!(reactions, [replace.clone(), replace.clone(), replace]);
}

#[test]
fn tab_on_a_fix_before_the_next_word_that_the_app_changed_swallows_the_tab() {
    let mut engine = engine_showing_a_fix_before_the_next_word();

    let reaction = press_tab_in_field(&mut engine, "I will check th");

    assert_eq!(reaction, Reaction::Swallow);
}

#[test]
fn space_after_the_next_letters_of_a_fix_asks_again() {
    let mut engine = engine_showing_a_fix_before_the_next_word();

    let reaction = press(&mut engine, Key::Char(' '));

    assert_eq!(reaction, request("I will chekc th "));
}
