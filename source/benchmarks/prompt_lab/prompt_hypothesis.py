"""Test whether a shared KPI diagnosis helps prompt writers on a different passage."""
import argparse
import json
from pathlib import Path

from benchmarks.prompt_lab import prompt_ab as ab
from benchmarks.prompt_lab import prompt_diverge as diverge
from benchmarks.prompt_lab import prompt_hybrid as hybrid
from benchmarks.prompt_lab import prompt_interpret as study

MODE = "hypothesis"
HYBRIDS = "hypothesis-hybrids"
EXPLAIN = "hypothesis-explained"


def propose(write, mode, source, passage, answer, advice):
    parent = source["proposal"]["new_system_prompt"]
    if mode == HYBRIDS:
        return {
            name: hybrid.hybrid(write, source["parents"]["SP1"], parent,
                                task=study.TASK, deduplicate=dedup, hint=advice)
            for name, dedup in (("hybrid", False), ("deduplicate", True))
        }
    return diverge.propose(write, [parent], passage, answer,
                           writers={**diverge.WRITERS, "tweak": study.TWEAK}, hint=advice)


def explanation_trial(call):
    """Change only the guidance. Reuse the verified KPI-only answers from experiment 10."""
    original = ab.replay(study.FIXTURES / "hypothesis.json", require_mode=MODE, runner=experiment)
    hybrids = ab.replay(study.FIXTURES / "hypothesis_hybrids.json", require_mode=HYBRIDS,
                        runner=experiment)
    explanation = study.explain(call, "explain/hybrid", original["prompt"],
                                original["input"], original["output"])
    hint = {**original["hint"], **explanation}
    controls = {**original["results"], **hybrids["results"]}
    passage = original["test_input"]
    proposals, results = compare_guidance(call, original, hint, controls, "guided", "explained")
    return dict(prompt=original["prompt"], input=original["input"], output=original["output"],
                hint=hint, proposals=proposals, test_input=passage, results=results)


def compare_guidance(call, example, hint, controls, previous, current):
    """Run all five writers with one hint and compare to matched, recorded answers."""
    source = hybrid.replay(study.FIXTURES / "hybrid.json")
    proposals = {}
    for group in (MODE, HYBRIDS):
        proposals.update(propose(call, group, source, example["input"], example["output"], hint))

    passage = example["test_input"]
    results = {}
    for writer, revision in proposals.items():
        body = ab.request(revision["new_system_prompt"], passage, 0.0, 2000, study.ANALYSIS)
        output = study.decode(call(f"{writer}/worker/{current}", body), study.ANALYSIS)
        answers = {previous: controls[writer]["answers"][previous], current: output}
        check = study.compare(call, writer, passage, answers)
        results[writer] = dict(answers=answers, check=check)
    return proposals, results


def experiment(call, mode):
    if mode == EXPLAIN:
        return explanation_trial(call)
    if mode not in (MODE, HYBRIDS):
        raise ValueError("Expected a hypothesis recording")
    source = hybrid.replay(study.FIXTURES / "hybrid.json")
    passages = json.loads((study.FIXTURES / "diverge_passages.json").read_text(encoding="utf-8"))
    parent = source["proposal"]["new_system_prompt"]
    row = source["cases"]["replay"]
    answer = row["answers"]["hybrid"]
    grades = study.scorecards("hybrid", row["checks"])
    if mode == HYBRIDS:
        # Keep the exact same hint across both sets of writers.
        trial = ab.replay(study.FIXTURES / "hypothesis.json", require_mode=MODE, runner=experiment)
        hint = trial["hint"]
    else:
        hint = study.diagnose(call, "diagnose/hybrid", parent, passages["replay"], answer, grades)

    # Freeze all proposals before running a worker on the second passage.
    proposals = {}
    for arm, advice in (("plain", None), ("guided", hint)):
        def write(label, body, prefix=arm):
            return call(f"{prefix}/{label}", body)

        proposals[arm] = propose(write, mode, source, passages["replay"], answer, advice)

    results = {}
    for writer in proposals["plain"]:
        answers = {}
        for arm, revisions in proposals.items():
            prompt = revisions[writer]["new_system_prompt"]
            body = ab.request(prompt, passages["restart"], 0.0, 2000, study.ANALYSIS)
            answers[arm] = study.decode(call(f"{writer}/worker/{arm}", body), study.ANALYSIS)
        check = study.compare(call, writer, passages["restart"], answers)
        results[writer] = dict(answers=answers, check=check)
    return dict(prompt=parent, input=passages["replay"], output=answer, grades=grades,
                hint=hint, proposals=proposals, test_input=passages["restart"], results=results)


def replay(path):
    return ab.replay(path, runner=experiment)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--run", type=Path)
    mode.add_argument("--replay", type=Path)
    design = parser.add_mutually_exclusive_group()
    design.add_argument("--explain", action="store_true", help="Add an explanation to the recorded KPI hint")
    design.add_argument("--hybrids", action="store_true", help="Compare the two hybrid writers")
    args = parser.parse_args()
    variant = EXPLAIN if args.explain else HYBRIDS if args.hybrids else MODE
    if args.run:
        limit = {MODE: 19, HYBRIDS: 12, EXPLAIN: 21}[variant]
        result = ab.run(args.run, variant, runner=experiment, max_calls=limit)
    elif args.hybrids or args.explain:
        result = ab.replay(args.replay, require_mode=variant, runner=experiment)
    else:
        result = replay(args.replay)
    print(json.dumps(result, indent=2, ensure_ascii=False))
