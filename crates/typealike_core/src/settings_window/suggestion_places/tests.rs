//! The tests of the Apps and websites pane and of the page of an app.

use super::*;
use crate::settings::{ScreenTextApp, SuggestionSite};
use crate::test_support::{
    english, history_app, screen_text_app, suggestion_app, suggestion_site, toggled, writing_rule_breaks,
};

const MAIL: &str = "com.apple.mail";
/// The app of the tests of the writing rules, whose name the rules know as a proper name.
const SAFARI: &str = "com.apple.Safari";

fn pane_with(apps: Vec<SuggestionApp>, sites: Vec<SuggestionSite>) -> SuggestionPlacesPane {
    SuggestionPlacesPane::new(SuggestionPlaces {
        apps,
        sites,
        ..SuggestionPlaces::default()
    })
}

fn screen_text(access: ScreenTextAccess, apps: Vec<ScreenTextApp>) -> ScreenTextSettings {
    ScreenTextSettings {
        access,
        apps,
        ..ScreenTextSettings::default()
    }
}

fn list_page(pane: &SuggestionPlacesPane) -> Page {
    pane.page(
        &ScreenTextSettings::default(),
        &PersonalizationSettings::default(),
        &english(),
    )
}

/// The page of the app with `app_id` and `name`, with the app in each list, and each main switch
/// as `screen_access` and `history` give it.
fn app_page_of(
    (app_id, name): (&str, &str),
    is_on: bool,
    screen_access: ScreenTextAccess,
    history: HistoryAccess,
) -> Page {
    let mut pane = pane_with(vec![suggestion_app(app_id, name, is_on)], Vec::new());
    pane.on_action(SuggestionPlacesAction::OpenApp(app_id.to_owned()));
    pane.page(
        &screen_text(screen_access, vec![screen_text_app(app_id, name, true)]),
        &PersonalizationSettings {
            history,
            apps: vec![history_app(app_id, name, HistoryScope::ThisApp)],
            ..PersonalizationSettings::default()
        },
        &english(),
    )
}

fn mail_page(is_on: bool, screen_access: ScreenTextAccess, history: HistoryAccess) -> Page {
    app_page_of((MAIL, "Mail"), is_on, screen_access, history)
}

fn mail_switch(id: &str, label: &str, is_on: bool, is_enabled: bool) -> Row {
    Row::AppSwitch(AppSwitch {
        id: ControlId::from(id.to_owned()),
        app_id: MAIL.to_owned(),
        app_path: None,
        label: label.to_owned(),
        switch_name: label.to_owned(),
        is_on,
        is_enabled,
        open: None,
    })
}

fn mail_scope_menu(is_enabled: bool) -> Row {
    Row::AppPicker(AppPicker {
        id: ControlId::new("personalization-app:com.apple.mail"),
        app_id: MAIL.to_owned(),
        app_path: None,
        label: "Earlier writing in Mail".to_owned(),
        choices: ["Off", "Only this app", "All apps"].map(str::to_owned).to_vec(),
        selected: 1,
        is_enabled,
    })
}

fn rows_of(page: &Page) -> Vec<Row> {
    page.sections
        .iter()
        .flat_map(|section| section.rows.clone())
        .collect()
}

#[test]
fn list_shows_a_switch_and_an_open_button_for_each_app_and_a_switch_for_each_website() {
    let pane = pane_with(
        vec![suggestion_app(MAIL, "Mail", false)],
        vec![suggestion_site("bank.example", false)],
    );

    let shown = list_page(&pane);

    assert_eq!(
        shown
            .sections
            .iter()
            .skip(1)
            .map(|section| (section.heading.as_deref(), section.rows.clone()))
            .collect::<Vec<_>>(),
        [
            (
                Some("Apps"),
                vec![Row::AppSwitch(AppSwitch {
                    id: ControlId::from("suggestions-app:com.apple.mail".to_owned()),
                    app_id: MAIL.to_owned(),
                    app_path: None,
                    label: "Mail".to_owned(),
                    switch_name: "Show suggestions in Mail".to_owned(),
                    is_on: false,
                    is_enabled: true,
                    open: Some(Button {
                        id: ControlId::from("suggestions-app-open:com.apple.mail".to_owned()),
                        label: "Change settings for Mail".to_owned(),
                        is_enabled: true,
                    }),
                })]
            ),
            (
                Some("Websites"),
                vec![Row::SiteSwitch(SiteSwitch {
                    id: ControlId::from("suggestions-site:bank.example".to_owned()),
                    host: "bank.example".to_owned(),
                    switch_name: "Show suggestions on bank.example".to_owned(),
                    is_on: false,
                })]
            ),
        ]
    );
}

#[test]
fn empty_lists_say_that_they_have_no_apps_and_no_websites() {
    let pane = pane_with(Vec::new(), Vec::new());

    let shown = list_page(&pane);

    assert_eq!(
        shown
            .sections
            .iter()
            .skip(1)
            .map(|section| section.rows.clone())
            .collect::<Vec<_>>(),
        [
            vec![Row::Message(Message {
                text: "No suggestion showed in an app yet.".to_owned(),
                button: None,
            })],
            vec![Row::Message(Message {
                text: "No suggestion showed on a website yet.".to_owned(),
                button: None,
            })],
        ]
    );
}

#[test]
fn page_starts_with_the_switch_of_private_windows() {
    let pane = pane_with(Vec::new(), Vec::new());

    let shown = list_page(&pane);

    assert_eq!(
        shown.sections.first().map(|section| section.rows.clone()),
        Some(vec![Row::Switch(Switch {
            id: ControlId::new(PRIVATE_WINDOWS),
            icon: RowIcon::Lock,
            label: "Stop in private windows".to_owned(),
            description:
                "In a private or incognito window of a web browser, TypeAlike shows no suggestions, \
                          reads no screen text and saves nothing that you type."
                    .to_owned(),
            is_on: true,
            note: None,
        })])
    );
}

#[test]
fn list_follows_the_writing_rules() {
    let pane = pane_with(
        vec![suggestion_app(SAFARI, "Safari", true)],
        vec![suggestion_site("bank.example", true)],
    );

    let texts = list_page(&pane).texts();

    assert_eq!(writing_rule_breaks(&texts), Vec::<String>::new());
}

#[test]
fn open_button_shows_the_page_of_the_app_with_the_texts_of_the_badge_menu() {
    let shown = mail_page(true, ScreenTextAccess::Allowed, HistoryAccess::On);

    assert_eq!(
        shown.sections,
        [Section {
            heading: Some("Mail".to_owned()),
            back: Some(Button {
                id: ControlId::new(BACK_TO_APPS),
                label: "Back to apps".to_owned(),
                is_enabled: true,
            }),
            rows: vec![
                mail_switch(
                    "suggestions-app:com.apple.mail",
                    "Show suggestions in Mail",
                    true,
                    true
                ),
                mail_switch(
                    "screen-text-app:com.apple.mail",
                    "Use screen text in Mail",
                    true,
                    true
                ),
                mail_scope_menu(true),
            ],
            footer: Some(
                "TypeAlike keeps the earlier writing encrypted on this computer. With “Only this app”, the earlier writing of this app helps only in this app. The apps with “All apps” share their earlier writing. When you select “Off”, TypeAlike deletes the earlier writing of this app."
                    .to_owned()
            ),
        }]
    );
}

#[test]
fn page_of_an_app_with_suggestions_off_dims_its_other_rows() {
    let shown = mail_page(false, ScreenTextAccess::Allowed, HistoryAccess::On);

    assert_eq!(
        rows_of(&shown)[1..],
        [
            mail_switch(
                "screen-text-app:com.apple.mail",
                "Use screen text in Mail",
                true,
                false
            ),
            mail_scope_menu(false),
        ]
    );
}

#[test]
fn page_of_an_app_tells_that_screen_text_is_off_and_offers_to_turn_it_on() {
    let shown = mail_page(true, ScreenTextAccess::Denied, HistoryAccess::On);

    assert_eq!(
        rows_of(&shown)[1..3],
        [
            mail_switch(
                "screen-text-app:com.apple.mail",
                "Use screen text in Mail",
                true,
                false
            ),
            Row::Message(Message {
                text: "Screen text is off in all apps.".to_owned(),
                button: Some(Button {
                    id: ControlId::new(TURN_ON_SCREEN_TEXT),
                    label: "Turn on screen text".to_owned(),
                    is_enabled: true,
                }),
            }),
        ]
    );
}

#[test]
fn page_of_an_app_tells_that_earlier_writing_is_off_and_offers_to_turn_it_on() {
    let shown = mail_page(true, ScreenTextAccess::Allowed, HistoryAccess::Off);

    assert_eq!(
        rows_of(&shown)[2..],
        [
            mail_scope_menu(false),
            Row::Message(Message {
                text: "Earlier writing is off in all apps.".to_owned(),
                button: Some(Button {
                    id: ControlId::new(TURN_ON_HISTORY),
                    label: "Turn on earlier writing".to_owned(),
                    is_enabled: true,
                }),
            }),
        ]
    );
}

#[test]
fn page_of_an_app_follows_the_writing_rules_in_each_state() {
    let pages = [
        app_page_of(
            (SAFARI, "Safari"),
            true,
            ScreenTextAccess::Allowed,
            HistoryAccess::On,
        ),
        app_page_of(
            (SAFARI, "Safari"),
            false,
            ScreenTextAccess::Denied,
            HistoryAccess::Off,
        ),
    ];

    let texts: Vec<_> = pages.iter().flat_map(Page::texts).collect();

    assert_eq!(writing_rule_breaks(&texts), Vec::<String>::new());
}

#[test]
fn page_of_an_app_only_in_the_suggestion_list_shows_only_its_suggestion_switch() {
    let mut pane = pane_with(vec![suggestion_app(MAIL, "Mail", false)], Vec::new());
    pane.on_action(SuggestionPlacesAction::OpenApp(MAIL.to_owned()));

    let shown = pane.page(
        &ScreenTextSettings::default(),
        &PersonalizationSettings::default(),
        &english(),
    );

    assert_eq!(
        rows_of(&shown),
        [mail_switch(
            "suggestions-app:com.apple.mail",
            "Show suggestions in Mail",
            false,
            true
        )]
    );
}

#[test]
fn back_button_and_link_show_the_list_again() {
    let actions = [
        SuggestionPlacesAction::BackToApps,
        SuggestionPlacesAction::ShowAppList,
    ];

    let shown = actions.map(|action| {
        let mut pane = pane_with(vec![suggestion_app(MAIL, "Mail", true)], Vec::new());
        pane.on_action(SuggestionPlacesAction::OpenApp(MAIL.to_owned()));
        let is_changed = pane.on_action(action);
        (is_changed, list_page(&pane).sections.len())
    });

    assert_eq!(shown, [(false, 3); 2]);
}

#[test]
fn page_of_an_app_that_is_not_in_the_list_shows_the_list() {
    let mut pane = pane_with(Vec::new(), Vec::new());
    pane.on_action(SuggestionPlacesAction::OpenApp(MAIL.to_owned()));

    let shown = list_page(&pane);

    assert_eq!(shown.sections.len(), 3);
}

#[test]
fn link_shows_the_list_of_the_apps() {
    let translations = english();

    let shown = app_list_link(&translations);

    assert_eq!(
        shown.rows,
        [Row::Link(Button {
            id: ControlId::new(APP_LIST_LINK),
            label: "Change settings for each app".to_owned(),
            is_enabled: true,
        })]
    );
}

#[test]
fn private_windows_switch_changes_the_rule() {
    let mut pane = pane_with(Vec::new(), Vec::new());

    let is_changed = pane.on_action(SuggestionPlacesAction::SwitchPrivateWindows(
        PrivateWindowRule::KeepSuggestions,
    ));

    assert_eq!(
        (is_changed, pane.settings().private_windows),
        (true, PrivateWindowRule::KeepSuggestions)
    );
}

#[test]
fn controls_give_their_actions() {
    let pane = pane_with(Vec::new(), Vec::new());
    let inputs = [
        toggled("suggestions-app:com.apple.mail", false),
        toggled("suggestions-site:bank.example", true),
        toggled("screen-text-app:com.apple.mail", false),
        toggled("private-windows", false),
        toggled("private-windows", true),
        SettingsInput::Pressed(ControlId::new("suggestions-app-open:com.apple.mail")),
        SettingsInput::Pressed(ControlId::new(BACK_TO_APPS)),
        SettingsInput::Pressed(ControlId::new(APP_LIST_LINK)),
    ];

    let actions = inputs.map(|input| pane.action_for(&input));

    assert_eq!(
        actions,
        [
            Some(SuggestionPlacesAction::SwitchApp {
                app_id: MAIL.to_owned(),
                is_on: false,
            }),
            Some(SuggestionPlacesAction::SwitchSite {
                host: "bank.example".to_owned(),
                is_on: true,
            }),
            None,
            Some(SuggestionPlacesAction::SwitchPrivateWindows(
                PrivateWindowRule::KeepSuggestions
            )),
            Some(SuggestionPlacesAction::SwitchPrivateWindows(
                PrivateWindowRule::StopSuggestions
            )),
            Some(SuggestionPlacesAction::OpenApp(MAIL.to_owned())),
            Some(SuggestionPlacesAction::BackToApps),
            Some(SuggestionPlacesAction::ShowAppList),
        ]
    );
}

#[test]
fn app_switch_changes_its_app() {
    let mut pane = pane_with(
        vec![
            suggestion_app(MAIL, "Mail", true),
            suggestion_app("slack.exe", "Slack", true),
        ],
        Vec::new(),
    );

    let is_changed = pane.on_action(SuggestionPlacesAction::SwitchApp {
        app_id: "slack.exe".to_owned(),
        is_on: false,
    });

    assert_eq!(
        (is_changed, &pane.settings().apps),
        (
            true,
            &vec![
                suggestion_app(MAIL, "Mail", true),
                suggestion_app("slack.exe", "Slack", false)
            ]
        )
    );
}

#[test]
fn website_switch_changes_its_website() {
    let mut pane = pane_with(
        Vec::new(),
        vec![
            suggestion_site("bank.example", true),
            suggestion_site("mail.example", true),
        ],
    );

    let is_changed = pane.on_action(SuggestionPlacesAction::SwitchSite {
        host: "bank.example".to_owned(),
        is_on: false,
    });

    assert_eq!(
        (is_changed, &pane.settings().sites),
        (
            true,
            &vec![
                suggestion_site("bank.example", false),
                suggestion_site("mail.example", true)
            ]
        )
    );
}

#[test]
fn action_that_changes_nothing_reports_no_change() {
    let mut pane = pane_with(
        vec![suggestion_app(MAIL, "Mail", true)],
        vec![suggestion_site("bank.example", false)],
    );
    let actions = [
        SuggestionPlacesAction::SwitchApp {
            app_id: MAIL.to_owned(),
            is_on: true,
        },
        SuggestionPlacesAction::SwitchApp {
            app_id: "unknown.exe".to_owned(),
            is_on: false,
        },
        SuggestionPlacesAction::SwitchSite {
            host: "bank.example".to_owned(),
            is_on: false,
        },
        SuggestionPlacesAction::SwitchSite {
            host: "unknown.example".to_owned(),
            is_on: false,
        },
    ];

    let changes = actions.map(|action| pane.on_action(action));

    assert_eq!(changes, [false; 4]);
}

#[test]
fn typed_app_and_website_are_added_once() {
    let mut pane = pane_with(Vec::new(), Vec::new());

    let changes = [
        pane.add_app(&suggestion_app("slack.exe", "Slack", true)),
        pane.add_app(&suggestion_app("slack.exe", "Slack", true)),
        pane.add_site("mail.example"),
        pane.add_site("mail.example"),
    ];

    assert_eq!(changes, [true, false, true, false]);
}
