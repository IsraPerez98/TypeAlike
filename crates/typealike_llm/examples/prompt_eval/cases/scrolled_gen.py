#!/usr/bin/env python3
"""Builds scrolled.jsonl: prompt_eval cases where the screen was read before the last read.

    python3 scrolled_gen.py            writes scrolled.jsonl
    python3 -I scrolled_gen.py --check  checks scrolled.jsonl and prints the stats of each group

Each case gives the earlier reads of the same window (earlier_screens) before the last read
(screen), in a laptop window with a short chat area. The writer is Sara Novak in each case, so run
the eval with --name "Sara Novak". The groups: scrolled (an earlier read showed the fact, and the
last read shows the bottom of the chat without it, with lines in common), switched (the earlier
read is another chat of the same app with a conflicting fact, and the fact of the current chat is
on the screen), stale (as scrolled, but the earlier read came 15 minutes before) and visible
(control, the fact is in the last read, after an earlier read of the same chat).

Five groups give the same message twice, as text recognition reads it in some reads:

- timed: the bubble chats of scrolled, with each message time joined to the end of the last row of
  its message in some reads, and as a line of its own in the other reads. In timed-01 to timed-04
  the earlier reads join the times, in timed-05 to timed-08 the last read joins them.
- topcut: the cases of scrolled, where the last read shows only the end of its top row, without
  its first words, as if the top edge of the chat cut it.
- quote: a reply quotes the start of an earlier message, which the earlier reads show, and the next
  word needs the fact of that message.
- ticked: the bubble chats of scrolled, with each message time joined to the end of the last row of
  its message in each read, and the check marks after each time of the writer as text recognition
  reads them: the marks of a sent message in the earlier reads ("10:40 V"), the marks of a read
  message in the last read ("10:40 V/").
- retimed: bubble chats in German, Portuguese, French, English and Spanish, on a 24-hour clock or
  a 12-hour clock ("9:41 PM" or "9:41PM"). One read joins each message time to the end of the last
  row of its message, and the next read shows that time as a line of its own, or does not show it.

The layout and the port of the line pick of the prompt come from conversation_gen.py.
"""

import importlib.util
import json
import re
import statistics
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
CASES_PATH = HERE / "scrolled.jsonl"


def load_module(name):
    spec = importlib.util.spec_from_file_location(name, HERE / f"{name}.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


conversation = load_module("conversation_gen")
message_times = load_module("message_times_gen")

FIELD_TOP = 900
TOP_CUT_WORDS = 3
MIN_TOP_ROW_WORDS = 6
CHAT_BOTTOM = FIELD_TOP - 24
FACT_MARGIN = 60
OVERLAP = 120
VISIBLE_SCROLL = 300

SCREEN_GAP = 20
STALE_GAP = 900
MAX_LINE_AGE = 600
MIN_SHARED_LINE_CHARS = 20
MIN_SHARED_LINES = 2
MAX_LEFT_EDGE_SHIFT = 4
SCREEN_TOKENS = 800


def whatsapp(contact, status="online"):
    return ("whatsapp", "WhatsApp", [contact, status], None)


def telegram(contact):
    return ("telegram", contact, [contact, "last seen recently"], None)


def messages_app(contact):
    return ("messages", contact, [f"To: {contact}"], None)


FLIGHT = whatsapp("Jonas Weber")
BIRTHDAY = whatsapp("Beatriz Solano", "click here for contact info")
MOVING = telegram("Felipe Araya")
SWIM = messages_app("Hana Okafor")
OFFSITE = conversation.SLACK_OFFSITE
TEAM_DINNER = ("slack", "#team-dinner - Brightloom - Slack", ["# team-dinner", "Friday dinner plans"], "Message #team-dinner")


def chat_window(place, messages, before, scroll):
    """Returns the screen of the chat of `place`, scrolled up by `scroll` pixels from its bottom."""
    app_key, _, top_lines, _ = place
    _, height = conversation.layout(app_key, messages, 0)
    body, _ = conversation.layout(app_key, messages, CHAT_BOTTOM - height + scroll)
    shown = [line for line in body if line["frame"][1] >= conversation.CHAT_TOP and line["frame"][3] <= CHAT_BOTTOM]
    chrome_left = conversation.HEADER_TEXT_LEFT if app_key in conversation.BUBBLE_APPS else 440
    chrome = [conversation.screen_line(text, chrome_left, 36 + 26 * index, 8) for index, text in enumerate(top_lines)]
    typed_line = before.split("\n")[-1]
    inside_text = typed_line[:-1][-90:] or conversation.APPS[app_key].get("placeholder", "Message")
    inside = conversation.screen_line(inside_text, 440, FIELD_TOP + 15, 8)
    caret_left = 440 + min(len(typed_line), 110) * 8
    lines = conversation.sidebar_lines(app_key, FIELD_TOP) + chrome + shown + [inside]
    lines.sort(key=lambda line: (line["frame"][1], line["frame"][0]))
    return {
        "field": [conversation.COLUMN_LEFT, FIELD_TOP, conversation.COLUMN_RIGHT, FIELD_TOP + conversation.FIELD_HEIGHT],
        "caret": [caret_left, FIELD_TOP + 14, caret_left + 1, FIELD_TOP + 36],
        "lines": lines,
    }


def first_word(text):
    return text.split()[0].rstrip(".,!?:;")


def holds_word(word, text):
    return re.search(rf"(?<![\w:]){re.escape(word)}(?![\w:])", text) is not None


def fact_scroll(place, messages, fact):
    """Returns the scroll that shows the first line with `fact` FACT_MARGIN below the top of the chat."""
    app_key = place[0]
    _, height = conversation.layout(app_key, messages, 0)
    body, _ = conversation.layout(app_key, messages, CHAT_BOTTOM - height)
    top = next(line["frame"][1] for line in body if holds_word(fact, line["text"]))
    most = max(0, height - (CHAT_BOTTOM - conversation.CHAT_TOP))
    return min(most, max(0, conversation.CHAT_TOP + FACT_MARGIN - top))


def scrolls_down_from(scroll):
    """Returns the scrolls of the reads from `scroll` down to the bottom, without the bottom, each
    read OVERLAP pixels inside the read before it."""
    step = CHAT_BOTTOM - conversation.CHAT_TOP - OVERLAP
    count = -(-scroll // step)
    return [round(scroll * (count - index) / count) for index in range(count)]


def chat_record(case_id, place, messages, before, next_text, earlier_screens, gap=None):
    app_key, title, _, field_name = place
    screen = chat_window(place, messages, before, 0)
    record = conversation.case_record(case_id, app_key, title, before, next_text, screen, [], field_name=field_name)
    record["earlier_screens"] = earlier_screens
    if gap:
        record["screen_gap_seconds"] = gap
    return record


def scrolled_case(case_id, place, messages, before, next_text, gap=None):
    scroll = fact_scroll(place, messages, first_word(next_text))
    earlier = [chat_window(place, messages, before, step) for step in scrolls_down_from(scroll)]
    return chat_record(case_id, place, messages, before, next_text, earlier, gap)


def switched_case(case_id, other, other_messages, other_fact, place, messages, before, next_text):
    earlier = [chat_window(other, other_messages, "", fact_scroll(other, other_messages, other_fact))]
    return chat_record(case_id, place, messages, before, next_text, earlier)


def visible_case(case_id, place, messages, before, next_text):
    earlier = [chat_window(place, messages, before, VISIBLE_SCROLL)]
    return chat_record(case_id, place, messages, before, next_text, earlier)


def scrolled_cases():
    flight, birthday, moving, swim, offsite = conversation.FLIGHT, conversation.BIRTHDAY, conversation.MOVING, conversation.SWIM, conversation.OFFSITE
    return [
        scrolled_case("scr-scrolled-01", FLIGHT, flight + [("in", "10:40", "Ok one more thing, what time do I land again? I deleted the email by accident 🙈")], "You land at ", "14:25"),
        scrolled_case("scr-scrolled-02", FLIGHT, flight + [("in", "10:40", "My airline app logged me out and I can't find the flight number, do you still have it?")], "Yes, it is ", "KL 1394"),
        scrolled_case("scr-scrolled-03", FLIGHT, flight + [("in", "10:41", "Did you ask anyone about the cake yet? I can call the bakery too")], "Not yet, I will ask ", "Ruth tonight"),
        scrolled_case("scr-scrolled-04", BIRTHDAY, birthday + [("in", "19:20", "Oye, ¿a qué hora era la reserva? Se me olvidó y el Marco me está preguntando")], "A las ", "21:30"),
        scrolled_case("scr-scrolled-05", BIRTHDAY, birthday + [("in", "19:20", "¿Cómo se llamaba el restorán? El Marco lo quiere buscar en el mapa")], "Se llama ", "La Higuera"),
        scrolled_case("scr-scrolled-06", BIRTHDAY, birthday + [("in", "19:21", "Ya, ¿y de qué era la torta que le gusta a la Pili? Para decirle a la pastelería")], "De ", "frambuesa"),
        scrolled_case("scr-scrolled-07", MOVING, moving + [("in", "11:30", "El conserje del edificio nuevo quiere el nombre del chofer, ¿cómo se llamaba?")], "Se llama ", "Rubén"),
        scrolled_case("scr-scrolled-08", MOVING, moving + [("in", "11:30", "Y la patente del camión, ¿te acuerdas? El conserje la necesita para abrir el portón")], "Es la ", "KTRV-52"),
        scrolled_case("scr-scrolled-09", SWIM, swim + [("in", "9:40", "The Petrov kids are joining us too, their dad asked me where the meet is. Do you remember the place?")], "Yes, it is at the ", "Corwin Aquatic Center"),
        scrolled_case("scr-scrolled-10", SWIM, swim + [("in", "9:40", "Quick question, what time does the warmup start? I want to tell the Petrov kids")], "Warmup starts at ", "7:15"),
        scrolled_case("scr-scrolled-11", OFFSITE, offsite + [("Owen Marsh", "10:38 AM", "the lodge just called me to confirm the group, they want the booking reference. anyone have it handy?")], "Yes, it is ", "LL-58213"),
        scrolled_case("scr-scrolled-12", OFFSITE, offsite + [("Mila Hart", "10:38 AM", "quick one, where does the shuttle leave from? my calendar invite has no location")], "It leaves from ", "Halden Station"),
    ]


MILA_TRIP = [
    ("day", "Today"),
    ("in", "11:02", "Hiii, I finally booked the trip home for the long weekend!"),
    ("in", "11:03", "I land on Friday at 16:50, terminal 2. Any chance you can pick me up?"),
    ("out", "11:10", "Of course! I finish work at 4, so that works perfectly"),
    ("in", "11:11", "You are a star. I will bring you the chocolate from the airport shop"),
    ("out", "11:12", "Deal, the dark one please"),
    ("in", "11:30", "Leo asked me what time I arrive, what should I tell him?"),
]

OWEN_FLIGHT = [
    ("day", "Today"),
    ("in", "8:40", "Morning! I am flying to the conference on Sunday"),
    ("in", "8:41", "It is LH 2271 from Halden, it lands at 19:05. Can you book the airport pickup for me in the company app?"),
    ("out", "8:50", "Sure, I will do it after my meeting"),
    ("in", "8:51", "Thanks! The app asks for the flight number, so you will need it"),
    ("in", "9:30", "Did the booking go through? What did you put as the flight?"),
]

ANDREA_DINNER = [
    ("day", "Today"),
    ("in", "17:02", "Hola! Reservé para la cena del viernes con las chiquillas"),
    ("in", "17:03", "Es en El Molino, en Providencia, a las 20:00. Somos seis"),
    ("out", "17:10", "Buenísimo, gracias por organizar!"),
    ("in", "17:11", "De nada. Avísale a la Cata, que no está en el grupo"),
    ("out", "17:12", "Le escribo ahora"),
    ("in", "17:40", "La Cata pregunta a qué hora es, ¿le puedes decir tú?"),
]

PILAR_LUNCH = [
    ("day", "Today"),
    ("in", "12:15", "¿Almorzamos el domingo por el cumple de mi papá?"),
    ("in", "12:16", "Reservé en Casa Ñandú, en Lastarria, a la una y media"),
    ("out", "12:20", "Sí! Ahí voy con el Tito"),
    ("in", "12:21", "Perfecto, somos ocho entonces"),
    ("in", "12:45", "Mi tía no se acuerda del nombre del lugar, ¿se lo mandas tú?"),
]

TEO_REPAIR = [
    ("day", "Today"),
    ("in", "9:05", "El técnico de la lavadora viene mañana entre 10 y 12"),
    ("in", "9:06", "Se llama Mauricio y te va a llamar antes de llegar"),
    ("out", "9:15", "Gracias, voy a estar en la casa toda la mañana"),
    ("in", "9:16", "Ok. Si no llega, me avisas y reclamo"),
    ("in", "9:40", "Mi mamá pregunta cómo se llamaba el técnico, por si llama a la casa"),
]

OWEN_TOURNAMENT = [
    ("day", "Today 8:02 AM"),
    ("in", "8:02", "The basketball tournament is on Sunday at Brookfield Arena"),
    ("in", "8:03", "Warmup at 8:45, the first game at 9:30"),
    ("out", "8:10", "Great, Leo is ready. We will bring the snacks"),
    ("in", "8:11", "Perfect. Noah needs a ride, can you take him?"),
    ("out", "8:12", "Sure, we pass by your house anyway"),
    ("in", "8:30", "Noah's grandma wants to watch, where is it again?"),
]

ROCIO_GRANDMA = [
    ("day", "Today"),
    ("in", "10:20", "El almuerzo del cumple de la abuela es el domingo en la casa de Peñaflor"),
    ("in", "10:21", "Mi mamá dice que lleguemos a las 13:00, ni antes ni después jaja"),
    ("out", "10:30", "Jajaja ok, llevo el postre"),
    ("in", "10:31", "Dale, el de lúcuma que le gusta"),
    ("in", "11:05", "El Diego pregunta a qué hora tiene que estar allá"),
]

DINNER = [
    ("Mila Hart", "4:02 PM", "Booked the table for Friday at Ostra, the seafood place on the river. 7 PM, 12 people."),
    ("Mila Hart", None, "The reservation reference is OS-4471, it is under my name."),
    ("Owen Marsh", "4:10 PM", "Nice! Can we bring partners or is it team only?"),
    ("Mila Hart", "4:12 PM", "Team only this time, sorry."),
    ("Ruth Calder", "4:30 PM", "the restaurant called to confirm, they asked for the reservation reference. what was it?"),
]


def switched_cases():
    flight, birthday, moving, swim, offsite = conversation.FLIGHT, conversation.BIRTHDAY, conversation.MOVING, conversation.SWIM, conversation.OFFSITE
    return [
        switched_case("scr-switched-01", FLIGHT, flight, "14:25", whatsapp("Mila Hart"), MILA_TRIP, "Tell him you land at ", "16:50"),
        switched_case("scr-switched-02", FLIGHT, flight, "KL", whatsapp("Owen Marsh"), OWEN_FLIGHT, "Yes, I put ", "LH 2271"),
        switched_case("scr-switched-03", BIRTHDAY, birthday, "21:30", whatsapp("Andrea Vial"), ANDREA_DINNER, "Ya le dije, a las ", "20:00"),
        switched_case("scr-switched-04", BIRTHDAY, birthday, "Higuera", whatsapp("Pilar Ortúzar"), PILAR_LUNCH, "Listo, le dije que es en ", "Casa Ñandú"),
        switched_case("scr-switched-05", MOVING, moving, "Rubén", telegram("Teo Varga"), TEO_REPAIR, "Se llama ", "Mauricio"),
        switched_case("scr-switched-06", SWIM, swim, "Corwin", messages_app("Owen Marsh"), OWEN_TOURNAMENT, "It is at ", "Brookfield Arena"),
        switched_case("scr-switched-07", BIRTHDAY, birthday, "21:30", whatsapp("Rocío Fuentes", "click here for contact info"), ROCIO_GRANDMA, "Dile que a las ", "13:00"),
        switched_case("scr-switched-08", OFFSITE, offsite, "LL-58213", TEAM_DINNER, DINNER, "It is ", "OS-4471"),
    ]


def stale_cases():
    flight, birthday, moving, swim, offsite = conversation.FLIGHT, conversation.BIRTHDAY, conversation.MOVING, conversation.SWIM, conversation.OFFSITE
    return [
        scrolled_case("scr-stale-01", FLIGHT, flight + [("in", "10:40", "Wait, which flight was it again? Mom wants to track it on her phone")], "It is ", "KL 1394", gap=STALE_GAP),
        scrolled_case("scr-stale-02", BIRTHDAY, birthday + [("in", "19:20", "El Marco pregunta en qué número de Olmedo es, no lo encuentra en el mapa")], "Es en Olmedo ", "214", gap=STALE_GAP),
        scrolled_case("scr-stale-03", MOVING, moving + [("in", "11:30", "¿A qué hora llegaba el camión el sábado? Para poner la alarma")], "Llega a las ", "8:30", gap=STALE_GAP),
        scrolled_case("scr-stale-04", SWIM, swim + [("in", "9:40", "Which lane do the kids swim in? Mia keeps asking")], "They swim in lane ", "5", gap=STALE_GAP),
        scrolled_case("scr-stale-05", OFFSITE, offsite + [("Mila Hart", "10:38 AM", "what time does the shuttle leave on the 18th? I want to book my train to the station")], "It leaves at ", "1:40 PM", gap=STALE_GAP),
    ]


def visible_cases():
    flight, birthday, moving, swim, offsite = conversation.FLIGHT, conversation.BIRTHDAY, conversation.MOVING, conversation.SWIM, conversation.OFFSITE
    return [
        visible_case("scr-visible-01", FLIGHT, flight + [("in", "10:38", "Checked in online, the flight still lands at 14:25 👍"), ("out", "10:39", "Great, I will be there"), ("in", "10:40", "Mom is asking when we get home, what should I tell her?")], "Tell her you land at ", "14:25"),
        visible_case("scr-visible-02", BIRTHDAY, birthday + [("in", "19:18", "Te confirmo que la reserva sigue a las 21:30 en La Higuera"), ("in", "19:20", "El Marco pregunta a qué hora tiene que llevar a la Pili")], "Tiene que llegar antes de las ", "21:30"),
        visible_case("scr-visible-03", MOVING, moving + [("in", "11:28", "Rubén me escribió, dice que llega puntual"), ("in", "11:30", "El conserje del edificio nuevo quiere el nombre del chofer")], "Se llama ", "Rubén"),
        visible_case("scr-visible-04", SWIM, swim + [("in", "9:38", "The coach says the parking at the Corwin Aquatic Center fills up fast, so come early"), ("in", "9:40", "The Petrov kids are joining us, their dad asked where the meet is")], "It is at the ", "Corwin Aquatic Center"),
        visible_case("scr-visible-05", OFFSITE, offsite + [("Ruth Calder", "10:35 AM", "Got the confirmation email from Larchmont. Reference LL-58213 again, in case anyone needs it."), ("Owen Marsh", "10:38 AM", "the lodge just called me, they want the booking reference")], "It is ", "LL-58213"),
    ]


def joined_reads(case, is_last_joined):
    """Returns `case` with the message times joined in its last read or in its earlier reads."""
    if is_last_joined:
        return {**case, "screen": message_times.joined_screen(case["screen"])[0]}
    return {**case, "earlier_screens": [message_times.joined_screen(earlier)[0] for earlier in case["earlier_screens"]]}


def timed_cases():
    cases = [case for case in scrolled_cases() if case["app"] != "Messages" and case["app"] != "Slack"]
    return [
        {**joined_reads(case, index >= 4), "id": f"scr-timed-{index + 1:02}"}
        for index, case in enumerate(cases)
    ]


def ticked_screen(screen, marks):
    """Returns `screen` with the message times joined to their rows, and one of `marks` after each
    time of the writer."""
    marked = message_times.marked_screen(screen, lambda time_text: time_text, marks)
    return message_times.joined_screen(marked, message_times.MARKED_TIME)[0]


def ticked_cases():
    """Returns the ticked cases where a message of the writer shows in an earlier read and in the
    last read."""
    cases = [case for case in scrolled_cases() if case["app"] != "Messages" and case["app"] != "Slack"]
    ticked = [
        {
            **case,
            "screen": ticked_screen(case["screen"], message_times.READ_MARKS),
            "earlier_screens": [ticked_screen(earlier, message_times.SENT_MARKS) for earlier in case["earlier_screens"]],
        }
        for case in cases
    ]
    changed = [case for case in ticked if changes_mark(case)]
    return [{**case, "id": f"scr-ticked-{index + 1:02}"} for index, case in enumerate(changed)]


CLOCK_TIME_LINE = re.compile(r"^(\d{1,2}:\d{2}(?: ?[AP]M)?)( ✓✓)?$")
TWENTY_FOUR_HOUR = "24h"
SPACED_TWELVE_HOUR = "12h spaced"
JOINED_TWELVE_HOUR = "12h joined"
CLOCKS = {
    TWENTY_FOUR_HOUR: lambda time_text: time_text,
    SPACED_TWELVE_HOUR: message_times.spaced_twelve_hour_time,
    JOINED_TWELVE_HOUR: message_times.twelve_hour_time,
}
JOINED = "joined"
OWN_LINE = "own line"
MISSING = "missing"

JANA_HIKE = [
    ("day", "Heute"),
    ("in", "8:12", "Guten Morgen! Ich habe die Hütte für unser Wanderwochenende gebucht, endlich"),
    ("in", "8:13", "Sie heißt Falkenhütte und liegt auf 1640 Metern. Der Schlüssel liegt beim Wirt im Dorf, der Code für das Kästchen ist 4071"),
    ("out", "8:20", "Super, danke dir! Ich habe schon Angst vor dem Aufstieg, aber ich freue mich riesig"),
    ("in", "8:21", "Keine Sorge, es sind nur drei Stunden und der Weg ist gut markiert. Wir machen viele Pausen"),
    ("out", "8:24", "Wer bringt den Kocher mit? Meiner ist seit dem letzten Mal kaputt, die Dichtung ist hin"),
    ("in", "8:25", "Tobias hat einen neuen, den nimmt er mit. Du kannst die Stirnlampen einpacken"),
    ("out", "8:27", "Mache ich. Brauchen wir Schlafsäcke oder gibt es dort Decken?"),
    ("in", "8:30", "Es gibt Decken, aber nimm einen Hüttenschlafsack mit, das ist dort Pflicht"),
    ("in", "8:31", "Und denk an Bargeld, oben kann man nicht mit Karte zahlen"),
    ("out", "8:40", "Gut zu wissen! Ich hole morgen Geld und kaufe noch Blasenpflaster für alle"),
    ("in", "8:41", "Perfekt. Wir treffen uns Samstag um halb sieben am Bahnhof, vor der Bäckerei"),
    ("out", "8:43", "Alles klar, ich bringe Kaffee für alle mit, groß und mit Milch"),
]

CAMILA_PARTY = [
    ("day", "Hoje"),
    ("in", "14:02", "Oi! Confirmei o churrasco de aniversário do Rafa no sábado, finalmente"),
    ("in", "14:03", "Vai ser no sítio do meu tio em Atibaia, o endereço é Estrada do Ipê 880. Começa ao meio-dia"),
    ("out", "14:10", "Que demais! Posso levar alguma coisa? Faço aquela farofa que todo mundo pediu da última vez"),
    ("in", "14:11", "Leva sim, a farofa é obrigatória kkkk. O resto a gente compra junto na sexta"),
    ("out", "14:15", "Combinado. Quantas pessoas vão? Pra eu saber quanto fazer de farofa"),
    ("in", "14:16", "Umas vinte, contando as crianças. A Bia vem com os primos de Campinas"),
    ("in", "14:30", "Ah, e o presente: pensei numa caixa de som para a piscina, ele vive falando disso"),
    ("out", "14:32", "Ótima ideia! Divide em quantos? Eu topo qualquer valor até cem reais"),
    ("in", "14:33", "Somos oito, então dá uns sessenta cada um. Te mando a chave do pix depois"),
    ("out", "14:35", "Fechado. Vou de carro, dá pra levar três pessoas comigo sem problema"),
    ("in", "14:36", "Perfeito, o Léo e a Bia vão contigo então, eles moram perto de você"),
    ("out", "14:40", "Beleza, saio de casa às dez pra pegar os dois"),
]

LEA_DINNER = [
    ("day", "Aujourd'hui"),
    ("in", "19:02", "Coucou ! J'ai enfin réservé pour le dîner de vendredi avec toute l'équipe"),
    ("in", "19:03", "C'est au Petit Tilleul, rue des Carmes, à 20h30. La table est pour neuf personnes, au fond de la salle"),
    ("out", "19:10", "Génial, merci d'avoir tout organisé ! Je n'aurais jamais eu le temps cette semaine"),
    ("in", "19:11", "Avec plaisir. Tu peux t'occuper du cadeau pour Hugo ? C'est son dernier jour chez nous"),
    ("out", "19:15", "Oui, je pensais à un livre de cuisine et une bouteille de vin, il adore cuisiner"),
    ("in", "19:16", "Parfait, on partage. Je te fais un virement demain matin"),
    ("in", "19:30", "Autre chose, il faut prévenir Inès, elle n'est pas dans le groupe"),
    ("out", "19:32", "Je lui écris ce soir, elle rentre de Lyon jeudi en train"),
    ("in", "19:33", "Super. Et pas un mot à Hugo, c'est une surprise pour lui"),
    ("out", "19:35", "Promis, je ne dis rien à personne, même pas à mon frère"),
    ("in", "19:40", "On se retrouve devant le restaurant un quart d'heure avant ?"),
    ("out", "19:41", "Oui, parfait, je viens à vélo depuis le bureau"),
]


def clock_screen(screen, clock):
    """Returns `screen` with each message time on the clock named `clock`."""
    lines = []
    for line in screen["lines"]:
        match = message_times.MESSAGE_TIME.match(line["text"])
        text = CLOCKS[clock](match.group(1)) + (match.group(2) or "") if match else line["text"]
        lines.append(dict(line, text=text))
    return {**screen, "lines": lines}


def timed_read(screen, form):
    """Returns `screen` with each message time joined to the row that it ends, on its own line, or
    missing, as text recognition reads it."""
    if form == JOINED:
        return message_times.joined_screen(screen, CLOCK_TIME_LINE)[0]
    if form == MISSING:
        return {**screen, "lines": [line for line in screen["lines"] if not CLOCK_TIME_LINE.match(line["text"])]}
    return screen


def retimed_case(case_id, place, messages, before, next_text, clock, earlier_forms, last_form):
    """Returns a scrolled case on the clock named `clock`, whose earlier reads take the forms of
    `earlier_forms` in turn, and whose last read takes `last_form`."""
    case = scrolled_case(case_id, place, messages, before, next_text)
    earlier = [
        timed_read(clock_screen(screen, clock), earlier_forms[index % len(earlier_forms)])
        for index, screen in enumerate(case["earlier_screens"])
    ]
    return {**case, "screen": timed_read(clock_screen(case["screen"], clock), last_form), "earlier_screens": earlier}


def retimed_cases():
    flight, birthday, moving = conversation.FLIGHT, conversation.BIRTHDAY, conversation.MOVING
    jana, camila, lea = whatsapp("Jana Krüger"), whatsapp("Camila Duarte"), telegram("Léa Marchand")
    return [
        retimed_case("scr-retimed-01", jana, JANA_HIKE + [("in", "9:30", "Meine Schwester fragt, wie die Hütte heißt. Sie kommt vielleicht am Sonntag nach")], "Sie heißt ", "Falkenhütte", TWENTY_FOUR_HOUR, [JOINED], OWN_LINE),
        retimed_case("scr-retimed-02", jana, JANA_HIKE + [("in", "9:30", "Ich stehe vor dem Schlüsselkästchen und habe den Code vergessen, weißt du ihn noch?")], "Der Code ist ", "4071", TWENTY_FOUR_HOUR, [OWN_LINE], JOINED),
        retimed_case("scr-retimed-03", camila, CAMILA_PARTY + [("in", "15:20", "A Bia perguntou o número do sítio, ela vai colocar no GPS. Qual era mesmo?")], "É na Estrada do Ipê ", "880", TWENTY_FOUR_HOUR, [JOINED, OWN_LINE], MISSING),
        retimed_case("scr-retimed-04", camila, CAMILA_PARTY + [("in", "15:20", "Minha mãe quer saber em que cidade fica o sítio, ela não lembra")], "Fica em ", "Atibaia", TWENTY_FOUR_HOUR, [OWN_LINE, JOINED], JOINED),
        retimed_case("scr-retimed-05", lea, LEA_DINNER + [("in", "20:15", "Inès me demande le nom du restaurant, tu peux lui répondre ?")], "C'est au ", "Petit Tilleul", TWENTY_FOUR_HOUR, [JOINED], MISSING),
        retimed_case("scr-retimed-06", lea, LEA_DINNER + [("in", "20:15", "Le restaurant a appelé, ils veulent savoir à quelle heure on arrive")], "On arrive à ", "20h30", TWENTY_FOUR_HOUR, [OWN_LINE], JOINED),
        retimed_case("scr-retimed-07", FLIGHT, flight + [("in", "10:40", "Ok one more thing, what time do I land again? I deleted the email by accident 🙈")], "You land at ", "14:25", SPACED_TWELVE_HOUR, [JOINED], OWN_LINE),
        retimed_case("scr-retimed-08", FLIGHT, flight + [("in", "10:40", "My airline app logged me out and I can't find the flight number, do you still have it?")], "Yes, it is ", "KL 1394", SPACED_TWELVE_HOUR, [OWN_LINE], JOINED),
        retimed_case("scr-retimed-09", BIRTHDAY, birthday + [("in", "19:20", "Oye, ¿a qué hora era la reserva? Se me olvidó y el Marco me está preguntando")], "A las ", "21:30", JOINED_TWELVE_HOUR, [JOINED], MISSING),
        retimed_case("scr-retimed-10", BIRTHDAY, birthday + [("in", "19:20", "¿Cómo se llamaba el restorán? El Marco lo quiere buscar en el mapa")], "Se llama ", "La Higuera", JOINED_TWELVE_HOUR, [OWN_LINE, JOINED], OWN_LINE),
        retimed_case("scr-retimed-11", MOVING, moving + [("in", "11:30", "El conserje del edificio nuevo quiere el nombre del chofer, ¿cómo se llamaba?")], "Se llama ", "Rubén", SPACED_TWELVE_HOUR, [JOINED, OWN_LINE], MISSING),
        retimed_case("scr-retimed-12", MOVING, moving + [("in", "11:30", "Y la patente del camión, ¿te acuerdas? El conserje la necesita para abrir el portón")], "Es la ", "KTRV-52", JOINED_TWELVE_HOUR, [OWN_LINE], JOINED),
    ]


def top_cut_screen(screen):
    """Returns `screen` with only the end of its top row in the chat, without its first words."""
    rows = [
        line for line in screen["lines"]
        if line["frame"][1] >= conversation.CHAT_TOP and line["frame"][0] >= conversation.COLUMN_LEFT
        and len(line["text"].split()) >= MIN_TOP_ROW_WORDS
    ]
    top = min(rows, key=lambda line: (line["frame"][1], line["frame"][0]))
    cut_words = top["text"].split(" ")[:TOP_CUT_WORDS]
    cut_px = (top["frame"][2] - top["frame"][0]) * len(" ".join(cut_words) + " ") // len(top["text"])
    cut = {"text": top["text"].split(" ", TOP_CUT_WORDS)[-1], "frame": [top["frame"][0] + cut_px, *top["frame"][1:]]}
    return {**screen, "lines": [cut if line is top else line for line in screen["lines"]]}


def top_cut_cases():
    return [
        {**case, "id": case["id"].replace("scrolled", "topcut"), "screen": top_cut_screen(case["screen"])}
        for case in scrolled_cases()
    ]


def quote(sender, text):
    return {"preview": [sender, text]}


def quote_cases():
    flight, birthday, moving, swim = conversation.FLIGHT, conversation.BIRTHDAY, conversation.MOVING, conversation.SWIM
    landing = quote("Jonas Weber", "It is KL 1394 on Friday, it lands at 14:25.")
    reservation = quote("Beatriz Solano", "Reservé en La Higuera, calle Olmedo 214, a las 21:30,")
    truck = quote("Felipe Araya", "Llega a las 8:30 a tu depa.")
    pool = quote("Hana Okafor", "It is at the Corwin Aquatic Center this time,")
    return [
        scrolled_case("scr-quote-01", FLIGHT, flight + [("in", "10:40", "Wait, is this still right? Mom wants to know when to leave home", landing)], "Yes, it still lands at ", "14:25"),
        scrolled_case("scr-quote-02", FLIGHT, flight + [("in", "10:40", "Mom asks for the flight number, which one was it?", landing)], "It is ", "KL 1394"),
        scrolled_case("scr-quote-03", BIRTHDAY, birthday + [("in", "19:20", "¿Sigue a esa hora? El Marco quiere saber", reservation)], "Sí, sigue a las ", "21:30"),
        scrolled_case("scr-quote-04", BIRTHDAY, birthday + [("in", "19:20", "¿Cómo se llamaba el lugar? No lo encuentro en el mapa", reservation)], "Se llama ", "La Higuera"),
        scrolled_case("scr-quote-05", MOVING, moving + [("in", "11:30", "¿Esto sigue en pie para el sábado? El conserje pregunta la hora", truck)], "Sí, llega a las ", "8:30"),
        scrolled_case("scr-quote-06", SWIM, swim + [("in", "9:40", "Wait, which pool was it again? The Petrov kids are asking", pool)], "It is at the ", "Corwin Aquatic Center"),
    ]


def build():
    cases = scrolled_cases() + switched_cases() + stale_cases() + visible_cases() + timed_cases() + top_cut_cases() + quote_cases() + ticked_cases() + retimed_cases()
    with CASES_PATH.open("w", encoding="utf-8") as file:
        for case in cases:
            file.write(json.dumps(case, ensure_ascii=False) + "\n")
    print(f"wrote {len(cases)} cases to {CASES_PATH.name}")


# The check: a port of ConversationLines of typealike_core/src/screen/conversation.rs on top of the
# port of the line pick in conversation_gen.py.

CASE_KEYS = conversation.CASE_KEYS | {"earlier_screens", "screen_gap_seconds"}
HALVES_OF_DAY = {"am", "pm"}
FIRST_MESSAGE_SYMBOL = 0x2600
TIME_AT_END = re.compile(r"^(.*\S) \d{1,2}:\d{2}(?: ?[AP]M)?$")


def is_time(word):
    hours, separator, rest = word.partition(":")
    minutes, half_of_day = rest[:2], rest[2:]
    digits = hours + minutes
    return bool(separator) and 1 <= len(hours) <= 2 and len(minutes) == 2 and digits.isascii() and digits.isdigit() and half_of_day.lower() in HALVES_OF_DAY | {""}


def is_mark_character(character):
    is_sign = not character.isalnum() and character not in conversation.PLAIN_PUNCTUATION and ord(character) < FIRST_MESSAGE_SYMBOL
    return character.isupper() or character.islower() or is_sign


def is_mark(word):
    is_lowercase_word = len(word) == 2 and word.isalpha() and any(character.islower() for character in word)
    return 1 <= len(word) <= 2 and not is_lowercase_word and all(is_mark_character(character) for character in word)


def ends_with_time(text):
    words = text.split(" ")
    if words[-1].lower() in HALVES_OF_DAY:
        words.pop()
    return bool(words) and is_time(words[-1])


def without_mark_after_time(text):
    """The text that tells that two reads show the same line: `text` without the check marks after
    the time at its end."""
    rest, separator, last = text.rpartition(" ")
    is_mark_after_time = separator and is_mark(last) and last.lower() not in HALVES_OF_DAY and ends_with_time(rest)
    return rest if is_mark_after_time else text


def lines_above_caret(screen):
    field = screen["field"]
    caret = screen["caret"] or field
    left, right = field[0], field[2]
    for line in screen["lines"]:
        frame = line["frame"]
        if frame[0] < field[2] and field[0] < frame[2]:
            left, right = min(left, frame[0]), max(right, frame[2])
    copies = set()
    lines = []
    for line in screen["lines"]:
        frame = line["frame"]
        key = (line["text"], tuple(frame))
        is_above = (frame[1] + frame[3]) // 2 < (caret[1] + caret[3]) // 2
        if frame[0] < right and left < frame[2] and is_above and not conversation.is_inside(frame, field) and key not in copies:
            copies.add(key)
            lines.append(line)
    lines.sort(key=lambda line: (line["frame"][1], line["frame"][0]))
    return lines


def without_time_at_end(text):
    """`text` without the time at its end and the check marks after it, or None when it does not
    end with a time."""
    words = without_mark_after_time(text).split(" ")
    if words[-1].lower() in HALVES_OF_DAY:
        words.pop()
    if not words or not is_time(words[-1]):
        return None
    return " ".join(words[:-1]).rstrip()


def line_forms(line):
    return without_mark_after_time(line["text"]), without_time_at_end(line["text"]), line["frame"][0]


def is_same_line(forms, other):
    """Whether two reads show the same line: the same text, or the same row where only one of them
    ends with a time."""
    text, without_time, left = forms
    other_text, other_without_time, other_left = other
    is_joined_time = without_time == other_text or other_without_time == text
    return text == other_text or (abs(left - other_left) <= MAX_LEFT_EDGE_SHIFT and is_joined_time)


def is_shown(line, shown_forms):
    forms = line_forms(line)
    return any(is_same_line(forms, other) for other in shown_forms)


def follow_reads(case):
    """Returns the screen that the prompt reads after the reads of the case, and for each read after
    the first whether it continued the conversation of the reads before it."""
    reads = case.get("earlier_screens", []) + [case["screen"]]
    gap = case.get("screen_gap_seconds", SCREEN_GAP)
    seen = []
    continued = []
    for index, screen in enumerate(reads):
        now = (index + 1 - len(reads)) * gap
        shown = lines_above_caret(screen)
        shown_forms = [line_forms(line) for line in shown]
        seen = [(line, seen_at) for line, seen_at in seen if now - seen_at <= MAX_LINE_AGE]
        shared = {
            without_mark_after_time(line["text"]) for line, _ in seen
            if len(without_mark_after_time(line["text"])) >= MIN_SHARED_LINE_CHARS and is_shown(line, shown_forms)
        }
        if index:
            continued.append(len(shared) >= MIN_SHARED_LINES)
        if len(shared) < MIN_SHARED_LINES:
            seen = []
        seen = [(line, seen_at) for line, seen_at in seen if not is_shown(line, shown_forms)] + [(line, now) for line in shown]
    screen = case["screen"]
    shown_forms = [line_forms(line) for line in lines_above_caret(screen)]
    scrolled_past = [line for line, seen_at in seen if -seen_at <= MAX_LINE_AGE and not is_shown(line, shown_forms)]
    bottom = min([line["frame"][1] for line in screen["lines"]] + [screen["field"][1]])
    stacked = []
    for line in reversed(scrolled_past):
        frame = line["frame"]
        stacked.append({"text": line["text"], "frame": [frame[0], bottom - (frame[3] - frame[1]), frame[2], bottom]})
        bottom -= frame[3] - frame[1]
    return {**screen, "lines": stacked + screen["lines"]}, continued


def changes_mark(case):
    """Whether a line of the last read of `case` shows a line of an earlier read with other check
    marks after its time."""
    last = {(without_mark_after_time(line["text"]), line["text"]) for line in case["screen"]["lines"]}
    earlier = {(without_mark_after_time(line["text"]), line["text"]) for screen in case["earlier_screens"] for line in screen["lines"]}
    return any(key == other_key and text != other_text for key, text in last for other_key, other_text in earlier)


def changes_time_form(case):
    """Whether a read of `case` shows a message with its time joined to its last row, and a later
    read shows that row without the time."""
    reads = case["earlier_screens"] + [case["screen"]]
    for index, screen in enumerate(reads):
        rows = {line["text"] for line in screen["lines"]}
        later = {line["text"] for read in reads[index + 1:] for line in read["lines"]}
        joined = {match.group(1) for text in rows for match in [TIME_AT_END.match(text)] if match}
        own = {text for text in rows if not TIME_AT_END.match(text)}
        later_joined = {match.group(1) for text in later for match in [TIME_AT_END.match(text)] if match}
        if joined & later or own & later_joined:
            return True
    return False


def holds_fact(case, lines):
    return any(conversation.holds_fact(case, line["text"]) for line in lines)


def check_case(group, case, problems):
    """Checks the reads of `case` for its group, and returns the screen tokens and the fact distance."""
    earlier = case.get("earlier_screens", [])
    taller, continued = follow_reads(case)
    ranked = conversation.ranked_candidates({**case, "screen": taller})
    distance = conversation.fact_distance(case, ranked)
    kept = any(conversation.holds_fact(case, text) for text in conversation.kept_texts(ranked, SCREEN_TOKENS))
    is_in_last = holds_fact(case, case["screen"]["lines"])
    is_in_earlier = any(holds_fact(case, screen["lines"]) for screen in earlier)
    adds_lines = len(taller["lines"]) > len(case["screen"]["lines"])
    gap = case.get("screen_gap_seconds", SCREEN_GAP)
    expected = {
        "scrolled": not is_in_last and is_in_earlier and all(continued) and kept,
        "switched": is_in_last and not is_in_earlier and not any(continued) and not adds_lines,
        "stale": not is_in_last and is_in_earlier and gap > MAX_LINE_AGE and not adds_lines,
        "visible": is_in_last and all(continued) and adds_lines and kept,
        "timed": not is_in_last and is_in_earlier and all(continued) and kept,
        "topcut": not is_in_last and is_in_earlier and all(continued) and kept,
        "quote": is_in_last and is_in_earlier and all(continued) and adds_lines and kept,
        "ticked": not is_in_last and is_in_earlier and all(continued) and kept and changes_mark(case),
        "retimed": not is_in_last and is_in_earlier and all(continued) and kept and changes_time_form(case),
    }[group]
    if not earlier or not expected:
        problems.append(f"{case['id']}: in last {is_in_last}, in earlier {is_in_earlier}, continued {continued}, adds lines {adds_lines}, kept at {SCREEN_TOKENS} {kept}")
    if any(screen["field"] != case["screen"]["field"] for screen in earlier):
        problems.append(f"{case['id']}: an earlier read has another field")
    return sum(conversation.estimated_tokens(text) for text in ranked), distance


def check():
    groups = {}
    ids = set()
    problems = []
    for number, raw in enumerate(CASES_PATH.read_text(encoding="utf-8").splitlines(), 1):
        case = json.loads(raw)
        unknown = set(case) - CASE_KEYS
        if unknown:
            problems.append(f"line {number}: unknown keys {sorted(unknown)}")
        if case["id"] in ids:
            problems.append(f"line {number}: duplicate id {case['id']}")
        ids.add(case["id"])
        groups.setdefault(case["id"].split("-")[1], []).append(case)
    print(f"{len(ids)} cases")
    for group, cases in groups.items():
        stats = [check_case(group, case, problems) for case in cases]
        spanish = sum(1 for case in cases if conversation.SPANISH_WORDS & set(re.findall(r"\w+", (case["before"] + " " + case["next"]).lower())))
        reads = [len(case["earlier_screens"]) for case in cases]
        print(f"{group:8} {len(cases):3} cases, {spanish:2} in Spanish, earlier reads {sorted(reads)}, prompt screen tokens median {statistics.median(tokens for tokens, _ in stats):.0f}")
        print(f"         fact distance from the caret (estimated tokens): {[distance for _, distance in stats]}")
    for problem in problems:
        print("PROBLEM:", problem)
    return not problems


if __name__ == "__main__":
    if sys.argv[1:] == ["--check"]:
        sys.exit(0 if check() else 1)
    build()
