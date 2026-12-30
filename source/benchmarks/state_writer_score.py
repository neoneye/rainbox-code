"""Reconstruct paired trials from the same mandatory writer call per case."""
from collections import Counter
from math import ceil
from statistics import median

from benchmarks.state_writer import MODELS, assess, skip
from benchmarks.state_writer_react import optional

ARMS = ("writer", *MODELS, "react", "retry", "fallback")


def outcome(case, arm, calls, raw, action):
    return dict(case=case.name, group=case.group, arm=arm, action=action,
                gold=case.disposition, calls=len(calls),
                ms=sum(c["ms"] for c in calls),
                input=sum(c["input"] or 0 for c in calls),
                output=sum(c["output"] or 0 for c in calls),
                **assess(case, raw))


def trials(tape, cases):
    for case in cases:
        full = tape.rows["writer", case.name, 0]
        primary = outcome(case, "writer", [full], full["response"], "called")
        yield primary
        for model in MODELS:
            gate = tape.rows[model, case.name, 0]
            if skip(gate["response"]):
                empty = dict(disposition="no_change", changes=[])
                yield outcome(case, model, [gate], empty, "skipped")
            else:
                yield outcome(case, model, [gate, full], full["response"], "called")
        calls, raw, action = optional(case, tape)
        yield outcome(case, "react", calls, raw, action)
        retry = tape.rows.get(("writer", case.name, 1))
        attempts = [full, retry] if retry else [full]
        yield outcome(case, "retry", attempts, attempts[-1]["response"],
                      "retried" if retry else "called")
        # Exploratory replay. Never inspect correctness to decide which path to take.
        if primary["status"] == "unchecked":
            yield outcome(case, "fallback", [full, *calls], raw, action)
        else:
            yield dict(primary, arm="fallback")


def totals(rows):
    counts = Counter()
    for r in rows:
        counts.update({k: int(r[k]) for k in ("calls", "input", "output", "expected",
                                               "accepted", "matched", "exact", "ms")})
    times = sorted(r["ms"] for r in rows)
    return dict(n=len(rows), **counts,
                skipped=sum(r["action"] == "skipped" for r in rows),
                skip_positive=sum(r["action"] == "skipped" and r["expected"] > 0 for r in rows),
                false_update=sum(r["accepted"] > 0 and not r["expected"] for r in rows),
                unchecked=sum(r["status"] == "unchecked" for r in rows),
                median_ms=median(times), p95_ms=times[ceil(.95 * len(times)) - 1])


def target_counts(tape, cases, model):
    counts = Counter()
    for x in cases:
        review = tape.rows.get((model, x.name, 2))
        if review:
            writer = tape.rows["writer", x.name, 0]
            scored = assess(x, writer["response"])
            prefix = "supported" if scored["matched"] == scored["accepted"] else "unsupported"
            counts[prefix + "_" + (review["response"]["adopt"]["label"] or "unknown")] += 1
            counts["reviews"] += 1
            counts["review_ms"] += review["ms"]
        if not x.prior:
            continue
        row = tape.rows[model, x.name, 1]
        counts.update({k: row[k] or 0 for k in ("ms", "input")})
        counts["calls"] += 1
        targets = {target for _, _, target, _ in x.expected if target}
        for handle, answer in row["response"].items():
            gold = "changed" if handle in targets else "retained"
            counts[gold + "_" + (answer["label"] or "unknown")] += 1
    return dict(counts)
