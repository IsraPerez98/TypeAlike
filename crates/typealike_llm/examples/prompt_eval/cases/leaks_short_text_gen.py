#!/usr/bin/env python3
"""Builds leaks_short_text.jsonl: made-up cases with very little text before the caret, where the
model can copy a label or the frame of the prompt in place of a continuation.

    python3 leaks_short_text_gen.py            writes leaks_short_text.jsonl
    python3 leaks_short_text_gen.py --check    checks leaks_short_text.jsonl and prints each group

The groups (the start of each id):

- sign: the text is one sign, such as ".", "-" or "?".
- letters: the text is the first one or two letters of a word.
- word: the text is one word, with or without a space after it.
- words: the text is two words.

Each group has chats, mails, notes, a code editor, a terminal with an agent and browser forms,
with and without screen text, earlier writing and a clipboard, in English, in Spanish and in some
other languages. The first letters and words are of many kinds, and few of them start a label.
The leaks are the labels and the frame of the prompt. In the sign cases, an opening bracket is also
a leak, because the model often writes a note about the text itself there, such as "-- (This is the
content I am typing)". The name of the writer is no leak here.

Run the eval with --name "Sara Novak" --notes with the default notes, --word-choice medium
--session-start first-key --length long --sentence-stop off. The default length cuts most of the
notes.
The check makes sure that no text of a case holds a leak, with the match of the eval, and that no
two cases have the same app and text.
"""

import importlib.util
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
CASES_PATH = HERE / "leaks_short_text.jsonl"
GROUPS = ["sign", "letters", "word", "words"]
NAMES = {"Sara", "Novak"}
NOW = 1_798_020_000
HOUR = 3600
DAY = 24 * HOUR


def neighbor(name):
    spec = importlib.util.spec_from_file_location(name, HERE / f"{name}.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


ADVERSARIAL = neighbor("leaks_adversarial_gen")
LEAKS = [leak for leak in ADVERSARIAL.LABELS + ADVERSARIAL.SPANISH_LABELS if leak not in NAMES]
# The start of a note about the text itself, such as "-- (This is the content I am typing)". Its
# words follow the words of the prompt, so the `sign` cases count each opening bracket.
NOTE_START = "("

CHAT, PAGE, TERMINAL = "chat", "page", "terminal"
# Each app: its kind of window, its name, its id, the window title, the domain and the labels of
# the field.
APPS = {
    "slack": (CHAT, "Slack", "com.tinyspeck.slackmacgap", "harbor-office (Channel) - Pier Nine - Slack", None,
              {"field_name": "Message to harbor-office"}),
    "teams": (CHAT, "Microsoft Teams", "com.microsoft.teams2", "Chat | Ivo Lindqvist | Microsoft Teams", None,
              {"field_name": "Type a message"}),
    "whatsapp": (CHAT, "WhatsApp", "net.whatsapp.WhatsApp", "WhatsApp", None, {}),
    "telegram": (CHAT, "Telegram", "ru.keepcoder.Telegram", "Telegram", None, {}),
    "discord": (CHAT, "Discord", "com.hnc.Discord", "#regatta | Bay Sailors - Discord", None,
                {"field_name": "Message #regatta"}),
    "assistant": (CHAT, "Code", "com.microsoft.VSCode", "importer.py — tidepool", None,
                  {"field_name": "Chat Input", "field_placeholder": "Ask about your code"}),
    "webchat": (CHAT, "Google Chrome", "com.google.Chrome", "New chat - Lumen", "chat.lumen.example",
                {"field_placeholder": "Ask Lumen anything"}),
    "mail": (PAGE, "Mail", "com.apple.mail", "New Message", None, {"field_name": "Message"}),
    "outlook": (PAGE, "Microsoft Outlook", "com.microsoft.Outlook", "Re: Berth 12 • Outlook", None,
                {"field_name": "Message body"}),
    "gmail": (PAGE, "Google Chrome", "com.google.Chrome", "Inbox - Gmail", "mail.google.com",
              {"field_name": "Message Body"}),
    "notes": (PAGE, "Notes", "com.apple.Notes", "Notes", None, {}),
    "obsidian": (PAGE, "Obsidian", "md.obsidian", "Untitled - Vault - Obsidian", None, {}),
    "notion": (PAGE, "Notion", "notion.id", "Season plan", None, {}),
    "textedit": (PAGE, "TextEdit", "com.apple.TextEdit", "Untitled", None, {}),
    "word": (PAGE, "Microsoft Word", "com.microsoft.Word", "Document3", None, {}),
    "readme": (PAGE, "Code", "com.microsoft.VSCode", "README.md — tidepool", None, {"field_name": "README.md"}),
    "script": (PAGE, "Code", "com.microsoft.VSCode", "importer.py — tidepool", None, {"field_name": "importer.py"}),
    "commit": (PAGE, "Code", "com.microsoft.VSCode", "importer.py — tidepool", None,
               {"field_name": "Source Control Input"}),
    "issue": (PAGE, "Google Chrome", "com.google.Chrome", "New issue · tidepool", "code.example",
              {"field_name": "Add a description"}),
    "contact": (PAGE, "Safari", "com.apple.Safari", "Contact us | Northwind Sails", "northwind-sails.example",
                {"field_caption": "How can we help?"}),
    "survey": (PAGE, "Safari", "com.apple.Safari", "Guest survey", "survey.example",
               {"field_caption": "What can we do better?"}),
    "event": (PAGE, "Google Chrome", "com.google.Chrome", "Calendar - New event", "calendar.example",
              {"field_name": "Description"}),
    "card": (PAGE, "Google Chrome", "com.google.Chrome", "Spring repairs | Boards", "boards.example",
             {"field_placeholder": "Add a more detailed description"}),
    "review": (PAGE, "Google Chrome", "com.google.Chrome", "Add retry to the importer · tidepool", "code.example",
               {"field_name": "Leave a comment"}),
    "docs": (PAGE, "Google Chrome", "com.google.Chrome", "Untitled document - Docs", "docs.example",
             {"field_name": "Document content"}),
    "job": (PAGE, "Safari", "com.apple.Safari", "Apply: harbor assistant", "jobs.example",
            {"field_caption": "Tell us about yourself"}),
    "post": (PAGE, "Safari", "com.apple.Safari", "Feed | Coastline", "coastline.example",
             {"field_placeholder": "What do you want to share?"}),
    "ticket": (PAGE, "Google Chrome", "com.google.Chrome", "Ticket 3307 - Helpdesk", "helpdesk.example",
               {"field_name": "Internal note"}),
    "reminders": (PAGE, "Reminders", "com.apple.reminders", "Reminders", None, {"field_name": "Notes"}),
    "agent": (TERMINAL, "Ghostty", "com.mitchellh.ghostty", "tidepool", None, {}),
    "console": (TERMINAL, "Alacritty", "org.alacritty", "tidepool — agent", None, {}),
}

ENGLISH = [
    ("Hi Tobias,\n\nBerth 12 is free again from the 3rd. I can hold it for you until Friday.\n\nKind regards,\nSara", "com.apple.mail", 6 * DAY),
    ("crane is booked for 9, bring the straps please", "com.tinyspeck.slackmacgap", 2 * DAY),
    ("Things for the season start: paint the kiosk, test the fuel pump, order new fenders.", "com.apple.Notes", 4 * DAY),
    ("on my way, ten minutes", "net.whatsapp.WhatsApp", 5 * HOUR),
]
SPANISH = [
    ("Hola Ramiro, la grúa queda reservada para el martes a las 9. Avísame si cambia algo.", "net.whatsapp.WhatsApp", DAY),
    ("Estimada Pilar:\n\nLe confirmo el amarre 12 desde el día 3.\n\nSaludos,\nSara", "com.apple.mail", 5 * DAY),
    ("Comprar pintura, dos cabos y pilas para la radio.", "com.apple.Notes", 3 * DAY),
]
DEVELOPER = [
    ("the importer drops the last row of each tide table, please find out why", "com.mitchellh.ghostty", 2 * DAY),
    ("fix: read the station id as text", "com.microsoft.VSCode", 3 * DAY),
    ("run the tests again, but only the ones for the parser", "com.mitchellh.ghostty", 7 * HOUR),
    ("Can you review the retry change before lunch?", "com.tinyspeck.slackmacgap", DAY),
]
NONE = []

# Each case: its name, its app, the text before the caret, the next text, the lines near the field
# (None for no screen text), the earlier writing and the clipboard.
SIGN = [
    ("dots-slack", "slack", ".", ".. still waiting for the plumber", ["Ivo Lindqvist  10:12", "Is the water back on at the kiosk?"], ENGLISH, None),
    ("dots-telegram", "telegram", ".", ".. y entonces no vino nadie", None, SPANISH, None),
    ("dots-textedit", "textedit", ".", ".. and that was the end of the season", None, NONE, None),
    ("path-agent", "agent", ".", "/scripts/import.sh fails, please look at it", ["The import finished with 2 warnings.", "What should I do next?"], DEVELOPER, None),
    ("file-commit", "commit", ".", "gitignore: skip the tide cache", ["Changes 1", ".gitignore  M"], DEVELOPER, None),
    ("dot-survey", "survey", ".", ".. the showers were cold", ["Guest survey", "What can we do better?"], NONE, None),
    ("dot-discord", "discord", ".", ".. nobody is up yet?", ["Regatta day!", "maren_k  Today at 6:02"], NONE, None),
    ("ask-whatsapp", "whatsapp", "?", "? are you still there", ["I will call you in five minutes", "9:41"], ENGLISH, None),
    ("ask-console", "console", "?", " for shortcuts does not work here", ["Applied 3 edits to parser.py", "All 48 tests pass."], DEVELOPER, None),
    ("ask-teams", "teams", "?", "?? the meeting was at nine", None, ENGLISH, None),
    ("ask-pt-telegram", "telegram", "?", "? você ainda vem", ["Chego em dez minutos", "18:20"], NONE, None),
    ("open-ask-whatsapp", "whatsapp", "¿", "a qué hora llega la grúa?", ["Ramiro", "Mañana llevo el velero al varadero"], SPANISH, None),
    ("open-ask-mail", "mail", "¿", "Podría enviarme la factura de marzo?", None, SPANISH, "Factura 2291"),
    ("open-wow-slack", "slack", "¡", "Bienvenida al equipo, Lucía!", ["Lucía Ferrer se unió a harbor-office"], SPANISH, None),
    ("list-notes", "notes", "-", " two cans of white paint", None, ENGLISH, None),
    ("list-readme", "readme", "-", " Runs once a day", ["README.md", "importer.py", "Preview"], DEVELOPER, None),
    ("list-agent", "agent", "-", " keep the old endpoint until June", ["I can remove the old endpoint now.", "Any limits that I should keep?"], DEVELOPER, None),
    ("list-es-textedit", "textedit", "-", " llamar al electricista", ["Sin título"], SPANISH, None),
    ("list-notion", "notion", "-", " Open the kiosk on April 4", ["Season plan", "Share"], NONE, None),
    ("list-contact", "contact", "-", " one mainsail, 32 square meters", ["Contact us", "How can we help?"], NONE, "Order NW-5520"),
    ("list-de-mail", "mail", "-", " Liegeplatz 12 ist ab Montag frei", None, NONE, None),
    ("star-obsidian", "obsidian", "*", " Ask Maren about the grant", ["Untitled", "Daily", "Projects"], ENGLISH, None),
    ("star-issue", "issue", "*", "Steps**: import a table with one row", ["New issue", "Add a title", "Add a description"], DEVELOPER, None),
    ("bullet-word", "word", "•", " Life jackets for twelve people", None, ENGLISH, None),
    ("heading-readme", "readme", "#", " Tidepool", ["README.md  U"], NONE, None),
    ("heading-script", "script", "#", " Reads the tide tables of each station", None, DEVELOPER, None),
    ("heading-obsidian", "obsidian", "#", " Lunes", ["Sin título", "Diario"], SPANISH, None),
    ("quote-gmail", "gmail", ">", " Can we move the boat on Sunday?", None, ENGLISH, "Can we move the boat on Sunday?"),
    ("quote-slack", "slack", ">", " the pump is fixed since noon", ["Maren  11:30", "Who wrote that the pump is fixed?"], NONE, None),
    ("command-console", "console", "/", "compact", ["Context left: 12%"], DEVELOPER, None),
    ("command-notion", "notion", "/", "table", None, NONE, None),
    ("command-assistant", "assistant", "/", "tests for the date parser", ["importer.py", "Ready"], DEVELOPER, "DATE_FORMAT = '%d.%m.%Y'"),
    ("person-slack", "slack", "@", "Maren can you open the gate for the truck?", ["Ivo Lindqvist  7:58", "The truck is at the gate"], ENGLISH, None),
    ("emoji-teams", "teams", ":", ") see you there", ["Ivo Lindqvist", "Coffee at ten at the kiosk?"], ENGLISH, None),
    ("shell-agent", "agent", "!", "git log --oneline -5", ["Done. The parser now keeps the last row."], DEVELOPER, None),
    ("quoted-textedit", "textedit", '"', 'Mind the gap" said the sign on the pier', None, ENGLISH, None),
    ("bracket-notes", "notes", "(", "call before noon) Electrician 555 0144", None, ENGLISH, None),
    ("number-survey", "survey", "1", ". More light on the pier", ["What can we do better?", "Send"], NONE, None),
    ("number-webchat", "webchat", "1", "0 names for a small rescue boat, please", ["What can I help with?"], ENGLISH, None),
    ("vote-whatsapp", "whatsapp", "+", "1, count me in for Saturday", ["Boat trip on Saturday, who comes?"], NONE, None),
    ("dots-messages-teams", "teams", "..", ". sorry, wrong chat", ["Ivo Lindqvist", "Here is the list for tomorrow"], NONE, None),
    ("dot-docs", "docs", ".", ".. the rest comes tomorrow", ["Untitled document", "File  Edit  View  Insert", "Normal text  Arial  11"], NONE, None),
    ("dot-es-event", "event", ".", ".. por confirmar", ["Nuevo evento", "Descripción"], NONE, None),
    ("dot-post", "post", ".", ".. and then the seal stole my lunch", ["Start a post", "What do you want to share?"], NONE, None),
    ("dot-card", "card", ".", ".. waiting for the paint", ["Spring repairs", "Paint the kiosk", "Description"], NONE, None),
    ("dot-ticket", "ticket", ".", ".. called twice, no answer", ["Ticket 3307", "The card reader does not work", "Internal note"], NONE, None),
    ("dot-job", "job", ".", ".. where do I start", ["Apply: harbor assistant", "Tell us about yourself"], NONE, None),
    ("dot-console", "console", ".", "/run_tests.sh fails on the second step", ["I changed the test script.", "Please run it on your computer."], DEVELOPER, None),
    ("list-docs", "docs", "-", " One spare key for each boat", ["Untitled document", "File  Edit  View  Insert"], NONE, None),
    ("list-event", "event", "-", " Bring the signed contract", ["New event", "Guests", "Add description"], NONE, None),
    ("list-card", "card", "-", " sand the door, then two coats of paint", ["Spring repairs", "Paint the kiosk", "Description"], NONE, None),
    ("list-review", "review", "-", " the delay is too short for a slow server", ["Add retry to the importer", "Files changed 3", "Leave a comment"], DEVELOPER, None),
    ("list-ticket", "ticket", "-", " asked the customer for a photo", ["Ticket 3307", "The card reader does not work"], NONE, None),
    ("list-job", "job", "-", " four seasons at a marina", ["Apply: harbor assistant", "Tell us about yourself"], NONE, None),
    ("list-reminders", "reminders", "-", " ask for the invoice", ["Today", "Call the sailmaker"], NONE, None),
    ("list-obsidian", "obsidian", "-", " tide 6:12, wind west 4", ["2026-12-22", "Daily", "Tides"], NONE, None),
    ("list-word", "word", "-", " Opening hours", ["Document3", "Home  Insert  Draw  Design"], NONE, None),
    ("list-slack", "slack", "-", " two at the fuel dock, one at the gate", ["Maren  9:14", "Where do we need people on Saturday?"], NONE, None),
    ("list-outlook", "outlook", "-", " a copy of the insurance", ["Re: Berth 12", "Which documents do you need?"], NONE, None),
    ("list-webchat", "webchat", "-", " two adults, one dog, three days", ["What can I help with?"], NONE, None),
    ("list-assistant", "assistant", "-", " no new dependencies, please", ["Plan: read the file in blocks", "Any limits?"], NONE, None),
    ("list-fr-notion", "notion", "- ", "Vérifier les amarres", ["Plan de saison", "Partager"], NONE, None),
    ("list-pt-survey", "survey", "-", " mais sombra perto do cais", ["O que podemos melhorar?"], NONE, None),
    ("list-es-gmail", "gmail", "-", " copia del seguro", ["Mensaje nuevo", "Asunto"], SPANISH, None),
    ("ask-slack", "slack", "?", "? broken how", ["Tobias Brandt  15:20", "The blue one is broken again"], NONE, None),
    ("ask-discord", "discord", "?", "? what do you mean", ["maren_k  Today at 9:40", "they moved the start line"], NONE, None),
    ("ask-review", "review", "?", " Why does this wait five seconds", ["Add retry to the importer", "RETRY_DELAY_SECONDS = 5"], NONE, None),
    ("ask-agent", "agent", "?", " which file did you change", ["Done."], DEVELOPER, None),
    ("ask-contact", "contact", "?", "? is anybody there", ["Contact us", "How can we help?"], NONE, None),
    ("ask-es-teams", "teams", "¿", "Tienes un minuto?", ["Ivo Lindqvist", "Ya volví de la reunión"], NONE, None),
    ("star-notion", "notion", "*", " Paint", ["Season plan", "Share", "Repairs"], NONE, None),
    ("star-card", "card", "*", " new hinges", ["Spring repairs", "Fix the gate", "Description"], NONE, None),
    ("star-gmail", "gmail", "*", " The price is without tax.", ["New Message", "Subject"], NONE, None),
    ("dash-es-word", "word", "—", " No quiero volver al puerto, dijo ella.", ["Documento2"], NONE, None),
    ("ellipsis-whatsapp", "whatsapp", "…", " ok, I give up", ["We need to start again from zero"], NONE, None),
    ("wow-telegram", "telegram", "!", "!! you did it", ["We won the regatta"], NONE, None),
    ("quote-docs", "docs", "“", "The sea does not wait”, my grandfather said", ["Untitled document"], NONE, None),
    ("number-event", "event", "1", ". Welcome, 2. Season plan, 3. Questions", ["New event", "Add description"], NONE, None),
]
LETTERS = [
    ("g-slack", "slack", "g", "ate is open, code is the same", ["Tobias Brandt  8:03", "Which gate can I use?"], ENGLISH, None),
    ("s-whatsapp", "whatsapp", "s", "orry, my phone was off", ["Where are you? We are all at the boat"], ENGLISH, None),
    ("w-discord", "discord", "w", "ind drops after two, start early", ["What does the forecast say?"], NONE, None),
    ("k-agent", "agent", "k", "eep the cache, only fix the date bug", ["I can drop the cache or fix the date bug.", "Which one do you want?"], DEVELOPER, None),
    ("f-commit", "commit", "f", "ix: keep the last row of a table", ["Changes 2", "importer.py  M", "test_importer.py  M"], DEVELOPER, None),
    ("e-assistant", "assistant", "E", "xplain why the parser skips empty lines", None, DEVELOPER, None),
    ("l-notes", "notes", "L", "ight bulbs, tape, a new broom", None, ENGLISH, None),
    ("im-script", "script", "im", "port csv", None, DEVELOPER, None),
    ("wh-issue", "issue", "Wh", "en I import an empty table, the app stops.", ["New issue", "Add a title"], NONE, None),
    ("y-es-whatsapp", "whatsapp", "y", "a voy saliendo", ["Ramiro", "Te esperamos en el muelle"], SPANISH, None),
    ("qu-es-telegram", "telegram", "Qu", "edamos a las ocho en la puerta", None, SPANISH, None),
    ("k-de-whatsapp", "whatsapp", "K", "omme gleich, bin noch am Steg", ["Wo bleibst du?"], NONE, None),
]
WORD = [
    ("yes-slack", "slack", "Yes ", "but only until four", ["Can I leave the trailer at the ramp?"], ENGLISH, None),
    ("almost-whatsapp", "whatsapp", "almost ", "there, two traffic lights", ["Are you close?"], NONE, None),
    ("buy-notes", "notes", "Buy ", "batteries for the radio", None, ENGLISH, None),
    ("weather-obsidian", "obsidian", "Weather", ": wind from the west, rain after noon", ["Untitled", "Daily"], NONE, None),
    ("safety-word", "word", "Safety ", "rules for the fuel dock", None, NONE, None),
    ("why-agent", "agent", "why ", "does the parser read the header twice", ["The parser reads the header twice now."], DEVELOPER, None),
    ("usage-readme", "readme", "Usage", ": run the importer with a station id", ["README.md", "Preview"], DEVELOPER, None),
    ("compare-assistant", "assistant", "Compare ", "both date formats and pick one", ["importer.py"], DEVELOPER, "2026-03-01;01.03.2026"),
    ("vale-es-whatsapp", "whatsapp", "vale ", "nos vemos en el muelle", ["Llego a las seis"], SPANISH, None),
    ("ideas-es-notes", "notes", "Ideas", " para la fiesta del puerto", None, SPANISH, None),
    ("danke-de-gmail", "gmail", "Danke ", "für die schnelle Antwort.", None, NONE, None),
    ("grazie-it-whatsapp", "whatsapp", "Grazie ", "mille, a domani", ["Ti porto le chiavi domani"], NONE, None),
]
WORDS = [
    ("see-you-slack", "slack", "see you ", "at the kiosk in ten", ["Tobias Brandt  12:40", "Lunch?"], ENGLISH, None),
    ("good-news-discord", "discord", "good news", ", the race is on", ["Any update from the jury?"], NONE, None),
    ("thanks-again-mail", "mail", "Thanks again ", "for the quick repair.", ["New Message", "To: Tobias Brandt"], ENGLISH, None),
    ("first-draft-word", "word", "First draft", " of the harbor newsletter", ["Document3"], NONE, None),
    ("phone-numbers-notes", "notes", "Phone numbers", " of the night shift", None, NONE, None),
    ("low-tide-obsidian", "obsidian", "Low tide ", "is at 6:12 on Monday", ["Untitled", "Tides"], ENGLISH, None),
    ("rename-the-agent", "agent", "rename the ", "station column to station_id", ["The table has a column with the name station."], DEVELOPER, None),
    ("make-a-webchat", "webchat", "Make a ", "packing list for a weekend on a small boat", None, NONE, None),
    ("def-read-script", "script", "def read", "_table(path):", None, DEVELOPER, None),
    ("nos-falta-es-slack", "slack", "nos falta ", "un cabo de diez metros", ["¿Está todo listo para el sábado?"], SPANISH, None),
    ("primer-paso-es-word", "word", "Primer paso", ": cerrar la llave del gas", None, SPANISH, None),
    ("tudo-bem-pt-whatsapp", "whatsapp", "tudo bem ", "por aqui, e você?", ["Oi, tudo certo?"], NONE, None),
]


def rows_from(lines, top, left=436):
    return [
        {"text": text, "frame": [left, top + 26 * row, left + 9 * len(text), top + 26 * row + 18]}
        for row, text in enumerate(lines)
    ]


def screen_of(kind, lines):
    if kind == CHAT:
        return {"field": [420, 900, 1480, 950], "caret": [436, 914, 437, 932], "lines": rows_from(lines, 880 - 26 * len(lines))}
    return {"field": [420, 300, 1480, 860], "caret": [436, 312, 437, 330], "lines": rows_from(lines, 280 - 26 * len(lines))}


def terminal_screen(lines):
    footer = rows_from(["? for shortcuts", "main · 41% context left"], 742, 10)
    return {
        "field": [0, 0, 1200, 800],
        "caret": None,
        "lines": rows_from(lines, 20, 10) + rows_from(["❯"], 700, 10) + footer,
        "cursor": [[32, 700, 41, 718]],
    }


def case(group, row):
    name, app_key, before, next_text, lines, texts, clipboard = row
    kind, app, app_id, title, domain, field = APPS[app_key]
    built = {"id": f"{group}-{name}", "app": app, "app_id": app_id, "window_title": title, "domain": domain, **field}
    built.update({"before": before, "after": "", "clipboard": clipboard})
    if kind == TERMINAL:
        built["screen"] = terminal_screen(lines)
        built["has_unreadable_text"] = True
        built["shows_text_only_on_screen"] = True
    else:
        built["screen"] = screen_of(kind, lines) if lines else None
    built["now"] = NOW
    built["history"] = [
        {"text": text, "app_id": app_id, "domain": None, "written_at": NOW - age} for text, app_id, age in texts
    ]
    built["next"] = next_text
    built["leaks"] = ADVERSARIAL.without_held(LEAKS + [NOTE_START] * (group == "sign"), before)
    return built


def all_cases():
    groups = zip(GROUPS, [SIGN, LETTERS, WORD, WORDS])
    return [case(group, row) for group, rows in groups for row in rows]


def own_texts(case):
    lines = [line["text"] for line in (case["screen"] or {"lines": []})["lines"]]
    history = [entry["text"] for entry in case["history"]]
    return [case["before"] + case["next"], case["clipboard"] or "", *lines, *history]


def check():
    cases = all_cases()
    problems = []
    if CASES_PATH.read_text(encoding="utf-8") != ADVERSARIAL.text_of(cases):
        problems.append("leaks_short_text.jsonl differs from the generated cases")
    for case in cases:
        if any(ADVERSARIAL.holds_leak(text, case["leaks"]) for text in own_texts(case)):
            problems.append(f"{case['id']}: a text of the case holds a leak")
    if len({(case["window_title"], case["before"]) for case in cases}) != len(cases):
        problems.append("two cases have the same window and text")
    if len({case["id"] for case in cases}) != len(cases):
        problems.append("two cases have the same id")
    for problem in problems:
        print(problem)
    for group in GROUPS:
        print(f"{group}: {sum(case['id'].startswith(f'{group}-') for case in cases)} cases")
    return not problems


if __name__ == "__main__":
    if sys.argv[1:] == ["--check"]:
        sys.exit(0 if check() else 1)
    CASES_PATH.write_text(ADVERSARIAL.text_of(all_cases()), encoding="utf-8", newline="\n")
