"""B6. Isolate ownership before proposing any changes to persistent state."""
import argparse
import json
from dataclasses import replace
from pathlib import Path

from benchmarks import state_scope_probes as b4
from benchmarks.state_candidate_probes import snapshot
from benchmarks.state_candidates import propose, recover
from benchmarks.state_challenge_probes import CASES as ENGLISH
from benchmarks.state_decision_probes import decide
from benchmarks.state_ownership import FRESH, SUPPLIED, ask, passages, read
from benchmarks.state_writer import Batch, MODELS, validate
from benchmarks.state_writer_probes import LOCAL, MODEL, Recording
from benchmarks.state_writer_score import outcome, totals
from llm.systemone import verify_local

FIXTURE = b4.FIXTURE.with_name("state_ownership.jsonl")
CASES = ENGLISH + FRESH
ARMS = ("baseline", *MODELS)


def project(case, labels):
    """Keep verbatim user passages. Preserve the source when nothing is removed."""
    parts = passages(case.message)
    if len(parts) != len(labels):
        raise ValueError("wrong passage count")
    keep = [i for i, label in enumerate(labels) if label == "user"]
    if not keep:
        return None
    if len(keep) == len(parts):
        return case
    suffix = "_".join(str(i + 1) for i in keep)
    return replace(case, name=f"{case.name}_parts_{suffix}",
                   message="\n".join(parts[i] for i in keep))


def plan(tape, cases, d3_material_floor=0.0):
    # No candidates, active memory or expected labels are in these requests.
    checks = {(x.name, model): ask(tape, x, model) for model in MODELS for x in cases}
    for x in cases:
        count = len(passages(x.message))
        yield x, "baseline", None, ["user"] * count, x
        for model in MODELS:
            row = checks[x.name, model]
            try:
                labels = read(row, count, d3_material_floor if model == b4.SELECTOR else 0.0)
            except ValueError:
                labels = ["unchecked"] * count
            yield x, model, row, labels, project(x, labels)


def downstream(tape, plans, floor):
    # Reuse the exact B4 proposals and decisions for unchanged English inputs.
    # Run B2 and B3 on fresh and partially retained inputs, once per distinct variant.
    old = {x.name for x in ENGLISH}
    original, selections, controls = map(Recording, (b4.B2, b4.B3, b4.FIXTURE))
    sources = {part.name: part for _, _, _, _, part in plans if part is not None}
    pools = {}
    for key, x in sources.items():
        if key in b4.EXTRA:
            pools[key] = b4.control_pool(x), []
        else:
            pool, calls = propose(original if key in old else tape, x)
            pools[key] = recover(x.evidence(), pool), calls
    for key, x in sources.items():
        pool, calls = pools[key]
        source = controls if key in b4.EXTRA else selections if key in old else tape
        # The ownership call occupies step zero on the new tape.
        extra, _, batch, problem = decide(source, x, b4.SELECTOR, pool, floor,
                                          first_step=0 if source is selections else 1)
        yield key, (calls + extra, batch, problem)


def compare(tape, cases=CASES, *, floor=0.0, d3_material_floor=0.0):
    plans = list(plan(tape, tuple(cases), d3_material_floor))
    outputs = dict(downstream(tape, plans, floor))
    for x, arm, check, labels, part in plans:
        calls = [check] if check else []
        problem = ""
        if "unchecked" in labels:
            batch, problem = None, "invalid ownership response"
        elif part is None:
            batch = dict(disposition="no_change", changes=[])
        else:
            extra, batch, problem = outputs[part.name]
            calls.extend(extra)
            if batch:
                # Reject quotes created by joining passages across a removed span.
                error = validate(x.evidence(), Batch.model_validate(batch)).error
                if error:
                    batch, problem = None, error
        if "uncertain" in labels and batch and not batch["changes"]:
            batch = dict(disposition="uncertain", changes=[])
        result = outcome(x, arm, calls, batch, "called" if part else "skipped")
        gold = SUPPLIED.get(x.name, set())
        removed = {i for i, label in enumerate(labels, 1) if label == "material"}
        yield dict(result, batch=batch, problem=problem, state_match=snapshot(x, batch),
                   suite="fresh" if x in FRESH else "english", labels=labels,
                   source=part.name if part else None, material=len(gold),
                   detected=len(removed & gold), false_removals=len(removed - gold),
                   ownership_ms=check["ms"] if check else 0)


def report(rows):
    for suite in ("english", "fresh"):
        for arm in ARMS:
            part = [r for r in rows if r["suite"] == suite and r["arm"] == arm]
            print(suite, arm, totals(part))
            print("State matches", sum(r["state_match"] for r in part),
                  "wrong writes", sum(r["accepted"] - r["matched"] for r in part))
            print("Material detected", sum(r["detected"] for r in part), "/",
                  sum(r["material"] for r in part), "user passages removed",
                  sum(r["false_removals"] for r in part))
            print("Wrong writes", [r["case"] for r in part if r["accepted"] > r["matched"]])
            print("Missed edits", [r["case"] for r in part if r["matched"] < r["expected"]])
            print("Unchecked", [(r["case"], r["problem"]) for r in part if r["status"] == "unchecked"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--run", type=Path)
    mode.add_argument("--replay", type=Path)
    parser.add_argument("--trace", action="store_true")
    parser.add_argument("--threshold", type=float, default=0.0,
                        help="Offline confidence floor on the downstream D3 selector")
    parser.add_argument("--d3-material-floor", type=float, default=0.0,
                        help="Offline minimum D3 probability for dropping supplied text")
    args = parser.parse_args()
    if not 0 <= args.d3_material_floor <= 1 or (args.run and args.d3_material_floor):
        parser.error("D3 material floor must be between zero and one and is for replay only")
    if not 0 <= args.threshold <= 1 or (args.run and args.threshold):
        parser.error("threshold must be between zero and one and is for replay only")
    if args.run:
        if FIXTURE.parent.resolve() in args.run.resolve().parents:
            parser.error("keep live runs outside the fixture directory")
        verify_local(LOCAL, MODEL)
    rows = list(compare(Recording(args.run or args.replay or FIXTURE, live=bool(args.run)),
                        floor=args.threshold, d3_material_floor=args.d3_material_floor))
    if args.trace:
        for row in rows:
            print(json.dumps(row, ensure_ascii=False))
    else:
        report(rows)


if __name__ == "__main__":
    main()
