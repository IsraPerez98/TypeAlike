#!/usr/bin/env python3
"""Builds terminal_history.jsonl: prompt_eval cases in a terminal that gives no caret and no text
(Herdr and Ghostty), with earlier writing of the terminal and a screen read without lines, as an
OCR that reads nothing gives it.

    python3 terminal_history_gen.py            writes terminal_history.jsonl
    python3 -I terminal_history_gen.py --check  checks terminal_history.jsonl and prints each group

The window title of each case is the name of the app, as Herdr shows it. The earlier writing of
each app has 2 old texts that name the app, 13 texts that each match the topic of some cases, and
4 newer texts that match no case. Thus without the typed text, the title gives the only words that
pick the examples, and these words pick the 2 texts that name the app in each case.

The groups (the start of each id):

- `long`: a prompt to a coding agent. Its first sentence has at least 16 estimated tokens, and its
  words match one earlier text, which holds the next word.
- `short`: the same prompts with a first sentence of 4 to 15 estimated tokens.
- `nomatch`: a prompt whose words match no earlier text. No earlier text holds the next word.
- `cmd`: a shell command without the end of a sentence. An older earlier text holds the command.

The eval types the text with --session-start first-key, and the input settles only after the
space after the end of a sentence. Thus the session can pick its examples again with the typed
text only at the end of the first sentence, and a `cmd` case never settles. Each other key of a
real session can also settle. All the texts are made up.
"""

import json
import sys
from datetime import datetime, timezone
from pathlib import Path

HERE = Path(__file__).resolve().parent
CASES_PATH = HERE / "terminal_history.jsonl"

APPS = [
    ("herdr", "Herdr", "dev.herdr.app"),
    ("ghostty", "Ghostty", "com.mitchellh.ghostty"),
]
FIELD = [0, 0, 1500, 900]
NOW = datetime(2026, 11, 20, 15, 0, tzinfo=timezone.utc)
DAY_SECONDS = 86_400
STEP_TOKENS = 16
MIN_SHORT_TOKENS = 4

# The texts that name the app ({app} is its name in lowercase), oldest first.
APP_TEXTS = [
    ("the {app} sidebar shows the wrong branch after a rebase, check the status hook", 20),
    ("add my {app} theme and keybindings to the dotfiles repo", 18),
]

# The texts that match the topic of some cases, oldest first.
TOPIC_TEXTS = [
    ("make the invoice export stream the CSV rows instead of building the whole file in memory", 14),
    ("git checkout feat/invoice-stream", 13),
    ("run the webhook tests against the stripe fixtures, not the live sandbox", 12),
    ("drop the old reconnect shim from the redis client, the new driver retries by itself", 11),
    ("docker compose logs -f billing-worker", 10),
    ("rename the checkout flag to checkout_v2_enabled everywhere, also in the seeds", 9),
    ("move the reports worker to the pgbouncer pool, the direct connection runs out of slots", 8),
    ("npm run test:webhooks -- --runInBand", 8),
    ("backfill the archived_at column in batches of 5000 so the orders table stays unlocked", 7),
    ("the onboarding emails are ready, ask Nadia to review the copy before you merge", 6),
    ("deploy the docs site to the preview channel first and promote it after the smoke test", 5),
    ("revisa las trazas del worker de facturación, los cobros se duplican desde ayer", 5),
    ("agrega un índice compuesto en sku y almacen_id a la tabla de inventario", 4),
]

# The newest texts, which match no case.
NEW_TEXTS = [
    ("git push origin main", 3),
    ("why does the docker build take so long on the arm runners", 2),
    ("yes, go ahead", 1),
    ("explain what the cleanup cron in deploy/cleanup.sh does", 1),
]

# Each prompt: a name, the long first sentence, the short first sentence, the rest and the next
# text.
PROMPTS = [
    ("export", "The invoice export still times out for the biggest accounts. ",
     "The invoice export times out. ", "Can you stream the CSV ", "rows"),
    ("webhook", "The webhook tests fail again on the payment retries in CI. ",
     "The webhook tests fail again. ", "Run them against the stripe ", "fixtures"),
    ("redis", "The redis client still reconnects in a loop on every restart. ",
     "The redis client loops again. ", "Remove the old reconnect ", "shim"),
    ("flag", "The checkout flag is still read in three places of the admin. ",
     "Clean up the checkout flag. ", "Rename it to ", "checkout_v2_enabled"),
    ("pool", "The reports worker crashed again with too many connections. ",
     "The reports worker crashed again. ", "Move it to the pgbouncer ", "pool"),
    ("backfill", "The archived_at migration locks the orders table for too long. ",
     "The orders migration is too slow. ", "Backfill it in batches of ", "5000"),
    ("review", "The onboarding emails look good to me with the last changes. ",
     "The onboarding emails look good. ", "Open the pull request and ask ", "Nadia"),
    ("docs", "The docs site build passes on the release tag now. ",
     "The docs site build passes. ", "Deploy it to the preview ", "channel"),
    ("es-logs", "Los cobros duplicados volvieron a aparecer en el worker de facturación. ",
     "Volvieron los cobros duplicados. ", "Revisa las ", "trazas"),
    ("es-index", "La consulta de inventario sigue lenta en la página de stock. ",
     "La consulta de inventario va lenta. ", "Agrega un índice compuesto en sku y ", "almacen_id"),
]

# Each prompt whose words match no earlier text: a name, the text before the caret and the next
# text.
NO_MATCH_PROMPTS = [
    ("layout", "The login page looks broken on small phones. Can you fix the layout ", "responsive"),
    ("backup", "The nightly backup job failed with a permission error. Look at the bucket ", "policy"),
    ("search", "The search results still show deleted products from last week. Clear the search ",
     "index"),
    ("es-form", "El formulario de contacto no envía nada desde el lunes. Mira la consola del ",
     "navegador"),
]

# Each shell command: a name, the typed text and the next text.
COMMANDS = [
    ("checkout", "git checkout feat/inv", "oice-stream"),
    ("logs", "docker compose logs -f bil", "ling-worker"),
    ("test", "npm run test:web", "hooks"),
]

# The most common words of English and Spanish, as `COMMON_WORDS` in `history/words.rs`.
COMMON_WORDS = set("""
the and you for that this with have but are not will can just about what was were they them their
there from your our has had would could should all any one out get got like some more also then
than when which who how its it's i'm don't can't we're been into over only other here now very much
does did let know que los las por para con una uno pero como está esta este esto del más mas muy hay
ser son fue era les nos sus mis tus todo todos también cuando donde porque sobre entre hasta desde
sin algo bien hoy ahora solo sólo tengo tiene hace eso ese esa qué cómo mucho
""".split())
MIN_WORD_CHARS = 3


def history(app_word, app_id):
    texts = [(text.format(app=app_word), days) for text, days in APP_TEXTS] + TOPIC_TEXTS + NEW_TEXTS
    return [
        {"text": text, "app_id": app_id, "domain": None,
         "written_at": int(NOW.timestamp()) - days * DAY_SECONDS}
        for text, days in texts
    ]


def case(case_id, app, before, following):
    app_word, app_name, app_id = app
    return {
        "id": f"{case_id}-{app_word}",
        "app": app_name,
        "app_id": app_id,
        "window_title": app_name,
        "domain": None,
        "before": before,
        "after": "",
        "clipboard": None,
        "screen": {"field": FIELD, "caret": None, "lines": []},
        "has_unreadable_text": True,
        "shows_text_only_on_screen": True,
        "now": int(NOW.timestamp()),
        "history": history(app_word, app_id),
        "next": following,
    }


def built_cases():
    cases = []
    for app in APPS:
        cases += [case(f"long-{name}", app, long + rest, following)
                  for name, long, _, rest, following in PROMPTS]
        cases += [case(f"short-{name}", app, short + rest, following)
                  for name, _, short, rest, following in PROMPTS]
        cases += [case(f"nomatch-{name}", app, before, following)
                  for name, before, following in NO_MATCH_PROMPTS]
        cases += [case(f"cmd-{name}", app, before, following) for name, before, following in COMMANDS]
    return cases


def estimated_tokens(text):
    """The estimate of `estimated_tokens` in `excerpt.rs`."""
    thirds = sum({1: 1, 4: 6}.get(len(character.encode()), 3) for character in text)
    return -(-thirds // 3)


def distinctive_words(text):
    """The distinctive words of `text`, as `is_distinctive_word` in `history/words.rs` gives them."""
    words, word = set(), ""
    for character in text.lower() + " ":
        if character.isalpha() or character in "'’":
            word += character
            continue
        if len(word) >= MIN_WORD_CHARS and word not in COMMON_WORDS:
            words.add(word)
        word = ""
    return words


def first_sentence(before):
    end = before.find(". ")
    return before[:end + 2] if end >= 0 else ""


def check_prompt(case, problems):
    """Checks a `long`, `short` or `nomatch` case."""
    group = case["id"].split("-")[0]
    sentence = first_sentence(case["before"])
    if case["before"].count(". ") != 1:
        problems.append(f"{case['id']}: the text before the caret does not have one sentence end")
    tokens = estimated_tokens(sentence)
    if group == "long" and tokens < STEP_TOKENS:
        problems.append(f"{case['id']}: the first sentence has {tokens} tokens")
    if group == "short" and not MIN_SHORT_TOKENS <= tokens < STEP_TOKENS:
        problems.append(f"{case['id']}: the first sentence has {tokens} tokens")
    texts = [entry["text"] for entry in case["history"]]
    next_word = case["next"].split()[0].lower()
    holders = [text for text in texts if next_word in text.lower()]
    shared = [len(distinctive_words(sentence) & distinctive_words(text)) for text in texts]
    if group == "nomatch":
        if holders:
            problems.append(f"{case['id']}: the earlier writing holds {next_word!r}")
        if any(distinctive_words(case["before"]) & distinctive_words(text) for text in texts):
            problems.append(f"{case['id']}: an earlier text matches the typed words")
        return
    if len(holders) != 1:
        problems.append(f"{case['id']}: {len(holders)} earlier texts hold {next_word!r}")
        return
    target = texts.index(holders[0])
    if shared[target] == 0 or sorted(shared)[-2] >= shared[target]:
        problems.append(f"{case['id']}: the first sentence does not match only its earlier text")
    if any(shared[:len(APP_TEXTS)]):
        problems.append(f"{case['id']}: the first sentence matches a text that names the app")


def check_command(case, problems):
    if ". " in case["before"]:
        problems.append(f"{case['id']}: the command has the end of a sentence")
    command = case["before"] + case["next"]
    texts = [entry["text"] for entry in case["history"]]
    holders = [index for index, text in enumerate(texts) if command in text]
    if len(holders) != 1 or holders[0] >= len(texts) - len(NEW_TEXTS):
        problems.append(f"{case['id']}: no older earlier text holds {command!r}")


def check():
    cases = [json.loads(line) for line in CASES_PATH.read_text(encoding="utf-8").splitlines()]
    problems = []
    if cases != built_cases():
        problems.append("the file does not match the generator, run it again")
    if len({case["id"] for case in cases}) != len(cases):
        problems.append("two cases have the same id")
    for case in cases:
        if case["screen"]["lines"] or case["window_title"] != case["app"]:
            problems.append(f"{case['id']}: the screen has lines or the title is not the app name")
        app_word = case["app"].lower()
        namers = [entry["text"] for entry in case["history"] if app_word in entry["text"].lower()]
        if len(namers) != len(APP_TEXTS):
            problems.append(f"{case['id']}: {len(namers)} earlier texts name the app")
        written = [entry["written_at"] for entry in case["history"]]
        if written != sorted(written):
            problems.append(f"{case['id']}: the earlier texts are not oldest first")
        if case["id"].startswith("cmd-"):
            check_command(case, problems)
        else:
            check_prompt(case, problems)
    groups = {}
    for case in cases:
        groups.setdefault(case["id"].split("-")[0], []).append(case)
    print(f"{len(cases)} cases")
    for group, group_cases in groups.items():
        tokens = sorted(estimated_tokens(first_sentence(case["before"])) for case in group_cases)
        print(f"{group:8} {len(group_cases):3} cases, first sentence {tokens[0]}-{tokens[-1]} tokens")
    for problem in problems:
        print("PROBLEM:", problem)
    return not problems


def write(path, cases):
    text = "".join(json.dumps(case, ensure_ascii=False) + "\n" for case in cases)
    path.write_text(text, encoding="utf-8")
    print(f"wrote {len(cases)} cases to {path}")


if __name__ == "__main__":
    if sys.argv[1:] == ["--check"]:
        sys.exit(0 if check() else 1)
    write(CASES_PATH, built_cases())
