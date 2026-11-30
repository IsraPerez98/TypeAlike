//! The tests of the Models pane.

use super::*;
use crate::settings_window::models::catalog::SUGGESTED_MODELS;
use crate::settings_window::view::{Accessory, Item, Message, RowIcon, TextField};
use crate::test_support::{english, writing_rule_breaks};

const REPO: &str = "owner/Model-GGUF";

fn file(name: &str) -> ModelFile {
    ModelFile {
        repo: REPO.to_owned(),
        name: name.to_owned(),
    }
}

fn sized(name: &str, size: u64) -> SizedFile {
    SizedFile {
        file: file(name),
        size: ByteSize(size),
    }
}

fn repo(id: &str, downloads: u64, is_gated: bool) -> RepoSummary {
    RepoSummary {
        id: id.to_owned(),
        downloads,
        is_gated,
    }
}

fn button(label: &str, action: &ModelsAction) -> Button {
    Button {
        id: button_id(action),
        label: label.to_owned(),
        is_enabled: true,
    }
}

fn downloading(name: &str, size: u64) -> ModelsPane {
    let mut pane = ModelsPane::new();
    pane.on_action(ModelsAction::Download(sized(name, size)));
    pane
}

fn installed(name: &str, size: u64) -> ModelsPane {
    let mut pane = ModelsPane::new();
    pane.on_event(HubEvent::Installed(vec![sized(name, size)]));
    pane
}

fn searched(query: &str, repos: Vec<RepoSummary>) -> ModelsPane {
    let mut pane = ModelsPane::new();
    pane.on_action(ModelsAction::Search(query.to_owned()));
    pane.on_event(HubEvent::SearchFinished {
        query: query.to_owned(),
        result: Ok(repos),
    });
    pane
}

fn opening_repo() -> ModelsPane {
    let mut pane = searched("model", vec![repo(REPO, 10, false)]);
    pane.on_action(ModelsAction::ShowFiles(REPO.to_owned()));
    pane
}

fn browsing(files: Vec<SizedFile>) -> ModelsPane {
    let mut pane = opening_repo();
    pane.on_event(HubEvent::FilesListed {
        repo: REPO.to_owned(),
        result: Ok(files),
    });
    pane
}

fn items(section: Section) -> Vec<Item> {
    section
        .rows
        .into_iter()
        .map(|row| match row {
            Row::Item(item) => item,
            other => panic!("the list shows {other:?}, not items"),
        })
        .collect()
}

/// The section of the model browser of the setup with the recommended models, the search results
/// or the files of a repository.
fn browse(pane: &ModelsPane) -> Section {
    pane.browser_sections(Backend::Cpu, &english()).remove(1)
}

fn downloaded(pane: &ModelsPane) -> Option<Section> {
    pane.browser_sections(Backend::Cpu, &english()).into_iter().nth(2)
}

fn model_section() -> Section {
    Section::new(vec![Row::Message(Message {
        text: "The suggestion model".to_owned(),
        button: None,
    })])
}

fn page_of(pane: &ModelsPane) -> Page {
    pane.page(model_section(), Backend::Cpu, &english())
}

fn search_field_section(back: Option<Button>) -> Section {
    Section {
        back,
        ..Section::new(vec![Row::TextField(TextField {
            id: ControlId::new(SEARCH),
            icon: RowIcon::MagnifyingGlass,
            label: "Search Hugging Face".to_owned(),
            placeholder: "Name of a model".to_owned(),
            submit_label: "Search".to_owned(),
            is_submit_enabled: true,
        })])
    }
}

fn search_link() -> Button {
    button("Search for other models", &ModelsAction::ShowSearch)
}

fn back_to_models() -> Button {
    button("Back to models", &ModelsAction::BackToModels)
}

fn showing_search(mut pane: ModelsPane) -> ModelsPane {
    pane.on_action(ModelsAction::ShowSearch);
    pane
}

fn browse_rows(pane: &ModelsPane) -> Vec<Item> {
    items(browse(pane))
}

fn downloaded_row(pane: &ModelsPane) -> Item {
    items(downloaded(pane).expect("a file is tracked")).remove(0)
}

fn titles(items: Vec<Item>) -> Vec<String> {
    items.into_iter().map(|item| item.title).collect()
}

fn message(text: &str, button: Option<Button>) -> Vec<Row> {
    vec![Row::Message(Message {
        text: text.to_owned(),
        button,
    })]
}

fn accessory_button(item: Item) -> Button {
    match item.accessory {
        Accessory::Download(button)
        | Accessory::Open(button)
        | Accessory::Downloading { cancel: button, .. }
        | Accessory::Installed { delete: button }
        | Accessory::Failed { retry: button } => button,
        other => panic!("the item shows no button: {other:?}"),
    }
}

fn retry_button(section: Section) -> Button {
    match section.rows.into_iter().next() {
        Some(Row::Message(Message {
            button: Some(retry), ..
        })) => retry,
        other => panic!("the list shows no retry: {other:?}"),
    }
}

fn failed_search(error: HubError) -> ModelsPane {
    let mut pane = ModelsPane::new();
    pane.on_action(ModelsAction::Search("x".to_owned()));
    pane.on_event(HubEvent::SearchFinished {
        query: "x".to_owned(),
        result: Err(error),
    });
    pane
}

fn press(pane: &ModelsPane, button: Button) -> Option<ModelsAction> {
    pane.action_for(&SettingsInput::Pressed(button.id), Backend::Cpu, &english())
}

#[test]
fn opening_lists_downloaded_files() {
    let pane = ModelsPane::new();

    assert_eq!(pane.on_open(), HubRequest::ListInstalled);
}

#[test]
fn list_shows_the_model_menu_the_downloads_the_recommended_models_and_the_search_link() {
    let shown = page_of(&installed("a.gguf", 100));

    assert_eq!(
        (
            shown.title.as_str(),
            shown.icon,
            shown
                .sections
                .iter()
                .map(|section| section.heading.as_deref())
                .collect::<Vec<_>>(),
            shown.sections.first(),
            shown.sections.last().map(|section| section.rows.clone()),
        ),
        (
            "Models",
            PageIcon::Cube,
            vec![None, Some("Downloaded models"), Some("Recommended models"), None],
            Some(&model_section()),
            Some(vec![Row::Link(search_link())]),
        )
    );
}

#[test]
fn search_page_shows_a_button_back_and_the_search_field() {
    let pane = showing_search(ModelsPane::new());

    let shown = page_of(&pane);

    assert_eq!(shown.sections, [search_field_section(Some(back_to_models()))]);
}

#[test]
fn search_page_shows_the_results_below_the_search_field() {
    let pane = showing_search(searched("qwen", vec![repo(REPO, 1, false)]));

    let shown = page_of(&pane);

    assert_eq!(
        shown.sections.get(1).and_then(|section| section.heading.clone()),
        Some("Results for “qwen”".to_owned())
    );
}

#[test]
fn back_to_the_models_shows_the_list_and_forgets_the_search() {
    let mut pane = showing_search(searched("qwen", vec![repo(REPO, 1, false)]));

    let request = pane.on_action(ModelsAction::BackToModels);

    assert_eq!(
        (request, page_of(&pane).sections.len(), browse(&pane).heading),
        (None, 3, Some("Recommended models".to_owned()))
    );
}

#[test]
fn link_and_back_button_give_their_actions() {
    let list = ModelsPane::new();
    let search = showing_search(ModelsPane::new());

    let actions = [press(&list, search_link()), press(&search, back_to_models())];

    assert_eq!(
        actions,
        [Some(ModelsAction::ShowSearch), Some(ModelsAction::BackToModels)]
    );
}

#[test]
fn model_browser_of_the_setup_starts_with_the_search_field() {
    let shown = ModelsPane::new().browser_sections(Backend::Cpu, &english());

    assert_eq!(shown.first(), Some(&search_field_section(None)));
}

#[test]
fn empty_search_browses_suggested_models() {
    let shown = browse(&ModelsPane::new());

    assert_eq!(
        (shown.heading, shown.back, shown.footer),
        (Some("Recommended models".to_owned()), None, None)
    );
}

#[test]
fn each_size_shows_in_its_unit() {
    let sizes = [999, 1_500, 806_058_272, 2_497_281_120, 4_000_000_000, u64::MAX];

    let details = sizes.map(|size| downloaded_row(&installed("a.gguf", size)).detail);

    assert_eq!(
        details,
        [
            "999 bytes",
            "2 KB",
            "806 MB",
            "2.5 GB",
            "4.0 GB",
            "429496729.5 GB"
        ]
    );
}

#[test]
fn recommended_list_marks_the_model_for_a_graphics_card() {
    let shown = ModelsPane::new().browser_sections(Backend::Vulkan, &english());

    let subtitles: Vec<String> = items(shown.into_iter().nth(1).expect("the browser has a list"))
        .into_iter()
        .map(|item| item.subtitle)
        .collect();

    assert_eq!(
        subtitles,
        [
            "By Alibaba",
            "By Alibaba",
            "By Google · Recommended for this computer",
            "By Alibaba",
            "By Google",
            "By Alibaba",
        ]
    );
}

#[test]
fn recommended_row_shows_the_download_of_its_model() {
    let model = &SUGGESTED_MODELS[0];
    let mut pane = ModelsPane::new();
    pane.on_action(ModelsAction::Download(model.sized_file()));

    let row = pane.recommended_row(Backend::Cpu, &english());

    assert_eq!(
        row,
        Some(Row::Item(Item {
            title: "Qwen3.5 0.8B".to_owned(),
            subtitle: "Recommended for this computer".to_owned(),
            detail: "0% downloaded".to_owned(),
            accessory: Accessory::Downloading {
                progress: Permille(0),
                cancel: button("Cancel download", &ModelsAction::Cancel(model.sized_file().file)),
            },
        }))
    );
}

#[test]
fn recommended_row_hides_while_a_model_is_downloaded() {
    let pane = installed("a.gguf", 100);

    let row = pane.recommended_row(Backend::Cpu, &english());

    assert_eq!(row, None);
}

const GIBIBYTE: u64 = 1024 * 1024 * 1024;

fn with_free_gpu_memory(backend: Backend, gibibytes: u64) -> ModelsPane {
    let mut pane = ModelsPane::new();
    pane.on_gpu_memory(backend, Ok(ByteSize(gibibytes * GIBIBYTE)));
    pane
}

fn recommended_title(pane: &ModelsPane, backend: Backend) -> String {
    match pane.recommended_row(backend, &english()) {
        Some(Row::Item(item)) => item.title,
        other => panic!("no recommended model: {other:?}"),
    }
}

#[test]
fn recommendation_for_a_graphics_card_fits_its_free_memory() {
    let cases = [
        (8, "Gemma 4 E4B"),
        (5, "Gemma 4 E2B"),
        (3, "Qwen3.5 2B"),
        (2, "Qwen3.5 0.8B"),
    ];

    let titles = cases.map(|(gibibytes, _)| {
        recommended_title(&with_free_gpu_memory(Backend::Vulkan, gibibytes), Backend::Vulkan)
    });

    assert_eq!(titles, cases.map(|(_, title)| title.to_owned()));
}

#[test]
fn recommended_model_with_a_drafter_also_fits_the_memory_of_its_drafter() {
    const MEBIBYTE: u64 = 1024 * 1024;
    let e4b_without_drafter = 4_215_695_776 + 768 * MEBIBYTE + GIBIBYTE;
    let mut pane = ModelsPane::new();
    pane.on_gpu_memory(Backend::Metal, Ok(ByteSize(e4b_without_drafter + MEBIBYTE)));

    let title = recommended_title(&pane, Backend::Metal);

    assert_eq!(title, "Gemma 4 E2B");
}

#[test]
fn free_memory_of_another_backend_keeps_the_usual_recommendation() {
    let pane = with_free_gpu_memory(Backend::Cuda, 8);

    let title = recommended_title(&pane, Backend::Vulkan);

    assert_eq!(title, "Gemma 4 E2B");
}

#[test]
fn failed_read_of_gpu_memory_keeps_the_usual_recommendation() {
    let mut pane = with_free_gpu_memory(Backend::Vulkan, 8);

    pane.on_gpu_memory(Backend::Vulkan, Err(InferenceError::BackendUnavailable));

    assert_eq!(recommended_title(&pane, Backend::Vulkan), "Gemma 4 E2B");
}

#[test]
fn failed_read_of_gpu_memory_warns_above_the_recommended_model() {
    let mut pane = ModelsPane::new();

    pane.on_gpu_memory(Backend::Vulkan, Err(InferenceError::BackendUnavailable));

    assert_eq!(
        pane.recommendation_warning(Backend::Vulkan, &english()),
        Some(Row::Note(Note {
            text: "TypeAlike cannot read the memory of the graphics card, so it recommends a model that fits most graphics cards.".to_owned(),
            tone: NoteTone::Warning,
        }))
    );
}

#[test]
fn read_of_gpu_memory_gives_no_warning() {
    let cases = [
        ModelsPane::new(),
        with_free_gpu_memory(Backend::Vulkan, 8),
        reading_gpu_memory(Backend::Vulkan),
    ];

    let warnings = cases.map(|pane| pane.recommendation_warning(Backend::Vulkan, &english()));

    assert_eq!(warnings, [None, None, None]);
}

#[test]
fn failed_read_of_another_backend_gives_no_warning() {
    let mut pane = ModelsPane::new();

    pane.on_gpu_memory(Backend::Cuda, Err(InferenceError::BackendUnavailable));

    assert_eq!(pane.recommendation_warning(Backend::Vulkan, &english()), None);
}

#[test]
fn warning_hides_while_a_model_is_downloaded() {
    let mut pane = ModelsPane::new();
    pane.on_gpu_memory(Backend::Vulkan, Err(InferenceError::BackendUnavailable));

    pane.on_event(HubEvent::Installed(vec![sized("model.gguf", 1)]));

    assert_eq!(pane.recommendation_warning(Backend::Vulkan, &english()), None);
}

#[test]
fn read_of_gpu_memory_runs_until_its_answer() {
    let mut pane = reading_gpu_memory(Backend::Vulkan);
    let before = [Backend::Vulkan, Backend::Cuda].map(|backend| pane.is_reading_gpu_memory(backend));

    pane.on_gpu_memory(Backend::Vulkan, Ok(ByteSize(GIBIBYTE)));

    assert_eq!(
        (before, pane.is_reading_gpu_memory(Backend::Vulkan)),
        ([true, false], false)
    );
}

#[test]
fn running_download_counts_until_it_finishes() {
    let mut pane = ModelsPane::new();
    pane.on_action(ModelsAction::Download(sized("model.gguf", 10)));
    let while_downloading = pane.has_running_download();

    pane.on_event(HubEvent::DownloadFinished {
        file: file("model.gguf"),
        result: Ok(ByteSize(10)),
    });

    assert_eq!((while_downloading, pane.has_running_download()), (true, false));
}

fn reading_gpu_memory(backend: Backend) -> ModelsPane {
    let mut pane = ModelsPane::new();
    pane.start_gpu_memory_read(backend);
    pane
}

#[test]
fn recommended_list_marks_the_model_that_fits_the_graphics_card() {
    let pane = with_free_gpu_memory(Backend::Metal, 8);

    let shown = pane.browser_sections(Backend::Metal, &english());

    let subtitles: Vec<String> = items(shown.into_iter().nth(1).expect("the browser has a list"))
        .into_iter()
        .map(|item| item.subtitle)
        .collect();
    assert_eq!(
        subtitles,
        [
            "By Alibaba",
            "By Alibaba",
            "By Google",
            "By Alibaba",
            "By Google · Recommended for this computer",
            "By Alibaba",
        ]
    );
}

#[test]
fn every_suggested_model_has_a_row() {
    let pane = ModelsPane::new();

    assert_eq!(browse_rows(&pane).len(), SUGGESTED_MODELS.len());
}

#[test]
fn suggested_model_offers_its_file_for_download() {
    let pane = ModelsPane::new();
    let model = &SUGGESTED_MODELS[0];

    let row = browse_rows(&pane).remove(0);

    assert_eq!(
        row,
        Item {
            title: model.name.to_owned(),
            subtitle: "By Alibaba · Recommended for this computer".to_owned(),
            detail: "516 MB".to_owned(),
            accessory: Accessory::Download(button("Download", &ModelsAction::Download(model.sized_file()))),
        }
    );
}

#[test]
fn suggested_model_shows_its_download_state() {
    let model = &SUGGESTED_MODELS[0];
    let mut pane = ModelsPane::new();
    pane.on_action(ModelsAction::Download(model.sized_file()));

    let row = browse_rows(&pane).remove(0);

    assert_eq!(
        row.accessory,
        Accessory::Downloading {
            progress: Permille(0),
            cancel: button("Cancel download", &ModelsAction::Cancel(model.sized_file().file)),
        }
    );
}

#[test]
fn download_action_requests_download() {
    let mut pane = ModelsPane::new();

    let request = pane.on_action(ModelsAction::Download(sized("a.gguf", 100)));

    assert_eq!(request, Some(HubRequest::Download { file: file("a.gguf") }));
}

#[test]
fn downloaded_list_has_a_heading_and_no_footer() {
    let pane = installed("a.gguf", 100);

    let shown = downloaded(&pane).expect("a file is installed");

    assert_eq!(
        (shown.heading, shown.back, shown.footer),
        (Some("Downloaded models".to_owned()), None, None)
    );
}

#[test]
fn running_download_shows_progress_and_cancel() {
    let mut pane = downloading("a.gguf", 2_000_000);

    pane.on_event(HubEvent::DownloadProgress {
        file: file("a.gguf"),
        received: ByteSize(500_000),
    });

    assert_eq!(
        downloaded_row(&pane),
        Item {
            title: "a".to_owned(),
            subtitle: REPO.to_owned(),
            detail: "25% downloaded".to_owned(),
            accessory: Accessory::Downloading {
                progress: Permille(250),
                cancel: button("Cancel download", &ModelsAction::Cancel(file("a.gguf"))),
            },
        }
    );
}

#[test]
fn progress_past_expected_size_shows_as_complete() {
    let mut pane = downloading("a.gguf", 100);

    pane.on_event(HubEvent::DownloadProgress {
        file: file("a.gguf"),
        received: ByteSize(150),
    });

    assert!(matches!(
        downloaded_row(&pane).accessory,
        Accessory::Downloading {
            progress: Permille(1000),
            ..
        }
    ));
}

#[test]
fn empty_expected_size_shows_no_progress_yet() {
    let mut pane = downloading("a.gguf", 0);

    pane.on_event(HubEvent::DownloadProgress {
        file: file("a.gguf"),
        received: ByteSize(150),
    });

    assert!(matches!(
        downloaded_row(&pane).accessory,
        Accessory::Downloading {
            progress: Permille(0),
            ..
        }
    ));
}

#[test]
fn running_download_is_not_started_twice() {
    let mut pane = downloading("a.gguf", 100);

    let request = pane.on_action(ModelsAction::Download(sized("a.gguf", 100)));

    assert_eq!(request, None);
}

#[test]
fn cancel_action_requests_cancel() {
    let mut pane = downloading("a.gguf", 100);

    let request = pane.on_action(ModelsAction::Cancel(file("a.gguf")));

    assert_eq!(request, Some(HubRequest::CancelDownload { file: file("a.gguf") }));
}

#[test]
fn canceling_download_shows_it_is_busy() {
    let mut pane = downloading("a.gguf", 100);

    pane.on_action(ModelsAction::Cancel(file("a.gguf")));

    let row = downloaded_row(&pane);
    assert_eq!(
        (row.detail.as_str(), row.accessory),
        ("Canceling the download…", Accessory::Canceling)
    );
}

#[test]
fn cancel_without_running_download_is_ignored() {
    let mut pane = installed("a.gguf", 100);

    let request = pane.on_action(ModelsAction::Cancel(file("a.gguf")));

    assert_eq!(request, None);
}

#[test]
fn progress_after_cancel_is_ignored() {
    let mut pane = downloading("a.gguf", 100);
    pane.on_action(ModelsAction::Cancel(file("a.gguf")));

    pane.on_event(HubEvent::DownloadProgress {
        file: file("a.gguf"),
        received: ByteSize(50),
    });

    assert_eq!(downloaded_row(&pane).accessory, Accessory::Canceling);
}

#[test]
fn canceled_download_is_forgotten() {
    let mut pane = downloading("a.gguf", 100);
    pane.on_action(ModelsAction::Cancel(file("a.gguf")));

    pane.on_event(HubEvent::DownloadFinished {
        file: file("a.gguf"),
        result: Err(HubError::Canceled),
    });

    assert_eq!(downloaded(&pane), None);
}

#[test]
fn failure_while_canceling_is_forgotten() {
    let mut pane = downloading("a.gguf", 100);
    pane.on_action(ModelsAction::Cancel(file("a.gguf")));

    pane.on_event(HubEvent::DownloadFinished {
        file: file("a.gguf"),
        result: Err(HubError::Offline),
    });

    assert_eq!(downloaded(&pane), None);
}

#[test]
fn download_finished_before_cancel_is_kept() {
    let mut pane = downloading("a.gguf", 100);
    pane.on_action(ModelsAction::Cancel(file("a.gguf")));

    pane.on_event(HubEvent::DownloadFinished {
        file: file("a.gguf"),
        result: Ok(ByteSize(100)),
    });

    assert_eq!(
        downloaded_row(&pane).accessory,
        Accessory::Installed {
            delete: button("Delete", &ModelsAction::Delete(file("a.gguf")))
        }
    );
}

#[test]
fn finished_download_offers_delete() {
    let mut pane = downloading("a.gguf", 100);

    pane.on_event(HubEvent::DownloadFinished {
        file: file("a.gguf"),
        result: Ok(ByteSize(120)),
    });

    assert_eq!(
        downloaded_row(&pane),
        Item {
            title: "a".to_owned(),
            subtitle: REPO.to_owned(),
            detail: "120 bytes".to_owned(),
            accessory: Accessory::Installed {
                delete: button("Delete", &ModelsAction::Delete(file("a.gguf")))
            },
        }
    );
}

#[test]
fn failed_download_explains_and_offers_retry() {
    let mut pane = downloading("a.gguf", 100);

    pane.on_event(HubEvent::DownloadFinished {
        file: file("a.gguf"),
        result: Err(HubError::Offline),
    });

    assert_eq!(
        downloaded_row(&pane),
        Item {
            title: "a".to_owned(),
            subtitle: "TypeAlike cannot connect to Hugging Face. Check your internet connection.".to_owned(),
            detail: "100 bytes".to_owned(),
            accessory: Accessory::Failed {
                retry: button("Try again", &ModelsAction::Download(sized("a.gguf", 100)))
            },
        }
    );
}

#[test]
fn failed_download_can_restart() {
    let mut pane = downloading("a.gguf", 100);
    pane.on_event(HubEvent::DownloadFinished {
        file: file("a.gguf"),
        result: Err(HubError::Storage),
    });

    let request = pane.on_action(ModelsAction::Download(sized("a.gguf", 100)));

    assert_eq!(request, Some(HubRequest::Download { file: file("a.gguf") }));
}

#[test]
fn finish_of_unknown_download_is_ignored() {
    let mut pane = ModelsPane::new();

    pane.on_event(HubEvent::DownloadFinished {
        file: file("a.gguf"),
        result: Ok(ByteSize(100)),
    });

    assert_eq!(downloaded(&pane), None);
}

#[test]
fn second_finish_does_not_change_downloaded_file() {
    let mut pane = installed("a.gguf", 100);

    pane.on_event(HubEvent::DownloadFinished {
        file: file("a.gguf"),
        result: Err(HubError::Offline),
    });

    assert_eq!(downloaded_row(&pane).detail, "100 bytes");
}

#[test]
fn hub_errors_explain_themselves() {
    let cases = [
        (
            HubError::AccessDenied,
            "TypeAlike cannot download this model, because it needs a Hugging Face account. Select another model.",
        ),
        (
            HubError::NotFound,
            "Hugging Face cannot find this model. Search for the model again.",
        ),
        (
            HubError::Server,
            "Hugging Face is not available. Try again later.",
        ),
        (
            HubError::InvalidResponse,
            "Hugging Face sent an incorrect response. Try again later.",
        ),
        (
            HubError::Storage,
            "TypeAlike cannot save the model. Make sure that the disk has free space.",
        ),
        (HubError::Canceled, "The download stopped before it finished."),
    ];

    let messages = cases.map(|(error, _)| browse(&failed_search(error)).rows);

    assert_eq!(
        messages,
        cases.map(|(_, text)| message(
            text,
            Some(button("Try again", &ModelsAction::Search("x".to_owned())))
        ))
    );
}

#[test]
fn delete_action_requests_delete_and_forgets_file() {
    let mut pane = installed("a.gguf", 100);

    let request = pane.on_action(ModelsAction::Delete(file("a.gguf")));

    assert_eq!(
        (request, downloaded(&pane)),
        (Some(HubRequest::Delete { file: file("a.gguf") }), None)
    );
}

#[test]
fn delete_of_running_download_is_ignored() {
    let mut pane = downloading("a.gguf", 100);

    let request = pane.on_action(ModelsAction::Delete(file("a.gguf")));

    assert_eq!(request, None);
}

#[test]
fn nothing_downloaded_hides_downloaded_list() {
    let pane = ModelsPane::new();

    assert_eq!(downloaded(&pane), None);
}

#[test]
fn installed_files_are_listed_by_repo_then_name() {
    let mut pane = ModelsPane::new();
    let other = SizedFile {
        file: ModelFile {
            repo: "another/Repo".to_owned(),
            name: "z.gguf".to_owned(),
        },
        size: ByteSize(1),
    };

    pane.on_event(HubEvent::Installed(vec![
        sized("b.gguf", 1),
        other,
        sized("a.gguf", 1),
    ]));

    let shown = downloaded(&pane).expect("files are installed");
    assert_eq!(titles(items(shown)), ["z", "a", "b"]);
}

#[test]
fn only_complete_downloads_are_installed_files() {
    let mut pane = downloading("b.gguf", 100);
    pane.on_event(HubEvent::Installed(vec![sized("a.gguf", 1)]));

    let installed = pane.installed_files();

    assert_eq!(installed, [file("a.gguf")]);
}

#[test]
fn drafter_of_a_model_is_no_installed_model() {
    let mut pane = ModelsPane::new();

    pane.on_event(HubEvent::Installed(vec![
        sized("model.gguf", 100),
        sized("mtp-model.gguf", 10),
    ]));

    assert_eq!(pane.installed_files(), [file("model.gguf")]);
}

fn model_file(repo: &str, name: &str) -> ModelFile {
    ModelFile {
        repo: repo.to_owned(),
        name: name.to_owned(),
    }
}

#[test]
fn each_file_of_a_gemma_repository_has_the_drafter_of_that_repository() {
    let e4b = "unsloth/gemma-4-E4B-it-qat-GGUF";
    let e2b = "unsloth/gemma-4-E2B-it-qat-GGUF";
    let files = [
        model_file(e4b, "gemma-4-E4B-it-qat-UD-Q4_K_XL.gguf"),
        model_file(e4b, "gemma-4-E4B-it-qat-UD-Q2_K_XL.gguf"),
        model_file(e2b, "gemma-4-E2B-it-qat-UD-Q4_K_XL.gguf"),
    ];

    let drafters = files.map(|file| file.drafter());

    assert_eq!(
        drafters,
        [
            Some(model_file(e4b, "mtp-gemma-4-E4B-it.gguf")),
            Some(model_file(e4b, "mtp-gemma-4-E4B-it.gguf")),
            Some(model_file(e2b, "mtp-gemma-4-E2B-it.gguf")),
        ]
    );
}

#[test]
fn models_without_a_suggested_drafter_and_drafters_have_no_drafter() {
    let files = [
        model_file(
            "mradermacher/Qwen3.5-0.8B-Base-i1-GGUF",
            "Qwen3.5-0.8B-Base.i1-IQ4_NL.gguf",
        ),
        file("model.gguf"),
        model_file("unsloth/gemma-4-E4B-it-qat-GGUF", "mtp-gemma-4-E4B-it.gguf"),
    ];

    let drafters = files.map(|file| file.drafter());

    assert_eq!(drafters, [None, None, None]);
}

const E4B_REPO: &str = "unsloth/gemma-4-E4B-it-qat-GGUF";

fn e4b_file(name: &str) -> SizedFile {
    SizedFile {
        file: model_file(E4B_REPO, name),
        size: ByteSize(100),
    }
}

fn e4b_drafter_download() -> HubRequest {
    HubRequest::Download {
        file: model_file(E4B_REPO, "mtp-gemma-4-E4B-it.gguf"),
    }
}

#[test]
fn installed_models_without_their_drafter_download_it_once() {
    let mut pane = ModelsPane::new();

    let requests = pane.on_event(HubEvent::Installed(vec![
        e4b_file("gemma-4-E4B-it-qat-UD-Q4_K_XL.gguf"),
        e4b_file("gemma-4-E4B-it-qat-UD-Q2_K_XL.gguf"),
    ]));

    assert_eq!(requests, [e4b_drafter_download()]);
}

#[test]
fn installed_model_with_its_drafter_downloads_nothing() {
    let mut pane = ModelsPane::new();

    let requests = pane.on_event(HubEvent::Installed(vec![
        e4b_file("gemma-4-E4B-it-qat-UD-Q4_K_XL.gguf"),
        e4b_file("mtp-gemma-4-E4B-it.gguf"),
    ]));

    assert_eq!(requests, []);
}

#[test]
fn missing_drafter_downloads_only_one_time_while_typealike_runs() {
    let mut pane = ModelsPane::new();
    let installed = vec![e4b_file("gemma-4-E4B-it-qat-UD-Q4_K_XL.gguf")];
    pane.on_event(HubEvent::Installed(installed.clone()));

    let requests = pane.on_event(HubEvent::Installed(installed));

    assert_eq!(requests, []);
}

#[test]
fn model_that_downloads_now_gets_its_drafter_with_its_download() {
    let model = e4b_file("gemma-4-E4B-it-qat-UD-Q4_K_XL.gguf");
    let mut pane = ModelsPane::new();
    pane.on_action(ModelsAction::Download(model.clone()));

    let requests = pane.on_event(HubEvent::Installed(vec![model]));

    assert_eq!(requests, []);
}

#[test]
fn installed_list_forgets_files_deleted_elsewhere() {
    let mut pane = installed("a.gguf", 100);

    pane.on_event(HubEvent::Installed(Vec::new()));

    assert_eq!(downloaded(&pane), None);
}

#[test]
fn installed_list_keeps_running_download() {
    let mut pane = downloading("a.gguf", 100);

    pane.on_event(HubEvent::Installed(vec![sized("a.gguf", 40)]));

    assert!(matches!(
        downloaded_row(&pane).accessory,
        Accessory::Downloading { .. }
    ));
}

#[test]
fn installed_list_replaces_failed_download() {
    let mut pane = downloading("a.gguf", 100);
    pane.on_event(HubEvent::DownloadFinished {
        file: file("a.gguf"),
        result: Err(HubError::Offline),
    });

    pane.on_event(HubEvent::Installed(vec![sized("a.gguf", 100)]));

    assert!(matches!(
        downloaded_row(&pane).accessory,
        Accessory::Installed { .. }
    ));
}

#[test]
fn search_action_requests_trimmed_query() {
    let mut pane = ModelsPane::new();

    let request = pane.on_action(ModelsAction::Search("  qwen ".to_owned()));

    assert_eq!(
        request,
        Some(HubRequest::Search {
            query: "qwen".to_owned()
        })
    );
}

#[test]
fn running_search_replaces_suggestions_with_loading_results() {
    let mut pane = ModelsPane::new();

    pane.on_action(ModelsAction::Search("qwen".to_owned()));

    let shown = browse(&pane);
    assert_eq!(
        (shown.heading, shown.rows),
        (
            Some("Results for “qwen”".to_owned()),
            vec![Row::Loading("Searching Hugging Face…".to_owned())]
        )
    );
}

#[test]
fn blank_search_returns_to_suggestions() {
    let mut pane = searched("qwen", vec![repo(REPO, 1, false)]);

    let request = pane.on_action(ModelsAction::Search(" ".to_owned()));

    assert_eq!(
        (request, browse(&pane).heading),
        (None, Some("Recommended models".to_owned()))
    );
}

#[test]
fn search_result_shows_repo_owner_and_downloads() {
    let pane = searched("qwen", vec![repo(REPO, 1_234_567, false)]);

    let rows = browse_rows(&pane);

    assert_eq!(
        rows,
        [Item {
            title: "Model-GGUF".to_owned(),
            subtitle: "By owner".to_owned(),
            detail: "1.2M downloads".to_owned(),
            accessory: Accessory::Open(button("Show files", &ModelsAction::ShowFiles(REPO.to_owned()))),
        }]
    );
}

#[test]
fn search_results_explain_their_order() {
    let shown = browse(&searched("qwen", vec![repo(REPO, 1, false)]));

    assert_eq!(
        (shown.heading, shown.footer),
        (
            Some("Results for “qwen”".to_owned()),
            Some(
                "The list shows only the models that TypeAlike can use. The models with the most downloads are at the top."
                    .to_owned()
            )
        )
    );
}

#[test]
fn download_counts_are_abbreviated() {
    let counts = [1, 999, 1_000, 4_581, 80_347, 999_950, 1_229_091, 2_000_000_000];

    let details = counts.map(|count| {
        browse_rows(&searched("q", vec![repo(REPO, count, false)]))
            .remove(0)
            .detail
    });

    assert_eq!(
        details,
        [
            "1 download",
            "999 downloads",
            "1K downloads",
            "4.6K downloads",
            "80.3K downloads",
            "1M downloads",
            "1.2M downloads",
            "2B downloads"
        ]
    );
}

#[test]
fn gated_repo_cannot_be_opened() {
    let pane = searched("gemma", vec![repo(REPO, 5, true)]);

    let row = browse_rows(&pane).remove(0);

    assert_eq!(
        (row.subtitle.as_str(), row.accessory),
        (
            "By owner · TypeAlike cannot download this model",
            Accessory::Unavailable
        )
    );
}

#[test]
fn search_without_results_says_so() {
    let pane = searched("nothing", Vec::new());

    assert_eq!(
        browse(&pane).rows,
        message(
            "No models on Hugging Face match “nothing”. Try other words.",
            None
        )
    );
}

#[test]
fn result_of_older_query_is_dropped() {
    let mut pane = ModelsPane::new();
    pane.on_action(ModelsAction::Search("old".to_owned()));
    pane.on_action(ModelsAction::Search("new".to_owned()));

    pane.on_event(HubEvent::SearchFinished {
        query: "old".to_owned(),
        result: Ok(vec![repo(REPO, 1, false)]),
    });

    assert_eq!(
        browse(&pane).rows,
        vec![Row::Loading("Searching Hugging Face…".to_owned())]
    );
}

#[test]
fn show_files_requests_listing() {
    let mut pane = searched("model", vec![repo(REPO, 1, false)]);

    let request = pane.on_action(ModelsAction::ShowFiles(REPO.to_owned()));

    assert_eq!(
        request,
        Some(HubRequest::ListFiles {
            repo: REPO.to_owned()
        })
    );
}

#[test]
fn opened_repo_takes_over_the_browse_list() {
    let shown = browse(&opening_repo());

    assert_eq!(
        shown,
        Section {
            heading: Some(REPO.to_owned()),
            back: Some(button("Back to results", &ModelsAction::BackToResults)),
            rows: vec![Row::Loading("Getting the list of files…".to_owned())],
            footer: Some(
                "Each file is the same model in a different size. A smaller file runs faster, but its suggestions are wrong more often. If you are not sure, select a Q4_K_M file.".to_owned()
            ),
        }
    );
}

#[test]
fn show_files_without_results_is_ignored() {
    let mut pane = ModelsPane::new();
    pane.on_action(ModelsAction::Search("model".to_owned()));

    let request = pane.on_action(ModelsAction::ShowFiles(REPO.to_owned()));

    assert_eq!(request, None);
}

#[test]
fn listed_file_offers_download_with_size() {
    let pane = browsing(vec![sized("Model-Q4_K_M.gguf", 2_000_000)]);

    assert_eq!(
        browse_rows(&pane),
        [Item {
            title: "Model-Q4_K_M".to_owned(),
            subtitle: String::new(),
            detail: "2 MB".to_owned(),
            accessory: Accessory::Download(button(
                "Download",
                &ModelsAction::Download(sized("Model-Q4_K_M.gguf", 2_000_000))
            )),
        }]
    );
}

#[test]
fn listed_files_keep_single_file_language_models_smallest_first() {
    let pane = browsing(vec![
        sized("Model-Q8_0.gguf", 8),
        sized("README.md", 1),
        sized("mmproj-Model-F16.gguf", 2),
        sized("mtp-Model-Q4_0.gguf", 2),
        sized("Model-Q4_K_M.gguf", 4),
        sized("Model-F16-00001-of-00002.gguf", 3),
    ]);

    assert_eq!(titles(browse_rows(&pane)), ["Model-Q4_K_M", "Model-Q8_0"]);
}

#[test]
fn name_resembling_split_part_is_kept() {
    let pane = browsing(vec![sized("Best-of-Breed-Q4.gguf", 1)]);

    assert_eq!(browse_rows(&pane).len(), 1);
}

#[test]
fn repo_without_usable_files_says_so() {
    let pane = browsing(vec![sized("README.md", 1)]);

    assert_eq!(
        browse(&pane).rows,
        message("This model has no files that TypeAlike can use.", None)
    );
}

#[test]
fn failed_listing_offers_retry() {
    let mut pane = opening_repo();

    pane.on_event(HubEvent::FilesListed {
        repo: REPO.to_owned(),
        result: Err(HubError::NotFound),
    });

    assert_eq!(
        browse(&pane).rows,
        message(
            "Hugging Face cannot find this model. Search for the model again.",
            Some(button("Try again", &ModelsAction::ShowFiles(REPO.to_owned())))
        )
    );
}

#[test]
fn retried_listing_loads_again() {
    let mut pane = opening_repo();
    pane.on_event(HubEvent::FilesListed {
        repo: REPO.to_owned(),
        result: Err(HubError::Offline),
    });

    let request = pane.on_action(ModelsAction::ShowFiles(REPO.to_owned()));

    assert_eq!(
        (request, browse(&pane).rows),
        (
            Some(HubRequest::ListFiles {
                repo: REPO.to_owned()
            }),
            vec![Row::Loading("Getting the list of files…".to_owned())]
        )
    );
}

#[test]
fn listing_of_other_repo_is_dropped() {
    let mut pane = opening_repo();

    pane.on_event(HubEvent::FilesListed {
        repo: "someone/Else".to_owned(),
        result: Ok(vec![sized("a.gguf", 1)]),
    });

    assert_eq!(
        browse(&pane).rows,
        vec![Row::Loading("Getting the list of files…".to_owned())]
    );
}

#[test]
fn back_returns_to_results() {
    let mut pane = browsing(vec![sized("a.gguf", 1)]);

    pane.on_action(ModelsAction::BackToResults);

    let shown = browse(&pane);
    let back = shown.back.clone();
    assert_eq!(
        (back, titles(items(shown))),
        (None, vec!["Model-GGUF".to_owned()])
    );
}

#[test]
fn submitting_the_search_field_searches() {
    let pane = ModelsPane::new();
    let input = SettingsInput::Submitted {
        id: ControlId::new(SEARCH),
        text: "qwen".to_owned(),
    };

    let action = pane.action_for(&input, Backend::Cpu, &english());

    assert_eq!(action, Some(ModelsAction::Search("qwen".to_owned())));
}

#[test]
fn pressing_download_starts_download() {
    let pane = ModelsPane::new();
    let download = accessory_button(browse_rows(&pane).remove(0));

    let action = press(&pane, download);

    assert_eq!(
        action,
        Some(ModelsAction::Download(SUGGESTED_MODELS[0].sized_file()))
    );
}

#[test]
fn pressing_cancel_cancels_the_download() {
    let pane = downloading("a.gguf", 100);
    let cancel = accessory_button(downloaded_row(&pane));

    let action = press(&pane, cancel);

    assert_eq!(action, Some(ModelsAction::Cancel(file("a.gguf"))));
}

#[test]
fn pressing_delete_deletes_the_file() {
    let pane = installed("a.gguf", 100);
    let delete = accessory_button(downloaded_row(&pane));

    let action = press(&pane, delete);

    assert_eq!(action, Some(ModelsAction::Delete(file("a.gguf"))));
}

#[test]
fn pressing_show_files_opens_the_repo() {
    let pane = searched("qwen", vec![repo(REPO, 1, false)]);
    let show_files = accessory_button(browse_rows(&pane).remove(0));

    let action = press(&pane, show_files);

    assert_eq!(action, Some(ModelsAction::ShowFiles(REPO.to_owned())));
}

#[test]
fn pressing_back_returns_to_results() {
    let pane = browsing(vec![sized("a.gguf", 1)]);
    let back = browse(&pane).back.expect("the files list goes back");

    let action = press(&pane, back);

    assert_eq!(action, Some(ModelsAction::BackToResults));
}

#[test]
fn pressing_retry_after_a_failed_search_searches_again() {
    let pane = failed_search(HubError::Offline);
    let retry = retry_button(browse(&pane));

    let action = press(&pane, retry);

    assert_eq!(action, Some(ModelsAction::Search("x".to_owned())));
}

#[test]
fn pressing_a_button_that_the_pane_does_not_show_does_nothing() {
    let pane = ModelsPane::new();

    let action = press(&pane, button("Delete", &ModelsAction::Delete(file("a.gguf"))));

    assert_eq!(action, None);
}

#[test]
fn pane_in_each_state_follows_the_writing_rules() {
    let panes = [
        downloading("model-Q4_K_M.gguf", 100),
        installed("model-Q4_K_M.gguf", 100),
        searched("model", vec![repo(REPO, 10, true)]),
        searched("model", Vec::new()),
        opening_repo(),
        browsing(vec![sized("model-Q4_K_M.gguf", 100)]),
        browsing(Vec::new()),
    ];

    let texts: Vec<_> = panes
        .into_iter()
        .flat_map(|pane| [page_of(&pane).texts(), page_of(&showing_search(pane)).texts()])
        .flatten()
        .collect();

    assert_eq!(writing_rule_breaks(&texts), Vec::<String>::new());
}

#[test]
fn every_failed_search_follows_the_writing_rules() {
    let errors = [
        HubError::Offline,
        HubError::AccessDenied,
        HubError::NotFound,
        HubError::Server,
        HubError::InvalidResponse,
        HubError::Storage,
        HubError::Canceled,
    ];

    let texts: Vec<_> = errors
        .into_iter()
        .flat_map(|error| page_of(&showing_search(failed_search(error))).texts())
        .collect();

    assert_eq!(writing_rule_breaks(&texts), Vec::<String>::new());
}

#[test]
fn model_download_gives_the_progress_of_the_first_running_download() {
    let mut pane = downloading("b.gguf", 100);
    pane.on_action(ModelsAction::Download(sized("a.gguf", 2_000_000)));

    pane.on_event(HubEvent::DownloadProgress {
        file: file("a.gguf"),
        received: ByteSize(500_000),
    });

    assert_eq!(pane.model_download(), Some(ModelDownload::Running(Permille(250))));
}

#[test]
fn model_download_fails_after_a_failed_download_without_a_model() {
    let mut pane = downloading("a.gguf", 100);

    pane.on_event(HubEvent::DownloadFinished {
        file: file("a.gguf"),
        result: Err(HubError::Offline),
    });

    assert_eq!(pane.model_download(), Some(ModelDownload::Failed));
}

#[test]
fn model_download_is_none_after_a_failed_download_beside_a_downloaded_model() {
    let mut pane = installed("a.gguf", 100);
    pane.on_action(ModelsAction::Download(sized("b.gguf", 100)));

    pane.on_event(HubEvent::DownloadFinished {
        file: file("b.gguf"),
        result: Err(HubError::Offline),
    });

    assert_eq!(pane.model_download(), None);
}

#[test]
fn model_download_is_none_after_a_cancel() {
    let mut pane = downloading("a.gguf", 100);

    pane.on_action(ModelsAction::Cancel(file("a.gguf")));

    assert_eq!(pane.model_download(), None);
}
