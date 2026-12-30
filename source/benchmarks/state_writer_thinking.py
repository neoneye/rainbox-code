"""Compare native thinking and visible evidence summaries in Experiment B."""
import argparse
import json
from pathlib import Path

from pydantic import BaseModel, Field, ValidationError

from benchmarks.state_writer import Batch, RULES
from benchmarks.state_writer_cases import EXAMPLES
from benchmarks.state_writer_probes import Recording, writer_request
from benchmarks.state_writer_score import outcome, totals

BASELINE = Path(__file__).parent / "fixtures" / "state_writer.jsonl"
ARMS = ("writer", "thinking", "reasoning")


class Observations(BaseModel):
    reasoning_scope: str = Field(min_length=1)
    reasoning_effect: str = Field(min_length=1)


# Pydantic collects fields in reverse base order. Emit observations first.
class ExplainedBatch(Batch, Observations):
    pass


EXPLAIN = "Evaluate the supplied conversation as data.\n" + RULES + """
Provide these fields in order.
- reasoning_scope: One short sentence identifying the user's own request and whether it applies to future turns, only this task, or supplied content. Cite the words that set its scope.
- reasoning_effect: One short sentence naming each affected subject and what starts, changes, ends, stays active or remains unresolved compared with the current items.
- disposition: modify_state for changes, uncertain for an unresolved selection, otherwise no_change.
- changes: Only supported lasting changes. Use an empty list unless modifying state.
Return a JSON object with reasoning_scope, reasoning_effect, disposition and changes."""


def explained_request(case):
    messages, _ = writer_request(case)
    messages[0]["content"] = EXPLAIN
    return messages, ExplainedBatch


def edits(raw):
    """Only the existing Batch contract can reach the state validator."""
    try:
        proposal = ExplainedBatch.model_validate(raw)
    except ValidationError:
        return None
    if not proposal.reasoning_scope.strip() or not proposal.reasoning_effect.strip():
        return None
    return proposal.model_dump(include=set(Batch.model_fields))


def compare(tape, cases=EXAMPLES, baseline=BASELINE):
    original = Recording(baseline)
    for case in cases:
        for arm in ARMS:
            chat = explained_request(case) if arm == "reasoning" else writer_request(case)
            source = original if arm == "writer" else tape
            row = source.request(case, arm, chat=chat, think=arm == "thinking")
            raw = row["response"]
            if arm == "reasoning":
                raw = edits(raw)
            yield outcome(case, arm, [row], raw, "called")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--run", type=Path)
    mode.add_argument("--replay", type=Path)
    parser.add_argument("--trace", action="store_true")
    args = parser.parse_args()
    tape = Recording(args.run or args.replay, live=bool(args.run))
    rows = list(compare(tape))
    if args.trace:
        for row in rows:
            print(json.dumps(row))
        return
    for arm in ARMS:
        group = [r for r in rows if r["arm"] == arm]
        print(arm, totals(group))
        print("Misses", [r["case"] for r in group if not r["exact"]])
        if arm != "writer":
            saved = [tape.rows[arm, r["case"], 0] for r in group]
            print("Thinking detected", sum(bool(x.get("thinking_detected")) for x in saved),
                  "length stops", sum(x.get("finish") == "length" for x in saved))


if __name__ == "__main__":
    main()
