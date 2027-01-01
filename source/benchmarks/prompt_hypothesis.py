"""Test whether a shared KPI diagnosis helps prompt writers on a different passage."""
import argparse
import json
from pathlib import Path

from benchmarks import prompt_ab as ab
from benchmarks import prompt_diverge as diverge
from benchmarks import prompt_hybrid as hybrid
from benchmarks import prompt_interpret as study

MODE = "hypothesis"
HYBRIDS = "hypothesis-hybrids"


def experiment(call, mode):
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

        if mode == HYBRIDS:
            proposals[arm] = {
                name: hybrid.hybrid(write, source["parents"]["SP1"], parent,
                                    task=study.TASK, deduplicate=dedup, hint=advice)
                for name, dedup in (("hybrid", False), ("deduplicate", True))
            }
        else:
            proposals[arm] = diverge.propose(
                write, [parent], passages["replay"], answer,
                writers={**diverge.WRITERS, "tweak": study.TWEAK}, hint=advice)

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
    parser.add_argument("--hybrids", action="store_true", help="Compare the two hybrid writers")
    args = parser.parse_args()
    variant = HYBRIDS if args.hybrids else MODE
    if args.run:
        result = ab.run(args.run, variant, runner=experiment, max_calls=12 if args.hybrids else 19)
    elif args.hybrids:
        result = ab.replay(args.replay, require_mode=variant, runner=experiment)
    else:
        result = replay(args.replay)
    print(json.dumps(result, indent=2, ensure_ascii=False))
