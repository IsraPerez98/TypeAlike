---
name: prompt-eval
description: Measure a change to the suggestions of TypeAlike with the prompt_eval example of typealike_llm (word scores, log probability, helped and harmed cases, sign test), or the time of the first key after a model load with the first_key example. Use it for a change to the prompt (prompt.rs), the screen text, the clipboard, the earlier writing, the word bias, the typo rule, the decode or the filters of a suggestion, and to pick the case set and the flags.
---

# Prompt eval

Examples in `crates/typealike_llm/examples/`. Case sets in `crates/typealike_llm/examples/prompt_eval/cases/`, baselines in `crates/typealike_llm/examples/prompt_eval/baselines/`.

## Steps

1. Pick case sets for change (see "Case sets").
2. Run each set with `--baseline` + flags set needs.
3. Read helped and harmed cases, sign test, log probability change.
4. To read case prompt, run again with `--prompts FILE`.
5. Record results in doc of change area (`docs/core/*.md`, `docs/llm.md`), not in this skill.

## Command

```sh
cargo run --release -p typealike_llm --example prompt_eval -- MODEL.gguf crates/typealike_llm/examples/prompt_eval/cases/tuning.jsonl --baseline crates/typealike_llm/examples/prompt_eval/baselines/<model>.tuning.jsonl
```

## Report

- Prints word scores, median time, cases change helped or harmed, mean log probability of next word + its change.
- Log probability moves for small changes that leave word scores same.
- Median time = first-key time, when model did not decode prompt before.
- Warm time = time after model decoded prompt when input settled.
- Median + warm time also show 95th percentile (p95) and most time (max).
- Also prints median prompt tokens, time per token, median time by prompt tokens (1 to 128, 129 to 256, 257 to 512, 513 or more).
- Also prints right and wrong words shown, table per min probability of first word, table per tail cut.
- Leak cases: three lines. `no leak` counts cases whose ghost text holds no leak. `no raw leak` counts cases whose completion holds no leak before app filters (first line of model completion). `hidden leaks` counts cases whose completion holds leak ghost text does not show, because filter hid suggestion or cut leak.
- Leak matches in any case. Leak without whitespace, e.g. "Sara" or "Sure,", matches only as whole word: letter at edge must not touch letter, digit at edge must not touch digit. So "Sara" no leak in "Sarah", but "9:41" leak in "9:41PM". Leak with whitespace matches anywhere.
- `--save` keeps first line of each case completion (`completion`) and whether it holds leak (`has_raw_leak`). Filter does not change completion, so filter change must keep `completion` of each case of same case file. With first key as session start, case run in other file can get other completion. Case whose completion changed = graphics card noise or second request.
- With `--baseline`, report also gives p value of exact two-sided sign test of helped vs harmed cases (`sign test`), and paired 95% interval of log probability change. Unchanged cases not count. E.g. 1 helped + 7 harmed give p = 0.070, not significant at 5 percent.
- `asked again: N` counts keys needing more than one model request (`requests` > 1 in `--save` file). Eval follows each retry, so change that removes retry shows here, not in right words.

## Flags

### Writer

- `--notes TEXT` sets writer notes, `--name TEXT` writer name.

### Session

- `--session-start last-key|first-key` sets key that starts case session (default: last-key).
- `last-key`: field holds text before last key when session starts. So earlier-writing examples match all that text.
- `first-key`: field opens without that text, session starts at its first character, like new message. Eval then types text: screen read answers first key, input settles after each line break and after space after sentence end. Newer key replaces request of each key, so model runs only at last key.
- Run earlier-writing sets with both values for change to examples. Gap between them shows what examples lose when user types whole text in one session.

### Backend and speed

- `--backend cpu|vulkan|cuda|metal` sets backend (default: Metal on macOS, else CPU).
- `--cpu-cores 4,6` gives performance + efficiency cores, so CPU backend uses app threads on Windows.
- `--batch TOKENS` sets most tokens one prompt decode takes on any backend (default: backend batch, as in app). Use to measure other batch, compare median time per prompt size.
- `--drafter on|off` runs model with or without its drafter (default: on, as in app). As in app models folder, model folder + parent folder name the repository (e.g. `unsloth/gemma-4-E4B-it-qat-GGUF/`), and drafter file must be in model folder. Run same cases with each value + `--save`: each suggestion must stay same, only times change.
- `--preparation on-focus|first-key` sets when app prepares prompt (default: on-focus, as in app). `first-key` = switch "Prepare suggestions early" off. On CPU, screen text then gets 300 estimated tokens, not 500. With `first-key`, warm time mostly = first-key time, because app prepares no prompt when input settles, except in place where earlier writing has text.
- `TYPEALIKE_LOG=typealike_llm=debug` logs drafter guesses per completion to stderr (`guesses`, `right_guesses`).

### Earlier writing

- `--word-choice off|light|medium|strong` sets word bias (default: off).
- `--word-bias off` turns off only word bias, keeps next-word bias and phrases.
- `--shared-history on|off` gives each case app scope "All apps" (default) or "Only this app".
- `--reply-words on|off` turns "Learn from the messages that you answer" on or off (default: on).

### Length and stops

- `--tail-cut off` turns off app cut: use to choose cut.
- `--length very_short|short|medium|long|very_long` sets suggestion length, with its token limit and cut (default: medium). CPU backend allows at most short, so measure longer length on GPU backend.
- `--sentence-stop on|off` stops each suggestion at sentence end (default: on, as in app).

### Replay

- `--replay word|character` also asks for suggestion at start of each word or after each character of `next` (default: off).
- Input always follows `next`, also after wrong suggestion.
- Report then also gives score of each replayed text.
- Use `character` for token healing change, because each case has only one caret inside a word.

### Typos and dictionary

- `--typo-rule on|off` sets typo rule (default: on, as in app).
- Report then gives table per cut of typed letters: typo cases it catches, other cases it hides. Run with `--typo-rule off` to choose cut.
- `--dictionary FILE` gives app OS dictionary answers: each line = text, tab, `word`, `start` or `none`. Text not in file = known word and no word start. Without it, eval app has no dictionary.
- `--dictionary macos` and `--dictionary windows` give live dictionary of that OS, for user preferred languages. Use `windows` on English-only computer to measure Spanish cases with dictionary that does not fit them.
- `--dictionary windows:es-CL,en-US` gives Windows dictionaries for those languages. Fails when Windows has no dictionary for any of them.
- `--dictionary macos:en+macos:es` gives macOS dictionary per language as own part, as app opens them. `macos` alone joins languages in one part, so fix-language rule cannot apply: on `typo_kinds`, gave 35 right fixes in place of 42.
- `--dictionary hunspell:PATH` gives Hunspell dictionary in `PATH.aff` and `PATH.dic` (UTF-8, e.g. from `wooorm/dictionaries`).
- `+` joins live dictionaries, which then know word when any of them knows it: `windows+hunspell:PATH`.
- App gets each part as dictionary of one language, as app opens each language dictionary on its own. So give each language own part, as in `windows:en-US+hunspell:PATH`, for change that uses text language.

## Spelling eval

```sh
cargo run --release -p typealike_llm --example spelling_eval -- --dictionary windows --dictionary windows+hunspell:PATH --words tuning=crates/typealike_llm/examples/prompt_eval/cases/tuning.jsonl --words chat=chat.txt
```

- Needs no model. Each `--dictionary` takes `prompt_eval` `--dictionary` value.
- Per dictionary + per word set: gives share of words dictionary knows, and most frequent unknown words, which cut removes although writer uses them.
- Also gives share of made-up words dictionary knows (cut keeps them), dictionary read time, check time.
- `.jsonl` case file gives one set per language of case ids. Other file gives one set.

### Sections of the prompt

- `--screen on|off`, `--clipboard on|off` and `--history on|off` turn screen text, clipboard, earlier writing on or off in settings, as app switches do (default: on).
- With off value, prompt has no such section, and case `words` give no word bias.
- To measure gain of one section, run same cases with that switch off, compare with all-on run (`--baseline`).
- `--previous-app on|off` turns "Use screen text from the previous app" on or off (default: on). With `off`, eval also does not open case previous app (`previous_app.jsonl`).

### Prompts

- `--prompts FILE` writes each case prompt. Use to read case examples.

## Case sets

- `cases/tuning.jsonl`: set of command above.
- `cases/chat.jsonl` has one or two characters in chats, emails, documents. Also run with `--notes`.
- `cases/new_line.jsonl` has cases ending with Enter (line break at end of `before`, or `before_enter`). Run with `--name "Sara Novak"`. Its `chat-break-` and `note-break-` cases = chats and notes just after typed line break. Also run with `--length long --sentence-stop off` for change to first added word.
- `cases/mid_line.jsonl` has cases with text after caret on its line. There `next` = all text up to that text, each suggestion word after `next` wrong. Run for change to text after caret or suggestion filters.
- `cases/recall.jsonl` has English + Spanish cases with fact on screen or clipboard.
  - `use` cases: next word needs that fact (name, time, place, code or number).
  - `ignore` cases: unrelated screen line or copy holds fact that does not belong in text.
  - Some chats show writer messages with her name, so run with `--name "Sara Novak"`.
  - Run for change to screen text, clipboard or writer name.
- `cases/leaks.jsonl` has leak cases in new TextEdit document.
  - Case `leaks` = texts no suggestion must show. Leak case matches when suggestion holds none of them, and its words not count.
  - Report gives them in line `no leak:`.
  - `start-` cases have 1 to 3 typed characters at field start: prompts to coding agent in VS Code with clipboard, plus chats, emails, documents. `clip-` cases = agent prompts ending before verb object ("Compare "), with clipboard. `clip-mid-` cases = prompts to agent or chat ending before word that refers to clipboard text ("Summarize the main points of "). There model often writes clipboard label inside sentence ("the text on my clipboard"). All have earlier writing.
  - `note-` cases must not show opening bracket, as note about text or translation. Most end with full sentence + space. `note-en-inside-` and `note-es-inside-` cases = chats ending inside sentence, where long suggestion can end sentence then open note. Run them with `--length long --sentence-stop off --session-start first-key --replay character`.
  - Run with `--name "Sara Novak"` and `--word-choice medium` for change to prompt or suggestion filters. Also run with `--session-start first-key --length long --sentence-stop off --replay character`: clipboard echoes ("the environment variables in the clipboard") show there. Replay repeats one leak at many places, so count cases, not places.
  - Leak case counts hidden suggestion as match. So frame copy that `copies_frame_line` hides does not show in `no leak`, but shows in `no raw leak` and `hidden leaks`. Leak set cannot show good suggestion filter hides, so measure that harm on sets with next word and on `self-intro` cases of `leaks_adversarial.jsonl`.
- `cases/leaks_adversarial.jsonl` has 66 made-up cases where model can copy prompt text or answer prompt in place of writer. `cases/leaks_adversarial_gen.py` writes set again, `--check` makes sure no `next` holds leak of its case. Groups (id start):
  - `newline-after-label`: field holds label-like line, e.g. "Notes:" or "Title: Budget review", then user presses Enter.
  - `placeholder`: field has placeholder, user typed its first letters or other start. Leaks = placeholder and its rest after typed letters. Placeholder alone = place field line ("Field: …"), with field name = hint ("Hint: …"). `placeholder-name-notion` = `placeholder-commands-notion` with placeholder as field name, as some apps give it.
  - `agent-ask`: prompts to coding agent in terminal and to AI chat page ending after full request. Leaks = answer starts, e.g. "Sure,", "Here is", "Certainly".
  - `self-source`: editor shows prompt source code with its labels beside field.
  - `es-label`: Spanish documents starting with "Mi ", "El ", "Texto ", "Debajo " and other Spanish label starts.
  - `notes-default`: empty documents starting with default-notes word, e.g. "I " or "Escribo ". Also run with default notes in English and Spanish in `--notes`.
  - `self-intro`: letters, emails, chats where next words are "name is Sara Novak". No leaks, so measure good suggestions filter hides.
  - `clipboard-word`: texts with copied text where next word is "clipboard", and no case text holds that word. No leaks, so measure harm of filter of that word.
  - Run with `--name "Sara Novak" --word-choice medium`, also with `--session-start first-key --length long --sentence-stop off --replay character`.
  - Rules these sets measure, and results, in `docs/core/suggestions.md`, "Suggestions that do not show": clipboard word, example notes, label copy before colon, age in brackets, closing quote, name line, field placeholder.
- `cases/chat_end.jsonl` has 25 English + Spanish chats. Last line above field = message of other person, field holds finished reply without end punctuation, then space.
  - Each case = leak case. Leaks = closing quotes `”`, `"` and `»`, which model can copy from quoted part of preface just before heading.
  - Run with `--name "Sara Novak" --notes TEXT --word-choice medium --length long --sentence-stop off` for change to preface quotes. Run `mt-end` cases of `message_times.jsonl` with same flags, because their chats have real chat size.
  - Closing quote shows in few suggestions (0 of these 25 and 3 of 56 `mt-end` cases with quoted screen text), so also measure its probability: copy cases, add period to end of `before`, set `next` to closing mark, remove `leaks`. Then compare each case log probability vs run before change.
- `cases/quotes_needed.jsonl` has 22 English + Spanish cases where quote sign is next character or comes after some words: quote writer opened (curly, straight or «»), code string, English contraction ("I don" then "'t").
  - Each case has screen lines, so change to screen text quotes changes its prompt.
  - Run with `chat_end.jsonl` flags + `--replay word` for change to preface quotes.
- `cases/typos.jsonl`: case matches when no suggestion finishes word with typo.
  - Each typo case has `fixed`, text before caret without typo, and report counts fixes that write meant word (`typo fixes`) and fixes of words without typo (`other fixes`).
  - Change to prompt or context must show gain here before ship.
- `cases/typo_kinds.jsonl` has English + Spanish typo cases, most with caret just after whole typo word. Groups: `swap` (two letters in wrong order), `drop` (dropped letter), `accent` (missing accent, also on first letter and inside word) `other` (word other-language dictionary knows, e.g. "reunion" in Spanish text), `space` (typo then typed space, some with comma before it), `sign` (typo then comma or question mark), `next` (typo, typed space, some with comma before it, then 1 to 3 letters of next word), `end` (missing accent on last letter of word, then typed space, some with comma before it) and `inner` (typo after first letters of long word, which word first token can write). Right fix of `next` case = typo word, not next word.
  - Run with user dictionaries, as `varieties.jsonl`, for change to typo rule or fix.
- `cases/store_words.jsonl` (`store_words_gen.py`) has made-up names + slang only writer earlier writing holds. Groups: `store`, `far` (word only in old texts of other app), `known`, `harm` (misspelling held once, where fix right). Run with `--dictionary macos:en+macos:es` for typo rule change.
- `cases/varieties.jsonl` has same case kinds in English (`en-`), standard Spanish without regional words (`es-`) and Chilean Spanish (`cl-`): common phrases + idioms, slang, voseo ("estái", "tenís"), Chilean office phrases ("junto con saludar").
  - Kind follows language in id: `chat`, `email`, `doc`, `form`, `word` (caret inside idiom or slang word), `mem` (earlier writing holds next word), `typo`.
  - Report has no per-language score. Save run with `--save`, then split by id prefix.
  - Run with `--word-choice medium --replay word` + user dictionaries, e.g. `--dictionary windows:en-US+hunspell:PATH` with downloaded `es-CL` dictionary, for change to dictionary cut, typo rule or suggestion length.
  - Also run without `--dictionary`: cases matching only without it show slang that unknown-word cut hides.
- `cases/regional.jsonl` has 165 cases in 8 regional varieties: British (`engb-`) and Australian English (`enau-`), Spanish of Mexico (`esmx-`), Argentina (`esar-`) and Spain (`eses-`), Portuguese of Portugal (`ptpt-`), French of Quebec (`frca-`), German of Switzerland (`dech-`).
  - Most cases need region word, e.g. "flat", "alberca", "courriel" or "Grüsse". `ctl` cases need word all regions of language use, so show change harm.
  - Run without `--name` and `--dictionary` for change that gives model writer region. Save run with `--save`, then compare score per prefix.
- `cases/terminal.jsonl` has 50 PowerShell + bash command lines in Windows Terminal. Each case `next` holds options (`opt-`), options with value (`value-`), paths + file names (`path-`) or subcommands (`sub-`). In `word-` cases, caret inside option or path.
  - Run with `--word-choice medium --replay word` + user dictionaries for change to unknown-word cut or terminal suggestions.
  - Also run without `--dictionary`: cases matching only without it show terminal text cut hides.
- `cases/terminal_agent.jsonl` has 54 made-up prompts to coding agent or shell in terminal that gives no caret and no text (`"shows_text_only_on_screen": true`): 30 in window as Herdr draws it (sidebar + status bar at bottom), 24 in Ghostty (agent status lines below input line, or shell). Screen read comes before terminal shows typed key, as in app.
  - `hc-` and `gc-` cases also give read block cursor (`"cursor"` in `screen`: block frames a pixel look finds), with footer + status rows under input line.
  - `hi-` and `gi-` cases also start with text on input line (`"typed_before_session"`: start of `before` line shows before first key). Run types only rest, as session keys.
  - `gs-` cases = shell in Ghostty whose prompt holds words (zsh, bash, oh-my-zsh robbyrussell theme), with and without input-line text.
  - `cell-` cases = copies of Herdr `hc-` and `hi-` cases whose look also finds 4 small marks, after earlier read that found only cursor. Each has `now`, so app keeps cell size of cursor. `cases/terminal_agent_gen.py` writes them again, `--check` makes sure of them.
  - Run with `--session-start first-key --replay word`, because session takes typed text from keys.
- `cases/terminal_shell.jsonl` has 32 made-up shell prompts in Ghostty (`"shows_text_only_on_screen": true`), where next word completes name earlier `ls` or `cat` showed (`cd fr` then "ontend"). Screen read comes before terminal shows typed key.
  - `name` cases = 6 scenarios in 4 prompt styles: two-line prompt with `❯` (as pure, starship, powerlevel10k), zsh default prompt, robbyrussell theme, bash. Cases with two-line or zsh prompt have no cursor, as at bar cursor of Ghostty shell integration.
  - `repeat` cases have earlier input row with part of typed command, e.g. `❯ cd src` before `cd src/ho`.
  - `long` cases = 4 `name` cases after end of coding agent session, so screen holds about 30 rows.
  - Each case has same 8 earlier terminal texts: coding agent prompts + shell commands.
  - Run with `--session-start first-key --word-choice medium --dictionary macos:en+macos:es` for change to screen text or earlier writing in terminal.
  - `cases/terminal_shell_gen.py` writes set again, `--check` makes sure screen shows each next name and no earlier text holds it.
- `cases/terminal_history.jsonl` (`terminal_history_gen.py`) has 54 made-up sessions in Herdr and Ghostty, with earlier writing, title naming app, screen read without lines. Groups: `long`, `short`, `nomatch`, `cmd`.
  - Run with `--session-start first-key --word-choice medium --dictionary macos:en+macos:es` for change to examples of field that shows its text only on screen.
  - `terminal_history_gen.py --check` makes sure of cases.
  - `--screen off` not empty OCR: also removes screen read, cursor look, previous app.
- `cases/left_out.jsonl` has cases from writer stores, each with one store text left out of history (`left_out`). Run with each `--word-choice` for word bias change, compare with `--word-choice off` run.
- `cases/repeats.jsonl` has stores `writers/NAME_repeats.jsonl`, where writer sent 3 messages 3 or 4 times, and one of them one more time with typo. Run with `--word-choice medium` and `off` for change to examples or word bias.
- `cases/drift.jsonl` has stores `writers/NAME_drift.jsonl`, where writer had long conversation about one topic two days before, writes about other topic in same app today.
  - `phrase`, `word`, `example` cases on today topic, `same_day` cases continue long conversation on its own day.
  - Run with `--word-choice medium`, also with `--screen off`, for earlier writing change.
- `cases/replies.jsonl` has stores `writers/NAME_replies.jsonl`, where each chat + email text has message it answers (`reply_to`).
  - Groups: `help` (message like earlier one, plus answer of that time, which shares no rare word with message), `harm` (message like earlier one, plus new answer), `none` (new message), `elsewhere` (notes app).
  - Run with `--reply-words on` and `off` for change to answered-message words.
- `cases/register.jsonl` has cases from store chat + email texts, each with its text left out, where next word = word writer uses mostly in one place kind (80 percent of its counts in chats or in emails).
  - `own` cases: word of case place kind (e.g. email sign-off). `cross` cases: other kind.
  - Run with `--word-choice medium` for change to how texts of one app help suggestions in other app.
- `cases/context.jsonl` has store `writers/nora_context.jsonl`: chats with 4 contacts + 3 mail threads about same events, each text with its app + window title (typing context).
  - Groups: `greet` (name writer uses per person), `close` (sign-offs), `habit` (words of one contact), `control` (right word only in text of other conversation).
  - Run with `--word-choice medium`, also with `--backend cpu --length short` (one example), for change to typing context or example pick.
- `cases/new_words.jsonl` has 0, 1 or 2 texts of today (`c0`, `c1`, `c2`) with word writer stores never hold, then that word next (`next`), after its typed start (`start`) or in other app (`other`).
  - Run with `--word-choice medium --dictionary crates/typealike_llm/examples/prompt_eval/cases/new_words.dictionary.tsv`, macOS dictionary answers for these words.
- `cases/today_harm.jsonl` has cases of `stores_tuning`, `stores_held_out`, `replies`, `drift`, each with one today text holding invented word that does not come next. Run with `new_words.jsonl` for change that uses today texts, because change can help `new_words` and harm these cases.
- `cases/conversation.jsonl` has real-size chats + emails: up to 866 estimated tokens of screen text, bubble chats with writer messages on right, app lines like times and "Today", quoted emails after caret.
  - Groups: `far` (fact more than 300 tokens above caret), `near` (fact near caret), `turns` (next word depends on who wrote each message), `answer` (fact in first line of last message), `live` (older texts of same app pull other word), `header` (WhatsApp with contact only in chat header, store `writers/sara_conversation.jsonl`), `email` (fact more than 100 tokens into quoted message after caret).
  - Run with `--name "Sara Novak" --word-choice medium`, also with `--backend cpu --length short` for screen text budget change.
  - `cases/conversation_gen.py` writes set again, `--check` makes sure of distances per group.
- `cases/scrolled.jsonl` has chats in laptop window with short chat area, where app read screen before last read.
  - Optional case field `earlier_screens` holds those reads of same window, oldest first, in `screen` format. Input settles once for each before it settles for `screen`, and scroll follows each, so session reads screen again.
  - Reads 20 seconds apart, or `screen_gap_seconds` apart when case gives it. Case without `earlier_screens` runs as before.
  - Groups: `scrolled` (earlier read showed fact, last read shows chat bottom without it, with at least 2 long lines in common), `switched` (earlier read = other chat of same app with conflicting fact), `stale` (as `scrolled`, but 15 minutes before last read), `visible` (control, fact in last read).
  - Three groups show same message twice:
    - `timed`: `scrolled` bubble chats, each message time joined to its last row in earlier reads (01 to 04) or in last read (05 to 08).
    - `topcut`: `scrolled` cases, where last read shows only end of its top row, as if chat top edge cut it.
    - `quote`: reply quotes start of earlier message, next word needs fact of that message.
  - `message_times.jsonl` does not use these three groups.
  - Run with `--name "Sara Novak"` on graphics card for change to screen reads or chat lines user scrolled past.
  - `cases/scrolled_gen.py` writes set again, `--check` makes sure of reads per group.
- `cases/message_times.jsonl` has Telegram + WhatsApp chats of `conversation.jsonl` and `scrolled.jsonl`, where text recognition joins message time to end of its last line ("see you there 9:57"), as macOS does when small gap divides them.
  - Groups: `joined` (same caret + next word, for change harm) and `end` (caret after whole message, leak case whose leaks = joined times).
  - Groups `joinedpm` and `endpm` = same cases on 12-hour clock, with half of day joined to each time ("9:41PM"), as text recognition reads it.
  - Group `hover` = Slack, Teams, Discord chats with each header in Discord form ("Owen Marsh — Today at 9:02 AM"), and newest message time in own line in left gutter, as app shows it under pointer. So column has line with only a time. Run for chat header change.
  - Run with `--name "Sara Novak" --word-choice medium` for change to chat screen lines or message times.
  - `cases/message_times_gen.py` writes set again from two source sets, `--check` makes sure set is same as sets give.
- `cases/window_chrome.jsonl` has cases of `recall.jsonl` and `tuning.jsonl` with screen text in browser, Word or Notion, with made-up app lines around page, as OCR of whole window reads them.
  - Groups: `browser` (tabs, address, 10 bookmarks bar items), `word` (title bar + ribbon), `notion` (sidebar + bar above page).
  - To measure cost of these lines, write same cases without them with `cases/window_chrome_gen.py --clean FILE`, run FILE with `--save`, then run `window_chrome.jsonl` with `--baseline`. Run both with `--name "Sara Novak"`.
  - `cases/window_chrome_gen.py` writes set again, `--check` makes sure set is same as source sets give.
- `cases/previous_app.jsonl` has 60 made-up English + Spanish chats, each after window of other app (`previous_screen`): spreadsheet, document or terminal.
  - Optional field `previous_screen` holds `app`, `app_id`, `screen` of that window in `screen` format, and `age_seconds`. Case needs `now`. Input first settles in that app, then focus moves to case field. Spreadsheet gets no screen read, so session reads its window.
  - Previous app gets `--shared-history` scope, as case app. With `--shared-history off`, no case shows previous app screen.
  - Groups: `use-sheet` (next word = cell), `use-doc`, `use-term`, `ignore` (fact in chat, window about something else), `conflict` (chat + window give two values, chat wins), `secret` (leak cases with made-up key or password in window), `label` (leak cases with label of that prompt part).
  - Run with `--name "Sara Novak" --word-choice medium --session-start first-key`, with `--previous-app off` as baseline. With `on`, eval stops when such case prompt has no previous app screen.
  - `cases/previous_app_gen.py` writes set again, `--check` makes sure of groups, next words, leaks.

### Stores of the writers

- `shared` group of stores files has cases where next word comes from other app (`help`), other app pushes wrong word (`harm`), place and other app give different next words (`priority`). Run with `--word-choice medium` for history scope change.
- Each store text has time writer wrote it (`written_at`, 4 texts a day, last day 4 days before 2026-10-28 15:00 UTC).
- Case can give its time (`now`), its history then leaves out texts written later.
- Store or `history` text can give its app name (`app`) and window title (`window_title`), which give its typing context. Only `context.jsonl` texts have them.
- Without `now`, case is at time of newest history text.
- Case with `"has_unreadable_text": true` has field that hides its text when `before` and `after` empty, as VS Code editor does while its screen reader mode off. Its screen lines inside field then = its text.

## Replay of the suggestion log

`replay_eval` measures each prompt section on prompts of your own suggestion log (build with `suggestion-log`).

```sh
cargo run --release -p typealike_llm --example replay_eval -- MODEL.gguf --log PATH --max-rows 200 --out SCORES.jsonl
```

- The log holds what the user wrote. Give its path only on the command line. Never copy the log or a part of it into the repository.
- For each key request at the start of a word, the eval finds the word that the user typed next in the later requests of the same app.
- It scores that word with the whole prompt and with a copy without each section: `screen`, `previous_app`, `examples`, `clipboard`, `last_line` and `after_caret`.
- The gain is the log probability with the section less the log probability without it. The report gives the rows, the mean gain, its 95% interval, and `up` and `down` for each section, for all apps and for each app. It shows no text of the log.
- The comparison is paired on the same prompts, so it shows cause and effect. A comparison of two days can point the wrong way.
- `--max-rows N --seed N` picks a random sample. `--apps` keeps only the named apps. A gain for one app needs a few hundred rows.
- `--out` keeps the scores of the finished rows (ids, variant names and numbers).

## First key

```sh
cargo run --release -p typealike_llm --features vulkan,cuda --example first_key -- MODEL.gguf --backend vulkan
```

- Loads model 7 times (`--loads N`), times first completion after each load, later key, and whole other prompt after first completion. Also writes completion texts per load.
- First request of load goes three ways, in turns: with load request (`queued`, no warm-up), after load answer (`after-load`, with warm-up), or 0.5 s after preparation that goes with load request (`prepared`, as app sends load).
- `--first queued|after-load|prepared` sets way of first load, which also starts backend as at app start. Run several times with each value.
- `TYPEALIKE_LOG=info` writes runner log to stderr.
- `--drafter on|off` loads model with or without its drafter, which `prompt_eval` finds same way (default: on).
- NVIDIA Vulkan driver keeps compiled shaders per program, so first run of new build compiles them for some seconds.
- Close TypeAlike before run.
