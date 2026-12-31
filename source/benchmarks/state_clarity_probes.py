"""B9. Can D3 detect bad splits and unclear instructions before writing memory?"""
import argparse
import json
import re
from collections import Counter
from pathlib import Path

from benchmarks import state_adherence_probes as b8
from benchmarks.state_candidate_probes import snapshot
from benchmarks.state_challenge import revised_batch
from benchmarks.state_clarity import MODEL, compare_boundaries, locate, rate, split
from benchmarks.state_clarity_cases import CONTROLS
from benchmarks.state_writer import parse_edit
from benchmarks.state_writer_cases import FIELDS
from benchmarks.state_writer_probes import LOCAL, Recording
from benchmarks.state_writer_score import outcome, totals
from llm.systemone import verify_local

FIXTURE = b8.FIXTURE.with_name("state_clarity.jsonl")
ARMS = ("b8", "clarify", "role", "both", "quality", "whole", "implicit")


def inspect_parts(tape, case, median):
    parts = split(case.message)
    call, ratings = rate(tape, case, parts, 0, median)
    whole_call, whole = call, ratings
    dropped = None
    preference = []
    if len(parts) > 1:
        whole_call, whole = rate(tape, case, [case.message], 1, median)
        _, dropped = rate(tape, case, parts[:-1], 2, median)
        preference = compare_boundaries(tape, case, parts)
    trace = dict(case=case.name, parts=parts, ratings=ratings, whole=whole, dropped=dropped,
                 preference=preference, needs_clarification=case.uncertain)
    return trace, call, whole_call


def high(value, threshold):
    return value == "uncertain" or value >= threshold


def decision(arm, ratings, part, threshold):
    if part is None or (arm == "quality" and high(ratings["quality"], 4)):
        return "defer"
    if arm != "clarify":
        role = ratings[f"role{part}"]
        if role == "uncertain":
            return "defer"
        if role != "standing":
            return "reject"
    if arm != "role" and high(ratings[f"clarify{part}"], threshold):
        return "defer"
    return "accept"


def implicit(case, line):
    """Exploratory English proxy for a decision that needs reference resolution."""
    edit = parse_edit(line, case.evidence())
    return (FIELDS[edit.field][0] == "decision" and edit.op != "close" and
            not re.search(r"(?<!\w)" + re.escape(edit.value) + r"(?!\w)", case.message, re.I))


def apply(case, base, arm, ratings, links, calls, threshold):
    lines = b8.proposed(base)
    batch = base["batch"]
    decisions = []
    check = [arm != "implicit" or implicit(case, line) for line in lines]
    if arm == "implicit" and not any(check):
        calls = []
    elif arm != "b8" and lines:
        if ratings is None or links is None:
            batch = None
        else:
            rule = "clarify" if arm == "implicit" else arm
            decisions = [decision(rule, ratings, part, threshold) if needed else "accept"
                         for part, needed in zip(links, check, strict=True)]
            batch = revised_batch(case, lines, decisions)
    row = outcome(case, arm, calls, batch, "reviewed" if decisions else "skipped")
    return dict(row, batch=batch, decisions=decisions, state_match=snapshot(case, batch),
                total_ms=base["total_ms"] + row["ms"])


def compare(tape, cases=b8.b6.CASES, controls=CONTROLS, threshold=4, median=False):
    cases = tuple(cases)
    prior, _ = b8.compare(Recording(b8.FIXTURE), cases)
    baseline = {r["case"]: r for r in prior if r["arm"] == "direct"}
    rows, diagnostics = [], []
    for case in cases:
        base = baseline[case.name]
        trace, call, whole_call = inspect_parts(tape, case, median)
        lines = b8.proposed(base)
        extra, links = locate(tape, case, trace["parts"], lines)
        diagnostics.append(dict(trace, links=links, proposals=lines, suite="english"))
        for arm in ARMS:
            if arm == "whole":
                scores, selected, calls = trace["whole"], [1] * len(lines), [whole_call]
            else:
                scores, selected = trace["ratings"], links
                calls = [] if arm == "b8" else [call, *extra]
            rows.append(apply(case, base, arm, scores, selected, calls, threshold))
    for case in controls:
        trace, _, _ = inspect_parts(tape, case, median)
        if len(trace["parts"]) == 1:
            # Negative control. A longer list can be a worse decomposition.
            fragments = case.message.rsplit(" ", 1)
            _, trace["fragmented"] = rate(tape, case, fragments, 6, median)
            trace["fragment_preference"] = compare_boundaries(tape, case, fragments)
        diagnostics.append(dict(trace, suite="control"))
    return rows, diagnostics


def report(rows, diagnostics, threshold):
    for arm in ARMS:
        group = [r for r in rows if r["arm"] == arm]
        print(arm, totals(group))
        print("Correct states", sum(r["state_match"] for r in group),
              "wrong writes", sum(r["accepted"] - r["matched"] for r in group))
        print("Wrong", [r["case"] for r in group if r["accepted"] > r["matched"]])
        print("Missed", [r["case"] for r in group if r["matched"] < r["expected"]])
    for suite in ("english", "control"):
        group = [r for r in diagnostics if r["suite"] == suite]
        valid = [r for r in group if r["ratings"] is not None]
        multi = [r for r in group if len(r["parts"]) > 1]
        print(suite, "unchecked ratings", len(group) - len(valid))
        print("Paired preference", Counter(tuple(r["preference"]) for r in multi))
        for kind in ("ratings", "whole", "dropped"):
            print(kind, "repair ratings", Counter(
                r[kind]["quality"] if r[kind] else "unchecked" for r in multi))
        singles = [r for r in group if "fragmented" in r]
        if singles:
            print("Fragment repair", Counter(r["fragmented"]["quality"] if r["fragmented"]
                                             else "unchecked" for r in singles))
            print("Fragment preference", Counter(tuple(r["fragment_preference"]) for r in singles))
        for expected in (True, False):
            scores = [r["ratings"][f"clarify{i}"] for r in valid
                      for i in range(1, len(r["parts"]) + 1)
                      if (r["needs_clarification"] and i == len(r["parts"])) == expected]
            print("Clarification expected", expected, Counter(scores),
                  "flagged", sum(high(score, threshold) for score in scores))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--run", type=Path)
    mode.add_argument("--replay", type=Path)
    parser.add_argument("--trace", action="store_true")
    parser.add_argument("--median", action="store_true",
                        help="Replay using the ordinal median instead of the native top category")
    parser.add_argument("--threshold", type=int, choices=(3, 4, 5), default=4,
                        help="Minimum clarification rating to defer a write")
    args = parser.parse_args()
    if args.run:
        if args.median or args.threshold != 4:
            parser.error("alternate scoring is for replay only")
        if FIXTURE.parent.resolve() in args.run.resolve().parents:
            parser.error("keep live runs outside the fixture directory")
        verify_local(LOCAL, MODEL)
    tape = Recording(args.run or args.replay or FIXTURE, live=bool(args.run))
    rows, diagnostics = compare(tape, threshold=args.threshold, median=args.median)
    if args.trace:
        for record in rows + diagnostics:
            print(json.dumps(record, ensure_ascii=False))
    else:
        report(rows, diagnostics, args.threshold)


if __name__ == "__main__":
    main()
