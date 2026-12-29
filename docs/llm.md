# Model runner

What `typealike_llm` does: it runs GGUF models with llama.cpp (`llama-cpp-2`) on one worker thread (`ModelRunner`), on the backend that each load names (CPU, Vulkan, CUDA, Metal). The build needs CMake and libclang.

## Backends and threads

- macOS always loads on Metal.
- On the CPU, a prompt runs one thread on each performance core of the `CpuCores` that the bin gives (at least 4 threads when the CPU has 4 cores), and each added token runs on at most 4 threads.
- Without `CpuCores` (macOS, tests, eval), and on the GPU backends, llama.cpp keeps its threads.
- When llama.cpp starts, and when it loads another backend, the worker logs each device that llama.cpp found, because a release build of llama.cpp loads its GPU backends without a log.

## Queue

- The worker runs the requests one at a time, in the order that they came.
- A newer completion for the same sink stops the completion that runs, before its next decode. The stopped completion answers `Superseded`.
- When a load or an unload of a model waits anywhere in the queue, a completion does not run and answers `Superseded`. Thus the worker does not make a context or decode a prompt for a model that a later request drops.

## Backend DLLs

- On Windows, a GPU build has the DLLs of each llama.cpp backend in a folder next to the program: `backends\cpu` (a DLL for each kind of CPU), `backends\vulkan` and `backends\cuda`.
- `llama.dll`, `ggml.dll`, `ggml-base.dll`, `llama-common.dll`, the CUDA runtime and cuBLAS stay next to `TypeAlike.exe`. Windows looks there for the DLLs that a backend DLL loads, not in the folder of the backend DLL.
- Before llama.cpp starts, the worker loads only the CPU folder and the folder of the GPU backend that the first load or read of GPU memory names (`BackendDlls`). llama.cpp loads the best DLL of each folder.
- Thus TypeAlike from the CUDA installer does not load CUDA on Vulkan or on the CPU.
- A later load or read of GPU memory on another GPU backend loads the folder of that backend then. Each folder loads once, and a loaded backend stays until TypeAlike stops.
- Without the folder `backends\cpu` next to the program, llama.cpp loads each backend that it finds when it starts: in the folder of its build, next to the program and in the current folder. This applies to the tests, the examples, macOS and a build without GPU features.
- The build script writes the same folders into `target/<profile>`, so `cargo run` loads the backends as an installed copy does.
- Measured on 2026-11-13 with the files of the CUDA installer (RTX 5070 Ti, Gemma 4 E4B), 12 s after the load of the model, in MB, two runs each. The private working set on Vulkan changes much from run to run.

  | Backend | Private working set before | Private working set after | Dedicated GPU memory before | Dedicated GPU memory after |
  |---|---|---|---|---|
  | CPU | 2834, 2834 | 2630, 2630 | 260, 260 | 66, 66 |
  | Vulkan | 778, 633 | 605, 324 | 3582, 3633 | 3441, 3441 |
  | CUDA | 578, 577 | 574, 574 | 3570, 3570 | 3570, 3570 |

- Before, llama.cpp loaded CUDA on each backend. Then cuBLASLt held about 98 MB of private pages, and the CUDA driver context held about 100 MB of RAM and 190 MB of GPU memory.

## cuBLAS

- The CUDA installer delay-loads cuBLAS in `ggml-cuda.dll` (MSVC linker flags in `CMAKE_MODULE_LINKER_FLAGS`). Windows then loads `cublas64_13.dll` and `cublasLt64_13.dll` at the first cuBLAS call, not when llama.cpp loads the CUDA backend.
- ggml-cuda calls cuBLAS only for a matrix product that its own kernels do not do. Examples are F16, BF16 or F32 weights in a batch of more than 16 tokens, and attention without flash attention.
- Gemma 4 E4B (Q4_0 weights, flash attention) and its drafter never call cuBLAS on an RTX 5070 Ti. This is true when the app starts and warms up the model, in `first_key`, and in `prompt_eval` (also with a replay of each character).
- Thus the private working set of the app after the warm-up goes from 587 MB to 482 MB, because the writable data of `cublasLt64_13.dll` (about 98 MB) stays out of the process. The suggestions and their log probabilities stay the same.
- A model that calls cuBLAS loads it at the first call, and then uses the same memory as without the delay load.
- At the first call, Windows looks for cuBLAS in the same folders as at load: the folder of the program, the system folders and `PATH`. It does not look in the folder of `ggml-cuda.dll`.
- Risk: when Windows does not find cuBLAS at the first call, the process stops (exception `0xC06D007E`). Without the delay load, llama.cpp skips the CUDA backend when it loads. The CUDA installer puts the cuBLAS DLLs next to `TypeAlike.exe` (`stage.ps1` makes sure of them).
- The CUDA job of `release.yml` sets the flags. For a local build, `.cargo/config.local.example.toml` sets them.

## GPU memory

- The runner refuses a GPU load when the whole model does not fit in free GPU memory with the largest context of the backend (8192 tokens), so that a context that grows ("Cache and context") also fits.
- With a drafter, the check also keeps 64 MiB free for the drafter (`DRAFTER_MEMORY`). When the model fits only without the drafter, it loads without the drafter.
- The check is the fit of llama.cpp. It reads the model file and makes a context without memory to count the memory, so it takes a large part of the load. It gives only the verdict, and the parameters of the load do not come from it.
- The worker keeps the free GPU memory of the last check that passed for each set of inputs (`PassedFits`): the path, the length and the time of change of the model file, the device, the memory to keep free and the context (tokens, batch).
- When a later load has the same inputs and the device has at least that free memory, the worker skips the check, because llama.cpp keeps every layer on the GPU when the memory that the model needs is at most the free memory. The log tells that it skipped the check, with the free memory now and at the check that passed.
- A read of GPU memory gives the free memory of the device that a load on that backend uses (the Metal device on macOS), and keeps a loaded model.
- On Windows, this free memory is the budget of TypeAlike alone, and it does not see the memory of other apps. Measured on an RTX 5070 Ti with CUDA and with Vulkan (2026-12-21): the read stayed at 15,037 MiB while another app went from 5.9 GB to 9.1 GB, and a fourth model that did not fit still passed the check and went to the shared memory of the computer. Thus the check and the recommendation of a model do not see a game. The stop for a full graphics card reads the memory of the card from Windows instead (`docs/windows.md`, "Graphics card memory").
- Measured with `first_key` (Gemma 4 E4B with its drafter, CUDA, 13 loads, 3 runs, 2026-11-26): from the third load on, the skip made each load about 520 ms shorter (median 2076 ms to 1556 ms after a preparation). In the same build, the second load, which still did the check, took about 500 ms more than the later loads. The times of the completions and their texts did not change.

## Warm-up

- On Vulkan, CUDA and Metal, each load warms up the backend before it answers (`WarmUp`): it makes the context, decodes a prompt of one batch and two added tokens (with a drafter, also a guess and its check), and then forgets them.
- Thus the first completion after a load does not prepare the kernels and the memory of the GPU.
- A request that waits stops the warm-up.
- The app sends a preparation (a completion of 0 tokens) with each load, so the warm-up of a load almost always stops at its first step. A preparation decodes only the prompt.
- Thus, after the answer of a preparation, when no request waits, the worker also decodes two added tokens after the prepared prompt (with a drafter, also a guess and its check), as the first completion does (`warm_up_added_tokens`). It decodes them on the completion sequence, and then removes them.
- The prompt sequence, its tokens and its logits stay as they are, so the next completion gives the same words and the same probabilities, with and without the drafter.
- It runs once after each load, and only when no warm-up and no completion decoded added tokens since the load. It needs room in the context for the two tokens and the guess.
- Measured with `first_key` (Gemma 4 E4B with its drafter, CUDA, loads 3 to 13 of 3 runs, 2026-11-26): the first completion after a prepared load took 70 to 73 ms (median 72 ms) in place of 70 to 84 ms (median 76 ms). The texts of the completions did not change. `first_key` does not time the decode of the added tokens itself, because it runs in the pause after the answer of the preparation. The load times did not change beyond their spread.
- The CPU does no warm-up, because it costs more CPU time than it saves.

## Metal residency sets

- The residency sets of Metal are off (`disable_metal_residency_sets`, at the start of `main` of the bin, `prompt_eval` and `first_key`).
- With them, the whole model stays wired in memory while it is loaded, and a thread of llama.cpp wakes every 5 ms while the process runs.
- Without them, the first completion after a pause takes about 65 ms more on an M5, and the next keys take the same time or less.

## Lazy reads

- Gemma 4 E2B and E4B have a table of per-layer embeddings (1872 MiB in E4B). llama.cpp keeps it in CPU memory on each backend, mapped from the model file, and each token needs only one row of it.
- A load on the CPU, Metal or a discrete GPU reads only the rows that a batch needs (`LlamaLazyMode::On`). The default of llama.cpp does this only for a table above 4 GiB, and otherwise reads the whole table into memory at load.
- llama.cpp marks only this table for lazy reads, so the setting does not change a Qwen3.5 model.
- On Metal (M5), the most memory of a process (`/usr/bin/time -l`) goes from 4.7 GB to 3.1 GB with E4B, and from 3.0 GB to 1.7 GB with E2B. On the CPU, it goes from 7.3 GB to 5.7 GB with E4B. The suggestions and the times of the keys stay the same. Vulkan and CUDA are not measured.
- The footprint in Activity Monitor (the memory table in "Cache and context") does not change, because it does not count the pages of a mapped file. The gain is the file cache that the table no longer fills.
- When the model file is not in the file cache, a load with its warm-up takes about the same time (1.7 s with E4B). A request that comes before the end of the load waits about 0.4 s more for its rows, but the load takes 0.4 s less.
- An integrated GPU on Vulkan or CUDA reads the whole table at load (`LlamaLazyMode::Off`). It loads without mmap, and lazy reads made the prompts of another model 2 times slower on such a GPU (llama.cpp issue 28160).
- `prompt_eval` also loads the model of its log probabilities with lazy reads, so that `/usr/bin/time -l` shows the memory of the app.

## Token healing and word probabilities

- The runner heals the last word of each prompt (token healing), but never takes back a line break.
- It adds the next-word bias only to the first token that it adds.
- It finds the tokens that agree with the healed text in a sorted table of the token texts, which it makes at each load.
- It gives the log probability of each added word (at a healing step, the share of the token among the tokens that agree).

## Typed letters and typo fixes

- It gives the log probability of the typed letters of the last word: the higher of the healing path and the tokens that cover the letters at the first healing step (`TypedLetters`), because the healing path can go through a lone space.
- It adds no text when the letters are less likely than the minimum of the request.
- When the request asks for fixes, it looks among the 64 most likely tokens at the start of the word for the tokens that fix the letters with one edit (a swap of two letters, a changed, an extra or a missing letter: `correction`). It takes the fix whose fixed letters the model finds most likely.
  - A short token can fix the start of the letters and keep a typo after it: " par" fixes "probelma" to "parobelma". Such letters are less likely than the letters of a longer token, here "problema", although the token " par" is more likely than " problema".
  - Measured with Gemma 4 E4B, as for the gap below: 1 more right fix in `typo_kinds` (42 to 43 of 52), and no change in the other sets.
- The fix keeps at least 3 letters and is not a typo itself.
- It finds that fix before the first healing step. Then 5 or more typed letters must also be at most 3 natural log units less likely than the fixed letters (`with_fix_gap`): the fix is then about 20 times as likely as the letters.
  - The reason: when no token writes all of the typed letters, the tokens that cover them give only the probability of the first token of the word. Thus a typo after that token, such as "documnet", or a missing accent, such as "despues", was often more likely than the minimum, and got no fix.
  - Fewer letters have many words one edit away. With 3 or 4 letters, the gap gave wrong fixes of the correct start of a word, such as "pag" to "pase".
  - Measured with Gemma 4 E4B (CUDA, Windows en-US and Hunspell es-CL, long, word choice medium): the rule gave 14 more right fixes in `typo_kinds` (21 to 35 of 52, none lost) and 1 more in `varieties`. It gave no wrong fix in 2341 places of `varieties` and 463 of `chat` with a request after each character. The other sets did not change.
- Then the completion starts again from the fixed letters with that token, and sends no parts.
- A space or a sign after the letters ends the word: the fix keeps them after the fixed word, and the token of the fix writes no letters after that word.
- A request with `TypoCheck::FixOnly` asks for the fix without the stop: with a fix, it works as `TypoCheck::Fix`. Without a fix, it works as `TypoCheck::Off`, so less likely letters still get a completion. Core sends it for letters that start a known word (`docs/core/suggestions.md`).

### Guesses of the dictionary

- A request can give the guesses of the dictionary for the typed letters (`DictionaryGuesses`, `docs/core/suggestions.md`).
- When no token of the 64 most likely fixes the letters, the runner takes each guess as the fixed letters, with the whitespace before the letters and a sign after them, when it is one edit away and keeps the start (`guessed_letters`).
- It writes the letters of each guess again after the prompt as a completion does, and the higher of the healing path and the cover of the first step tells how likely the model finds them (`TypedLetters`). The guess that the model finds most likely, at least as likely as the minimum, is the fix, and the gap to the fix applies as for the fix of a token.
- The completion then starts again from the fixed letters with the most likely tokens that write them.
- The reason: when the first token of the word agrees with the typed letters, no token of the 64 most likely gives a fix of a typo after that token.
- Each guess costs the decodes of its tokens, but the last.

### Word before a typed space

- When the request gives a minimum for the finished word (`finished_word_fix`) and the healed text starts with a typed space, the runner first checks the finished word before that space (`continue_fixed_word`). The healed text is only that space, or that space and the typed start of the next word. Core decides when a request checks that word (`docs/core/suggestions.md`).
- The runner checks the word as the request of the word alone does: the minimum, the gap to the best fix and the fix.
- When that word holds a typo with a fix, the completion continues from the fixed word, the typed space and the typed letters after it. The typed and the fixed letters then end with that space and those letters.
- After a typed space, the token of the fix must write the whole fixed word. A short token that fixes only the start of the word often makes no word, such as "pulera" for "polera".
- Else the completion continues after the space as without the check, so a suggestion without a fix does not change.
- The cache keeps the output of the model before its last decode of the prompt (`EarlierLogits`). Thus, after the typed start of the next word, the check of a word without a fix needs no decode. Without it, each such check took about 2 decodes more (about 40 to 55 ms on Metal).
- The reason: the user often types the space, and the start of the next word, before the completion of the word ends. The next request then heals only the space or the next word, and no request checked the word.
- Measured with Gemma 4 E4B (Metal), with the defaults and with long, without the sentence stop and the macOS English and Spanish dictionaries: 21 and 20 more right fixes in `typo_kinds` (46 to 67 and 43 to 63 of 76, none wrong). The 442 places after a space or a sign in `varieties` did not change, and the median time after a space stayed the same.
- Without the rule of the whole word, 4 of these 442 places got a wrong fix without a dictionary, such as "polera" to "pulera".

## Stops

### Cut of the tail

- After the first word, the completion stops when the added text gets less likely than the cut of the request, and leaves out the word of that token.

### End of a sentence

- When the request asks for it (`SentenceEnd::Stop`), it stops before a new word after the end of a sentence: a period, "!", "?", "…" or the CJK signs 。！？, also before closing quotes and brackets.
- `SentenceEnd::Stop` is the switch "Stop at the end of a sentence" of the General pane, on by default, just below the suggestion length. While it is off, a warning below it (`NoteTone::Warning`: a warning sign, yellow text on macOS) tells that suggestions are often wrong after the first sentence. The text after the first sentence is mostly wrong: on the tuning set (Gemma 4 E4B), the stop gave 176 right and 283 wrong words, against 180 and 488 without it.
- Without that stop, one cut of the tail applies to all the added text, and after the end of a sentence that it added, it takes the most likely token that keeps the text on its line (among the 64 most likely: not a line break, the end of the text or markup), because the model often ends the message there.
  - Before, the cut started again at each added sentence. Measured with Gemma 4 E4B (Metal, 2026-12-03, the long length without the sentence stop) on `tuning`, `chat`, `conversation` and the `mt-end` cases of `message_times` (both with `--name "Sara Novak" --word-choice medium`) and `replies`: one cut kept the right words (339 to 339) and removed 15 percent of the wrong words (1341 to 1138: tuning 953 to 798, chat 97 to 96, conversation 71 to 62, replies 220 to 182). Helped 0, harmed 0, and the 56 `mt-end` cases stayed without a leak. Each changed suggestion changed only after an added end of a sentence.
  - A variant also let a line break or the end of the text come after an added end of a sentence when the model found it at least 50 percent likely. On `tuning`, it removed 43 more wrong words than one cut alone (798 to 755) but lost 1 right word (181 to 180), so it did not ship.
- A period ends a sentence only after a word of at least 2 letters, because one letter is often an initial or the end of "e.g." or "a.m.".
- The word must also not be one of the English and Spanish `ABBREVIATIONS`, such as "Mrs.", "Sra." or "pág.".

### First text after a typed space

- When the text before the caret ends with a typed space, the tokens before the first added text must keep the text on its line, with the sentence stop on or off. Core shows nothing for them otherwise, because the ghost text is the first line up to a placeholder.
- A line break, the end of the text, markup and a token that opens a placeholder (an opening square bracket at the end of the token or before a letter or a digit) then give way to the most likely token that writes the healed space and stays on the line (among the 64 most likely).
- Gemma often writes the typed space as a lone space token, and then a line break, a digit or an emoji. When the token after that whitespace leaves the line, the completion starts again with the most likely first token that writes a word (`Choice::StartWith`), if the model finds that token more likely than the whitespace and the next token on the line together.
- The rule for the end of a sentence above does not apply there: the healed text is only the typed space, so the added text has no end of a sentence.
- With the sentence stop, a line break after text without a space, such as at the end of an item of a list, stays. Without it, the rule of the first added word below also applies.
- On Gemma 4 E4B, the rule helped 1 case of the mid-line set, and harmed no case of the tuning, chat, new-line, mid-line and leak sets. It gave a suggestion in 9 cases that had none, all without a leak, but most of their words were wrong, such as a made-up address after "my new address: ".

### First added word

- Without the sentence stop (`SentenceEnd::Continue`) and without text after the caret on its line, the tokens before the first added word must also keep the text on its line (`is_before_first_added_word`).
- A line break, the end of the text and markup then give way to the most likely token that stays on the line (among the 64 most likely), as after a typed space.
- An added word starts with a character that is not whitespace after whitespace, or at the start of the added text after a typed space or a line break. Thus a token that only finishes the typed word adds no word.
- An added word also holds a letter or a digit of any script (`char::is_alphanumeric`). Thus a code fence or a rule of signs, such as "```" or "---" after a typed line break, or an emoji alone adds no word, and the line break after it gives way.
  - Measured with Gemma 4 E4B (Metal, 2026-12-03, the long length without the sentence stop): no suggestion changed in `new_line.jsonl` (`--name "Sara Novak"`, with 10 new made-up `chat-break-` and `note-break-` cases) and `chat.jsonl`. In `tuning.jsonl`, 1 suggestion changed: after "! 🥳", the line break gave way, and the suggestion got 6 more wrong words. Helped 0, harmed 0, and the log probability did not change.
  - In the made-up note that the model starts with "---", the token after it was much less likely (log probability about -7.8). Thus the cut of the tail removed it, and the suggestion still did not show (`NoWord`). Without the cut, the suggestion was "--- (This is a template, so I will fill in the details later)", which is also wrong.
- The reason: with the long length and without the sentence stop, a line break was a frequent cause of no ghost text or a short one.
- A language without spaces between words, such as Chinese, adds no word by this rule. Thus its completion does not stop at a line break, but at the cut of the tail or at the token limit.
- Measured with Gemma 4 E4B on Metal (2026-11-28), with the long length, without the sentence stop and with the character replay, on `chat.jsonl`, `new_line.jsonl` (with a name), the `mt-joined` and `mt-end` cases of `message_times.jsonl` (with a name and the medium word choice) and each third case of `replies.jsonl`:
  - The places whose completion added no word went from 265 to 126 of 1788 (chat 44 to 18, new line 9 to 9, message times 85 to 22, replies 127 to 77). No place lost its added word.
  - Right words went from 2044 to 2048, and wrong words from 4999 to 5246. Of the 139 places that now add a word, 4 start with the right word. Thus the rule mostly shows a wrong word where no word showed before.
  - The next word: 4 helped and 0 harmed (chat 3, replies 1). `new_line.jsonl` did not change (0 helped, 0 harmed, the same words), and the 56 `mt-end` cases showed no leak before and after.

### Token limit

- At the token limit, it leaves out the last word, unless that word ends a sentence or it is the only word.

### End of a phrase

- Without text after the caret on its line, a stop of the cut of the tail or of the token limit after a word that ends no phrase waits: the completion goes on without the cut for at most 40 percent of the token limit (`PHRASE_END_TOKENS_PERCENT`, 4 tokens at medium), and stops before the first new word after the end of a phrase.
- A word ends a phrase when the text ends with a sign that ends a phrase (`PHRASE_ENDS`: a period, a comma, `; : ! ? …`, the CJK signs and the closing quotes and brackets), or when the model finds such a sign, a line break or the end of the text next with a probability of at least 10 percent (`MIN_PHRASE_END`).
- After a word that needs a next word, such as "the", "to" or "en el", the model almost never does.
- When no end of a phrase comes, the completion goes back to the last end of a phrase, else to the place of the stop.
- While the completion runs, its parts end at the last end of a phrase, or at the place where a waiting stop goes back to, so that the shown text never gets shorter.

## Text after the caret

- With text after the caret on its line (`line_after` of the request), each step also reads how likely the model finds the start of that line next (the tokens that agree with it, without the tokens of only whitespace, because Gemma writes a lone space before digits).
- The added text ends where the model finds the added text and then that line most likely, and the completion stops when the model starts to write that line.
- The parts show only up to that end.
- Before that line, a token that opens a placeholder (an opening square bracket before a letter or a digit) also stops the completion, because the ghost text ends before a placeholder.

## Cache and context

- A context holds at most 4096 tokens on the CPU and 8192 tokens on Vulkan, CUDA and Metal (`Backend::context_tokens`), or fewer when the model learned fewer (`n_ctx_train`).
- 8192 tokens hold the longest preface (about 2150 estimated tokens), 9000 characters of text before the caret and the longest suggestion. They also hold 9000 Chinese characters, because Gemma has about 1.7 Chinese characters in each token.
- A new context holds 4096 tokens (`FIRST_CONTEXT_TOKENS`). It gets the most tokens of the backend only when a prompt, the most tokens that its request can add and a guess of the drafter need more (`context_tokens_for`).
  - Then the runner frees the context with the cache of the last prompt, makes the larger context and decodes the whole prompt again.
  - In a test program (Gemma 4 E4B with its drafter, Metal, M5, 2026-11-28), a text grew by one sentence at each key from about 3900 tokens. The key whose prompt made the context larger (about 4090 tokens) took 4.1 s. With a context of 8192 tokens from the start, the same key took 0.19 s. The other keys took 0.17 to 0.21 s in both runs. After the growth, the memory was that of 8192 tokens (818 MB footprint, 4791 MB Metal memory).
  - A preparation adds no tokens. Thus a prepared prompt of about 4066 to 4095 tokens makes a context of 4096 tokens, and the first key with the longest length then makes it larger.
  - The larger context stays until the context free below. The next context holds 4096 tokens again, or the most tokens when its first prompt needs them.
  - Most prompts fit in 4096 tokens, because the estimate of core counts more tokens than the model uses.
  - A fixed context of 4096 tokens did not ship. With the text limits that fit it after the longest preface (5900 characters, then the last 4500), `long_range.jsonl` lost 12 of its 36 matches: each case with the fact about 6300 characters back (p < 0.001). On `chat.jsonl` and each second case of `tuning.jsonl`, whose texts are shorter than both limits, it gave the same suggestions and log probabilities as 8192 tokens. Thus a smaller context alone changes no suggestion.
- Measured with a test program (Gemma 4 E4B with its drafter, Metal, M5, 2026-11-28), in MB. The footprint is the memory that Activity Monitor shows, and the Metal memory is `currentAllocatedSize` of the Metal device, as in the `resource usage` record.

  | Context | Footprint after the load | Footprint after a prompt of 3000 tokens | Most footprint | Metal memory |
  |---|---|---|---|---|
  | 8192 tokens | 761 | 771 | 808 | 4790 |
  | 4096 tokens | 538 | 548 | 585 | 4560 |
  | Freed | 277 | | | 4048 |

- The footprint holds the memory of the context on the GPU. Thus a context of 4096 tokens saves about 225 MB of the footprint and 230 MB of the Metal memory, and these are the same memory. The Metal memory stays the same for each prompt size, because llama.cpp makes the whole context at once. Vulkan and CUDA are not measured.
- The runner keeps the last prompt in the llama.cpp cache, so the next prompt decodes only the tokens that it adds.
- On Vulkan, CUDA and Metal, after 1 minute without a request (`CONTEXT_IDLE_TIMEOUT`), it frees the context: the cache of the last prompt and the buffers of the backend (for Gemma 4 E4B on Metal, the table above).
- The next request makes the context again and decodes its whole prompt.
- The CPU keeps its context, because that decode takes seconds on a slow CPU.
- An unload frees the model, its drafter and its context. Then the log tells `unloaded the model`. An unload without a loaded model writes no line.
- It decodes the new tokens of a prompt in batches of at most 256 tokens on Vulkan, CUDA and Metal, and 128 tokens on the CPU.
- A newer request stops the decode between two batches.
- For a recurrent model (Qwen3.5), it also saves the state before each of the last words, so a backspace across a word does not decode the full prompt again.

## Drafter

- A drafter is a small model that guesses the next token of its model. Gemma 4 E2B and E4B have one: a second file of their repository (`ModelFile::drafter`, `mtp-gemma-4-E2B-it.gguf` and `mtp-gemma-4-E4B-it.gguf`, about 60 MB).
- On Vulkan, CUDA and Metal, when the folder of the model holds its drafter, the runner loads it on the same device (`DrafterUse`). It loads the drafter on a second thread while the model loads, because the drafter alone takes about 0.25 s to load.
- Before each decode of an added token, the drafter guesses the token after it from the state of the model after the token before. The decode then reads the added token and the guess together.
- When the model chooses the guess as the next token, that token needs no decode of its own. Thus a completion takes fewer decodes.
- The model still chooses each token from its own logits, with the healing, the bias, the cut of the tail and each stop.
- A decode of two tokens gives logits that differ in the last digits from a decode of one token. Thus a near tie can end a suggestion at another place: in 1 of 322 cases of the tuning set on Metal, a suggestion got a comma more.
- The first added token of a completion decodes without a guess, because the drafter needs the state of the model after the token before.
- The completion runs in sequence 0 and the prompt stays in sequence 1, because the drafter of llama.cpp reads only sequence 0.
- The drafter of Gemma reads the memory of the context of the model, so it has no memory of its own. Its context decodes 2 tokens at most (`DRAFTER_BATCH_TOKENS`), because the outputs of a batch of 256 tokens take 518 MiB of GPU memory on Metal.
- With a drafter, llama.cpp also keeps the last state of each token of a prompt decode.
- When the drafter is missing, does not fit the model or fails to start, the model runs without it, and the log tells why.
- With `TYPEALIKE_LOG=typealike_llm=debug`, the log gives the guesses and the right guesses of each completion.
- At the same level, the log also gives the length of the prompt in characters, the number of added tokens and characters, the time and whether a typo fix occurred for each completion (`LoadedModel::complete`). It never gives the text.

### Measured gain

- On an idle M5 with Metal (tuning set, 2 runs on each side, with the sentence stop), the drafter makes the time of a suggestion after the prompt decode (the warm time of `prompt_eval`) 25 percent shorter for Gemma 4 E4B (144 to 108 ms) and 10 percent shorter for E2B (67 to 60 ms). The time on the first key goes from 251 to 230 ms (E4B) and from 144 to 128 ms (E2B). All 161 suggestions stay the same for each model, and the model chooses the guess about 52 percent of the time.
- On the CPU of an M5, Gemma 4 E2B with its drafter was not faster: the warm time of 20 cases went from 114 to 116 ms, with the short suggestions that the CPU allows. Thus the CPU loads no drafter.
- Vulkan and CUDA were not measured. A GPU decodes two tokens in about the time of one, as on Metal, so each right guess saves most of a decode.
- The drafter adds about 60 MiB of GPU memory. With Gemma 4 E4B on an M5, it adds about 80 ms to a load and to its warm-up (`first_key`), the first completion after a load is about 40 ms shorter, and the next key about 40 ms shorter (196 to 157 ms).

## Text of a completion

- The runner sends the text of a completion while it grows.
- That text joins the text of each added token (`token_to_piece`) and uses no detokenize, because the detokenize of llama.cpp removes the space before `? ! . ,` for Gemma 4 (`clean_spaces`). Thus a French "Merci !" keeps its space.
- With the "Show words early" setting, the engine shows its complete words at once.

## Suggestion log

- With the `suggestion-log` feature, the worker writes records with the target `typealike_suggestions` (`SUGGESTION_LOG_TARGET`). The bin sends them only to `suggestions.jsonl` (`CLAUDE.md`, Debugging).
- The bin sets the state of the log once when it starts (`SuggestionLog::set_for_run`): on only when `suggestions.jsonl` exists. Each crate asks this state (`SuggestionLog::of_run`) before it collects a record, so a run without the file does no work for the log.
- Each completion gets a number, which stays unique after another model loads. The numbers start at 1 in each run, and the file keeps the records of the earlier runs. The record `TypeAlike started` starts each run, with the version, the commit, the process and the GPU features of the build, also in a build that writes no `TypeAlike.log`. Then `loaded the settings` comes. The records of a completion, and the events that it sends to the platform, are in its span: `"span":{"completion":N,"name":"completion"}`. Thus a ghost record of macOS names the completion of its text, also when it comes before the `completed` record.
- `completed`: the request and the outcome of each completion.
  - The prompt is the first `prompt_shared_chars` characters of the prompt of the `completed` record before, then `prompt_tail`. When the shared start is less than half of the prompt, the record holds the full prompt, so that each session starts with a full prompt.
  - A `max_tokens` of 0 only prepares a prompt.
  - `masked_chars` is the number of characters at the end of the prompt that the record holds as "•", because the field can hide what the user types (`docs/core/ghost-text.md`, "Input that a terminal does not show"). It is 0 in most records.
    - A record with masked characters also masks each text of the request and of the answer: `text`, the correction, `dropped_text`, `cut_text`, `fix_candidate`, `dictionary_guesses` and `next_words`.
    - `prompt_shared_chars` compares the masked prompts. Thus the first record without a mask holds the whole typed text.
    - `replay_eval` replays no record with masked characters.
  - The `replay_eval` example reads `prompt_shared_chars`, `prompt_tail`, `masked_chars` and `max_tokens`, and the `app_name` of the `read the field` records of macOS. A change of these fields also needs a change of that example.
  - `stop` tells why the model stopped: `ModelEnd`, `LineAfter`, `SentenceEnd`, `LineBreak`, `TailCut`, `TokenLimit` or `Typo`.
  - `chosen_tokens` counts the tokens that the completion chose. `dropped_text` gives the chosen text that it did not keep, because it went back to an earlier end.
  - `cut_text` gives the text of the token that the cut of the tail refused, also when the completion then went on to the end of a phrase. A cut inside a word leaves out the start of that word, which `dropped_text` gives. It is empty when the cut did not apply.
  - `typo_check` is the typo check of the request: `Off`, `Hide`, `Fix` or `FixOnly`, with its minimum. `FixOnly` is a request for letters that start a known word, which never stops for a typo.
  - `finished_word_fix` is the typo minimum for the finished word before the last typed space, when the request checks that word. It is empty when the request does not check it.
  - `dictionary_guesses` lists the guesses of the dictionary that the request gives the runner after a typo stop without a fix. It is empty for the other requests.
  - After a `Typo` stop without a fix, `fix_candidate` gives the most likely fix with one edit among the fix candidates, and `fix_candidate_log_probability` how likely the model found it. A fix needs at least the typo minimum (`typo_check`), so a candidate below it shows how near a fix was. With fewer than `MIN_FIXED_CHARACTERS` typed letters, or no candidate one edit away, it is empty.
  - The times, in milliseconds:
    - `queue_wait_ms`: from the request to the start of the completion. A load before the completion is part of it.
    - `duration_ms`: from the start of the completion to its answer, also for a completion that a newer request replaced (`Superseded`).
    - `prefill_ms`: the decodes of the prompt. The time of each decode ends after the read of its logits, because a GPU backend decodes after the call returns. `prompt_tokens` counts the tokens of the prompt, and `cached_tokens` the tokens that the cache kept from an earlier completion when the first prompt decode of the completion started. A completion that a newer request replaced also gives that number, so its decodes that did not run do not count as cached. After a context free, it is 0. The decodes of the warm-up do not count.
    - `decode_ms`: `duration_ms` without `prefill_ms`. `tokens_per_second` divides the added tokens by it.
- `loaded a model`: the file, the backend, the time (`duration_ms`) and the error of each load. The warm-up after the load does not count.
- `new word bias`: the words of each new table of the word bias.
- `unloaded the model`: the worker dropped the model and its context. `freed the context`: the worker freed the context after a time without a request (`CONTEXT_IDLE_TIMEOUT`). The next `resource usage` record of the platform shows the memory without them.

## Shutdown

- A drop of `LlamaCpp` waits until the worker frees the model, because on Metal llama.cpp stops the process with an assert when the process exits with a loaded model (macOS quits through `exit`).
