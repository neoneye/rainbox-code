"""Exploratory replay of the last successful intermediate rewrite on the final passage."""
import argparse
import json
from pathlib import Path

from benchmarks.prompt_lab import prompt_ab as ab
from benchmarks.prompt_lab import prompt_interpret as study

MODE = "interpret-followup"


def experiment(call, mode):
    if mode != MODE:
        raise ValueError("Expected intermediate-prompt check")
    chain = study.replay(study.FIXTURES / "interpret_chain.json", chain=True)
    promoted = [r["child"] for r in chain["rounds"][:-1] if r["child"] == r["selected"]]
    if not promoted:
        raise ValueError("No intermediate revision passed both comparisons")
    name = promoted[-1]
    passage = study.passages()[5]  # Original holdout, even when new passages are appended.
    body = ab.request(chain["prompts"][name], passage, 0.0, 2000, study.ANALYSIS)
    answer = study.decode(call(f"5/worker/{name}", body), study.ANALYSIS)
    answers = {"SP1": chain["holdout"]["answers"]["SP1"], name: answer}
    check = study.compare(call, "5/vs/SP1", passage, answers)
    return dict(name=name, answers=answers, check=check)


def replay(path):
    return ab.replay(path, require_mode=MODE, runner=experiment)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--run", type=Path)
    mode.add_argument("--replay", type=Path)
    args = parser.parse_args()
    result = ab.run(args.run, MODE, runner=experiment) if args.run else replay(args.replay)
    print(json.dumps(result, indent=2))
