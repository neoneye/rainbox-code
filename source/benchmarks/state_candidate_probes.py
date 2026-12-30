"""Experiment B2. Replay locally by default. Only --run calls Ollama."""
import argparse
import json
from collections import Counter
from pathlib import Path

from benchmarks.modify_state_probes import MODEL
from benchmarks.state_candidate_scores import questions, rating_request, read_scores, select
from benchmarks.state_candidates import Pool, propose, recover
from benchmarks.state_writer import Batch, MODELS, assess, parse_edit, validate
from benchmarks.state_writer_cases import EXAMPLES
from benchmarks.state_writer_probes import LOCAL, Recording
from benchmarks.state_writer_score import outcome, totals
from llm.systemone import verify_local

FIXTURE = Path(__file__).parent / "fixtures" / "state_candidates.jsonl"
JUDGES = ("gemma", *MODELS)
HYBRID = "gemma+d3"
RECOVERY = "gemma-recovery"
ARMS = (*JUDGES, HYBRID, RECOVERY)


def rate(tape, case, pool, judge):
    if not pool.options or pool.failed:
        return [], {}
    ballot = pool.ballot(case.evidence())
    # Bound each ballot to 18 System One questions and Gemma's generation budget.
    calls, scores = [], {}
    for step, start in enumerate(range(0, len(pool.options), 3)):
        items = ballot["candidates"][start:start + 3]
        part = dict(ballot, candidates=[dict(c, id=i) for i, c in enumerate(items, 1)])
        if judge in ("gemma", RECOVERY):
            row = tape.request(case, judge, step, chat=rating_request(part))
        else:
            row = tape.request(case, judge, step, ballot=(part, questions(part)))
        calls.append(row)
        votes = read_scores(row, len(items), system_one=judge in MODELS)
        if votes is None:
            return calls, None
        for i, vote in votes.items():
            scores[start + i] = vote.model_copy(update={"id": start + i})
    return calls, scores


def coverage(case, pool, calls):
    """Use the key only to evaluate. Count each required mutation once per stage."""
    raw, sets = set(), []
    for call in calls:
        one = Pool()
        one.collect(case.evidence(), call["response"])
        sets.append(supported(case, one))
        if one.failed:
            continue
        for line in call["response"]["candidates"]:
            try:
                edit = parse_edit(line, case.evidence())
            except ValueError:
                continue
            raw.add((edit.op, edit.field, edit.target, edit.value))
    valid = supported(case, pool)
    return dict(case=case.name, expected=len(case.expected),
                raw=len(raw.intersection(case.expected)), proposed=len(raw),
                direct=len(sets[0]), effects=len(sets[1]), both=len(sets[0] & sets[1]),
                matched=len(valid), available=len(pool.options), rejected=len(pool.rejected),
                complete=bool(case.expected) and valid == set(case.expected),
                missing=[m for m in case.expected if m not in valid])


def supported(case, pool):
    # The first valid source is also the one select() sends to the B validator.
    return {m for m, lines in pool.options.items() if assess(
        case, dict(disposition="modify_state", changes=[lines[0]]))["matched"]}


def snapshot(case, raw):
    """Compare one-step active fields, independently of the reported disposition."""
    def apply(changes):
        state = {name: value for _, name, value in case.prior}
        for op, name, _, value in changes:
            if op == "close":
                del state[name]
            else:
                state[name] = value
        return state

    changes = validate(case.evidence(), Batch.model_validate(raw)).mutations if raw else ()
    return apply(changes) == apply(case.expected)


def compare(tape, cases=EXAMPLES):
    # Group model loads, reuse exactly the same candidates for every path.
    proposals = [propose(tape, x) for x in cases]
    expanded = [recover(x.evidence(), p) for x, (p, _) in zip(cases, proposals)]
    ratings = {}
    for judge in ("gemma", RECOVERY, *MODELS):
        ratings[judge] = []
        for i, (x, (base, _)) in enumerate(zip(cases, proposals)):
            if judge == RECOVERY and expanded[i].options == base.options:
                result = ratings["gemma"][i]
            else:
                result = rate(tape, x, expanded[i] if judge == RECOVERY else base, judge)
            ratings[judge].append(result)
    for index, (case, (base, calls)) in enumerate(zip(cases, proposals)):
        recovered = expanded[index]
        yield dict(arm="pool", **coverage(case, base, calls),
                   expanded=len(recovered.options), recoverable=len(supported(case, recovered)))
        for arm in ARMS:
            pool = recovered if arm == RECOVERY else base
            extra, scores = ratings["gemma" if arm == HYBRID else arm][index]
            review = None
            if arm == HYBRID:
                checks, review = ratings["d3:4b"][index]
                extra = extra + checks
                if review is None:
                    scores = None
            raw, labels = select(case.evidence(), pool, scores, review=review)
            action = "called" if extra else "skipped"
            row = outcome(case, arm, calls + extra, raw, action)
            yield dict(row, state_match=snapshot(case, raw), ballot=labels, batch=raw,
                       candidates=list(pool.options), rejected=pool.rejected)


def report(rows):
    coverage_counts = Counter()
    for r in rows:
        if r["arm"] == "pool":
            coverage_counts.update({k: v for k, v in r.items() if isinstance(v, int)})
            if r["missing"]:
                print("Missing", r["case"], r["missing"])
    print("Pool", dict(coverage_counts))
    for arm in ARMS:
        group = [r for r in rows if r["arm"] == arm]
        print(arm, totals(group))
        print("Decisions", dict(Counter(v for r in group for v in r["ballot"].values())))
        print("State matches", sum(r["state_match"] for r in group))
        for disposition in ("modify_state", "no_change", "uncertain"):
            part = [r for r in group if r["gold"] == disposition]
            print(disposition, sum(r["exact"] for r in part), "/", len(part),
                  "misses", [r["case"] for r in part if not r["exact"]])
        print("Wrong writes", [r["case"] for r in group if r["accepted"] > r["matched"]])


def sensitivity(tape):
    """Offline only. Reband the saved probabilities without changing any proposals."""
    from copy import deepcopy

    for threshold in (0.5, 0.65, 0.8):
        replay = deepcopy(tape)
        replay.live = False
        for row in replay.rows.values():
            if row["arm"] not in MODELS or row["error"]:
                continue
            for answer in row["response"].values():
                p = answer["p"]
                answer["label"] = ("yes" if p >= threshold else
                                   "no" if p <= round(1 - threshold, 2) else "unclear")
        rows = list(compare(replay, EXAMPLES))
        for arm in (*MODELS, HYBRID):
            group = [r for r in rows if r["arm"] == arm]
            counts = totals(group)
            print(arm, threshold, "matched", counts["matched"],
                  "wrong", counts["accepted"] - counts["matched"],
                  "exact", counts["exact"])


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--run", type=Path)
    mode.add_argument("--replay", type=Path)
    output = parser.add_mutually_exclusive_group()
    output.add_argument("--trace", action="store_true")
    output.add_argument("--sensitivity", action="store_true", help="Replay alternate decision thresholds")
    args = parser.parse_args()
    if args.run and args.sensitivity:
        parser.error("--sensitivity requires offline replay")
    tape = Recording(args.run or args.replay or FIXTURE, live=bool(args.run))
    if args.run:
        verify_local(LOCAL, MODEL)
    if args.sensitivity:
        sensitivity(tape)
        return
    rows = list(compare(tape))
    if args.trace:
        for row in rows:
            print(json.dumps(row, ensure_ascii=False))
    else:
        report(rows)


if __name__ == "__main__":
    main()
