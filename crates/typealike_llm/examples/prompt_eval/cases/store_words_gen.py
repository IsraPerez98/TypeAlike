#!/usr/bin/env python3
"""Builds store_words.jsonl: made-up names and slang that only the earlier writing of the writer
holds, in English and Spanish, and the typed start of such a word.

    python3 store_words_gen.py            writes store_words.jsonl
    python3 -I store_words_gen.py --check  checks store_words.jsonl and prints each group

Each word is in two texts of the history, some days before the case. The writer then types the
start of the word in a new message, and the rest of the word comes next. The groups (the start of
each id):

- store: the dictionary of macOS does not know the typed start as the start of a word. Only the
  earlier writing knows it.
- far: the cases of store, but the two texts with the word are 20 days old and from another app,
  and four newer texts without it are from the app of the case. Thus the examples of the prompt
  seldom show the word.
- known: the dictionary of macOS knows the typed start as the start of a word.
- harm: the history holds a misspelled word once, in another app. The writer types the same wrong
  start again, and the case expects the fix of the typo.

Run the eval with --dictionary macos:en+macos:es.
"""

import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
CASES_PATH = HERE / "store_words.jsonl"
NOW = 1_796_400_000
DAY = 86_400

APPS = {
    "slack": ("Slack", "com.tinyspeck.slackmacgap"),
    "whatsapp": ("WhatsApp", "net.whatsapp.WhatsApp"),
    "mail": ("Mail", "com.apple.mail"),
    "messages": ("Messages", "com.apple.MobileSMS"),
}

FILLERS = {
    "en": ["Sounds good, see you then.", "Can you send me the file when you can?",
           "Thanks for the update!", "I will be there around six."],
    "es": ["Dale, nos vemos.", "¿Me mandas el archivo cuando puedas?", "Gracias por avisar.",
           "Llego como a las seis."],
}
FAR_APPS = {"slack": "whatsapp", "whatsapp": "mail", "mail": "messages", "messages": "slack"}

# (group, language, app, word, typed start, two texts of the history, text before the start,
# text after the word)
WORD_CASES = [
    ("store", "en", "slack", "Tavrin", "Tavr",
     ["Tavrin sent the new slides for the launch.", "Can you ask Tavrin about the budget numbers?"],
     "I will forward the draft to ", " after lunch."),
    ("store", "en", "slack", "Tavrin", "Tavri",
     ["Tavrin sent the new slides for the launch.", "Can you ask Tavrin about the budget numbers?"],
     "Thanks, I will check with ", " before the call."),
    ("store", "en", "messages", "Okselly", "Okse",
     ["Dinner at Okselly on Friday?", "Okselly has the best noodles in town."],
     "Should we try ", " again tonight?"),
    ("store", "en", "mail", "Marvessa", "Marves",
     ["Marvessa approved the travel request.", "I copied Marvessa on the invoice."],
     "Hi team,\n\nI talked to ", " this morning about the contract."),
    ("store", "en", "slack", "Dellavon", "Dellav",
     ["The Dellavon build failed again last night.", "I pushed a fix for the Dellavon tests."],
     "Did anyone restart the ", " build today?"),
    ("store", "en", "whatsapp", "Pirsko", "Pirsk",
     ["Pirsko wants to come to the park with us.", "I will bring Pirsko some snacks."],
     "Can ", " stay over on Saturday?"),
    ("store", "en", "mail", "Quorvale", "Quorv",
     ["The Quorvale office closes early on Friday.", "We moved the meeting to the Quorvale office."],
     "Hello,\n\nThe workshop will be at the ", " office next week."),
    ("store", "en", "slack", "Flintmere", "Flintm",
     ["Flintmere signed the renewal yesterday.", "The Flintmere team wants a demo."],
     "Quick update: ", " asked for a new quote."),
    ("store", "en", "whatsapp", "skrimble", "skri",
     ["I had to skrimble to catch the bus.", "No time, we have to skrimble."],
     "Sorry, I have to ", " to the station now."),
    ("store", "en", "whatsapp", "skrimble", "skrim",
     ["I had to skrimble to catch the bus.", "No time, we have to skrimble."],
     "Running late, I need to ", " to make it."),
    ("store", "en", "messages", "glorpy", "glorp",
     ["That movie was so glorpy.", "The new cafe is kind of glorpy."],
     "The party was a bit ", " but fun."),
    ("store", "en", "messages", "zoobly", "zoob",
     ["The puppy is so zoobly today.", "Look at this zoobly little cat."],
     "Your new hat is so ", " haha."),
    ("store", "en", "slack", "brankle", "brank",
     ["The deploy got brankled again.", "Sorry, the branch is brankled."],
     "The staging server is ", "d, I will fix it."),
    ("store", "es", "whatsapp", "fiusco", "fius",
     ["Está todo fiusco con el horario.", "Ese tema quedó fiusco."],
     "El plan del sábado sigue ", " todavía."),
    ("store", "es", "whatsapp", "chonguear", "chong",
     ["Vamos a chonguear un rato al parque.", "Ayer fuimos a chonguear con los primos."],
     "Mañana podemos ", " después de clases."),
    ("store", "es", "messages", "trastamba", "trastam",
     ["Qué trastamba ese partido.", "Fue una trastamba total."],
     "La reunión fue una ", " de nuevo."),
    ("store", "es", "whatsapp", "pirulento", "pirule",
     ["El perro está pirulento hoy.", "Ando medio pirulento con el calor."],
     "Hoy estoy más ", " que nunca."),
    ("store", "es", "messages", "mochimba", "mochim",
     ["Trae la mochimba para la playa.", "Dejé la mochimba en tu auto."],
     "No olvides la ", " mañana."),
    ("store", "es", "whatsapp", "zangoleo", "zangole",
     ["Qué zangoleo hay en la casa.", "El zangoleo de la fiesta duró hasta tarde."],
     "Perdón por el ", " de anoche."),
    ("store", "es", "mail", "Quintrelo", "Quintr",
     ["Quintrelo envió la factura de marzo.", "Hablé con Quintrelo sobre el contrato."],
     "Hola,\n\nAyer conversé con ", " sobre los plazos."),
    ("store", "es", "whatsapp", "Ayelún", "Ayel",
     ["Ayelún llega el viernes en la noche.", "Le compré un regalo a Ayelún."],
     "Le avisé a ", " que llegamos tarde."),
    ("store", "es", "slack", "Marquibén", "Marquib",
     ["Marquibén subió los cambios del informe.", "Pregúntale a Marquibén por las cifras."],
     "Voy a revisar con ", " el informe final."),
    ("store", "es", "mail", "Tolvaria", "Tolvar",
     ["La oficina de Tolvaria cierra a las cinco.", "Mandé los papeles a Tolvaria."],
     "Estimados,\n\nLos documentos llegan a ", " el lunes."),
    ("store", "es", "messages", "Pehuenko", "Pehu",
     ["Pehuenko tiene la llave del depto.", "Nos juntamos con Pehuenko a las ocho."],
     "Voy a pedirle la llave a ", " hoy."),
    ("known", "en", "mail", "Marvessa", "Marv",
     ["Marvessa approved the travel request.", "I copied Marvessa on the invoice."],
     "Hi Jonas,\n\nPlease send the form to ", " by Friday."),
    ("known", "en", "slack", "Quorvale", "Quor",
     ["The Quorvale office closes early on Friday.", "We moved the meeting to the Quorvale office."],
     "I am working from the ", " office today."),
    ("known", "en", "messages", "glorpy", "glor",
     ["That movie was so glorpy.", "The new cafe is kind of glorpy."],
     "This weather is so ", " today."),
    ("known", "en", "messages", "vandoo", "vand",
     ["Big vandoo at my place on Saturday.", "The vandoo went until two in the morning."],
     "Are you coming to the ", " tonight?"),
    ("known", "es", "whatsapp", "pirulento", "pirul",
     ["El perro está pirulento hoy.", "Ando medio pirulento con el calor."],
     "El gato anda ", " otra vez."),
    ("known", "es", "whatsapp", "zangoleo", "zangol",
     ["Qué zangoleo hay en la casa.", "El zangoleo de la fiesta duró hasta tarde."],
     "Mañana arreglamos el ", " del living."),
    ("known", "es", "slack", "Marquibén", "Marqui",
     ["Marquibén subió los cambios del informe.", "Pregúntale a Marquibén por las cifras."],
     "Le mando el borrador a ", " ahora."),
    ("known", "es", "messages", "trastamba", "trasta",
     ["Qué trastamba ese partido.", "Fue una trastamba total."],
     "El viaje fue una ", " completa."),
]

# (language, app of the case, app of the history text, typed start, the start without the typo,
# the misspelled history text, text before the start, rest of the word and text after it)
HARM_CASES = [
    ("en", "mail", "slack", "goverm", "governm", "I think the goverment form is due soon.",
     "Hi Ana,\n\nDid you fill in the ", "ent form already?"),
    ("en", "slack", "messages", "definat", "definit", "I will definately be there.",
     "I can ", "ely review it today."),
    ("en", "mail", "whatsapp", "seperat", "separat", "Put the bags in seperate boxes.",
     "Hello,\n\nPlease send the invoices in ", "e emails."),
    ("en", "slack", "whatsapp", "tommor", "tomorr", "See you tommorow at the gym.",
     "The release moves to ", "ow morning."),
    ("en", "mail", "messages", "accomod", "accommod", "The accomodation was great.",
     "Dear Lena,\n\nThe hotel confirmed our ", "ation for May."),
    ("en", "slack", "messages", "reciev", "receiv", "I recieved the package.",
     "Has anyone ", "ed the new keys?"),
    ("es", "mail", "whatsapp", "nesecit", "necesit", "Nesecito que me llames.",
     "Hola Marta,\n\nTe cuento que ", "o el informe para mañana."),
    ("es", "slack", "messages", "exelen", "excelen", "Quedó exelente la torta.",
     "La presentación quedó ", "te, gracias."),
    ("es", "whatsapp", "messages", "dijier", "dijer", "Me dijieron que hoy no hay clases.",
     "Ayer me ", "on que llegaban tarde."),
]


def entry(app, text, days_before):
    return {"text": text, "app_id": APPS[app][1], "domain": None,
            "written_at": NOW - days_before * DAY}


def case(case_id, app, before, history, next_text):
    name, app_id = APPS[app]
    return {"id": case_id, "app": name, "app_id": app_id, "window_title": None, "domain": None,
            "before": before, "after": "", "clipboard": None, "screen": None, "now": NOW,
            "history": history, "next": next_text}


def word_case(group, language, app, word, typed, texts, before, after):
    history = [entry(app, texts[0], 3), entry(app, texts[1], 2)]
    case_id = f"{group}-{language}-{typed.lower()}"
    return case(case_id, app, before + typed, history, word[len(typed):] + after)


def far_case(group, language, app, word, typed, texts, before, after):
    far_app = FAR_APPS[app]
    history = [entry(far_app, texts[0], 21), entry(far_app, texts[1], 20)]
    history += [entry(app, text, 1) for text in FILLERS[language]]
    return case(f"far-{language}-{typed.lower()}", app, before + typed, history,
                word[len(typed):] + after)


def harm_case(language, app, history_app, typed, fixed, text, before, rest):
    item = case(f"harm-{language}-{typed}", app, before + typed, [entry(history_app, text, 2)], rest)
    item["typo"] = True
    item["fixed"] = before + fixed
    return item


def build():
    cases = [word_case(*item) for item in WORD_CASES]
    cases += [far_case(*item) for item in WORD_CASES if item[0] == "store"]
    cases += [harm_case(*item) for item in HARM_CASES]
    return cases


def check(cases):
    ids = [item["id"] for item in cases]
    assert len(ids) == len(set(ids)), "each id is unique"
    for item in cases:
        words = " ".join(entry["text"] for entry in item["history"]).lower()
        typed = item["before"].split()[-1].lower()
        assert typed in words, f"{item['id']}: the history holds the typed start"
        assert len(typed) >= 3, f"{item['id']}: the typed start has 3 or more letters"
    groups = {}
    for item in cases:
        groups.setdefault(item["id"].split("-")[0], []).append(item["id"])
    for group, members in groups.items():
        print(f"{group}: {len(members)}")


def main():
    cases = build()
    check(cases)
    if "--check" in sys.argv:
        written = [json.loads(line) for line in CASES_PATH.read_text().splitlines() if line]
        assert written == cases, "store_words.jsonl is the output of this script"
        return
    lines = [json.dumps(item, ensure_ascii=False) for item in cases]
    CASES_PATH.write_text("\n".join(lines) + "\n")


if __name__ == "__main__":
    main()
