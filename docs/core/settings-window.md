# Settings window, setup and menus

The settings model, the panes, the badge menu, the setup and the UI languages (`typealike_core`: `settings`, `settings_window`, `setup`, `app`, `localization`). The rules for the UI text are in `.claude/rules/ui-text.md`.

## Pages and rows

- Core has the settings model and the panes. The sidebar shows them in this order, the same on both OSes unless a pane says otherwise:
  1. General
  2. Suggestions
  3. Apps and websites
  4. Writing languages, only where the user picks the languages (Windows)
  5. About you
  6. Earlier writing
  7. Copied and screen text
  8. Energy saving
  9. Models
  10. Permissions, only on an OS that asks for permissions (macOS)
  11. About
- Each pane (`settings_window`) gives its page of the settings window as a tree of sections and rows (`settings_window::view`), with a stable id for each control. A page has a title, an icon and its sections, and no summary below the title.
- Each row of a setting also has a picture before its label (`RowIcon`).
- Each platform has one renderer for each kind of row and sends back what the user did with a control, so a new setting needs no platform code.

## Settings file

- The settings file is `%LOCALAPPDATA%\TypeAlike\settings.json` on Windows, `~/Library/Application Support/TypeAlike/settings.json` on macOS.
- The panes and the setup write it through `typealike_settings::SettingsFile`. The restructure of 2026-11-30 did not change its format.
- Without a settings file, the bin gives the settings of the first start (`SettingsFile::new`):
  - The name of the writer is the full name of the user account (`account_name` of each platform crate).
  - The notes are the default notes in the language of the UI (`WriterNotes::default_for`, `ui_language` of each platform crate).
  - The setup is to do (`Setup::Needed`).
  - On Windows, the backend is the GPU backend of the build (`typealike_llm::DEFAULT_BACKEND`: CUDA, else Vulkan, else the CPU). A build without `vulkan` and `cuda` thus starts on the CPU and recommends the model for the CPU.
- A file of an older version without `setup` counts as finished, and a file without `updates` has automatic updates.
- A file of an older version can have the level of the OCR in `ocr_choice` or `ocr_level`. TypeAlike ignores these keys, and the next save drops them, because the OCR always reads at the accurate level (`docs/core/prompt.md`, "Level of the OCR").
- A damaged settings file, or a file that TypeAlike cannot read, also gives the settings of the first start.
  - The next save first copies the file to `settings.json.backup`. A save after that keeps the copy. A newer copy replaces an older one.
- A settings file that starts with a UTF-8 byte order mark (BOM) loads as the same file without the BOM.
- Each save writes `settings.json.new`, waits until its bytes are on the disk, then replaces `settings.json` with it. Thus a power loss cannot leave an empty file.
- With the `suggestion-log` feature, each load and each save also write the settings as stored JSON to the suggestion log (`loaded the settings`, `saved the settings`). The writer notes are in it.

## General pane

- The General pane (`GeneralPane`) keeps the settings that no other pane keeps.
- Its page shows, top to bottom:
  - before the first download, the note `model-needed` and the row of the recommended model (see "Model recommendation")
  - "Open at login", with no description (the ready step of the setup keeps its description)
  - the menu "Display language"
  - "Reset all settings"
- It has no status line.
- Its settings also show on the Suggestions and About you pages, and in sections of other pages: "Use copied text" on the Copied and screen text page, "Prepare suggestions early" on the Energy saving page, and the suggestion model and the backend menus at the top of the Models page.

## Suggestions pane

- The Suggestions pane (`GeneralPane::suggestions_page`) has the suggestion length, "Stop at the end of a sentence", "Show words early" and "Fix typos", with their notes.
- "Fix typos" (on by default) turns on or off the rule for typos and the typo fix together, and shows on only while both are on (`docs/core/suggestions.md`, "Rule and fix").
- The step of the setup about suggestions shows the same section (`GeneralPane::suggestions_section`).
- The suggestion length and "Stop at the end of a sentence" are in `docs/core/suggestions.md` and `docs/llm.md`.

## About you pane

- The About you pane (`GeneralPane::about_you_page`) has "Your name", "Start from an example" with no description, and "Notes about you". The step of the setup about the user keeps the description of the menu.

## Earlier writing pane

- The Earlier writing pane (`PersonalizationPane`) has "Use earlier writing", "Text to save", "Learn from the messages that you answer" and "Word choice". "Learn from the messages that you answer" shows only while "Use earlier writing" is on. The menus are dimmed while it is off.
- Below them, the link "Change settings for each app" opens the Apps and websites pane, then "Delete all earlier writing" comes last.
- The footer tells that TypeAlike does not save the text of password fields.
- The rules of the earlier writing are in `docs/core/earlier-writing.md`.

## Copied and screen text pane

- The Copied and screen text pane (`ScreenTextPane`) has "Use copied text", "Use screen text" (`ScreenTextAccess`), on macOS the note about the permission of the OCR while the switch is on and the permission is missing, and the link "Change settings for each app".
- "Use screen text from recent apps" (`PreviousAppText`, on by default) follows "Use screen text". It shows only while "Use screen text" and "Use earlier writing" are on (`screen_text_rows`). The screens of the recent apps go only between apps with "All apps" (`docs/core/prompt.md`), so the switch does nothing while the earlier writing is off.
- "Use terminal text in other apps" (`RecentTerminalText`, off by default) follows "Use screen text from recent apps". It shows only while that switch shows and is on, and not in the setup.
  - It is off by default because a terminal can show passwords and keys, and a suggestion in another app can then contain them.
  - Off: a terminal app gives its screen to other apps only when its earlier writing is set to "All apps". A terminal inside another app gives none after TypeAlike knows it (`docs/core/prompt.md`, "Screen of the previous app").
  - On: each terminal gives its screen to other apps, also a terminal app whose earlier writing is off. TypeAlike still saves no text that the user types there.
  - While it does not show, it counts as off, but the settings file keeps its value. When the user turns "Use screen text" on again, the switch shows its saved value.
  - A settings file without the switch turns it on.
  - The prompt part that it adds is in `docs/core/prompt.md`.
- The footer tells that TypeAlike reads the copied text and the screen text only on this computer.

## Writing languages pane

- The Writing languages pane (`settings_window::languages`, `LanguagesPane`) shows only where the user picks the languages (`LanguagesPane::has_language_list`, `LanguageChoice::User`, Windows). macOS has no such pane, because its spelling follows the languages of the OS (`docs/core/suggestions.md`, "Languages and dictionaries").
- The section "Your languages" has an item for each language, with "Remove", then the menu "Add a language". The first entry of the menu adds nothing, and the other entries are the languages that the user does not write yet and that have a dictionary, by name.
- The footer tells that TypeAlike checks the spelling of each suggestion in the languages that the user writes. The step of the setup shows no footer.
- The menu sorts the names by their letters. A Latin letter with an accent sorts with the same letter without its accent (`name_order`), so "Čeština" comes after "Català" and before "Dansk", and "Íslenska" comes before "Italiano".
- An item of a language whose dictionary downloads shows the progress and "Cancel download". A failed download shows why and "Try again". A language without any dictionary tells that TypeAlike cannot check its spelling.
- Only with a hub (on Windows), the menu has a description: TypeAlike downloads a dictionary when the computer has none.
- The spell check has no switch, because it removes only words that no dictionary knows and that the user never wrote.
- The texts of the page and of its setup step had a review with `impeccable clarify` on 2026-11-10: each text tells what the user gets, not how TypeAlike works, and says each fact once. The download texts name neither the OS nor GitHub.
- The rules of the languages, the dictionaries and the downloads are in `docs/core/suggestions.md`, "Languages and dictionaries".

### Reset all settings

- The last section of the General pane has "Reset all settings", which needs a second press (`ResetPress`, as "Delete all earlier writing").
- Any other input cancels the first press.
- A reset gives each pane the settings of the first start (`SettingsStore::first_start_settings`), keeps the suggestion model and the downloaded models and the earlier writing, and opens the setup at its first step.

## Energy saving pane and stops

- The Energy saving pane (`EnergySavingPane`) has:
  - the idle timeout (off, 15, 30 or 60 minutes, 30 by default)
  - the switch "Stop in energy saver" (on by default)
  - the switch "Stop during games" (on by default)
  - the switch "Stop in full screen" (on by default)
  - the switch "Stop when the graphics card is full" (on by default). It shows only while the model runs on a graphics card with memory of its own (Vulkan or CUDA, `Backend::uses_graphics_card_memory`).
  - a footer: after suggestions stop to free memory, they start again when the user types in a text field
  - then "Prepare suggestions early" (on by default)

### Idle timeout

- The idle timeout (`Timer::Idle`) starts when TypeAlike starts (`Controller::on_launch`). Thus a model that loads at the start unloads also when no key or click comes.
- Each key or click starts the idle timeout again.
- When it runs out, the session ends and the suggestion model unloads.
- During the setup, the timeout unloads no model when no model is selected, and a running download continues. When the first download ends, the model loads as usual, and the idle timeout starts again.
- The next request for a suggestion first loads the model again (`App::end_stops_before_request`), and the runner completes the request after the load.
- The preparation of the prompt when the input settles (`PromptPreparation::OnFocus`) is also a request. Thus after the idle timeout, the model loads again when the input settles in a field, before the first key. This is by design: the first suggestion then comes sooner.

### Energy saver

- While the energy saver of the computer is on (`EnergySaver`: energy saver or battery saver on Windows, Low Power Mode on macOS) and the switch is on, suggestions stop as in a pause: no request, no prepare, no screen read and no phrase.
- The model unloads, and the badge and the tray show "TypeAlike (off while the computer saves energy)". The tray icon shows the paused robot in yellow (`TrayGlyph::Stopped`).
- The platform gives the state at start (`Startup`) and each change (`Controller::on_energy_saver`).
- When the energy saver goes off, the model loads again, unless the idle timeout ran out. A game or an app in full screen also keeps it unloaded, and this includes its delay.

### Games

- While a game is in front (`GameActivity`) and the switch "Stop during games" is on, suggestions stop as in the energy saver. The ghost text hides at once, and the badge and the tray show "TypeAlike (off while you play a game)", with the yellow tray icon.
- The model unloads only when the game is still in front after 10 seconds (`GAME_UNLOAD_DELAY`, `Timer::StopUnload`). A game needs the memory of the graphics card soon after it starts. Thus its delay is shorter than the delay of an app in full screen.
- When the game leaves the front before the delay ends, the timer stops. The next key then gets a suggestion from the model in memory, with no load. A timer that runs out after the game does nothing.
- When the user turns on the switch "Stop during games" while a game is in front, the stop starts with the same delay.
- During the delay, the model stays as it is: a loaded model stays loaded, and an unloaded model stays unloaded. A pause, the energy saver or the idle timeout still unloads the model at once.
- The platform gives the state at start (`Startup`) and each change of the app in front (`Controller::on_game`). When a game is in front at the start, the model does not load at the start, because it is not in memory yet. It then loads at the first request that adds text after the game, as after a long game.
- After the game, the model stays unloaded until the next request for a suggestion that adds text, such as the request of a key. A preparation of the prompt adds no text. Thus TypeAlike prepares no prompt then, and the settled input does not load the model.

### Full screen

- While an app in full screen is in front (`FullScreenActivity`: a video, a slideshow or a game that fills the display) and the switch "Stop in full screen" is on, suggestions stop as during a game, and the badge and the tray show "TypeAlike (off while an app fills the screen)", with the yellow tray icon.
- The model unloads only when the app is still in full screen after 30 seconds (`FULL_SCREEN_UNLOAD_DELAY`). Many apps fill the screen only for some seconds: a media viewer, a screenshot tool, a search window of the system or a task switcher. A load after each of them costs time and energy.
- The delay works as the delay of a game. When a game also fills the screen, the shorter delay of the game applies. One timer runs for both stops, and a running delay never gets longer.
- The platform gives the state at start (`Startup`) and each change (`Controller::on_full_screen`). As with a game, an app in full screen at the start keeps the model unloaded. After the full screen, the model also stays unloaded until the next request that adds text, as after a game.

### Graphics card memory

- While other apps, such as a game, need the memory of the graphics card that runs the model, and the switch "Stop when the graphics card is full" is on, suggestions stop as during a game. The ghost text hides at once, and the badge and the tray show "TypeAlike (off while the graphics card is full)", with the yellow tray icon.
- The platform reads the memory of the card at a regular time and gives each read to the controller (`GpuMemory`, `Controller::on_gpu_memory`). A read has the budget of TypeAlike, the memory that all apps use and the memory of TypeAlike. The free memory is the budget less the memory of all apps. Only Windows reads the memory (`docs/windows.md`, "Graphics card memory"). macOS gives no read, because Metal shares the memory of the computer.
- The controller uses a read only while the model runs on Vulkan or CUDA, and not while the model loads.
- `GpuMemoryWatch` decides whether the card is full:
  - While the model is in memory, the card is full after 3 reads in a row with less than 512 MiB free (`LOW_GPU_MEMORY_READS`, `LOW_GPU_MEMORY`). A game that loads a level takes memory for a short time, and one low read does not unload the model.
  - A low read counts only after a read with at least 1 GiB free since the load (`GPU_MEMORY_MARGIN`). The model itself can fill a small card, and the stop must not take suggestions from a computer that had them before. 1 GiB is also the free memory that the card needs again before the model loads again.
  - While the model is not in memory, a card with room becomes full when its free memory is less than the memory of the model. A full card has room again when its free memory is at least the memory of the model and 1 GiB. Thus a model that only just fits does not stop after another unload, such as the idle timeout.
  - The memory of the model is the largest memory of TypeAlike since the load, less the memory of TypeAlike now. Windows can move the memory of a background app off a full card, but the model needs the same memory when it loads again.
  - A read without memory of TypeAlike while the model is in memory changes nothing, because the counter of TypeAlike has no value then.
  - Each load of the model starts the watch again (`App::on_model_load`).
- When the card becomes full, the model unloads at once, without a delay. The card is full only after several reads already.
- When the card has room again, the tray and the badge show TypeAlike as active again, because the next key gets a suggestion. The model stays unloaded until the next request that adds text, as after a game.
- A change of the backend ends the watch and its stop (`App::end_gpu_memory_watch`).
- When the card is already full when TypeAlike starts, the model loads, because the watch does not know the memory of the model yet. After the load, the card is full only after a read with 1 GiB free.

### Reason of a stop

- The stops that last until a request (idle, game, full screen, graphics card memory) are one set (`App::stops_until_request`). A game or an app in full screen goes into the set only when its delay ends (`App::end_unload_wait`). A preparation of the prompt ends only the idle stop. A request that adds text ends each stop of the set. But the stop of a game or an app in full screen that is still in front stays, and so does the stop of a graphics card that is still full. A resume also ends the stops of the set, with the same exception.
- `App::stop_reason` gives the reason for an unloaded model (pause, energy saver, game, full screen, graphics card memory, idle, in this order), and the model menu of the Models pane tells it. During its delay, a game or an app in full screen is not a reason (`App::unload_wait`). When another stop unloaded the model during the delay, the menu tells the game or the full screen.
- A pause of the user comes before a stop: the tray icon then shows the paused robot in the color of the taskbar or the menu bar, and "TypeAlike (paused)".
- The idle timeout, a game or an app in full screen that left the front, and a graphics card with room again do not change the tray icon, because the next key gets a suggestion.

## Apps and websites

- The Apps and websites pane (`SuggestionPlacesPane`, `SuggestionPlaces`) has:
  - the switch "Stop in private windows" (`PrivateWindowRule`, on by default) at the top
  - one list of the apps where a suggestion showed. Each row has the icon and the name of the app, its switch "Show suggestions" and a chevron that opens the page of the app.
  - a switch for each website (host) where a suggestion showed
- The switch of a row has the name "Show suggestions in <app>" or "Show suggestions on <host>" for a screen reader (`AppSwitch::switch_name`, `SiteSwitch::switch_name`). The chevron has the name "Change settings for <app>", which is also its tooltip.
- TypeAlike adds each place with its switch on when its first ghost text shows on the screen (`Desktop::is_ghost_shown`).
- The lists of the screen text and of the earlier writing (`ScreenTextSettings::apps`, `PersonalizationSettings::apps`) get the app at the same time. Thus a window without a text field, such as a game, never goes into these lists.
- A website matches only its exact host.

### Page of an app

- The chevron replaces the lists with the page of the app (`SuggestionPlacesAction::OpenApp`), in the pattern of "Show license" of the About pane and "Show files" of the Models pane.
- The page has the button "Back to apps" and the name of the app as its heading. Its rows have the texts of the badge menu and change the settings as the badge menu does:
  - "Show suggestions in <app>" (a switch)
  - "Use screen text in <app>" (a switch)
  - "Earlier writing in <app>" (a menu: Off, Only this app, All apps)
- Each row after the first shows only while the list of its pane has the app, as in the badge menu. Thus a spreadsheet app, which only the list of the suggestions has, shows only its suggestion switch until a suggestion shows in it.
- While "Show suggestions" is off for the app, the other rows are dimmed.
- While "Use screen text" is off, the screen text row is dimmed, and a message "Screen text is off in all apps." with the button "Turn on screen text" follows it. The button turns the main switch on. "Use earlier writing" has the same message and button.
- The footer tells what TypeAlike keeps, where, and what each choice of the menu does.
- The link "Change settings for each app" of the Earlier writing and the Copied and screen text panes shows the list of the apps and selects the Apps and websites pane in the open window (`Shell::show_settings` with the index of the pane). It does not ask the hub for the downloaded models again.

### Spreadsheets

- Suggestions are off in a spreadsheet app (`SPREADSHEETS` in `known_apps`): Microsoft Excel and Apple Numbers. Thus Tab and Escape keep their meaning in the spreadsheet: Tab moves to the next cell, and Escape cancels the cell edit. A cell holds a short entry, so a suggestion helps little there.
- The app matches by the start of its id in lowercase: the bundle identifier on macOS and the program file name on Windows.
- When the badge first shows in the app, TypeAlike adds the app to the list with its switch off. The pane, the page of the app and the badge menu ("Show suggestions in <app>") then show the switch, and the user can turn it on.
- An entry of the list decides for its app. Thus an entry that is on overrides the default.
- The lists of the screen text and of the earlier writing get the app only when its first ghost text shows.

### A place that is off

- A field whose app or website is off works as a paused field: a key gets no request, no ghost text and no phrase, and Tab goes to the app.
- The settled input reads no screen and prepares no prompt there.
- Without a session, only a key that types or deletes a character reads the field, one time.
- The badge there shows as paused ("TypeAlike (off here)").
- A session in a place that the user turns off ends, and the earlier writing keeps none of its text. The pause keeps that text.
- The page of an app whose suggestions are off dims its screen text and earlier writing rows.

### Private windows

- While the switch "Stop in private windows" is on, a field in a private window of a browser works as a field of a place that is off (`private_window`, `FieldPlace::is_private_window`). TypeAlike starts no session there, reads no screen, prepares no prompt and keeps no earlier writing.
- While the switch is off, a private window works as any other window of its browser.
- A session in a private window ends when the user turns the switch on, and the earlier writing keeps none of its text. A session reads at its start whether its field is in a private window (`SessionField`).
- While the switch is on, the badge there shows as paused ("TypeAlike (off here)") and no ghost text shows. Thus the window adds no app and no website to the Apps and websites pane.
- No browser tells a private window in a way that does not depend on the language. Thus core reads the end of the window title in English, Spanish, Portuguese, French, German and Italian.
  - Chrome, Chromium and Vivaldi: "(Incognito)". Brave: "(Private)". Opera: "(Private)". Edge: "(InPrivate)", or "[InPrivate]" anywhere in the title.
  - Firefox: "— Private Browsing", and on Windows "— Mozilla Firefox Private Browsing".
  - Safari: ", Private Browsing".
- The strings come from the language files of each browser. A browser in another language, or a new string in a new version, gives no match, and suggestions then show.

## Badge menu

- The badge at the caret opens a menu (`BadgeMenu`):
  - pause or resume
  - in a private window, the switch "Stop suggestions in private windows". It is checked while suggestions stop there, and then tells why the badge shows "off here".
  - the suggestion switches of the app and of the website where the user types ("Show suggestions in <app>", "Show suggestions on <host>")
  - the screen text switch of the app
  - the scope of its earlier writing (Off, Only this app, All apps)
- A pick of the private window switch turns "Stop in private windows" on or off in the Apps and websites pane. After a pick that turns it off, suggestions start in the window, and the menu shows the switch unchecked. Thus the user can turn it on again from the badge.
- Outside a private window, the menu has no private window switch.
- An entry is dimmed while the main switch of its pane is off.
- The screen text switch and the scope are also dimmed while suggestions are off in that app, on that website or in that private window.
- The suggestion switches stay enabled.
- A pick changes the settings as the page of the app does. The page uses the same texts for its rows.

## Model recommendation

- Until a model is downloaded, the General pane shows first the row of the model that TypeAlike recommends for the backend (`ModelsPane::recommended_row`).
- The Models pane (`ModelsPane::page`) shows, top to bottom: the suggestion model menu with its notes (`model-paused`, `model-energy-saver` and the others) and "Run the model on" (Windows), with a footer that a model on this computer writes the suggestions; the downloaded models; the recommended models, with no footer; the link "Search for other models".
- The link opens the page of the search (`ModelsAction::ShowSearch`): "Back to models", the search field of Hugging Face (a text field with a "Search" button), and the results or the files of a repository. "Back to models" shows the list again and forgets the search (`ModelsAction::BackToModels`).
- The model browser of the setup (`ModelsPane::browser_sections`) shows the search field, then the recommended models or the result of the search, then the downloaded models. Each button of these lists works in the settings window and in the setup.
- On the CPU, it is Qwen3.5 0.8B.
- On a GPU, it is the first of Gemma 4 E4B, Gemma 4 E2B and Qwen3.5 2B whose file, 768 MiB of context (`CONTEXT_MEMORY`, Gemma 4 E4B takes 480 MiB on Metal with 4096 tokens, thus about 700 MiB with the 8192 tokens of a GPU), 64 MiB for a drafter (`DRAFTER_MEMORY`, only Gemma 4) and the margin of a load (`GPU_MEMORY_MARGIN`, 1 GiB) fit in the free memory of the GPU, else Qwen3.5 0.8B.
- While no suggestion model is selected, the controller asks the runner for the free memory of the GPU of the backend (`InferenceRequest::ReadGpuMemory`) at the start and at each change of the backend.
- Until the answer comes, or when the read fails, a GPU gets Gemma 4 E2B.
- After a failed read, a warning above the row tells that TypeAlike cannot read the graphics card (`ModelsPane::recommendation_warning`).
- The Models pane marks the same model in its list.
- When the first download finishes and no suggestion model is saved, that model loads as the suggestion model.

## Model downloads

- The hub (`typealike_models::HuggingFace`) keeps each model in `<owner>/<repository>/<file>` in the models folder. A download writes to `<file>.part` until it is complete.
- A download stays only when it has the size and the SHA-256 digest that the file list of the repository gives. Else it fails with "Hugging Face sent an incorrect response." A file without a digest in the list gets only the size check.
- A download of a file that already downloads does not start.
- The list of the downloaded models has only the files whose folder and file names have only letters, digits, `.`, `_` and `-`. The hub can load and delete only these files.
- An entry of the models folder that the hub cannot read, such as a link to a disconnected drive, only goes to the log. The list keeps the other models.
- A download goes on after a close of the setup window and after the end of the setup, because the `Controller` owns its state. A quit stops it, and the next download starts again from zero.
- `ModelsPane::model_download` gives the state that the setup shows: the progress of the first model that downloads, by repository and then name, else a failure while no model is downloaded. A download that stops counts as no download.

## Drafters

- Gemma 4 E2B and E4B have a drafter: a second file of their repository, of about 60 MB, that makes suggestions show sooner (`ModelFile::drafter`, `docs/llm.md`).
- Each model file of such a repository uses that drafter, also a file from the Hugging Face search.
- The hub downloads the drafter after its model, and the Models pane shows the download of the model only. A failed download of the drafter goes only to the log, because the model runs without it.
- A cancel after the model file is complete stops only the download of the drafter. The model stays, and the Models pane shows it as downloaded.
- When two models of one repository download at the same time, their drafter downloads only once.
- A delete of the last model of a repository also deletes its drafter.
- The lists of the Models pane and the model menus show no drafter, vision projector or part of a split model.
- When the hub lists the downloaded models, the Models pane asks it to download each drafter that a downloaded model does not have (`ModelsPane::on_event`). This download shows no row and no progress.
- The hub lists the downloaded models when TypeAlike starts with a suggestion model that has a drafter, and each time the settings window or the setup opens. Thus a model that the user downloaded before TypeAlike had drafters also gets its drafter.
- The pane asks for each drafter only once while TypeAlike runs, so a failed download tries again only after TypeAlike starts again. A model that downloads at that time gets its drafter with its own download.
- The runner uses a new drafter from the next load of its model.

## Permissions pane

- The Permissions pane (`settings_window::permissions`) shows each permission that the OS asks the user for (`Desktop::permissions`: Accessibility and Screen & System Audio Recording on macOS).
- Windows asks for none, so it has no Permissions pane.
- Each row shows "Allowed" or a "Give access" button (`Shell::ask_for_permission`).
- `Controller::on_missing_permission` opens the setup with only the permission step (see "Setup"). The pane stays in the settings window, where the user can open it.
- `Controller::on_permission_change` shows a new state in the pane and in the setup.

## About pane

- The About pane (`settings_window::about`) is the last page, after the Permissions pane.
- Its first row shows "TypeAlike" and the version of the build (`Build::version`), with "Check for updates" at the trailing edge. The version is `X.Y.Z` for a release build, and `X.Y.Z-dev+<commit>` for a development build.
- A build is a development build only when `TYPEALIKE_DEVELOPMENT_BUILD` is `1` at build time (`BuildKind::from_mark`, `.cargo/config.local.example.toml`). Any other build is a release build, also a build of the release workflow. The bin gives the build to core (`Services::build`).
  - Only a development build writes the log, `TypeAlike.log` in the temp folder (`BuildKind::writes_log`). A release build writes no log at all, so that no file keeps what TypeAlike did. It does not make, move or delete a log file. A log of an earlier version stays.
- In an installed copy of a release build, the switch "Keep TypeAlike up to date" (`Settings::updates`, on by default) follows. A build from the source code and a development build have no switch.
- A link below them opens the source code (`Cargo.toml`, `repository`) in the web browser (`Shell::open_web_page`).
- The footer tells that TypeAlike has the GNU General Public License, version 3 or later.

### Check for updates

- A click on "Check for updates" asks the release feed for the newest release (`ReleaseFeed::read_newest`, `typealike_releases::GitHubReleases`). A second click while a check, a download or an install runs does nothing.
- The feed reads the newest release of the GitHub API (`/releases/latest`), which skips drafts and pre-releases.
- The log gets one line for each read:
  - A read that succeeds logs `read the newest release` with the tag and whether it is newer than the build (`ReleaseTag::is_newer_than_build`).
  - A status other than a success logs the status, `x-ratelimit-remaining` and `x-ratelimit-reset` (`RefusedRequest`). The log never takes the body, because the body of a rate limit names the IP address of the computer, and logs go into bug reports.
- While the check runs, the row shows "Checking for updates…" and the button is dimmed.
- A tag `vX.Y.Z` higher than the version of the build:
  - While the switch is on, the download starts at once (see "Updates").
  - Else, and always in a development build, the row shows "Version X.Y.Z is available." and a "Download" button, which opens the page of the newest release in the web browser.
- The same version or a lower one shows "This is the newest version."
- A failed read, or a tag of another form, shows that TypeAlike cannot check for updates, with "Try again".

### Updates

- `Controller::on_launch` starts `Timer::UpdateCheck`. The first check comes 1 minute after the launch (`FIRST_UPDATE_CHECK_DELAY`), so that it does not slow the load of the model. Then a check comes each 24 hours (`UPDATE_CHECK_INTERVAL`).
- A check of the timer runs only while the switch is on, the copy is installed (`ReleaseFeed::self_update`), the build is a release build and no other check, download or install runs (`AboutPane::on_scheduled_check`).
- A development build never checks by itself, and never downloads or installs a release by itself. Thus a release does not replace a local build.
- The GitHub API allows 60 reads each hour for each IP address without a sign-in. When it refuses a check with status 403 or 429 and `x-ratelimit-remaining` 0, the feed gives the time until `x-ratelimit-reset` (`ReleaseReadFailed::RateLimited`). The next check then comes at that reset, but at least 5 minutes (`MIN_RATE_LIMIT_WAIT`) and at most 24 hours later. A refused click on "Check for updates" also moves the next check of the timer.
- After any other failure, the next check comes after 24 hours or at the next start.
- The feed downloads the file of the release for this build (`ReleaseFeed::download`): the release file whose name ends with the suffix that the bin gives (`-macos-arm64.dmg`, `-windows-x64-vulkan-setup.exe`, `-windows-x64-cuda-setup.exe` with the `cuda` feature).
  - It reads the release of the tag (`/releases/tags/vX.Y.Z`) and stops when the file has no SHA-256 `digest`.
  - When no file or more than one file of the release ends with the suffix, the download fails.
  - The file goes to `TypeAlike-update` in the temporary folder. A download with another SHA-256 digest fails. A download that grows past the `size` of the file in the release stops and fails. A failed download leaves no file.
  - On macOS, the feed then copies `TypeAlike.app` out of the disk image (`hdiutil attach`, `ditto`).
  - The row shows "Downloading version X.Y.Z…".
- After the download, the controller installs the release (`ReleaseFeed::install`) and quits (`Shell::quit`, after a save of the earlier writing).
  - While a model download runs, the install waits until it ends, because the quit stops it. The row then shows that the version installs when the model download ends.
  - On macOS, the new app replaces the bundle that runs, and the old bundle goes to `TypeAlike-update`. A shell in its own process group waits until TypeAlike quits, then opens the new app. launchd stops the process group of a launch agent when it quits.
  - On Windows, the installer runs with `/VERYSILENT`. It waits up to 30 s until TypeAlike quits (`InitializeSetup`, `AppMutex`), and starts the new version after the install (`[Run]`, `skipifnotsilent`).
- A failed download or install shows that TypeAlike cannot install the version, with "Try again", which checks again.
- When the user turns the switch off during the download, the version does not install, and the row shows that it is available.
- Each start of TypeAlike removes `TypeAlike-update`. A file that the installer still holds stays until the next start.
- On macOS, each release has the same self-signed certificate (`packaging/macos/build-dmg.sh`), so the permissions stay after an update. After an update from a release with an ad-hoc signature, the new version opens the setup with only the permission step.

### Third-party software

- The section "Third-party software" lists each third-party library of the build (`Services::libraries`), with its license and its version, and "Show license".
- "Show license" replaces the list with the text of each license file of the library, and "Back to the list" shows the list again.
- `packaging/build_licenses.py` writes the list of each build (`crates/typealike/src/platform/<os>_licenses.rs`) from `cargo metadata`: the normal dependencies of the bin for the target, without the build and the dev dependencies, and the license files of each package.
  - A package without a license file gets the MIT license file of its repository from `packaging/licenses`.
  - The llama.cpp in `llama-cpp-sys-2` adds its `LICENSE`, and the Windows build adds the license of the Fluent UI System Icons.
- CI runs the script and fails when the files change. Thus a change of the dependencies needs the script.

## Setup

- The setup (`setup`) is a window of its own that shows at each start while `Settings::setup` is `Setup::Needed` (`Controller::on_launch`).
- Until the user finishes it, "Settings" of the tray and a missing permission also open it.
- After the setup, a missing permission opens the setup with only the permission step (`SetupFlow::permission_only`), with the same title, body and rows.
  - It shows no step progress (`SetupView::progress` is `None`) and no Back button.
  - Its default button is "Done". Done works only after the user gives Accessibility. It closes the window and changes no setting (`SetupOutcome::Done`).
  - A close by the user also ends it. The next missing permission opens it again.
- Next waits for the Accessibility permission on the permission step.
- On the model step, Next waits until a model is on the computer or a model downloads (`ModelDownload::Running`). Finish on the ready step has the same rule. Thus the download runs while the user does the next steps. A failed or canceled download without a model turns Next off again.
- A close by the user (`Controller::on_setup_closed`) keeps the setup to do, and the setup starts again at its first step. The model download goes on.
- Welcome and the ready step are frame pages: they show no progress. The progress (`SetupView::progress`) counts only the steps between them, five on each OS.
- Each step between them belongs to a chapter, and shows its name in small text above the title (`SetupView::chapter`): "Privacy" (what suggestions can use, the permissions), "Model", "About you" (the languages, the name and the notes) and "Suggestions". Welcome, the ready step and the setup with only the permission step have no chapter.
- The footer shows the state of the model download between the dots and the buttons (`SetupView::download`, `DownloadLine`):
  - "Downloading the model: 42%" while a model downloads, on each step except the model step, whose row shows the progress.
  - "The model is ready." after the first model download of the setup finished (`SetupFlow::on_first_model_downloaded`), until the setup ends. A model that was on the computer before the setup shows no line.
  - "The model download failed. Try again at the end of the setup." only on the steps between the model step and the ready step. On an earlier step, the model step itself shows the failed row with "Try again".
  - The model step, the ready step that shows the model row, and the setup with only the permission step show no line.
- The ready step has one message for each state (`SetupView::ready`, `ReadyState`):
  - A model on the computer (`Ready`): "TypeAlike is ready" and where to try it.
  - A model downloads (`Downloading`): "TypeAlike is almost ready", and suggestions start when the download ends. Finish closes the window, and the first downloaded model becomes the suggestion model as usual.
  - No model and no download (`ModelMissing`): "TypeAlike is almost ready", the reason, and the rows of the recommended model with its Download button, without the section footer. Finish waits.
- The platform shows the picture of the model on the ready step until the state is `Ready`, and then the check. When the first download ends while the ready step shows, the state changes to `Ready`, and the check lands.
- The intro plays only the first time that a full setup opens while TypeAlike runs (`Controller` field `setup_opening`, `SetupView::opening`). A close and a reopen, Back to Welcome and a second reset in the same run show Welcome without it. The permission-only setup never plays it.
- Each platform renders `SetupView` with the row renderers of the settings window.
- Only Welcome, the permission and the ready step have a body below the title (`SetupView::body`), because the rows of the other steps tell what they are for.
- Welcome is a hero screen: the app icon, the title, one sentence and the practice of Tab (`SetupView::practice`), with no rows. Its language menu is outside the content (`SetupView::language_menu`), and each platform shows it at the leading edge of the footer, where the other steps show the dots. The other steps have no language menu.
- Each step fits in the window without a scroll bar in each language of the UI, with one or two languages in the step of the languages.
- Where the languages follow the OS (macOS), the setup has no step of the languages, and the permission step takes its place in the count.

### Practice of Tab

- The welcome step shows a practice field (`Practice`, the state `TabPractice` in `SetupFlow`). It runs without a model: core knows the start text and the one suggestion of each language (`setup-practice-start`, `setup-practice-suggestion`).
- The field shows the start text, the caret, and the suggestion after it in gray. The user presses Tab and types the suggestion one word at a time. The suggestion has no final period, so three presses of Tab type it in each language.
- The state is the text that the user added after the start text. The phase (`PracticePhase`) comes from it:
  - `Start`: nothing added. The hint is "Try it: press Tab to type the next word."
  - `Partway`: a part of the suggestion typed, and the rest shows. The hint is "Press Tab again for each word."
  - `Off`: a letter that is not in the suggestion, so no suggestion shows. The hint is "Any other key works as usual. Delete the extra letters to see the suggestion again."
  - `Done`: the whole suggestion typed. The hint is "That is how it works in every app. You keep only the words you want.", and the button "Try again" shows.
- The platform reports each key of the field (`SettingsInput::KeyPressed`). Its `Debug` hides the typed character.
  - Tab types the next word of the suggestion (`split_next_part`). A held Tab (`Press::Repeat`) types nothing.
  - A letter types itself, up to 30 added characters. A letter of the suggestion keeps the rest of it. Any other letter hides it. Letters match by plain character equality, and a control character or a dead key types nothing.
  - Backspace deletes the last added character, never the start text.
  - After `Done`, keys change nothing until "Try again".
- Tab goes to the field only while a suggestion shows (`Practice::takes_tab`). Else Tab moves the focus. Shift+Tab and Escape leave the field, and Return presses "Start setup". The platforms route these keys.
- The practice is never a gate: "Start setup" and Return work in each phase.
- The practice keeps its state across Back and Next. It starts again on a close of the window, on "Try again", and on each change of the UI language (`SetupFlow::restart_practice`).
- What a screen reader says (`Practice::announcement`): "Suggestion: …" with the shown part of the suggestion while it shows, else the hint.

### Steps

In the order of `SetupStep`:

1. Welcome: one sentence about what TypeAlike does, the practice of Tab, and the language menu in the footer.
2. What suggestions can use ("Privacy"): the switches of the earlier writing, the copied text, the screen text and the screen text from recent apps (with the descriptions of the Copied and screen text pane, and the same rule that shows the last switch only while the screen text switch and the earlier writing switch are on), and below them: TypeAlike uses the internet only to find and download models, to download dictionaries, and to get new versions of TypeAlike. It comes first because it builds trust, and before the permission step, which asks for the screen capture only while the screen text switch is on.
3. The permissions ("Privacy"), only on an OS that asks for Accessibility: Accessibility, and Screen & System Audio Recording while the screen text switch is on. It comes before the model step, because the screen capture asks to quit TypeAlike, which stops a download.
4. The model ("Model"), from top to bottom:
   - the backend menu
   - the recommended row, or "Checking the graphics card…" while the read of the GPU memory runs. The section footer tells that the user can continue while the model downloads.
   - the menu of the suggestion model while a model is downloaded
   - last, a quiet link "Search for other models" (`Row::Link`), an option that most users do not need. The link shows the model browser (`ModelsPane::browser_sections`) in place of the recommended row until the step changes.
5. The languages ("About you"), only where the user picks them (Windows): the section of the languages of the Writing languages pane, without its footer.
6. The name and the notes with their examples ("About you"). It is the longest step, so the download runs behind it.
7. How suggestions work ("Suggestions"): the section of the Suggestions pane. The step comes after the model step, because the backend of that step limits the suggestion length.
8. The ready step: where to try TypeAlike, where its icon is, and "Open at login", on by default, which applies at the finish. Its title and body follow the state of the model.

## UI languages

- The texts of the UI (`localization`) come from a Fluent file for each language (`crates/typealike_core/locales/<tag>/typealike.ftl`): English (`en-US`, the source texts), Spanish (`es`), Brazilian Portuguese (`pt-BR`), French (`fr`), German (`de`) and Italian (`it`).
- `UiLanguage::for_preferred` picks the first preferred language of the user that has a file, with the rule of the spelling dictionaries (`language::closest_languages`), else English.
- `Translations` gives the text of a message with its named arguments (`MessageArgument`).
- A test makes sure that each file has each message of English one time, with the same arguments.
- In a debug build, a message that the file does not have, or an argument that a message needs and does not get, panics.
- Each pane, the tray menu, the badge and the badge menu take their texts from `Translations`, and each view gives the language of its texts (`SettingsView::language`, `TrayView::language`, `BadgeMenu::language`).
- A number with a fraction (`MessageArgument::Decimal`) gets the decimal separator of the language, and the Models pane writes the units of a size through the messages.

### Language menu

- The platform gives the language at start (`Startup::ui_language`).
- The language menu of the General pane (`GeneralPane::language_section`) and of the footer of the Welcome step of the setup (`GeneralPane::language_picker`) replaces it: "System language", then the name of each language in that language (`UiLanguage::native_name`).
- In the footer of Welcome, the menu shows without its label. Its label "Display language" is its name for screen readers, and its description is its tooltip.
- A pick shows the panes, the setup and the tray in the new language at once, and notes that are an example take the text of that example in the new language.
- The settings file keeps the pick (`ui_language`, `null` for the system language).
