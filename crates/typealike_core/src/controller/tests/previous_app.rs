//! Tests of the read of the window of the app that the user left, for a session in another app.

use super::harness::{Call, Harness};
use crate::controller::{AppWindowRead, Delivery, FocusChange, SCREEN_READ_DEADLINE, Timer};
use crate::desktop::{
    AppWindow, Confidence, Field, FieldText, OcrAvailability, OcrRead, OcrStart, ReadArea, ScreenLine,
    ScreenRead, ScreenReadId, ScreenRect, ScreenText, Timestamp,
};
use crate::inference::{Backend, InferenceRequest};
use crate::key::Key;
use crate::settings::{
    HistoryScope, PersonalizationSettings, PreviousAppText, PromptPreparation, RecentTerminalText,
    ScreenTextSettings, Settings, SuggestionApp, SuggestionPlaces, SuggestionSite,
};
use crate::test_support::{history_app, preparation_request, screen_text_app};

const SHEET_APP: &str = "com.apple.iWork.Numbers";
const DOCUMENT_APP: &str = "com.apple.iWork.Pages";
const MAIL_APP: &str = "com.apple.mail";
const PASSWORD_MANAGER: &str = "com.1password.1password";
const BROWSER: &str = "com.apple.Safari";
const BANK_SITE: &str = "bank.example";
const NEWS_SITE: &str = "news.example";
const START: Timestamp = Timestamp(1_793_890_800);
const MINUTE: u64 = 60;
const BLOCK: &str = "The screen of the app that I used just before: Numbers\n“Order 1042 total: 3,150.00\nOrder 1043 total: 980.00\n”";

fn harness(settings: Settings) -> Harness {
    let mut harness = Harness::new(settings);
    harness.shell.now = Some(START);
    harness
}

fn sheet_screen() -> ScreenText {
    let line = |text: &str, top: i32| ScreenLine {
        text: text.to_owned(),
        confidence: Confidence::CERTAIN,
        frame: ScreenRect {
            left: 0,
            top,
            right: 500,
            bottom: top + 20,
        },
    };
    ScreenText {
        lines: vec![
            line("Order 1042 total: 3,150.00", 100),
            line("Order 1043 total: 980.00", 140),
        ],
        caret: None,
        field: ScreenRect {
            left: 0,
            top: 200,
            right: 500,
            bottom: 240,
        },
    }
}

fn answer_screen(harness: &mut Harness, read: ScreenReadId, text: ScreenText) {
    harness.controller.on_delivery(
        Delivery::Screen(ScreenRead {
            id: read,
            text: Some(text),
            cursor: None,
        }),
        &mut harness.shell,
    );
}

/// Moves the focus to the text field of an app, as a click or a move to another app does.
fn move_focus_to(harness: &mut Harness, app_id: &str, app_name: &str) {
    harness.focus_text_field_of(app_id, app_name);
    harness.shell.focus_change = FocusChange::Changed;
}

/// Settles the input in the text field of the spreadsheet app, where suggestions are off.
fn settle_in_sheet(harness: &mut Harness) {
    move_focus_to(harness, SHEET_APP, "Numbers");
    harness.settle_input();
    harness.take_calls();
}

/// Settles the input on a page of a website in the browser, without a text field.
fn settle_on_a_page(harness: &mut Harness, domain: &str) {
    move_focus_to(harness, BROWSER, "Safari");
    harness.shell.surroundings.domain = Some(domain.to_owned());
    harness.shell.surroundings.field_text = None;
    harness.shell.field = Field::Excluded;
    harness.settle_input();
    harness.shell.field = Field::Open;
}

/// Puts the focus in Mail, settles the input there, and answers the read of its screen.
fn settle_in_mail(harness: &mut Harness) {
    move_focus_to(harness, MAIL_APP, "Mail");
    let read = harness.settle_input_to_read_screen();
    answer_screen(harness, read, ScreenText::default());
}

/// Does the same as [`settle_in_mail`] in a field where the user already wrote about an order of
/// [`sheet_screen`].
fn settle_in_mail_about_an_order(harness: &mut Harness) {
    move_focus_to(harness, MAIL_APP, "Mail");
    harness.shell.surroundings.field_text = Some(FieldText {
        before_caret: "The order ".to_owned(),
        ..FieldText::default()
    });
    let read = harness.settle_input_to_read_screen();
    answer_screen(harness, read, ScreenText::default());
}

fn windows_read(harness: &mut Harness) -> Vec<AppWindow> {
    harness
        .take_calls()
        .into_iter()
        .filter_map(|call| match call {
            Call::ReadAppWindow(_, window) => Some(window),
            _ => None,
        })
        .collect()
}

/// The id of the read of a window that the controller started.
fn app_window_read(harness: &mut Harness) -> ScreenReadId {
    harness
        .take_calls()
        .into_iter()
        .find_map(|call| match call {
            Call::ReadAppWindow(read, _) => Some(read),
            _ => None,
        })
        .expect("the controller read a window")
}

fn window_of(app_id: &str) -> AppWindow {
    AppWindow {
        app_id: app_id.to_owned(),
        ocr: None,
    }
}

fn sheet_window() -> AppWindow {
    window_of(SHEET_APP)
}

/// The windows that a session in Mail reads after the input settled in the spreadsheet app.
fn windows_read_after_the_sheet(settings: Settings) -> Vec<AppWindow> {
    let mut harness = harness(settings);
    settle_in_sheet(&mut harness);
    settle_in_mail(&mut harness);
    windows_read(&mut harness)
}

fn last_prompt(harness: &Harness) -> String {
    match harness.last_request() {
        Some(InferenceRequest::Complete { prompt, .. }) => prompt.0,
        other => panic!("the controller prepared no prompt: {other:?}"),
    }
}

#[test]
fn session_in_another_app_reads_the_window_of_the_app_before() {
    let windows = windows_read_after_the_sheet(Settings::default());

    assert_eq!(windows, [sheet_window()]);
}

#[test]
fn window_text_shows_in_the_prompt_of_the_session() {
    let mut harness = harness(Settings::default());
    harness.shell.app_window_read = AppWindowRead::Now(Some(sheet_screen()));
    settle_in_sheet(&mut harness);

    settle_in_mail_about_an_order(&mut harness);

    let prompt = last_prompt(&harness);
    assert!(prompt.contains(BLOCK), "{prompt}");
}

#[test]
fn window_read_without_text_prepares_the_prompt_without_a_previous_screen() {
    let mut harness = harness(Settings::default());
    settle_in_sheet(&mut harness);

    settle_in_mail(&mut harness);

    assert_eq!(
        harness.last_request(),
        Some(preparation_request(
            &["Where I am typing: Format: email; App: Mail"],
            ""
        ))
    );
}

#[test]
fn window_read_that_answers_later_waits_with_the_prompt_preparation() {
    let mut harness = harness(Settings::default());
    harness.shell.app_window_read = AppWindowRead::Later;
    settle_in_sheet(&mut harness);

    settle_in_mail(&mut harness);

    assert_eq!(harness.last_request(), None);
}

#[test]
fn window_read_that_answers_later_prepares_the_prompt_with_its_text() {
    let mut harness = harness(Settings::default());
    harness.shell.app_window_read = AppWindowRead::Later;
    settle_in_sheet(&mut harness);
    settle_in_mail_about_an_order(&mut harness);
    let read = app_window_read(&mut harness);

    answer_screen(&mut harness, read, sheet_screen());

    let prompt = last_prompt(&harness);
    assert!(prompt.contains(BLOCK), "{prompt}");
}

/// A harness in Mail after the input settled in the spreadsheet app, where the read of the window
/// of the spreadsheet app answers later. Returns the id of that read.
fn harness_with_a_window_read_that_answers_later() -> (Harness, ScreenReadId) {
    let mut harness = harness(Settings::default());
    harness.shell.app_window_read = AppWindowRead::Later;
    settle_in_sheet(&mut harness);
    settle_in_mail(&mut harness);
    let read = app_window_read(&mut harness);
    (harness, read)
}

#[test]
fn window_read_that_answers_later_starts_the_deadline() {
    let mut harness = harness(Settings::default());
    harness.shell.app_window_read = AppWindowRead::Later;
    settle_in_sheet(&mut harness);
    settle_in_mail(&mut harness);

    let calls = harness.take_calls();

    assert_eq!(
        calls.last(),
        Some(&Call::StartTimer(Timer::ScreenReadDeadline, SCREEN_READ_DEADLINE)),
        "{calls:?}"
    );
}

#[test]
fn deadline_of_an_unanswered_window_read_prepares_the_prompt_without_a_previous_screen() {
    let (mut harness, _) = harness_with_a_window_read_that_answers_later();

    harness.run_out_screen_read_deadline();

    assert_eq!(
        harness.last_request(),
        Some(preparation_request(
            &["Where I am typing: Format: email; App: Mail"],
            ""
        ))
    );
}

#[test]
fn window_read_answer_after_its_deadline_drops() {
    let (mut harness, read) = harness_with_a_window_read_that_answers_later();
    harness.run_out_screen_read_deadline();
    harness.take_calls();

    answer_screen(&mut harness, read, sheet_screen());

    assert_eq!(harness.take_calls(), []);
}

#[test]
fn move_to_another_app_after_an_unanswered_window_read_reads_the_window_again() {
    let (mut harness, _) = harness_with_a_window_read_that_answers_later();
    harness.run_out_screen_read_deadline();
    settle_in_sheet(&mut harness);

    settle_in_mail(&mut harness);

    assert_eq!(windows_read(&mut harness), [sheet_window()]);
}

/// A screen of Mail whose lines hold enough words that its read needs no OCR.
fn wordy_mail_screen() -> ScreenText {
    let message = "Hi Owen, the spring meetup moved to Harbor Hall at Pier 7 on Friday at six. \
        Please bring the printed badges, the guest list, the two banners and the extra chairs \
        from the storage room, and tell Sara Novak when the van leaves the office.";
    ScreenText {
        lines: vec![ScreenLine {
            text: message.to_owned(),
            ..sheet_screen().lines[0].clone()
        }],
        ..sheet_screen()
    }
}

#[test]
fn window_read_runs_an_ocr_only_when_the_ocr_reads_at_once() {
    let window_ocr = Some(OcrRead {
        area: ReadArea::Window,
    });
    let cases = [
        (OcrAvailability::Ready, OcrStart::Immediate, window_ocr),
        (OcrAvailability::NotPermitted, OcrStart::Immediate, None),
        (OcrAvailability::Ready, OcrStart::AfterWarmUp, None),
    ];

    let windows = cases.map(|(availability, start, _)| {
        let mut harness = harness(Settings::default());
        harness.shell.ocr = availability;
        harness.shell.ocr_start = start;
        settle_in_sheet(&mut harness);
        move_focus_to(&mut harness, MAIL_APP, "Mail");
        let read = harness.settle_input_to_read_screen();
        answer_screen(&mut harness, read, wordy_mail_screen());
        windows_read(&mut harness)
    });

    assert_eq!(
        windows,
        cases.map(|(.., ocr)| vec![AppWindow {
            ocr,
            ..sheet_window()
        }])
    );
}

#[test]
fn session_in_the_first_app_reads_no_window() {
    let mut harness = harness(Settings::default());

    settle_in_mail(&mut harness);

    assert_eq!(windows_read(&mut harness), []);
}

#[test]
fn focus_change_in_the_same_app_reads_no_window_again() {
    let mut harness = harness(Settings::default());
    settle_in_sheet(&mut harness);
    settle_in_mail(&mut harness);
    harness.take_calls();

    settle_in_mail(&mut harness);

    assert_eq!(windows_read(&mut harness), []);
}

#[test]
fn each_move_to_another_app_reads_the_window_again() {
    let mut harness = harness(Settings::default());
    settle_in_sheet(&mut harness);
    settle_in_mail(&mut harness);
    settle_in_sheet(&mut harness);

    settle_in_mail(&mut harness);

    assert_eq!(windows_read(&mut harness), [sheet_window()]);
}

#[test]
fn preparation_at_the_first_key_reads_no_window() {
    let mut harness = harness(Settings {
        prompt_preparation: PromptPreparation::OnFirstKey,
        ..Settings::default()
    });
    settle_in_sheet(&mut harness);
    settle_in_mail(&mut harness);

    harness.press(Key::Char('H'));

    assert_eq!(windows_read(&mut harness), []);
}

#[test]
fn window_of_the_app_before_stays_unread_while_its_switch_is_off() {
    let windows = windows_read_after_the_sheet(Settings {
        screen_text: ScreenTextSettings {
            previous_app: PreviousAppText::Off,
            ..ScreenTextSettings::default()
        },
        ..Settings::default()
    });

    assert_eq!(windows, []);
}

#[test]
fn window_of_an_app_off_for_the_screen_text_stays_unread() {
    let windows = windows_read_after_the_sheet(Settings {
        screen_text: ScreenTextSettings {
            apps: vec![screen_text_app(SHEET_APP, "Numbers", false)],
            ..ScreenTextSettings::default()
        },
        ..Settings::default()
    });

    assert_eq!(windows, []);
}

#[test]
fn window_of_a_password_manager_stays_unread() {
    let mut harness = harness(Settings::default());
    harness.focus_text_field_of(PASSWORD_MANAGER, "1Password");
    harness.settle_input();

    settle_in_mail(&mut harness);

    assert_eq!(windows_read(&mut harness), []);
}

#[test]
fn private_window_stays_unread() {
    let mut harness = harness(Settings::default());
    harness.focus_text_field_of(BROWSER, "Safari");
    harness.shell.surroundings.window_title = Some("Trip notes, Private Browsing".to_owned());
    harness.settle_input();

    settle_in_mail(&mut harness);

    assert_eq!(windows_read(&mut harness), []);
}

/// A harness where `places` sets where suggestions show, after the input settled on a website in
/// the browser.
fn harness_after_a_website(places: SuggestionPlaces) -> Harness {
    let mut harness = harness(Settings {
        suggestion_places: places,
        ..Settings::default()
    });
    harness.focus_text_field_of(BROWSER, "Safari");
    harness.shell.surroundings.domain = Some(BANK_SITE.to_owned());
    harness.settle_input();
    harness
}

/// The places where suggestions show, with the bank website off.
fn bank_site_off() -> SuggestionPlaces {
    SuggestionPlaces {
        sites: vec![SuggestionSite {
            host: BANK_SITE.to_owned(),
            is_on: false,
        }],
        ..SuggestionPlaces::default()
    }
}

#[test]
fn window_of_a_website_where_suggestions_are_off_stays_unread() {
    let mut harness = harness_after_a_website(bank_site_off());

    settle_in_mail(&mut harness);

    assert_eq!(windows_read(&mut harness), []);
}

#[test]
fn window_of_a_website_where_suggestions_are_off_stays_unread_after_a_settle_in_the_address_bar() {
    let mut harness = harness_after_a_website(bank_site_off());
    harness.shell.surroundings.domain = None;
    harness.shell.surroundings.is_outside_web_pages = true;
    harness.settle_input();

    settle_in_mail(&mut harness);

    assert_eq!(windows_read(&mut harness), []);
}

#[test]
fn window_of_a_browser_where_suggestions_are_off_stays_readable() {
    let places = SuggestionPlaces {
        apps: vec![SuggestionApp {
            app_id: BROWSER.to_owned(),
            app_name: "Safari".to_owned(),
            app_path: None,
            is_on: false,
        }],
        ..SuggestionPlaces::default()
    };

    let mut harness = harness_after_a_website(places);

    settle_in_mail(&mut harness);

    assert_eq!(
        windows_read(&mut harness),
        [AppWindow {
            app_id: BROWSER.to_owned(),
            ocr: None,
        }]
    );
}

#[test]
fn window_stays_unread_after_a_secret_typed_there() {
    let mut harness = harness(Settings::default());
    settle_in_sheet(&mut harness);
    harness.shell.field = Field::Excluded;
    harness.press(Key::Char('k'));
    harness.shell.field = Field::Open;

    settle_in_mail(&mut harness);

    assert_eq!(windows_read(&mut harness), []);
}

#[test]
fn window_stays_unread_when_the_user_left_it_more_than_the_max_age_before() {
    let mut harness = harness(Settings::default());
    settle_in_sheet(&mut harness);
    move_focus_to(&mut harness, MAIL_APP, "Mail");
    let read = harness.settle_input_to_read_screen();
    harness.shell.now = Some(Timestamp(START.0 + 10 * MINUTE + 1));

    answer_screen(&mut harness, read, ScreenText::default());

    assert_eq!(windows_read(&mut harness), []);
}

#[test]
fn app_with_a_screen_read_since_its_focus_gets_no_window_read() {
    let mut harness = harness(Settings::default());
    harness.focus_text_field_of(DOCUMENT_APP, "Pages");
    let read = harness.settle_input_to_read_screen();
    answer_screen(&mut harness, read, sheet_screen());
    harness.take_calls();

    settle_in_mail(&mut harness);

    assert_eq!(windows_read(&mut harness), []);
}

/// Settings where the earlier writing of the app with `app_id` has `scope`.
fn settings_with_scope(app_id: &str, app_name: &str, scope: HistoryScope) -> Settings {
    Settings {
        personalization: PersonalizationSettings {
            apps: vec![history_app(app_id, app_name, scope)],
            ..PersonalizationSettings::default()
        },
        ..Settings::default()
    }
}

#[test]
fn window_of_an_app_that_shares_no_earlier_writing_with_all_apps_stays_unread() {
    let scopes = [HistoryScope::Off, HistoryScope::ThisApp];

    let windows =
        scopes.map(|scope| windows_read_after_the_sheet(settings_with_scope(SHEET_APP, "Numbers", scope)));

    assert_eq!(windows, [vec![], vec![]]);
}

#[test]
fn app_that_shares_no_earlier_writing_with_all_apps_reads_no_window_of_the_app_before() {
    let scopes = [HistoryScope::Off, HistoryScope::ThisApp];

    let windows =
        scopes.map(|scope| windows_read_after_the_sheet(settings_with_scope(MAIL_APP, "Mail", scope)));

    assert_eq!(windows, [vec![], vec![]]);
}

#[test]
fn move_to_a_page_without_a_text_field_reads_the_window_of_the_app_before() {
    let mut harness = harness(Settings::default());
    settle_in_sheet(&mut harness);

    settle_on_a_page(&mut harness, NEWS_SITE);

    assert_eq!(windows_read(&mut harness), [sheet_window()]);
}

#[test]
fn move_to_an_app_without_suggestions_reads_the_window_of_the_app_before() {
    let mut harness = harness(Settings::default());
    settle_on_a_page(&mut harness, NEWS_SITE);
    move_focus_to(&mut harness, SHEET_APP, "Numbers");

    harness.settle_input();

    assert_eq!(windows_read(&mut harness), [window_of(BROWSER)]);
}

#[test]
fn click_in_an_app_without_suggestions_reads_no_window_again() {
    let mut harness = harness(Settings::default());
    settle_on_a_page(&mut harness, NEWS_SITE);
    settle_in_sheet(&mut harness);

    settle_in_sheet(&mut harness);

    assert_eq!(windows_read(&mut harness), []);
}

#[test]
fn app_with_a_session_from_a_key_reads_the_window_of_the_app_before_at_its_settle() {
    let mut harness = harness(Settings::default());
    settle_in_sheet(&mut harness);
    move_focus_to(&mut harness, MAIL_APP, "Mail");
    harness.press(Key::Char('H'));
    harness.shell.focus_change = FocusChange::Unchanged;
    harness.take_calls();

    harness.settle_input();

    assert_eq!(windows_read(&mut harness), [sheet_window()]);
}

#[test]
fn window_with_the_focus_in_a_terminal_panel_is_read_only_while_the_switch_of_the_terminals_is_on() {
    let window_counts = [RecentTerminalText::Off, RecentTerminalText::On].map(|recent_terminals| {
        let mut harness = harness(Settings {
            screen_text: ScreenTextSettings {
                recent_terminals,
                ..ScreenTextSettings::default()
            },
            ..Settings::default()
        });
        move_focus_to(&mut harness, SHEET_APP, "Numbers");
        harness.shell.surroundings.is_caret_line_hidden = true;
        harness.settle_input();
        harness.take_calls();
        settle_in_mail(&mut harness);
        windows_read(&mut harness).len()
    });

    assert_eq!(window_counts, [0, 1]);
}

#[test]
fn window_answer_in_a_running_session_prepares_no_prompt() {
    let mut harness = harness(Settings::default());
    harness.shell.app_window_read = AppWindowRead::Later;
    settle_in_sheet(&mut harness);
    move_focus_to(&mut harness, MAIL_APP, "Mail");
    harness.press(Key::Char('H'));
    harness.shell.focus_change = FocusChange::Unchanged;
    harness.settle_input();
    let read = app_window_read(&mut harness);
    let requests = harness.requests().len();

    answer_screen(&mut harness, read, sheet_screen());

    assert_eq!(harness.requests().len(), requests);
}

#[test]
fn window_that_no_app_read_after_the_user_left_it_is_read_in_the_next_app() {
    let mut harness = harness(Settings {
        backend: Backend::Metal,
        ..settings_with_scope(DOCUMENT_APP, "Pages", HistoryScope::ThisApp)
    });
    settle_in_sheet(&mut harness);
    move_focus_to(&mut harness, DOCUMENT_APP, "Pages");
    let read = harness.settle_input_to_read_screen();
    answer_screen(&mut harness, read, ScreenText::default());
    harness.take_calls();

    settle_in_mail(&mut harness);

    assert_eq!(windows_read(&mut harness), [sheet_window()]);
}

#[test]
fn app_waits_for_the_window_read_of_the_app_before_the_last_one() {
    let mut harness = harness(Settings::default());
    harness.shell.app_window_read = AppWindowRead::Later;
    settle_in_sheet(&mut harness);
    settle_on_a_page(&mut harness, NEWS_SITE);
    let sheet_read = app_window_read(&mut harness);
    settle_in_mail(&mut harness);
    harness.take_calls();

    answer_screen(&mut harness, sheet_read, sheet_screen());

    assert_eq!(
        (windows_read(&mut harness), harness.last_request()),
        (vec![window_of(BROWSER)], None)
    );
}

#[test]
fn window_answer_before_the_screen_read_of_the_field_prepares_no_prompt() {
    let mut harness = harness(Settings::default());
    harness.shell.app_window_read = AppWindowRead::Later;
    settle_in_sheet(&mut harness);
    settle_on_a_page(&mut harness, NEWS_SITE);
    let sheet_read = app_window_read(&mut harness);
    move_focus_to(&mut harness, MAIL_APP, "Mail");
    harness.settle_input_to_read_screen();

    answer_screen(&mut harness, sheet_read, sheet_screen());

    assert_eq!(
        (windows_read(&mut harness), harness.last_request()),
        (vec![], None)
    );
}

#[test]
fn window_on_another_website_than_the_last_read_of_the_browser_is_read() {
    let mut harness = harness(Settings::default());
    move_focus_to(&mut harness, BROWSER, "Safari");
    harness.shell.surroundings.domain = Some(BANK_SITE.to_owned());
    let read = harness.settle_input_to_read_screen();
    answer_screen(&mut harness, read, sheet_screen());
    settle_on_a_page(&mut harness, NEWS_SITE);
    harness.take_calls();

    settle_in_mail(&mut harness);

    assert_eq!(windows_read(&mut harness), [window_of(BROWSER)]);
}

#[test]
fn window_text_that_answers_after_a_secret_typed_there_stays_out() {
    let mut harness = harness(Settings::default());
    harness.shell.app_window_read = AppWindowRead::Later;
    settle_in_sheet(&mut harness);
    settle_on_a_page(&mut harness, NEWS_SITE);
    let sheet_read = app_window_read(&mut harness);
    move_focus_to(&mut harness, SHEET_APP, "Numbers");
    harness.shell.field = Field::Excluded;
    harness.press(Key::Char('k'));
    harness.shell.field = Field::Open;
    answer_screen(&mut harness, sheet_read, sheet_screen());
    harness.shell.app_window_read = AppWindowRead::Now(None);

    settle_in_mail(&mut harness);

    let prompt = last_prompt(&harness);
    assert!(!prompt.contains("Order 1042"), "{prompt}");
}

#[test]
fn app_that_shares_no_earlier_writing_with_all_apps_waits_for_no_window_read() {
    let mut harness = harness(settings_with_scope(MAIL_APP, "Mail", HistoryScope::ThisApp));
    harness.shell.app_window_read = AppWindowRead::Later;
    settle_in_sheet(&mut harness);

    settle_in_mail(&mut harness);

    assert!(harness.last_request().is_some());
}

#[test]
fn paused_suggestions_read_no_window() {
    let mut harness = harness(Settings::default());
    settle_in_sheet(&mut harness);
    harness.toggle_pause();

    settle_on_a_page(&mut harness, NEWS_SITE);

    assert_eq!(windows_read(&mut harness), []);
}
