"""B3. Reuse B2 proposals, record only the new decisions and replay offline."""
import argparse
import json
from pathlib import Path
from statistics import median

from benchmarks.state_candidate_probes import FIXTURE as B2, snapshot, supported
from benchmarks.state_candidates import propose, recover
from benchmarks.state_decisions import (
    checked_batch, choice_labels, choices, gemma_labels, gemma_request,
)
from benchmarks.state_writer import MODELS
from benchmarks.state_writer_cases import EXAMPLES
from benchmarks.state_writer_probes import LOCAL, MODEL, Recording
from benchmarks.state_writer_score import outcome, totals
from llm.systemone import verify_local

FIXTURE = B2.with_name("state_decisions.jsonl")
ARMS = ("gemma", "thinking", *MODELS)


def decide(tape, case, arm, pool, threshold=0.0, *, first_step=0):
    ballot = pool.ballot(case.evidence())
    calls, labels = [], {}
    groups = []
    if pool.options and not pool.failed:
        if arm in MODELS:
            # One question per field. Bound request size, keeping the complete evidence.
            questions = list(choices(ballot))
            groups = [questions[i:i + 4] for i in range(0, len(questions), 4)]
            for step, group in enumerate(groups, first_step):
                calls.append(tape.request(case, arm, step, ballot=(ballot, group)))
        else:
            calls.append(tape.request(case, arm, first_step, chat=gemma_request(ballot),
                                      think=arm == "thinking"))
    try:
        for i, row in enumerate(calls):
            if row["error"] or (row["input"] or 0) > 6000:
                raise ValueError(row["error"] or "over budget")
            if arm in MODELS:
                labels.update(choice_labels(groups[i], row["response"], threshold))
            else:
                labels = gemma_labels(row["response"], len(pool.options))
        return calls, labels, checked_batch(case.evidence(), pool, labels), ""
    except ValueError as exc:
        return calls, labels, None, str(exc)


def compare(tape, cases=EXAMPLES, *, threshold=0.0):
    source = Recording(B2)
    pools = []
    for case in cases:
        base, calls = propose(source, case)
        pools.append((case, recover(case.evidence(), base), calls))
    for arm in ARMS:
        for case, pool, calls in pools:
            extra, labels, batch, problem = decide(tape, case, arm, pool, threshold)
            row = outcome(case, arm, calls + extra, batch, "called" if extra else "skipped")
            yield dict(row, state_match=snapshot(case, batch), available=len(supported(case, pool)),
                       decision_ms=sum(c["ms"] for c in extra), labels=labels, batch=batch,
                       candidates=list(pool.options), problem=problem)


def report(rows):
    for arm in ARMS:
        group = [r for r in rows if r["arm"] == arm]
        print(arm, totals(group))
        print("Correct candidates available", sum(r["available"] for r in group))
        print("State matches", sum(r["state_match"] for r in group))
        print("Median decision ms when called",
              median(r["decision_ms"] for r in group if r["action"] == "called"))
        for gold in ("modify_state", "no_change", "uncertain"):
            part = [r for r in group if r["gold"] == gold]
            print(gold, sum(r["exact"] for r in part), "/", len(part),
                  "misses", [r["case"] for r in part if not r["exact"]])
        print("Wrong writes", [r["case"] for r in group if r["accepted"] > r["matched"]])
        print("Unchecked", [(r["case"], r["problem"]) for r in group if r["problem"]])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--run", type=Path)
    mode.add_argument("--replay", type=Path)
    parser.add_argument("--trace", action="store_true")
    parser.add_argument("--threshold", type=float, default=0.0,
                        help="Replay D1/D3 choices with an optional confidence floor")
    args = parser.parse_args()
    if not 0 <= args.threshold <= 1 or (args.run and args.threshold):
        parser.error("threshold must be between zero and one and is for replay only")
    if args.run:
        if args.run.resolve() in (FIXTURE.resolve(), B2.resolve()):
            parser.error("use a separate output path for a fresh recording")
        verify_local(LOCAL, MODEL)
    tape = Recording(args.run or args.replay or FIXTURE, live=bool(args.run))
    rows = list(compare(tape, threshold=args.threshold))
    if args.trace:
        for row in rows:
            print(json.dumps(row, ensure_ascii=False))
    else:
        report(rows)


if __name__ == "__main__":
    main()
