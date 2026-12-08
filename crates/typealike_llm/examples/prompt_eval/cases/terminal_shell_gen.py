#!/usr/bin/env python3
"""Builds terminal_shell.jsonl: prompt_eval cases at the prompt of a shell in a terminal that gives
no caret and no text (Ghostty), where the next word is a name that an earlier command showed.

    python3 terminal_shell_gen.py            writes terminal_shell.jsonl
    python3 -I terminal_shell_gen.py --check  checks terminal_shell.jsonl and prints each group

Each case is a shell session on the screen: earlier commands and their output, then an `ls` or
`cat` that shows the names, then the input line. The writer typed a command and the first letters
of a name, or only the command, and the next word is the rest of that name. The screen read comes
before the terminal shows the typed key, so the input line shows only the prompt.

The prompt styles: `two` (a prompt of two lines, as pure, starship and powerlevel10k draw it, with
`❯` on the input line), `zsh` (the default prompt of zsh on macOS), `robby` (the robbyrussell theme
of oh-my-zsh) and `bash`. Ghostty draws a bar cursor at a shell prompt with its shell integration,
and a look at the pixels finds no block, so the `two` and `zsh` cases have no cursor. The `robby`
and `bash` cases have the block cursor of a terminal without shell integration.

The groups (the start of each id):

- `name`: each of 6 scenarios in each of the 4 prompt styles. No earlier row shows a part of the
  typed text.
- `long`: 4 scenarios of `name` with a prompt of two lines, after the end of a session of a coding
  agent and a commit, so that the screen holds about 30 rows, as a real terminal does.
- `repeat`: prompts of two lines without a cursor, where an earlier input row shows a command that
  is a part of the typed text, such as `❯ cd src` before `cd src/ho`. The eval answers the read at
  the first key, so these cases do not show a read that answers after a later key.

Each case has the same made-up earlier writing of the terminal: prompts to a coding agent and
shell commands. No text of it holds a next word. Run the set with --session-start first-key.
"""

import json
import sys
from datetime import datetime, timezone
from pathlib import Path

HERE = Path(__file__).resolve().parent
CASES_PATH = HERE / "terminal_shell.jsonl"

APP = "Ghostty"
APP_ID = "com.mitchellh.ghostty"
FIELD = [0, 0, 1200, 800]
LEFT = 10
FIRST_TOP = 20
ROW_HEIGHT = 22
LINE_HEIGHT = 18
CELL_WIDTH = 9
HOME = "~"
PROJECT = "~/code/shop-api"
NOW = datetime(2026, 11, 20, 15, 0, tzinfo=timezone.utc)
DAY_SECONDS = 86_400

HISTORY = [
    ("can you check why the coupon tests fail on CI and fix them", 9),
    ("git push origin fix/coupon-rounding", 9),
    ("yes, open a pull request to main and ask Marta to review it", 8),
    ("docker compose up -d db", 6),
    ("staging web", 5),
    ("please add a retry with exponential backoff to the payments client", 3),
    ("npm run test -- --watch", 2),
    ("great, now deploy it to staging", 1),
]

ROOT_LISTING = ["README.md  docker  frontend  package.json  scripts  src  tsconfig.json"]
HOME_LISTING = ["Desktop  Documents  Downloads  Music  Pictures  code  notes.txt"]

# Each scenario: the cwd when it starts, the steps (command, output lines, cwd after), the typed
# text and the next text. The last step shows the name that the next text completes.
SCENARIOS = {
    "cd-start": (PROJECT, [
        ("git pull", ["Already up to date."], PROJECT),
        ("ls", ROOT_LISTING, PROJECT),
    ], "cd fr", "ontend"),
    "cd-only-folder": ("~/Downloads/acme-audit", [
        ("open invoice-2026-11.pdf", [], "~/Downloads/acme-audit"),
        ("ls", ["invoice-2026-11.pdf  notes.txt  report-q3.xlsx  screenshots"], "~/Downloads/acme-audit"),
    ], "cd ", "screenshots"),
    "rm-start": ("~/code/shop-api/log", [
        ("du -sh *", ["4.0K    app.log", "12K     error.log", "1.2G    old-dump-2026-10.sql", "8.0K    worker.log"],
         "~/code/shop-api/log"),
        ("ls", ["app.log  error.log  old-dump-2026-10.sql  worker.log"], "~/code/shop-api/log"),
    ], "rm ol", "d-dump-2026-10.sql"),
    "cat-start": ("~/code/tally", [
        ("git tag --sort=-v:refname | head -3", ["v0.4.2", "v0.4.1", "v0.4.0"], "~/code/tally"),
        ("ls", ["CHANGELOG.md  Cargo.lock  Cargo.toml  LICENSE  README.md  src"], "~/code/tally"),
    ], "cat CH", "ANGELOG.md"),
    "cd-subfolder": (PROJECT, [
        ("git status --short", [" M src/routes/orders.tsx"], PROJECT),
        ("ls src", ["api  components  hooks  main.tsx  routes"], PROJECT),
    ], "cd src/ro", "utes"),
    "vim-subfolder": ("~/code/billing", [
        ("bundle exec rails db:migrate:status | tail -2", ["   up     20261114093012  Add refunds", "   up     20261118151744  Add coupons"],
         "~/code/billing"),
        ("ls config", ["application.rb  database.yml  puma.rb  routes.rb  storage.yml"], "~/code/billing"),
    ], "vim config/pu", "ma.rb"),
}

REPEATS = {
    "cd-again": (PROJECT, [
        ("cd frontend", [], PROJECT + "/frontend"),
        ("ls", ["index.html  node_modules  package.json  public  src  vite.config.ts"], PROJECT + "/frontend"),
        ("cd ..", [], PROJECT),
        ("ls", ROOT_LISTING, PROJECT),
    ], "cd frontend/pu", "blic"),
    "cd-deeper": (PROJECT, [
        ("cd src", [], PROJECT + "/src"),
        ("ls", ["api  components  hooks  main.tsx  routes"], PROJECT + "/src"),
        ("cd ..", [], PROJECT),
        ("git log --oneline -2", ["3f2a1c9 round coupon totals", "9b1e004 add refund endpoint"], PROJECT),
    ], "cd src/ho", "oks"),
    "ls-again": (PROJECT, [
        ("ls", ROOT_LISTING, PROJECT),
        ("cat package.json | head -4", ["{", "  \"name\": \"shop-api\",", "  \"private\": true,", "  \"scripts\": {"], PROJECT),
    ], "ls -la sc", "ripts"),
    "cd-home": (PROJECT, [
        ("cd", [], HOME),
        ("ls", HOME_LISTING, HOME),
    ], "cd co", "de"),
}

# The end of a session of a coding agent and a commit before the steps of a `long` case, so that
# its screen holds about 30 rows, as a real terminal does.
AGENT_SESSION = [
    ("claude", [
        "> fix the flaky checkout spec",
        "● I will look at the checkout spec first.",
        "● Read(spec/checkout_spec.rb)",
        "  ⎿  Read 84 lines",
        "● The spec waits with sleep(2) before it checks the total.",
        "● Update(spec/checkout_spec.rb)",
        "  ⎿  Updated spec/checkout_spec.rb with 1 addition and 1 removal",
        "● Bash(bundle exec rspec spec/checkout_spec.rb)",
        "  ⎿  12 examples, 0 failures",
        "● The spec now waits for the total, not for a fixed time.",
        "> /exit",
        "Total cost: $0.42",
        "Total duration (API): 1m 12s",
    ], None),
    ("git status --short", [" M spec/checkout_spec.rb"], None),
    ("git commit -am \"wait for the checkout total\"",
     ["[main 4b7e2d1] wait for the checkout total", " 1 file changed, 1 insertion(+), 1 deletion(-)"], None),
]
LONG_SCENARIOS = ("cd-start", "rm-start", "cat-start", "cd-subfolder")

STYLES = ("two", "zsh", "robby", "bash")
STYLES_WITH_BLOCK_CURSOR = ("robby", "bash")


def base_name(path):
    return "~" if path == HOME else path.rsplit("/", 1)[-1]


def prompt_rows(style, cwd, command):
    """Returns the rows of one prompt with `command` typed on its input line."""
    rows = {
        "two": [f"{cwd} main", f"❯ {command}"],
        "zsh": [f"owen@mini {base_name(cwd)} % {command}"],
        "robby": [f"➜  {base_name(cwd)} git:(main) {command}"],
        "bash": [f"owen@mini:{cwd}$ {command}"],
    }[style]
    return [row.rstrip() for row in rows]


def frame_of(text, row):
    top = FIRST_TOP + row * ROW_HEIGHT
    return [LEFT, top, LEFT + CELL_WIDTH * len(text), top + LINE_HEIGHT]


def screen_of(style, cwd, steps):
    texts = []
    for command, output, cwd_after in steps:
        texts += prompt_rows(style, cwd, command)
        texts += output
        cwd = cwd_after
    texts += prompt_rows(style, cwd, "")
    lines = [{"text": text, "frame": frame_of(text, row)} for row, text in enumerate(texts)]
    input_row = len(texts) - 1
    cursor = []
    if style in STYLES_WITH_BLOCK_CURSOR:
        left = LEFT + CELL_WIDTH * (len(texts[-1]) + 1)
        top = FIRST_TOP + input_row * ROW_HEIGHT
        cursor = [[left, top, left + CELL_WIDTH, top + LINE_HEIGHT]]
    return {"field": FIELD, "caret": None, "lines": lines, "cursor": cursor}, cwd


def history():
    return [
        {"text": text, "app_id": APP_ID, "domain": None,
         "written_at": int(NOW.timestamp()) - days * DAY_SECONDS}
        for text, days in HISTORY
    ]


def after_agent_session(scenario):
    """Returns `scenario` with the session of a coding agent and a commit in its folder before it."""
    start, steps, before, following = scenario
    prefix = [(command, output, start) for command, output, _ in AGENT_SESSION]
    return start, prefix + steps, before, following


def case(case_id, style, scenario):
    start, steps, before, following = scenario
    screen, cwd = screen_of(style, start, steps)
    return {
        "id": case_id,
        "app": APP,
        "app_id": APP_ID,
        "window_title": cwd,
        "domain": None,
        "before": before,
        "after": "",
        "clipboard": None,
        "screen": screen,
        "has_unreadable_text": True,
        "shows_text_only_on_screen": True,
        "now": int(NOW.timestamp()),
        "history": history(),
        "next": following,
    }


def built_cases():
    named = [case(f"name-{style}-{name}", style, scenario)
             for name, scenario in SCENARIOS.items() for style in STYLES]
    repeated = [case(f"repeat-{name}", "two", scenario) for name, scenario in REPEATS.items()]
    long_screens = [case(f"long-two-{name}", "two", after_agent_session(SCENARIOS[name]))
                    for name in LONG_SCENARIOS]
    return named + repeated + long_screens


def target_name(case):
    typed_start = case["before"].rsplit(" ", 1)[-1].rsplit("/", 1)[-1]
    return typed_start + case["next"]


def shows_typed_text(line, typed):
    """The match of `FieldContent::shows_typed_text` in `screen.rs`."""
    words = strip_signs(line)
    return bool(words) and words in " ".join(typed.split())


def strip_signs(text):
    start = 0
    while start < len(text) and not text[start].isalnum():
        start += 1
    return text[start:].rstrip()


def check():
    cases = [json.loads(line) for line in CASES_PATH.read_text(encoding="utf-8").splitlines()]
    problems = []
    if [case["id"] for case in cases] != [case["id"] for case in built_cases()]:
        problems.append("the file does not match the generator, run it again")
    if len({case["id"] for case in cases}) != len(cases):
        problems.append("two cases have the same id")
    for case in cases:
        lines = [line["text"] for line in case["screen"]["lines"]]
        name = target_name(case)
        if not any(name in line for line in lines):
            problems.append(f"{case['id']}: no screen line shows {name!r}")
        if any(name.lower() in entry["text"].lower() for entry in case["history"]):
            problems.append(f"{case['id']}: the earlier writing holds {name!r}")
        older_rows = [line for line in lines[:-1] if shows_typed_text(line, case["before"])]
        if case["id"].startswith("repeat-") and not older_rows:
            problems.append(f"{case['id']}: no earlier row shows a part of the typed text")
        if case["id"].startswith(("name-", "long-")) and older_rows:
            problems.append(f"{case['id']}: earlier rows show a part of the typed text: {older_rows}")
    groups = {}
    for case in cases:
        groups.setdefault(case["id"].split("-")[0], []).append(case)
    print(f"{len(cases)} cases")
    for group, group_cases in groups.items():
        rows = sorted(len(case["screen"]["lines"]) for case in group_cases)
        cursors = sum(bool(case["screen"]["cursor"]) for case in group_cases)
        print(f"{group:7} {len(group_cases):3} cases, {cursors} with a cursor, rows {rows[0]}-{rows[-1]}")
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
