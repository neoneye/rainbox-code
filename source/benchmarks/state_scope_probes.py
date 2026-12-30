"""B4. Compare a scope decision followed by the same D3 choices as B3."""
import argparse
import json
from collections import Counter
from pathlib import Path
from statistics import median

from benchmarks.state_candidate_probes import snapshot
from benchmarks.state_candidates import Pool, propose, recover
from benchmarks.state_decision_probes import B2, FIXTURE as B3, decide
from benchmarks.state_scope import CASES, EXTRA, ask_scope, read_scope
from benchmarks.state_writer import MODELS
from benchmarks.state_writer_probes import LOCAL, MODEL, Recording
from benchmarks.state_writer_score import outcome, totals
from llm.systemone import verify_local

FIXTURE = B3.with_name("state_scope.jsonl")
GATES = ("gemma", *MODELS)
BASE = "ungated"
SELECTOR = "d3:4b"


def control_pool(case):
    pool = Pool()
    lines = [field + "|" + case.message for field in EXTRA[case.name]]
    pool.collect(case.evidence(), dict(unresolved=False, candidates=lines))
    if pool.rejected or pool.failed:
        raise ValueError(f"invalid control {case.name}")
    return pool


def gated_result(case, arm, check, downstream, batch, problem):
    if arm != BASE and not check:
        raise ValueError("missing gate recording")
    scope = BASE if arm == BASE else read_scope(check)
    calls = [check] if check else []
    if scope in (BASE, "lasting"):
        calls.extend(downstream)
        action = "passed"
    elif scope == "unchecked":
        action, batch, problem = "unavailable", None, check["error"] or "invalid scope"
    else:
        action, problem = "blocked", ""
        disposition = "uncertain" if scope == "ambiguous" else "no_change"
        batch = dict(disposition=disposition, changes=[])
    result = outcome(case, arm, calls, batch, action)
    return dict(result, scope=scope, batch=batch, problem=problem,
                state_match=snapshot(case, batch), gate_ms=check["ms"] if check else 0)


def compare(tape, cases=CASES, *, threshold=0.0):
    # Collect gate calls before exposing any candidate ballot. Neither B2 nor B3
    # can make new calls, even in live mode.
    cases = tuple(cases)
    proposals, decisions = Recording(B2), Recording(B3)
    checks = {arm: {x.name: ask_scope(tape, x, arm) for x in cases} for arm in GATES}
    for x in cases:
        control = x.name in EXTRA
        if control:
            # Score every control for the ungated comparison, even if all gates block it.
            pool, calls = control_pool(x), []
        else:
            base, calls = propose(proposals, x)
            pool = recover(x.evidence(), base)
        extra, labels, batch, problem = decide(
            tape if control else decisions, x, SELECTOR, pool, threshold,
            first_step=1 if control else 0)
        baseline = gated_result(x, BASE, None, calls + extra, batch, problem)
        for arm in (BASE, *GATES):
            result = baseline if arm == BASE else gated_result(
                x, arm, checks[arm][x.name], calls + extra, batch, problem)
            yield dict(result, suite="paired" if control else "original",
                       hidden=baseline["matched"] - result["matched"],
                       prevented=(baseline["accepted"] - baseline["matched"]
                                  - result["accepted"] + result["matched"]),
                       choices=labels if result["action"] == "passed" else {})


def report(rows):
    for suite in ("original", "paired"):
        for arm in (BASE, *GATES):
            part = [r for r in rows if r["suite"] == suite and r["arm"] == arm]
            print(suite, arm, totals(part))
            print("Hidden", sum(r["hidden"] for r in part),
                  "prevented", sum(r["prevented"] for r in part),
                  "state matches", sum(r["state_match"] for r in part))
            print("Wrong writes", [r["case"] for r in part if r["accepted"] > r["matched"]])
            print("Missed edits", [r["case"] for r in part if r["matched"] < r["expected"]])
            if arm != BASE:
                print("Gate median ms", median(r["gate_ms"] for r in part),
                      "scope", dict(Counter(r["scope"] for r in part)))
                print("Blocked positives", [r["case"] for r in part if r["expected"]
                                            and r["scope"] != "lasting"])
                print("Passed negatives", [r["case"] for r in part if not r["expected"]
                                           and r["scope"] == "lasting"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--run", type=Path)
    mode.add_argument("--replay", type=Path)
    parser.add_argument("--trace", action="store_true")
    parser.add_argument("--threshold", type=float, default=0.0,
                        help="Offline confidence floor for the downstream D3 selector only")
    args = parser.parse_args()
    if not 0 <= args.threshold <= 1 or (args.run and args.threshold):
        parser.error("threshold must be between zero and one and is for replay only")
    if args.run:
        if args.run.resolve() in (FIXTURE.resolve(), B2.resolve(), B3.resolve()):
            parser.error("use a separate recording for new calls")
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
