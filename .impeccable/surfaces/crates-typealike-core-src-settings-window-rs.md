---
version: 1
slug: "crates-typealike-core-src-settings-window-rs"
primary_target: "crates/typealike_core/src/settings_window.rs"
related_targets: ["crates/typealike_core/src/settings_window/view.rs","crates/typealike_core/src/settings_window/controls.rs","crates/typealike_core/src/settings_window/general.rs","crates/typealike_core/src/settings_window/suggestion_places.rs","crates/typealike_core/src/settings_window/screen_text.rs","crates/typealike_core/src/settings_window/personalization.rs","crates/typealike_core/src/settings_window/energy_saving.rs","crates/typealike_core/src/settings_window/models.rs","crates/typealike_core/src/settings_window/models/page.rs","crates/typealike_core/src/settings_window/models/catalog.rs","crates/typealike_core/src/settings_window/suggestion_model.rs","crates/typealike_windows/src/settings.rs","crates/typealike_windows/src/settings/page.rs","crates/typealike_windows/src/settings/layout.rs","crates/typealike_windows/src/settings/icons.rs","crates/typealike_windows/src/settings/app_icon.rs","crates/typealike_windows/src/settings/text_area_box.rs","crates/typealike_macos/src/settings.rs","crates/typealike_macos/src/settings/page.rs","crates/typealike_macos/src/settings/layout.rs","crates/typealike_macos/src/settings/controls.rs","crates/typealike_macos/src/settings/sidebar.rs","crates/typealike_macos/src/settings/rows.rs","crates/typealike_macos/src/settings/rows/app.rs","crates/typealike_macos/src/settings/rows/item.rs","crates/typealike_macos/src/settings/rows/text.rs"]
---

# Settings window

## Scope

The settings window of TypeAlike on Windows and macOS: the navigation of the panes and each pane (General, Suggestions, Apps and websites with the page of each app, Writing languages on Windows, About you, Earlier writing, Copied and screen text, Energy saving, Models, Permissions on macOS, and About). Core gives each page as sections and rows (`settings_window::view`). Each platform shows the rows with its own controls.

## Mode

Operate. The user changes a setting and goes back to the work in another app. Scanability, consistency and the expectations of the OS come before expression.

## Audience and task

People who write a lot and are not necessarily technical. They open the window to turn suggestions on or off in an app, to pick a model, or to change how suggestions show. Each label and description must make sense without knowledge of language models.

## Constraints

- Windows: the Settings app of Windows 11 (`.claude/rules/windows-ui.md`, sections "Layering and elevation", "Geometry", "Materials", "Controls", "Typography").
- macOS: System Settings (`.claude/rules/macos-ui.md`, section "Windows (settings, onboarding)").
- All text and state come from core. A new setting is a new row in core, never a control in a platform crate.
- The text follows ASD-STE100, `.claude/rules/ui-text.md` and the terms of `PRODUCT.md`. The test of the writing rules checks the view.
- The Hugging Face search of the Models pane is the only place for experts. Only there can a text show a technical word without a plain word before it.

## Direction

Keep the incumbent native look. No visual redesign. Improvements are in the text, the order of the settings, the states (loading, error, empty) and accessibility.

All the texts come from the Fluent files (`crates/typealike_core/locales`), in English, Spanish, Brazilian Portuguese, French, German and Italian. The backend menu of the Models pane says "Run the model on", with the choices "Processor (CPU)", "Graphics card (Vulkan)" and "NVIDIA graphics card (CUDA)".

## Decisions

Closed on 2026-10-27, from `.claude/rules/ui-text.md` and the table "Not in the UI" of `PRODUCT.md`.

- **"Caret" in "Prepare before you type".** The UI does not show the word. The switch is now "Prepare suggestions early", and its description says "When you go to a text field, the model reads the text in it at once. The first suggestion then shows sooner, but this uses more power." The sentence about the off state went, because a description tells what happens when the switch is on.
- **"Tokens" in the Playground output.** The UI does not show them. The detail tells only the time, "Written in 0.42 seconds", with the decimal separator of the language ("0,42" in Spanish). Replaced on 2026-11-30: the Playground pane is gone, so no output shows.
- **"Loads" and "unloads the model".** The UI does not show these words. Each text tells the effect for the user: "suggestions stop to free memory" and "They start again when you type in a text field." The note of a load says "Starting the model…". The Spanish texts say "detener" and "iniciar", so "descargar" means only "download". The test of the writing rules rejects the load words in English.
- **The first run.** Before the first download, the General pane shows first the note "TypeAlike needs a model to write suggestions. Download the recommended model below.", and below it the row of the recommended model with its size and a "Download" button. The row shows the progress, the cancel button and the errors of the download, as in the Models pane. TypeAlike recommends Qwen3.5 0.8B (516 MB) on the processor, because suggestions on the processor must be short to show soon, and Gemma 4 E2B (2.6 GB) on a graphics card, because it fits in the memory of most graphics cards. The Models pane marks the same model "Recommended for this computer". When the first download finishes and no suggestion model is saved, that model starts as the suggestion model, so that suggestions work with no other step.

- **The panes by topic.** Closed on 2026-10-27. Partly replaced on 2026-11-30 by "The restructure of the panes": General no longer has how suggestions show and the typo switches, and the Personalization page split into About you and Earlier writing. The General pane had 13 rows on 6 topics. Now each row is on the page of its topic. General keeps "Open at login" and how suggestions show: length, the end of a sentence, "Show words early" and the typo switches. "Use copied text" is on the Copied and screen text page (the Screen text page before). "Your name" and "Notes about you" are first on the Personalization page. "Prepare suggestions early" is last on the Energy saving page, because it uses more power. The suggestion model and "Run the model on" are first on the Models page. The settings file does not change.

- **Permissions on macOS.** Closed on 2026-10-27. The Permissions pane shows Accessibility and Screen & System Audio Recording, each with the reason for it and "Allowed" with a check mark, or a "Give access" button. Without Accessibility, TypeAlike does not quit. It opens the settings window at this pane, as the pre-prompt window of `macos-ui.md`, and the button shows the prompt of macOS. The footer tells the user to quit and reopen TypeAlike when System Settings asks.

- **The setup.** Closed on 2026-10-27. A window of its own shows at each start until the user finishes it, and "Reset all settings" at the end of the General page opens it again. It covers only what a new user must decide: the model, the Accessibility permission on macOS, the name and the notes (with examples for kinds of writing), the switches of the earlier writing, the copied text and the screen text, and "Open at login", on by default. Screen & System Audio Recording stays in the Permissions pane, because suggestions also work without it. A close of the window keeps the setup to do. When TypeAlike cannot read the graphics card, the recommended model shows with a warning.

- **Languages and typos.** Closed on 2026-11-10. Partly replaced on 2026-11-30 by "The restructure of the panes": the page is "Writing languages" and only Windows has it, the typos moved to the Suggestions page as one switch "Fix typos", and the setup step uses that label. A page after General, and the second step of the setup, show "Your languages": an item for each language with "Remove", and the menu "Add a language". On Windows, a language without a dictionary of Windows downloads one, and the menu says so in plain words, without "Windows" or "GitHub". The section "Typos" has "Hide suggestions on typos" and "Fix typos", which moved from the General page. The spell check of suggestions has no switch: it removes only words that no dictionary knows and that the user never wrote, so a switch gave no useful choice. The setup step has one switch, "Check for typos", for the rule and the fix, so that the step fits in its window in each language. The texts had a review with `clarify`: they tell what the user gets, not how TypeAlike works.

- **The restructure of the panes.** Closed on 2026-11-30.
  - The sidebar order is General, Suggestions, Apps and websites, Writing languages (Windows only), About you, Earlier writing, Copied and screen text, Energy saving, Models, Permissions (macOS only) and About.
  - No page has a summary below its title. A fact of a removed summary went to a footer, to a description, or it went.
  - General has the first-run row before the first download, "Open at login" without a description, "Display language" and "Reset all settings". It has no status line.
  - Suggestions has the suggestion length, "Stop at the end of a sentence", "Show words early" and one switch "Fix typos". On, it hides suggestions on typos and offers the fix. Off, it does neither. It shows on only while both are on. The settings file does not change.
  - Apps and websites has one list of the apps. Each row has the app icon, the app name, a "Show suggestions" switch and a chevron that opens the page of the app. The page has a back button, the app name as its heading, and the three rows of the badge menu. A dimmed row tells why with a message and a button that turns the main switch on. This list replaces the lists of the apps of Copied and screen text and of Personalization.
  - Writing languages is only on Windows. On macOS, the spelling follows the languages of macOS, and the setup has no step for the languages. Core decides this from the platform (`LanguageChoice`), not from the name of the OS.
  - About you has the name, the examples and the notes. Earlier writing has its settings, a link to the list of the apps, and the delete button last.
  - Models has the model menu with its notes, the downloaded and the recommended models, and a link to a page of the Hugging Face search.
  - The Playground pane is gone.

- **The setup step about suggestions.** Closed on 2026-11-30. A step "Choose how suggestions work" after the model step shows the section of the Suggestions page. It comes after the model step, because the backend of that step limits the suggestion length. The Windows step of the languages no longer shows "Fix typos", so the switch shows in one step only.
  - Earlier writing has its own color icon on Windows (the Fluent history icon) and its own symbol on macOS. The Permissions pane on macOS stays.

## Open decisions

None.
