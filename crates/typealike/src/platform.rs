//! Selects the platform layer that runs TypeAlike on this OS.

#[cfg(target_os = "macos")]
mod macos_licenses;
#[cfg(target_os = "windows")]
mod windows_licenses;

/// The folder of the settings, the earlier writing, the models and the suggestion log.
#[cfg(target_os = "windows")]
pub(crate) fn data_dir() -> anyhow::Result<std::path::PathBuf> {
    use anyhow::Context as _;
    let local_app_data = std::env::var_os("LOCALAPPDATA").context("no local app data directory")?;
    Ok(std::path::PathBuf::from(local_app_data).join("TypeAlike"))
}

/// Runs the app of `build` with this OS's tray, hooks, overlay and settings window until the user
/// quits.
#[cfg(target_os = "windows")]
pub(crate) fn run(build: typealike_core::release::Build) -> anyhow::Result<()> {
    use anyhow::Context as _;
    use typealike_core::settings::{Settings, Setup, WriterNotes};
    let data_dir = data_dir()?;
    let models_dir = data_dir.join("Models");
    let first_start = Settings {
        backend: typealike_llm::DEFAULT_BACKEND,
        writer_name: typealike_windows::account_name(),
        writer_notes: WriterNotes::default_for(typealike_windows::ui_language()),
        setup: Setup::Needed,
        ..Settings::default()
    };
    let mut settings_file =
        typealike_settings::SettingsFile::new(data_dir.join("settings.json"), first_start);
    let settings = settings_file.load();
    let program = std::env::current_exe().context("no path to the running program")?;
    let hub = typealike_models::HuggingFace::new(models_dir.clone());
    let runner = typealike_llm::LlamaCpp::new(
        move |file| typealike_models::stored_path(&models_dir, file),
        typealike_windows::cpu_cores(),
    );
    let services = typealike_core::controller::Services {
        hub: Box::new(hub),
        runner: Box::new(runner),
        settings_store: Box::new(settings_file),
        autostart: Box::new(typealike_windows::StartupEntry::new(&program)),
        history: Box::new(typealike_history::HistoryFile::new(
            data_dir.join("history.bin"),
            Box::new(typealike_windows::ProtectedKeyFile::new(
                data_dir.join("history.key"),
            )),
        )),
        os_dictionaries: Box::new(typealike_windows::WindowsDictionaries),
        dictionary_hub: Some(Box::new(typealike_dictionaries::HunspellDictionaries::new(
            data_dir.join("Dictionaries"),
        ))),
        releases: Box::new(typealike_releases::GitHubReleases::new(installer_suffix())),
        libraries: windows_licenses::LIBRARIES,
        build,
    };
    typealike_windows::run(settings, services).context("typealike stopped unexpectedly")
}

/// The end of the name of the installer of the release with the GPU backends of this build.
#[cfg(target_os = "windows")]
const fn installer_suffix() -> &'static str {
    if cfg!(feature = "cuda") {
        "-windows-x64-cuda-setup.exe"
    } else {
        "-windows-x64-vulkan-setup.exe"
    }
}

/// Runs the OCR helper process instead of the app when the program started with its flag, and
/// gives its result.
#[cfg(target_os = "macos")]
pub(crate) fn run_helper() -> Option<anyhow::Result<()>> {
    use anyhow::Context as _;
    let is_helper = std::env::args_os()
        .nth(1)
        .is_some_and(|flag| flag == typealike_macos::OCR_HELPER_FLAG);
    is_helper.then(|| typealike_macos::run_ocr_helper().context("the OCR helper stopped"))
}

/// Gives nothing: TypeAlike starts no helper process on this OS.
#[cfg(not(target_os = "macos"))]
pub(crate) fn run_helper() -> Option<anyhow::Result<()>> {
    None
}

/// The folder of the settings, the earlier writing, the models and the suggestion log.
#[cfg(target_os = "macos")]
pub(crate) fn data_dir() -> anyhow::Result<std::path::PathBuf> {
    use anyhow::Context as _;
    const DATA_DIR: &str = "Library/Application Support/TypeAlike";
    Ok(std::env::home_dir().context("no home directory")?.join(DATA_DIR))
}

/// Runs the app of `build` with this OS's menu bar extra, event tap, overlay and settings window
/// until the user quits.
#[cfg(target_os = "macos")]
pub(crate) fn run(build: typealike_core::release::Build) -> anyhow::Result<()> {
    use anyhow::Context as _;
    use typealike_core::settings::{Settings, Setup, WriterNotes};
    const LAUNCH_AGENTS_DIR: &str = "Library/LaunchAgents";
    let home_dir = std::env::home_dir().context("no home directory")?;
    let data_dir = data_dir()?;
    let models_dir = data_dir.join("Models");
    let first_start = Settings {
        writer_name: typealike_macos::account_name(),
        writer_notes: WriterNotes::default_for(typealike_macos::ui_language()),
        setup: Setup::Needed,
        ..Settings::default()
    };
    let mut settings_file =
        typealike_settings::SettingsFile::new(data_dir.join("settings.json"), first_start);
    let settings = settings_file.load();
    let program = std::env::current_exe().context("no path to the running program")?;
    let launch_agent = typealike_macos::LaunchAgent::new(&home_dir.join(LAUNCH_AGENTS_DIR), &program);
    launch_agent.update_older_agent();
    let hub = typealike_models::HuggingFace::new(models_dir.clone());
    let runner =
        typealike_llm::LlamaCpp::new(move |file| typealike_models::stored_path(&models_dir, file), None);
    let services = typealike_core::controller::Services {
        hub: Box::new(hub),
        runner: Box::new(runner),
        settings_store: Box::new(settings_file),
        autostart: Box::new(launch_agent),
        history: Box::new(typealike_history::HistoryFile::new(
            data_dir.join("history.bin"),
            Box::new(typealike_macos::Keychain),
        )),
        os_dictionaries: Box::new(typealike_macos::MacDictionaries),
        dictionary_hub: None,
        releases: Box::new(typealike_releases::GitHubReleases::new("-macos-arm64.dmg")),
        libraries: macos_licenses::LIBRARIES,
        build,
    };
    typealike_macos::run(settings, services).context("typealike stopped unexpectedly")
}

/// Fails: TypeAlike keeps no data on this OS yet.
#[cfg(all(
    feature = "suggestion-log",
    not(any(target_os = "windows", target_os = "macos"))
))]
pub(crate) fn data_dir() -> anyhow::Result<std::path::PathBuf> {
    anyhow::bail!("typealike does not support this operating system yet")
}

/// Fails: no platform layer exists for this OS yet.
#[cfg(not(any(target_os = "windows", target_os = "macos")))]
pub(crate) fn run(_build: typealike_core::release::Build) -> anyhow::Result<()> {
    anyhow::bail!("typealike does not support this operating system yet")
}
