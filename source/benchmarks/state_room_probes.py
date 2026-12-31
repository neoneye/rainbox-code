"""C. Replay the export room with the model's own writes from the first message."""
import argparse
from copy import deepcopy
from functools import partial
import json
import re
from math import ceil
from pathlib import Path
from statistics import median

from benchmarks.modify_state import CASES, Conflict, Room, dispatch, prefix
from benchmarks.room_state_fixtures import EXPORT, build
from benchmarks.state_room import Turn, decide, step
from benchmarks.state_writer import MODELS
from benchmarks.state_writer_probes import LOCAL, Recording
from llm.systemone import verify_local

FIXTURE = Path(__file__).parent / "fixtures" / "state_room.jsonl"
CHECKPOINTS = (40, 46, 58, 60, 69, 330)


def identity(item, reference=False):
    # A keyed preview files by source number. C keys them by file number.
    # Normalize only A's reference keys, preserving the full requirement text.
    key = item.key
    if reference and item.subject == "preview" and key == f"file-{item.source}":
        match = re.search(r"\bfile (\d+)\b", item.value)
        if match:
            key = "file-" + match[1]
    return f"{item.subject}.{key}"


def snapshot(room, *, reference=False):
    result = {identity(i, reference): i.value for i in room.active.values()}
    if len(result) != len(room.active):
        raise ValueError("duplicate key")
    return result


def effects(room, source, *, reference=False):
    """Include operation, kind, subject, target provenance and value in scoring."""
    result = set()
    for change in room.log[source].changes:
        if change.target:
            item = room.history[change.target]
            target = item.source
        else:
            item = next(i for i in room.history.values()
                        if i.source == source and i.subject == change.subject and i.key == change.key)
            target = 0
        result.add((change.op, item.kind, identity(item, reference), target, change.value))
    return result


def delta(before, after):
    return {(key, after.get(key)) for key in before.keys() | after.keys()
            if before.get(key) != after.get(key)}


def simulate(actor, messages=None):
    """No answer key, future messages, headings or summaries in the actor path."""
    if messages is None:
        messages = build(EXPORT, 330).messages[:330]
    room, forks, events = Room(), {}, []
    previous = ""
    for msg in messages:
        n = msg["id"]
        if msg["sender"] == "human":
            turn = Turn(f"m{n}", n, msg["text"], previous, msg.get("revision", 1))
            observation = step(room, turn, actor)
            events.append(dict(observation, source=n, state=snapshot(room),
                               changes=sorted(effects(room, n))))
            previous = ""
        elif (msg.get("reply_result") or {}).get("type") == "Err":
            room.observe(f"m{n}", {"status": "failed", "detail": msg["text"]})
            previous = ""
        else:
            previous = msg["text"]
        if n in CHECKPOINTS:
            forks[n] = deepcopy(room)
    return room, forks, events


def measure(forks, events):
    # Build labeled reference only after inference. Compare semantic fields,
    # since a divergence can renumber every subsequent item.
    reference, _ = prefix(330)
    expected = Room()
    hits = needed = wrong = drift = 0
    mismatches = []
    for event in events:
        n = event["source"]
        expected.commit(reference.log[n], expected.version)
        target = snapshot(expected, reference=True)
        wanted, got = effects(expected, n, reference=True), set(event["changes"])
        hits += len(wanted & got)
        needed += len(wanted)
        wrong += len(got - wanted)
        if wanted != got:
            mismatches.append((n, sorted(wanted - got), sorted(got - wanted)))
        drift += target != event["state"]
    matches = {n: snapshot(r) == snapshot(prefix(n)[0], reference=True) for n, r in forks.items()}
    return dict(matched=hits, required=needed, wrong=wrong, divergent_turns=drift,
                errors=mismatches, checkpoints=matches,
                unchecked=[r["source"] for r in events if r["disposition"] == "unchecked"])


def branch(forks, case, actor):
    room = deepcopy(forks[case.cutoff])
    turn = Turn("end_" + case.name, case.cutoff + 1, case.request)
    observation = step(room, turn, actor)
    return room, turn, observation


def binding(room, turn):
    """Probe the dispatcher in isolation. No model selection of the tool here."""
    names = set(turn.text.lower().split()) & {"export", "preview"}
    if len(names) != 1:
        return "clarify"
    try:
        action = "try_export" if "export" in names else "adjust_preview"
        return dispatch(room, room.version, action, {}, bind=True)["args"]
    except Conflict as exc:
        return str(exc)


def run(tape, model, trace=False):
    actor = partial(decide, tape, model)
    room, forks, events = simulate(actor)
    print(model, json.dumps(measure(forks, events)))
    if trace:
        for event in events:
            print(json.dumps(event))
    times = sorted(r["ms"] for r in events)
    print("history", len(events), "calls", sum(r["input"] or 0 for r in events),
          "input", median(times), "median ms", times[ceil(.95 * len(times)) - 1], "p95 ms",
          "first gap", room.gap, "observations", list(room.observations))
    for case in CASES:
        end, turn, obs = branch(forks, case, actor)
        print(case.name, obs["action"], binding(end, turn))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--run", type=Path)
    mode.add_argument("--replay", type=Path)
    parser.add_argument("--trace", action="store_true")
    args = parser.parse_args()
    if args.run and FIXTURE.parent.resolve() in args.run.resolve().parents:
        parser.error("keep live runs outside fixtures")
    tape = Recording(args.run or args.replay or FIXTURE, live=bool(args.run))
    for model in MODELS:
        if args.run:
            verify_local(LOCAL, model)
        run(tape, model, args.trace)


if __name__ == "__main__":
    main()
