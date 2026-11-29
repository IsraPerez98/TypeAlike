# TypeAlike

TypeAlike gives system-wide inline autocomplete: ghost text at the caret in any app, and Tab accepts it. Rust, Windows first, also macOS. Inspired by Cotypist (https://cotypist.app/) and Cotabby (https://github.com/FuJacob/cotabby).

## Commands

- `cargo run`: the app (default member `crates/typealike`, bin `TypeAlike`).
- `cargo run --features playground`: the settings window then shows the Playground pane last, where a developer tries the suggestion model. A release build has no Playground pane (`PlaygroundPage::of_build`).
- One test: `cargo test -p typealike_core NAME`.
- Before each commit, run the CI checks. All must pass:
  - `cargo fmt --all --check`
  - `cargo clippy --workspace --all-targets` (`RUSTFLAGS=-D warnings`)
  - `cargo test --workspace`
  - `cargo doc --workspace --no-deps` (`RUSTDOCFLAGS=-D warnings`)
- To measure a change to the suggestions, or the first-key time after a model load, use the `prompt-eval` skill.
- After a change of the dependencies, run `python3 packaging/build_licenses.py`. It writes the third-party software of the About pane, and CI fails when the files are old.

## Build gotchas

- GPU backends (Windows, opt-in): `cargo run --features vulkan,cuda`. The default build runs models on the CPU only.
  - `vulkan` needs the Vulkan SDK (`VULKAN_SDK`).
  - `cuda` needs the CUDA Toolkit, and the CUDA DLLs on `PATH` at run time.
- Local build settings go in `.cargo/config.local.toml` (gitignored, loaded by `.cargo/config.toml`). Copy `.cargo/config.local.example.toml` to start. It sets:
  - the Ninja generator (the Visual Studio generator finds no CUDA toolset)
  - `CUDACXX`
  - a short target folder (the Vulkan shader build goes past `MAX_PATH`)
  - `CMAKE_CUDA_ARCHITECTURES` for the local GPU only (much faster CUDA build)
  - the delay load of cuBLAS in `ggml-cuda.dll` (`CMAKE_MODULE_LINKER_FLAGS`, `docs/llm.md`). With it, a program that does not find cuBLAS stops at the first cuBLAS call. Without it, llama.cpp skips the CUDA backend.
  - the development mark (`TYPEALIKE_DEVELOPMENT_BUILD = "1"`). A local build then shows its version as `X.Y.Z-dev+<commit>`, never installs a release by itself and writes the log. Without the mark, a local build writes no log, and a local installer makes a copy that a newer release replaces.
- CMake configures llama.cpp only once. After a change in `[env]` or a failed CMake step, run `cargo clean -p llama-cpp-sys-2`.
- The llama.cpp build needs CMake and libclang. It does not use OpenSSL (`.cargo/config.toml`), because llama-common.dll then needs OpenSSL DLLs that Windows does not have.
- Windows settings window: WinUI 3 through `windows-reactor`, a git dependency on windows-rs `master` at a fixed commit (the release 0.100.0 has no `AppProxy` and no public `App::run_with`).
  - It is framework-dependent: running TypeAlike needs the Windows App Runtime 2 installed, and Windows 11 (windows-reactor finds the runtime with `AddPackageDependency`).
  - The `self-contained` feature (`windows-reactor-setup` in `build.rs`) copies the runtime next to the program instead. It adds about 30 MB, and the Windows installers use it.
  - The `self-contained` build delay-loads `api-ms-win-appmodel-runtime-l1-1-5.dll`, so it also starts on Windows 10. Without the delay-load, Windows 10 stops it at load ("entry point AddPackageDependency not found").
- macOS: TypeAlike needs Accessibility access. With `cargo run` from a terminal, grant it to the terminal app. The OCR also needs Screen & System Audio Recording, which `cargo run` also takes from the terminal app.
- Each program that loads a model calls `disable_metal_residency_sets` at the start of its `main` (the bin, `prompt_eval`, `first_key`). The reason is in `docs/llm.md`.

## Release

- Push a tag `vX.Y.Z` equal to the workspace version.
- `.github/workflows/release.yml` builds `TypeAlike-X.Y.Z-macos-arm64.dmg` (self-signed certificate, no notarization) and two Windows installers, then makes a draft release.
  - The macOS job of a tag runs in the `release` environment: only `v*` tags, after the approval of the owner. Its secrets `MACOS_SIGNING_P12` (base64) and `MACOS_SIGNING_P12_PASSWORD` hold the certificate.
  - Never change the certificate (`release_certificate` in `build-dmg.sh`). macOS keeps the permissions of the app only while each release has the same certificate. A manual run and a local `build-dmg.sh` use an ad-hoc signature.
  - Each action in the workflows is pinned to a commit. The repository allows only actions of GitHub and `Swatinem/rust-cache`.
  - `-windows-x64-vulkan-setup.exe` has Vulkan.
  - `-windows-x64-cuda-setup.exe` has Vulkan and CUDA with the CUDA runtime and cuBLAS DLLs.
- A manual run (`workflow_dispatch`) builds only the workflow artifacts.
- Keep the names of the release files. An installed copy updates itself with the file whose name ends with its suffix (`GitHubReleases::new` in `platform.rs`), and it needs the SHA-256 `digest` that GitHub gives each file.
- The scripts are in `packaging/`: `macos/build-dmg.sh` (app bundle from `Info.plist`, disk image), `windows/stage.ps1` (the files from the release folder with `TypeAlike.exe` as the only program, the Visual C++ runtime, the CUDA runtime, cuBLAS, then a check that Windows or the folder has each DLL that the built files load) and `windows/TypeAlike.iss` (Inno Setup, current user only, `%LOCALAPPDATA%\Programs\TypeAlike`).
  - `stage.ps1` skips any other program of the release folder with a warning, and stops when the installer folder has one. An old local release folder can keep `GhostType.exe`, the program from before the rename of the app. The installer removes that program from an older install.
- `release.yml` pins MSVC 14.44, CUDA, the Vulkan SDK and the CUDA GPU targets (`CMAKE_CUDA_ARCHITECTURES`).

## Debugging

- Log file: `TypeAlike.log` in the temp folder (`%TEMP%` on Windows, `$TMPDIR` on macOS), next to the terminal output.
  - Only a development build (the development mark) writes the log. A release build writes no log at all: no file and no terminal lines (`BuildKind::writes_log`).
  - Each run appends to it, so a crash log stays. When TypeAlike starts, it moves a log above 10 MB to `TypeAlike.previous.log`.
  - `TYPEALIKE_LOG` sets the levels in the syntax of `tracing_subscriber::filter::Targets` (default `info,llama-cpp-2=warn`), for example `debug` or `info,typealike_llm=debug`.
  - The llama.cpp logs have the target `llama-cpp-2`. By default, only their warnings and errors go to the log. To see the load of a model, add `llama-cpp-2=info`.
  - A panic also goes to the log.
  - The first log line of each run shows the version, the git commit (`build.rs` of the bin: `GITHUB_SHA` in a workflow, else `HEAD`), the GPU features and the `suggestion-log` feature of the build, and whether the suggestion log is on.
  - A run that quits ends with the line `TypeAlike quits`, its process and its reason. The process tells which start line it ends, because a second start of TypeAlike quits at once while the first one runs. A crash or a kill leaves no such line.
- Settings file: `%LOCALAPPDATA%\TypeAlike\settings.json` on Windows, `~/Library/Application Support/TypeAlike/settings.json` on macOS. The default settings are in `docs/core/settings-window.md`.
- Suggestion log: only a build with the `suggestion-log` feature has it, for example `cargo run --features suggestion-log`. The release builds do not.
  - To make a logging disk image on macOS, run `BUILD_FEATURES=suggestion-log sh packaging/macos/build-dmg.sh VERSION target/release/TypeAlike OUTPUT_FOLDER`. The app has an ad-hoc signature, so macOS can ask for its permissions again.
  - To start it, make an empty `suggestions.jsonl` next to `settings.json` (a symlink to a file also works), then start TypeAlike. TypeAlike looks for the file only when it starts. To stop it, delete the file.
  - Each line is one JSON object, and the file has no size limit. It holds what the user writes, the screen text and the prompts, so keep it out of bug reports. `TypeAlike.log` never gets its records, also with `TYPEALIKE_LOG`.
  - Each run starts with the record `TypeAlike started` (version, commit, GPU features), also in a build that writes no `TypeAlike.log`. Thus the file shows the build of each run.
  - The records of each area are in its doc: `docs/llm.md`, `docs/macos.md`, `docs/windows.md` and `docs/core/settings-window.md`.
  - For memory leaks and slow parts, read the `resource usage` records (each minute, both OSes) and, on macOS, `operation times`, `slow operation` and `ran OCR`.
- Earlier writing: `history.bin` next to `settings.json`. To reset the history, delete it and its key (`docs/core/earlier-writing.md`).

## Architecture

- `typealike_core` makes every decision and owns all UI state and text. It is pure Rust, so its tests run headless.
- The platform crates only translate OS events into `Controller` calls, and run the OS actions that core requests through the `Shell` trait.
- The crate rules are in `.claude/rules/architecture.md`.

## Behavior docs

`docs/` describes how each area behaves. Read the doc of an area before you change its behavior.

| Doc | Area |
|---|---|
| `docs/core/prompt.md` | Sections of the prompt, place, screen text, screen reads |
| `docs/core/earlier-writing.md` | Store, pools, examples, words of the answered messages, word bias, phrases, next-word bias, `history.bin` |
| `docs/core/typing.md` | Key rules, sessions, Enter, read of the field, held keys, shown suggestions, Escape, Tab, Tab hold |
| `docs/core/suggestions.md` | Length, typo rule and fix, languages and dictionaries, the stops and the filters of a suggestion |
| `docs/core/ghost-text.md` | Caret looks, timing, scroll, `GhostView`, colors, mirror, placement |
| `docs/core/settings-window.md` | Rows, settings file, panes, energy stops, apps and websites, badge menu, model recommendation, drafters, permissions, About pane, check for updates, third-party licenses, setup, UI languages |
| `docs/windows.md` | `typealike_windows`: overlay, hooks, caret reader, UIA, screen text, watches, settings and setup windows, autostart |
| `docs/macos.md` | `typealike_macos`: permissions, AX caret, overlay, mirror, injection, spelling, setup window, autostart |
| `docs/llm.md` | `typealike_llm`: backends, warm-up, lazy reads, token healing, typo fixes, stops, phrase ends, cache, drafter |
| `docs/icons.md` | Logo, app icons, tray icon and menu bar extra, `assets/build_icons.py` |

When a commit changes a behavior, update the doc of its area in the same commit. Do not add behavior to `CLAUDE.md`. It keeps only commands, gotchas and pointers. Write each doc as short bullets under headings, in ASD-STE100.

## Rules

`.claude/rules/` holds the coding rules. `git.md` and `ste100.md` always load. The other rules load with the files that they match.

- `ste100.md`: Simplified Technical English for all prose and UI strings.
- `git.md`: branches and Conventional Commits.
- `architecture.md`: crates, dependency direction, logic in core.
- `tdd.md`: test-first workflow and where tests go.
- `clean-code.md`, `rust.md`: naming, structure, API, errors, docs, modules.
- `dependencies.md`: Cargo and the toolchain.
- `windows.md`: FFI, threads, runtime invariants.
- `windows-ui.md`, `macos-ui.md`: the look of each OS.
- `ui-text.md`: what each UI text must say, the translations and the test of the writing rules.

## UI design

- `PRODUCT.md` (users, voice, terms, principles) and `DESIGN.md` (the look comes from the OS) give the context of the `impeccable` skill. Its briefs for the settings window, the overlay and the menus are in `.impeccable/surfaces/`.
- Use `/impeccable clarify` for UI text, and `audit` and `critique` for a review against `windows-ui.md` and `macos-ui.md`.
- The detector, the design hook, `live` and `generate` of `impeccable` read only web files, so they do not apply here.
