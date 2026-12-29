---
name: prompt-eval
description: Measure a change to the suggestions of TypeAlike with the prompt_eval example of typealike_llm (word scores, log probability, helped and harmed cases, sign test), or the time of the first key after a model load with the first_key example. Use it for a change to the prompt (prompt.rs), the screen text, the clipboard, the earlier writing, the word bias, the typo rule, the decode or the filters of a suggestion, and to pick the case set and the flags.
---

# Prompt eval

Examples in `crates/typealike_llm/examples/`. Case sets in `crates/typealike_llm/examples/prompt_eval/cases/`, baselines in `crates/typealike_llm/examples/prompt_eval/baselines/`.

## Steps

1. Pick case sets for change (see "Case sets").
2. Run each set with `--baseline` + flags set needs.
3. Read helped/harmed cases, sign test, log probability change.
4. Read case prompt: rerun with `--prompts FILE`.
5. Record results in change-area doc (`docs/core/*.md`, `docs/llm.md`), not skill.

## Command

```sh
cargo run --release -p typealike_llm --example prompt_eval -- MODEL.gguf crates/typealike_llm/examples/prompt_eval/cases/tuning.jsonl --baseline crates/typealike_llm/examples/prompt_eval/baselines/<model>.tuning.jsonl
```

## Report

- Prints word scores, median time, helped/harmed cases, mean next-word log probability + change.
- Log probability moves on small changes that leave word scores same.
- Median time = first-key time, model not decoded prompt before.
- Warm time = time after model decoded prompt on input settle.
- Median + warm time also show p95 (95th percentile) + max.
- Also: median prompt tokens, time per token, median time by prompt tokens (1-128, 129-256, 257-512, 513+).
- Also: right/wrong words shown, table per min first-word probability, table per tail cut.
- Leak cases: three lines. `no leak` = cases whose ghost text holds no leak. `no raw leak` = cases whose completion (first line of model completion) holds no leak before app filters. `hidden leaks` = cases whose completion holds leak ghost text does not show, because filter hid suggestion or cut leak.
- Leak matches in any case. Leak without whitespace (e.g. "Sara", "Sure,") matches only as whole word: edge letter must not touch letter, edge digit must not touch digit. So "Sara" no leak in "Sarah", but "9:41" leak in "9:41PM". Leak with whitespace matches anywhere.
- `--save` keeps first line of each case completion (`completion`) + whether it holds leak (`has_raw_leak`). Filter never changes completion, so filter change must keep `completion` per case of same case file. With first key as session start, case run in other file can get other completion. Changed completion = graphics card noise or second request.
- With `--baseline`, also gives p value of exact two-sided sign test, helped vs harmed (`sign test`), + paired 95% interval of log probability change. Unchanged cases not counted. E.g. 1 helped + 7 harmed → p = 0.070, not significant at 5%.
- `asked again: N` counts keys needing >1 model request (`requests` > 1 in `--save` file). Eval follows each retry, so change removing retry shows here, not in right words.

## Flags

### Writer

- `--notes TEXT` sets writer notes, `--name TEXT` writer name.

### Session

- `--session-start last-key|first-key` sets key that starts case session (default: last-key).
- `last-key`: field holds text before last key at session start. So earlier-writing examples match all that text.
- `first-key`: field opens without that text, session starts at first character, like new message. Eval then types text: screen read answers first key, input settles after each line break + after space after sentence end. Newer key replaces request of each key, so model runs only at last key.
- For examples change, run earlier-writing sets with both values. Gap = what examples lose when user types whole text in one session.

- `--timed-typing on` types whole text of each case at writer pace (150 ms after letter, 250 ms after word, 700 ms after each third word) while model answers in real time. Report gives keys with ghost text before next key + how many right, no other scores. `--save` writes counts per case. Run nothing heavy at same time.

### Backend and speed

- `--backend cpu|vulkan|cuda|metal` sets backend (default: Metal on macOS, else CPU).
- `--cpu-cores 4,6` gives performance + efficiency cores, so CPU backend uses app threads on Windows.
- `--batch TOKENS` sets max tokens per prompt decode, any backend (default: backend batch, as app). To measure other batch, compare median time per prompt size.
- `--drafter on|off` runs model with/without drafter (default: on, as app). As in app models folder, model folder + parent folder name repository (e.g. `unsloth/gemma-4-E4B-it-qat-GGUF/`), drafter file must be in model folder. Run same cases with each value + `--save`: each suggestion must stay same, only times change.
- `--preparation on-focus|first-key` sets when app prepares prompt (default: on-focus, as app). `first-key` = "Prepare suggestions early" off. On CPU, screen text then gets 300 estimated tokens, not 500. With `first-key`, warm time mostly = first-key time, because app prepares no prompt on input settle, except where earlier writing has text.
- `TYPEALIKE_LOG=typealike_llm=debug` logs drafter guesses per completion to stderr (`guesses`, `right_guesses`).

### Earlier writing

- `--word-choice off|light|medium|strong` sets word bias (default: off).
- `--word-bias off` disables only word bias, keeps next-word bias + phrases.
- `--shared-history on|off` gives each case app scope "All apps" (default) or "Only this app".
- `--reply-words on|off` toggles "Learn from the messages that you answer" (default: on).

### Length and stops

- `--tail-cut off` disables app cut: use to choose cut.
- `--length very_short|short|medium|long|very_long` sets suggestion length, with token limit + cut (default: medium). CPU backend allows max short, so measure longer lengths on GPU backend.
- `--sentence-stop on|off` stops each suggestion at sentence end (default: on, as app).

### Replay

- `--replay word|character` also asks suggestion at each word start or after each character of `next` (default: off).
- Input always follows `next`, also after wrong suggestion.
- Report then also scores each replayed text.
- Use `character` for token healing change, since each case has only one caret inside word.

### Typos and dictionary

- `--typo-rule on|off` sets typo rule (default: on, as app).
- Report then gives table per typed-letters cut: typo cases caught, other cases hidden. Run with `--typo-rule off` to choose cut.
- `--dictionary FILE` gives app OS dictionary answers: each line = text, tab, `word`, `start` or `none`. Text not in file = known word, no word start. Without it, eval app has no dictionary.
- `--dictionary macos` / `--dictionary windows` give live OS dictionary for user preferred languages. Use `windows` on English-only computer to measure Spanish cases with dictionary not fitting them.
- `--dictionary windows:es-CL,en-US` gives Windows dictionaries for those languages. Fails when Windows lacks dictionary for any.
- `--dictionary macos:en+macos:es` gives macOS dictionary per language as own part, as app opens them. `macos` alone joins languages in one part, so fix-language rule cannot apply: on `typo_kinds`, gave 35 right fixes vs 42.
- `--dictionary hunspell:PATH` gives Hunspell dictionary in `PATH.aff` + `PATH.dic` (UTF-8, e.g. from `wooorm/dictionaries`).
- `+` joins live dictionaries, which then know word when any knows it: `windows+hunspell:PATH`.
- App gets each part as one-language dictionary, as app opens each language dictionary alone. So give each language own part, as in `windows:en-US+hunspell:PATH`, for change using text language.

## Spelling eval

```sh
cargo run --release -p typealike_llm --example spelling_eval -- --dictionary windows --dictionary windows+hunspell:PATH --words tuning=crates/typealike_llm/examples/prompt_eval/cases/tuning.jsonl --words chat=chat.txt
```

- Needs no model. Each `--dictionary` takes `prompt_eval` `--dictionary` value.
- Per dictionary + word set: share of words dictionary knows, most frequent unknown words (cut removes them though writer uses them).
- Also share of made-up words dictionary knows (cut keeps them), dictionary read time, check time.
- `.jsonl` case file gives one set per language of case ids. Other file gives one set.

### Sections of the prompt

- `--screen on|off`, `--clipboard on|off`, `--history on|off` toggle screen text, clipboard, earlier writing in settings, as app switches do (default: on).
- Off: prompt has no such section, case `words` give no word bias.
- Measure one section gain: run same cases with that switch off, compare vs all-on run (`--baseline`).
- `--previous-app on|off` toggles "Use screen text from recent apps" (default: on). With `off`, eval also does not open case previous apps (`previous_app.jsonl`, `recent_apps.jsonl`).

### Prompts

- `--prompts FILE` writes each case prompt. Use to read case examples.

## Case sets

- `cases/tuning.jsonl`: set of command above.
- `cases/chat.jsonl`: one or two characters in chats, emails, documents. Also run with `--notes`.
- `cases/new_line.jsonl`: cases ending with Enter (line break at end of `before`, or `before_enter`). Run with `--name "Sara Novak"`. `chat-break-` + `note-break-` cases = chats/notes just after typed line break. Also run with `--length long --sentence-stop off` for first-added-word change.
- `cases/mid_line.jsonl`: cases with text after caret on its line. There `next` = all text up to that text, each suggestion word after `next` wrong. Run for after-caret text or suggestion filter change.
- `cases/recall.jsonl`: English + Spanish cases with fact on screen or clipboard.
  - `use` cases: next word needs that fact (name, time, place, code or number).
  - `ignore` cases: unrelated screen line or copy holds fact not belonging in text.
  - Some chats show writer messages with her name, so run with `--name "Sara Novak"`.
  - Run for screen text, clipboard or writer name change.
- `cases/leaks.jsonl`: leak cases in new TextEdit document.
  - Case `leaks` = texts no suggestion may show. Leak case matches when suggestion holds none, its words not counted.
  - Report gives them in line `no leak:`.
  - `start-` cases: 1-3 typed characters at field start: prompts to coding agent in VS Code with clipboard, plus chats, emails, documents. `clip-` cases = agent prompts ending before verb object ("Compare "), with clipboard. `clip-mid-` cases = prompts to agent or chat ending before word referring to clipboard text ("Summarize the main points of "). There model often writes clipboard label inside sentence ("the text on my clipboard"). All have earlier writing.
  - `note-` cases must not show opening bracket, as note about text or translation. Most end with full sentence + space. `note-en-inside-` + `note-es-inside-` cases = chats ending inside sentence, where long suggestion can end sentence then open note. Run them with `--length long --sentence-stop off --session-start first-key --replay character`.
  - Run with `--name "Sara Novak"` + `--word-choice medium` for prompt or suggestion filter change. Also run with `--session-start first-key --length long --sentence-stop off --replay character`: clipboard echoes ("the environment variables in the clipboard") show there. Replay repeats one leak at many places, so count cases, not places.
  - Leak case counts hidden suggestion as match. So frame copy hidden by `copies_frame_line` not in `no leak`, but shows in `no raw leak` + `hidden leaks`. Leak set cannot show good suggestion filter hides, so measure that harm on sets with next word + on `self-intro` cases of `leaks_adversarial.jsonl`.
- `cases/leaks_adversarial.jsonl`: 66 made-up cases where model can copy prompt text or answer prompt instead of writer. `cases/leaks_adversarial_gen.py` rewrites set, `--check` makes sure no `next` holds its case leak. Groups (id start):
  - `newline-after-label`: field holds label-like line, e.g. "Notes:" or "Title: Budget review", then user presses Enter.
  - `placeholder`: field has placeholder, user typed its first letters or other start. Leaks = placeholder + its rest after typed letters. Placeholder alone = place field line ("Field: …"), with field name = hint ("Hint: …"). `placeholder-name-notion` = `placeholder-commands-notion` with placeholder as field name, as some apps give it.
  - `agent-ask`: prompts to coding agent in terminal + AI chat page ending after full request. Leaks = answer starts, e.g. "Sure,", "Here is", "Certainly".
  - `self-source`: editor shows prompt source code with its labels beside field.
  - `es-label`: Spanish documents starting with "Mi ", "El ", "Texto ", "Debajo " + other Spanish label starts.
  - `notes-default`: empty documents starting with default-notes word, e.g. "I " or "Escribo ". Also run with default English + Spanish notes in `--notes`.
  - `self-intro`: letters, emails, chats where next words = "name is Sara Novak". No leaks, so measure good suggestions filter hides.
  - `clipboard-word`: texts with copied text where next word = "clipboard", no case text holds that word. No leaks, so measure harm of that word filter.
  - Run with `--name "Sara Novak" --word-choice medium`, also with `--session-start first-key --length long --sentence-stop off --replay character`.
  - Rules these sets measure + results in `docs/core/suggestions.md`, "Suggestions that do not show": clipboard word, example notes, label copy before colon, age in brackets, closing quote, name line, field placeholder.
- `cases/leaks_short_text.jsonl`: 114 made-up cases with very little text before caret: one sign (`sign`, 78), first letters of a word (`letters`), one word (`word`) or two words (`words`). Chats, mails, notes, code editor, terminal agent, web forms, in English, Spanish + some other languages.
  - Leaks = labels + frame of prompt. In `sign` cases also each opening bracket, because model often writes note about text itself there ("-- (This is the content I am typing)"). Such note uses words of any new label, so list of old labels alone misses it.
  - Run with `--name "Sara Novak" --notes "I write clear and friendly messages. I keep the tone of the conversation." --word-choice medium --session-start first-key --length long --sentence-stop off` for change to heading, frame or healing of last typed word. Default length cuts most notes.
  - Also count cases without ghost text: hidden sign run such as "--" is no leak but no suggestion.
  - `cases/leaks_short_text_gen.py` rewrites set, `--check` makes sure no text of case holds leak.
- `cases/chat_end.jsonl`: 25 English + Spanish chats. Last line above field = other person message, field holds finished reply without end punctuation, then space.
  - Each case = leak case. Leaks = closing quotes `”`, `"`, `»`, which model can copy from quoted part of preface just before heading.
  - Run with `--name "Sara Novak" --notes TEXT --word-choice medium --length long --sentence-stop off` for preface quotes change. Run `mt-end` cases of `message_times.jsonl` with same flags, since their chats have real chat size.
  - Closing quote shows in few suggestions (0 of these 25, 3 of 56 `mt-end` cases with quoted screen text), so also measure its probability: copy cases, add period to end of `before`, set `next` to closing mark, remove `leaks`. Then compare each case log probability vs run before change.
- `cases/quotes_needed.jsonl`: 22 English + Spanish cases where quote sign is next character or comes after some words: quote writer opened (curly, straight or «»), code string, English contraction ("I don" then "'t").
  - Each case has screen lines, so screen text quotes change changes its prompt.
  - Run with `chat_end.jsonl` flags + `--replay word` for preface quotes change.
- `cases/typos.jsonl`: case matches when no suggestion finishes word with typo.
  - Each typo case has `fixed` (text before caret without typo). Report counts fixes writing meant word (`typo fixes`) + fixes of words without typo (`other fixes`).
  - Prompt or context change must show gain here before ship.
- `cases/typo_kinds.jsonl`: English + Spanish typo cases, most with caret just after whole typo word. Groups: `swap` (two letters in wrong order), `drop` (dropped letter), `accent` (missing accent, also on first letter + inside word), `other` (word other-language dictionary knows, e.g. "reunion" in Spanish text), `space` (typo then typed space, some with comma before), `sign` (typo then comma or question mark), `next` (typo, typed space, some with comma before, then 1-3 letters of next word), `end` (missing accent on last letter, then typed space, some with comma before), `inner` (typo after first letters of long word, which word first token can write). Right fix of `next` case = typo word, not next word.
  - Run with user dictionaries, as `varieties.jsonl`, for typo rule or fix change.
- `cases/store_words.jsonl` (`store_words_gen.py`): made-up names + slang only writer earlier writing holds. Groups: `store`, `far` (word only in old texts of other app), `known`, `harm` (misspelling held once, where fix right). Run with `--dictionary macos:en+macos:es` for typo rule change.
- `cases/screen_words.jsonl`: made-up names, products, commands only screen shows, no earlier writing. Groups: `name` (typed start of word), `lower` (same, typed without capital), `whole` + `space` (whole word typed, also with space after), `shell` (terminal that also shows typed line), harm groups where fix right: `partner` (chat partner misspelled word), `near` (screen name starts like typo), `echo` (terminal shows typed typo again).
  - Run with `--session-start first-key --word-choice medium --dictionary macos:en+macos:es` for typo rule change that reads screen. Compare groups from `--save`.
  - `cases/screen_words_gen.py` rewrites set, `--check` makes sure set matches.
- `cases/varieties.jsonl`: same case kinds in English (`en-`), standard Spanish without regional words (`es-`), Chilean Spanish (`cl-`): common phrases + idioms, slang, voseo ("estái", "tenís"), Chilean office phrases ("junto con saludar").
  - Kind follows language in id: `chat`, `email`, `doc`, `form`, `word` (caret inside idiom or slang word), `mem` (earlier writing holds next word), `typo`.
  - Report has no per-language score. Save run with `--save`, split by id prefix.
  - Run with `--word-choice medium --replay word` + user dictionaries, e.g. `--dictionary windows:en-US+hunspell:PATH` with downloaded `es-CL` dictionary, for dictionary cut, typo rule or suggestion length change.
  - Also run without `--dictionary`: cases matching only without it show slang unknown-word cut hides.
- `cases/regional.jsonl`: 165 cases in 8 regional varieties: British (`engb-`) + Australian English (`enau-`), Spanish of Mexico (`esmx-`), Argentina (`esar-`), Spain (`eses-`), Portuguese of Portugal (`ptpt-`), French of Quebec (`frca-`), German of Switzerland (`dech-`).
  - Most cases need region word, e.g. "flat", "alberca", "courriel" or "Grüsse". `ctl` cases need word all regions of language use, so show change harm.
  - Run without `--name` + `--dictionary` for change giving model writer region. Save run with `--save`, compare score per prefix.
- `cases/terminal.jsonl`: 50 PowerShell + bash command lines in Windows Terminal. Each case `next` holds options (`opt-`), options with value (`value-`), paths + file names (`path-`) or subcommands (`sub-`). In `word-` cases, caret inside option or path.
  - Run with `--word-choice medium --replay word` + user dictionaries for unknown-word cut or terminal suggestions change.
  - Also run without `--dictionary`: cases matching only without it show terminal text cut hides.
- `cases/terminal_agent.jsonl`: 54 made-up prompts to coding agent or shell in terminal giving no caret, no text (`"shows_text_only_on_screen": true`): 30 in window as Herdr draws it (sidebar + bottom status bar), 24 in Ghostty (agent status lines below input line, or shell). Screen read comes before terminal shows typed key, as in app.
  - `hc-` + `gc-` cases also give read block cursor (`"cursor"` in `screen`: block frames pixel look finds), with footer + status rows under input line.
  - `hi-` + `gi-` cases also start with input-line text (`"typed_before_session"`: start of `before` line shows before first key). Run types only rest, as session keys.
  - `gs-` cases = shell in Ghostty whose prompt holds words (zsh, bash, oh-my-zsh robbyrussell theme), with + without input-line text.
  - `cell-` cases = copies of Herdr `hc-` + `hi-` cases whose look also finds 4 small marks, after earlier read that found only cursor. Each has `now`, so app keeps cursor cell size. `cases/terminal_agent_gen.py` rewrites them, `--check` makes sure of them.
  - Run with `--session-start first-key --replay word`, since session takes typed text from keys.
- `cases/terminal_shell.jsonl`: 32 made-up shell prompts in Ghostty (`"shows_text_only_on_screen": true`), where next word completes name earlier `ls` or `cat` showed (`cd fr` then "ontend"). Screen read comes before terminal shows typed key.
  - `name` cases = 6 scenarios in 4 prompt styles: two-line prompt with `❯` (as pure, starship, powerlevel10k), zsh default prompt, robbyrussell theme, bash. Two-line or zsh prompt cases have no cursor, as at Ghostty shell integration bar cursor.
  - `repeat` cases have earlier input row with part of typed command, e.g. `❯ cd src` before `cd src/ho`.
  - `long` cases = 4 `name` cases after coding agent session end, so screen holds ~30 rows.
  - Each case has same 8 earlier terminal texts: coding agent prompts + shell commands.
  - Run with `--session-start first-key --word-choice medium --dictionary macos:en+macos:es` for terminal screen text or earlier writing change.
  - `cases/terminal_shell_gen.py` rewrites set, `--check` makes sure screen shows each next name + no earlier text holds it.
- `cases/terminal_history.jsonl` (`terminal_history_gen.py`): 54 made-up sessions in Herdr + Ghostty, with earlier writing, title naming app, screen read without lines. Groups: `long`, `short`, `nomatch`, `cmd`.
  - Run with `--session-start first-key --word-choice medium --dictionary macos:en+macos:es` for examples change of field showing its text only on screen.
  - `terminal_history_gen.py --check` makes sure of cases.
  - `--screen off` not empty OCR: also removes screen read, cursor look, previous app.
- `cases/left_out.jsonl`: cases from writer stores, each with one store text left out of history (`left_out`). Run with each `--word-choice` for word bias change, compare vs `--word-choice off` run.
- `cases/repeats.jsonl`: stores `writers/NAME_repeats.jsonl`, where writer sent 3 messages 3 or 4 times, one once more with typo. Run with `--word-choice medium` + `off` for examples or word bias change.
- `cases/drift.jsonl`: stores `writers/NAME_drift.jsonl`, where writer had long conversation on one topic two days before, writes about other topic in same app today.
  - `phrase`, `word`, `example` cases on today topic, `same_day` cases continue long conversation on its own day.
  - Run with `--word-choice medium`, also with `--screen off`, for earlier writing change.
- `cases/replies.jsonl`: stores `writers/NAME_replies.jsonl`, where each chat + email text has message it answers (`reply_to`).
  - Groups: `help` (message like earlier one, plus answer of that time, sharing no rare word with message), `harm` (message like earlier one, plus new answer), `none` (new message), `elsewhere` (notes app).
  - Run with `--reply-words on` + `off` for answered-message words change.
- `cases/register.jsonl`: cases from store chat + email texts, each with its text left out, where next word = word writer uses mostly in one place kind (80% of its counts in chats or in emails).
  - `own` cases: word of case place kind (e.g. email sign-off). `cross` cases: other kind.
  - Run with `--word-choice medium` for change to how one app's texts help suggestions in other app.
- `cases/context.jsonl`: store `writers/nora_context.jsonl`: chats with 4 contacts + 3 mail threads about same events, each text with its app + window title (typing context).
  - Groups: `greet` (name writer uses per person), `close` (sign-offs), `habit` (words of one contact), `control` (right word only in text of other conversation).
  - Run with `--word-choice medium`, also with `--backend cpu --length short` (one example), for typing context or example pick change.
- `cases/new_words.jsonl`: 0, 1 or 2 texts of today (`c0`, `c1`, `c2`) with word writer stores never hold, then that word next (`next`), after its typed start (`start`) or in other app (`other`).
  - Run with `--word-choice medium --dictionary crates/typealike_llm/examples/prompt_eval/cases/new_words.dictionary.tsv`, macOS dictionary answers for these words.
- `cases/today_harm.jsonl`: cases of `stores_tuning`, `stores_held_out`, `replies`, `drift`, each with one today text holding invented word that does not come next. Run with `new_words.jsonl` for change using today texts, since change can help `new_words` + harm these.
- `cases/conversation.jsonl`: real-size chats + emails: up to 866 estimated tokens of screen text, bubble chats with writer messages on right, app lines like times + "Today", quoted emails after caret.
  - Groups: `far` (fact >300 tokens above caret), `near` (fact near caret), `turns` (next word depends on who wrote each message), `answer` (fact in first line of last message), `live` (older texts of same app pull other word), `header` (WhatsApp with contact only in chat header, store `writers/sara_conversation.jsonl`), `email` (fact >100 tokens into quoted message after caret).
  - Run with `--name "Sara Novak" --word-choice medium`, also with `--backend cpu --length short` for screen text budget change.
  - `cases/conversation_gen.py` rewrites set, `--check` makes sure of distances per group.
- `cases/scrolled.jsonl`: chats in laptop window with short chat area, where app read screen before last read.
  - Optional case field `earlier_screens` holds those reads of same window, oldest first, in `screen` format. Input settles once per read before settling for `screen`, + scroll follows each, so session reads screen again.
  - Reads 20 seconds apart, or `screen_gap_seconds` apart when case gives it. Case without `earlier_screens` runs as before.
  - Groups: `scrolled` (earlier read showed fact, last read shows chat bottom without it, ≥2 long lines in common), `switched` (earlier read = other chat of same app with conflicting fact), `stale` (as `scrolled`, but 15 minutes before last read), `visible` (control, fact in last read).
  - Five groups show same message twice:
    - `timed`: `scrolled` bubble chats, each message time joined to its last row in earlier reads (01-04) or in last read (05-08).
    - `topcut`: `scrolled` cases, where last read shows only end of its top row, as if chat top edge cut it.
    - `quote`: reply quotes start of earlier message, next word needs that message fact.
    - `ticked`: `scrolled` bubble chats, each time joined to its last row in each read, sent marks after writer times in earlier reads ("10:40 V"), read marks in last read ("10:40 V/").
    - `retimed`: bubble chats in German, Portuguese, French, English, Spanish, on 24-hour or 12-hour clock ("9:41 PM", "9:41PM"). Time of each message joined to its last row, on own line, or missing, in other form in earlier reads than in last read.
  - `message_times.jsonl` does not use these five groups.
  - Run with `--name "Sara Novak"` on graphics card for change to screen reads or chat lines user scrolled past.
  - `cases/scrolled_gen.py` rewrites set, `--check` makes sure of reads per group.
- `cases/screen_change.jsonl`: made-up chats + terminals where screen changes between focus and first key. Case field `focus_screen` holds screen of focus, `screen` holds read at first key.
  - Groups: `status` (only count or contact status changes), `message` (long message arrives, reply needs it), `short` (short message arrives), `agent` (terminal footer changes).
  - Groups for last line above field: `lost` (first-key read misses newest chat message or terminal cursor), `back` (terminal cursor found again), `output` (new short last line in terminal).
  - For which prompt session keeps, without timed typing: compare `--prompts` of both builds with `--session-start first-key`.
  - Run with `--timed-typing on --name "Sara Novak" --length long --sentence-stop off --word-choice medium` for change to when session takes new prompt. Run each build twice, second run shows noise. Compare groups from `--save`, not total.
  - `cases/screen_change_gen.py` rewrites set, `--check` makes sure of new words per group.
- `cases/message_times.jsonl`: Telegram + WhatsApp chats of `conversation.jsonl` + `scrolled.jsonl`, where text recognition joins message time to end of its last line ("see you there 9:57"), as macOS does when small gap divides them.
  - Groups: `joined` (same caret + next word, for change harm) + `end` (caret after whole message, leak case whose leaks = joined times).
  - Groups `joinedpm` + `endpm` = same cases on 12-hour clock, half of day joined to each time ("9:41PM"), as text recognition reads it.
  - Groups `joinedmark` + `endmark` = same cases on 12-hour clock with space before half of day ("9:41 PM"), read marks after each writer time ("9:41 PM V/", "VV", "//", "W", "v/", "√√").
  - Group `hover` = Slack, Teams, Discord chats with each header in Discord form ("Owen Marsh — Today at 9:02 AM"), newest message time on own line in left gutter, as app shows it under pointer. So column has line with only time. Run for chat header change.
  - Run with `--name "Sara Novak" --word-choice medium` for chat screen lines or message times change.
  - `cases/message_times_gen.py` rewrites set from two source sets, `--check` makes sure set matches what sets give.
- `cases/window_chrome.jsonl`: cases of `recall.jsonl` + `tuning.jsonl` with screen text in browser, Word or Notion, with made-up app lines around page, as whole-window OCR reads them.
  - Groups: `browser` (tabs, address, 10 bookmarks bar items), `word` (title bar + ribbon), `notion` (sidebar + bar above page).
  - Measure cost of these lines: write same cases without them via `cases/window_chrome_gen.py --clean FILE`, run FILE with `--save`, then run `window_chrome.jsonl` with `--baseline`. Run both with `--name "Sara Novak"`.
  - `cases/window_chrome_gen.py` rewrites set, `--check` makes sure set matches source sets.
- `cases/previous_app.jsonl`: 60 made-up English + Spanish chats, each after window of other app (`previous_screen`): spreadsheet, document or terminal.
  - Optional field `previous_screen` holds `app`, `app_id`, `screen` of that window in `screen` format, + `age_seconds`. Case needs `now`. Input first settles in that app, then focus moves to case field. Spreadsheet gets no screen read, so session reads its window.
  - Previous app gets `--shared-history` scope, like case app. With `--shared-history off`, no case shows previous app screen.
  - Groups: `use-sheet` (next word = cell), `use-doc`, `use-term`, `ignore` (fact in chat, window about something else), `conflict` (chat + window give two values, chat wins), `secret` (leak cases with made-up key or password in window), `label` (leak cases with label of that prompt part).
  - Run with `--name "Sara Novak" --word-choice medium --session-start first-key`, with `--previous-app off` as baseline. With `on`, prompt shows previous app only when it shares topic word with case text (`docs/core/prompt.md`). Read `--prompts` to see which cases show it.
  - `cases/previous_app_gen.py` rewrites set, `--check` makes sure of groups, next words, leaks.
- `cases/recent_apps.jsonl`: 94 made-up English + Spanish chats, each after windows of three other apps in different orders: terminal, spreadsheet, web page.
  - Optional field `older_screens` holds apps before `previous_screen`, oldest first, each in its format. Optional `domain` in a window makes it web page without text field: it gets no screen read, so next app reads its window.
  - Groups: `oldest`, `middle`, `newest` (next word = fact of that window), `sum` (message sums up all three), `full` (each window fills cap of one app), `bottom` (fact in newest output of full terminal), `unrelated` (fact in chat or everyday word), `secret`, `label` (leak cases).
  - Run with `--name "Sara Novak" --word-choice medium --session-start first-key`. Baseline: same run on file that `python3 -I cases/recent_apps_gen.py --newest FILE` writes (same cases with only newest window).
  - `cases/recent_apps_gen.py` rewrites set, `--check` makes sure of groups, next words, leaks.
  - Harm of unrelated apps: `python3 -I cases/recent_apps_gen.py --before cases/SET.jsonl FOLDER` writes any set after full windows of other work: `SET_none` (no window), `SET_newest` (one), `SET_three`. Run each with same flags, compare. Copy `cases/writers/` next to files when set has `writer`. Do this for each change to other-app text: `recent_apps` + `previous_app` alone do not show harm.

### Stores of the writers

- `shared` group of stores files: cases where next word comes from other app (`help`), other app pushes wrong word (`harm`), place + other app give different next words (`priority`). Run with `--word-choice medium` for history scope change.
- Each store text has write time (`written_at`, 4 texts/day, last day 4 days before 2026-10-28 15:00 UTC).
- Case can give its time (`now`). History then leaves out later texts.
- Store or `history` text can give app name (`app`) + window title (`window_title`), which give its typing context. Only `context.jsonl` texts have them.
- Without `now`, case at newest history text time.
- Case with `"has_unreadable_text": true` has field hiding its text when `before` + `after` empty, as VS Code editor does with screen reader mode off. Its screen lines inside field then = its text.

## Replay of the suggestion log

`replay_eval` measures each prompt section on prompts of own suggestion log (build with `suggestion-log`).

```sh
cargo run --release -p typealike_llm --example replay_eval -- MODEL.gguf --log PATH --max-rows 200 --out SCORES.jsonl
```

- Log holds what user wrote. Give its path only on command line. Never copy log or any part of it into repository.
- Per key request at word start, eval finds word user typed next in later requests of same app.
- Scores that word with whole prompt + with copy lacking each section: `screen`, `previous_app`, `examples`, `clipboard`, `last_line`, `after_caret`.
- Gain = log probability with section minus without it. Report gives rows, mean gain, its 95% interval, `up` + `down` per section, for all apps + per app. Shows no log text.
- Comparison paired on same prompts, so shows cause and effect. Comparing two days can point wrong way.
- `--max-rows N --seed N` picks random sample. `--apps` keeps only named apps. Gain for one app needs few hundred rows.
- `--out` keeps scores of finished rows (ids, variant names, numbers).

## First key

```sh
cargo run --release -p typealike_llm --features vulkan,cuda --example first_key -- MODEL.gguf --backend vulkan
```

- Loads model 7 times (`--loads N`), times first completion after each load, later key, + whole other prompt after first completion. Also writes completion texts per load.
- First request of load goes three ways, in turns: with load request (`queued`, no warm-up), after load answer (`after-load`, with warm-up), or 0.5 s after preparation sent with load request (`prepared`, as app sends load).
- `--first queued|after-load|prepared` sets first load way, also starts backend as at app start. Run several times per value.
- `TYPEALIKE_LOG=info` writes runner log to stderr.
- `--drafter on|off` loads model with/without drafter, which `prompt_eval` finds same way (default: on).
- NVIDIA Vulkan driver keeps compiled shaders per program, so first run of new build compiles them for some seconds.
- Close TypeAlike before run.
