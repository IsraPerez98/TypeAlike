//! Sends the logs of a development build to the terminal and to a file in the temp folder. A
//! release build writes no log. A build with the `suggestion-log` feature also sends the records of
//! the suggestion log to their own file.

use std::fs::{self, File, OpenOptions};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::{env, io, panic};

use tracing::Subscriber;
use tracing_subscriber::Layer;
use tracing_subscriber::filter::{LevelFilter, Targets};
use tracing_subscriber::fmt::{self, MakeWriter};
use tracing_subscriber::layer::SubscriberExt as _;
use tracing_subscriber::registry::LookupSpan;
use tracing_subscriber::util::SubscriberInitExt as _;
use typealike_core::release::Build;
use typealike_core::{SUGGESTION_LOG_TARGET, SuggestionLog};

/// The environment variable that sets the log levels, for example `debug` or
/// `info,typealike_llm=debug,llama-cpp-2=warn`.
const LEVELS_VARIABLE: &str = "TYPEALIKE_LOG";
/// The levels without `TYPEALIKE_LOG`. llama.cpp writes many info lines for each model load, so
/// only its warnings and errors go to the log.
const DEFAULT_LEVELS: &str = "info,llama-cpp-2=warn";
const LOG_FILE: &str = "TypeAlike.log";
const PREVIOUS_LOG_FILE: &str = "TypeAlike.previous.log";
/// The size above which a start moves the log to the previous log, so the log does not grow
/// without end.
const MAX_LOG_BYTES: u64 = 10 * 1024 * 1024;

/// Starts the logs of a run of `build`. A development build sends the logs to the terminal and
/// appends them to `TypeAlike.log` in the temp folder ([`MainLog`]). A panic also goes to these
/// logs, and their first line shows the `build`. A release build writes no log at all. With the
/// `suggestion-log` feature, a build also appends the records of the suggestion log to
/// `suggestions.jsonl` in the data folder, when that file exists.
pub(crate) fn start(build: Build) {
    let main_log = MainLog::of_build(build, &env::temp_dir(), env::var(LEVELS_VARIABLE).ok());
    let subscriber = tracing_subscriber::registry().with(main_log.as_ref().map(|log| log.layer(io::stdout)));
    #[cfg(feature = "suggestion-log")]
    let (subscriber, suggestion_log) = {
        let layer = suggestion_log::layer();
        let state = if layer.is_some() {
            SuggestionLog::On
        } else {
            SuggestionLog::Off
        };
        (subscriber.with(layer), state)
    };
    #[cfg(not(feature = "suggestion-log"))]
    let suggestion_log = SuggestionLog::Off;
    suggestion_log.set_for_run();
    subscriber.init();
    let default_hook = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        tracing::error!(%info, "TypeAlike panicked");
        default_hook(info);
    }));
    if let Some(main_log) = main_log {
        main_log.log_run_start(build, suggestion_log);
    }
    #[cfg(feature = "suggestion-log")]
    if suggestion_log.is_on() {
        suggestion_log::log_start(build);
    }
}

/// The terminal and `TypeAlike.log` of a development build.
struct MainLog {
    /// The path of the log file, which the start line shows.
    path: PathBuf,
    /// The levels of `TYPEALIKE_LOG`, else [`DEFAULT_LEVELS`].
    levels: String,
    /// The levels that the terminal and the log file keep.
    targets: Targets,
    /// Why `levels` is not valid.
    filter_error: Option<String>,
    /// The log file, or why it did not open.
    file: Result<Arc<File>, String>,
}

impl MainLog {
    /// The main log of a run of `build` in `folder`, with the `levels` of `TYPEALIKE_LOG`, else
    /// [`DEFAULT_LEVELS`]. A release build writes no log at all, so it gets `None`, and it does not
    /// make or move a log file.
    fn of_build(build: Build, folder: &Path, levels: Option<String>) -> Option<Self> {
        if !build.kind.writes_log() {
            return None;
        }
        let levels = levels.unwrap_or_else(|| DEFAULT_LEVELS.to_owned());
        let (targets, filter_error) = main_targets(&levels);
        let path = folder.join(LOG_FILE);
        let file = open_log_file(&path)
            .map(Arc::new)
            .map_err(|error| error.to_string());
        Some(Self {
            path,
            levels,
            targets,
            filter_error,
            file,
        })
    }

    /// The layer that sends the logs to `terminal`, and to the log file when it opened.
    fn layer<S>(
        &self,
        terminal: impl for<'writer> MakeWriter<'writer> + Send + Sync + 'static,
    ) -> impl Layer<S>
    where
        S: Subscriber + for<'span> LookupSpan<'span>,
    {
        main_layer(
            self.targets.clone(),
            terminal,
            self.file.as_ref().ok().map(Arc::clone),
        )
    }

    /// Logs the start of the run of `build` with the state of the `suggestion_log`, then the
    /// problems of the start of this log.
    fn log_run_start(&self, build: Build, suggestion_log: SuggestionLog) {
        log_start(&self.path, build, suggestion_log);
        if let Some(error) = &self.filter_error {
            tracing::warn!(
                %error,
                levels = self.levels.as_str(),
                default = DEFAULT_LEVELS,
                "the log levels are not valid, so the log uses the default levels"
            );
        }
        if let Err(error) = &self.file {
            tracing::warn!(%error, "failed to open the log file");
        }
    }
}

/// The layer that sends the logs at `targets` to `terminal`, and to `file` without colors when the
/// log file opened.
fn main_layer<S>(
    targets: Targets,
    terminal: impl for<'writer> MakeWriter<'writer> + Send + Sync + 'static,
    file: Option<impl for<'writer> MakeWriter<'writer> + Send + Sync + 'static>,
) -> impl Layer<S>
where
    S: Subscriber + for<'span> LookupSpan<'span>,
{
    let file_layer = file.map(|file| {
        fmt::layer()
            .with_ansi(false)
            .with_writer(file)
            .with_filter(targets.clone())
    });
    fmt::layer()
        .with_writer(terminal)
        .with_filter(targets)
        .and_then(file_layer)
}

/// Logs the start of the run: the version and the commit of the `build` and its features, the
/// process, the path of the `log` file and the state of the `suggestion_log`.
fn log_start(log: &Path, build: Build, suggestion_log: SuggestionLog) {
    tracing::info!(
        version = %build.version(),
        commit = build.commit,
        process = std::process::id(),
        vulkan = cfg!(feature = "vulkan"),
        cuda = cfg!(feature = "cuda"),
        log = %log.display(),
        suggestion_log_feature = cfg!(feature = "suggestion-log"),
        suggestion_log = suggestion_log.is_on(),
        "TypeAlike started"
    );
}

/// Logs the end of the run when the event loop of the platform returns: the end of the loop, which
/// a quit from the menu or the install of an update asks for, or the error of the `run`. A crash
/// or a kill of the process logs no such line.
pub(crate) fn log_quit(run: &anyhow::Result<()>) {
    match run {
        Ok(()) => tracing::info!(
            process = std::process::id(),
            reason = "the event loop ended",
            "TypeAlike quits"
        ),
        Err(error) => tracing::error!(
            process = std::process::id(),
            reason = %format_args!("{error:#}"),
            "TypeAlike quits"
        ),
    }
}

/// The levels of the terminal and of `TypeAlike.log` from `levels`, else [`DEFAULT_LEVELS`], and
/// why `levels` is not valid. They never take the records of the suggestion log, which hold what
/// the user wrote, also when `levels` names their target.
fn main_targets(levels: &str) -> (Targets, Option<String>) {
    let (targets, error) = match levels.parse::<Targets>() {
        Ok(targets) => (targets, None),
        Err(error) => (
            DEFAULT_LEVELS.parse().expect("the default levels are valid"),
            Some(error.to_string()),
        ),
    };
    (
        targets.with_target(SUGGESTION_LOG_TARGET, LevelFilter::OFF),
        error,
    )
}

/// Opens the log at `path` to append to it, so a start after a crash keeps the log of the crash.
/// A log above `MAX_LOG_BYTES` first replaces the previous log. When that move fails, the run
/// appends to the large log.
fn open_log_file(path: &Path) -> io::Result<File> {
    if fs::metadata(path).is_ok_and(|metadata| metadata.len() > MAX_LOG_BYTES) {
        // Another run can move the log first, and a log in the large file is better than none.
        let _ = fs::rename(path, path.with_file_name(PREVIOUS_LOG_FILE));
    }
    OpenOptions::new().create(true).append(true).open(path)
}

/// The suggestion log: `suggestions.jsonl` in the data folder, one JSON object for each record.
#[cfg(feature = "suggestion-log")]
mod suggestion_log {
    use std::fs::{File, OpenOptions};
    use std::path::Path;

    use tracing::Subscriber;
    use tracing_subscriber::Layer;
    use tracing_subscriber::filter::{LevelFilter, Targets};
    use tracing_subscriber::fmt;
    use tracing_subscriber::registry::LookupSpan;
    use typealike_core::SUGGESTION_LOG_TARGET;
    use typealike_core::release::Build;

    const FILE: &str = "suggestions.jsonl";

    /// Writes the start of the run of `build` to the suggestion log, as the main log does: the
    /// version and the commit of the build, the process and the GPU features. A build that writes
    /// no main log, such as a logging disk image, also gets it.
    pub(super) fn log_start(build: Build) {
        tracing::info!(
            target: SUGGESTION_LOG_TARGET,
            version = %build.version(),
            commit = build.commit,
            process = std::process::id(),
            vulkan = cfg!(feature = "vulkan"),
            cuda = cfg!(feature = "cuda"),
            suggestion_log = true,
            "TypeAlike started"
        );
    }

    /// The layer that appends the records of the suggestion log to its file, or `None` when the
    /// file does not exist in the data folder: the user makes the file to start the log, and
    /// deletes it to stop the log. TypeAlike looks for the file only when it starts.
    pub(super) fn layer<S>() -> Option<impl Layer<S>>
    where
        S: Subscriber + for<'span> LookupSpan<'span>,
    {
        let data_dir = crate::platform::data_dir().ok()?;
        open(&data_dir.join(FILE)).map(json_layer)
    }

    /// Writes each record of the suggestion log to `file` as one line of JSON, with its fields at
    /// the top level and the fields of its span, such as the number of its completion, in `span`.
    fn json_layer<S>(file: File) -> impl Layer<S>
    where
        S: Subscriber + for<'span> LookupSpan<'span>,
    {
        fmt::layer()
            .json()
            .flatten_event(true)
            .with_current_span(true)
            .with_span_list(false)
            .with_writer(file)
            .with_filter(Targets::new().with_target(SUGGESTION_LOG_TARGET, LevelFilter::TRACE))
    }

    /// Opens the suggestion log at `path` to append to it, or `None` when the file does not exist.
    fn open(path: &Path) -> Option<File> {
        OpenOptions::new().append(true).open(path).ok()
    }

    #[cfg(test)]
    mod tests {
        use std::fs;
        use std::io::Write as _;

        use tracing_subscriber::layer::SubscriberExt as _;
        use typealike_core::release::BuildKind;

        use super::*;
        use crate::logging::tests::temporary_folder;
        use crate::logging::{LOG_FILE, main_targets};

        /// Runs `log` with the main log and the suggestion log in a new folder, and returns the
        /// lines of each.
        fn logged_lines(name: &str, log: impl FnOnce()) -> (String, String) {
            let folder = temporary_folder(name);
            let [main_path, suggestion_path] = [LOG_FILE, FILE].map(|file| folder.join(file));
            let [main_file, suggestion_file] =
                [&main_path, &suggestion_path].map(|path| File::create(path).expect("temp dir is writable"));
            let subscriber = tracing_subscriber::registry()
                .with(
                    fmt::layer()
                        .with_writer(main_file)
                        .with_filter(main_targets("trace").0),
                )
                .with(json_layer(suggestion_file));

            tracing::subscriber::with_default(subscriber, log);
            let [main_log, suggestion_log] =
                [&main_path, &suggestion_path].map(|path| fs::read_to_string(path).unwrap_or_default());

            fs::remove_dir_all(&folder).ok();
            (main_log, suggestion_log)
        }

        #[test]
        fn record_goes_to_the_suggestion_log_as_one_json_line_and_not_to_the_main_log() {
            let (main_log, suggestion_log) = logged_lines("suggestion-json", || {
                tracing::info!(target: SUGGESTION_LOG_TARGET, text = "Dear\nSir", "showed the ghost text");
            });

            assert_eq!(
                (
                    main_log.as_str(),
                    suggestion_log.lines().count(),
                    suggestion_log.contains(r#""text":"Dear\nSir""#)
                ),
                ("", 1, true)
            );
        }

        #[test]
        fn record_names_the_completion_of_its_parent_span() {
            let (main_log, suggestion_log) = logged_lines("suggestion-span", || {
                let span = tracing::info_span!(target: SUGGESTION_LOG_TARGET, "completion", completion = 7);
                tracing::info!(target: SUGGESTION_LOG_TARGET, parent: &span, "showed the ghost text");
            });

            assert_eq!(
                (
                    main_log.as_str(),
                    suggestion_log.contains(r#""span":{"completion":7"#)
                ),
                ("", true)
            );
        }

        #[test]
        fn start_record_goes_to_the_suggestion_log_with_the_build() {
            let build = Build {
                kind: BuildKind::Release,
                commit: "1a2b3c4",
            };

            let (main_log, suggestion_log) = logged_lines("suggestion-start", || log_start(build));

            let has_fields = [
                r#""message":"TypeAlike started""#,
                r#""commit":"1a2b3c4""#,
                r#""cuda":"#,
            ]
            .map(|field| suggestion_log.contains(field));
            assert_eq!((main_log.as_str(), has_fields), ("", [true; 3]));
        }

        #[test]
        fn suggestion_log_is_off_without_its_file() {
            let folder = temporary_folder("no-suggestion-log");

            let log = open(&folder.join(FILE));

            fs::remove_dir_all(&folder).ok();
            assert!(log.is_none());
        }

        #[test]
        fn suggestion_log_appends_to_its_file() {
            let folder = temporary_folder("suggestion-log");
            let path = folder.join(FILE);
            fs::write(&path, "earlier\n").expect("temp dir is writable");

            open(&path)
                .expect("the file exists")
                .write_all(b"this run\n")
                .expect("the log is writable");
            let lines = fs::read_to_string(&path).ok();

            fs::remove_dir_all(&folder).ok();
            assert_eq!(lines.as_deref(), Some("earlier\nthis run\n"));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write as _;
    use std::sync::Mutex;

    use tracing_subscriber::layer::Identity;
    use typealike_core::release::BuildKind;

    use super::*;

    /// A log file in memory, which each writer of a subscriber shares.
    #[derive(Clone, Default)]
    struct MemoryLog(Arc<Mutex<Vec<u8>>>);

    impl MemoryLog {
        fn text(&self) -> String {
            let bytes = self.0.lock().expect("no test panics while it holds the lock");
            String::from_utf8_lossy(&bytes).into_owned()
        }
    }

    impl io::Write for MemoryLog {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.0
                .lock()
                .expect("no test panics while it holds the lock")
                .write(bytes)
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    const RELEASE_BUILD: Build = Build {
        kind: BuildKind::Release,
        commit: "1a2b3c4",
    };

    const DEVELOPMENT_BUILD: Build = Build {
        kind: BuildKind::Development,
        commit: "1a2b3c4",
    };

    /// The size of the log file at `path`, or `None` when it does not exist.
    fn size_of(path: &Path) -> Option<u64> {
        fs::metadata(path).map(|metadata| metadata.len()).ok()
    }

    #[test]
    fn release_build_creates_no_log_file() {
        let folder = temporary_folder("release");

        let log = MainLog::of_build(RELEASE_BUILD, &folder, None);
        let has_file = folder.join(LOG_FILE).exists();

        fs::remove_dir_all(&folder).ok();
        assert_eq!((log.is_none(), has_file), (true, false));
    }

    #[test]
    fn release_build_leaves_a_large_log_of_an_earlier_version() {
        let folder = temporary_folder("release-large");
        let path = folder.join(LOG_FILE);
        File::create(&path)
            .and_then(|file| file.set_len(MAX_LOG_BYTES + 1))
            .expect("temp dir is writable");

        let log = MainLog::of_build(RELEASE_BUILD, &folder, None);
        let sizes = [path.clone(), folder.join(PREVIOUS_LOG_FILE)].map(|file| size_of(&file));

        fs::remove_dir_all(&folder).ok();
        assert_eq!((log.is_none(), sizes), (true, [Some(MAX_LOG_BYTES + 1), None]));
    }

    #[test]
    fn development_build_writes_the_start_line_to_its_log_file() {
        let folder = temporary_folder("development");
        let log = MainLog::of_build(DEVELOPMENT_BUILD, &folder, None).expect("a development build has a log");
        let subscriber = tracing_subscriber::registry().with(log.layer(io::sink));

        tracing::subscriber::with_default(subscriber, || {
            log.log_run_start(DEVELOPMENT_BUILD, SuggestionLog::Off);
        });
        let lines = fs::read_to_string(folder.join(LOG_FILE)).unwrap_or_default();

        fs::remove_dir_all(&folder).ok();
        assert!(lines.contains("TypeAlike started"));
    }

    /// The lines that the start of a run of `build` writes to the log file, when the suggestion log
    /// has no file.
    fn start_lines(build: Build) -> String {
        let file = MemoryLog::default();
        let writer = file.clone();
        let subscriber = tracing_subscriber::registry()
            .with(main_layer(
                main_targets(DEFAULT_LEVELS).0,
                io::sink,
                Some(move || writer.clone()),
            ))
            .with(None::<Identity>);

        tracing::subscriber::with_default(subscriber, || {
            log_start(Path::new(LOG_FILE), build, SuggestionLog::Off);
        });
        file.text()
    }

    /// The lines that the end of a run with `run` writes to the log file.
    fn quit_lines(run: &anyhow::Result<()>) -> String {
        let file = MemoryLog::default();
        let writer = file.clone();
        let subscriber = tracing_subscriber::registry().with(main_layer(
            main_targets(DEFAULT_LEVELS).0,
            io::sink,
            Some(move || writer.clone()),
        ));

        tracing::subscriber::with_default(subscriber, || log_quit(run));
        file.text()
    }

    #[test]
    fn end_of_the_event_loop_logs_a_quit_with_its_reason() {
        let process = format!("process={}", std::process::id());

        let lines = quit_lines(&Ok(()));

        let has_parts = ["TypeAlike quits", "reason=", process.as_str()].map(|part| lines.contains(part));

        assert_eq!(has_parts, [true; 3]);
    }

    #[test]
    fn error_of_the_run_logs_a_quit_with_the_error() {
        let run = Err(anyhow::anyhow!("no tray icon").context("typealike stopped unexpectedly"));

        let lines = quit_lines(&run);

        let has_parts = ["TypeAlike quits", "typealike stopped unexpectedly: no tray icon"]
            .map(|part| lines.contains(part));
        assert_eq!(has_parts, [true; 2]);
    }

    #[test]
    fn start_line_reaches_the_log_file_when_the_suggestion_log_has_no_file() {
        let lines = start_lines(DEVELOPMENT_BUILD);

        assert!(lines.contains("TypeAlike started"));
    }

    #[test]
    fn start_line_names_the_commit_and_the_suggestion_log_feature() {
        let lines = start_lines(DEVELOPMENT_BUILD);

        let has_fields = ["commit=", "1a2b3c4", "suggestion_log_feature="].map(|field| lines.contains(field));

        assert_eq!(has_fields, [true; 3]);
    }

    #[test]
    fn start_line_of_a_development_build_shows_its_development_version() {
        let lines = start_lines(DEVELOPMENT_BUILD);

        assert!(lines.contains(&format!("{}-dev+1a2b3c4", env!("CARGO_PKG_VERSION"))));
    }

    pub(super) fn temporary_folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("typealike-logging-{}-{name}", std::process::id()));
        fs::create_dir_all(&folder).expect("temp dir is writable");
        folder
    }

    #[test]
    fn main_log_leaves_out_the_suggestion_log_at_each_level() {
        let levels = [
            "trace",
            "typealike=trace",
            "typealike_suggestions=trace",
            "trace,typealike_suggestions=trace",
        ];

        let is_enabled = levels.map(|levels| {
            main_targets(levels)
                .0
                .would_enable(SUGGESTION_LOG_TARGET, &tracing::Level::ERROR)
        });

        assert_eq!(is_enabled, [false; 4]);
    }

    #[test]
    fn default_levels_keep_only_the_warnings_of_llama_cpp() {
        let lines = [
            ("typealike", tracing::Level::INFO),
            ("llama-cpp-2", tracing::Level::INFO),
            ("llama-cpp-2", tracing::Level::WARN),
        ];

        let targets = main_targets(DEFAULT_LEVELS).0;
        let is_enabled = lines.map(|(target, level)| targets.would_enable(target, &level));

        assert_eq!(is_enabled, [true, false, true]);
    }

    #[test]
    fn levels_that_are_not_valid_give_the_default_levels() {
        let (targets, error) = main_targets("typealike=loud");

        let is_enabled = [
            targets.would_enable("typealike", &tracing::Level::INFO),
            targets.would_enable("llama-cpp-2", &tracing::Level::INFO),
        ];

        assert_eq!((is_enabled, error.is_some()), ([true, false], true));
    }

    #[test]
    fn small_log_keeps_the_lines_of_the_earlier_run() {
        let folder = temporary_folder("small");
        let path = folder.join(LOG_FILE);
        fs::write(&path, "earlier run\n").expect("temp dir is writable");

        open_log_file(&path)
            .and_then(|mut file| file.write_all(b"this run\n"))
            .expect("the log opens");
        let lines = fs::read_to_string(&path).ok();

        fs::remove_dir_all(&folder).ok();
        assert_eq!(lines.as_deref(), Some("earlier run\nthis run\n"));
    }

    #[test]
    fn large_log_moves_to_the_previous_log() {
        let folder = temporary_folder("large");
        let path = folder.join(LOG_FILE);
        File::create(&path)
            .and_then(|file| file.set_len(MAX_LOG_BYTES + 1))
            .expect("temp dir is writable");

        open_log_file(&path).expect("the log opens");
        let sizes = [path.clone(), folder.join(PREVIOUS_LOG_FILE)]
            .map(|file| fs::metadata(file).map(|metadata| metadata.len()).ok());

        fs::remove_dir_all(&folder).ok();
        assert_eq!(sizes, [Some(0), Some(MAX_LOG_BYTES + 1)]);
    }

    #[test]
    fn large_log_opens_when_the_move_to_the_previous_log_fails() {
        let folder = temporary_folder("blocked");
        let path = folder.join(LOG_FILE);
        File::create(&path)
            .and_then(|file| file.set_len(MAX_LOG_BYTES + 1))
            .expect("temp dir is writable");
        fs::create_dir(folder.join(PREVIOUS_LOG_FILE)).expect("temp dir is writable");

        let opened = open_log_file(&path).map(drop).map_err(|error| error.kind());

        fs::remove_dir_all(&folder).ok();
        assert_eq!(opened, Ok(()));
    }
}
