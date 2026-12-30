"""B5-D. Replay the English B4 baseline, then verify every accepted edit."""
import argparse
import json
from collections import Counter
from pathlib import Path

from benchmarks import state_scope_probes as b4
from benchmarks.state_candidate_probes import snapshot
from benchmarks.state_challenge import (
    Observations, checked_response, observe, review, revised_batch, verdict,
)
from benchmarks.state_writer_probes import LOCAL, MODEL, Recording
from benchmarks.state_writer_score import outcome, totals
from llm.systemone import verify_local

FIXTURE = b4.FIXTURE.with_name("state_challenge.jsonl")
CASES = tuple(x for x in b4.CASES if x.group != "da" and x.name not in ("daily", "single"))
ARMS = ("baseline", "d3_review", "gemma_d3")


def reviewed(tape, case, base, arm, notes):
    lines = base["batch"]["changes"] if base["accepted"] else []
    calls, decisions, problems = [], [], []
    batch = base["batch"]
    if arm != "baseline" and lines:
        for i, line in enumerate(lines):
            observation = notes[i] if arm == "gemma_d3" else None
            if observation is not None:
                calls.append(observation)
                try:
                    observation = Observations.model_validate(checked_response(observation))
                except ValueError as exc:
                    problems.append(str(exc))
                    decisions.append("unchecked")
                    continue
            # A missing recording or request hash mismatch must stop replay.
            row = review(tape, case, i, line, observation)
            calls.append(row)
            try:
                decisions.append(verdict(row))
            except ValueError as exc:
                decisions.append("unchecked")
                problems.append(str(exc))
        batch = None if problems else revised_batch(case, lines, decisions)
    result = outcome(case, arm, calls, batch, "reviewed" if calls else "skipped")
    return dict(result, batch=batch, suite=base["suite"], state_match=snapshot(case, batch),
                proposed=lines, decisions=decisions, problems=problems,
                total_ms=base["ms"] + result["ms"],
                lost=base["matched"] - result["matched"],
                prevented=base["accepted"] - base["matched"] - result["accepted"] + result["matched"])


def compare(tape, cases=CASES):
    cases = tuple(cases)
    original = {r["case"]: r for r in b4.compare(Recording(b4.FIXTURE), cases)
                if r["arm"] == b4.BASE}
    # Group model loads. Reuse the B4 edits verbatim, including their original quotes.
    notes = {}
    for case in cases:
        base = original[case.name]
        lines = base["batch"]["changes"] if base["accepted"] else []
        notes[case.name] = [observe(tape, case, i, line) for i, line in enumerate(lines)]
    for case in cases:
        for arm in ARMS:
            yield reviewed(tape, case, original[case.name], arm, notes[case.name])


def report(rows):
    for suite in ("original", "paired", "combined"):
        for arm in ARMS:
            part = [r for r in rows if r["arm"] == arm and suite in ("combined", r["suite"])]
            print(suite, arm, totals(part))
            print("State matches", sum(r["state_match"] for r in part),
                  "lost", sum(r["lost"] for r in part), "prevented", sum(r["prevented"] for r in part))
            print("Wrong writes", [r["case"] for r in part if r["accepted"] > r["matched"]])
            print("Missed edits", [r["case"] for r in part if r["matched"] < r["expected"]])
            print("Verdicts", dict(Counter(d for r in part for d in r["decisions"])))
            print("Review failures", [r["case"] for r in part if r["problems"]])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--run", type=Path)
    mode.add_argument("--replay", type=Path)
    parser.add_argument("--trace", action="store_true")
    args = parser.parse_args()
    if args.run:
        if FIXTURE.parent.resolve() in args.run.resolve().parents:
            parser.error("keep live runs outside the fixture directory")
        verify_local(LOCAL, MODEL)
    rows = list(compare(Recording(args.run or args.replay or FIXTURE, live=bool(args.run))))
    if args.trace:
        for row in rows:
            print(json.dumps(row, ensure_ascii=False))
    else:
        report(rows)


if __name__ == "__main__":
    main()
