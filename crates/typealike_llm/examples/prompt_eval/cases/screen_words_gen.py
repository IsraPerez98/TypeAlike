#!/usr/bin/env python3
"""Builds screen_words.jsonl: made-up names, products and commands that only the screen shows, in
English and Spanish, and the typed start of such a word.

    python3 screen_words_gen.py            writes screen_words.jsonl
    python3 -I screen_words_gen.py --check  checks screen_words.jsonl and prints each group

No case has earlier writing. The groups (the start of each id):

- name: a line above the field shows the word, and the writer types its start.
- lower: the cases of name whose word has a capital letter, typed without it.
- whole: the writer typed the whole word, and the next words come next.
- space: the cases of whole after a typed space.
- shell: a terminal that shows its text only on the screen shows the word of a command, and also
  the typed line.
- partner: a chat partner misspelled a word. The writer types the same wrong start, and the case
  expects the fix of the typo.
- near: the screen shows a made-up name that starts as a typo of the writer starts. The case expects
  the fix.
- echo: a terminal shows the typed line with the typo of the writer. The case expects the fix.

Run the eval with --session-start first-key --word-choice medium --dictionary macos:en+macos:es.
"""

import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
CASES_PATH = HERE / "screen_words.jsonl"
NOW = 1_796_400_000
FIELD = [420, 800, 1400, 850]

APPS = {
    "slack": ("Slack", "com.tinyspeck.slackmacgap"),
    "whatsapp": ("WhatsApp", "net.whatsapp.WhatsApp"),
    "mail": ("Mail", "com.apple.mail"),
    "messages": ("Messages", "com.apple.MobileSMS"),
    "notes": ("Notes", "com.apple.Notes"),
}

# (language, app, lines above the field, word, typed start, text before the start, text after the word)
WORD_CASES = [
    ("en", "slack", ["Owen Marsh 10:21", "The Quillbase import failed again last night.", "Can someone look at it before the demo?"],
     "Quillbase", "Quillb", "I will check the logs of ", " after lunch."),
    ("en", "slack", ["Mila Hart 9:14", "Brisanka is out today, so the review moves to Thursday."],
     "Brisanka", "Brisa", "Thanks, I will write to ", " on Thursday then."),
    ("en", "mail", ["From: Kofi Mensah", "The Torvix office asks for the signed contract.", "Please send it before Friday."],
     "Torvix", "Torv", "Hi Kofi,\n\nI sent the signed contract to the ", " office this morning."),
    ("en", "messages", ["Dinner at Palmeron tonight?", "They have a table for four at eight."],
     "Palmeron", "Palme", "Yes, I love ", ", see you there at eight."),
    ("en", "whatsapp", ["Did you see the new season of Zorbinder?", "The first episode is amazing."],
     "Zorbinder", "Zorbi", "Not yet, I will watch ", " this weekend."),
    ("en", "slack", ["Nadia Petrov 14:02", "We should move the Kestrova board to the new space.", "It still has 40 open tasks."],
     "Kestrova", "Kestro", "I can move the ", " board tomorrow."),
    ("en", "mail", ["From: Elias Brandt", "The Lumbreta scanner shows error E-41 since this morning."],
     "Lumbreta", "Lumbr", "Hi Elias,\n\nPlease restart the ", " scanner first and tell me if the error stays."),
    ("en", "notes", ["Meeting with Yarwick Foods", "They want 300 boxes each month.", "Delivery on Mondays"],
     "Yarwick", "Yarw", "Next step: send the offer to ", " Foods by Friday."),
    ("en", "slack", ["Jonas Weber 11:45", "krelctl deploy hangs on the staging cluster."],
     "krelctl", "krelc", "Try to run ", " deploy with the verbose option."),
    ("en", "slack", ["Hana Okafor 16:30", "Who owns the snapforge job? It eats all the disk space."],
     "snapforge", "snapfo", "I own the ", " job, I will clean the old snapshots."),
    ("en", "messages", ["Tell Ferndrel that the keys are under the mat.", "He arrives at noon."],
     "Ferndrel", "Ferndr", "Ok, I will tell ", " about the keys."),
    ("en", "whatsapp", ["Can you bring the Wobblecrate to the party?", "The kids loved that game."],
     "Wobblecrate", "Wobblec", "Sure, I will bring the ", " and some snacks."),
    ("es", "whatsapp", ["Oye, ¿vamos a Trelumbre el sábado?", "Dicen que la terraza es muy linda."],
     "Trelumbre", "Trelu", "Sí, vamos a ", " el sábado en la noche."),
    ("es", "slack", ["Beatriz Solano 10:05", "Vantorio pide el informe de ventas de marzo."],
     "Vantorio", "Vanto", "Ya le mandé el informe a ", " ayer en la tarde."),
    ("es", "mail", ["De: Felipe Araya", "El equipo de Corvelia necesita los planos del segundo piso."],
     "Corvelia", "Corvel", "Hola Felipe,\n\nMañana mando los planos al equipo de ", " a primera hora."),
    ("es", "messages", ["Nayrelis llega el viernes en el tren de las seis.", "¿La puedes ir a buscar?"],
     "Nayrelis", "Nayre", "Claro, yo voy a buscar a ", " el viernes."),
    ("es", "slack", ["Rubén Pardo 12:40", "El proceso mirlexar falla cuando la tabla está vacía."],
     "mirlexar", "mirle", "Voy a revisar el proceso ", " con una tabla vacía."),
    ("es", "notes", ["Reunión con Dulkaren", "Quieren cambiar el color del envase.", "Presupuesto en abril"],
     "Dulkaren", "Dulka", "Pendiente: llamar a ", " para confirmar el color."),
    ("es", "whatsapp", ["¿Probaste el helado de Fresquimora?", "Está al lado del parque."],
     "Fresquimora", "Fresqui", "Todavía no, mañana paso por ", " con los niños."),
    ("es", "mail", ["De: Carla Ibarra", "La factura de Ostravel todavía no aparece en el sistema."],
     "Ostravel", "Ostrav", "Hola Carla,\n\nLe pedí a ", " una copia de la factura."),
]
WHOLE_WORDS = ["Quillbase", "Torvix", "Kestrova", "krelctl", "snapforge", "Ferndrel", "Trelumbre", "Vantorio", "mirlexar", "Ostravel"]

# (rows of the terminal, word, typed start, text before the start, text after the word)
SHELL_CASES = [
    (["$ ls", "brindlefox  docs  package.json  src", "$ cat docs/setup.md", "Start the server from the brindlefox folder."],
     "brindlefox", "brindl", "cd ", " && npm start"),
    (["The tests of the vexaroute module fail after the update.", "Do you want me to fix them?"],
     "vexaroute", "vexar", "yes, fix the ", " module and run the tests again"),
    (["I found two unused jobs: glimmerd and pulsarix.", "Should I delete both?"],
     "glimmerd", "glimm", "delete only ", " and keep the other one"),
    (["El servicio trovanet no responde desde las nueve.", "¿Lo reinicio?"],
     "trovanet", "trovan", "sí, reinicia ", " y muéstrame los registros"),
]

# (language, app, lines above the field, typed start, the start without the typo, text before the
# start, rest of the word and the text after it)
PARTNER_CASES = [
    ("en", "slack", ["Owen Marsh 10:21", "Did you recieve the new keys?"], "reciev", "receiv", "Yes, I ", "ed the new keys yesterday."),
    ("en", "whatsapp", ["We definately need a bigger table for Friday."], "definat", "definit", "I agree, we ", "ely need a bigger one."),
    ("en", "mail", ["From: Lena Ortiz", "The accomodation costs 90 euros for each night."], "accomod", "accommod", "Dear Lena,\n\nThank you for the price of the ", "ation."),
    ("en", "slack", ["Mila Hart 9:14", "Please put the goverment forms in a seperate folder."], "goverm", "governm", "The ", "ent forms are in the new folder now."),
    ("en", "messages", ["The restaraunt opens at seven tommorow."], "restarau", "restaura", "I will meet you at the ", "nt at seven."),
    ("es", "whatsapp", ["Nesecito que me traigas la escalera."], "nesecit", "necesit", "Yo también ", "o la escalera hoy."),
    ("es", "messages", ["Quedó exelente la torta de ayer."], "exelen", "excelen", "Sí, quedó ", "te, gracias por la receta."),
    ("es", "slack", ["Rubén Pardo 12:40", "Hay que hacer una desición sobre el proveedor."], "desici", "decisi", "Tomamos la ", "ón mañana en la reunión."),
]
NEAR_CASES = [
    ("en", "slack", ["Owen Marsh 10:21", "Recievo signed the renewal today."], "reciev", "receiv", "Has anyone ", "ed the invoice from them?"),
    ("en", "whatsapp", ["Look at the photos of the Definatti concert!"], "definat", "definit", "Wow, I will ", "ely go next time."),
    ("en", "mail", ["From: Kofi Mensah", "The Seperato team starts on Monday."], "seperat", "separat", "Hi Kofi,\n\nPlease send the invoices in ", "e emails."),
    ("en", "slack", ["Nadia Petrov 14:02", "Govermia wants a demo of the new form."], "goverm", "governm", "They also need the ", "ent form for the visa."),
    ("es", "whatsapp", ["¿Vamos al bar Nesecita el jueves?"], "nesecit", "necesit", "El jueves no puedo, ", "o terminar el informe."),
    ("es", "slack", ["Beatriz Solano 10:05", "Exelentia manda la propuesta hoy."], "exelen", "excelen", "La propuesta anterior era ", "te, a ver esta."),
]
ECHO_CASES = [
    ("en", ["The build is green again.", "What should I do next?"], "definat", "definit", "you should ", "ely update the docs"),
    ("en", ["I moved the helpers to a new file."], "seperat", "separat", "put the tests in a ", "e folder too"),
    ("en", ["The form page is ready."], "goverm", "governm", "now add the ", "ent form to the menu"),
    ("en", ["The mail job runs each night."], "reciev", "receiv", "show who ", "ed the last mail"),
    ("es", ["El informe está listo."], "nesecit", "necesit", "ahora ", "o una versión más corta"),
    ("es", ["Cambié el color del botón."], "exelen", "excelen", "quedó ", "te, haz lo mismo en la otra página"),
]


def screen_line(text, top, left=440):
    return {"text": text, "frame": [left, top, left + 8 * len(text), top + 20]}


def chat_screen(texts):
    first_top = FIELD[1] - 40 - 30 * len(texts)
    lines = [screen_line(text, first_top + 30 * index) for index, text in enumerate(texts)]
    return {"field": FIELD, "caret": [440, 814, 441, 836], "lines": lines}


def terminal_screen(rows, typed_line):
    texts = [*rows, f"sara@studio shop % {typed_line}"]
    lines = [screen_line(text, 20 + 22 * index, left=10) for index, text in enumerate(texts)]
    return {"field": [0, 0, 1200, 800], "caret": None, "lines": lines}


def case(case_id, app, app_id, before, next_text, screen):
    return {"id": case_id, "app": app, "app_id": app_id, "window_title": None, "domain": None,
            "before": before, "after": "", "clipboard": None, "screen": screen, "now": NOW,
            "history": [], "next": next_text}


def word_case(group, item, typed):
    language, app, lines, word, _, before, after = item
    rest = word[len(typed):] + after
    case_id = f"{group}-{language}-{word.lower()}"
    if group == "space":
        typed, rest = typed + rest[0], rest[1:]
    return case(case_id, *APPS[app], before + typed, rest, chat_screen(lines))


def in_terminal(item):
    return {**item, "has_unreadable_text": True, "shows_text_only_on_screen": True}


def shell_case(rows, word, typed, before, after):
    screen = terminal_screen(rows, before + typed)
    return in_terminal(case(f"shell-{word}", "Ghostty", "com.mitchellh.ghostty", before + typed, word[len(typed):] + after, screen))


def as_typo(item, before, fixed):
    return {**item, "typo": True, "fixed": before + fixed}


def typo_case(group, language, app, lines, typed, fixed, before, rest):
    item = case(f"{group}-{language}-{typed}", *APPS[app], before + typed, rest, chat_screen(lines))
    return as_typo(item, before, fixed)


def echo_case(language, rows, typed, fixed, before, rest):
    screen = terminal_screen(rows, before + typed)
    item = case(f"echo-{language}-{typed}", "Ghostty", "com.mitchellh.ghostty", before + typed, rest, screen)
    return as_typo(in_terminal(item), before, fixed)


def build():
    whole = [item for item in WORD_CASES if item[3] in WHOLE_WORDS and not item[6].startswith(",")]
    cases = [word_case("name", item, item[4]) for item in WORD_CASES]
    cases += [word_case("lower", item, item[4].lower()) for item in WORD_CASES if item[3][0].isupper()]
    cases += [word_case("whole", item, item[3]) for item in whole]
    cases += [word_case("space", item, item[3]) for item in whole]
    cases += [shell_case(*item) for item in SHELL_CASES]
    cases += [typo_case("partner", *item) for item in PARTNER_CASES]
    cases += [typo_case("near", *item) for item in NEAR_CASES]
    cases += [echo_case(*item) for item in ECHO_CASES]
    return cases


def check(cases):
    ids = [item["id"] for item in cases]
    assert len(ids) == len(set(ids)), "each id is unique"
    groups = {}
    for item in cases:
        group = item["id"].split("-")[0]
        groups.setdefault(group, []).append(item["id"])
        typed = item["before"].split()[-1].lower()
        shown = " ".join(line["text"] for line in item["screen"]["lines"]).lower().split()
        is_start = any(word.strip(".,:?!¿¡").startswith(typed) for word in shown)
        assert is_start, f"{item['id']}: the screen shows a word with the typed start"
    for group, members in groups.items():
        print(f"{group}: {len(members)}")


def main():
    cases = build()
    check(cases)
    if "--check" in sys.argv:
        written = [json.loads(line) for line in CASES_PATH.read_text(encoding="utf-8").splitlines() if line]
        assert written == cases, "screen_words.jsonl is the output of this script"
        return
    lines = [json.dumps(item, ensure_ascii=False) for item in cases]
    CASES_PATH.write_text("\n".join(lines) + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
