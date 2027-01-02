"""Independent, post-selection checks on the first revision and final holdout."""
import argparse
from pathlib import Path

from benchmarks.prompt_lab import prompt_ab_judges as judges
from benchmarks.prompt_lab import prompt_interpret as study


def trials():
    report = study.replay(study.FIXTURES / "interpret_pilot.json")
    passages = study.passages()
    final = report["survivor"]
    # Reuse the untouched Gemma answers. If no revision survived, test the
    # original against the raw task brief rather than comparing it to itself.
    pairs = [
        ("revision", passages[1], report["rounds"][0]["answers"], "SP1", "SP2"),
        ("holdout", passages[5], report["holdout"]["answers"],
         "brief" if final == "SP1" else "SP1", final),
    ]
    for name, passage, answers, first, second in pairs:
        for model in judges.MODELS:
            for a, b in ((first, second), (second, first)):
                state = dict(task=study.TASK, passage=passage, A=answers[a], B=answers[b])
                yield (name, model, False, a, b), state


def replay(path):
    return judges.summarize(path, cases=trials, items=study.RUBRIC)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--run", type=Path)
    mode.add_argument("--replay", type=Path)
    args = parser.parse_args()
    if args.run:
        judges.collect(args.run, cases=trials, items=study.RUBRIC)
    for (name, model, _), result in replay(args.run or args.replay).items():
        print(name, model, result)
