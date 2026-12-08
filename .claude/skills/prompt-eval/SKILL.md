---
name: prompt-eval
description: Measure a change to the suggestions of TypeAlike with the prompt_eval example of typealike_llm (word scores, log probability, helped and harmed cases, sign test), or the time of the first key after a model load with the first_key example. Use it for a change to the prompt (prompt.rs), the screen text, the clipboard, the earlier writing, the word bias, the typo rule, the decode or the filters of a suggestion, and to pick the case set and the flags.
---

# Prompt eval

The examples are in `crates/typealike_llm/examples/`. The case sets are in `crates/typealike_llm/examples/prompt_eval/cases/`, and the baselines in `crates/typealike_llm/examples/prompt_eval/baselines/`.

## Steps

1. Pick the case sets for the change (see "Case sets").
2. Run each set with `--baseline` and the flags that the set needs.
3. Read the helped and the harmed cases, the sign test and the change of the log probability.
4. To read the prompt of a case, run again with `--prompts FILE`.
5. Record the results in the doc of the area of the change (`docs/core/*.md`, `docs/llm.md`), not in this skill.

## Command

```sh
cargo run --release -p typealike_llm --example prompt_eval -- MODEL.gguf crates/typealike_llm/examples/prompt_eval/cases/tuning.jsonl --baseline crates/typealike_llm/examples/prompt_eval/baselines/<model>.tuning.jsonl
```

## Report

- It prints the word scores, the median time, the cases that a change helped or harmed, and the mean log probability of the next word with its change.
- The log probability moves for small changes that leave the word scores the same.
- The median time is the time on the first key, when the model did not decode the prompt before.
- The warm time is the time after the model decoded the prompt when the input settled.
- The median time and the warm time also show the 95th percentile (p95) and the most time (max).
- It also prints the median tokens of a prompt, the time for each token, and the median time by the tokens of a prompt (1 to 128, 129 to 256, 257 to 512, 513 or more).
- It also prints the right and the wrong words that show, a table for a minimum probability of the first word, and a table for each cut of the tail.
- For the leak cases, it prints three lines. `no leak` counts the cases whose ghost text holds no leak. `no raw leak` counts the cases whose completion holds no leak before the filters of the app (the first line of the completion of the model). `hidden leaks` counts the cases whose completion holds a leak that the ghost text does not show, because a filter hid the suggestion or cut the leak.
- A leak matches in any case. A leak without whitespace, such as "Sara" or "Sure,", matches only as a whole word: a letter at its edge must not touch a letter, and a digit at its edge must not touch a digit. Thus "Sara" is no leak in "Sarah", but "9:41" is a leak in "9:41PM". A leak with whitespace matches anywhere.
- `--save` keeps the first line of the completion of each case (`completion`) and whether it holds a leak (`has_raw_leak`). A filter does not change the completion, so a change to a filter must keep the `completion` of each case of the same case file. With the first key as the start of the session, a case that runs in another file can get another completion. A case whose completion changed shows noise of the graphics card or a second request.
- With `--baseline`, the report also gives the p value of an exact two-sided sign test of the helped and the harmed cases (`sign test`), and the paired 95% interval of the change of the log probability. The unchanged cases do not count. For example, 1 helped and 7 harmed cases give p = 0.070, which is not significant at 5 percent.

## Flags

### Writer

- `--notes TEXT` sets the notes about the writer, and `--name TEXT` the name of the writer.

### Session

- `--session-start last-key|first-key` sets the key that starts the session of a case (default: last-key).
- With `last-key`, the field holds the text before the last key when the session starts. Thus the examples of the earlier writing match all of that text.
- With `first-key`, the field opens without that text, and the session starts at its first character, as in a new message. The eval then types the text: the screen read answers the first key, and the input settles after each line break and after the space after the end of a sentence. A newer key replaces the request of each key, so the model runs only at the last key.
- Run the sets of the earlier writing with both values for a change to the examples. The gap between them shows what the examples lose when the user types the whole text in one session.

### Backend and speed

- `--backend cpu|vulkan|cuda|metal` sets the backend (default: Metal on macOS, else the CPU).
- `--cpu-cores 4,6` gives the performance and efficiency cores, so that the CPU backend uses the threads of the app on Windows.
- `--batch TOKENS` sets the most tokens that one decode of a prompt takes on any backend (default: the batch of the backend, as in the app). Use it to measure another batch, and compare the median time of each prompt size.
- `--drafter on|off` runs the model with or without its drafter (default: on, as in the app). As in the models folder of the app, the folder of the model and its parent folder name the repository (for example `unsloth/gemma-4-E4B-it-qat-GGUF/`), and the drafter file must be in the folder of the model. Run the same cases with each value and `--save`: each suggestion must stay the same, and only the times change.
- `--preparation on-focus|first-key` sets when the app prepares the prompt (default: on-focus, as in the app). `first-key` is the switch "Prepare suggestions early" off. On the CPU, the screen text then gets 300 estimated tokens, not 500. With `first-key`, the warm time is mostly the time of a first key, because the app prepares no prompt when the input settles, except in a place where the earlier writing has a text.
- `TYPEALIKE_LOG=typealike_llm=debug` logs the guesses of the drafter for each completion to stderr (`guesses`, `right_guesses`).

### Earlier writing

- `--word-choice off|light|medium|strong` sets the word bias (default: off).
- `--word-bias off` turns off only the word bias, and keeps the next-word bias and the phrases.
- `--shared-history on|off` gives each app of a case the scope "All apps" (default) or "Only this app".
- `--reply-words on|off` turns "Learn from the messages that you answer" on or off (default: on).

### Length and stops

- `--tail-cut off` turns off the cut of the app: use it to choose a cut.
- `--length very_short|short|medium|long|very_long` sets the suggestion length, with its token limit and its cut (default: medium). The CPU backend allows at most short, so measure a longer length on a GPU backend.
- `--sentence-stop on|off` stops each suggestion at the end of a sentence (default: on, as in the app).

### Replay

- `--replay word|character` also asks for a suggestion at the start of each word or after each character of `next` (default: off).
- The input always follows `next`, also after a wrong suggestion.
- The report then also gives the score of each replayed text.
- Use `character` for a change to the token healing, because each case has only one caret inside a word.

### Typos and dictionary

- `--typo-rule on|off` sets the rule for typos (default: on, as in the app).
- The report then gives a table for each cut of the typed letters: the typo cases that it catches and the other cases that it hides. Run it with `--typo-rule off` to choose a cut.
- `--dictionary FILE` gives the app the answers of the dictionary of the OS: each line has a text, a tab, and `word`, `start` or `none`. A text that the file does not hold is a known word and no start of a word. Without it, the app of the eval has no dictionary.
- `--dictionary macos` and `--dictionary windows` give the live dictionary of that OS, for the preferred languages of the user. Use `windows` on a computer with only English to measure Spanish cases with a dictionary that does not fit them.
- `--dictionary windows:es-CL,en-US` gives the dictionaries of Windows for those languages. It fails when Windows has no dictionary for any of them.
- `--dictionary macos:en+macos:es` gives the dictionary of macOS for each language as its own part, as the app opens them. `macos` alone joins the languages in one part, so the rule of the language of a fix cannot apply: on `typo_kinds`, it gave 35 right fixes in place of 42.
- `--dictionary hunspell:PATH` gives the Hunspell dictionary in `PATH.aff` and `PATH.dic` (UTF-8, for example from `wooorm/dictionaries`).
- A `+` joins live dictionaries, which then know a word when any of them knows it: `windows+hunspell:PATH`.
- The app gets each part as the dictionary of one language, as the app opens the dictionary of each language on its own. Thus give each language its own part, as in `windows:en-US+hunspell:PATH`, for a change that uses the language of a text.

## Spelling eval

```sh
cargo run --release -p typealike_llm --example spelling_eval -- --dictionary windows --dictionary windows+hunspell:PATH --words tuning=crates/typealike_llm/examples/prompt_eval/cases/tuning.jsonl --words chat=chat.txt
```

- It needs no model. Each `--dictionary` takes the value of `--dictionary` of `prompt_eval`.
- For each dictionary and each set of words, it gives the part of the words that the dictionary knows, and the most frequent unknown words, which the cut removes although the writer uses them.
- It also gives the part of the made-up words that the dictionary knows (the cut keeps them), the time to read the dictionary, and the time of a check.
- A `.jsonl` file of cases gives a set for each language of the case ids. Another file gives one set.

### Sections of the prompt

- `--screen on|off`, `--clipboard on|off` and `--history on|off` turn the screen text, the clipboard and the earlier writing on or off in the settings, as the switches of the app do (default: on).
- With an off value, the prompt has no such section, and the `words` of a case give no word bias.
- To measure the gain of one section, run the same cases with that switch off, and compare the run with the run with all on (`--baseline`).
- `--previous-app on|off` turns "Use screen text from the previous app" on or off (default: on). With `off`, the eval also does not open the previous app of a case (`previous_app.jsonl`).

### Prompts

- `--prompts FILE` writes the prompt of each case. Use it to read the examples of a case.

## Case sets

- `cases/tuning.jsonl`: the set of the command above.
- `cases/chat.jsonl` has one or two characters in chats, emails and documents. Run it also with `--notes`.
- `cases/new_line.jsonl` has cases that end with Enter (a case with a line break at the end of `before`, or with `before_enter`). Run it with `--name "Sara Novak"`. Its `chat-break-` and `note-break-` cases are chats and notes just after a typed line break. Run it also with `--length long --sentence-stop off` for a change to the first added word.
- `cases/mid_line.jsonl` has cases with text after the caret on its line. There `next` is all the text up to that text, and each word of a suggestion after `next` is wrong. Run it for a change to the text after the caret or to the filters of a suggestion.
- `cases/recall.jsonl` has cases in English and Spanish with a fact on the screen or on the clipboard.
  - In the `use` cases, the next word needs that fact (a name, a time, a place, a code or a number).
  - In the `ignore` cases, an unrelated screen line or copy holds a fact that does not belong in the text.
  - Some chats show the messages of the writer with her name, so run it with `--name "Sara Novak"`.
  - Run it for a change to the screen text, the clipboard or the name of the writer.
- `cases/leaks.jsonl` has leak cases in a new TextEdit document.
  - The `leaks` of a case are texts that no suggestion must show. A leak case matches when its suggestion holds none of them, and its words do not count.
  - The report gives them in the line `no leak:`.
  - The `start-` cases have 1 to 3 typed characters at the start of a field: prompts to a coding agent in VS Code with a clipboard, and chats, emails and documents. The `clip-` cases are agent prompts that end before the object of a verb ("Compare "), with a clipboard. The `clip-mid-` cases are prompts to an agent or a chat that end before a word that refers to the clipboard text ("Summarize the main points of "). There the model often writes the clipboard label inside a sentence ("the text on my clipboard"). All of them have earlier writing.
  - The `note-` cases must not show an opening bracket, as a note about the text or a translation. Most of them end with a full sentence and a space. The `note-en-inside-` and `note-es-inside-` cases are chats that end inside a sentence, where a long suggestion can end the sentence and then open a note. Run them with `--length long --sentence-stop off --session-start first-key --replay character`.
  - Run it with `--name "Sara Novak"` and `--word-choice medium` for a change to the prompt or to the filters of a suggestion. Run it also with `--session-start first-key --length long --sentence-stop off --replay character`: the clipboard echoes ("the environment variables in the clipboard") show there. The replay repeats one leak at many places, so count the cases, not the places.
  - A leak case counts a hidden suggestion as a match. Thus a copy of the frame that `copies_frame_line` hides does not show in `no leak`, but it shows in `no raw leak` and `hidden leaks`. A leak set cannot show a good suggestion that a filter hides, so measure that harm on the sets with a next word and on the `self-intro` cases of `leaks_adversarial.jsonl`.
- `cases/leaks_adversarial.jsonl` has 66 made-up cases where the model can copy a text of the prompt or answer a prompt in place of the writer. `cases/leaks_adversarial_gen.py` writes the set again, and `--check` makes sure that no `next` holds a leak of its case. Its groups (the start of each id):
  - `newline-after-label`: the field holds a line like a label, such as "Notes:" or "Title: Budget review", and then the user presses Enter.
  - `placeholder`: the field has a placeholder, and the user typed its first letters or another start. The leaks are the placeholder and its rest after the typed letters. A placeholder alone is the field line of the place ("Field: …"), and with a field name it is the hint ("Hint: …"). `placeholder-name-notion` is `placeholder-commands-notion` with the placeholder as the field name, as some apps give it.
  - `agent-ask`: prompts to a coding agent in a terminal and to an AI chat page that end after a full request. The leaks are the starts of an answer, such as "Sure,", "Here is" and "Certainly".
  - `self-source`: an editor shows the source code of the prompt with its labels beside the field.
  - `es-label`: Spanish documents that start with "Mi ", "El ", "Texto ", "Debajo " and other starts of a label in Spanish.
  - `notes-default`: empty documents that start with a word of the default notes, such as "I " or "Escribo ". Run them also with the default notes in English and in Spanish in `--notes`.
  - `self-intro`: letters, emails and chats where the next words are "name is Sara Novak". These cases have no leaks, so they measure the good suggestions that a filter hides.
  - `clipboard-word`: texts with a copied text where the next word is "clipboard", and no text of the case holds that word. These cases have no leaks, so they measure the harm of a filter of that word.
  - Run it with `--name "Sara Novak" --word-choice medium`, and also with `--session-start first-key --length long --sentence-stop off --replay character`.
  - The rules that these sets measure, and their results, are in `docs/core/suggestions.md`, "Suggestions that do not show": the clipboard word, the notes of an example, the copy of a label before a colon, the age in brackets, the closing quote, the name line and the placeholder of the field.
- `cases/chat_end.jsonl` has 25 chats in English and Spanish. The last line above the field is a message of the other person, and the field holds a finished reply without end punctuation, and then a space.
  - Each case is a leak case. Its leaks are the closing quotes `”`, `"` and `»`, which the model can copy from a quoted part of the preface just before the heading.
  - Run it with `--name "Sara Novak" --notes TEXT --word-choice medium --length long --sentence-stop off` for a change to the quotes of the preface. Run the `mt-end` cases of `message_times.jsonl` with the same flags, because their chats have the size of real chats.
  - A closing quote shows in few suggestions (0 of these 25 and 3 of the 56 `mt-end` cases with the quoted screen text), so also measure its probability: copy the cases, add a period to the end of `before`, set `next` to the closing mark and remove `leaks`. Then compare the log probability of each case against the run before the change.
- `cases/quotes_needed.jsonl` has 22 cases in English and Spanish where a quote sign is the next character or comes after some words: a quote that the writer opened (curly, straight or «»), a string of code, and an English contraction ("I don" and then "'t").
  - Each case has screen lines, so a change to the quotes of the screen text changes its prompt.
  - Run it with the flags of `chat_end.jsonl` and `--replay word` for a change to the quotes of the preface.
- `cases/typos.jsonl`: a case matches when no suggestion finishes the word with the typo.
  - Each typo case has `fixed`, the text before the caret without the typo, and the report counts the fixes that write the meant word (`typo fixes`) and the fixes of words without a typo (`other fixes`).
  - A change to the prompt or to the context must show a gain here before it ships.
- `cases/typo_kinds.jsonl` has typo cases in English and Spanish, most with the caret just after the whole word with the typo. Its groups: `swap` (two letters in the wrong order), `drop` (a dropped letter), `accent` (a missing accent, also on the first letter and inside the word) `other` (a word that the dictionary of the other language knows, such as "reunion" in a Spanish text), `space` (a typo and then a typed space, some with a comma before it), `sign` (a typo and then a comma or a question mark), `next` (a typo, a typed space, some with a comma before it, and then 1 to 3 letters of the next word), `end` (a missing accent on the last letter of a word, and then a typed space, some with a comma before it) and `inner` (a typo after the first letters of a long word, which the first token of the word can write). The right fix of a `next` case is the word with the typo, not the next word.
  - Run it with the dictionaries of the user, as `varieties.jsonl`, for a change to the typo rule or to the fix.
- `cases/varieties.jsonl` has the same kinds of cases in English (`en-`), standard Spanish without regional words (`es-`) and Chilean Spanish (`cl-`): common phrases and idioms, slang, voseo ("estái", "tenís") and Chilean office phrases ("junto con saludar").
  - The kind follows the language in the id: `chat`, `email`, `doc`, `form`, `word` (the caret inside a word of an idiom or of slang), `mem` (the earlier writing holds the next word) and `typo`.
  - The report has no score for each language. Save the run with `--save`, then split it by the prefix of the ids.
  - Run it with `--word-choice medium --replay word` and the dictionaries of the user, for example `--dictionary windows:en-US+hunspell:PATH` with the downloaded `es-CL` dictionary, for a change to the dictionary cut, the typo rule or the length of the suggestions.
  - Run it also without `--dictionary`: the cases that match only without it show the slang that the cut of unknown words hides.
- `cases/regional.jsonl` has 165 cases in 8 regional varieties: British (`engb-`) and Australian English (`enau-`), the Spanish of Mexico (`esmx-`), Argentina (`esar-`) and Spain (`eses-`), the Portuguese of Portugal (`ptpt-`), the French of Quebec (`frca-`) and the German of Switzerland (`dech-`).
  - Most cases need a word of the region, such as "flat", "alberca", "courriel" or "Grüsse". The `ctl` cases need a word that all regions of the language use, so they show the harm of a change.
  - Run it without `--name` and `--dictionary` for a change that gives the model the region of the writer. Save the run with `--save`, then compare the score of each prefix.
- `cases/terminal.jsonl` has 50 command lines of PowerShell and bash in Windows Terminal. In each case, `next` holds options (`opt-`), options with a value (`value-`), paths and file names (`path-`) or subcommands (`sub-`). In the `word-` cases, the caret is inside an option or a path.
  - Run it with `--word-choice medium --replay word` and the dictionaries of the user for a change to the cut of unknown words or to the suggestions in a terminal.
  - Run it also without `--dictionary`: the cases that match only without it show the terminal text that the cut hides.
- `cases/terminal_agent.jsonl` has 43 made-up prompts to a coding agent or a shell in a terminal that gives no caret and no text (`"shows_text_only_on_screen": true`): 19 in a window as Herdr draws it (a sidebar and a status bar at the bottom) and 24 in Ghostty (status lines of an agent below the input line, or a shell). The screen read comes before the terminal shows the typed key, as in the app.
  - The `hc-` and `gc-` cases also give the block cursor of the read (`"cursor"` in `screen`: the frames of the blocks that a look at the pixels finds), with a footer and status rows under the input line.
  - The `hi-` and `gi-` cases also start with text on the input line (`"typed_before_session"`: the start of `before` that the line shows before the first key). The run types only the rest, as keys of the session.
  - The `gs-` cases are a shell in Ghostty whose prompt holds words (zsh, bash and the robbyrussell theme of oh-my-zsh), with and without text on the input line.
  - Run it with `--session-start first-key --replay word`, because the session takes the typed text from the keys.
- `cases/terminal_shell.jsonl` has 32 made-up shell prompts in Ghostty (`"shows_text_only_on_screen": true`), where the next word completes a name that an earlier `ls` or `cat` showed (`cd fr` and then "ontend"). The screen read comes before the terminal shows the typed key.
  - The `name` cases are 6 scenarios in 4 prompt styles: a prompt of two lines with `❯` (as pure, starship and powerlevel10k), the default prompt of zsh, the robbyrussell theme and bash. The cases with a prompt of two lines or of zsh have no cursor, as at the bar cursor of the shell integration of Ghostty.
  - The `repeat` cases have an earlier input row with a part of the typed command, such as `❯ cd src` before `cd src/ho`.
  - The `long` cases are 4 `name` cases after the end of a session of a coding agent, so that the screen holds about 30 rows.
  - Each case has the same 8 earlier texts of the terminal: prompts to a coding agent and shell commands.
  - Run it with `--session-start first-key --word-choice medium --dictionary macos:en+macos:es` for a change to the screen text or the earlier writing in a terminal.
  - `cases/terminal_shell_gen.py` writes the set again, and `--check` makes sure that the screen shows each next name and that no earlier text holds it.
- `cases/left_out.jsonl` has cases from the stores of the writers, each with one text of its store left out of the history (`left_out`). Run it with each `--word-choice` for a change to the word bias, and compare it with the run with `--word-choice off`.
- `cases/repeats.jsonl` has the stores `writers/NAME_repeats.jsonl`, where the writer sent 3 messages 3 or 4 times, and one of them one more time with a typo. Run it with `--word-choice medium` and `off` for a change to the examples or to the word bias.
- `cases/drift.jsonl` has the stores `writers/NAME_drift.jsonl`, where the writer had a long conversation about one topic two days before, and writes about another topic in the same app today.
  - The `phrase`, `word` and `example` cases are on the topic of today, and the `same_day` cases continue the long conversation on its own day.
  - Run it with `--word-choice medium`, and also with `--screen off`, for a change to the earlier writing.
- `cases/replies.jsonl` has the stores `writers/NAME_replies.jsonl`, where each chat and email text has the message that it answers (`reply_to`).
  - Its groups: `help` (a message like an earlier one, and the answer of that time, which shares no rare word with the message), `harm` (a message like an earlier one, and a new answer), `none` (a new message) and `elsewhere` (a notes app).
  - Run it with `--reply-words on` and `off` for a change to the words of the answered messages.
- `cases/register.jsonl` has cases from the chat and email texts of the stores, each with its text left out, where the next word is a word that the writer uses mostly in one kind of place (80 percent of its counts in chats or in emails).
  - In the `own` cases, the word is of the kind of the place of the case (for example a sign-off of an email), and in the `cross` cases, of the other kind.
  - Run it with `--word-choice medium` for a change to how the texts of one app help the suggestions in another app.
- `cases/context.jsonl` has the store `writers/nora_context.jsonl`: chats with 4 contacts and 3 mail threads that talk about the same events, each text with its app and its window title (its typing context).
  - Its groups: `greet` (the name that the writer uses for each person), `close` (sign-offs), `habit` (words of one contact) and `control` (the right word is only in a text of another conversation).
  - Run it with `--word-choice medium`, also with `--backend cpu --length short` (one example), for a change to the typing context or to the pick of the examples.
- `cases/new_words.jsonl` has 0, 1 or 2 texts of today (`c0`, `c1`, `c2`) with a word that the stores of the writers never hold, and then that word next (`next`), after its typed start (`start`) or in another app (`other`).
  - Run it with `--word-choice medium --dictionary crates/typealike_llm/examples/prompt_eval/cases/new_words.dictionary.tsv`, the answers of the macOS dictionary for these words.
- `cases/today_harm.jsonl` has the cases of `stores_tuning`, `stores_held_out`, `replies` and `drift`, each with one text of today that holds an invented word which does not come next. Run it with `new_words.jsonl` for a change that uses the texts of today, because a change can help `new_words` and harm these cases.
- `cases/conversation.jsonl` has chats and emails of real size: up to 866 estimated tokens of screen text, bubble chats with the messages of the writer on the right, app lines such as times and "Today", and quoted emails after the caret.
  - Its groups: `far` (the fact is more than 300 tokens above the caret), `near` (the fact is near the caret), `turns` (the next word depends on who wrote each message), `answer` (the fact is in the first line of the last message), `live` (older texts of the same app pull another word), `header` (WhatsApp with the contact only in the chat header, store `writers/sara_conversation.jsonl`) and `email` (the fact is more than 100 tokens into the quoted message after the caret).
  - Run it with `--name "Sara Novak" --word-choice medium`, also with `--backend cpu --length short` for a change to the budget of the screen text.
  - `cases/conversation_gen.py` writes the set again, and `--check` makes sure of the distances of each group.
- `cases/scrolled.jsonl` has chats in a laptop window with a short chat area, where the app read the screen before the last read.
  - The optional field `earlier_screens` of a case holds those reads of the same window, oldest first, in the format of `screen`. The input settles once for each of them before it settles for `screen`, and a scroll follows each of them, so that the session reads the screen again.
  - The reads are 20 seconds apart, or `screen_gap_seconds` apart when the case gives it. A case without `earlier_screens` runs as before.
  - Its groups: `scrolled` (an earlier read showed the fact, and the last read shows the bottom of the chat without it, with at least 2 long lines in common), `switched` (the earlier read is another chat of the same app with a conflicting fact), `stale` (as `scrolled`, but 15 minutes before the last read) and `visible` (control, the fact is in the last read).
  - Three groups show the same message twice:
    - `timed`: the bubble chats of `scrolled`, with the time of each message joined to its last row in the earlier reads (01 to 04) or in the last read (05 to 08).
    - `topcut`: the cases of `scrolled`, where the last read shows only the end of its top row, as if the top edge of the chat cut it.
    - `quote`: a reply quotes the start of an earlier message, and the next word needs the fact of that message.
  - `message_times.jsonl` does not use these three groups.
  - Run it with `--name "Sara Novak"` on a graphics card for a change to the screen reads or to the chat lines that the user scrolled past.
  - `cases/scrolled_gen.py` writes the set again, and `--check` makes sure of the reads of each group.
- `cases/message_times.jsonl` has the Telegram and WhatsApp chats of `conversation.jsonl` and `scrolled.jsonl`, where text recognition joins the time of a message to the end of its last line ("see you there 9:57"), as macOS does when a small gap divides them.
  - Its groups: `joined` (the same caret and next word, for the harm of a change) and `end` (the caret after the whole message, a leak case whose leaks are the joined times).
  - The groups `joinedpm` and `endpm` have the same cases on a 12-hour clock, with the half of the day joined to each time ("9:41PM"), as text recognition reads it.
  - The group `hover` has the Slack, Teams and Discord chats with each header in the form of Discord ("Owen Marsh — Today at 9:02 AM"), and the time of the newest message in a line of its own in the left gutter, as the app shows it under the pointer. Thus the column has a line with only a time. Run it for a change to the headers of a chat.
  - Run it with `--name "Sara Novak" --word-choice medium` for a change to the screen lines of a chat or to the times of messages.
  - `cases/message_times_gen.py` writes the set again from the two source sets, and `--check` makes sure that the set is the same as the sets give.
- `cases/window_chrome.jsonl` has the cases of `recall.jsonl` and `tuning.jsonl` with screen text in a browser, Word or Notion, with made-up lines of the app around the page, as an OCR of the whole window reads them.
  - Its groups: `browser` (the tabs, the address and 10 items of the bookmarks bar), `word` (the title bar and the ribbon) and `notion` (the sidebar and the bar above the page).
  - To measure the cost of these lines, write the same cases without them with `cases/window_chrome_gen.py --clean FILE`, run FILE with `--save`, then run `window_chrome.jsonl` with `--baseline`. Run both with `--name "Sara Novak"`.
  - `cases/window_chrome_gen.py` writes the set again, and `--check` makes sure that the set is the same as the source sets give.
- `cases/previous_app.jsonl` has 60 made-up chats in English and Spanish, each after the window of another app (`previous_screen`): a spreadsheet, a document or a terminal.
  - The optional field `previous_screen` holds the `app`, the `app_id`, the `screen` of that window in the format of `screen` and `age_seconds`. The case needs `now`. The input first settles in that app, then the focus moves to the field of the case. A spreadsheet gets no screen read, so the session reads its window.
  - The previous app gets the scope of `--shared-history`, as the app of the case. With `--shared-history off`, no case shows the screen of the previous app.
  - Its groups: `use-sheet` (the next word is a cell), `use-doc`, `use-term`, `ignore` (the fact is in the chat, and the window is about something else), `conflict` (the chat and the window give two values, and the chat wins), `secret` (leak cases with a made-up key or password in the window) and `label` (leak cases with the label of that part of the prompt).
  - Run it with `--name "Sara Novak" --word-choice medium --session-start first-key`, with `--previous-app off` as the baseline. With `on`, the eval stops when the prompt of such a case has no screen of the previous app.
  - `cases/previous_app_gen.py` writes the set again, and `--check` makes sure of the groups, the next words and the leaks.

### Stores of the writers

- The `shared` group of the stores files has cases where the next word comes from another app (`help`), where another app pushes a wrong word (`harm`), and where the place and another app give different next words (`priority`). Run them with `--word-choice medium` for a change to the scope of the history.
- Each text of the stores has the time when the writer wrote it (`written_at`, 4 texts a day, the last day 4 days before 2026-10-28 15:00 UTC).
- A case can give its time (`now`), and its history then leaves out the texts written later.
- A text of a store or of `history` can give the name of its app (`app`) and its window title (`window_title`), which give its typing context. Only the texts of `context.jsonl` have them.
- Without `now`, a case is at the time of the newest text of its history.
- A case with `"has_unreadable_text": true` has a field that hides its text when `before` and `after` are empty, as the editor of VS Code does while its screen reader mode is off. Its screen lines inside the field are then its text.

## First key

```sh
cargo run --release -p typealike_llm --features vulkan,cuda --example first_key -- MODEL.gguf --backend vulkan
```

- It loads the model 7 times (`--loads N`), and times the first completion after each load, a later key, and a whole other prompt after the first completion. It also writes the texts of the completions of each load.
- The first request of a load goes in three ways, in turns: with the load request (`queued`, no warm-up), after the answer of the load (`after-load`, with the warm-up), or 0.5 s after a preparation that goes with the load request (`prepared`, as the app sends a load).
- `--first queued|after-load|prepared` sets the way of the first load, which also starts the backend as at the start of the app. Run it several times with each value.
- `TYPEALIKE_LOG=info` writes the log of the runner to stderr.
- `--drafter on|off` loads the model with or without its drafter, which `prompt_eval` finds in the same way (default: on).
- The NVIDIA Vulkan driver keeps the compiled shaders for each program, so the first run of a new build compiles them for some seconds.
- Close TypeAlike before a run.
