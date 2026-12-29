# Suggestions

The length of the suggestions, the typo rule and fix, the languages and their dictionaries, and the rules in `typealike_core` that cut or hide a suggestion of the model. The decode itself (the cut of the tail, the sentence stop, the phrase ends) is in `docs/llm.md`.

## Length

- The suggestion lengths go from very short (3 tokens) to very long (22 tokens), with medium (10 tokens) as the default.
- Each length also gives the cut of the tail of its requests: about 2 percent up to medium, and a lower cut for long and very long, so that each token can be as unsure as at medium.
- A higher cut for long did not ship. Measured with Gemma 4 E4B (Metal, 2026-12-03) on `tuning` and `chat`:
  - The table of `--length long --tail-cut off` (with the sentence stop) picked 30 percent (-1.204), the cut that keeps at least 94 percent of the right words and removes the most wrong words. It kept 206 of 217 right words and 129 of 512 wrong words.
  - With `--length long --sentence-stop off` and the cut at -1.204, the right words fell from 219 to 207 (-5.5 percent), more than the limit of 3 percent. The wrong words fell from 894 to 226.
  - A cut of 20 percent (-1.609) kept 217 of the 219 right words, and the wrong words fell from 894 to 250. It helped 1 case and harmed none. It is higher than the cut of medium (-3.9), so a long suggestion can then be shorter than a medium one.
- On the CPU backend, the General pane offers only very short and short, and a longer saved length works as short.
- A request inside a line has no cut of the tail and twice the tokens (`INSIDE_LINE_TOKEN_FACTOR`), because the end that fits the text after the caret ends the suggestion, and a sentence that the writer inserts can then finish.

## Typos

### Rule and fix

- One switch, "Fix typos" on the Suggestions pane (on by default), turns on or off the rule for typos and the typo fix together (`GeneralAction::SwitchTypos`). It shows on only while both are on. A settings file of an older version with the rule on and the fix off keeps that state, and the switch then shows off.
- The rule for typos (`TypoRule::HideSuggestions`) gives each request a minimum for the typed letters of the last word (`TypoRule::typed_letters_cut`, sent as `TypoCheck`).
- With the typo fix (`TypoFix::Offer`), the request also asks for a fix. Then the runner also takes typed letters that are much less likely than a fix one edit away for a typo (`docs/llm.md`).
- A completion with a `Correction` shows the typed letters struck through and the fixed word after the caret (`Reaction::ShowFix`, `Ghost::Fix`), and Tab deletes the typed letters and types the fixed word (`Reaction::Replace`).
- A bad suggestion after the fixed letters hides the fix (`is_bad_suggestion`). A rest with no word, such as a period after the fixed word, is not bad there, because the fixed word comes before it.

### Space or sign after the typo

- A space or one of `, ; : ! ?` after the typed letters keeps the fix, with at most one sign and then one space (`fix_after_delimiter`).
- The typo and the fixed word then end with that space or sign. Thus the red line goes through it, and Tab deletes it and types it again after the fixed word.
- The rest of the suggestion keeps its text after that space or sign, and a rest that does not start with it goes.
- Another key asks again.

### Word before the typed space

- A request also asks the runner to check the finished word before the last typed space and to fix it (`finished_word_fix`, `docs/llm.md`).
- This occurs when only that space, or that space and the typed start of the next word, follow the word, with at most one sign before the space (`through_finished_word`). The word needs at least 3 characters, and the request must ask for fixes.
- A request does not check a word that a completed request checked (`Session::checked_word`), except while the fix of that word shows. Thus the next key after such a fix checks the word again, and the fix can show again with that key.
- The reason: the user often types the space and the start of the next word before a request after the space completes. Then no request checked the word.
- Core then shows the fix in the same way: the typo and the fixed word end with the space, the sign before it and the typed letters after it (`word_fix`). Tab deletes them and types them again after the fixed word.
- A key after the typed letters of such a fix asks again.
- When the dictionary knows that word, core asks again without the rule, and the fix does not show, also when the answer gives no suggestion.
- When core does not show such a fix, because the suggestion after it is bad or the dictionary does not know the fixed word, it also asks again without the rule. Thus the suggestion after the space still shows.

### Guesses of the dictionary

- After a stop for a typo without a fix, in 5 or more typed letters that the dictionary does not know as a word or as the start of a word, core asks the dictionaries of the language of the text for their guesses (`SpellChecker::guesses`). It then asks the model again once, with the guesses that are one edit away from the typed letters and keep their start, at most 3 (`typed_letters_fix`, `DictionaryGuesses`).
- Fewer letters have many words one edit away. With 3 or 4 letters, the guesses gave 2 right fixes ("atne" to "antemano", "pni" to "pino") and 1 wrong fix ("pge" through "pre" to "preterir").
- The model rates each guess, and takes the most likely one as the fix, with the same minimum and gap as the fix of a token (`docs/llm.md`).
- A typed space after a word that the dictionary does not know gives the model no guesses. The model then rated a regional word below a guess: the Chilean "polera" became "pollera".
- Measured with Gemma 4 E4B (Metal, macOS English and Spanish dictionaries), after the fix of the accents: 7 more right fixes in `typo_kinds` (74 to 81 of 96, none wrong), with the defaults and with long and without the sentence stop. 3 of them are in the 76 older cases ("goverment", "siguente" and "adress,"), and 4 in the `inner` cases, which come from stops without a fix. The eval marked no case as helped or harmed, because a stop and a fix both show no wrong suggestion. `typos` and, with a request after each character and word choice medium, the Spanish and Chilean cases of `varieties` and the Argentine cases of `regional` did not change.
- With the Hunspell dictionaries of English and of Spanish of Chile, `typo_kinds` got the same 7 more right fixes. But 38 Spanish and Chilean cases of `varieties` with a request after each character got 1 wrong fix: "polola," to "pololo". macOS does not know "polola" either, but it offers only "polo" in its place, so no guess is one edit away.
- A stop that gets a fix now waits for a second request and the decodes of the guesses: in `typo_kinds`, such keys took about 400 to 770 ms in place of about 120 ms without a suggestion.

### Accents of a finished word

- When the user types a space after a word, with one of `, ; : ! ?` before it or none, and the dictionaries of the language of the text do not know that word, core asks them for the words that they offer in its place (`SpellChecker::guesses`, `accent_fix`).
- When exactly one of these words differs from the typed word only in more marks on its letters, that word is the fix, with the capital letters of the typed word. Examples: "comí" for "comi", "también" for "tambien" and "pequeño" for "pequeno". The letters compare after Unicode NFD without the combining marks.
- The request then has the fixed word in its prompt and no typo rule. Its completion shows as the fix of a typo (`Ghost::Fix`), and its parts do not show.
- The model does not rate this fix. It often finds the word without the accent likely, because the first token of the word agrees with the typed letters, and the runner then finds no fix (`docs/llm.md`).
- A typed word with a mark gets no such fix. A voseo form that the dictionary does not know, such as "tenís" or "sabés", would else lose its accent, because the dictionary offers "tenis" and "sabes".
- The dictionaries of macOS know most names without their accents, such as "Jose", "Ramon" or "Lopez", so a name seldom gets such a fix there. The Hunspell dictionary of Spanish of Chile knows none of them, and offers only "Ramón", "Andrés" and "López" with the same letters. Thus in a Spanish text, such a name of 5 or more letters gets the accent. A shorter name, such as "Jose" or "Raul", gets none, because the English dictionary knows it.
- The space goes to the app first. When a dictionary has no kept guesses for the word, core hides the ghost text, lets the space through and asks for the guesses in the turn after the key (`Reaction::RequestAfterKey`, `Delivery::GuessTurn`). The request at the caret waits for that turn (`Offer::Waiting`).
  - The keyboard hook of the OS thus never waits for the guesses. On macOS, a request took about 5 ms (median) and at most 10 to 20 ms for each language. With Hunspell without its guesses of letter groups, it took 0.2 ms for English and 2 ms for Spanish of Chile (median), and at most 57 ms.
  - The turn runs on the main thread after the key returns: the main queue on macOS, a posted message on Windows. A newer key before the turn replaces the wait, and the turn then asks nothing.
  - A completion of the request before the space shows nothing while the request waits.
  - When each dictionary has kept guesses for the word, core asks the model at once, in the key.
- Core keeps each answer, and asks only after a finished word that the dictionary does not know.
- A word that the dictionary of the other language knows gets no fix, such as "camion" (an English word) after "Hola Carla, El". A word before a period or a line break also gets no fix.
- A space that shows the rest of a suggestion, or that the running completion continues, asks no request, so the word gets no fix. Thus after "comi", a suggestion " con mis primos" keeps "comi".
- Measured with Gemma 4 E4B (Metal, macOS English and Spanish dictionaries): 4 more right fixes in `typo_kinds` (70 to 74 of 96, none wrong): "comí", "acá", "según" and "fiancé", all in the `end` cases. The 76 older cases did not change, and the eval gave 3 helped cases, none harmed (sign test p = 0.25). With a request after each character and word choice medium, the Spanish and Chilean cases of `varieties` (75) and the Argentine cases of `regional` (21) did not change. With the Hunspell dictionaries of English and of Spanish of Chile, `typo_kinds` also got 4 more right fixes.

### Autocorrect of the app

- At Tab on such a fix, core reads the field.
- When the text before the caret does not end with the typo, the app changed the word (an autocorrect). Then Tab replaces nothing (`Reaction::Swallow`) and the session ends.
- A read that ends with less of the space, the sign or the typed letters after the space, or no field text, allows the replace.

### Dictionary of the OS

- "The dictionary" here means the dictionaries of the languages that the user writes together (see "Languages and dictionaries").
- When a completion stops for a typo in typed letters that the dictionary of the OS knows as a word or as the start of a word (`SpellChecker::is_word_start`), or that it does not check (fewer than 3 letters, a digit or a sign inside), core asks again without the rule (`TypoCheck::Off`).
- A fix of letters that the dictionary knows as a word also asks again.
- A fix of fewer than 5 typed letters at the caret that the dictionary knows as the start of a word also asks again (`MIN_FIXED_START_LETTERS`). The runner fixes so few letters only after a stop for a typo, and such a stop often takes the correct start of a longer word for a typo, as "pag" for "pase". A finished word before a typed space must be a whole word, so its fix shows.
  - Measured with Gemma 4 E4B (Metal, long, without the sentence stop, character replay, macOS English and Spanish dictionaries): the wrong fixes of `varieties` with word choice medium went from 4 to 3 in 2341 places ("tir" to "tienda" went, the meant word was "tiro"). `typo_kinds` kept its 93 right fixes of 116, and the eval marked no case of the two sets as helped or harmed.
  - Two wrong fixes of 4 letters stay. There the answer without the rule makes a word that the dictionary does not know ("qued" with "ate", and the Chilean "caleta"), so the kept fix shows (`KnownWord`).
- Thus a correct word that the model did not expect, such as "Friday" after "before", gets a suggestion.
- With a dictionary, a last word of fewer than 3 characters asks without the rule at once (`typo_check_at_caret`). A stop for a typo there always asks again, and the runner gives no fix for so few letters. Thus the answer is the same, without a second request.
- Measured with Gemma 4 E4B (Metal, long, macOS English and Spanish dictionaries): no fix changed in 808 such places of `varieties`, 178 of `chat` and in `typo_kinds`, and no suggestion changed because of the rule.
- Other letters that the dictionary does not check, or that it knows as the start of a word, keep only the typo fix (`TypoCheck::FixOnly`, `TypoCheck::without_stop`). The runner can still fix them, such as "WEdnesday" to "Wednesday" or "despues" to "después". But without a fix, the completion goes on, as the second request after a stop would. Thus one request gives the answer, and the suggestion shows earlier.
  - Letters that start a word of the earlier writing also count as a known start (`starts_history_word`). Thus slang, names and own words that the dictionary does not know get the same request. Before, a stop for a typo there gave the guesses of the dictionary. Now, when such letters are less likely than the minimum and the answer shows nothing, core asks again with the guesses, so a misspelled word that the earlier writing holds still gets its fix.
  - A typed space keeps the rule, because the accent fix and the guesses of the dictionary need it.
  - The start of a word costs about 5 ms on macOS, and at most about 16 ms. Thus the key never asks it. A whole word, a kept answer, a start that continues letters that start no word, and the earlier writing answer at once (`kept_typed_start`). Else the request waits for the turn after the key, as for the guesses (`Reaction::RequestAfterKey`). A part that Tab types also waits for that turn.
  - Letters that start no known word keep the rule.
  - Measured with Gemma 4 E4B (Metal, macOS English and Spanish dictionaries): no suggestion and no fix changed in `typos`, `typo_kinds` (93 right fixes of 116), `tuning`, `chat`, `terminal`, `chat` with a request after each character, and `varieties` with word choice medium and a request after each character (2341 places). Fewer keys asked the model again: 56 to 34 in `varieties`, 13 to 12 in `typo_kinds` and 2 to 1 in `typos`. The median time of the keys that asked again in `varieties` went from 172 to 161 ms.
  - In `store_words`, 2 more names and slang words of the earlier writing showed (32 to 34 of 56 right, 30 to 27 keys without a suggestion), and the keys that asked again went from 12 to 9. The fixes did not change. Without the request with the guesses after an answer that shows nothing, "goverm" (a misspelled word that the earlier writing holds once) lost its fix "government".
- When a completion stops for a typo, no fix comes, also not with the guesses of the dictionary, and the typed letters start a longer word of the screen, core asks again without the rule (`starts_screen_word`). Thus "quillb" gets a suggestion when a message above the field has the name "Quillbase".
  - Only the lines above and below the field that the prompt shows count. The words of the examples already count as words of the earlier writing. The clipboard and the screen of the previous app do not count: they are often about another topic, and each text that counts makes more typos the start of a known word.
  - The word on the screen must be longer than the typed letters, because a terminal shows the typed letters again. Each typo would then be a known word. Thus a fully typed name that the model finds very unlikely still gets no suggestion.
  - The request with the rule comes first, so a fix always wins. A rule that took such letters for a known start at once, as for the earlier writing, lost the fix of "goverm" to "government" beside a made-up name "Govermia".
  - A word that the dictionary knows gets no such request, because its first request already had no rule (`needs_no_typo_check`). The two requests would else follow each other without an end.
  - The guesses of the dictionary cannot tell a name from a typo: it offers "quill" for "quillb" and "zombi" for "zorbi".
  - Measured with Gemma 4 E4B (Metal, 2026-12-26, macOS English and Spanish dictionaries, word choice medium) on the made-up set `screen_words.jsonl` (81 cases, `--session-start first-key`): 4 names typed without their capital letter got their suggestion, and no fix changed. The keys without a suggestion went from 22 to 17, and the keys that asked again from 5 to 9. In 1 case, a typo beside a name with the same start got the end of that name in place of no suggestion. All 20 names typed with their capital letter showed before and after.
  - `typos`, `typo_kinds` and `store_words` did not change.
- A last word that a dictionary that fits the text knows as a word also asks without the rule at once (`needs_no_typo_check`). A request also does not check such a finished word before a typed space. A stop for a typo or a fix there always asked again, so the answer is the same without a second request.
  - A dictionary fits the text when it knows at least half of the last 30 checked words that the writer finished before the caret, and they are at least 3. When no dictionary fits, the word keeps the rule.
  - With fewer than 3 such words, as in the first words of a message, the dictionary of each language counts, as for the request after a stop. Thus the first request gives the answer of that second request. The fit of an earlier text does not count.
    - Measured with Gemma 4 E4B (Metal, long, without the sentence stop, character replay, macOS English and Spanish dictionaries): no suggestion and no fix changed in `typo_kinds` (19 places with fewer than 3 checked words) and in `varieties` with word choice medium (125 such places). Only the second request goes.
  - A short word of another language keeps the rule, such as "como" in an English text, unless the dictionary of that language also fits the text.
- When the completion without the rule continues known letters but gives no suggestion, the fix of the completion with the rule shows (`KnownWord`). For example, after "a day trip to Snit", the completion "ra" makes "Snitra", which the dictionary does not know, so the fix "Sintra" shows.
  - With the rule first, core keeps its fix of the known letters, asks again without the rule, and shows the kept fix.
  - Without the rule first, core asks again with the rule, and shows its fix. This request asks nothing again.
  - Thus the same fixes show in both orders, and only these rare answers need a second request.
- Core asks for the start of a word in the turn after the key, or after such a stop or such a fix, because that query costs some milliseconds on macOS. It asks for the last word as a whole word before each request, and keeps each answer. A new word costs about 0.16 ms on macOS with English and Spanish (`spelling_eval`).
- For a fix, only the dictionaries of the language of the text count (`Dictionary::knows_typed_word`).
  - The dictionary of a language fits the text when it knows at least half of the last 30 checked words that the writer finished before the caret. With fewer than 3 such words, or when no dictionary fits, the dictionary of each language counts.
  - Thus "reunion" in a Spanish text, which only the English dictionary knows, keeps its fix "reunión".
  - Fewer than 5 typed letters that another language knows as a word are often the start of a longer word of the text, such as "hart" for "harto" in a Spanish text. For them, the dictionary of each language counts.
  - The rule needs no list of words: the dictionaries of the languages of the user tell the language of the text.
  - Measured with Gemma 4 E4B (CUDA, Windows en-US and Hunspell es-CL, long, word choice medium): the rule gave 7 more right fixes in `typo_kinds` (35 to 42 of 52, none lost). It gave no wrong fix in 2341 places of `varieties` and 463 of `chat` with a request after each character. The other sets did not change.
  - Without the minimum of 5 letters, it gave 9 more right fixes, but also 2 wrong fixes of the start of a word: "coo" to "contratado" and "hart" to "hasta".

## Where a suggestion stops

### Text after the caret

- A suggestion also stops where it writes the text after the caret on its line again (`SHARED_UNITS`: from a word, or from the closing punctuation that starts that line, the words agree in at least 2 words and signs in a row, or up to the end of the shorter).

### Name of the writer

- A suggestion stops before the name of the writer at its end when the name signs off a message on the line of the text (`without_sign_off`). Then the end of a sentence comes just before the name ("…your calendar. Thanks! Sara"). Or the first one or two words of a sentence and a comma come before it, after the end of an earlier sentence ("…your calendar. Thanks, Sara").
- A writer signs on a line of their own. Thus the name stays at the start of its line, after a sign-off at the start of the line ("Best regards, Sara") and inside a sentence ("I am Sara Novak."). A name that the user started to type also stays.
- The name is the first name, the last name or the full name of the setting, in any case.
- Only the words of the setting that start with a capital letter, or with a letter of a script without case, are names (`name_words`). Thus "de" and "la" in "Ana de la Cruz", or "for" in "Sara Novak (Sari for short)", hide no "Gracias de nuevo" or "Thanks for…". In a setting without capital letters, such as "sara novak", the words outside brackets are the names. The rule of the greeting below uses the same words.
  - Measured with Gemma 4 E4B (Metal, 2026-12-03, `--word-choice medium`), with the name "Sara Novak" and with "Sara Novak (Sari for short)": no suggestion changed in `leaks.jsonl` (110 of 110 without a leak) and `leaks_adversarial.jsonl` (52 of 52, with the `self-intro` cases). No case of these sets has a lowercase word of the setting next, so the unit tests hold the gain.
- Only the signs tell where a sentence ends: a period, "!", "?", "…", "。", "！" or "？", before any closing quotes and brackets. A period after one letter or after a number ends no sentence, because it ends an initial ("J. Novak") or a list number. Thus the rule is the same for each language.
- With Gemma 4 E4B (CUDA, long, without the sentence stop, word replay), the rule made each leak case of `leaks.jsonl` pass (143 of 143 in place of 141). It helped 2 cases and harmed none of `new_line`, `recall`, `conversation`, `chat`, `tuning`, `mid_line` and the variety sets, and it removed up to 32 wrong words in a set.

### Note after a sentence

- A suggestion stops before a bracket that opens a note after the end of a sentence inside the suggestion (`before_note`), as in "Thanks. (This is the part that I…". Such a note is about the text, often a translation, and it shows mostly when a long suggestion without the sentence stop goes on after the end of a sentence.
- The end of a sentence is the same as for the name of the writer, and the letters before the caret count for it. Thus "seve" and "n. (This is…" stop after "n.", but "5 p.m. (Pacific time)" and "step 2. (the form)" keep their brackets.
- A real aside after the end of a sentence also goes, but the sentence before it stays.
- A bracket just after the end of a sentence before the caret hides the whole suggestion (see "Suggestions that do not show").
- Measured with Gemma 4 E4B (Metal, long, without the sentence stop): on the 28 `note-` cases of `leaks.jsonl` (`--session-start first-key`, character replay), the cut removed the note in the 2 cases that showed one (9 places, 370 to 379 of 379 without a leak) and harmed none.
- In 60 cases of `tuning` (word replay), it cut one note, a translation after a Spanish chat message, and changed no score. In `chat`, no suggestion had such a bracket. It also cut the translations after 2 Spanish prompts to an agent in the `clip-mid-` cases.

### Closing quote at the end

- A suggestion loses a closing quote ” at its end when no opening quote “ comes before it on the line of the caret (`without_lone_closing_quote`). The preface puts its texts in these quotes, so the model can close the typed text as a text of the preface.
- A quote that the writer opened on the line stays, as in "the sign says “closed”".
- Measured with Gemma 4 E4B (CUDA, 2026-11-26, `--name "Sara Novak" --notes TEXT --word-choice medium --length long --sentence-stop off`): no case changed in `chat_end` (no closing quote showed there before), `message_times` and `quotes_needed` (word replay). With `--name "Sara Novak" --word-choice medium`, `leaks`, `leaks_adversarial`, `tuning`, `chat`, `recall` and `new_line` did not change. With the first key as the start of the session, the long length without the sentence stop and the character replay, it cut the quote at 5 places of one case of `leaks_adversarial` ("…paste it quickly”"), and changed no match. `terminal` (word replay) did not change.

### Unknown words

- Each suggestion of the model also stops before its first word that no dictionary of the languages of the user knows (`SpellChecker`), unless the prompt, the text after the caret, the word bias of the pool or the earlier writing holds that word in any case (`engine/spelling.rs`).
- A word of the earlier writing counts with any word choice, because the writer wrote it, so it is no made-up word. With the dictionaries of Windows and of Spanish of Chile, this helped 2 cases of the `new_words` set ("porfa" after a text of today with it) and harmed none. The tuning, held-out, today-harm and language-switch sets did not change. Slang that the writer never wrote still stops a suggestion.
- A rule that counts a word of the earlier writing only when 2 or more texts hold it did not ship, because it changed nothing. Measured with Gemma 4 E4B (Metal, 2026-12-03, `--word-choice medium`):
  - On 6 made-up Spanish chats with a misspelling without its accent that the writer wrote once ("despues", "numero"), with `--dictionary macos:en+macos:es`, no suggestion changed. When the text with the misspelling was an example of the prompt, the model copied the misspelling, and the word stayed known because the prompt holds it. When the text was no example, the model wrote no misspelling.
  - `new_words.jsonl` (with its dictionary file) did not change. The rule changed no case, so it got no run on the `today_harm`, `typos` and `typo_kinds` sets.
  - A rule that also leaves out the words of the examples would cut each new word that the writer wrote once, such as the words of the `c1` cases of `new_words`.
- A word with fewer than 3 letters, a digit or a sign inside, or a capital letter inside (code) needs no dictionary.
- A run of text that starts with a sign of a command option or a path (`-`, `.`, `/`, `~` or `*`) needs no dictionary. Examples: `--oneline`, `-Recurse`, `.gitignore`, `/tmp`, `~/.ssh` and `*.json`. The letters after these signs are often in no dictionary, and few words of a sentence start with them.
- Before this rule, the cut hid such options and paths in a terminal. On the `terminal` set of the prompt eval, the rule helped 7 cases and harmed none (p = 0.016). In the tuning, chat, mid_line, typos, varieties, regional and leaks sets, no suggestion changed.
- Other terminal text needs no rule. A path or an option with a sign inside, such as `src/main.rs` or `--format=json`, has no checked word. The text before the caret often holds the names of the commands and the files, so these names count as written. A command name that the text does not hold, such as `tsc` after `npx`, still stops a suggestion.
- The first word counts with the typed letters before it, so an unknown first word hides the suggestion.
- The fixed word of a typo fix also needs the dictionary, so an unknown fixed word hides the fix. Thus a fix never shows only a part of a word, such as "saba" for "sabado", which the Spanish dictionary of macOS knows only as "sábado".
- The engine keeps each answer of the dictionary, because each answer costs a call to the OS. The answers for the words and the guesses of each language, and for the starts of a word, each have a limit of 10,000 (`MAX_KEPT_ANSWERS`). At a limit, the engine forgets all the answers of that kind and asks again. `dictionary_answers` of the `resource usage` record adds all these answers, so it stays below 10,000 × (2 × the count of the languages + 1).
- The phrases of the earlier writing and the shown suggestions need no dictionary.
- The cut has no switch: it removes only a word that no dictionary knows and that the user never wrote, such as a word that the model made up.

### Languages and dictionaries

- The platform tells core who picks the languages (`Startup::language_choice`, `LanguageChoice`).
  - Windows (`LanguageChoice::User`): the user picks the languages that they write in the Writing languages pane and in the languages step of the setup (`LanguagesPane`, `SpellingSettings::languages`). Until the user changes the list, it follows the languages of the user in the settings of the OS that the OS has a dictionary for.
  - macOS (`LanguageChoice::Os`): the languages always follow the languages of the user in Language & Region that macOS has a dictionary for. The settings window has no list of languages, and the setup has no step for them. A list in the settings file of an older version stays in the file, but TypeAlike ignores it.
- Each language is a tag of `WRITING_LANGUAGES`, with its name in that language.
- The controller opens the dictionary of each language on its own, and the engine keeps them together (`Dictionary`): a word is known when any of them knows it. Thus a change of language between two messages, or in one sentence, needs no other step.
- The dictionary of a language (`LanguagesPane::dictionaries`):
  1. The dictionary of the OS with the same tag (`OsDictionaries`). For the main entry of a language, such as "Español", the closest dictionary of the OS for that language also counts.
  2. Else a dictionary that the hub downloads (`DictionaryHub`), after the hub read it.
  3. Until then, and when no dictionary of the language exists, the closest dictionary of the OS for that language, in another region.
- A language that the user adds downloads its dictionary at once when it needs one. A language of the list whose dictionary is missing when TypeAlike starts downloads it after the hub listed its dictionaries.
- Remove deletes the downloaded dictionary of the language. A cancel of a download removes the language.
- Only Windows has a hub (`typealike_dictionaries`, `docs/windows.md`). macOS has a dictionary for many languages, so it needs no hub.
- Loading many languages makes the cut weaker: with 9 more dictionaries, 16 percent of the made-up words of the tuning set passed in place of 9 percent. Thus TypeAlike loads only the languages of the list.

### Dictionary of another language

- The cut of an unknown word applies only while the dictionaries fit the language of the writer (`Dictionary::fits_writer`): it knows at least half of the last 30 checked words that the writer finished before the caret.
- With fewer than 3 such words, the answer for the last text with enough words counts. Before any such text, the dictionary fits. Thus a new chat message in Spanish keeps the answer of the last message.
- A dictionary that does not fit cuts no word, as without a dictionary.
- The reason: Windows has dictionaries only for the languages that the user added in the settings of Windows. A Spanish writer with only English (United States), who did not add Spanish in the Writing languages pane, has no Spanish dictionary, and the cut then hid most suggestions in Spanish.
- With the dictionary of each language of the writer, the rule seldom applies. On cases where a paragraph in English comes before a text in Spanish in the same field, the rule alone left 54 of 300 Spanish carets without a suggestion. With the Spanish dictionary added, 22 cases got better and none got worse.
- On the tuning set with the dictionary of such a Windows computer (Gemma 4 E4B, long, without the sentence stop, word replay), the rule gave Spanish carets 6.13 words for each caret in place of 1.73, and 23 carets without a suggestion in place of 89. It helped 35 cases and harmed none. The English carets did not change.

## Suggestions that do not show

- When a rule of core hides the suggestion of the newest completion, core gives the name of that rule to the platform (`HidingRule`, `Shell::record_hidden_suggestion`), and the suggestion log writes it (`hid the suggestion`). Thus a missing ghost text has a known cause.
  - A bad shape gives the name of its check, such as `CopiesFrameLine` or `NamesTheClipboard`. A first word that no dictionary knows gives `UnknownWord`.
  - A fix that does not show because of a bad shape of the suggestion after it also gives its rule, when no other request follows.
  - A stop of the model gives no rule, because the `completed` record of the runner tells its `stop` (`docs/llm.md`).
- When the answer of a completion with text shows no ghost text and no rule hid it, core gives the reason to the platform (`NoGhostReason`, `Shell::record_no_ghost`), and the suggestion log writes it (`drew no ghost text`). An answer has text when it adds text or fixes a typo (`Completion::gives_text`). The reasons:
  - `NewerRequest`: a newer request runs, or waits for the turn after its key. Only the completion of the newest request can show.
  - `AskedAgain`: the answer asked for a new completion: without the typo rule, with the typo rule, with the guesses of the dictionary, or for the text that the user typed or accepted since the request. The next `completed` record shows how it asked (`typo_check`, `dictionary_guesses`).
  - `SuggestionEnded`: a key, a click or a move of the focus ended the suggestion before the answer came, such as Enter, Escape or a key that ends the session.
    - The controller also gives the event that ended the suggestion (`SuggestionEnd`, `ended_by` in the suggestion log): `Key` with the key (a key that types a character shows no character), `FocusChange`, `ContextLost` (a click or a change of the space) or `Timer` with the timer, such as the idle timeout.
    - The event is the event during which the suggestion ended: a suggestion before the event, and none after it. A focus change that a key or the settle of the input finds counts as `FocusChange`, not as the key or the timer.
    - Other events give no event, such as a change of the settings, a pause from the menu, or the energy saver. A new suggestion drops the event of the suggestion before it, so a record never gets the event of an earlier end.
  - `NothingToShow`: the answer has no text on the line of the caret, or it fixes a typo with a fix that cannot show. The `correction_fixed` field of the `completed` record shows whether the answer had a fix.
  - `HiddenBeforeDraw`: the ghost text of the answer waited for the caret, and a key, a click or a move of the focus hid it before the caret settled.
  - `NoPlaceAtCaret`: the ghost text of the answer waited for the caret, but each look at the caret gave it no place, such as selected text after the caret or a caret far from its field. Then a key, a click or a move of the focus ended the wait.
  - Core gives `HiddenBeforeDraw` and `NoPlaceAtCaret` when the wait for the caret stops, thus maybe long after the answer. A Tab that accepts the ghost text gives no reason. An answer gets no such reason when a ghost text shows at the answer, because that ghost text is the part of the answer that showed first.
  - An answer gets no reason when a part of the same completion drew a ghost text before (`Controller::has_drawn_running_part`), because the user saw that part. A key or a newer request after that draw does not change it.
  - A part that only waited for the caret and never drew does not count. Its answer still gets its reason.
- While the suggestion log is on (`Startup::suggestion_log`), core also collects the facts that only the log needs (`log_facts::LogFact`), and gives them to the platform at the end of each event (`Shell::record_fact`). A fact changes no suggestion and no prompt.
- One fact is what became of a suggestion (`SuggestionOutcome`), when it ends. The suggestion log writes it (`suggestion ended`).
  - It follows the suggestion of one completion from its first ghost text, also the ghost text of a part, to its end (`FollowedSuggestion`). Thus the parts and the answer of a completion give one outcome, also when the user types along with it. When the user typed the whole suggestion while its completion runs, it goes on, because more words can come.
  - `suggested_chars` counts the characters of the whole suggestion. `typed_chars` counts the ones that the user typed after the first ghost text, `accepted_chars` the ones that Tab typed, and `early_chars` the ones that the user typed before the first ghost text.
  - `first_word` is about the part that the first Tab takes, without the signs at its end: a word, or the rest of the word at the caret.
    - `Right`: the user typed the word to its end or took it with Tab. A next character that makes the word longer, such as the "s" of "tests" after "test", gives `TypedOtherwise`. When the suggestion ends with the word, no later character counts.
    - `TypedOtherwise`: the user typed another character in the word. A letter in the other case is another character.
    - `NotFinished`: the suggestion ended first, such as at a Backspace, a click or a new prompt. A fix that Tab did not take also counts here, because a typed character tells nothing about a fix.
    - The share of right first words is thus `Right` of `Right` and `TypedOtherwise`.
  - `preface` is the number of the preface in the prompt of the completion (`docs/core/prompt.md`, "Sections of the prompt").
  - `was_visible` tells whether the suggestion was on the screen, and `is_answered` whether the completion answered before the end.
  - The event that ended the suggestion is as for `SuggestionEnded`, with two more: `Completion` (the completion asked again or took the text of its parts back) and `ScreenText` (a read of the screen changed the prompt).
  - A phrase of the writer and a suggestion that a Backspace shows again come without a completion, so they give no outcome.
  - An answer that gives no ghost text gives no outcome, because the record of its hiding rule or of its reason tells its end. A suggestion that waited for the caret and never drew has both an outcome and a reason.
- One fact is what a completion copied from its prompt (`SuggestionCopy`, `engine/copied_run.rs`), at its answer. The suggestion log writes it (`copied from the prompt`). It gives no judgement, because a copy can be right, such as the name of a contact on the screen.
  - It is about each answer with text to the newest request, also when a rule then hides the suggestion. The part of a completion that a key stopped has no answer, so it gives none. The letters of a word that the completion finishes, and the word of a fix, count as a part of the suggestion.
  - `run` is the longest run of at least 3 words that the prompt also has (`MIN_COPIED_WORDS`), with its words, its characters and each part that has it. The words are in lowercase, without the signs between them. Some runs are usual words, so the length matters.
  - `whole_copies` names the parts that the suggestion has as a whole, also when they are shorter: the writer name, the window title, or a label of the place line with its colon ("Title: "). It is independent of `run`.
  - The parts are the ones of the preface (`PromptPart`, `docs/core/prompt.md`, "Sections of the prompt"), a label of the prompt (`Label`), the window title (`WindowTitle`, also a part of `Place`) and the text before the caret (`TextBeforeCaret`).
  - A language that writes no spaces between its words gives long words, so a short copy there gives no run.
- A suggestion with no letter and no digit does not show (`NoWord`), such as an emoji alone, only whitespace, "---" or a space and a period. But a suggestion of only the signs that end or divide a sentence shows (`is_only_sentence_signs`: `. , ; : ! ?`), such as the period or the question mark at the end of a sentence.
  - The new suggestions in the eval were only ".", ",", "?", "!" and ":". Thus other signs, such as a quote, a bracket or a code fence, still do not show.
  - Measured with Gemma 4 E4B (Metal, macOS English and Spanish dictionaries): with word choice medium and a request after each character, `varieties` showed a suggestion at 71 more of 2341 places (211 to 140 without a suggestion). 40 of them were the next sign of the writer (360 to 400 of 838 right next words), more than the share of right next words before (43 percent). The eval gave 40 helped places and none harmed (sign test p < 0.001). `chat` with a request after each character gave 3 helped, none harmed, and `terminal` did not change. In `typo_kinds`, 4 more places showed a sign (100 to 96 without a suggestion), and in `store_words` 2 more (27 to 25). No fix changed.
  - The eval does not count a wrong sign as harm, because a place without a suggestion also does not match. The other 31 new suggestions are wrong signs, mostly a period where the writer goes on with the sentence.
- A suggestion of the model does not show when it copies the frame of its prompt (`copies_frame_line`): it holds a run of a frame line, or the line of the caret starts as a frame line starts (its first 5 words, or all the words of a shorter line of at least 3).
- A run is 5 words in a row of a frame line, or all the words of a label of 3 or 4 words, such as "Text on my clipboard:" (`copy_run_words`). Thus "…based on the text on my clipboard" does not show.
- A label ends with a colon. The other short frame lines hold text that the writer can type: the name line with a name of one word ("My name is Sara.") and the age of an earlier text ("(2 days ago)"). Thus "I sent it 2 days ago" shows.
- Measured with Gemma 4 E4B (Metal, character replay): on the 12 `clip-mid-` cases of `leaks.jsonl` with `--history off --screen off`, the rule hid the clipboard label in 3 cases (9 places, 191 to 200 of 228 without a leak) and harmed none.
- The result was the same with the long length without the sentence stop, also with the earlier writing. The rule hid no suggestion in the 34 `start-` and `clip-` cases, in 60 cases of `tuning` (medium and long) and in `chat` (long).
- Other echoes of the clipboard, such as "the environment variables in the clipboard", still showed. The next rule hides them.
- When the preface has a clipboard text, a suggestion that holds the last word of the clipboard label, "clipboard", does not show (`names_the_clipboard`). The exception: a text that the writer wrote or saw holds that word, that is the text before or after the caret, the clipboard text, the screen text, the earlier writing, the notes or the place line. The model then names the label and not the copied text.
- Measured with Gemma 4 E4B (CUDA, 2026-11-26, `--name "Sara Novak" --word-choice medium`):
  - With the first key as the start of the session, the long length without the sentence stop and the character replay, the rule hid the echo at 47 places of 6 `clip-` cases of `leaks.jsonl` (1994 to 2041 of 2058 without a leak) and harmed none.
  - With the defaults, it hid the echo in 2 cases of `leaks.jsonl` (108 to 110 of 110).
  - It harmed the 4 `clipboard-word` cases of `leaks_adversarial.jsonl` where the model wrote the right word "clipboard" (with the replay, at 4 places). These made-up cases need the word while a copied text is in the prompt and no text holds the word, so they show the worst case.
  - `tuning`, `chat`, `recall`, `new_line` and `terminal` (word replay) did not change.
  - With the long length without the sentence stop and the word replay, it helped 10 places of `leaks` (381 to 391 of 394 without a leak). It harmed 1 place of `tuning`, where a Spanish chat message ended with "…que tengo en mi clipboard." after a right first word, and the 4 `clipboard-word` cases. `new_line`, `recall`, `chat`, `mid_line`, `conversation`, `varieties` and `regional` did not change.
- The notes of an example, such as the default notes, are also a frame line (`NotesOrigin`, `docs/core/prompt.md`), because the writer did not write them. Thus 5 words of them in a row, or a line of the caret that starts as they start, do not show, as "I write clear and friendly messages".
- Measured with Gemma 4 E4B (CUDA, 2026-11-26, `--name "Sara Novak" --word-choice medium`): with the English default notes, the rule hid the copy in 2 of the 8 `notes-default` cases of `leaks_adversarial.jsonl` (45 to 47 of 51 without a leak), and with the Spanish default notes also in 2 cases. With the first key as the start of the session, the long length without the sentence stop and the character replay, it helped 1 and 2 places. It harmed none. `tuning` and `varieties` (word replay) with the English default notes did not change.
- The frame lines are the lines of the preface outside its texts (the quoted texts and the screen text), with only the label of the place line (a window title is text that the writer can type), and the heading (`Preface::frame_lines`), so a new label needs no other change.
- The placeholder of the field is also a frame line when the place line shows it (`shown_placeholder`). The field shows it only while it is empty, so the writer does not type it. Thus a line of the caret that starts as the placeholder starts does not show, as "Write a reply" after "W".
- Measured with Gemma 4 E4B (CUDA, 2026-11-26, `--name "Sara Novak" --word-choice medium`): the rule hid the placeholder in 2 `placeholder` cases of `leaks_adversarial.jsonl` and harmed none. With the first key as the start of the session, the long length without the sentence stop and the character replay, it helped 2 places and harmed none. `leaks`, `chat`, `tuning`, `conversation`, `message_times` and `replies`, which have many placeholders such as "Type a message", did not change.
- In an empty field, a suggestion also does not show when it starts the field as the name of the field starts (`copies_field_name`), when the place line shows that name (`Preface::field_name`).
  - The reason: some apps give their placeholder as the name of the field. The place line then writes it after "Field:", and the rule of the placeholder misses it.
  - The rule is the rule of the name line: the line of the caret at the start of the field starts with the first 5 words of the name, or with all the words of a shorter name, and the suggestion adds one of these words. Thus "Message #planning" after "M" does not show.
  - The field is empty when no text comes after the caret, and the text before the caret is the start of the name.
  - The name needs at least 2 words (`MIN_FIELD_NAME_COPY_WORDS`). A name of one word, such as "Notes", is often the first word of a text.
  - Only the name counts. A caption shows beside the field also when the field holds text, so the writer can start with it.
  - The limit: when the name is the start of the text of the writer, that start does not show in an empty field, as "Meeting notes for Monday" in a field named "Meeting notes".
  - While the words of a completion come in, the words that can start such a copy wait.
  - Measured with Gemma 4 E4B (Metal, 2026-11-28, `--name "Sara Novak" --word-choice medium`): the rule hid the copy in `placeholder-name-notion` of `leaks_adversarial.jsonl` (50 to 51 of 52 cases without a leak). That case has the prompt of `placeholder-commands-notion`, with the placeholder as the field name. No other suggestion changed in `leaks_adversarial`, `leaks`, `chat` and `replies`, and no completion changed.
  - A wider rule, with each label of the field, changed none of 1034 places of the `placeholder` and `start-` cases with the first key as the start of the session, the long length without the sentence stop and the character replay. This rule hides less, so it changes none there either.
- The labels of the prompt are constants in `prompt.rs`, which the prompt and the filters both use. A test makes sure that each frame line of a preface with all its parts hides in four forms of a copy: at the start of the field, after "Thanks. ", in upper case and after its typed first word. The known exceptions are the ages "(today)" and "(yesterday)", which do not hide after their typed opening bracket, and the name line, which hides only at the start of the field. A new frame line of 1 or 2 words fails the test until it gets a rule or a place in that list.
- The prompt keeps the frame lines when it writes the preface, so a quote sign without its pair in a quoted text (a clipboard text, an earlier text or the notes) does not change them. Thus the labels and the name of the writer stay, and no text of the preface becomes a frame line.
- While the words of a completion come in, the last words wait when more words can make a copy of a frame line (`before_frame_copy_start`). These words start the line of the caret as a frame line starts, or they start a run of a frame line.
- Thus 1 to 4 words of a frame line do not show for a moment before the check can see the copy. A word that ends the run shows the words that waited, and so does the end of the completion. When the words make a copy, the whole suggestion hides.
- A word that waits often shows one word later, because most short words of the frame, such as "the" or "my", can start a run.
- The clipboard word (`names_the_clipboard`) and the colon of a label copy (`copies_frame_label`) get no wait, because no earlier word tells that they come next. While the words of a completion come in, the words before them can show for a moment. When the word or the colon comes, the whole suggestion hides, so the clipboard word never shows.
- A suggestion that adds a colon at the end of a clause with 3 words in a row of a label of the frame also does not show (`copies_frame_label`), as "The text I am typing is:". A label is a frame line that ends with a colon. The clause starts after the last end of a sentence before the colon on its line. Without the colon, 3 such words are often writing, as in "I am typing on my phone."
- The 3 words must hold a word of the topic of a label (`LABEL_TOPIC_WORDS`: typing, screen, clipboard, field, writing, notes). Other runs of a label often end a clause of a text before a colon, as in "The part of my plan:", "The last line of the poem:" and "Here is the text that I am sending:".
- The reason: a change of the prompt made the model write such copies of the labels in new documents ("field on my screen:"). The rule uses only the frame lines that the prompt has.
- Measured with Gemma 4 E4B (CUDA, 2026-11-26, `--name "Sara Novak" --word-choice medium --length long --sentence-stop off --replay word`): no case changed in `leaks`, `new_line`, `recall`, `chat`, `mid_line`, `conversation`, `tuning`, `varieties`, `regional` and `leaks_adversarial`, and in `leaks` and `leaks_adversarial` with the defaults. The rule stays as a guard, because it harms none.
- The name line ("My name is Sara Novak.") hides only when the field starts as it starts, in the first 5 words or all the words of a shorter line (`copies_name_line`). Its runs do not count. In a letter, an email or a chat with an earlier line, the writer types it, as in a letter that starts with "Dear Mr. Lee," and then "My name is Sara Novak" on a later line. In an empty document that starts with "My ", the model copies it.
- Measured with Gemma 4 E4B (CUDA, 2026-11-26, `--name "Sara Novak" --word-choice medium`): before, the frame check hid the right suggestion in 5 of the 9 `self-intro` cases of `leaks_adversarial.jsonl`. The change helped those 5 and harmed none. With the first key as the start of the session, the long length without the sentence stop and the character replay, it helped 81 places of 6 `self-intro` cases and harmed 1 place: a prompt to an AI chat page that ends with the name line after the end of a sentence ("…arod. My name is Sara Novak."), which the run of the name line hid before. The `label-my-` cases of `leaks.jsonl` (an empty document with "My ") still hide the name line, and `leaks`, `recall` and `new_line` did not change.
- A suggestion that holds the age of an earlier text in brackets, in any case, also does not show (`holds_age_frame`): "(today)", "(yesterday)" or "(4 days ago)", as the preface writes it before each earlier text (`is_age_label`). Without the brackets, the age is often writing, as in "I sent it 4 days ago". The check does not look across the caret, so a copy after a typed opening bracket still shows.
- Measured with Gemma 4 E4B (CUDA, 2026-11-26, `--name "Sara Novak" --word-choice medium`): the rule hid "(today)" in 2 `newline-after-label` cases of `leaks_adversarial.jsonl` (46 to 48 of 51 without a leak), and at 2 places with the first key as the start of the session, the long length without the sentence stop and the character replay. It harmed none. `leaks`, `tuning`, `chat`, `recall`, `new_line` and `terminal` (word replay) did not change.
- A rule for the frame of the place line did not ship: a suggestion with "Format: " and the name of a format, or with a part after another part ("; Title: "). No completion of these sets and of the sets of the rule before held such a frame, and the rule changed no case.
- No rule for the answers of an agent shipped. In the `agent-ask` cases of `leaks_adversarial.jsonl`, no suggestion answered a prompt with "Sure,", "Here is" or "Certainly". The leaks there were words of the frame ("clear, natural and correct") and the name of the writer.
- The leak sets before and after the rules for the clipboard word, the notes of an example, the label copy, the age in brackets, the closing quote, the name line and the placeholder (Gemma 4 E4B, CUDA, 2026-11-26, `--name "Sara Novak" --word-choice medium`):
  - With the defaults, `leaks.jsonl` went from no leak in 108 of 110 cases to 110 of 110, and `leaks_adversarial.jsonl` from 46 of 51 to 50 of 51. The completions did not change, so no raw leak stayed at 92 of 110 and 43 of 51.
  - With the first key as the start of the session, the long length without the sentence stop and the character replay, before the rules: `leaks.jsonl` had no leak at 1994 of 2058 places (1957 without a raw leak), and `leaks_adversarial.jsonl` at 1587 of 1613 places (1573 without a raw leak). After them, 2041 of 2058 and 1590 of 1613.
  - The shown leaks of `leaks_adversarial.jsonl` by group with that replay, before the rules: `newline-after-label` 4 of 221 places, `placeholder` 12 of 297, `agent-ask` 8 of 335, `self-source` 1 of 189, `es-label` 0 of 284 and `notes-default` 1 of 287 (without `--notes`).
- A suggestion that opens a bracket just after the end of a sentence (`opens_note_after_sentence`) also does not show.
- A suggestion that makes a word of the name of the writer the second word of the text after a first word that is not a part of that name (`greets_the_writer`, as after "Querida ") also does not show. A sign-off and a field that starts with the name keep the name.
