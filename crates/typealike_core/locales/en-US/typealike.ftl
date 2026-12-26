## The tray menu on Windows, the menu bar menu on macOS and the first entry of the badge menu.

menu-pause = Pause suggestions
menu-resume = Resume suggestions
menu-settings = Settings…
menu-quit = Quit TypeAlike

## The name of TypeAlike and its status, in the tooltip of the tray icon and for screen readers at the badge.

status-active = TypeAlike
status-paused = TypeAlike (paused)
status-off-here = TypeAlike (off here)
status-energy-saver = TypeAlike (off while the computer saves energy)
status-game = TypeAlike (off while you play a game)
status-full-screen = TypeAlike (off while an app fills the screen)
status-gpu-memory = TypeAlike (off while the graphics card is full)

## The menu of the badge at the caret. The page of an app in the Apps and websites pane uses the same texts for its rows, below a heading with the name of the app. $app is the name of an app, and $host is the host of a website, such as mail.example.com.

badge-app-suggestions = Show suggestions in { $app }
badge-site-suggestions = Show suggestions on { $host }
badge-private-windows = Stop suggestions in private windows
badge-app-screen-text = Use screen text in { $app }
badge-app-earlier-writing = Earlier writing in { $app }

## The choices of the earlier writing of an app, on the page of the app in the Apps and websites pane and in the badge menu.

history-scope-off = Off
history-scope-this-app = Only this app
history-scope-all-apps = All apps

## The list of apps in the Apps and websites pane, and the page of one app that opens from the list. The page has a back button, the name of the app as its heading, and three rows with the texts of the badge menu. $app is the name of an app.

app-list-heading = Apps
app-list-empty = No suggestion showed in an app yet.
app-list-footer = When a suggestion shows in an app for the first time, TypeAlike adds the app to this list.
# The name that screen readers say for the button at the end of each row of the list of apps. The button opens the page of the app. It is also the tooltip of the button.
app-list-open = Change settings for { $app }
# A link on the Earlier writing pane and on the Copied and screen text pane. It opens the Apps and websites pane, where each app has its own page.
app-list-link = Change settings for each app
app-page-back = Back to apps
# Shows on the page of an app while “Use screen text” is off on the Copied and screen text pane. The button turns it on for all apps.
app-page-screen-text-off = Screen text is off in all apps.
app-page-turn-on-screen-text = Turn on screen text
# Shows on the page of an app while “Use earlier writing” is off on the Earlier writing pane. The button turns it on for all apps.
app-page-earlier-writing-off = Earlier writing is off in all apps.
app-page-turn-on-earlier-writing = Turn on earlier writing
app-page-footer = TypeAlike keeps the earlier writing encrypted on this computer. With “Only this app”, the earlier writing of this app helps only in this app. The apps with “All apps” share their earlier writing. When you select “Off”, TypeAlike deletes the earlier writing of this app.

## The General pane of the settings window.

general-title = General
general-autostart = Open at login
# The description of “Open at login” in the last step of the setup.
general-autostart-description = TypeAlike starts each time you log in, so you do not need to start it yourself.
general-language = Display language
general-language-description = Suggestions stay in the language of your text.
# The first entry of the language menu. The other entries are the names of the languages, which stay the same in each language.
general-language-system = System language
general-reset = Reset all settings
general-reset-description = All settings go back to their defaults, and the setup opens again. Your downloaded models and your earlier writing stay.
general-reset-confirm = Press again to reset

## The Suggestions pane of the settings window. The step of the setup about suggestions also shows its settings.

suggestions-title = Suggestions
general-length = Suggestion length
general-length-description = A shorter suggestion shows sooner.
general-length-very-short = Very short
general-length-short = Short
general-length-medium = Medium
general-length-long = Long
general-length-very-long = Very long
general-length-processor-note = When the model runs on the processor, suggestions are short or very short, so that they show sooner.
general-sentence-end = Stop at the end of a sentence
general-sentence-end-description = A suggestion ends after the first sentence that it finishes.
general-sentence-end-off-note = Suggestions are often wrong after the first sentence. Turn on this switch to stop them there.
general-display = Show words early
general-display-description = Each word of a suggestion shows as soon as the model writes it. The first word then shows sooner, but the suggestion grows while you read it.
general-typo-fix = Fix typos
general-typo-fix-description = When a word that you type looks like a typo, the suggestion shows the correct word. Press Tab to type it. A rare name can also look like a typo and get a wrong fix or no suggestion.

## The Writing languages pane of the settings window, only on Windows, and the step of the setup that shows its list. The menu “Add a language” lists the names of the languages, which stay the same in each language.

languages-title = Writing languages
languages-footer = TypeAlike checks the spelling of each suggestion in the languages that you write.
languages-heading = Your languages
languages-add = Add a language
languages-add-description-download = When this computer has no dictionary for a language, TypeAlike downloads one.
# The first entry of the menu "Add a language". It adds no language.
languages-add-choose = Choose a language
languages-remove = Remove
languages-no-dictionary = TypeAlike cannot check the spelling of this language.
languages-error-offline = TypeAlike cannot download the dictionary. Check your internet connection.
languages-error-server = TypeAlike cannot get the dictionary now. Try again later.
languages-error-storage = TypeAlike cannot save the dictionary on this computer. Make sure that the disk has free space.

## The menu of the suggestion model and its status, in the Models pane. Before the first download, the note “model-needed” can also show on the General pane.

model-menu = Suggestion model
model-menu-select = Select a model
model-menu-none = No downloaded models
model-needed = TypeAlike needs a model to write suggestions. Download the recommended model below.
model-recommended = Recommended for this computer
model-recommendation-unknown-gpu = TypeAlike cannot read the memory of the graphics card, so it recommends a model that fits most graphics cards.
model-starting = Starting the model…
model-paused = Suggestions are paused. To resume them, select “Resume suggestions” in the TypeAlike menu.
model-energy-saver = Suggestions are off while the computer saves energy. To use them now, turn off “Stop in energy saver”.
model-game = Suggestions stopped to free memory for a game. They start again when you type in a text field.
model-full-screen = Suggestions stopped to free memory for an app in full screen. They start again when you type in a text field.
model-gpu-memory = Suggestions stopped to free memory of the graphics card for other apps. They start again when the apps use less memory and you type in a text field.
model-idle = Suggestions stopped to free memory, because you did not type or click for some time. They start again when you type in a text field.
model-error-missing = TypeAlike cannot find the model file. Download the model again.
model-error-invalid = TypeAlike cannot use this model. The file can be damaged, or of a type that TypeAlike does not support. Download it again, or select another model.
model-error-too-large = The model does not fit in the free memory of the graphics card. Select a smaller model.
model-error-hardware = TypeAlike cannot run the model on this graphics card. In “Run the model on”, select another choice.
model-error-no-model = Select a model first.
model-error-text-too-long = The text is too long for this model. Use shorter text.
model-error-failed = TypeAlike could not write a suggestion. Try again.
model-error-superseded = TypeAlike stopped this suggestion to write a newer one.

## The Models pane of the settings window. $developer is the company that made a model, such as Google. $owner is the account on Hugging Face that shares a model. $query is the text that the user searched for.

models-title = Models
models-footer = A model on this computer writes the suggestions. The text that you type in other apps never leaves this computer.
models-model-description = A smaller model is faster and needs less memory, but its suggestions are wrong more often.
models-hardware = Run the model on
models-hardware-description = A graphics card runs the model faster than the processor, but the whole model must fit in its memory.
models-hardware-processor = Processor (CPU)
models-hardware-graphics-card = Graphics card (Vulkan)
models-hardware-nvidia = NVIDIA graphics card (CUDA)
# The link below the lists of models, and in the model step of the setup. It opens the search of Hugging Face.
models-search-other = Search for other models
# The back button of the search of Hugging Face. It shows the Models pane again.
models-back-to-models = Back to models
models-search = Search Hugging Face
models-search-placeholder = Name of a model
models-search-button = Search
models-recommended-heading = Recommended models
models-developer = By { $developer }
models-developer-recommended = By { $developer } · Recommended for this computer
models-searching = Searching Hugging Face…
models-results-heading = Results for “{ $query }”
models-results-footer = The list shows only the models that TypeAlike can use. The models with the most downloads are at the top.
models-no-results = No models on Hugging Face match “{ $query }”. Try other words.
models-owner = By { $owner }
models-owner-gated = By { $owner } · TypeAlike cannot download this model
models-show-files = Show files
models-back-to-results = Back to results
models-files-loading = Getting the list of files…
models-files-footer = Each file is the same model in a different size. A smaller file runs faster, but its suggestions are wrong more often. If you are not sure, select a Q4_K_M file.
models-no-files = This model has no files that TypeAlike can use.
models-downloaded-heading = Downloaded models
models-download = Download
models-cancel-download = Cancel download
models-canceling = Canceling the download…
models-delete = Delete
models-try-again = Try again
models-error-offline = TypeAlike cannot connect to Hugging Face. Check your internet connection.
models-error-account = TypeAlike cannot download this model, because it needs a Hugging Face account. Select another model.
models-error-not-found = Hugging Face cannot find this model. Search for the model again.
models-error-server = Hugging Face is not available. Try again later.
models-error-response = Hugging Face sent an incorrect response. Try again later.
models-error-storage = TypeAlike cannot save the model. Make sure that the disk has free space.
models-error-canceled = The download stopped before it finished.

## The numbers of the Models pane. $count is a count of downloads: a whole number below one thousand, else a number of thousands, millions or billions, with one digit after the decimal separator when it is not zero, such as 1.2 or 15. $percent is a whole number from 0 to 100. $size is a file size: a whole number of bytes, kilobytes or megabytes, or a number of gigabytes with one digit after the decimal separator, such as 2.5.

models-downloads =
    { $count ->
        [one] { $count } download
       *[other] { $count } downloads
    }
models-downloads-thousands = { $count }K downloads
models-downloads-millions = { $count }M downloads
models-downloads-billions = { $count }B downloads
models-download-progress = { $percent }% downloaded
models-size-bytes =
    { $size ->
        [one] { $size } byte
       *[other] { $size } bytes
    }
models-size-kilobytes = { $size } KB
models-size-megabytes = { $size } MB
models-size-gigabytes = { $size } GB

## The Apps and websites pane of the settings window.

suggestion-places-title = Apps and websites
suggestion-places-websites = Websites
suggestion-places-no-websites = No suggestion showed on a website yet.
suggestion-places-websites-footer = When a suggestion shows on a website for the first time, TypeAlike adds the website to this list.
suggestion-places-private-windows = Stop in private windows
suggestion-places-private-windows-description = In a private or incognito window of a web browser, TypeAlike shows no suggestions, reads no screen text and saves nothing that you type.

## The Copied and screen text pane of the settings window. The setup step “Choose what suggestions can use” also shows the two screen text switches with their descriptions.

screen-text-title = Copied and screen text
screen-text-clipboard = Use copied text
screen-text-clipboard-description = Suggestions can use the text that you copy. TypeAlike reads it only while you use a text field, and does not save it.
screen-text-switch = Use screen text
screen-text-switch-description = Suggestions can use the text near the field where you type, such as the last messages of a chat. With your earlier writing, TypeAlike also saves some words of the messages that you answer.
# A switch below “Use screen text”. It shows only while “Use screen text” is on. “Recent apps” are the apps that the user used in the last few minutes, before the app where they type now.
screen-text-previous-app = Use screen text from recent apps
screen-text-previous-app-description = Suggestions can use the text of the apps that you used in the last few minutes. This works between apps with earlier writing set to “All apps”. TypeAlike does not save this screen text, and never reads password managers, private windows or sign-in windows.
# A switch below “Use screen text from recent apps”. It shows only while that switch is on. A “terminal” is a window or a panel for typed commands, such as the Terminal app or the terminal of a code editor.
screen-text-recent-terminals = Use terminal text in other apps
screen-text-recent-terminals-description = Suggestions in other apps can use the text that a terminal showed in the last few minutes, such as test results. This includes the terminal of a code editor, and terminal apps with earlier writing off. A terminal can show passwords and secret keys, and suggestions can then contain them.
screen-text-permission = Some apps do not give their text to TypeAlike. To read their text from an image of the window, TypeAlike needs the Screen & System Audio Recording permission.
screen-text-open-system-settings = Open System Settings
screen-text-footer = TypeAlike reads the copied text and the screen text only on this computer.

## The About you pane of the settings window, and the step of the setup about the user.

about-you-title = About you
personalization-name = Your name
personalization-name-description = Suggestions can use your name, for example to sign an email.
personalization-notes-example = Start from an example
# The description of “Start from an example” in the step of the setup about the user.
personalization-notes-example-description = Select the example that is closest to how you write. Then change the notes below.
personalization-notes = Notes about you
personalization-notes-description = Write a few short facts that help suggestions, such as your job and your languages. Start each fact with “I”, for example “I keep my emails short.”

## The Earlier writing pane of the settings window. The setup step “Choose what suggestions can use” also shows “Use earlier writing”.

earlier-writing-title = Earlier writing
earlier-writing-footer = TypeAlike does not save the text of password fields.
personalization-history = Use earlier writing
personalization-history-description = TypeAlike saves the text that you write in an encrypted file on this computer. Suggestions then use your words and your style. When you turn this off, the saved text stays until you delete it at the bottom of this page.
personalization-kept-texts = Text to save
personalization-kept-texts-description = TypeAlike saves your text when you finish it, for example when you send a message.
personalization-kept-texts-accepted = Only text where you used a suggestion
personalization-kept-texts-all = All text
personalization-reply-words = Learn from the messages that you answer
personalization-reply-words-description = In a chat or an email, TypeAlike also saves some words of the message that you answer. Suggestions then use your earlier answers to similar messages. When you turn this off, TypeAlike deletes these words.
personalization-word-choice = Word choice
personalization-word-choice-description = Suggestions use more of the words that you often write. A stronger setting gives more of your words, but suggestions are then wrong more often.
personalization-word-choice-off = Off
personalization-word-choice-light = Light
personalization-word-choice-medium = Medium
personalization-word-choice-strong = Strong
personalization-word-choice-needs-history = To use this setting, turn on “Use earlier writing”.
personalization-delete-description = TypeAlike deletes all the text that it saved. You cannot undo this.
personalization-delete = Delete all earlier writing
personalization-delete-confirm = Press again to delete

## The Energy saving pane of the settings window.

energy-saving-title = Energy saving
# The footer below the stops. “Stop in energy saver” is not a stop to free memory, and its own description tells when suggestions start again.
energy-saving-footer = After suggestions stop to free memory, they start again when you type in a text field.
energy-saving-idle-timeout = Stop after a time without use
energy-saving-idle-timeout-description = When you do not type or click for this time, suggestions stop to free memory.
energy-saving-idle-timeout-off = Off
energy-saving-idle-timeout-15 = 15 minutes
energy-saving-idle-timeout-30 = 30 minutes
energy-saving-idle-timeout-60 = 60 minutes
energy-saving-energy-saver = Stop in energy saver
energy-saving-energy-saver-description = While energy saver or Low Power Mode is on, suggestions stop to save power. They start again when it goes off.
energy-saving-energy-saver-stopped = Suggestions are off while the computer saves energy.
energy-saving-game = Stop during games
energy-saving-game-description = While you play a game, suggestions stop to free memory for the game.
energy-saving-full-screen = Stop in full screen
energy-saving-full-screen-description = While an app fills the whole screen, such as a video or a game, suggestions stop to free memory.
# A switch that shows only when the model runs on a graphics card with memory of its own (Vulkan or CUDA). Other apps, such as a game, use the same memory.
energy-saving-gpu-memory = Stop when the graphics card is full
energy-saving-gpu-memory-description = While other apps, such as a game, use almost all the memory of the graphics card, suggestions stop to free memory for them. They start again when the apps use less memory.
energy-saving-preparation = Prepare suggestions early
energy-saving-preparation-description = When you go to a text field, the model reads the text in it at once. The first suggestion then shows sooner, but this uses more power.

## The Permissions pane of the settings window. It shows only on an OS that asks the user for permissions (macOS). The labels are the names of the permissions in System Settings.

permissions-title = Permissions
permissions-accessibility = Accessibility
permissions-accessibility-description = TypeAlike needs this permission to read the text where you type and to type a suggestion when you press Tab. Without it, no suggestion shows.
permissions-screen-recording = Screen & System Audio Recording
permissions-screen-recording-description = Some apps do not give their text to TypeAlike. With this permission, TypeAlike reads their text from an image of the window. Suggestions also work without it.
permissions-granted = Allowed
permissions-give-access = Give access
permissions-footer = When System Settings asks you to quit and reopen TypeAlike, do it, so that TypeAlike can use the new permission.

## The About pane of the settings window: the version of TypeAlike, the check for a newer version, its install and the licenses of the third-party software. $version is a version number, such as 0.4.0.

about-title = About
about-version = TypeAlike { $version }
about-check-for-updates = Check for updates
about-checking = Checking for updates…
about-up-to-date = This is the newest version.
about-update-available = Version { $version } is available.
about-download = Download
about-check-failed = TypeAlike cannot check for updates. Check your internet connection.
about-try-again = Try again
about-keep-up-to-date = Keep TypeAlike up to date
about-keep-up-to-date-description = TypeAlike checks for a new version once a day. It installs the new version and starts again.
about-downloading = Downloading version { $version }…
about-install-waiting = Version { $version } installs when the model download ends.
about-installing = Installing version { $version }…
about-install-failed = TypeAlike cannot install version { $version }.
about-source-code = Show the source code
about-footer = TypeAlike is free software under the GNU General Public License, version 3 or later.
about-libraries-heading = Third-party software
about-libraries-footer = TypeAlike contains this open-source software. Each library has its own license.
about-show-license = Show license
about-back-to-libraries = Back to the list

## The examples of the notes about the writer, in the menu “Start from an example” of the About you pane and of the setup. The text of each example goes into the notes, in the first person, and the model reads it.

notes-example-own = Your own notes
notes-example-general = Everyday writing
notes-example-general-text = I write clear and friendly messages. I keep the tone of the conversation.
notes-example-work = Work emails
notes-example-work-text = I write emails and messages at work. I use a polite and professional tone, and I keep my messages short and clear.
notes-example-support = Customer support
notes-example-support-text = I answer questions from customers. I am friendly and patient, and I give clear steps that solve the problem.
notes-example-chats = Chats with friends and family
notes-example-chats-text = I chat with friends and family. I write short and casual messages.
notes-example-study = School and study
notes-example-study-text = I am a student. I write essays, notes and emails to my teachers in a clear and correct style.
notes-example-software = Software development
notes-example-software-text = I am a software developer. I write code reviews, bug reports and technical documents. I use the exact names of code and tools.

## The setup, which shows when TypeAlike starts for the first time and after a reset of the settings. After the welcome, the steps are in four chapters, and then the last step shows. “Privacy” has what suggestions can use and the permission on macOS. “Model” has the model download. “About you” has the writing languages on Windows, and the name and the notes. “Suggestions” has how suggestions work. Each step of a chapter shows the chapter name in small text above its title. After the setup, it shows only the permission step when TypeAlike lacks a permission. $number is the number of the step, and $count is the number of steps between the welcome and the last step. $percent is a whole number from 0 to 100. The welcome step has a practice field: the start text, then the suggestion after it in gray, and a key cap. The user presses Tab to type the suggestion one word at a time, and a hint below the field tells what to do next.

setup-window-title = TypeAlike setup
setup-progress = Step { $number } of { $count }
setup-chapter-privacy = Privacy
setup-chapter-model = Model
setup-chapter-you = About you
setup-chapter-suggestions = Suggestions
setup-back = Back
setup-continue = Continue
setup-start = Start setup
setup-finish = Finish setup
# The default button of the setup that shows only the permission step. It closes the window after the user gave the permission.
setup-done = Done
setup-welcome-title = Welcome to TypeAlike
setup-welcome-body = As you type in any app, TypeAlike suggests the next words.
setup-practice-start = Thanks for the quick reply. I will send you the
# The suggestion after the start text. It has no final period, and it has exactly three words, so that three presses of Tab type it.
setup-practice-suggestion = report by Friday
setup-practice-key = Tab
# The name of the practice field for screen readers.
setup-practice-label = Practice field
setup-practice-hint-start = Try it: press Tab to type the next word.
# While the user typed a part of the suggestion, and the rest of it shows.
setup-practice-hint-partway = Press Tab again for each word.
# After a letter that is not in the suggestion, which hides the suggestion. It names no key, because the key that deletes a letter has another name on each OS.
setup-practice-hint-off = Any other key works as usual. Delete the extra letters to see the suggestion again.
# After the user typed the whole suggestion.
setup-practice-hint-done = That is how it works in every app. You keep only the words you want.
# The button that starts the practice again, after the user typed the whole suggestion.
setup-practice-again = Try again
# What a screen reader says when the suggestion shows. $suggestion is the part of the suggestion that shows, in the language of the UI.
setup-practice-spoken = Suggestion: { $suggestion }
setup-model-title = Download the model
setup-model-select-title = Select the model
# Below the recommended model on the model step. The user can press “Continue” while the model downloads.
setup-model-footer = TypeAlike needs this model to write suggestions. You download it once, and you can continue while it downloads.
# The status line in the footer of the setup while the model downloads. The model step does not show it, because its row shows the progress.
setup-download-running = Downloading the model: { $percent }%
setup-download-finished = The model is ready.
# The status line after the model download failed. The last step then shows the model again with its button.
setup-download-failed = The model download failed. Try again at the end of the setup.
setup-model-checking = Checking the graphics card…
setup-permission-title = Give TypeAlike access to text fields
setup-permission-body = Click “Give access”. Then turn on TypeAlike in System Settings, and come back to this window.
setup-languages-title = Choose your writing languages
setup-about-title = Tell TypeAlike about you
setup-sources-title = Choose what suggestions can use
setup-history-description = TypeAlike saves what you write in an encrypted file on this computer. Suggestions then use your words and your style. You can delete this text on the Earlier writing page.
setup-sources-footer = TypeAlike uses the internet only to find and download models, to download dictionaries, and to get new versions of TypeAlike. It does not save the text of password fields.
setup-suggestions-title = Choose how suggestions work
setup-ready-title = TypeAlike is ready
setup-ready-body = Try it now in any app, such as your email or a chat.
setup-almost-ready-title = TypeAlike is almost ready
# The last step while the model downloads. The footer line shows the progress.
setup-almost-ready-body = Suggestions start when the model download ends. Then try them in any app, such as your email or a chat.
# The last step when no model is on the computer and no download runs. The recommended model shows below this text, with its button.
setup-model-missing-body = TypeAlike needs a model to write suggestions. Download the model below to finish the setup.
setup-tray-notification-area = TypeAlike stays in the notification area of the taskbar. Use its icon to pause suggestions or to open the settings.
setup-tray-menu-bar = TypeAlike stays in the menu bar. Use its icon to pause suggestions or to open the settings.
