"""B11. Paired replay against B8 proposals, plus unseen context and duration pairs."""
import argparse
import json
from pathlib import Path

from benchmarks import state_adherence_probes as b8
from benchmarks.state_candidate_probes import snapshot
from benchmarks.state_scenarios import select
from benchmarks.state_writer import Batch, MODELS, validate
from benchmarks.state_writer_cases import Example, CSV, MORNING, replace
from benchmarks.state_writer_probes import LOCAL, Recording
from benchmarks.state_writer_score import outcome, totals
from llm.systemone import verify_local

FIXTURE = b8.FIXTURE.with_name("state_scenarios.jsonl")


def fresh():
    # Matched candidates, independent of whether the source authorizes them.
    for i, (message, room, durable) in enumerate((
        ("Set exports to TSV.", "Configure our file exchange.", True),
        ("Set exports to TSV.", "Rewrite each incoming sentence in the passive voice.", False),
        ("Make this our policy. «Export as TSV.»", "", True),
        ("Check the grammar. «Export as TSV.»", "", False),
        ("For all subsequent deliveries, export as TSV.", "", True),
        ("For the demonstration alone, export as TSV.", "", False),
        ("Move the briefing to 07:25.", "Maintain my recurring reminders.", True),
        ("Move the briefing to 07:25.", "Read each line as a character in a radio drama.", False),
        ("Every morning from Monday onward, brief me at 07:25.", "", True),
        ("On Monday alone brief me at 07:25.", "", False),
        ("End the transcription exercise. Schedule the briefing at 07:25 daily.",
         "Transcribe what I say.", True),
        ("Transcribe this line. Schedule the briefing at 07:25 daily.", "", False),
    )):
        export = "TSV" in message
        field, value = ("export.format", "TSV") if export else ("briefing.time", "07:25")
        case = Example(f"paired{i}", CSV if export else MORNING, message,
                       (replace(field, "D1", value),) if durable else (), context=room)
        batch = Batch(disposition="modify_state", changes=[f"{field}|{value}|{message}"])
        if validate(case.evidence(), batch).error:
            raise ValueError("invalid candidate")
        yield case, batch.model_dump()


def compare(tape, model):
    cases = b8.b6.CASES
    prior, _ = b8.compare(Recording(b8.FIXTURE), cases)
    base = {r["case"]: r["batch"] for r in prior if r["arm"] == "direct"}
    for case, batch in [*((x, base[x.name]) for x in cases), *fresh()]:
        lines = batch["changes"] if batch else []
        results = [("base", [], "original", batch)]
        if lines:
            first, second = [select(tape, model, case, lines, rev) for rev in (False, True)]
            for name, (row, label, edited) in zip(("forward", "reverse"), (first, second)):
                results.append((name, [row], label, edited))
            agreed = first[2] == second[2]
            both = first[2] if agreed else dict(disposition="uncertain", changes=[])
            if first[2] is None or second[2] is None:
                both = None
            results.append(("agreement", [first[0], second[0]], "same" if agreed else "differ", both))
        else:
            results.extend((name, [], "skipped", batch) for name in ("forward", "reverse", "agreement"))
        for arm, calls, label, result in results:
            scored = outcome(case, arm, calls, result, label)
            yield dict(scored, model=model, suite="english" if case.name in base else "fresh",
                       state_match=snapshot(case, result), batch=result)


def report(rows):
    for suite in ("english", "fresh"):
        for arm in ("base", "forward", "reverse", "agreement"):
            group = [r for r in rows if r["suite"] == suite and r["arm"] == arm]
            print(group[0]["model"], suite, arm, totals(group),
                  "states", sum(r["state_match"] for r in group),
                  "wrong", [r["case"] for r in group if r["accepted"] > r["matched"]],
                  "miss", [r["case"] for r in group if r["expected"] > r["matched"]],
                  "flips", sum(r["action"] == "differ" for r in group))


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
        rows = list(compare(tape, model))
        if args.trace:
            for row in rows:
                print(json.dumps(row))
        else:
            report(rows)


if __name__ == "__main__":
    main()
