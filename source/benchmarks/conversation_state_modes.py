"""Replay annotated room turns locally. See conversation_state_modes.md."""
from __future__ import annotations

import argparse
from collections import Counter
import json
from pathlib import Path
import time

from agents.conversation_state import resolve
from benchmarks.modify_state_probes import generate
from chat.answer_modes import STATE_MODES


def local_model():
    """Share identical seeded decisions between arms. Keep all content in process."""
    cache = {}

    def ask(system, user, schema):
        key = system, user, schema
        if key not in cache:
            if cache and len(cache) % 10 == 0:
                time.sleep(60)
            body = dict(
                model="gemma4:e4b-mlx", stream=False, think=False,
                messages=[dict(role="system", content=system), dict(role="user", content=user)],
                options=dict(seed=1999, temperature=0.3, num_ctx=12288, num_predict=768),
                format=schema.model_json_schema())
            data = generate(json.dumps(body).encode())
            cache[key] = data["message"]["content"]
        return schema.model_validate_json(cache[key])

    return ask


def compare(rooms, ask):
    """Source-level score after each turn. The model never sees the annotations."""
    totals = {mode: Counter() for mode in STATE_MODES}
    for turns in rooms:
        sources = {}
        snapshots = {mode: [] for mode in STATE_MODES}
        previous = set()
        for source, turn in enumerate(turns, 1):
            sources[source] = turn["text"]
            expected = set(turn["active"])
            if not expected <= (previous | {source}):
                raise ValueError(f"Unknown or retired source at turn {source}")
            added, removed = expected - previous, previous - expected
            for mode, counts in totals.items():
                items = snapshots[mode]
                before = {item["source"] for item in items}
                try:
                    updated, _ = resolve(mode, items, sources, source, ask)
                except ValueError:
                    counts["invalid_response"] += 1
                    updated = items
                snapshots[mode] = updated
                after = {item["source"] for item in updated}
                counts["turns"] += 1
                counts["matched_state"] += int(after == expected and len(after) == len(updated))
                counts["required"] += len(added) + len(removed)
                counts["hit"] += len(added & after) + len(removed & (before - after))
                counts["wrong_add"] += len((after - before) - expected)
                counts["wrong_drop"] += len((before - after) & expected)
                counts["false_turns"] += int(expected == previous and updated != items)
            previous = expected
    return totals


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("sample", type=Path, help="Local JSON array of annotated rooms")
    args = parser.parse_args()
    print(json.dumps(compare(json.loads(args.sample.read_text()), local_model()), indent=2))
