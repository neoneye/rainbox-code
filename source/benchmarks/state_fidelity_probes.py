"""B10. Replay fidelity controls and audit B8 Direct changes in one call per turn."""
import argparse
import json
from collections import Counter
from math import ceil
from pathlib import Path
from statistics import median

from benchmarks import state_adherence_probes as b8
from benchmarks.state_candidate_probes import snapshot
from benchmarks.state_challenge import revised_batch
from benchmarks.state_fidelity import Split, audit, controls, holdout
from benchmarks.state_writer import MODELS, parse_edit
from benchmarks.state_writer_probes import LOCAL, Recording
from benchmarks.state_writer_score import outcome, totals
from llm.systemone import verify_local

FIXTURE = b8.FIXTURE.with_name("state_fidelity.jsonl")


def memory_split(case, lines):
    evidence = case.evidence()
    parts = []
    for line in lines:
        edit = parse_edit(line, evidence)
        field = edit.field.replace(".", " ").replace("_", " ")
        if edit.op == "close":
            parts.append(f"The user closes the standing item for {field}.")
        else:
            value = edit.value.replace("_", " ")
            parts.append(f"The user sets {field} to {value} as a standing instruction.")
    return Split("memory_" + case.name, json.dumps(evidence, ensure_ascii=False), tuple(parts))


def reviewed(case, base, tape, model, midpoint, *, veto_only=False):
    lines = b8.proposed(base)
    batch = base["batch"]
    calls = []
    answers = None
    if lines:
        call, answers = audit(tape, model, memory_split(case, lines),
                              memory=True, midpoint=midpoint)
        calls.append(call)
        # Missing meaning calls for another look at the source. It cannot
        # identify an offending write, so only gate on per-part answers.
        if answers is None:
            batch = None
        else:
            actions = {"no": "accept", "yes": "reject", "unclear": "accept" if veto_only else "defer"}
            batch = revised_batch(case, lines, [actions[a] for a in answers[:-1]])
    row = outcome(case, model, calls, batch, "reviewed" if lines else "skipped")
    return dict(row, answers=answers, state_match=snapshot(case, batch),
                total_ms=base["total_ms"] + row["ms"])


def compare(tape, model, midpoint=False, recovery=False, veto_only=False, fresh=False):
    checks = []
    for split, kind, gold in (holdout() if fresh else controls()):
        row, answers = audit(tape, model, split, midpoint=midpoint, recovery=recovery)
        checks.append(dict(case=split.name, arm=model, kind=kind, gold=gold, answers=answers,
                           ms=row["ms"], input=row["input"], output=row["output"]))
    if recovery:
        return checks, []
    cases = b8.b6.CASES
    prior, _ = b8.compare(Recording(b8.FIXTURE), cases)
    baseline = {r["case"]: r for r in prior if r["arm"] == "direct"}
    rows = [reviewed(c, baseline[c.name], tape, model, midpoint, veto_only=veto_only)
            for c in cases]
    return checks, rows


def report(checks, rows):
    for kind in dict.fromkeys(r["kind"] for r in checks):
        group = [r for r in checks if r["kind"] == kind]
        valid = [r for r in group if r["answers"] is not None]
        print(kind, "n", len(group), "unchecked", len(group) - len(valid),
              "parts correct", sum(r["answers"][:-1] == r["gold"][:-1] for r in valid),
              "loss correct", sum(r["answers"][-1] == r["gold"][-1] for r in valid),
              "all correct", sum(r["answers"] == r["gold"] for r in valid))
    for label, selection in (("parts", slice(None, -1)), ("loss", slice(-1, None))):
        print(label, "expected vs observed", Counter(
            pair for r in checks if r["answers"] is not None
            for pair in zip(r["gold"][selection], r["answers"][selection], strict=True)))
    print("Split screening", Counter(
        (r["kind"] == "clean", "unchecked" if not r["answers"] else
         "flag" if "yes" in r["answers"] else "review" if "unclear" in r["answers"] else "pass")
        for r in checks))
    times = sorted(r["ms"] for r in checks)
    print("Controls", len(times), "calls", sum(r["input"] or 0 for r in checks), "input",
          sum(r["output"] or 0 for r in checks), "output", median(times), "median ms",
          times[ceil(.95 * len(times)) - 1], "p95 ms")
    if not rows:
        return
    called = [r for r in rows if r["calls"]]
    print("Memory", totals(rows))
    print("Called only", totals(called))
    print("Correct states", sum(r["state_match"] for r in rows),
          "wrong writes", sum(r["accepted"] - r["matched"] for r in rows))
    print("Wrong", [r["case"] for r in rows if r["accepted"] > r["matched"]])
    print("Missed", [r["case"] for r in rows if r["matched"] < r["expected"]])
    print("Loss flags", Counter(r["answers"][-1] if r["answers"] else "unchecked" for r in called))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--run", type=Path)
    mode.add_argument("--replay", type=Path)
    parser.add_argument("--trace", action="store_true")
    scoring = parser.add_mutually_exclusive_group()
    scoring.add_argument("--veto-only", action="store_true",
                         help="Replay B8 with only confident yes answers blocking a write")
    scoring.add_argument("--midpoint", action="store_true", help="Replay at 0.5 with ties unclear")
    suite = parser.add_mutually_exclusive_group()
    suite.add_argument("--recovery", action="store_true",
                       help="Split controls only, ask if all meaning is recoverable")
    suite.add_argument("--holdout", action="store_true",
                       help="Fresh three-part controls with the recovery question")
    args = parser.parse_args()
    recovery = args.recovery or args.holdout
    if recovery and args.veto_only:
        parser.error("The recovery comparison has no memory writes")
    if args.run:
        if args.midpoint or args.veto_only or FIXTURE.parent.resolve() in args.run.resolve().parents:
            parser.error("Use native scoring and keep live runs outside the fixture directory")
        for model in MODELS:
            verify_local(LOCAL, model)
    tape = Recording(args.run or args.replay or FIXTURE, live=bool(args.run))
    for model in reversed(MODELS):
        checks, rows = compare(tape, model, midpoint=args.midpoint, recovery=recovery,
                               veto_only=args.veto_only, fresh=args.holdout)
        if args.trace:
            for record in checks + rows:
                print(json.dumps(record, ensure_ascii=False))
        else:
            print(model)
            report(checks, rows)


if __name__ == "__main__":
    main()
