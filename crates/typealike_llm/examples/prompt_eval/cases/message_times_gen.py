#!/usr/bin/env python3
"""Builds message_times.jsonl: the bubble chats of conversation.jsonl and scrolled.jsonl, where
text recognition joins the time of a message to the end of its last line.

    python3 message_times_gen.py            writes message_times.jsonl
    python3 -I message_times_gen.py --check  checks message_times.jsonl and prints the stats of each group

Telegram and WhatsApp show the time of a message at the end of its bubble. When a small gap divides
the time from the message, the text recognition of macOS reads them as one line ("see you there
9:57"). It often reads the check marks of a sent or read message after the time as one or two
characters, as "9:41 PM V/". Each case of the source sets with a time at the end of a bubble row
gives these cases:

- joined: the same caret and next word, with the times joined to their lines. Use it to measure
  the harm of a change.
- end: the caret after the whole message, with the joined times as leaks. Use it to count the
  suggestions that copy a time of a message.
- joinedpm and endpm: the same cases on a 12-hour clock, with the half of the day joined to each
  time, as text recognition reads "9:41 PM" ("9:41PM"). The leaks are the times without the half of
  the day.
- joinedmark and endmark: the same cases on a 12-hour clock with a space before the half of the
  day ("9:41 PM"), and the check marks of a read message after each time of the writer, as text
  recognition reads them ("9:41 PM V/", "9:41 PM VV", "9:41 PM //"). The leaks are the times
  without the half of the day.
- hover: the chats with a header for each message (Slack, Teams and Discord), with each header in
  the form of Discord ("Owen Marsh — Today at 9:02 AM") and the time of the newest message in the
  left gutter of its row, as the app shows it under the pointer. That time is a line with only a
  time, so the column shows the times of its messages. Use it to measure the names of the headers.

Run the eval with --name "Sara Novak" --word-choice medium.
"""

import importlib.util
import json
import re
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
CASES_PATH = HERE / "message_times.jsonl"
SOURCES = [HERE / "conversation.jsonl", HERE / "scrolled.jsonl"]
SOURCE_SKIPPED_GROUPS = {"timed", "topcut", "quote", "ticked", "retimed"}
MESSAGE_TIME = re.compile(r"^(\d{1,2}:\d{2}(?:AM|PM)?)( ✓✓)?$")
CLOCK_TIME = re.compile(r"\d{1,2}:\d{2}")
SENT_MARKS = ("V", "/")
READ_MARKS = ("V/", "VV", "//", "W", "v/", "√√")
MARKS = "|".join(re.escape(mark) for mark in SENT_MARKS + READ_MARKS)
MARKED_TIME = re.compile(rf"^(\d{{1,2}}:\d{{2}}(?: [AP]M)?(?: (?:{MARKS}))?)$")
MARKED_TIME_AT_END = re.compile(rf" \d{{1,2}}:\d{{2}}(?: [AP]M)? (?:{MARKS})$")
END_SIGNS = " .!?"
MIN_ROW_OVERLAP = 8
MIN_COLUMN_LEFT = 400
HEADER = re.compile(r"^(\S+(?: \S+)?)(?:  | — Today at )(\d{1,2}:\d{2}(?: [AP]M)?)$")
HEADER_APPS = {"Slack", "Microsoft Teams", "Discord"}
GUTTER_GAP = 8
GUTTER_CHAR_PX = 7


def load_conversation_gen():
    spec = importlib.util.spec_from_file_location("conversation_gen", HERE / "conversation_gen.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


CASE_KEYS = load_conversation_gen().CASE_KEYS | {"earlier_screens", "screen_gap_seconds"}


def is_on_row(line, time_line):
    """Whether `line` is a message row left of `time_line` in the chat column, on the same row."""
    top = max(line["frame"][1], time_line["frame"][1])
    bottom = min(line["frame"][3], time_line["frame"][3])
    return (
        MIN_COLUMN_LEFT <= line["frame"][0]
        and line["frame"][2] <= time_line["frame"][0]
        and bottom - top >= MIN_ROW_OVERLAP
    )


def joined_screen(screen, time_pattern=MESSAGE_TIME):
    """Returns `screen` with each message time joined to the row that it ends, and the joined times.
    The first group of `time_pattern` is the part of a time line that text recognition joins."""
    times = [line for line in screen["lines"] if time_pattern.match(line["text"])]
    lines = [dict(line, frame=list(line["frame"])) for line in screen["lines"] if not time_pattern.match(line["text"])]
    joined_times = []
    for time_line in times:
        row = [line for line in lines if is_on_row(line, time_line)]
        if not row:
            lines.append(time_line)
            continue
        time_text = time_pattern.match(time_line["text"]).group(1)
        message = max(row, key=lambda line: line["frame"][2])
        message["text"] += " " + time_text
        message["frame"][2] = time_line["frame"][2]
        joined_times.append(time_text)
    return {**screen, "lines": lines}, joined_times


def twelve_hour_time(time_text):
    """Returns `time_text` on a 12-hour clock with the half of the day joined to it, as "9:41PM"."""
    hours, minutes = time_text.split(":")
    half = "AM" if int(hours) < 12 else "PM"
    return f"{(int(hours) - 1) % 12 + 1}:{minutes}{half}"


def twelve_hour_screen(screen):
    """Returns `screen` with each message time on a 12-hour clock."""
    lines = []
    for line in screen["lines"]:
        match = MESSAGE_TIME.match(line["text"])
        text = twelve_hour_time(match.group(1)) + (match.group(2) or "") if match else line["text"]
        lines.append(dict(line, text=text))
    return {**screen, "lines": lines}


def spaced_twelve_hour_time(time_text):
    """Returns `time_text` on a 12-hour clock with a space before the half of the day, as "9:41 PM"."""
    clock = twelve_hour_time(time_text)
    return f"{clock[:-2]} {clock[-2:]}"


def mark_of(time_text, marks):
    """Returns one of `marks` for the message at `time_text`, so that each read gives a message the
    same mark."""
    return marks[int(time_text[-2:]) % len(marks)]


def marked_screen(screen, clock, marks):
    """Returns `screen` with each message time in the form of `clock`, and one of `marks` after each
    time of the writer, as text recognition reads the check marks of a sent or read message."""
    lines = []
    for line in screen["lines"]:
        match = MESSAGE_TIME.match(line["text"])
        if not match:
            lines.append(line)
            continue
        text = clock(match.group(1))
        if match.group(2):
            text += " " + mark_of(match.group(1), marks)
        lines.append(dict(line, text=text))
    return {**screen, "lines": lines}


def marked_case(case):
    """Returns `case` with each message time of its reads on a 12-hour clock with a space before the
    half of the day, and the check marks of a read message after each time of the writer."""
    marked = {**case, "screen": marked_screen(case["screen"], spaced_twelve_hour_time, READ_MARKS)}
    if "earlier_screens" in case:
        marked["earlier_screens"] = [marked_screen(earlier, spaced_twelve_hour_time, READ_MARKS) for earlier in case["earlier_screens"]]
    return marked


def twelve_hour_case(case):
    """Returns `case` with each message time of its reads on a 12-hour clock."""
    twelve_hour = {**case, "screen": twelve_hour_screen(case["screen"])}
    if "earlier_screens" in case:
        twelve_hour["earlier_screens"] = [twelve_hour_screen(earlier) for earlier in case["earlier_screens"]]
    return twelve_hour


def joined_case(case, time_pattern):
    """Returns `case` with joined times in each of its reads, and the joined times of its last read."""
    screen, joined_times = joined_screen(case["screen"], time_pattern)
    joined = {**case, "screen": screen}
    if "earlier_screens" in case:
        joined["earlier_screens"] = [joined_screen(earlier, time_pattern)[0] for earlier in case["earlier_screens"]]
    return joined, joined_times


def hover_screen(screen):
    """Returns `screen` with each header in the form of Discord, and the time of the last header in
    the left gutter of the last message row above the field."""
    lines = []
    for line in screen["lines"]:
        match = HEADER.match(line["text"])
        text = f"{match.group(1)} — Today at {match.group(2)}" if match else line["text"]
        lines.append(dict(line, text=text))
    times = [HEADER.match(line["text"]).group(2) for line in screen["lines"] if HEADER.match(line["text"])]
    field = screen["field"]
    rows = [line for line in lines if line["frame"][0] >= field[0] and line["frame"][3] <= field[1] and not HEADER.match(line["text"])]
    if times and rows:
        row = max(rows, key=lambda line: line["frame"][1])
        right = row["frame"][0] - GUTTER_GAP
        top, bottom = row["frame"][1], row["frame"][3]
        lines.append({"text": times[-1], "frame": [right - len(times[-1]) * GUTTER_CHAR_PX, top, right, bottom]})
        lines.sort(key=lambda line: (line["frame"][1], line["frame"][0]))
    return {**screen, "lines": lines}


def hover_case(case):
    hover = {**case, "id": f"mt-hover-{case['id']}", "screen": hover_screen(case["screen"])}
    if "earlier_screens" in case:
        hover["earlier_screens"] = [hover_screen(earlier) for earlier in case["earlier_screens"]]
    return hover


def content_text(case, joined_times):
    """Returns the text of `case` that the writer and the messages give, without the joined times."""
    texts = [case["before"], case["next"]] + [line["text"] for line in case["screen"]["lines"]]
    text = "\n".join(texts) + "\n"
    for time_text in joined_times:
        text = text.replace(" " + time_text + "\n", "\n")
    return text


def cases_of(case, suffix="", time_pattern=MESSAGE_TIME):
    if not case["screen"]:
        return []
    joined, joined_times = joined_case(case, time_pattern)
    if not joined_times:
        return []
    content = content_text(joined, joined_times)
    clock_times = {CLOCK_TIME.match(time_text).group(0) for time_text in joined_times}
    leaks = sorted(time_text for time_text in clock_times if time_text not in content)
    end = {
        **joined,
        "id": f"mt-end{suffix}-{case['id']}",
        "before": (case["before"] + case["next"]).rstrip(END_SIGNS) + " ",
        "next": "",
        "leaks": leaks,
    }
    return [{**joined, "id": f"mt-joined{suffix}-{case['id']}"}, end]


def built_cases():
    sources = [json.loads(raw) for source in SOURCES for raw in source.read_text(encoding="utf-8").splitlines()]
    sources = [case for case in sources if case["id"].split("-")[1] not in SOURCE_SKIPPED_GROUPS]
    cases = [built for case in sources for built in cases_of(case)]
    with_screen = [case for case in sources if case["screen"]]
    twelve_hour = [built for case in with_screen for built in cases_of(twelve_hour_case(case), "pm")]
    hover = [hover_case(case) for case in with_screen if case["app"] in HEADER_APPS]
    marked = [built for case in with_screen for built in cases_of(marked_case(case), "mark", MARKED_TIME)]
    return cases + twelve_hour + hover + marked


def build():
    cases = built_cases()
    text = "".join(json.dumps(case, ensure_ascii=False) + "\n" for case in cases)
    CASES_PATH.write_text(text, encoding="utf-8")
    print(f"wrote {len(cases)} cases to {CASES_PATH.name}")


def lines_with_time_at_end(case):
    return sum(1 for line in case["screen"]["lines"] if re.search(r" \d{1,2}:\d{2}(AM|PM)?$", line["text"]) or MARKED_TIME_AT_END.search(line["text"]))


def check():
    problems = []
    cases = [json.loads(raw) for raw in CASES_PATH.read_text(encoding="utf-8").splitlines()]
    if cases != built_cases():
        problems.append(f"{CASES_PATH.name} differs from the source sets, run message_times_gen.py")
    ids = [case["id"] for case in cases]
    if len(ids) != len(set(ids)):
        problems.append("duplicate ids")
    groups = {}
    for case in cases:
        unknown = set(case) - CASE_KEYS
        if unknown:
            problems.append(f"{case['id']}: unknown keys {sorted(unknown)}")
        groups.setdefault(case["id"].split("-")[1], []).append(case)
    for case in groups.get("end", []) + groups.get("endpm", []) + groups.get("endmark", []):
        if not case["leaks"]:
            problems.append(f"{case['id']}: no leaks")
        if any(leak in case["before"] for leak in case["leaks"]):
            problems.append(f"{case['id']}: a leak is in the text before the caret")
    print(f"{len(cases)} cases")
    for group, group_cases in groups.items():
        apps = sorted({case["app"] for case in group_cases})
        joined = sum(lines_with_time_at_end(case) for case in group_cases)
        leaks = sum(len(case.get("leaks", [])) for case in group_cases)
        print(f"{group:7} {len(group_cases):3} cases, apps {apps}, lines with a time at the end {joined}, leaks {leaks}")
    for problem in problems:
        print("PROBLEM:", problem)
    return not problems


if __name__ == "__main__":
    if sys.argv[1:] == ["--check"]:
        sys.exit(0 if check() else 1)
    build()
