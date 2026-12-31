"""Replay B12–14 and compare a task-only check before B8 memory writes."""
import argparse
from collections import Counter
import json
from pathlib import Path

from benchmarks import state_adherence_probes as b8
from benchmarks.state_candidate_probes import snapshot
from benchmarks.state_planning import QUESTIONS, TASK, probes
from benchmarks.state_scenario_probes import fresh
from benchmarks.state_scenarios import read_choices
from benchmarks.state_writer import MODELS
from benchmarks.state_writer_probes import LOCAL, Recording
from benchmarks.state_writer_score import outcome, totals
from llm.systemone import verify_local

FIXTURE = b8.FIXTURE.with_name("state_planning.jsonl")


def ask(tape, model, item, evidence, questions):
    row = tape.request(item, model, ballot=(evidence, questions))
    try:
        labels = read_choices(row, questions)
    except ValueError:
        labels = {}
    return row, labels


def diagnostics(tape, model):
    for probe in probes():
        row, labels = ask(tape, model, probe, probe.evidence, QUESTIONS[probe.suite])
        yield dict(case=probe.name, suite=probe.suite, model=model, labels=labels, expected=probe.expected,
                   ms=row["ms"], input=row["input"], output=row["output"])


def task_filter(tape, model):
    cases = b8.b6.CASES
    prior, _ = b8.compare(Recording(b8.FIXTURE), cases)
    base = {r["case"]: r["batch"] for r in prior if r["arm"] == "direct"}
    for case, batch in [*((x, base[x.name]) for x in cases), *fresh()]:
        calls, task = [], "skipped"
        if batch and batch["changes"]:
            # No proposed value, field vocabulary or prior memory in this check.
            row, labels = ask(tape, model, case, dict(room_task=case.context,
                              previous=case.previous, user=case.message), [TASK])
            calls.append(row)
            task = labels.get("deliverable", "unchecked")
            if task == "unchecked":
                batch = None
            elif task != "work":
                batch = dict(disposition="no_change" if task == "transform" else "uncertain", changes=[])
        scored = outcome(case, model, calls, batch, task)
        yield dict(scored, suite="english" if case.name in base else "paired",
                   state_match=snapshot(case, batch), batch=batch)


def report(checks, filtered):
    for suite in QUESTIONS:
        group = [r for r in checks if r["suite"] == suite]
        print(suite, len(group), "exact", sum(r["labels"] == r["expected"] for r in group))
        for q in QUESTIONS[suite]:
            print(q.name, Counter((r["expected"][q.name], r["labels"].get(q.name)) for r in group))
    for suite in ("english", "paired"):
        group = [r for r in filtered if r["suite"] == suite]
        print(suite, totals(group), "states", sum(r["state_match"] for r in group),
              "wrong", [r["case"] for r in group if r["accepted"] > r["matched"]],
              "miss", [r["case"] for r in group if r["expected"] > r["matched"]])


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
    for model in reversed(MODELS):
        if args.run:
            verify_local(LOCAL, model)
        checks = list(diagnostics(tape, model))
        filtered = list(task_filter(tape, model))
        if args.trace:
            for r in checks + filtered:
                print(json.dumps(r))
        else:
            print(model)
            report(checks, filtered)


if __name__ == "__main__":
    main()
