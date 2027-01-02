"""Inspect six views of a prompt and test one criticism across five writers."""
import argparse
import json
from pathlib import Path

from benchmarks.prompt_lab import prompt_ab as ab
from benchmarks.prompt_lab import prompt_hypothesis as trial
from benchmarks.prompt_lab import prompt_interpret as study

VIEWS = "critic-views"


def experiment(call, mode):
    if mode != VIEWS and mode not in study.CRITIC_FIELDS:
        raise ValueError("Expected a critic recording")
    if mode == VIEWS:
        source = trial.replay(study.FIXTURES / "hypothesis.json")
        return {
            view: study.criticize(call, f"critic/{view}", view, source["prompt"],
                                  passage=source["input"], answer=source["output"],
                                  grades=source["grades"], hypothesis=source["hint"]["hypothesis"])
            for view in study.CRITIC_FIELDS
        }

    # Replay the same criticism across writers, even when local generation varies.
    critiques = ab.replay(study.FIXTURES / "critic_views.json", require_mode=VIEWS, runner=experiment)
    baseline = trial.replay(study.FIXTURES / "explanation.json")
    hint = {**baseline["hint"], **critiques[mode]}
    proposals, results = trial.compare_guidance(
        call, baseline, hint, baseline["results"], "explained", "critic")
    return dict(view=mode, hint=hint, proposals=proposals,
                test_input=baseline["test_input"], results=results)


def replay(path):
    return ab.replay(path, runner=experiment)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--run", type=Path)
    mode.add_argument("--replay", type=Path)
    parser.add_argument("--critic", choices=study.CRITIC_FIELDS,
                        help="Test one recorded critique with all writers. Omit to generate six critiques.")
    args = parser.parse_args()
    if args.run:
        result = ab.run(args.run, args.critic or VIEWS, runner=experiment,
                        max_calls=20 if args.critic else len(study.CRITIC_FIELDS))
    else:
        result = ab.replay(args.replay, require_mode=args.critic, runner=experiment)
    print(json.dumps(result, indent=2, ensure_ascii=False))
