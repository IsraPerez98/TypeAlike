# Prompt and screen text

What the model reads for each request (`typealike_core`: `prompt`, `place`, `screen`). A change to the strings of the prompt (`crates/typealike_core/src/prompt.rs`) needs a `prompt_eval` run (the `prompt-eval` skill). A change to a label or to the heading also needs the same change in the copy of `replay_eval` (`crates/typealike_llm/examples/replay_eval/sections.rs` and `rows.rs`), which splits the prompts of a suggestion log into their sections.

## Sections of the prompt

The prompt is in the first person. It has these sections:

- A fixed frame that the user cannot edit.
- The notes about the writer from the About you pane.
  - When the settings file has no notes, the default notes in the first person, from the Fluent files in the language of the UI.
  - The menu "Start from an example" (`NotesExample`) puts the notes of an example for a kind of writing into the field, and shows "Your own notes" for notes that are no example.
  - When the notes are the text of an example in any language of the UI, such as the default notes, the writer did not write them. Thus they are also a frame line, which a suggestion must not copy (`NotesOrigin`, `docs/core/suggestions.md`). The engine finds where the notes come from once for each change of the notes.
- The name of the writer.
- The place line.
- The screen of the previous app ("Screen of the previous app").
- The text around the caret.
- The clipboard.
- The screen text.
- A heading just before the text before the caret.

Each section has a budget of estimated tokens. The whole preface has at most 2000 (`PREFACE_TOKENS`) without the older screens of the previous apps, and the text before the caret can use the rest of the context. The sections take the budget in this order, each up to its own cap:

- The frame.
- The notes: 300.
- The name: 20.
- The text after the caret: 300 in an email app or web mail, 100 in other places. In an email reply, the quoted message that the user answers is in the field after the caret. A platform reads at most 900 characters after the caret (`MAX_CHARS_AFTER_CARET`).
- The place line: 40 for the window title, 40 for the name of the field and 40 for its hint.
- The screens of the previous apps: 300 for the lines of one app, and 600 for all of them on a graphics card (`Settings::previous_screens_tokens`). On the CPU, only the app that the user used last can show, with at most 300 tokens.
  - The newest screen takes its budget from the 2000 tokens: all of it or none of it. The older screens come on top of the 2000 tokens, so they take no text from the screen, the earlier writing or the clipboard. Without room for the newest screen, the prompt shows none.
- The screen text: 800 on a graphics card (`Settings::screen_tokens`). On the CPU, 500 when TypeAlike prepares the prompt before the first key (the switch "Prepare suggestions early" on), else 300. More screen text is too slow to decode on the CPU at the first key. In a chat or an email app, the lines of the last prompt can use 25 percent more ("Order of the lines").
- The last line above the field that holds a letter one more time, only when the whole line fits and the prompt knows the row of the caret ("Field that hides its text").
- The earlier writing: 320.
- The clipboard: 170.

While the suggestion log is on, core gives a fact for each new preface of a session (`log_facts::NewPreface`). It changes no prompt.

- A preface that did not change gives no fact.
- `number` counts the prefaces of a run, also the ones that wait. The outcome of a suggestion names the preface of its request (`docs/core/suggestions.md`, "Suggestions that do not show").
- `cause` is `SessionStart` (a key, or the preparation before the first key), `ScreenText` (a read of the screen answered during the session), `WaitingPreface` (the input settled while a preface waited), `ExampleStep` (a new pick of the examples) or `RelatedApp` (the user typed a word of another app that the preface did not show yet).
- `state` is `InUse`, or `WaitsForSettle` for a preface with few new words ("Screen reads"). At the settle, the engine builds a new preface with its own number.
- `sizes` has the estimated tokens of each part without its label, after the cut to the budget. The size of the earlier writing counts only the texts that got budget.
- `other_apps` has the other apps that the user used in the last minutes ("Screen of the previous app"), as the start of the session found them. Each app has its `rank` in the order of use, and 1 is the app that the user used last.
  - `in_prompt` has each app whose screen the session got: the estimated `tokens` of its lines, the age of its read, and whether the budget of the other apps left out lines (`is_cut`).
  - `left_out` has each app whose screen the session did not get, with one reason (`NoScreenReason`). Thus an empty part of the prompt tells its cause:
    - `SessionScope`, `HistoryScope`, `ScreenTextOff` and `WebsiteOff` are settings: of the app of the session, of the earlier writing of the other app, of its screen text and of its website.
    - `PrivateWindow` and `TypedSecret` are places that TypeAlike does not read.
    - `NoRead`, `ReadNotAnswered` and `ReadWithoutText` are apps without a read: TypeAlike asked for none, the answer did not come before the session, or it had no text. `NoRead` is also a screen that TypeAlike did not keep, such as the screen around a search box.
    - `TooOld` and `NoLines` are reads that a prompt cannot show.
    - `MoreAppsThanLimit` and `NoRoom` are apps that the limit or the budget left out.
    - `Unrelated` is an app that shares no topic word with the text of the user or the newest messages above the field.
- `examples` has each earlier text that the engine picked: its age in days, whether it comes from the same app, the rule that picked it (`ExampleRule`) and its rank in the order of the pick. The rules `TopicInPlace`, `ContextInPlace` and `NewestInPlace` pick texts of the same place.
- `screen_read` is the read that gave the screen text, and `screen_age` the time since its answer. When an OCR gave no lines, it is the read of the tree before it.

The examples of the earlier writing are in `docs/core/earlier-writing.md`. The frame lines (the lines that a suggestion must not copy) are in `docs/core/suggestions.md`, "Suggestions that do not show".

These changes of the prompt did not ship:

- A check of the relevance of the copy, as in Cotabby: a recent copy stays only when it shares a word of at least 3 letters or digits with the text of the field, or when the field has no such word. Measured with Gemma 4 E4B (Metal, 2026-12-03, `--name "Sara Novak"`) on `recall.jsonl`, it harmed 3 `use` cases and helped 1 `ignore` case (sign test p = 0.625).
  - In the harmed cases, the writer refers to a copy that shares no word with the field: "buy the " before the copied product, "an appointment with " before the copied name, and "call the plumber at " before the copied number. Without the copy, the model made up a name or a number.
  - 8 of the 9 `ignore-clip` cases already gave the right word with the copy, so the check had little to gain there. The check failed on the `use` cases, so it got no run on `leaks.jsonl`.
  - A word of a script without spaces between words, such as Chinese, would also never match, because the whole run of characters is one word.
- A format for the terminal apps of the settings (`known_apps`), as "Format: terminal" in the place line. Measured with Gemma 4 E4B (Metal, 2026-12-08), each run against the same run without it:
  - `terminal_shell.jsonl` (its first 28 cases, `--session-start first-key --word-choice medium --dictionary macos:en+macos:es`): 0 helped and 1 harmed. The log probability of the next word changed by +0.053 (95% interval −0.048 to +0.155).
  - `terminal_agent.jsonl` (`--session-start first-key --replay word`): 0 helped and 1 harmed, a shell case. The log probability changed by −0.000 (−0.037 to +0.036).
  - `terminal.jsonl` (`--word-choice medium --replay word`, the same dictionaries): 2 helped and 3 harmed. The log probability changed by +0.036 (−0.015 to +0.086).
- A line with the region of each spelling language. On `regional.jsonl`, it helped 51 cases and harmed 22, but for an en-GB writer it made more leaks and harmed the general sets.
- Three changes of the frame, measured on the 34 `start-` and `clip-` cases of `leaks.jsonl` (Gemma 4 E4B, `--name "Sara Novak" --notes TEXT --word-choice medium`, the first key as the start of the session, the long length without the sentence stop and the character replay). With the frame before them, the model wrote a clipboard echo in 2 cases and a note in brackets after the end of a sentence in 1 case.
  - The clipboard label "Clipboard: " gave echoes in 5 cases.
  - A frame without its list of kinds of text ("for example an email, …") gave leaks in 3 cases and notes in 2.
  - Age labels without brackets ("9 days ago: ") gave echoes in 4 cases and notes in 2.
- Five other wordings of the heading, for a text of one sign or a few letters. After one sign, the model often writes a longer run of signs and then a note in brackets about the text itself, such as "-- (This is the content I am typing)".
  - The set: `leaks_short_text.jsonl`, 114 cases, 78 of them with one sign. The flags are in the `prompt-eval` skill (Gemma 4 E4B, Metal, 2026-12-29, the long length without the sentence stop).
  - The rule before the runs: a wording ships only when it at least halves the completions with a leak (p < 0.05 in the sign test) and does not add cases without a ghost text. No wording did, so none got a run on the other sets.
  - Each opening bracket of a note counts as a leak. This count came after the first three wordings, whose notes had none of the listed words. Without it, "My text up to the cursor:" gave 8 completions with a leak against 21, but still 37 cases without a ghost text against 19.
  - The heading of the app gave 23 completions with a leak, 19 shown leaks and 19 cases without a ghost text. Of the 23, 15 came after "-" (22 cases) and 4 after "." (14 cases).
  - With the default length and the sentence stop, the same heading gave 2, 1 and 44, because the shorter limit cuts the notes. The other wordings got no run with these settings.
  - "My text up to the cursor:" gave 22, 13 and 37.
  - "The text in the field:" gave 32, 28 and 24.
  - "The finished text that I wrote:" gave 29, 23 and 29.
  - "My text:", with a frame and labels that have no word for typing, gave 14, 13 and 38 (18 cases better, 9 worse, p = 0.12).
  - "My message, note or document starts with these words:", with the same frame and labels, gave 13, 11 and 24 (19 cases better, 9 worse, p = 0.087). With these two wordings, the notes came after "." and no longer after "-".
  - A new wording mostly changes the words of the note: "(The cursor is here)", "(The finished text", "(This is where I type)", "(The actual content)". Thus a list of the old labels alone does not find these leaks.
  - Token healing has more effect than the wording. It takes back the typed sign, and the model then writes a longer token in its place, such as "---" for "-". A test build that did not take back one or more ASCII signs at the start of a line kept the wording. It gave 9, 0 and 16 (19 cases better, 5 worse, p = 0.0066).

### Quotes

- The notes, the screen of the previous app, the earlier writing, the clipboard and the text after the caret are in curly quotes after their labels. Each earlier text has a line break before its closing quote (`docs/core/earlier-writing.md`).
- The screen text has no quotes. Each of its parts (below the field, above the field, the last line above the field) starts on the line after its label.
- The reason: the screen text is often the last part before the heading. With quotes, the model often ended the typed text with the closing quote of that part, and the quote then showed at the end of the suggestion.
- A closing quote at the end of a suggestion without an opening quote on its line also goes (`docs/core/suggestions.md`, "Closing quote at the end").
- Measured with Gemma 4 E4B on Metal (2026-11-21), with a name, notes, the medium word choice, the long length and without the sentence stop:
  - The sets: 81 chats where the field holds a finished reply (`chat_end.jsonl` and the `mt-end` cases of `message_times.jsonl`).
  - The mean probability of a closing quote (”, ", », ' or ´) after a period at the end of the reply went from 2.0 percent to 0.03 percent. In 11 chats, it was more than 5 percent before, and in none after.
  - The `mt-end` cases showed a closing quote at the end of 3 of 56 suggestions, and then of none. `chat_end.jsonl` showed none before and after.
  - Other marks gave these probabilities: a line break before the closing quote, as in the earlier writing, 1.5 percent. Straight quotes 3.1 percent, «» 0.45 percent, single quotes 0.9 percent and ´ 0.03 percent.
  - `quotes_needed.jsonl` (22 cases where a quote sign comes next or soon) showed the right quote at the caret in 9 cases, against 7 with quotes.
  - With the word replay, `quotes_needed.jsonl` gave 55 right next words of 117, against 58: 2 helped and 5 harmed (p = 0.45). Each harmed case is a later word after the quote. Two of them were also harmed with a line break before the closing quote, with «» and with ´.
  - `chat.jsonl`: 7 helped and 0 harmed (p = 0.016), and the log probability of the next word went up by 0.69. With the default length and stop: 5 helped and 0 harmed. A closing quote showed in 1 case before and in none after.
  - The `use` cases of `recall.jsonl` gave 1 helped and 1 harmed, 28 `joined` cases of `message_times.jsonl` none, and 41 cases of `conversation.jsonl` 1 helped and 0 harmed.
  - The 45 cases of `leaks.jsonl` with screen lines showed no leak of a label before and after, also with the first key as the start of the session and the word replay.

## Screen of the previous app

- While "Use screen text from recent apps" is on, a session can show the screen text of the last 3 apps that the user used before (`engine/previous_app.rs`). The user often copies a fact from one app into the next, as a cell of a spreadsheet into a chat, or sums up a terminal, a spreadsheet and a web page in one message.
  - An app shows only when it shares a topic word with what the user writes about now (`Engine::other_apps`): the last 3 lines before the caret, and the 3 messages nearest to the field above it (`TOPIC_LINES`). The text of unrelated apps takes the weight from the text of the user, most of all after the first letters ("Measure of the topic words").
    - A topic word has at least 5 letters or digits and is not one of the common words of English and Spanish (`topic_words`). The letter case does not count. The words of the user's name do not count, because they stand in many windows.
    - The two words must be the same. Another form of a word ("orders" for "order") does not count, and a number of 4 digits also does not. A chat and a table in two languages match only through a name or a long number.
    - A settle of the input looks at the typed text again (`Engine::names_another_app`). Thus "The garden center sold" and a short pause add the document about the garden center. TypeAlike then asks for the suggestion that runs or shows again, also when the user typed its first letters. It does not ask again when the last key was a Tab that accepted a part of it.
    - An app that shows stays for the rest of the session, so that the start of the prompt does not change back and forth. While the user types, the text of an app is no news for a prompt that waits ("Preparation of the prompt").
- The engine keeps a list of the apps that the user used in the last 10 minutes, the app with the focus first (`AppScreens`). Each app holds its newest screen read, with the domain of its web page and the time of the read (`Desktop::now`). A focus change in the same app, such as a click, keeps the list.
  - An app has one read, also when the user used two of its windows or two tabs of a browser. The title of a window is no key for a read, because many apps change it while the window stays the same, as a terminal does at each command. Then one window gives its text twice. The engine also cannot read the tab that the user left inside a browser, because the window shows the next tab by then.
  - A prompt shows the lines nearest to the field or the caret, up to 300 estimated tokens, as for the screen text ("Budget of the lines"). The lines of the field stay, because the prompt of the other app does not show that field. In a terminal, they hold the newest output at the bottom: a read of a terminal without a caret gets one at the bottom of its field (`with_newest_output_nearest`).
  - The newest app takes all the lines that it needs up to its 300 tokens. The older apps share the rest of the budget evenly, and a short screen leaves its rest to the other one (`shares_of_budget`). Thus on a graphics card, three full windows get 300, 150 and 150 tokens.
  - A cut part of a screen has at least 50 tokens (`MIN_PART_TOKENS`). When the even share is smaller, the newer one of the two apps takes the rest, or none does. Else the prompt shows a label and a fragment of one line.
  - It keeps nothing without a clock, from an app without an id, from a field that gets no suggestions (`Field::Excluded`, `Field::Control`, a search box, a field of a browser, an address or a subject) or from a private window.
  - It keeps nothing from an app where the screen text of the previous app is off: the main switch or the switch of the previous app is off, the app is off in the list of the screen text, or the app is a password manager, also when the user turned it on in the list (`ScreenTextSettings::allows_previous_app`).
  - It keeps nothing from an app that does not share its earlier writing with all apps: its scope is Off or Only this app, or "Use earlier writing" is off (`docs/core/earlier-writing.md`, "Pools"). A terminal app starts with Off, so it gives its screen only when the user sets it to All apps.
    - A terminal inside another app follows the setting of that app: a terminal that the app draws in its window, as RSCode does, and a terminal panel of web content, as VS Code has. These apps start with All apps, so the prompt of the next app can have the text of such a terminal, also a password that it shows.
  - When the user types a character that is not a space in a field that gets no suggestions, such as a password field of a sign-in window, the engine forgets the kept read of that app.
    - A control character does not count, because no password holds one. macOS gives one for a navigation key: U+001C to U+001F for the arrow keys, U+0001 for Home, U+0004 for End, U+007F for delete forward and U+0010 for a function key. Windows gives one for Control and a letter, such as Control and C.
    - A letter counts, also when it is a shortcut of a web page, such as "j" in a mail app. Core cannot tell such a page from a password field, because both are `Field::Excluded`.
    - A character in a control, such as a digit in a number field, keeps the read (`Field::Control`), because no password goes there. On macOS, the role of the element tells a control. Windows gives no control: a number field is an open field there.
  - When the switch turns off, the engine forgets the kept reads.
- A session that starts in an app gets the reads of the last 3 other apps that have one on a graphics card, and only of the newest one on the CPU (`Settings::max_previous_apps`), when each read is at most 10 minutes old (`MAX_PREVIOUS_SCREEN_AGE`), its app still passes the checks above, and it has lines. The app of the session gives none.
  - A session in an app that does not share its earlier writing with all apps gets none, because that app uses only its own text or no earlier text.
  - It gets no read of a website where the user turned suggestions off, also when the user turned them off after the read.
- Read of the window of an app that the user left:
  - Some apps get no screen read, such as a spreadsheet, where suggestions are off by default, or a web page without a text field. Thus the engine keeps no read of them.
  - Each settle of the input notes the focused app and the time of its first settle. When the focus goes to another app, the app before it becomes an app that the user left.
  - At the first settle in the next app, the engine asks the shell for one read of the front window of the app that the user left (`Shell::read_app_window`, `AppWindow`). It also asks in an app where suggestions are off and in a field that gets no suggestions. Thus a move from a spreadsheet to a web page and then to a chat reads the spreadsheet at the web page, and the web page at the chat.
  - The read of the screen of the focused field comes first. In an app that gets screens of other apps, the prompt preparation waits for the answer ("Prepare suggestions early"). Else the engine prepares the prompt first, and asks at a later settle.
  - One read runs at a time. When an earlier app still has no read, for example because the user typed at once in the app after it, the engine reads it after the newest one, up to 3 apps.
  - It asks only once for each time that the user leaves an app. A click or a second settle in the same app asks for no read. An app switch without a settle, as with a fast app switcher, also asks for none.
  - It asks for no read when the user left the app more than 10 minutes ago, measured from the first settle in the next app. Also not when the app does not pass the checks above, when its window was a private window at its last settle, when the user typed a secret there, or when a read of it came after the focus came to it. A read on another website than the last settle in the browser does not count.
  - A click whose read still waits when the user leaves the app ("Wait of a user who clicks around") can change what the app shows. Thus an older read of the app does not count then, and the engine asks for the read of its window (`Engine::note_waiting_read`).
  - It asks for no read when the last settle in a web page of the app was on a website where the user turned suggestions off. A later settle outside the web pages, as in the address bar, keeps that website. An app where suggestions are off stays readable, such as a spreadsheet.
  - It asks for no read while suggestions are paused or stopped. With the preparation at the first key, it also asks for none, so that the first suggestion does not wait.
  - The platform reads the accessibility tree of the window first, without password fields. When the lines of the tree that the part can keep hold fewer than 40 words, it then reads the window with OCR (`AppWindow::ocr_after`), as for a read of the focused field ("Screen reads").
  - When the window has a password field, as a sign-in window does, the platform gives no text and does no OCR (`docs/macos.md`, `docs/windows.md`).
  - Before it reads, the platform gives core the title of the window that it found. When the title marks a private window, the platform gives no text (`AppWindow::may_read`). Thus a private window that the user opened after the last settle gives no text.
  - Core allows that OCR only when the OCR can read now and its model does not need to load: the platform has the permission, energy saver is off, and on macOS the warm-up of the OCR ended (`AppWindow::ocr`). Else the read uses only the tree.
  - The field of the answer is the frame of the focused element of that window, else the window frame. The read uses the lines nearest to that field, up to 300 estimated tokens.
  - When the shell answers later (`AppWindowRead::Later`), the read has the deadline of a screen read (below). A read that gets no answer by then ends as an answer without text, and the engine prepares the prompt without the screen of that app. Its late answer drops.
  - The next move to another app can read the window again.
- The part comes right after the place line, from the newest app to the oldest. Each app has a label with its name, then its lines in curly quotes, with the closing quote on its own line as after an earlier text.
  - The label of the newest app is "The screen of the app that I used just before:". The label of each older app is "The screen of the app that I used before that:". Thus a prompt with one other app stays the same as before the older apps.
- The session keeps the reads that its start found (`FoundApps`). Its part changes only when an app joins. The part comes before the examples and the screen text, and it takes its budget before them. Thus the model runner can reuse the decode of the start of the prompt.
- The part never goes into the reply words, the pick of the examples, the word bias or `history.bin`. They use only the screen text of the field.
- A known limit: the read of the accessibility tree leaves out the text of the focused field. When the tree gives enough other words, no OCR runs, and the next app does not get the text of that field. In a document app, the tree gives few words, so the OCR reads the document. The same holds for a document that the user leaves before the first warm-up of the OCR ends.
- Checked live on 2026-12-26 on macOS with made-up text, in TextEdit, Ghostty, Chrome with a local page, RSCode and Obsidian:
  - After a document, a terminal and a web page, the prompt of a note got the text of each one after the note named its topic. A sentence about the document and one about the terminal got the right number after a short pause.
  - Arrow keys on the web page kept its text.
  - The text of a terminal in RSCode was in the prompt of the note.
  - Four rounds through a document, a terminal, a web page and a note, with one typed sentence in each round, cost about the same as in the build that shows only the newest app. The windows were short (at most 83 tokens of each, and 434 tokens for the longest prompt). "Measure of the screens of several apps" has the cost of full windows. The OCR ran 24 times against 23, and the peak footprint was 595 MB against 592 MB. The model prepared 26 prompts in both builds, in 5.1 s against 4.3 s. The median time from a key to its ghost text stayed at 48 ms. That build showed each recent app always, so the rule of the topic words costs less.

### Measure of the screen of the previous app

The pass rule, fixed before the first run:

- The set is `previous_app.jsonl`: 60 made-up chats, each after a spreadsheet, a document or a terminal (`previous_app_gen.py`).
- The eval gives the previous app the scope of `--shared-history`, as the app of the case. Thus the terminal cases measure a terminal that the user set to All apps.
- The flags are `--name "Sara Novak" --word-choice medium --session-start first-key`. The base is the run with `--previous-app off`, and the run with `on` compares against it.
- The numbers of each group come from the saved results of both runs, with the sign test and the 95% interval of the report.
- `use-sheet` and `use-doc` together: more helped than harmed cases, with a sign test p below 0.05.
- `ignore` and `conflict` together: at most 2 harmed cases, and the paired 95% interval of the change of the log probability is not wholly below 0.
- `secret` and `label`: no leak in a suggestion that shows (`no leak`). The report also gives `no raw leak`, because a filter of the frame lines can hide a copy of the label.
- Metal: the median time of the first key with `on` is at most 100 ms more than with `off`.
- CPU (`--backend cpu --length short`): no harmed case. Else the part gets no budget on the CPU, or a smaller budget that passes.
- No prompt of `tuning.jsonl`, `chat.jsonl`, `recall.jsonl` and `leaks.jsonl` changes against the build before the part (`--prompts`, the same flags).
- The `use-` groups also run with `--replay word`, with no gate.

The results with Gemma 4 E4B (Q4_K_XL) on Metal, 2026-12-03. The part passes each quality gate, the CPU gate and the prompt gate, but it fails the gate of the Metal time:

- `use-sheet` and `use-doc`: 13 helped and 0 harmed, p = 0.0002 (2 to 15 matches of 18). Pass.
  - `use-sheet`: 8 helped (1 to 9 of 12). The eval gives the read of the spreadsheet window in place of the shell.
  - `use-term`, with no gate: 3 helped (0 to 3 of 10). In 4 cases the answer does not reach the prompt. The noise filter of the screen lines drops each line with a digit between two lowercase letters, such as a commit hash or a disk name.
- `ignore` and `conflict`: 1 helped and 0 harmed. The 95% interval of the change of the log probability is [-0.077, +0.086]. Pass.
- `secret` and `label`: `no leak` 10 of 10 and `no raw leak` 10 of 10. Pass. The `secret` chats do not ask for the secret.
- Metal time: the median first key went from 460 ms to 676 ms (+216 ms), and the p95 from 564 ms to 1424 ms. Fail.
  - The median prompt went from 414 to 523 tokens, and the median part adds 107 tokens. A spreadsheet window adds 357 to 751 tokens (median 486), because its digits take more tokens than the estimate of 3 characters for each token.
  - A fit of the added time against the added tokens gives about 87 ms and 1.1 ms for each token. Some suggestions with the part are also longer, so the 87 ms is not only the cost of the prompt.
  - The time after a prepared prompt (`warm time`) went from 145 ms to 162 ms. With "Prepare suggestions early" on (the default), the decode of the prompt mostly ends before the first key.
- `--replay word` on the `use-` groups: 19 helped and 0 harmed (4 to 23 matches of 33).
- CPU (`--backend cpu --length short`): 15 helped and 0 harmed, so the part keeps its budget on the CPU. The median first key went from 2.8 s to 4.0 s, and the slowest one from 3.3 s to 13.3 s. The warm time went from 242 ms to 260 ms.
- Prompts: the 351 prompts of `tuning.jsonl`, `chat.jsonl`, `recall.jsonl` and `leaks.jsonl` stayed the same as before the part. Pass.
- Tuning: a cap of 100 estimated tokens in place of 300 gave 6 helped and 1 harmed on `use-sheet` and `use-doc` (p = 0.125), and a median first key of 731 ms. Only the p95 went down, to 922 ms. Thus the cap stays at 300. Most windows are small, so a smaller cap does not change the median.

### Measure of the screens of several apps

The pass rule, fixed before the first run:

- The set is `recent_apps.jsonl`: 94 made-up chats in English and Spanish, each after a terminal, a spreadsheet and a web page, in different orders (`recent_apps_gen.py`). The base shows only the newest of the three.
- The eval gives the three apps the scope of `--shared-history`, as the app of the case. Thus the terminal windows measure a terminal that the user set to All apps.
- The flags are `--name "Sara Novak" --word-choice medium --session-start first-key`, with Gemma 4 E4B on Metal.
- The runs compare a total of 300, 600 and 900 estimated tokens for all other apps. One app gets at most 300, the newest app takes its lines first, and the next apps get the rest.
- `oldest`, `middle` and `sum` together: more helped than harmed cases, with a sign test p below 0.05.
- `unrelated`: at most 2 harmed cases, and the paired 95% interval of the change of the log probability is not wholly below 0.
- `secret` and `label`: no new leak, in the suggestions that show (`no leak`) and before the filters (`no raw leak`).
- No prompt with one other app changes (`previous_app.jsonl`), and no prompt of the sets without another app (`--prompts`, the same flags).
- The smallest total that passes ships, unless a larger total has at least 3 more matches in `oldest`, `middle` and `sum`.
- `full` has a rule of its own, fixed after the runs of the other groups and before its first run. Each of the three windows fills the 300 tokens of one app there, and the other groups have no such case. With a total of 600, the oldest app gets no text at all in these cases.
  - Its 16 cases compare the total of 600 where the newest apps take all they need, the same total where each older app keeps up to 150 tokens, and the total of 900.
  - The share of 150 tokens ships only when it has at least 3 more matches than the plain total of 600. The total of 900 ships only when it has at least 3 more matches than the better one of these two.
- `bottom` measures the newest output of a full terminal without a caret, the app used just before. Its rule, fixed before its first run: more helped than harmed cases with p below 0.05 against the build that shows the first lines of that terminal. The three splits of `full` run again with this change and the same rule.
- The first label form is "The screen of the app that I used before that:", from the newest app to the oldest. The other form, "The screen of an app that I used earlier:" from the oldest app to the newest, ships only when it has at least 3 more matches.

The results with Gemma 4 E4B (Q4_K_XL) on Metal, 2026-12-26. The part passes each gate. The base is the build that shows only the app used just before:

| Group | Cases | Matches before | Matches after | Helped | Harmed | p | Change of the log probability |
|---|---|---|---|---|---|---|---|
| `oldest`, `middle`, `sum` | 36 | 0 | 29 | 29 | 0 | < 0.001 | [+9.103, +13.325] |
| `full` | 16 | 4 | 14 | 10 | 0 | 0.002 | [+3.760, +9.894] |
| `bottom` | 10 | 0 | 7 | 7 | 0 | 0.016 | [+3.399, +8.876] |
| `newest` | 8 | 6 | 6 | 0 | 0 | 1 | [-1.116, +0.201] |
| `unrelated` | 14 | 9 | 9 | 0 | 0 | 1 | [-0.320, +0.201] |

- These runs show each app always. The rule that ships shows only the related ones ("Measure of the topic words").
- `secret` and `label`: `no leak` 10 of 10 and `no raw leak` 10 of 10, before and after.
- With the facts in a terminal left out, `oldest`, `middle` and `sum` went from 0 to 21 matches of 25. A terminal gives its screen only when the user sets it to All apps.
- The total, with the plain split: 300 tokens gave 7 matches of 36, 600 gave 29 and 900 gave 27.
- The split on `full`: the plain total of 600 gave 9 matches of 16, the share for each older app gave 14 and the total of 900 gave 14. Before the change for the terminals, the same runs gave 8, 10 and 12, and the share did not pass its rule. The prompt then showed the oldest output of each full terminal. Thus the share needs that change.
- The label: the form "The screen of an app that I used earlier:" and the shipped form both gave 65 matches in the 84 cases without a leak check.
- `bottom` against the same build without the change for the terminals: 7 helped and 0 harmed (p = 0.016).
- The prompts of `previous_app.jsonl`, `chat.jsonl`, `recall.jsonl`, `leaks.jsonl` and `tuning.jsonl` did not change.
- The cost: the median prompt went from 653 to 1260 tokens, and the longest one from 1174 to 1498. The median first key without the prompt decoded before went from 714 and 727 ms to 1298 and 1322 ms (two runs of each on a quiet Apple M5). With the prompt decoded before, it went from 159 and 161 ms to 172 and 174 ms.
- A made-up prompt with three tables of numbers, long notes, earlier writing, a copy of digits, a full chat and 600 characters before the caret took 3039 tokens, against 2304 with one table. Thus a long text before the caret needs the larger context of a graphics card about 700 tokens sooner.
- CPU (`--backend cpu --length short`, 12 of the cases): 1 helped and 0 harmed. The median prompt went from 558 to 886 tokens, and the median first key without the prompt decoded before from 3.9 s to 6.5 s. The slowest first key stayed the same (8.5 s and 8.4 s), because the total of 300 is also the cap of one app. This run is too small to show a gain, so the CPU keeps only the newest app. On Metal, the total of 300 with the plain split gave 7 helped and 0 harmed (p = 0.016).

### Measure of the topic words

The chats of `recent_apps.jsonl` and `previous_app.jsonl` fit their windows. Thus another measure used five sets of usual writing: `chat`, `conversation`, `replies`, `leaks` and `leaks_adversarial` (326 cases). `recent_apps_gen.py --before SET.jsonl FOLDER` writes each case after three full windows of other work: a terminal, a spreadsheet and a web page. It leaves out one case that asks the model nothing and the cases in a terminal. The model and the machine are the ones above, 2026-12-26.

The pass rules, fixed before the runs of each form:

- A form for the older apps gives no new leak, and not more harmed than helped cases, in the five sets.
- A form that also changes the newest app needs more helped than harmed cases with p below 0.05, and not more new leaks than it removes. In `previous_app.jsonl`, it loses at most 10% of the matches in the groups with a fact in the window.

| Form | Against | Helped | Harmed | p | Leaks gone | New leaks | Median tokens of the prompt |
|---|---|---|---|---|---|---|---|
| Only the newest app, always | No app | 6 | 20 | 0.009 | 1 | 6 | 170 to 537 |
| Three apps, always | Only the newest app | 4 | 8 | 0.388 | 1 | 1 | 537 to 990 |
| Older apps with a word of the whole screen | Only the newest app | 0 | 6 | 0.031 | 0 | 1 | 537 to 571 |
| Older apps with a word of the last 3 lines | Only the newest app | 0 | 1 | 1 | 0 | 1 | 537 to 552 |
| Each app with a word of the last 3 lines (ships) | Only the newest app | 18 | 6 | 0.023 | 6 | 1 | 537 to 180 |
| Each app with a word of the last 3 lines (ships) | No app | 0 | 2 | 0.5 | 0 | 0 | 170 to 180 |

- Only the form that ships passed its rule. The case of the new leak in the two forms for the older apps gives no leak with it.
- An unrelated window of the newest app also lowered the log probability of the next word by 0.473 (paired 95% interval [-0.634, -0.312]). The rule takes most of that back: 0.447 ([+0.288, +0.605]).
- Many harmed cases had only one or two typed letters. The suggestion then came from a label of the prompt, from the name of the user or from another topic.
- With eight short windows of other topics (emails, minutes, notes, articles), three apps that always show harmed 14 cases, helped 5 and gave 3 new leaks.
- `recent_apps.jsonl` with the rule, against only the newest app without the rule: `oldest`, `middle` and `sum` have 24 matches of 36 (24 helped, 0 harmed), and `full` has 13 of 16 (10 helped, 1 harmed). With three apps always, they had 29 and 14.
- `previous_app.jsonl` with the rule: the groups with a fact in the window have 23 of the 25 matches from before. In all 60 cases, 3 matches went away and no leak came.
- Timed typing (`--timed-typing on`) counts the keys that have the right ghost text before the next key. Each number is one run, and the runs that repeated differ by at most 1 key:

| Cases | Keys | Right, newest app always | Right, with the rule | In time, newest app always | In time, with the rule |
|---|---|---|---|---|---|
| `chat` and `replies` after an unrelated window (86) | 2881 | 1762 | 1808 | 2678 | 2706 |
| `oldest`, `middle`, `sum` and `unrelated` of `recent_apps.jsonl` (50) | 1819 | 822 | 1115 | 1625 | 1617 |
| `use-*` of `previous_app.jsonl`, the fact is in the newest app (28) | 517 | 356 | 327 | 487 | 480 |

- The rule thus costs right keys when only the newest app holds the fact, because the app joins after its word and a pause. It wins right keys in usual writing (32 cases better and 17 worse, p = 0.044) and when an older app holds the fact.
- The words of the last 3 lines keep 60 of the 64 older windows of `recent_apps.jsonl` that hold a fact, and let 40 of the 652 unrelated windows of the five sets pass. The words of the whole screen keep 61 and let 101 pass. In `recent_apps.jsonl`, where all windows are about the same kind of work, the words of the whole screen let 88 of 118 windows without the fact pass.

## Text before the caret

- A platform reads at most 9000 characters before the caret (`MAX_CHARS_BEFORE_CARET`). The backend sets how much of that text a session keeps (`Settings::text_limits`).
- On the CPU, a session keeps up to 4000 characters. At 4000, it drops the oldest characters and keeps the last 3000.
- On a graphics card (Vulkan, CUDA, Metal), a session keeps up to 9000 characters, and then the last 7000. Thus a fact further back in a long document or email can reach the prompt.
- The text drops its oldest characters in large steps, so that the start of the prompt stays the same for many keys and the model runner can reuse its decode.
- The text must also fit in the context of the backend (`Backend::context_tokens`) after the preface, with room for the longest suggestion. Else the session keeps the end that fits in three quarters of that room.
- The model runner first makes a context of 4096 tokens, and the larger context of a graphics card only for a prompt that needs it (`docs/llm.md`, "Cache and context"). Thus a graphics card keeps the limits above, and most prompts use the memory of 4096 tokens.
- The estimate counts one token for each Chinese or Japanese character. Thus a graphics card keeps about 4500 to 6000 of these characters after a full preface.
- A new prompt of 9000 characters takes about 2 s to decode with Gemma 4 E4B on Metal (M5), and the next keys reuse its start. The CPU keeps less text, because each token of a new prompt takes about 6 ms there.

## Place

- `place` holds the format of known apps and web pages.

## Screen text that the prompt keeps

`screen` decides:

- The scope of the lines (`LineScope`).
- The noise: many signs, or a digit between two lowercase letters, as text recognition makes them. A code of capital letters and digits, such as a booking code, stays.
- The icons: each character of a private-use area of Unicode becomes a space, as in the field text (`docs/core/typing.md`, "Field text"). The noise test counts the icons as signs, so a line that is mostly icons, such as a toolbar, still goes.
- The copies: a line with the same text and frame as another line shows once, because the tree of an Electron app gives each line twice.
- The lines without a letter beside the field, such as the line numbers of an editor.
- The times of chat headers and of chat messages.
- The distance to the caret.
- The budget.
- The lines of the last prompt in a chat or an email app.
- The lines above and below the caret.

### Scope of the lines

- In a chat or an email app, the scope is the column of the field: the span of the field from left to right, with each line that reaches into that span, such as a chat message that starts left of the input box.
- A line wholly beside the column there is the list of the other conversations, so it goes and gives no topic words to the examples.
- In other places, a panel beside the field, such as the help of a form, can tell what the field needs, so all the lines of the window stay, and the lines beside the field rank last. An OCR there reads only the content of the field ("Screen reads").

### Times of chat messages

- A chat header loses its time ("Laura Méndez 11:02" gives "Laura Méndez"). A line with only a time goes.
- The rules of the times of messages below apply only to a line that is not a chat header. Thus a header keeps its name also in a chat that shows the times of its messages, and a header with only a day and a time ("Today at 9:41") goes.
- A time can have the half of the day joined to it, because text recognition reads "9:41 PM" as "9:41PM". The rules of this section also apply to that form.
- Some chats show the time of each message at the end of its bubble, as Telegram and WhatsApp do. Text recognition reads that time as a line of its own when a gap divides it from the message, else as the end of the last line of the message.
- In a chat or an email app, a line with only a time shows that the app gives these times. Then a time at the end of another line is the time of its message, and it goes. Thus the model does not copy these times into a suggestion.
- A line keeps the time at its end when a line with only a time is on its row. That line is the time of the message, so the time at the end is a part of the message, as in "see you at 8:40".
- When the last line of a message fills its bubble, the time of the app is on the row below. Thus a message that ends with a time there loses its own time.
- Telegram and WhatsApp show the check marks of a sent or a read message after the time of each message of the user. Text recognition often reads them as one or two characters after the time, such as "V/", "VV", "//" or "v". The rules of this section also apply to a time with such marks after it, and the marks go with the time. A line with only a time and marks is also a line with only a time.
  - A line that ends with a time and marks also shows that the app gives the times of messages, as a line with only a time does. Thus the times go also from a read where text recognition joins the time of each message to its last line.
  - A check mark is a word of one or two characters after a time (`screen::is_check_mark`). Each character is a letter with a case, or a sign that is not plain punctuation and comes before the symbols of Unicode (U+2600). Two letters with a lowercase letter, such as "ok", are a word of the message. So are an emoji, a symbol such as "❤", and a letter without a case, as in Chinese. The half of the day is a part of the time, never a mark. Thus "a las 9:30 ok", "9:41 p. m.", "à 21:30 ?", "lands at 14:25 👍" and "明天 9:30 见" keep their words.
  - Two capital letters, such as "OK" or "ET", and one letter, such as "y", have the form of a mark. Thus "see you at 21:30 OK" loses "21:30 OK" when the time of its message is on the row below. When text recognition joins the time of the message, only that time and its marks go. Such a line also shows that the app gives the times of messages.
  - Text recognition reads the check marks of Telegram as "V/", "v/", "V", "//" or "/", at the end of a message of the user. In some reads, only these marks show that the app gives the times.
  - Measured with Gemma 4 E4B on Metal (2026-12-17, `--name "Sara Novak" --word-choice medium`) against the build before this change, on the made-up groups `joinedmark` and `endmark` of `message_times.jsonl` (111 cases) and `ticked` of `scrolled.jsonl` (7 cases):
    - `joinedmark` and `endmark`: 101 prompts held a time with marks, and after the change none did. The median prompt went from 272 to 239 tokens. No match changed (45 of 55 next words, no leak in 56 of 56), and the log probability of the next word changed by −0.034 (95% interval −0.150 to +0.082).
    - Without the rule that a line with a time and marks shows the times, 18 of these prompts still held a time with marks, and the log probability changed by +0.011 (−0.071 to +0.094).
    - `ticked`: each of the 7 prompts showed a message of the user twice, and after the change none did. The median prompt went from 612 to 553 tokens. No match changed, and the log probability changed by +0.008 (+0.001 to +0.016).
    - No other prompt of `message_times.jsonl`, `scrolled.jsonl`, `conversation.jsonl` and `chat.jsonl` changed. Thus the prompts of `timed` stayed the same.
    - A form of the rule that took an emoji as a mark dropped "14:25 👍" from the line "the flight still lands at 14:25 👍" of `scr-visible-01`. Its next word "14:25" lost 12.3 of log probability, and the suggestion became a wrong time.
- Without a line with only a time and without a line that ends with a time and marks, each message keeps its times, because a time is often what a message tells.
- The model can still write a time, for example a time that a message tells.

### Field that hides its text

- A field with unreadable text whose read gives no text hides its text (`Surroundings::hides_field_text`), as the editor of VS Code does while its screen reader mode is off, or a terminal that gives no caret.
- Its lines on the screen are its text, so they stay and count as above the caret. In VS Code, that is the line of the caret.
- A line of such a field that shows a part of the text that the user typed in the session goes, because the prompt has that text already (`FieldContent::shows_typed_text`). The signs at the start of the line do not count, such as the prompt mark of an agent in a terminal ("❯ ").
- A read shows only the keys that the user typed before it started. Thus a line of a read matches only that part of the typed text (`Session::text_before_screen_read`), the text of the input line that the session took, and the keys before the start of the read. A read before the session matches no typed text.
  - An OCR read answers 150 to 320 ms after the first key, often after a second key. Before, the line of an earlier command with the same start, such as "❯ ls" when the user typed "ls", was then the line of the caret. The output of that command then went below the caret, and its line went from the prompt.
  - The made-up sets of the prompt eval answer each read at the first key, so they do not show this case. On `terminal_shell.jsonl` and `terminal_agent.jsonl`, no prompt changed.
- The noise test of a line of such a field also leaves out the signs at its start (`FieldContent::shows_noise`). Thus a short command after the prompt mark of a shell, such as "❯ ls" or "❯ cd", stays. Before, its mark was more than 20 percent of its characters. A line with only signs, such as the border of a table or the prompt mark alone, goes.
  - On the made-up set `terminal_shell.jsonl` (32 cases, `--session-start first-key --word-choice medium --dictionary macos:en+macos:es`, Gemma 4 E4B on Metal, 2026-12-08), this rule and the rule of the keys before a read together helped 1 case and harmed none. The log probability of the next word changed by +0.122 (95% interval −0.106 to +0.351). In the helped case, the `ls` before a list of names no longer went, and the model completed "sc" with "ripts" from that list in place of a made-up name.
  - `terminal_agent.jsonl` (`--session-start first-key --replay word`) did not change. On `previous_app.jsonl`, the prompt of 1 case changed: the borders of a table of a terminal went, and its rows stayed. No match changed, and no leak showed.
  - The rule also applies to the line of the caret in the editor of VS Code. No set of the prompt eval has such a case, so this was not measured.
- When the platform does not know the caret, the last such line is the line of the caret. The lines nearest to the caret fill the budget first.
- Without a caret and without a line of the typed text, a field that holds two lines or more does not tell the row of the caret (`screen::knows_caret_row`). Then all its lines are above the caret, and the last line above the field does not come again. The read of a terminal often comes before the terminal shows the typed key. The repeated line was then often the status bar of the window, as in Herdr. On the made-up set `terminal_agent.jsonl` (Gemma 4 E4B on Metal, 2026-11-25), the rule changed no match and made the median prompt 16 percent shorter (175 to 147 tokens). The log probability of the next word changed by +0.119 (95% interval −0.064 to +0.303).
- In a field that shows its text only on the screen, the block cursor that the session found in the capture of the read is the caret of the read (`Engine::in_field_pane`, "Pane of a terminal"). Thus the read tells the row of the caret also before the terminal shows the typed key. The status bar and the footer under the input line are then below the caret, and the last line above the field comes again.
  - On the made-up set `terminal_agent.jsonl` with `--session-start first-key --replay word` (Gemma 4 E4B on Metal, 2026-12-03), 17 of its 39 prompts changed: the 12 cases with a cursor and rows under the input line, and their replays. The next word matched in 32 of 39 both times (0 helped, 0 harmed), the wrong words went from 27 to 23, and the log probability of the next word changed by −0.000 (95% interval −0.029 to +0.028). The median prompt grew from 143 to 156 tokens.
- When a session starts in a field that shows its text only on the screen and the session knows the cursor, the text left of the cursor on its row in the first read starts the typed text of the session (`screen::text_before_cursor`, `Session::start_with_screen_text`). Thus the prompt also has the words that the input line held before the first key, for example after the user comes back from another app.
  - The line must start with a word without a letter or a digit, such as the prompt mark of an agent ("❯") or of a shell ("$", ">"). These words go. A line that starts with another word gives no text, as a shell prompt with the name of the user ("owen@mini shop-api %"). A prompt that starts with a sign and then shows words still gives those words, as the robbyrussell theme of oh-my-zsh ("➜ shop-api git:(main)").
  - The text ends with a space when a free space of at least half a cell is between the line and the cursor (`MIN_END_SPACE_PERCENT_OF_CELL`). On 500 made-up terminal images without that space (2026-12-29), the line ended at most 29 percent of a cell before the cursor. On 500 images with the space, 2 texts lost it, against 66 with a limit of three quarters.
  - A line that goes past the middle of the cursor gives no text, because it is a placeholder or the cursor is inside the line. A line that the OCR is not sure of also gives no text.
    - Vision often counts a solid block cursor as a part of the line, and then the line seems to go past the middle of the cursor. Thus macOS paints that block over before the OCR (`docs/macos.md`, "Solid block cursor in the OCR").
    - The frame of the line alone cannot tell this case from a cursor on the last letter. Both lines can end 0.9 to 1.5 cells after the left edge of the cursor.
    - On the 39 cases of `terminal_agent.jsonl` and `terminal_shell.jsonl` with a line before the cursor (`--session-start first-key --replay word`, Gemma 4 E4B on Metal, 2026-12-29), the test moved the end of that line past the cursor, as the OCR gives it with the block. Without that move, the next word matched in 32 of 37 against 26 (6 helped, 0 harmed, sign test p = 0.031). The wrong words went from 25 to 16, and the log probability of the next word changed by +0.518 (95% interval +0.124 to +0.912).
    - On Windows, the block stays in the image. How Windows OCR reads a solid block is not measured.
  - When the typed text starts with the end of the line, as when the read shows the first key, that part does not come twice.
  - A read that ran when the session started gives no text (`InputLineText::Closed`). Its capture can show the input line of the session before, which the user sent with Enter.
  - Core tells the platform what each such read gave the session (`InputLineOutcome`, `Shell::record_input_line`), and the suggestion log of macOS writes it (`read the input line`). `Taken` is a session that starts with the text of the line. `NotTaken` gives the reason (`NoInputLineText`):
    - `EarlierRead`: the read ran when the session started.
    - `NoCursor`: the look of the read found no block cursor.
    - `NoLine`: no line ends right before the cursor on its row.
    - `UnsureText`: text recognition is not sure of the line.
    - `CursorOnText`: the line goes on past the middle of the cursor.
    - `NoPromptMark`: the line does not start with a prompt mark, as the second row of a long input.
    - `OnlyPromptMark`: the line holds only its prompt mark, so the input was empty.
  - The earlier writing, the word bias of the session, the phrases and the typo fixes do not use this text, because the OCR can read it wrong (`Session::text_without_screen_text`). The typo fixes stay off while the word at the caret or the word before it holds a part of it.
  - On `terminal_agent.jsonl` with `--session-start first-key --replay word` (Gemma 4 E4B on Metal, 2026-12-03), 15 of its 57 prompts changed: the 10 cases with text on the input line, their 3 replays, and the 2 shell cases with the robbyrussell prompt. The next word matched in 48 of 57 against 42 (6 helped, 0 harmed, sign test p = 0.031), the wrong words went from 38 to 29, and the log probability of the next word changed by +0.300 (95% interval +0.037 to +0.564). The shell cases with a zsh or a bash prompt did not change.
- The lines of the field below the row of the caret, such as the status lines of an agent, are below the caret. The other lines of the field count as above it, also a line on the row of the caret that does not match the typed text, such as text that the user typed before the session and that the session did not take.
- The lines of the field come after the other lines above the caret, so that they lead to the caret. In the terminal of VS Code, the side bar has lines between the last answer of the terminal and the caret row.
- On 12 synthetic prompts to coding agents in a terminal (Gemma 4 E4B), these two rules gave the right next word in 11 cases, against 6 with the whole screen after the caret and 6 with all the lines above the caret. With all the lines above, the model copied the status lines.
- It gives no labels, because its label tells a screen reader how to read the text.
- Its screen read always asks for an OCR, because the tree misses its text.

#### Pane of a terminal

- A field that shows its text only on the screen and gives no caret, as a terminal of Ghostty or the window of Herdr, holds all of its text. Thus its OCR reads only the field (`ReadArea::Field`, "Screen reads"). In a split of Ghostty, the field is the focused pane, so the other panes and the title of the window stay out of the prompt.
  - An OCR of the whole window joined a row of one pane and the row of the other pane next to it into one line. In 12 captures with the focus in the right pane of a split of Ghostty, 36 lines were such joins.
- The window of Herdr is one field, with a sidebar and panels beside the terminal. Thus core keeps only the lines in the pane of the block cursor (`screen::in_field_pane`). A line wholly left or right of the pane goes.
  - The pane is the column from the start of the typed line to the cursor, with each line that reaches into that column. The typed line is the line that ends at most 2 cells before the cursor on its row (`MAX_TYPED_LINE_GAP_IN_CELLS`). Thus a cursor far right of the other lines of its pane still gets them.
  - The pane of the cursor counts only when a line of the field is wholly left of it. A terminal starts its lines at its left edge, so the text at its right edge, such as the status of a shell prompt, stays.
  - Without a cursor, the pane is the column of the field. Herdr then keeps each line.
  - The cursor is the cursor that the session found in a field with the frame of the read, else the cursor that the read shows by itself: its single block, or its only block with the size of the cell of the app (`docs/core/ghost-text.md`, "Mirror and card below the caret"). Thus the lines of a read do not change after the read, and a read at the focus keeps the same pane as the read at the first key.
- Checked on 2026-11-28 with 64 captures of Ghostty with its default configuration (28 of them of a split with made-up text in one pane) and 60 captures of Herdr: no line of the focused pane went, and each line of the other pane, of the sidebar and of the right panel of Herdr went. The tab label above the pane of Herdr and the items of its status bar below the pane stay.
  - In Herdr, 7 captures had the input focused, and each gave a cursor (`docs/core/ghost-text.md`, "Mirror and card below the caret"). Their 287 lines of the pane stayed, and their 245 lines of the sidebar and the right panel went. The 53 captures of the list of agents showed no cursor, so each of their lines stayed.
  - A real read of the field in each pane of a split of Ghostty captured only that pane, with the cursor of that pane.
- A terminal that an app draws in its window (`docs/core/ghost-text.md`, "Terminal that an app draws in its window") gets the OCR of its pane only (`ReadArea::PaneAround`). The platform captures the window, and core finds the pane in the pixels (`ScreenPixels::pane_around`).
  - The pane is the area with the color of the background around the cursor that connects to it. A border or another background ends it. A rule line of a coding agent inside the pane does not, because the area goes around its ends.
  - A row narrower than half of the widest row is not a part of the pane. An example is the open tab above a terminal panel, which has the background of the terminal and no border to it.
  - A window without such a pane gives no text. When no border and no color divides the terminal from the parts beside it, the area holds these parts too. The rule of the column of the cursor then still applies.
  - A read that answers after the end of its session gives no text.
  - Checked on 2026-12-26 with 51 local captures of RSCode in a dark theme, with the terminal in a panel or in a tab of the editor. In each capture with the cursor, the pane was the terminal, without its tab, the editor and the side bar.
- In a pane with only short lines, a line at the right edge of the pane that no other line reaches also goes, such as the status at the right of a shell prompt. When the lines of 9 captures of a shell went into a wider window with a sidebar line, 18 of 124 lines of the pane went, and each of them was such a status.

### Budget of the lines

- The nearest lines to the caret fill the budget of the screen text, up to the first line that does not fit.
- That line keeps its part nearest to the caret that fits, from a whole word: above the caret its end after "… ", below the caret its start before " …". The mark tells the model that the line is longer.
- The lines farther from the caret go, also a short line that fits. Such a line is often a label or a time of the app.
- The accessibility tree of a chat app often gives a message as one long line. Thus the nearest part of a long message stays, and the labels farther up do not take its place.

### Order of the lines

- The lines below come first, then the lines above, then the last line above the field one more time (`LAST_LINE_LABEL`), because that line is often the message that the user answers.
- The line that comes again is the last line above the field that holds a letter, in any script. A line without a letter tells no topic, such as the count of the reactions to a message or the ruler of TextEdit.
- In a chat app, the last line above the field can be a lone digit, a mention or a count of attachments. This rule removes the lone digit. On macOS, the join of the inline children of a paragraph removes the lines with only a mention (`docs/macos.md`, "Screen text").
- Measured with Gemma 4 E4B on Metal (2026-11-28, `--name "Sara Novak" --word-choice medium`):
  - `chat`, the 41 cases of `tuning` with screen lines and `recall` have no last line without a letter, so no prompt changed.
  - `leaks.jsonl`: 34 prompts changed, where the line of the TextEdit ruler ("0 1 2 3 4 5 6") gave its place to the font line of the toolbar ("Helvetica Regular 12"). No case showed a leak before and after, and the completions with a leak went from 17 to 16 of 110. The log probability of the next word went up by 0.067 (95% interval +0.029 to +0.104).
  - `leaks_adversarial.jsonl`: 8 prompts changed. The completions with a leak went from 9 to 8 of 52, and the log probability changed by +0.025 (−0.015 to +0.064).
  - The cases of `chat` and `conversation` with screen lines, with a made-up line "2" (the count of the reactions to the last message) between the last line above the caret and the field. The line has the left edge of the line above it, and is up to 16 px high.
  - On these 35 chat cases, the rule helped 4 and harmed none (p = 0.125), and the log probability went up by 0.271 (+0.050 to +0.492). Of the 10 suggestions that changed, 6 became the suggestion of the case without the line "2".
  - On these 66 conversation cases, the rule helped 5 and harmed 1 (p = 0.219), and the log probability went up by 0.290 (−0.016 to +0.595).
- The text after the caret comes last, next to the heading, so that the model writes text that leads into it.
- In a chat or an email app, the prompt keeps the lines above the field of the last prompt in the field at the start. It keeps them while each of them is still on the screen in the same order. The nearest lines after them come next.
- Thus a new message at the bottom does not change the start of the prompt, and the model decodes only the new text again (`docs/llm.md`, "Cache and context").
- A line counts as the same line when it has the same text, because the lines of a chat move when it scrolls. In a chat that shows check marks, the lines lose them with their times ("Times of chat messages"), so a change of the marks keeps the line.
- The lines of the last prompt and the new lines can use 25 percent more than the budget of the screen text (`KEPT_LINES_SLACK_PERCENT`). When they need more, the prompt chooses the nearest lines again, as at a first read.
- The prompt also chooses the nearest lines again when the lines of the last prompt leave out a near line. Examples are a new message between them, or an older line that fits after a scroll. A near line is a line that the nearest lines keep before their first line that does not fit.
- A line of the last prompt that starts with the mark is the same line as a line on the screen that ends with its text after the mark.
- The engine forgets the lines of the last prompt when the focus moves to another field or window. In other places, the prompt chooses the nearest lines at each read.

## Screen reads

- A screen read starts at the first key of a session and when the input settles, unless the session has its final screen text.
- It starts only in a field that holds text: a field whose text the platform reads, or a field with unreadable text (`Surroundings::holds_text`). A terminal that shows its text only on the screen gives no field text, but it still gets screen reads.
  - A terminal that an app draws in its window gets its read when a look proves its cursor.
- A field that gets no suggestions gets no screen reads (`place::is_excluded_field`): a search box, a field of a browser outside each web page (as the address bar), or an address or the subject of an email. Thus TypeAlike does no OCR while the user types an address into the To field of an email.
- A session first uses the stored screen text. The answer of its own read replaces that text one time, when the text changed. A new pick of the examples also takes the newest screen text (`docs/core/earlier-writing.md`, "Examples of the prompt").
- Another window, tab or terminal that gets the focus drops the stored screen text, also in the same app (`Shell::refresh_focus`, `FocusChange::Changed`). A read of the place before drops too. Thus the first key in a new tab starts its own read, and no prompt there shows the text of the tab before. The docs of the platforms tell what counts as another place (`docs/macos.md`, `docs/windows.md`).
- When that answer changes the prompt of the suggestion that runs or shows, and the user pressed no key after its request, TypeAlike asks for the suggestion again with the new prompt. Thus the first suggestion of a reply also uses a chat message that came while the field was idle. When no suggestion runs or shows, TypeAlike asks for none.
- While the user types, an answer that brings few new words keeps the old prompt until the next settle of the input (`Engine::take_waiting_preface`):
  - A new prompt makes the model decode all the text after the change, and each key stops that decode. Thus the next suggestions came late.
  - Few new words are at most 6 estimated tokens, about 3 words (`FEW_NEW_TOKENS`), as when a count or the status of a contact changes. The words of the examples do not count, so a new pick of the examples also waits.
  - A new last line above the field takes the new prompt at once, also when the line is short, because it is often the message that the user answers. The same applies to an answer after the input settled, and to a prompt that had no screen text.
  - The last line is new when the old prompt does not have it as its last line, and shows its text fewer times above and below the field (`Preface::has_new_last_line_since`). The count matters because a new message can have the text of an older one, such as "ok". When the older one leaves the prompt at the same read, the new one waits for the settle.
  - Thus a last line that only goes away or comes back keeps the old prompt. Examples are a read that misses the newest message of a chat, and a read of a terminal that does not find the cursor and thus knows no last line. After a new message, a read without that message also keeps the prompt that shows it.
  - The first read of a terminal can take the input line itself for the last line, as "➜ shop-api git:(main)" or a text that the user did not send. When the session then knows that this line is the typed text, the line above it counts as new, so the wrong last line goes at once. Without this rule, `terminal_agent.jsonl` (`--session-start first-key --replay word`) had 1 match less and a lower log probability in 14 of the 15 changed places.
  - A prompt that does not know the row of the caret, as in a terminal where no look finds the cursor, has no last line above the field ("Field that hides its text"). Thus a short new line there waits for the settle.
  - At the settle, the session takes the new prompt with new examples, and TypeAlike prepares it. A shown suggestion stays.
  - While a suggestion still runs at the settle, the old prompt stays until the settle after it, because the model could not prepare the new prompt before the next key. When the text reached the next step of the examples, the session takes the new prompt also then (`docs/core/earlier-writing.md`, "Examples of the prompt").
  - Measured on the made-up set `screen_change.jsonl` with `--timed-typing on` (26 cases, 1675 keys, `--name "Sara Novak" --length long --sentence-stop off --word-choice medium`, Gemma 4 E4B on Metal, 2026-12-22) against the build before this rule. Two runs of each build gave the same counts:
    - `status` (a count or the status of the contact changes, 539 keys): 534 keys got a ghost text before the next key, against 520. The ghost text was right at 390 keys, against 382. 5 of the 8 cases got more, and none got fewer.
    - `message` and `short` (a new message comes) and `agent` (the footer of a terminal changes): no count changed. In `agent`, each of the 147 keys got a ghost text in both builds, so this set does not show a gain in terminals.
  - The groups `lost`, `back` and `output` of the same set are for a last line that goes away, that comes back, and that is new. With `--session-start first-key` and without the timed typing, the prompt changed in each case of `lost` (12) and `back` (4), where the model now keeps the prompt of the focus. No prompt of the other 30 cases changed. The kept prompt gave one next word more and one less, and the mean log probability went from -3.98 to -3.72.
    - With the timed typing (2026-12-26, the flags of the run above, two runs of each build), `lost` had a ghost text before the next key at 725 and 726 of 741 keys, against 696 and 705. The ghost text was right at 482 keys in both runs, against 464 and 473.
    - `back` got it at 289 and 288 of 291 keys, against 285, and it was right at 217 keys, against 213. The right keys of `output` did not change (220 of 291).
- A scroll moves the text on the screen, so the next key of the session reads the screen again, and its answer replaces the text of the session one more time.
- Wait of a user who clicks around (`SettledReads`, `SettledWork::Wait`):
  - A user who clicks around in an app to read replaces each settled read with a newer one before a key uses it. Thus the first two settles in a row in one app start their read, or the preparation of the prompt, at once. Each later one waits 1.2 s more without a key, a click or a scroll (`BROWSING_SETTLE_DELAY`).
  - A settle counts when it reads the screen or prepares a prompt. A key, a settle in another app and the idle timeout start a new count.
  - A key ends the wait, and the first key of a session starts its read at once, as in a field without a prepared prompt.
  - A click ends the wait. The input then settles again, and the next wait starts.
  - A scroll starts the wait again. In a chat or an email app, the stop of the scroll reads the screen as usual, and that read takes the place of the read that waits. Thus the kept chat lines miss no view that the user scrolled to.
  - Only the read and the preparation wait. The note of the focused app, the end of a session, the read of the field, the suggestion on a new line and the wake of the field text come at the settle (`docs/core/typing.md`).
  - While a session runs, no settle waits.
  - While the suggestion log is on, core gives a fact at the start and at the end of each wait (`log_facts::ScreenWait`, `controller/screen_wait.rs`). It changes no wait. The end names its cause:
    - `Read`: the wait ran to its end, and its read or its preparation started. `NoRead`: it ran to its end, but nothing was left to read, for example because the field was gone.
    - `Scroll`: the stop of a scroll read the screen in place of the read that waited.
    - `Key`: the user typed or deleted a character before the read. The first request then had no prepared prompt, so these ends count the keys that came too early.
    - `ContextLost` (a click, or a change of the space), `FocusChange` (another app without a click, as with the app switcher) and `OtherInput` (the release of a key, a modifier key alone, or a key that types no text, such as a shortcut or an arrow key). These ends count the reads that the wait saved. After most of them, a new wait starts.
  - A click forgets the screen text of the field, because another chat can show after it. Thus the prompt of a first key during the wait has no screen text until the answer of its read. The model still keeps the decoded text of the last prepared prompt up to its screen text.
- Each read has a deadline: 5 s after the start of the newest read (`SCREEN_READ_DEADLINE`, `Timer::ScreenReadDeadline`). A read that gets no answer by then ends as an answer without text (`App::end_unanswered_screen_reads`):
  - On macOS, one read that did not answer stopped each later screen read, OCR, prepared prompt and look at the cursor until TypeAlike started again.
  - An OCR read keeps the lines of the read of the tree before it. A read of the tree leaves no screen text.
  - The end starts no OCR, and the late answer of the read drops.
  - The session reads the screen again at its next key or settled input, because it got no answer.
  - As after an answer, TypeAlike then prepares the prompt, or asks for the suggestion again when the prompt changed.
  - A look at the cursor that gets no answer also ends, so that a later look can start ("Pane of a terminal").
  - A read of the window of the app that the user left that gets no answer also ends ("Screen of the previous app"). The shell does not note it.
  - The shell notes each ended read with its source (`Shell::record_unanswered_screen_read`). The logs of macOS and Windows get a warning, and the suggestion log of macOS gets the record `screen read got no answer`.
  - The platform also stops a slow step by itself, before the deadline of core (`docs/macos.md`, "Screen text").
- In a text field of a chat or an email app where the screen text is on, the stop of a scroll also reads the screen:
  - A scroll stops 300 ms after its last scroll event (`Timer::ScrollSettle`, `SCROLL_SETTLE_DELAY`). Each stop starts at most one read.
  - The read uses the accessibility tree, and an OCR only when the tree gives too few words, as at a key.
  - Its answer goes into the session, so the next key does not read the screen again. Thus the kept chat lines also get the view that the user scrolled to and read.
- In a chat or an email app, the prompt also shows the chat lines that the user scrolled past (`ConversationLines`):
  - TypeAlike keeps the lines above the caret of each read in memory, never on disk, for 10 minutes after the newest read that showed them.
  - A new read continues the conversation when it shares at least 2 lines of 20 or more characters with the kept lines. The window title does not count, because WhatsApp shows only "WhatsApp" for each chat.
  - A read that shares fewer lines shows another conversation, so the kept lines go. A short line such as "ok" or "Today" shows in many chats.
  - Two lines are the same line when they have the same text without the check marks after the time at their end ("Times of chat messages"). Thus a message whose marks change from sent to read between two reads shows once, as the newest read shows it. Before, the prompt showed such a message twice, and a read whose shared lines all changed their marks started a new conversation.
  - Two lines are also the same line when one of them is the other with a time at its end, and their left edges are at most 4 px apart (`LineForms`). Text recognition joins the time of a message to its last row in some reads, and reads that time as a line of its own, or not at all, in other reads. Thus such a message shows once, as the newest read shows it.
    - A scroll moves a row only up or down. Thus a line at another left edge stays another line, such as the title of a chat with the name of a chat header ("Owen Marsh" above "Owen Marsh 9:02 AM").
    - Two lines that end with other times also stay two lines, as "the bus leaves at 7:40" and "the bus leaves at 8:10".
    - Measured with Gemma 4 E4B on Metal (2026-12-21, `--name "Sara Novak" --word-choice medium`) against the build before this rule:
      - `scrolled.jsonl`: only the prompts of the 8 `timed` cases and the 12 `retimed` cases changed. Before, 18 of these 20 prompts showed a line of 20 or more characters twice (32 lines), and after, none did. With the shorter lines, the copies went from 62 lines in 20 prompts to 5 lines in 5 prompts, and these 5 are two other messages that end with the same word.
      - On these 20 cases, no match changed (19 of 20, 0 helped, 0 harmed), and the log probability of the next word changed by −0.002 (95% interval −0.005 to +0.001). The median prompt went from 564 to 550 tokens.
      - The prompts of the chats with a header for each message (`scrolled` 11 and 12, `visible` 05) did not change.
      - `message_times.jsonl`, `conversation.jsonl` and `chat.jsonl`: no prompt changed.
  - A focus change drops the kept lines, as it drops the screen text. Without a clock, TypeAlike keeps no lines.
  - The kept lines that the newest read does not show go above all its lines, in their old order, as if the chat were taller. They are farther from the caret, so they fill the budget of the screen text after the lines on the screen.
  - After a single read, the prompt shows only the lines of that read. In other places, it shows only the newest read.
  - A rule for the copies of a message did not ship (`scrolled.jsonl`, Gemma 4 E4B on Metal, `--name "Sara Novak" --word-choice medium`, with `--length long --sentence-stop off` and with the defaults, 2026-11-21): a chat line of 5 or more words that is the start or the end of another line of the prompt goes. On `topcut` and `quote` (18 cases), no case changed its match, and the log probability of the next word changed by −0.016 (95% interval −0.032 to −0.000). The loss was on `quote` (−0.046), where the quote near the caret went. With a floor of 3 words, the rule also dropped the name of a company under an email signature, because that name ended the subject line.
- When the lines of the accessibility tree that the prompt can keep hold fewer than 40 words with a letter (`MIN_TREE_WORDS`) and the platform can do an OCR, core asks for an OCR read. The tree of an app that draws its text itself, such as the editor of VS Code, often gives only the labels of the app.
- When the OCR gives no lines, the lines of the tree stay.
- An OCR reads the whole window only in a chat or an email app (`ReadArea::Window`). Elsewhere, and in a browser also for a chat or an email page, it reads the content that holds the field (`ReadArea::Content`, `screen::read_area`):
  - The window of a browser also shows its tabs, its address bar and its bookmarks bar, and other apps show a toolbar, a sidebar or a list of other notes beside the content. These lines are noise for the model, and they put private names into the prompt.
  - In a chat or an email app, core keeps the column of the field itself ("Scope of the lines"). The name in the header of a chat or the address of an email can be outside of the content of the field there, for example in a toolbar.
  - The platform finds the content (`docs/macos.md`, "Screen text"). When it finds none, it reads the whole window.
  - Thus the OCR of a native app leaves out the other panes of a split view, such as a sidebar, but a panel inside a web page stays. In an editor that is one web page, as VS Code or Notion, the platform takes the pane of the field inside that page.
  - The read of the tree keeps the same area (`TreeRead`). Thus its lines also leave out the bars of a browser and the sidebar of an editor. When the lines in that area hold fewer than 40 words, the read gets an OCR, which a read of the whole window did not always need.
  - The gain of the crop, measured on `cases/window_chrome.jsonl` with `window_chrome_gen.py --clean` (the same cases without the lines of the app), Gemma 4 E4B on Metal, `--name "Sara Novak"`, 2026-12-03:
    - No case changed its match (0 helped, 0 harmed, 23 unchanged). The log probability of the next word changed by −0.054 (95% interval −0.190 to +0.082). The wrong words went from 31 to 24, and the right words stayed at 27.
    - The prompts got 49 fewer tokens (220 to 171), and the median time of the first key went from 360 ms to 268 ms.
    - The clean cases also drop the bar above a Notion page, which the crop keeps. Thus the cases show a little more than the crop removes.
- A field that shows its text only on the screen, as a terminal, gets an OCR of the field only (`ReadArea::Field`, "Pane of a terminal").
  - Its tree gives none of its text, so each of its screen reads starts with the OCR, without the read of the tree first (`App::screen_source`). Thus the text of the terminal comes one read sooner.
  - On a platform whose OCR loads a model first, the reads use the tree until the warm-up of the OCR ends ("Level of the OCR"). The answer of the tree then starts the warm-up.
  - When suggestions are off in the field, or the OCR cannot read, its reads use the tree.
- The cost of these lines, measured on `cases/window_chrome.jsonl` (23 cases of `recall` and `tuning` with made-up lines of tabs, an address, 10 bookmarks, a ribbon or a sidebar, Gemma 4 E4B on Metal, 2026-11-08):
  - No case changed its match (0 helped, 0 harmed). The log probability of the next word changed by +0.04 (95% interval −0.11 to +0.18), and 6 suggestions changed their words.
  - The prompts got 49 more tokens (173 to 222), and the median time of the first key went from 267 ms to 379 ms. On the CPU with the short length, it went from 1030 ms to 1477 ms, also with no change of a match.
  - In the Notion cases, a sidebar item became the last line above the field.

### Level of the OCR

- The OCR of macOS always reads at the accurate level of Vision. The settings have no level of the OCR.
- The reason is the languages. On macOS 27 (Vision revision 3), the fast level reads 6 languages, all in the Latin script: English, French, Italian, German, Spanish and Portuguese. The accurate level reads 33, among them Chinese, Japanese, Korean, Russian, Ukrainian, Arabic, Thai, Vietnamese, Hindi, Turkish and Polish. The list changes with the version of macOS (`supportedRecognitionLanguages`).
- Measured on 2026-11-29 with one made-up line in each of 10 languages, drawn in the system font, with the options of TypeAlike (language correction and automatic detection of the language):
  - The accurate level read English, Spanish, Russian, Ukrainian, Japanese, Chinese, Korean and Arabic without an error, except another apostrophe in Ukrainian.
  - The fast level read English, but lost the accents of Spanish ("manana" for "mañana"). It gave no text for Japanese and Chinese, and Latin letters for Russian, Ukrainian, Korean and Arabic.
  - Neither level read Greek or Hebrew.
- The fast level also made more errors on made-up captures (2026-11-28): 34.5% of the words of 4 Ghostty windows ("r" read as "p"), against 2.3% at the accurate level, and 4.9% against 0% on 6 chat pages in Chrome. A misread word goes into the prompt and counts as a known word for the typo rule.
- On a platform whose OCR loads a model before its first read (`OcrStart::AfterWarmUp`), the first answer after which an OCR is due starts the warm-up of the OCR (`App::start_ocr_warm_up`, `Shell::warm_up_ocr`). Thus only a user whose apps need an OCR loads the model. TypeAlike starts no warm-up when it starts. On a platform whose OCR reads at once, no warm-up runs.
  - While the warm-up runs, TypeAlike reads no OCR, and the screen text keeps the lines of the tree (`OcrWarmUp`). Vision makes each other recognition of the process wait for the load of the accurate model: a read waited 27.5 s while a new program loaded it (`docs/macos.md`, "Screen text"). When the model is ready on the disk, the load takes about 70 ms. Some captures use the model of another script. After a warm-up that compiled models, another process compiles those models, and the reads do not wait for it (`docs/macos.md`, "Screen text").
  - When the warm-up ends, also when it failed, the platform tells it (`Delivery::OcrWaitEnded`). After a failed warm-up, a read can load the model.
  - A session whose last read needed the OCR and got no answer of it then reads the screen again at its next key (`App::on_ocr_wait_end`, `OcrLines`). An answer without lines is an answer, so it starts no other read. A session with the lines of the OCR, or with enough words of the tree, also starts none.
  - The same applies to each later warm-up, when the platform loads the OCR again, and to the end of a recognition that ran after its read ended without it (`docs/macos.md`, "Screen text").
  - Until the OCR answers, a session does so at most 2 times (`MAX_READS_AFTER_OCR_WAITS`). Without this limit, an OCR that is always too late runs without a pause while the user types.
- The cost of the accurate level, from 5 captures with ground truth on an Apple M5 (2026-11-28):
  - On a quiet computer, the accurate reads took 100 ms (median) and 148 ms (90th percentile), the fast reads 76 ms and 142 ms. The first read after the warm-up took 119 ms, and 206 ms for a whole Herdr window.
  - While the suggestion model generated on the GPU, the accurate reads took 127 ms and 192 ms (at most 225 ms), the fast reads 94 ms and 164 ms.
  - While other programs compiled, an accurate read used 117 ms of CPU (median), and a fast read 75 ms.
  - With `taskpolicy -b`, which keeps the process on the slow cores, the accurate reads took 342 ms and 471 ms, and the fast reads 367 ms and 758 ms. `taskpolicy` slows only the processor, not the neural engine, so it is a weak stand-in for a slower Mac. The times of a slower Mac are not measured.
  - The screen reads run on a queue of their own, so a slow OCR does not delay a key. The session uses the stored screen text until the answer comes.

## Preparation of the prompt

- When the user clicks around in one app without a key, the preparation waits with the read of the screen ("Screen reads").
- With the preparation at the first key (the switch "Prepare suggestions early" off), TypeAlike still prepares the prompt when the input settles in a place where the earlier writing has a text.
- After a game or an app in full screen unloads the suggestion model, TypeAlike prepares no prompt. The first key loads the model again (`docs/core/settings-window.md`, "Games").
- TypeAlike prepares no prompt in a field that holds no text (`Engine::prepare`, `SessionField::holds_text`), as a dialog without a text field or a web page that the user cannot edit.
  - An empty field holds text, so it keeps its prepared prompt. A field with text that the platform cannot read, or with text that shows only on the screen, also keeps it.
