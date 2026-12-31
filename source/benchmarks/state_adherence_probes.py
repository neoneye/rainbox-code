"""B8. Verify frozen B6 writes and probe directive coverage with single deletions."""
import argparse
import json
from collections import Counter
from pathlib import Path

from benchmarks import state_ownership_probes as b6
from benchmarks.state_adherence import Checklist, coverage, extract, gemma_verdict, review
from benchmarks.state_candidate_probes import snapshot
from benchmarks.state_challenge import checked_response, revised_batch, verdict
from benchmarks.state_evidence_probes import MATERIAL_FLOOR, SELECTOR
from benchmarks.state_writer import assess
from benchmarks.state_writer_probes import LOCAL, MODEL, Recording
from benchmarks.state_writer_score import outcome, totals
from llm.systemone import verify_local

FIXTURE = b6.FIXTURE.with_name("state_adherence.jsonl")
ARMS = ("b6", "direct", "assisted", "text", "gemma")


def baseline(cases):
    return {r["case"]: r for r in b6.compare(Recording(b6.FIXTURE), cases,
                                              d3_material_floor=MATERIAL_FLOOR)
            if r["arm"] == SELECTOR}


def proposed(base):
    return base["batch"]["changes"] if base["batch"] else []


def prepare(tape, cases, original):
    extractions = {x.name: extract(tape, x) for x in cases}
    jobs = []
    for case in cases:
        row = extractions[case.name]
        base = original[case.name]
        try:
            checklist = Checklist.model_validate(checked_response(row))
        except ValueError:
            checklist = None
        # Finish all generative calls before loading D3.
        checks = [review(tape, case, i, line, "gemma", checklist)
                  for i, line in enumerate(proposed(base))] if checklist is not None else []
        jobs.append((case, base, row, checklist, checks))
    return jobs


def reviewed(tape, case, base, row, checklist, checks, arm):
    lines = proposed(base)
    calls, decisions = [], []
    batch = base["batch"]
    if arm in ("assisted", "text", "gemma"):
        calls.append(row)
    if arm != "b6" and lines:
        for i, line in enumerate(lines):
            if checklist is None and arm != "direct":
                decisions.append("unchecked")
                continue
            check = checks[i] if arm == "gemma" else review(tape, case, i, line, arm, checklist)
            calls.append(check)
            try:
                decisions.append(gemma_verdict(check) if arm == "gemma" else verdict(check))
            except ValueError:
                decisions.append("unchecked")
        batch = None if "unchecked" in decisions else revised_batch(case, lines, decisions)
    result = outcome(case, arm, calls, batch, "reviewed" if decisions else "skipped")
    return dict(result, batch=batch, suite=base["suite"], state_match=snapshot(case, batch),
                decisions=decisions, total_ms=base["ms"] + result["ms"])


def audit_turn(tape, case, base, checklist, rows):
    """Check all distinct retained subsets and leave out each original write in turn."""
    lines = proposed(base)
    full = (1 << len(lines)) - 1
    cache = {}

    def audit(mask):
        if mask not in cache:
            retained = [line for i, line in enumerate(lines) if mask & (1 << i)]
            if checklist is None:
                cache[mask] = [], ["unchecked"]
            else:
                cache[mask] = coverage(tape, case, mask, retained, checklist)
        return cache[mask]

    for r in rows:
        mask = sum(1 << i for i, line in enumerate(lines) if line in proposed(r))
        calls, labels = audit(mask)
        r.update(coverage=labels, coverage_ms=sum(c["ms"] for c in calls),
                 directives=checklist.model_dump()["directives"] if checklist is not None else None)

    _, intact = audit(full)
    for i, line in enumerate(lines):
        _, labels = audit(full ^ (1 << i))
        # Score only after the requests. Correct and spurious writes get the same probe.
        required = assess(case, dict(disposition="modify_state", changes=[line]))["matched"]
        yield dict(case=case.name, removed=line, required=bool(required), intact=intact,
                   after=labels, flagged="missing" in labels,
                   new_alarm="unchecked" not in intact and any(
                       a != "missing" and b == "missing" for a, b in zip(intact, labels, strict=True)))


def compare(tape, cases=b6.CASES):
    cases = tuple(cases)
    original = baseline(cases)
    rows, deletions = [], []
    for job in prepare(tape, cases, original):
        case, base, _, checklist, _ = job
        results = [reviewed(tape, *job, arm) for arm in ARMS]
        deletions.extend(audit_turn(tape, case, base, checklist, results))
        rows.extend(results)
    return rows, deletions


def category_control(tape):
    """Probe the effect of removing just the enum on two matched contrasts."""
    cases = [x for x in b6.CASES if x.name in ("policy", "excerpt", "mixed")]
    original = baseline(cases)
    for case in cases:
        row = extract(tape, case)
        try:
            checklist = Checklist.model_validate(checked_response(row))
        except ValueError:
            continue
        for i, line in enumerate(proposed(original[case.name])):
            result = dict(case=case.name, edit=line)
            for arm in ("gemma", "free"):
                check = review(tape, case, i, line, arm, checklist)
                try:
                    result[arm] = gemma_verdict(check)
                except ValueError:
                    result[arm] = "unchecked"
            yield result


def report(rows, deletions):
    for arm in ARMS:
        part = [r for r in rows if r["arm"] == arm]
        print(arm, totals(part))
        print("Correct states", sum(r["state_match"] for r in part),
              "wrong writes", sum(r["accepted"] - r["matched"] for r in part))
        print("Wrong", [r["case"] for r in part if r["accepted"] > r["matched"]])
        print("Missed", [r["case"] for r in part if r["matched"] < r["expected"]])
        print("Coverage", dict(Counter(v for r in part for v in r["coverage"])))
        print("Gap alerts", [r["case"] for r in part if "missing" in r["coverage"]])
    for required in (True, False):
        group = [d for d in deletions if d["required"] == required]
        print("Removed", "required" if required else "extra", len(group),
              "flagged", sum(d["flagged"] for d in group),
              "new alarms", sum(d["new_alarm"] for d in group),
              "unchecked", sum("unchecked" in d["after"] for d in group))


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
    tape = Recording(args.run or args.replay or FIXTURE, live=bool(args.run))
    rows, deletions = compare(tape)
    control = list(category_control(tape))
    if args.trace:
        for row in rows + deletions + control:
            print(json.dumps(row, ensure_ascii=False))
    else:
        report(rows, deletions)
        print("Category control", control)


if __name__ == "__main__":
    main()
