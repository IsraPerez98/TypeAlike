# TypeAlike

System-wide inline autocomplete: ghost text at caret in any app, Tab accepts. Rust, Windows first, also macOS. Inspired by Cotypist (https://cotypist.app/) and Cotabby (https://github.com/FuJacob/cotabby).

## Commands

- `cargo run`: app (default member `crates/typealike`, bin `TypeAlike`).
- One test: `cargo test -p typealike_core NAME`.
- Before each commit, run CI checks. All must pass:
  - `cargo fmt --all --check`
  - `cargo clippy --workspace --all-targets` (`RUSTFLAGS=-D warnings`)
  - `cargo test --workspace`
  - `cargo doc --workspace --no-deps` (`RUSTDOCFLAGS=-D warnings`)
- Measure suggestion change or first-key time after model load: `prompt-eval` skill.
- Measure each prompt section on own suggestion log: `replay_eval` example (`prompt-eval` skill).
- After dependency change, run `python3 packaging/build_licenses.py`. Writes third-party software of About pane. CI fails when files old.

## Build gotchas

- GPU backends (Windows, opt-in): `cargo run --features vulkan,cuda`. Default build runs models on CPU only.
  - `vulkan` needs Vulkan SDK (`VULKAN_SDK`).
  - `cuda` needs CUDA Toolkit, plus CUDA DLLs on `PATH` at run time.
- Local build settings in `.cargo/config.local.toml` (gitignored, loaded by `.cargo/config.toml`). Copy `.cargo/config.local.example.toml` to start. Sets:
  - Ninja generator (Visual Studio generator finds no CUDA toolset)
  - `CUDACXX`
  - short target folder (Vulkan shader build exceeds `MAX_PATH`)
  - `CMAKE_CUDA_ARCHITECTURES` for local GPU only (much faster CUDA build)
  - delay load of cuBLAS in `ggml-cuda.dll` (`CMAKE_MODULE_LINKER_FLAGS`, `docs/llm.md`). With it, program that finds no cuBLAS stops at first cuBLAS call. Without it, llama.cpp skips CUDA backend.
  - development mark (`TYPEALIKE_DEVELOPMENT_BUILD = "1"`). Local build then shows version `X.Y.Z-dev+<commit>`, never installs release by itself, writes log. Without mark, local build writes no log, and local installer makes copy that newer release replaces.
- Clippy fails with Homebrew cargo (1.100) when first in `PATH`. Put `~/.cargo/bin` first to use pinned toolchain (1.99.0).
- CMake configures llama.cpp only once. After `[env]` change or failed CMake step, run `cargo clean -p llama-cpp-sys-2`.
- llama.cpp build needs CMake + libclang. No OpenSSL (`.cargo/config.toml`), because llama-common.dll then needs OpenSSL DLLs that Windows lacks.
- Windows settings window: WinUI 3 via `windows-reactor`, git dependency on windows-rs `master` at fixed commit (release 0.100.0 has no `AppProxy`, no public `App::run_with`).
  - Framework-dependent: running TypeAlike needs Windows App Runtime 2 installed + Windows 11 (windows-reactor finds runtime with `AddPackageDependency`).
  - `self-contained` feature (`windows-reactor-setup` in `build.rs`) copies runtime next to program instead. Adds ~30 MB. Windows installers use it.
  - `self-contained` build delay-loads `api-ms-win-appmodel-runtime-l1-1-5.dll`, so also starts on Windows 10. Without delay-load, Windows 10 stops it at load ("entry point AddPackageDependency not found").
- macOS: TypeAlike needs Accessibility access. With `cargo run` from terminal, grant to terminal app. OCR also needs Screen & System Audio Recording, which `cargo run` also takes from terminal app.
- Each program that loads model calls `disable_metal_residency_sets` at start of `main` (bin, `prompt_eval`, `first_key`). Reason in `docs/llm.md`.

## Release

- Push tag `vX.Y.Z` equal to workspace version.
- `.github/workflows/release.yml` builds `TypeAlike-X.Y.Z-macos-arm64.dmg` (self-signed certificate, no notarization) + two Windows installers, then makes draft release.
  - macOS job of tag runs in `release` environment: only `v*` tags, after owner approval. Secrets `MACOS_SIGNING_P12` (base64) and `MACOS_SIGNING_P12_PASSWORD` hold certificate.
  - Never change certificate (`release_certificate` in `build-dmg.sh`). macOS keeps app permissions only while each release has same certificate. Manual run and local `build-dmg.sh` use ad-hoc signature.
  - Each workflow action pinned to commit. Repo allows only GitHub actions and `Swatinem/rust-cache`.
  - `-windows-x64-vulkan-setup.exe` has Vulkan.
  - `-windows-x64-cuda-setup.exe` has Vulkan + CUDA with CUDA runtime and cuBLAS DLLs.
- Manual run (`workflow_dispatch`) builds only workflow artifacts.
- Keep release file names. Installed copy updates itself with file whose name ends with its suffix (`GitHubReleases::new` in `platform.rs`), and needs SHA-256 `digest` that GitHub gives each file.
- Scripts in `packaging/`: `macos/build-dmg.sh` (app bundle from `Info.plist`, disk image), `windows/stage.ps1` (files from release folder with `TypeAlike.exe` as only program, Visual C++ runtime, CUDA runtime, cuBLAS, then check that Windows or folder has each DLL that built files load) and `windows/TypeAlike.iss` (Inno Setup, current user only, `%LOCALAPPDATA%\Programs\TypeAlike`).
  - `stage.ps1` skips any other program in release folder with warning, stops when installer folder has one. Old local release folder can keep `GhostType.exe`, program from before app rename. Installer removes it from older install.
- `release.yml` pins MSVC 14.44, CUDA, Vulkan SDK, CUDA GPU targets (`CMAKE_CUDA_ARCHITECTURES`).

## Debugging

- Log file: `TypeAlike.log` in temp folder (`%TEMP%` on Windows, `$TMPDIR` on macOS), next to terminal output.
  - Only development build (development mark) writes log. Release build writes no log: no file, no terminal lines (`BuildKind::writes_log`).
  - Each run appends, so crash log stays. On start, TypeAlike moves log above 10 MB to `TypeAlike.previous.log`.
  - `TYPEALIKE_LOG` sets levels in `tracing_subscriber::filter::Targets` syntax (default `info,llama-cpp-2=warn`), e.g. `debug` or `info,typealike_llm=debug`.
  - llama.cpp logs have target `llama-cpp-2`. Default: only their warnings + errors go to log. To see model load, add `llama-cpp-2=info`.
  - Panic also goes to log.
  - First log line per run: version, git commit (`build.rs` of bin: `GITHUB_SHA` in workflow, else `HEAD`), GPU features, `suggestion-log` feature of build, whether suggestion log on.
  - Run that quits ends with line `TypeAlike quits`, its process, its reason. Process tells which start line it ends, because second TypeAlike start quits at once while first runs. Crash or kill leaves no such line.
- Settings file: `%LOCALAPPDATA%\TypeAlike\settings.json` on Windows, `~/Library/Application Support/TypeAlike/settings.json` on macOS. Default settings in `docs/core/settings-window.md`.
- Suggestion log: only in build with `suggestion-log` feature, e.g. `cargo run --features suggestion-log`. Release builds lack it.
  - Logging disk image on macOS: run `BUILD_FEATURES=suggestion-log sh packaging/macos/build-dmg.sh VERSION target/release/TypeAlike OUTPUT_FOLDER`. App has ad-hoc signature, so macOS can ask for permissions again.
  - Start: make empty `suggestions.jsonl` next to `settings.json` (symlink to file also works), then start TypeAlike. TypeAlike looks for file only at start. Stop: delete file.
  - One JSON object per line, no size limit. Holds user writing, screen text, prompts, so keep out of bug reports. `TypeAlike.log` never gets its records, also with `TYPEALIKE_LOG`.
  - Each run starts with record `TypeAlike started` (version, commit, GPU features), also in build that writes no `TypeAlike.log`. So file shows build of each run.
  - Records of each area in its doc: `docs/llm.md`, `docs/macos.md`, `docs/windows.md`, `docs/core/settings-window.md`.
  - Memory leaks + slow parts: read `resource usage` records (each minute, both OSes) and, on macOS, `operation times`, `slow operation`, `ran OCR`.
- Earlier writing: `history.bin` next to `settings.json`. Reset history: delete it and its key (`docs/core/earlier-writing.md`).

## Architecture

- `typealike_core` makes every decision, owns all UI state and text. Pure Rust, so tests run headless.
- Platform crates only translate OS events into `Controller` calls, and run OS actions that core requests through `Shell` trait.
- Crate rules in `.claude/rules/architecture.md`.

## Behavior docs

`docs/` describes how each area behaves. Read area doc before changing its behavior.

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

When commit changes behavior, update area doc in same commit. No behavior in `CLAUDE.md`. It keeps only commands, gotchas, pointers. Write each doc as short bullets under headings, in ASD-STE100.

## Rules

`.claude/rules/` holds coding rules. `git.md` + `ste100.md` always load. Other rules load with files they match.

- `ste100.md`: Simplified Technical English for all prose and UI strings.
- `git.md`: branches, Conventional Commits.
- `architecture.md`: crates, dependency direction, logic in core.
- `tdd.md`: test-first workflow, where tests go.
- `clean-code.md`, `rust.md`: naming, structure, API, errors, docs, modules.
- `dependencies.md`: Cargo, toolchain.
- `windows.md`: FFI, threads, runtime invariants.
- `windows-ui.md`, `macos-ui.md`: look of each OS.
- `ui-text.md`: what each UI text must say, translations, test of writing rules.

## UI design

- `PRODUCT.md` (users, voice, terms, principles) + `DESIGN.md` (look comes from OS) give context of `impeccable` skill. Its briefs for settings window, overlay, menus in `.impeccable/surfaces/`.
- Use `/impeccable clarify` for UI text. Use `audit` + `critique` for review against `windows-ui.md` and `macos-ui.md`.
- `impeccable` detector, design hook, `live`, `generate` read only web files, so not applicable here.
