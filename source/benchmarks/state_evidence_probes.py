"""B7. Replay B6 ownership and compare evidence-first and full-message mapping."""
import argparse
import json
from dataclasses import replace
from pathlib import Path

from benchmarks import state_ownership_probes as b6
from benchmarks.state_candidate_probes import snapshot, supported
from benchmarks.state_candidates import Pool
from benchmarks.state_decision_probes import decide
from benchmarks.state_evidence import Evidence, candidates, extract, map_quotes, read_evidence
from benchmarks.state_writer import Batch, validate
from benchmarks.state_writer_probes import LOCAL, MODEL, Recording
from benchmarks.state_writer_score import outcome, totals
from llm.systemone import verify_local

FIXTURE = b6.FIXTURE.with_name("state_evidence.jsonl")
ARMS = ("b6", "whole", "evidence")
SELECTOR = b6.b4.SELECTOR
MATERIAL_FLOOR = 0.60


def retained(cases):
    return [(x, row, labels, part) for x, arm, row, labels, part in
            b6.plan(Recording(b6.FIXTURE), cases, MATERIAL_FLOOR) if arm == SELECTOR]


def prepare(tape, plans):
    # Collect all vocabulary-blind calls before either mapping arm.
    extracts = {part.name: extract(tape, part) for _, _, _, part in plans if part}
    for x, check, labels, part in plans:
        for arm in ("whole", "evidence"):
            calls = [check]
            problem = ""
            evidence = None
            pool = Pool()
            source = part
            if "unchecked" in labels:
                problem = "invalid ownership response"
            elif part:
                # A B6 projection can join disjoint passages with newlines.
                # The control may cite individual spans but never an invented join.
                full = ([part.message] if part.message in x.message
                        else part.message.splitlines())
                if arm == "whole":
                    evidence = Evidence(unresolved=False, quotes=full)
                else:
                    row = extracts[part.name]
                    calls.append(row)
                    try:
                        evidence = read_evidence(part, x, row)
                    except ValueError as exc:
                        problem = str(exc)
                if evidence and evidence.quotes:
                    # Identical requests share one recording across both arms.
                    if evidence.quotes != full:
                        source = replace(part, name=part.name + "_excerpts")
                    row = map_quotes(tape, source, evidence.quotes)
                    calls.append(row)
                    try:
                        pool = candidates(source, evidence, row)
                    except ValueError as exc:
                        problem = str(exc)
                elif evidence:
                    pool.unresolved = evidence.unresolved
            if "uncertain" in labels:
                pool.unresolved = True
            yield x, arm, calls, source, evidence, pool, problem


def compare(tape, cases=b6.CASES, *, floor=0.0):
    cases = tuple(cases)
    original = b6.compare(Recording(b6.FIXTURE), cases, floor=floor,
                          d3_material_floor=MATERIAL_FLOOR)
    baseline = {r["case"]: r for r in original if r["arm"] == SELECTOR}
    # Finish all Gemma calls before loading D3.
    jobs = list(prepare(tape, retained(cases)))
    for x, arm, calls, source, evidence, pool, problem in jobs:
        base = baseline[x.name]
        if arm == "whole":
            yield dict(base, arm="b6")
        batch = None
        if not problem:
            extra, _, batch, problem = decide(tape, source or x, SELECTOR, pool, floor)
            calls.extend(extra)
            if batch:
                error = validate(x.evidence(), Batch.model_validate(batch)).error
                if error:
                    batch, problem = None, error
        result = outcome(x, arm, calls, batch, "called" if source else "skipped")
        yield dict(result, batch=batch, problem=problem, state_match=snapshot(x, batch),
                   suite=base["suite"], source=source.name if source else None,
                   quotes=evidence.quotes if evidence else [], proposed=list(pool.options),
                   available=len(supported(x, pool)), rejected=pool.rejected)


def report(rows):
    for suite in ("english", "fresh"):
        for arm in ARMS:
            part = [r for r in rows if r["suite"] == suite and r["arm"] == arm]
            print(suite, arm, totals(part))
            print("State matches", sum(r["state_match"] for r in part),
                  "wrong writes", sum(r["accepted"] - r["matched"] for r in part))
            if arm != "b6":
                print("Correct proposals", sum(r["available"] for r in part),
                      "total proposals", sum(len(r["proposed"]) for r in part))
            print("Wrong writes", [r["case"] for r in part if r["accepted"] > r["matched"]])
            print("Missed edits", [r["case"] for r in part if r["matched"] < r["expected"]])
            print("Unchecked", [r["case"] for r in part if r["status"] == "unchecked"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--run", type=Path)
    mode.add_argument("--replay", type=Path)
    parser.add_argument("--trace", action="store_true")
    parser.add_argument("--threshold", type=float, default=0.0,
                        help="Offline confidence floor on the downstream D3 selector")
    args = parser.parse_args()
    if not 0 <= args.threshold <= 1 or (args.run and args.threshold):
        parser.error("threshold must be between zero and one and is for replay only")
    if args.run:
        if FIXTURE.parent.resolve() in args.run.resolve().parents:
            parser.error("keep live runs outside the fixture directory")
        verify_local(LOCAL, MODEL)
    rows = list(compare(Recording(args.run or args.replay or FIXTURE, live=bool(args.run)),
                        floor=args.threshold))
    if args.trace:
        for row in rows:
            print(json.dumps(row, ensure_ascii=False))
    else:
        report(rows)


if __name__ == "__main__":
    main()
