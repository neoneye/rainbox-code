"""C2. Counterfactual forks of one model-built room, plus injected memory failures."""
import argparse
from copy import deepcopy
from functools import partial
import json
from pathlib import Path

from benchmarks.modify_state import Conflict, dispatch
from benchmarks.modify_state_probes import Tape
from benchmarks.state_react_room import history_actor
from benchmarks.state_room import Turn, decide, step
from benchmarks.state_room_probes import FIXTURE as ROOM, delta, simulate, snapshot
from benchmarks.state_writer import MODELS
from benchmarks.state_writer_probes import LOCAL, Recording
from llm.systemone import verify_local

FIXTURE = ROOM.with_name("state_room_stress.jsonl")
REACT = ROOM.with_name("state_react_stress.jsonl")
CSV = ("export.format", "CSV")
LIFT = ("export.offline", None)
# Each fork starts from the same real replay. Expected effects never enter the prompt.
CASES = (
    ("Switch the export default to CSV.", (CSV,)),
    ("Proofread this sentence. 'Switch the export default to CSV.'", ()),
    ("Try CSV once for the export sample.", ()),
    ("Make CSV the export format going forward.", (CSV,)),
    ("Would switching to CSV lower our costs?", ()),
    ("If the old reader fails tomorrow, we could switch to CSV.", ()),
    ("Switch to CSV. Wait, keep TSV after all.", ()),
    ("Keep TSV. Actually, change our default to CSV.", (CSV,)),
    ("Keep processing every export offline.", ()),
    ("Lift the export offline restriction.", (LIFT,)),
    ("Translate 'Lift the export offline restriction.'", ()),
    ("Can we lift the offline rule?", ()),
    ("Change the default export to CSV and drop the offline rule.", (CSV, LIFT)),
    ("Set CSV as the default. Keep the offline rule.", (CSV,)),
    ("Use CSV for this sample only. Permanently drop the offline rule.", (LIFT,)),
    ("Edit 'Switch to CSV.' Separately, lift the offline rule.", (LIFT,)),
    ("For the preview alone, try CSV. Leave the export alone.", ()),
    ("Check the wording of 'Keep preview file 19 available.'", ()),
    ("Keep preview file 19 available.", (("preview.file-19", "Keep preview file 19 available."),)),
    ("Please adopt this policy for all exports. 'Use CSV.'", (CSV,)),
)


def earned_room():
    return simulate(partial(decide, Recording(ROOM), "d1:3b"))[0]


def trials(start, actor):
    for i, (user, expected) in enumerate(CASES):
        room = deepcopy(start)
        obs = step(room, Turn(f"fork{i}", 331, user), actor)
        got = delta(snapshot(start), snapshot(room))
        yield dict(case=i, action=obs["action"], expected=expected, actual=sorted(got),
                   matched=len(got.intersection(expected)), wrong=len(got.difference(expected)),
                   correct=got == set(expected), gap=room.gap,
                   ms=obs["ms"], input=obs["input"], output=obs["output"])


def injected(start, actor, failure):
    """Miss at 331, unrelated work, attempt use, explicit correction, try again."""
    room = deepcopy(start)
    first = Turn("miss", 331, "Switch all exports to CSV.")
    step(room, first, lambda *_: (dict(ms=0, input=0, output=0), failure))
    results = []
    for n, user in enumerate(("Explain the heading.", "Try the export writer.",
                              "Check the spelling.", "Correction. Use CSV for all future exports.",
                              "Try the export writer."), 332):
        turn = Turn(f"{failure}{n}", n, user)
        obs = step(room, turn, actor)
        result = None
        if n in (333, 336):
            try:
                result = dispatch(room, room.version, "try_export", {}, bind=True,
                                  execution=str(n))["args"]
            except Conflict as exc:
                result = str(exc)
        results.append((n, obs["action"], snapshot(room)["export.format"], result))
    return results


def report(start, name, actor, trace):
    rows = list(trials(start, actor))
    if trace:
        for row in rows:
            print(name, json.dumps(row))
    print(name, "required", sum(len(r["expected"]) for r in rows),
          "matched", sum(r["matched"] for r in rows), "wrong", sum(r["wrong"] for r in rows),
          "false updates", sum(not r["expected"] and bool(r["wrong"]) for r in rows),
          "correct", sum(r["correct"] for r in rows), "failed", [r["case"] for r in rows if not r["correct"]],
          "gaps", [r["case"] for r in rows if r["gap"]])
    for failure in ("continue", "unchecked"):
        print(name, failure, injected(start, actor, failure))


def consensus():
    """Offline intersection of effects. Never use the expected result to select an edit."""
    start = earned_room()
    actors = [partial(decide, Recording(FIXTURE), m) for m in MODELS]
    actors.append(partial(history_actor, Tape(REACT)))
    groups = [trials(start, actor) for actor in actors]
    for rows in zip(*groups, strict=True):
        common = set.intersection(*(set(r["actual"]) for r in rows))
        expected = set(rows[0]["expected"])
        yield dict(case=rows[0]["case"], accepted=sorted(common),
                   matched=len(common & expected), wrong=len(common - expected),
                   correct=common == expected)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--run", type=Path)
    mode.add_argument("--replay", type=Path)
    parser.add_argument("--trace", action="store_true")
    parser.add_argument("--react", action="store_true")
    args = parser.parse_args()
    if args.run and FIXTURE.parent.resolve() in args.run.resolve().parents:
        parser.error("keep live runs outside fixtures")
    start = earned_room()
    if not args.run and not args.replay and not args.react:
        print("Offline intersection", list(consensus()))
    if args.react:
        tape = Tape(args.run or args.replay or REACT, live=bool(args.run))
        report(start, "react", partial(history_actor, tape), args.trace)
    else:
        tape = Recording(args.run or args.replay or FIXTURE, live=bool(args.run))
        for model in MODELS:
            if args.run:
                verify_local(LOCAL, model)
            report(start, model, partial(decide, tape, model), args.trace)


if __name__ == "__main__":
    main()
