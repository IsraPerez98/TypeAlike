#!/usr/bin/env python3
"""Adds the `cell` group to terminal_agent.jsonl. The other cases of the set are written by hand.

    python3 -I terminal_agent_gen.py            writes terminal_agent.jsonl
    python3 -I terminal_agent_gen.py --check    checks terminal_agent.jsonl and prints each group

Each `cell` case is a copy of a case of the Herdr window with one block cursor. The look of its
screen read also finds 4 small marks of the sidebar, as Herdr draws them beside the cursor. An
earlier read of the same window found only the cursor, so the app knows the size of a cell of the
terminal before the session of the case starts. The case has a time, because the app notes the
focused app only with a clock. Run the set with --session-start first-key.
"""

import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
CASES_PATH = HERE / "terminal_agent.jsonl"

GROUP = "cell-"
APP_ID = "dev.herdr.app"
NOW = 1_795_100_400
MARKS = [[180, 74, 184, 84], [188, 74, 192, 84], [200, 74, 204, 84], [208, 74, 212, 84]]


def cell_case(case):
    screen = case["screen"]
    derived = dict(case)
    derived["id"] = GROUP + case["id"]
    derived["screen"] = {**screen, "cursor": MARKS + screen["cursor"]}
    derived["earlier_screens"] = [screen]
    derived["now"] = NOW
    return derived


def is_source(case):
    cursor = (case.get("screen") or {}).get("cursor")
    return case["app_id"] == APP_ID and cursor is not None and len(cursor) == 1


def read_hand_cases():
    cases = [json.loads(line) for line in CASES_PATH.read_text(encoding="utf-8").splitlines()]
    return [case for case in cases if not case["id"].startswith(GROUP)]


def built_cases():
    hand = read_hand_cases()
    return hand + [cell_case(case) for case in hand if is_source(case)]


def check():
    cases = [json.loads(line) for line in CASES_PATH.read_text(encoding="utf-8").splitlines()]
    problems = []
    if cases != built_cases():
        problems.append("the file does not match the generator, run it again")
    if len({case["id"] for case in cases}) != len(cases):
        problems.append("two cases have the same id")
    for case in cases:
        if not case["id"].startswith(GROUP):
            continue
        blocks = case["screen"]["cursor"]
        cells = [block for block in blocks if block not in MARKS]
        if len(cells) != 1 or case["earlier_screens"][0]["cursor"] != cells:
            problems.append(f"{case['id']}: the earlier look does not find only the cursor of the case")
    cell_cases = sum(case["id"].startswith(GROUP) for case in cases)
    print(f"{len(cases)} cases, {cell_cases} in the cell group")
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
