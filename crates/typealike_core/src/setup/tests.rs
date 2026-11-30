//! The tests of the setup.

use super::*;
use crate::hub::{ByteSize, HubError, HubEvent, SizedFile};
use crate::inference::{Backend, InferenceError};
use crate::settings::{Autostart, Settings, SpellingSettings, TypoFix, TypoRule};
use crate::settings_window::general::TYPO_FIX;
use crate::settings_window::languages::{LanguageChoice, OsLanguages};
use crate::settings_window::models::ModelsAction;
use crate::settings_window::view::{Accessory, Item, PermissionRow};
use crate::test_support::{english, model_file, toggled, writing_rule_breaks};

struct NoAutostart;

impl Autostart for NoAutostart {
    fn is_enabled(&self) -> bool {
        false
    }

    fn enable(&mut self) {}

    fn disable(&mut self) {}
}

/// The panes and the platform that the setup reads.
struct Fixture {
    general: GeneralPane,
    languages: LanguagesPane,
    models: ModelsPane,
    suggestion_model: SuggestionModelState,
    personalization: PersonalizationSettings,
    screen_text: ScreenTextSettings,
    permissions: Vec<(Permission, PermissionState)>,
    tray: TrayPlace,
    translations: Translations,
}

impl Fixture {
    /// Windows on the processor, in English, with no model.
    fn new() -> Self {
        Self::on(Backend::Cpu)
    }

    fn on(backend: Backend) -> Self {
        let settings = Settings {
            backend,
            ..Settings::default()
        };
        Self {
            general: GeneralPane::new(settings).with_autostart(Box::new(NoAutostart)),
            languages: LanguagesPane::new(
                SpellingSettings::default(),
                OsLanguages {
                    preferred: vec!["en-US".to_owned()],
                    available: vec!["en-US".to_owned()],
                },
                Vec::new(),
            ),
            models: ModelsPane::new(),
            suggestion_model: SuggestionModelState::with_backend(backend),
            personalization: PersonalizationSettings::default(),
            screen_text: ScreenTextSettings::default(),
            permissions: Vec::new(),
            tray: TrayPlace::NotificationArea,
            translations: english(),
        }
    }

    /// macOS, where the user did not give the Accessibility permission yet.
    fn without_accessibility() -> Self {
        Self {
            permissions: vec![
                (Permission::Accessibility, PermissionState::Missing),
                (Permission::ScreenRecording, PermissionState::Missing),
            ],
            tray: TrayPlace::MenuBar,
            ..Self::new()
        }
    }

    /// A platform whose spelling follows the languages of the OS, as on macOS.
    fn with_os_languages(self) -> Self {
        Self {
            languages: self.languages.with_language_choice(LanguageChoice::Os),
            ..self
        }
    }

    fn with_model(mut self) -> Self {
        self.models.on_event(HubEvent::Installed(vec![SizedFile {
            file: model_file("model.gguf"),
            size: ByteSize(1),
        }]));
        self
    }

    /// The action of the download button of the recommended model.
    fn recommended_download(&self) -> ModelsAction {
        let backend = self.general.settings().backend;
        let Some(Row::Item(Item {
            accessory: Accessory::Download(download),
            ..
        })) = self.models.recommended_row(backend, &self.translations)
        else {
            panic!("the recommended model shows with its download button");
        };
        self.models
            .action_for(&SettingsInput::Pressed(download.id), backend, &self.translations)
            .expect("the button downloads the model")
    }

    /// Presses the download button of the recommended model.
    fn with_download(mut self) -> Self {
        let action = self.recommended_download();
        self.models.on_action(action);
        self
    }

    /// Presses the download button of the recommended model, and the download fails.
    fn with_failed_download(mut self) -> Self {
        let ModelsAction::Download(sized) = self.recommended_download() else {
            panic!("the button downloads the model");
        };
        self.models.on_action(ModelsAction::Download(sized.clone()));
        self.models.on_event(HubEvent::DownloadFinished {
            file: sized.file,
            result: Err(HubError::Offline),
        });
        self
    }

    fn view(&self, flow: &SetupFlow) -> SetupView {
        let installed = self.models.installed_files();
        flow.view(&self.context(&installed))
    }

    fn act(&self, flow: &mut SetupFlow, action: SetupAction) -> SetupOutcome {
        let installed = self.models.installed_files();
        flow.on_action(action, &self.context(&installed))
    }

    fn context<'context>(&'context self, installed: &'context [ModelFile]) -> SetupContext<'context> {
        SetupContext {
            general: &self.general,
            languages: &self.languages,
            models: &self.models,
            suggestion_model: &self.suggestion_model,
            installed,
            personalization: &self.personalization,
            screen_text: &self.screen_text,
            permissions: &self.permissions,
            tray: self.tray,
            translations: &self.translations,
        }
    }
}

fn flow_at(step: SetupStep) -> SetupFlow {
    SetupFlow {
        step,
        ..SetupFlow::new(Opening::Plain)
    }
}

fn running_line() -> DownloadLine {
    DownloadLine {
        state: DownloadState::Running(Permille(0)),
        text: "Downloading the model: 0%".to_owned(),
    }
}

fn button(id: &'static str, label: &str, is_enabled: bool) -> Button {
    Button {
        id: ControlId::new(id),
        label: label.to_owned(),
        is_enabled,
    }
}

fn rows(view: &SetupView) -> Vec<&Row> {
    view.sections.iter().flat_map(|section| &section.rows).collect()
}

/// What starts each section: the title of its first item, else the id of its first control.
fn section_starts(view: &SetupView) -> Vec<&str> {
    view.sections
        .iter()
        .filter_map(|section| match section.rows.first()? {
            Row::Item(item) => Some(item.title.as_str()),
            row => row.id().map(ControlId::as_str),
        })
        .collect()
}

fn item_titles(view: &SetupView) -> Vec<&str> {
    rows(view)
        .into_iter()
        .filter_map(|row| match row {
            Row::Item(Item { title, .. }) => Some(title.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn welcome_shows_what_typealike_does_with_a_demo() {
    let fixture = Fixture::new();

    let view = fixture.view(&SetupFlow::new(Opening::Plain));

    assert_eq!(
        view,
        SetupView {
            window_title: "TypeAlike setup".to_owned(),
            step: SetupStep::Welcome,
            progress: None,
            title: "Welcome to TypeAlike".to_owned(),
            body: Some("Press Tab in any app to type the suggested word.".to_owned()),
            demo: Some(Demo {
                typed: "Thanks for the quick reply. I will send you the".to_owned(),
                next_part: " report".to_owned(),
                rest: " by Friday.".to_owned(),
                key: "Tab".to_owned(),
            }),
            sections: Vec::new(),
            language_menu: Some(fixture.general.language_picker(&english())),
            footnote: None,
            back: None,
            next: button(NEXT, "Start setup", true),
            language: UiLanguage::English,
            opening: Opening::Plain,
            chapter: None,
            download: None,
            ready: None,
        }
    );
}

#[test]
fn only_the_welcome_step_shows_the_language_menu() {
    let fixture = Fixture::without_accessibility().with_model();
    let flows = [
        flow_at(SetupStep::Welcome),
        flow_at(SetupStep::Sources),
        flow_at(SetupStep::Permission),
        flow_at(SetupStep::Model),
        flow_at(SetupStep::Languages),
        flow_at(SetupStep::About),
        flow_at(SetupStep::Suggestions),
        flow_at(SetupStep::Ready),
        SetupFlow::permission_only(),
    ];

    let has_menu = flows.map(|flow| fixture.view(&flow).language_menu.is_some());

    assert_eq!(
        has_menu,
        [true, false, false, false, false, false, false, false, false]
    );
}

#[test]
fn demo_key_types_only_the_next_word_as_tab_does() {
    let parts = UiLanguage::ALL.map(|language| {
        let fixture = Fixture {
            translations: Translations::new(language),
            ..Fixture::new()
        };
        fixture
            .view(&SetupFlow::new(Opening::Plain))
            .demo
            .map(|demo| (demo.next_part, demo.rest))
    });

    assert_eq!(
        parts,
        [
            Some((" Bericht".to_owned(), " bis Freitag.".to_owned())),
            Some((" report".to_owned(), " by Friday.".to_owned())),
            Some((" informe".to_owned(), " el viernes.".to_owned())),
            Some((" rapport".to_owned(), " d’ici vendredi.".to_owned())),
            Some((" resoconto".to_owned(), " entro venerdì.".to_owned())),
            Some((" relatório".to_owned(), " até sexta.".to_owned())),
        ]
    );
}

#[test]
fn os_that_asks_for_accessibility_adds_the_permission_step() {
    let cases = [Fixture::new(), Fixture::without_accessibility()];

    let counts = cases.map(|fixture| {
        fixture
            .view(&flow_at(SetupStep::Sources))
            .progress
            .map(|progress| progress.count)
    });

    assert_eq!(counts, [Some(5), Some(6)]);
}

#[test]
fn next_goes_through_each_step_in_order() {
    let fixture = Fixture {
        permissions: vec![(Permission::Accessibility, PermissionState::Granted)],
        ..Fixture::new().with_model()
    };
    let mut flow = SetupFlow::new(Opening::Plain);

    let steps = [(); 7].map(|()| {
        fixture.act(&mut flow, SetupAction::Next);
        fixture.view(&flow).step
    });

    assert_eq!(
        steps,
        [
            SetupStep::Sources,
            SetupStep::Permission,
            SetupStep::Model,
            SetupStep::Languages,
            SetupStep::About,
            SetupStep::Suggestions,
            SetupStep::Ready
        ]
    );
}

#[test]
fn sources_and_the_permission_step_come_before_the_model_step() {
    let fixture = Fixture {
        permissions: vec![(Permission::Accessibility, PermissionState::Granted)],
        ..Fixture::without_accessibility()
    };
    let mut flow = SetupFlow::new(Opening::Plain);

    let steps = [(); 3].map(|()| {
        fixture.act(&mut flow, SetupAction::Next);
        fixture.view(&flow).step
    });

    assert_eq!(
        steps,
        [SetupStep::Sources, SetupStep::Permission, SetupStep::Model]
    );
}

#[test]
fn steps_about_the_user_come_after_the_model_step() {
    let fixture = Fixture::new().with_model();
    let mut flow = flow_at(SetupStep::Model);

    let steps = [(); 3].map(|()| {
        fixture.act(&mut flow, SetupAction::Next);
        fixture.view(&flow).step
    });

    assert_eq!(
        steps,
        [SetupStep::Languages, SetupStep::About, SetupStep::Suggestions]
    );
}

#[test]
fn welcome_and_ready_steps_show_no_progress() {
    let fixture = Fixture::new().with_model();

    let progress = [SetupStep::Welcome, SetupStep::Ready].map(|step| fixture.view(&flow_at(step)).progress);

    assert_eq!(progress, [None, None]);
}

#[test]
fn progress_counts_only_the_steps_between_welcome_and_ready() {
    let fixture = Fixture::new();

    let progress = [SetupStep::Sources, SetupStep::Suggestions].map(|step| {
        fixture
            .view(&flow_at(step))
            .progress
            .map(|progress| (progress.number, progress.count, progress.text))
    });

    assert_eq!(
        progress,
        [
            Some((1, 5, "Step 1 of 5".to_owned())),
            Some((5, 5, "Step 5 of 5".to_owned()))
        ]
    );
}

#[test]
fn each_step_between_welcome_and_ready_names_its_chapter() {
    let fixture = Fixture::without_accessibility();

    let chapters = [
        SetupStep::Sources,
        SetupStep::Permission,
        SetupStep::Model,
        SetupStep::Languages,
        SetupStep::About,
        SetupStep::Suggestions,
    ]
    .map(|step| fixture.view(&flow_at(step)).chapter);

    assert_eq!(
        chapters,
        [
            "Privacy",
            "Privacy",
            "Model",
            "About you",
            "About you",
            "Suggestions"
        ]
        .map(|chapter| Some(chapter.to_owned()))
    );
}

#[test]
fn welcome_ready_and_the_permission_only_setup_have_no_chapter() {
    let fixture = Fixture::without_accessibility();

    let chapters = [
        flow_at(SetupStep::Welcome),
        flow_at(SetupStep::Ready),
        SetupFlow::permission_only(),
    ]
    .map(|flow| fixture.view(&flow).chapter);

    assert_eq!(chapters, [None, None, None]);
}

#[test]
fn platform_whose_spelling_follows_the_os_skips_the_languages_step() {
    let fixture = Fixture::new().with_os_languages().with_model();
    let mut flow = flow_at(SetupStep::Model);

    fixture.act(&mut flow, SetupAction::Next);

    let view = fixture.view(&flow);
    assert_eq!(
        (
            view.step,
            view.progress.map(|progress| (progress.number, progress.count))
        ),
        (SetupStep::About, Some((3, 4)))
    );
}

#[test]
fn back_from_the_about_step_goes_to_the_model_step_without_the_languages_step() {
    let fixture = Fixture::new().with_os_languages();
    let mut flow = flow_at(SetupStep::About);

    fixture.act(&mut flow, SetupAction::Back);

    assert_eq!(fixture.view(&flow).step, SetupStep::Model);
}

#[test]
fn back_goes_to_the_step_before() {
    let fixtures = [Fixture::new(), Fixture::without_accessibility()];

    let steps = fixtures.map(|fixture| {
        let mut flow = flow_at(SetupStep::Model);
        fixture.act(&mut flow, SetupAction::Back);
        fixture.view(&flow).step
    });

    assert_eq!(steps, [SetupStep::Sources, SetupStep::Permission]);
}

#[test]
fn step_that_the_os_does_not_have_counts_as_the_step_before_it() {
    let fixture = Fixture::new();

    let progress = fixture.view(&flow_at(SetupStep::Permission)).progress;

    assert_eq!(
        progress.map(|progress| (progress.number, progress.count)),
        Some((1, 5))
    );
}

#[test]
fn each_step_after_the_first_has_a_back_button() {
    let fixture = Fixture::new();

    let back = fixture.view(&flow_at(SetupStep::Model)).back;

    assert_eq!(back, Some(button(BACK, "Back", true)));
}

#[test]
fn model_step_shows_the_backend_then_the_recommended_model_then_the_other_models() {
    let fixture = Fixture::new();

    let view = fixture.view(&flow_at(SetupStep::Model));

    assert_eq!(
        (
            view.title.as_str(),
            view.body.as_deref(),
            section_starts(&view),
            view.sections[1].footer.as_deref()
        ),
        (
            "Download the model",
            None,
            vec!["backend", "Qwen3.5 0.8B", OTHER_MODELS],
            Some(
                "TypeAlike needs this model to write suggestions. You download it once, and you can continue while it downloads."
            )
        )
    );
}

#[test]
fn model_step_with_a_model_shows_the_model_menu_above_the_link() {
    let fixture = Fixture::new().with_model();

    let view = fixture.view(&flow_at(SetupStep::Model));

    assert_eq!(
        (view.title.as_str(), section_starts(&view)),
        (
            "Select the model",
            vec!["backend", "suggestion-model", OTHER_MODELS]
        )
    );
}

#[test]
fn other_models_are_a_quiet_link() {
    let fixture = Fixture::new();

    let view = fixture.view(&flow_at(SetupStep::Model));

    assert_eq!(
        view.sections.last().map(|section| section.rows.clone()),
        Some(vec![Row::Link(button(
            OTHER_MODELS,
            "Search for other models",
            true
        ))])
    );
}

#[test]
fn other_models_show_the_search_and_the_models_of_the_models_page() {
    let fixture = Fixture::new();
    let mut flow = flow_at(SetupStep::Model);

    fixture.act(&mut flow, SetupAction::ShowOtherModels);

    let view = fixture.view(&flow);
    let headings: Vec<&str> = view
        .sections
        .iter()
        .filter_map(|section| section.heading.as_deref())
        .collect();
    let starts = section_starts(&view);
    assert_eq!(
        (starts[..2].to_vec(), starts.contains(&OTHER_MODELS), headings),
        (
            vec!["backend", "models-search"],
            false,
            vec!["Recommended models"]
        )
    );
}

#[test]
fn new_step_shows_the_recommended_model_again() {
    let fixture = Fixture::new();
    let mut flow = flow_at(SetupStep::Model);
    fixture.act(&mut flow, SetupAction::ShowOtherModels);

    fixture.act(&mut flow, SetupAction::Back);
    fixture.act(&mut flow, SetupAction::Next);

    assert_eq!(
        section_starts(&fixture.view(&flow)),
        vec!["backend", "Qwen3.5 0.8B", OTHER_MODELS]
    );
}

#[test]
fn model_step_waits_until_a_download_starts() {
    let cases = [
        Fixture::new(),
        Fixture::new().with_failed_download(),
        Fixture::new().with_download(),
        Fixture::new().with_model(),
    ];

    let enabled = cases.map(|fixture| fixture.view(&flow_at(SetupStep::Model)).next.is_enabled);

    assert_eq!(enabled, [false, false, true, true]);
}

#[test]
fn model_step_allows_next_while_the_model_downloads() {
    let fixture = Fixture::new().with_download();
    let mut flow = flow_at(SetupStep::Model);

    fixture.act(&mut flow, SetupAction::Next);

    assert_eq!(fixture.view(&flow).step, SetupStep::Languages);
}

#[test]
fn finish_works_while_the_model_downloads() {
    let fixture = Fixture::new().with_download();
    let mut flow = flow_at(SetupStep::Ready);

    let outcome = fixture.act(&mut flow, SetupAction::Next);

    assert_eq!(outcome, SetupOutcome::Finished(GeneralAction::EnableAutostart));
}

#[test]
fn finish_waits_for_a_model_after_a_failed_download() {
    let fixture = Fixture::new().with_failed_download();
    let mut flow = flow_at(SetupStep::Ready);

    let outcome = fixture.act(&mut flow, SetupAction::Next);

    assert_eq!(
        (outcome, fixture.view(&flow).next.is_enabled),
        (SetupOutcome::Shown, false)
    );
}

#[test]
fn next_does_nothing_while_the_step_does_not_allow_it() {
    let fixture = Fixture::new();
    let mut flow = flow_at(SetupStep::Model);

    fixture.act(&mut flow, SetupAction::Next);

    assert_eq!(fixture.view(&flow).step, SetupStep::Model);
}

#[test]
fn model_step_checks_the_graphics_card_before_its_recommendation() {
    let mut fixture = Fixture::on(Backend::Vulkan);
    fixture.models.start_gpu_memory_read(Backend::Vulkan);

    let view = fixture.view(&flow_at(SetupStep::Model));

    assert_eq!(
        view.sections[1].rows,
        vec![Row::Loading("Checking the graphics card…".to_owned())]
    );
}

#[test]
fn model_step_warns_when_it_cannot_read_the_graphics_card() {
    let mut fixture = Fixture::on(Backend::Vulkan);
    fixture
        .models
        .on_gpu_memory(Backend::Vulkan, Err(InferenceError::BackendUnavailable));

    let view = fixture.view(&flow_at(SetupStep::Model));

    assert_eq!(
        (view.sections[1].rows.first(), item_titles(&view)),
        (
            fixture
                .models
                .recommendation_warning(Backend::Vulkan, &english())
                .as_ref(),
            vec!["Gemma 4 E2B"]
        )
    );
}

#[test]
fn permission_step_waits_for_accessibility() {
    let mut fixture = Fixture::without_accessibility();
    let missing = fixture.view(&flow_at(SetupStep::Permission));

    fixture.permissions[0].1 = PermissionState::Granted;

    let granted = fixture.view(&flow_at(SetupStep::Permission));
    assert_eq!((missing.next.is_enabled, granted.next.is_enabled), (false, true));
}

fn permission_labels(view: &SetupView) -> Vec<&str> {
    rows(view)
        .into_iter()
        .filter_map(|row| match row {
            Row::Permission(PermissionRow { label, .. }) => Some(label.as_str()),
            _ => None,
        })
        .collect()
}

#[test]
fn permission_step_asks_for_screen_recording_while_the_screen_text_is_on() {
    let fixture = Fixture::without_accessibility();

    let view = fixture.view(&flow_at(SetupStep::Permission));

    assert_eq!(
        (view.title.as_str(), permission_labels(&view)),
        (
            "Give TypeAlike access to text fields",
            vec!["Accessibility", "Screen & System Audio Recording"]
        )
    );
}

#[test]
fn permission_step_shows_only_accessibility_while_the_screen_text_is_off() {
    let mut fixture = Fixture::without_accessibility();
    fixture.screen_text.access = ScreenTextAccess::Denied;

    let view = fixture.view(&flow_at(SetupStep::Permission));

    assert_eq!(permission_labels(&view), vec!["Accessibility"]);
}

#[test]
fn permission_step_does_not_wait_for_screen_recording() {
    let fixture = Fixture {
        permissions: vec![
            (Permission::Accessibility, PermissionState::Granted),
            (Permission::ScreenRecording, PermissionState::Missing),
        ],
        ..Fixture::without_accessibility()
    };

    let view = fixture.view(&flow_at(SetupStep::Permission));

    assert!(view.next.is_enabled);
}

#[test]
fn permission_only_setup_shows_the_permission_step_without_progress_and_back() {
    let fixture = Fixture::without_accessibility();

    let view = fixture.view(&SetupFlow::permission_only());

    assert_eq!(
        (
            view.step,
            view.title.as_str(),
            view.progress,
            view.back,
            view.next
        ),
        (
            SetupStep::Permission,
            "Give TypeAlike access to text fields",
            None,
            None,
            button(NEXT, "Done", false)
        )
    );
}

#[test]
fn permission_only_setup_shows_the_texts_and_rows_of_the_permission_step() {
    let fixture = Fixture::without_accessibility();
    let full = fixture.view(&flow_at(SetupStep::Permission));

    let only = fixture.view(&SetupFlow::permission_only());

    assert_eq!(
        (only.title, only.body, only.sections),
        (full.title, full.body, full.sections)
    );
}

#[test]
fn done_waits_for_accessibility() {
    let fixture = Fixture::without_accessibility();
    let mut flow = SetupFlow::permission_only();

    let outcome = fixture.act(&mut flow, SetupAction::Next);

    assert_eq!(outcome, SetupOutcome::Shown);
}

#[test]
fn done_with_accessibility_ends_the_permission_only_setup() {
    let fixture = Fixture {
        permissions: vec![(Permission::Accessibility, PermissionState::Granted)],
        ..Fixture::without_accessibility()
    };
    let mut flow = SetupFlow::permission_only();

    let outcome = fixture.act(&mut flow, SetupAction::Next);

    assert_eq!(outcome, SetupOutcome::Done);
}

#[test]
fn about_step_shows_only_the_name_and_the_notes() {
    let fixture = Fixture::new();

    let view = fixture.view(&flow_at(SetupStep::About));

    assert_eq!(
        (
            view.title.as_str(),
            view.body.as_deref(),
            view.sections.as_slice()
        ),
        (
            "Tell TypeAlike about you",
            None,
            [fixture.general.writer_section(&english())].as_slice()
        )
    );
}

#[test]
fn sources_step_shows_what_suggestions_can_use() {
    let mut fixture = Fixture::new();
    fixture.personalization.history = HistoryAccess::Off;

    let view = fixture.view(&flow_at(SetupStep::Sources));

    let switches: Vec<(&str, bool)> = rows(&view)
        .into_iter()
        .filter_map(|row| match row {
            Row::Switch(switch) => Some((switch.id.as_str(), switch.is_on)),
            _ => None,
        })
        .collect();
    assert_eq!(
        (view.title.as_str(), view.body.as_deref(), switches),
        (
            "Choose what suggestions can use",
            None,
            vec![(HISTORY, false), (CLIPBOARD, true), (SCREEN_TEXT, true)]
        )
    );
}

#[test]
fn ready_step_tells_where_to_try_typealike_and_where_its_icon_is() {
    let fixture = Fixture::new().with_model();

    let view = fixture.view(&flow_at(SetupStep::Ready));

    assert_eq!(
        (view.title.as_str(), view.body.as_deref(), view.footnote, view.next),
        (
            "TypeAlike is ready",
            Some("Try it now in any app, such as your email or a chat."),
            Some("TypeAlike stays in the notification area of the taskbar. Use its icon to pause suggestions or to open the settings.".to_owned()),
            button(NEXT, "Finish setup", true),
        )
    );
}

#[test]
fn ready_step_tells_whether_the_model_is_ready() {
    let fixtures = [
        Fixture::new().with_model(),
        Fixture::new().with_download(),
        Fixture::new().with_failed_download(),
        Fixture::new(),
    ];

    let states = fixtures.map(|fixture| fixture.view(&flow_at(SetupStep::Ready)).ready);

    assert_eq!(
        states,
        [
            Some(ReadyState::Ready),
            Some(ReadyState::Downloading),
            Some(ReadyState::ModelMissing),
            Some(ReadyState::ModelMissing),
        ]
    );
}

#[test]
fn steps_before_the_ready_step_have_no_ready_state() {
    let fixture = Fixture::new().with_model();

    let states = [SetupStep::Welcome, SetupStep::Model, SetupStep::Suggestions]
        .map(|step| fixture.view(&flow_at(step)).ready);

    assert_eq!(states, [None, None, None]);
}

#[test]
fn ready_step_with_a_model_says_that_typealike_is_ready() {
    let fixture = Fixture::new().with_model();

    let view = fixture.view(&flow_at(SetupStep::Ready));

    assert_eq!(
        (view.title.as_str(), view.body.as_deref(), section_starts(&view)),
        (
            "TypeAlike is ready",
            Some("Try it now in any app, such as your email or a chat."),
            vec![AUTOSTART]
        )
    );
}

#[test]
fn ready_step_tells_that_suggestions_start_when_the_download_ends() {
    let fixture = Fixture::new().with_download();

    let view = fixture.view(&flow_at(SetupStep::Ready));

    assert_eq!(
        (
            view.title.as_str(),
            view.body.as_deref(),
            section_starts(&view),
            view.next.is_enabled
        ),
        (
            "TypeAlike is almost ready",
            Some(
                "Suggestions start when the model download ends. Then try them in any app, such as your email or a chat."
            ),
            vec![AUTOSTART],
            true
        )
    );
}

#[test]
fn ready_step_without_a_model_shows_the_recommended_model() {
    let fixture = Fixture::new();

    let view = fixture.view(&flow_at(SetupStep::Ready));

    assert_eq!(
        (
            view.title.as_str(),
            view.body.as_deref(),
            section_starts(&view),
            view.sections[0].footer.as_deref(),
            view.next.is_enabled
        ),
        (
            "TypeAlike is almost ready",
            Some(
                "TypeAlike needs a model to write suggestions. Download the model below to finish the setup."
            ),
            vec!["Qwen3.5 0.8B", AUTOSTART],
            None,
            false
        )
    );
}

#[test]
fn download_line_shows_the_progress_on_each_step_except_the_model_step() {
    let fixture = Fixture::new().with_download();

    let lines = [
        SetupStep::Sources,
        SetupStep::Model,
        SetupStep::Languages,
        SetupStep::About,
        SetupStep::Suggestions,
        SetupStep::Ready,
    ]
    .map(|step| fixture.view(&flow_at(step)).download);

    assert_eq!(
        lines,
        [
            Some(running_line()),
            None,
            Some(running_line()),
            Some(running_line()),
            Some(running_line()),
            Some(running_line())
        ]
    );
}

#[test]
fn download_line_shows_on_the_welcome_step_while_the_model_downloads() {
    let fixture = Fixture::new().with_download();

    let line = fixture.view(&flow_at(SetupStep::Welcome)).download;

    assert_eq!(line, Some(running_line()));
}

#[test]
fn download_line_tells_that_the_download_failed() {
    let fixture = Fixture::new().with_failed_download();

    let lines = [SetupStep::Sources, SetupStep::Languages].map(|step| fixture.view(&flow_at(step)).download);

    assert_eq!(
        lines,
        [
            None,
            Some(DownloadLine {
                state: DownloadState::Failed,
                text: "The model download failed. Try again at the end of the setup.".to_owned(),
            })
        ]
    );
}

#[test]
fn download_line_tells_that_the_first_model_is_ready() {
    let fixture = Fixture::new().with_model();
    let mut flow = flow_at(SetupStep::About);

    flow.on_first_model_downloaded();

    assert_eq!(
        fixture.view(&flow).download,
        Some(DownloadLine {
            state: DownloadState::Finished,
            text: "The model is ready.".to_owned(),
        })
    );
}

#[test]
fn no_download_line_when_a_model_was_on_the_computer_before_the_setup() {
    let fixture = Fixture::new().with_model();

    let lines = [
        SetupStep::Welcome,
        SetupStep::Sources,
        SetupStep::About,
        SetupStep::Ready,
    ]
    .map(|step| fixture.view(&flow_at(step)).download);

    assert_eq!(lines, [None, None, None, None]);
}

#[test]
fn ready_step_with_the_recommended_model_shows_no_download_line() {
    let fixture = Fixture::new().with_failed_download();

    let view = fixture.view(&flow_at(SetupStep::Ready));

    assert_eq!(
        (section_starts(&view).first().copied(), view.download.as_ref()),
        (Some("Qwen3.5 0.8B"), None)
    );
}

#[test]
fn permission_only_setup_shows_no_download_line() {
    let fixture = Fixture::without_accessibility().with_download();

    let line = fixture.view(&SetupFlow::permission_only()).download;

    assert_eq!(line, None);
}

#[test]
fn first_opening_plays_the_intro_on_the_welcome_step() {
    let fixture = Fixture::new();

    let opening = fixture.view(&SetupFlow::new(Opening::Intro)).opening;

    assert_eq!(opening, Opening::Intro);
}

#[test]
fn later_opening_shows_the_welcome_step_without_the_intro() {
    let fixture = Fixture::new();

    let opening = fixture.view(&SetupFlow::new(Opening::Plain)).opening;

    assert_eq!(opening, Opening::Plain);
}

#[test]
fn back_to_the_welcome_step_shows_it_without_the_intro() {
    let fixture = Fixture::new();
    let mut flow = SetupFlow::new(Opening::Intro);
    fixture.act(&mut flow, SetupAction::Next);

    fixture.act(&mut flow, SetupAction::Back);

    let view = fixture.view(&flow);
    assert_eq!((view.step, view.opening), (SetupStep::Welcome, Opening::Plain));
}

#[test]
fn permission_only_setup_has_no_intro() {
    let fixture = Fixture::without_accessibility();

    let opening = fixture.view(&SetupFlow::permission_only()).opening;

    assert_eq!(opening, Opening::Plain);
}

#[test]
fn ready_step_names_the_menu_bar_on_macos() {
    let fixture = Fixture::without_accessibility();

    let footnote = fixture.view(&flow_at(SetupStep::Ready)).footnote;

    assert_eq!(
        footnote.as_deref(),
        Some("TypeAlike stays in the menu bar. Use its icon to pause suggestions or to open the settings.")
    );
}

#[test]
fn autostart_switch_is_on_by_default() {
    let fixture = Fixture::new().with_model();

    let view = fixture.view(&flow_at(SetupStep::Ready));

    let autostart = rows(&view).into_iter().find_map(|row| match row {
        Row::Switch(switch) if switch.id.as_str() == AUTOSTART => Some(switch.is_on),
        _ => None,
    });
    assert_eq!(autostart, Some(true));
}

#[test]
fn finish_applies_the_choice_of_the_autostart_switch() {
    let fixture = Fixture::new().with_model();
    let mut kept = flow_at(SetupStep::Ready);
    let mut turned_off = flow_at(SetupStep::Ready);
    fixture.act(&mut turned_off, SetupAction::SwitchAutostart(false));

    let outcomes = [&mut kept, &mut turned_off].map(|flow| fixture.act(flow, SetupAction::Next));

    assert_eq!(
        outcomes,
        [
            SetupOutcome::Finished(GeneralAction::EnableAutostart),
            SetupOutcome::Finished(GeneralAction::DisableAutostart),
        ]
    );
}

#[test]
fn setup_controls_give_their_actions() {
    let inputs = [
        SettingsInput::Pressed(ControlId::new(BACK)),
        SettingsInput::Pressed(ControlId::new(NEXT)),
        toggled(AUTOSTART, false),
        SettingsInput::Pressed(ControlId::new(OTHER_MODELS)),
        toggled(HISTORY, false),
    ];

    let actions = inputs.map(|input| SetupFlow::action_for(&input));

    assert_eq!(
        actions,
        [
            Some(SetupAction::Back),
            Some(SetupAction::Next),
            Some(SetupAction::SwitchAutostart(false)),
            Some(SetupAction::ShowOtherModels),
            None
        ]
    );
}

#[test]
fn each_step_follows_the_writing_rules() {
    let fixtures = [
        Fixture::without_accessibility(),
        Fixture::new().with_download(),
        Fixture::new().with_failed_download(),
        Fixture::new().with_model(),
    ];
    let steps = [
        SetupStep::Welcome,
        SetupStep::Sources,
        SetupStep::Permission,
        SetupStep::Model,
        SetupStep::Languages,
        SetupStep::About,
        SetupStep::Suggestions,
        SetupStep::Ready,
    ];

    let other_models = SetupFlow {
        model_choice: ModelChoice::Other,
        ..flow_at(SetupStep::Model)
    };
    let mut finished_download = flow_at(SetupStep::About);
    finished_download.on_first_model_downloaded();

    let texts: Vec<_> = fixtures
        .iter()
        .flat_map(|fixture| {
            steps.map(|step| fixture.view(&flow_at(step))).into_iter().chain([
                fixture.view(&other_models),
                fixture.view(&finished_download),
                fixture.view(&SetupFlow::permission_only()),
            ])
        })
        .flat_map(|view| view.texts())
        .collect();

    assert_eq!(writing_rule_breaks(&texts), Vec::<String>::new());
}

#[test]
fn setup_shows_in_spanish() {
    let fixture = Fixture {
        translations: Translations::new(UiLanguage::Spanish),
        ..Fixture::new()
    };

    let view = fixture.view(&flow_at(SetupStep::Sources));

    assert_eq!(
        (
            view.title.as_str(),
            view.progress.map(|progress| progress.text),
            view.language
        ),
        (
            "Elige qué pueden usar las sugerencias",
            Some("Paso 1 de 5".to_owned()),
            UiLanguage::Spanish
        )
    );
}

#[test]
fn sources_step_tells_what_uses_the_internet() {
    let fixture = Fixture::new();

    let view = fixture.view(&flow_at(SetupStep::Sources));

    assert_eq!(
        view.sections.last().and_then(|section| section.footer.as_deref()),
        Some(
            "TypeAlike uses the internet only to find and download models, to download dictionaries, and to get new versions of TypeAlike. It does not save the text of password fields."
        )
    );
}

#[test]
fn languages_step_shows_only_the_languages() {
    let fixture = Fixture::new();

    let view = fixture.view(&flow_at(SetupStep::Languages));

    assert_eq!(
        (view.title.as_str(), view.sections),
        (
            "Choose your writing languages",
            vec![fixture.languages.languages_section(&english())]
        )
    );
}

#[test]
fn back_from_the_ready_step_goes_to_the_suggestions_step() {
    let fixture = Fixture::new().with_model();
    let mut flow = flow_at(SetupStep::Ready);

    fixture.act(&mut flow, SetupAction::Back);

    assert_eq!(fixture.view(&flow).step, SetupStep::Suggestions);
}

#[test]
fn suggestions_step_shows_the_section_of_the_suggestions_page() {
    let fixture = Fixture::new();

    let view = fixture.view(&flow_at(SetupStep::Suggestions));

    assert_eq!(
        (
            view.title.as_str(),
            view.body.as_deref(),
            view.sections.as_slice()
        ),
        (
            "Choose how suggestions work",
            None,
            [fixture.general.suggestions_section(&english())].as_slice()
        )
    );
}

#[test]
fn switch_of_typos_is_off_while_the_typo_fix_is_off() {
    let fixture = Fixture {
        general: GeneralPane::new(Settings {
            typo_rule: TypoRule::HideSuggestions,
            typo_fix: TypoFix::Off,
            ..Settings::default()
        }),
        ..Fixture::new()
    };

    let view = fixture.view(&flow_at(SetupStep::Suggestions));

    let is_on = rows(&view).into_iter().find_map(|row| match row {
        Row::Switch(switch) if switch.id.as_str() == TYPO_FIX => Some(switch.is_on),
        _ => None,
    });
    assert_eq!(is_on, Some(false));
}

#[test]
fn switch_of_typos_belongs_to_the_general_pane() {
    let action = SetupFlow::action_for(&toggled(TYPO_FIX, false));

    assert_eq!(action, None);
}
