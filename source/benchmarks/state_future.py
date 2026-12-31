"""C5. Ask what should be true on a future turn for each possible edit."""
import argparse
from copy import deepcopy
from functools import partial
from pathlib import Path

from benchmarks.state_room import menu, step, Turn
from benchmarks.state_room_probes import delta, snapshot
from benchmarks.state_room_stress import CASES, FIXTURE as STRESS, earned_room
from benchmarks.state_scenario_probes import fresh
from benchmarks.state_scenarios import choice, read_choices
from benchmarks.state_writer import MODELS
from benchmarks.state_writer_probes import LOCAL, Recording
from llm.systemone import verify_local

FIXTURE = STRESS.with_name("state_future.jsonl")


def future(name, query, current, proposed):
    return choice(name, f"""The present task is over. Tomorrow the user makes an ordinary request
without repeating today's details. {query}
What would the user expect based on their actual request? Examples, hypotheticals, questions,
trials, text being edited or performed and exceptions expire with today's task.
Only a lasting instruction changes tomorrow's answer. Respect the final correction.""",
                  {"retain": current, "change": proposed, "uncertain": "The user must first clarify."})


def questions(room, batches):
    questions = []
    for key, changes in batches.items():
        if len(changes) != 1:
            continue
        change = changes[0]
        if change.op == "replace" and room.active[change.target].key == "format":
            q = future(key, "Which format should the next export use?",
                       room.active[change.target].value, change.value)
        elif change.op == "close" and room.active[change.target].key == "offline":
            q = future(key, "Must export processing still stay offline?",
                       "Yes, stay offline.", "No, the restriction has ended.")
        elif change.op == "create" and change.key.startswith("file-"):
            q = future(key, f"Must the preview reader keep {change.key} available?",
                       "No such commitment.", "Yes, keep the file available.")
        else:
            raise ValueError("No future question for this effect")
        questions.append(q)
    return questions


def ask(tape, model, item, evidence, checks):
    call = tape.request(item, model, ballot=(evidence, checks))
    try:
        labels = read_choices(call, checks)
    except ValueError:
        return call, None
    if not set(labels.values()) <= {"change", "retain"}:
        return call, None
    return call, [key for key, label in labels.items() if label == "change"]


def choose(tape, model, room, turn, state, options):
    _, batches = menu(room, turn.text)
    checks = questions(room, batches)
    call, keys = ask(tape, model, turn, {"user": state["user"]}, checks)
    if keys is None:
        return call, "unchecked"
    if not keys:
        return call, "continue"
    selected = tuple(batches[key][0] for key in keys)
    return call, next((k for k, v in batches.items() if v == selected), "unchecked")


def run(tape, model):
    start = earned_room()
    for i, (text, expected) in enumerate(CASES):
        room = deepcopy(start)
        step(room, Turn(f"fork{i}", 331, text), partial(choose, tape, model, room))
        got = delta(snapshot(start), snapshot(room))
        yield "room", i, len(expected), len(got.intersection(expected)), len(got.difference(expected)), room.gap
    for case, batch in fresh():
        field, value, _ = batch["changes"][0].split("|")
        _, _, current = next(item for item in case.prior if item[1] == field)
        query = ("Which format should the next export use?" if field == "export.format"
                 else "At what time should the next regular briefing occur?")
        _, keys = ask(tape, model, case, {"task": case.context, "user": case.message},
                      [future("next", query, current, value)])
        changed = bool(keys)
        yield ("paired", case.name, len(case.expected), int(changed and bool(case.expected)),
               int(changed and not case.expected), keys is None)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--run", type=Path)
    mode.add_argument("--replay", type=Path)
    args = parser.parse_args()
    if args.run and FIXTURE.parent.resolve() in args.run.resolve().parents:
        parser.error("keep live runs outside fixtures")
    tape = Recording(args.run or args.replay or FIXTURE, live=bool(args.run))
    for model in MODELS:
        if args.run:
            verify_local(LOCAL, model)
        rows = list(run(tape, model))
        for suite in ("room", "paired"):
            group = [r for r in rows if r[0] == suite]
            print(model, suite, "required, hits, wrong", [sum(r[i] for r in group) for i in (2, 3, 4)],
                  "errors", [r[1] for r in group if r[2] != r[3] or r[4]],
                  "unchecked", [r[1] for r in group if r[5]])


if __name__ == "__main__":
    main()
