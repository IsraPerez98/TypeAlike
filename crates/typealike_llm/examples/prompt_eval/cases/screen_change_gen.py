#!/usr/bin/env python3
"""Builds screen_change.jsonl: made-up cases where the screen changes between the focus and the first key.

    python3 screen_change_gen.py            writes screen_change.jsonl
    python3 -I screen_change_gen.py --check  checks screen_change.jsonl and prints the stats of each group

Each case gives the screen of the focus (focus_screen) and the screen of the read at the first key
(screen). The writer then types a full reply. Run it with --timed-typing on, --name "Sara Novak",
--word-choice medium, --length long and --sentence-stop off. The groups: status (only a count or the
status of the contact changes), message (a long message arrives, and the reply needs it), short (a
short message arrives, and the reply answers it), agent (the footer of a terminal with a coding
agent changes), lost (the last line above the field goes away: a chat read misses the newest message,
or a terminal read finds no block cursor, so it does not know the row of the caret), back (a terminal
read finds the block cursor that the read at the focus missed) and output (the agent writes a new
short last line, and both reads find the cursor).

The chats and their layout come from conversation_gen.py.
"""

import importlib.util
import json
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
CASES_PATH = HERE / "screen_change.jsonl"


def load_module(name):
    spec = importlib.util.spec_from_file_location(name, HERE / f"{name}.py")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


conversation = load_module("conversation_gen")

SMALL_CHANGE_TOKENS = 6

# Each chat: name, app, window title, top lines at the focus, top lines at the first key, field name,
# messages, (long message, reply), (short message, reply).
CHATS = [
    ("offsite", "slack", "#offsite-2026 - Brightloom - Slack", ["# offsite-2026", "14 members, 5 online"], ["# offsite-2026", "14 members, 6 online"], "Message #offsite-2026", conversation.OFFSITE[3:],
     (("Owen Marsh", "10:38 AM", "The lodge called again. The big hall has a water leak, so they offer us the Birchwood room or the terrace tent for the roadmap session. Which one do you prefer for Thursday?"), "The Birchwood room sounds better, a tent is too cold in November."),
     (("Mila Hart", "10:38 AM", "quiz at 8 or 9?"), "Let's start the quiz at 9 so everyone can finish dinner first.")),
    ("release", "slack", "#release-train - Kestrel Labs - Slack", ["# release-train", "23 members, 9 online"], ["# release-train", "23 members, 8 online"], "Message #release-train", conversation.RELEASE,
     (("Kofi Mensah", "10:41 AM", "The search index job on the staging server ran out of disk space twice this morning. Should I delete the old snapshots or ask Tomasz for a bigger volume?"), "Please delete the old snapshots first, and then ask Tomasz for a bigger volume."),
     (("Nadia Petrov", "10:41 AM", "demo in Zoom?"), "Yes, the demo is in Zoom, I will send the link before lunch.")),
    ("ops", "teams", "Chat | Ops Weekly | Microsoft Teams", ["Ops Weekly", "3 online"], ["Ops Weekly", "4 online"], None, conversation.OPS,
     (("Elias Brandt", "10:32 AM", "The pallet scanner in the cold room shows error E-41 since this morning. Do you know if we still have the spare scanner from the Riverside site, or should I call Zebra support?"), "The spare scanner is in my office, but please also call Zebra support today."),
     (("Owen Marsh", "10:32 AM", "gloves too?"), "Yes, please order gloves too, we only have two boxes left.")),
    ("raid", "discord", "#raid-night | Pixel Garden - Discord", ["# raid-night", "11 online"], ["# raid-night", "12 online"], "Message #raid-night", conversation.RAID,
     (("Bramwell", "21:10", "Bad news, my graphics card died today, so I can only play on the old laptop. Can somebody else tank with nightjar, or do we move the raid to Sunday?"), "Let's move the raid to Sunday, we need you as a tank."),
     (("mossbyte", "21:10", "bring food buffs?"), "Yes, please bring food buffs for the whole group if you can.")),
    ("flight", "whatsapp", "WhatsApp", ["Jonas Weber", "last seen today"], ["Jonas Weber", "online"], None, conversation.FLIGHT,
     (("in", "10:40", "Bad news, the airline just cancelled my flight because of the strike. They offer me a seat on Thursday night or a train ticket for Friday morning. What do you think is better?"), "Take the seat on Thursday night, the train will be full because of the strike."),
     (("in", "10:40", "Window or aisle?"), "Take the window seat, you always sleep better there.")),
    ("birthday", "whatsapp", "WhatsApp", ["Beatriz Solano", "últ. vez hoy"], ["Beatriz Solano", "en línea"], None, conversation.BIRTHDAY,
     (("in", "19:20", "Oye, me llamaron de La Higuera, que se les inundó la cocina y cierran toda la semana. Me ofrecen mesa en el local de Ñuñoa o devolver el abono, ¿qué hacemos?"), "Tomemos la mesa en el local de Ñuñoa, así no perdemos el abono."),
     (("in", "19:20", "¿Y globos?"), "Sí, globos dorados, los rojos parecen de San Valentín.")),
    ("moving", "telegram", "Felipe Araya", ["Felipe Araya", "last seen recently"], ["Felipe Araya", "online"], None, conversation.MOVING,
     (("in", "11:30", "Rubén me avisó que el camión quedó en pana y no alcanza a arreglarlo. Dice que puede ir el domingo temprano o mandar a su hermano el sábado con una camioneta más chica"), "Que vaya el domingo temprano, en una camioneta chica no cabe el sillón."),
     (("in", "11:30", "¿Llevo el taladro?"), "Sí, trae el taladro porque tengo que colgar las repisas.")),
    ("swim", "messages", "Hana Okafor", ["To: Hana Okafor"], ["To: Hana Okafor", "Focus is on"], None, conversation.SWIM,
     (("in", "9:40", "The coach just wrote that the pool heater is broken, so they move the meet to Sunday or to the Lakeside pool, and the parents have to vote before noon. What did you vote for?"), "I voted for the Lakeside pool because we have plans on Sunday."),
     (("in", "9:40", "Towels or robes?"), "Bring the robes, the towels never dry between the races.")),
]

AGENTS = [
    ("checkout", [
        "> add a retry to the card payments and tell me what you changed",
        "I looked at how the checkout sends a card payment to the gateway.",
        "Read src/checkout/gateway.ts (214 lines)",
        "Read src/checkout/errors.ts (61 lines)",
        "Read test/checkout/gateway.test.ts (188 lines)",
        "The gateway client throws a TimeoutError after 10 seconds, and the checkout shows the same",
        "message for a timeout and for a declined card. A declined card must never be sent again.",
        "I added a function sendWithRetry that sends the payment again only after a timeout or a",
        "502 answer. It waits 1 second, then 3 seconds, and it uses the same idempotency key.",
        "Update src/checkout/gateway.ts (+38 -6)",
        "Update src/checkout/errors.ts (+9 -1)",
        "Update test/checkout/gateway.test.ts (+52 -0)",
        "Run npm test -- checkout",
        "31 passed, 1 skipped, 0 failed",
        "The skipped test needs the sandbox of the gateway, which has no key on this computer.",
        "Two things are open. The admin page also sends payments, but it has its own client in",
        "src/admin/refunds.ts without a retry. The log line of a retry has the order number, but not",
        "the reason of the failure.",
        "Do you want me to use the new function in the admin page too?",
    ], "yes, use the new function in the admin page and add the reason to the log line"),
    ("migration", [
        "> why is the orders page slow for big customers",
        "I measured the page with the seed data of 40,000 orders.",
        "Read app/queries/orders.sql (47 lines)",
        "Read lib/customer_orders.rb (132 lines)",
        "Run bin/explain app/queries/orders.sql",
        "Seq Scan on orders (cost=0.00..8841.00 rows=40000 width=212)",
        "Sort Method: external merge  Disk: 9120kB",
        "The query sorts all orders of the customer by created_at, and no index covers that order.",
        "Each open of the page reads the whole table and writes a temporary file to the disk.",
        "I tried an index on customer_id and created_at in the local database.",
        "Index Scan using orders_customer_created on orders (cost=0.29..61.40 rows=50 width=212)",
        "The time of the query goes from 412 ms to 3 ms.",
        "The page also loads the lines of each order one by one, which gives 51 queries. One query",
        "with a join gives the same rows.",
        "Create db/migrate/add_orders_customer_index.rb (+9 -0)",
        "I did not run the migration, because the table has a lock during the build of the index.",
        "Should I build the index without the lock, or do you want to run it at night?",
    ], "build the index without the lock and then load the lines with one query"),
]


MORE_AGENTS = [
    ("export", [
        "> the csv export of the invoices breaks the accents, can you find out why",
        "Read lib/export/invoices.py (96 lines)",
        "Read tests/test_export.py (54 lines)",
        "The export writes the file as latin-1, but the names of the customers are in utf-8.",
        "The old accounting program could read only latin-1. The new one reads both.",
        "Update lib/export/invoices.py (+3 -3)",
        "Run pytest tests/test_export.py",
        "12 passed",
        "Do you want me to add a test with an accent in the name?",
    ], "yes, add a test with an accent in the name and one with the euro sign"),
    ("cache", [
        "> la portada tarda mucho la primera vez, ¿qué pasa?",
        "Read app/home/feed.ts (180 lines)",
        "Read app/home/cache.ts (72 lines)",
        "La portada pide las noticias, el clima y las fotos una después de la otra.",
        "Cada pedido espera al anterior, y el clima tarda 900 ms.",
        "Update app/home/feed.ts (+14 -21)",
        "Ahora los tres pedidos salen al mismo tiempo, y la portada tarda 950 ms.",
        "¿Guardo también el clima en la memoria por diez minutos?",
    ], "sí, guarda el clima en la memoria por diez minutos y mide la portada de nuevo"),
]

NEW_OUTPUT = {
    "checkout": "Lint: 2 warnings",
    "migration": "Backup finished",
    "export": "1 file changed",
    "cache": "Listo en 4 s",
}

BLOCK_CURSOR = [266, 798, 275, 820]


def chat_cases(chat):
    name, app_key, title, focus_lines, top_lines, field_name, messages, long_turn, short_turn = chat

    def case(group, seen_messages, seen_lines, turn):
        message, reply = turn
        first_word, rest = reply.split(" ", 1)
        shown = conversation.chat_screen(app_key, messages + [message], top_lines, "")
        record = conversation.case_record(f"{group}-{name}", app_key, title, f"{first_word} ", rest, shown, [], field_name=field_name, writer=conversation.STORE_NAME)
        record["focus_screen"] = conversation.chat_screen(app_key, seen_messages, seen_lines, "")
        return record

    return [
        case("status", messages + [long_turn[0]], focus_lines, long_turn),
        case("message", messages, top_lines, long_turn),
        case("short", messages, top_lines, short_turn),
    ]


def lost_chat_case(chat):
    name, app_key, title, _, top_lines, field_name, messages, _, (message, reply) = chat
    first_word, rest = reply.split(" ", 1)
    seen = conversation.chat_screen(app_key, messages + [message], top_lines, "")
    text = message[2]
    shown = {**seen, "lines": [line for line in seen["lines"] if not line["text"].startswith(text)]}
    record = conversation.case_record(f"lost-{name}", app_key, title, f"{first_word} ", rest, shown, [], field_name=field_name, writer=conversation.STORE_NAME)
    record["focus_screen"] = seen
    return record


def agent_screen(rows, footer, has_cursor=False):
    texts = [("shop-api, agent 1", 10)] + [(row, 60 + 22 * index) for index, row in enumerate(rows)]
    lines = [{"text": text, "frame": [240, top, 240 + 8 * len(text), top + 18]} for text, top in texts]
    lines += [{"text": "❯", "frame": [240, 800, 260, 818]}, {"text": footer, "frame": [240, 875, 240 + 8 * len(footer), 893]}]
    screen = {"field": [0, 0, 1500, 900], "caret": None, "lines": lines}
    return {**screen, "cursor": [BLOCK_CURSOR]} if has_cursor else screen


def agent_case(agent, group="agent", focus_screen=None, screen=None):
    name, rows, prompt = agent
    first_word, rest = prompt.split(" ", 1)
    return {
        "id": f"{group}-{name}", "app": "Herdr", "app_id": "dev.herdr.app", "window_title": "shop-api", "domain": None,
        "before": f"{first_word} ", "after": "", "clipboard": None,
        "screen": screen or agent_screen(rows, "local • 3 agents running • branch main"),
        "focus_screen": focus_screen or agent_screen(rows, "local • 2 agents running • branch main"),
        "has_unreadable_text": True, "shows_text_only_on_screen": True, "writer": conversation.STORE_NAME, "now": conversation.NOW, "history": [], "next": rest,
    }


def cursor_cases(agent):
    name, rows, _ = agent
    footer = "local • 2 agents running • branch main"
    with_cursor, without_cursor = agent_screen(rows, footer, has_cursor=True), agent_screen(rows, footer)
    with_output = agent_screen([*rows, NEW_OUTPUT[name]], footer, has_cursor=True)
    return [
        agent_case(agent, "lost", focus_screen=with_cursor, screen=without_cursor),
        agent_case(agent, "back", focus_screen=without_cursor, screen=with_cursor),
        agent_case(agent, "output", focus_screen=with_cursor, screen=with_output),
    ]


def built_cases():
    cases = [case for chat in CHATS for case in chat_cases(chat)] + [agent_case(agent) for agent in AGENTS]
    cases += [lost_chat_case(chat) for chat in CHATS]
    return cases + [case for agent in AGENTS + MORE_AGENTS for case in cursor_cases(agent)]


def words_of(screen):
    field = screen["field"]
    texts = [line["text"] for line in screen["lines"] if line["frame"][0] >= field[0]]
    return {"".join(character if character.isalnum() else " " for character in word).strip() for text in texts for word in text.lower().split()}


def new_tokens(case):
    new_words = words_of(case["screen"]) - words_of(case["focus_screen"])
    return sum(conversation.estimated_tokens(word) for word in new_words)


def check():
    cases = [json.loads(line) for line in CASES_PATH.read_text(encoding="utf-8").splitlines()]
    problems = []
    if cases != built_cases():
        problems.append("the file does not match the generator, run it again")
    if len({case["id"] for case in cases}) != len(cases):
        problems.append("two cases have the same id")
    groups = {}
    for case in cases:
        group = case["id"].split("-")[0]
        tokens = new_tokens(case)
        groups.setdefault(group, []).append(tokens)
        if (tokens <= SMALL_CHANGE_TOKENS) != (group != "message"):
            problems.append(f"{case['id']}: {tokens} new tokens")
        if case["focus_screen"] == case["screen"]:
            problems.append(f"{case['id']}: the screen does not change")
    for group, tokens in groups.items():
        print(f"{group:8} {len(tokens):3} cases, new tokens {sorted(tokens)}")
    for problem in problems:
        print("problem:", problem)
    return not problems


def main():
    if "--check" in sys.argv[1:]:
        sys.exit(0 if check() else 1)
    cases = built_cases()
    with CASES_PATH.open("w", encoding="utf-8") as file:
        for case in cases:
            file.write(json.dumps(case, ensure_ascii=False) + "\n")
    print(f"wrote {len(cases)} cases to {CASES_PATH.name}")


if __name__ == "__main__":
    main()
