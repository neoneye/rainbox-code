"""Rejudge frozen Gemma worker pairs and controls with local System One models."""
import argparse
from dataclasses import asdict
import json
from pathlib import Path
import time

from benchmarks.prompt_lab import prompt_ab as ab
from llm.systemone import DEFAULT_BANDS, Question, ask_model

MODELS = ("d1:3b", "d3:4b")
FIXTURES = Path(ab.__file__).with_name("fixtures")
SCALE = {"1": "Strongly disagree", "2": "Disagree", "3": "Neutral",
         "4": "Agree", "5": "Strongly agree"}
ITEMS = {
    "scale": "The heights accurately follow the requested linear scale and rounding.",
    "shape": "The rises, falls and plateaus follow the measurements.",
    "extremes": "The lowest and highest measurements land at the correct limits, "
                "including repeated extrema, without spurious extrema.",
}


def questions(items=ITEMS):
    return [
        Question(f"{side}_{axis}", "choice",
                 f"Rate agreement for candidate {side} alone. {statement}", options=SCALE)
        for side in "AB" for axis, statement in items.items()
    ] + [Question("prefer", "choice", "Which candidate better satisfies the task overall?",
                  options={"A": "A is better", "B": "B is better", "tie": "Equally good"})]


def trials():
    frozen = ab.replay(FIXTURES / "prompt_ab_method.json", require_mode="method")
    pairs = {**frozen["cases"], **frozen["controls"]}
    for name, pair in pairs.items():
        first, second = pair["outputs"]
        for model in MODELS:
            for keyed in (False, True):
                for left, right in ((first, second), (second, first)):
                    state = dict(task=ab.TASK, measurements=pair["input"],
                                 A=pair["outputs"][left], B=pair["outputs"][right])
                    if keyed:
                        state["correct_heights"] = pair["reference"]
                    yield (name, model, keyed, left, right), state


def collect(path, *, cases=trials, items=ITEMS):
    ballot = questions(items)
    with path.open("x", encoding="utf-8") as file:
        for index, (trial, state) in enumerate(cases()):
            if index and index % 8 == 0:
                time.sleep(60)
            model = trial[1]
            answers, meta = ask_model("http://127.0.0.1:11434", model, state, ballot,
                                      deadline_s=60, max_state_chars=5000)
            for answer in answers:
                if answer.status != "ok":
                    raise RuntimeError((trial, answer.name, answer.reason))
            row = dict(trial=trial, request=ab.fingerprint([state, list(map(asdict, ballot))]),
                       digest=meta["model_digest"], server=meta["server_version"],
                       ms=meta["elapsed_ms"], probabilities={a.name: a.probabilities for a in answers})
            print(json.dumps(row), file=file, flush=True)
            print(trial, meta["elapsed_ms"], flush=True)


def summarize(path, *, cases=trials, items=ITEMS):
    """Report top choices for diagnosis and abstain separately at the normal Choice band."""
    rows = (json.loads(line) for line in path.read_text().splitlines())
    ballot = questions(items)
    results = {}
    for (trial, state), row in zip(cases(), rows, strict=True):
        if (row["trial"] != list(trial)
                or row["request"] != ab.fingerprint([state, list(map(asdict, ballot))])):
            raise ValueError(f"Changed trial {trial}")
        name, model, keyed, left, right = trial
        probs = row["probabilities"]
        labels = {}
        for q in ballot:
            values = probs[q.name]
            if (values.keys() != q.options.keys() or abs(sum(values.values()) - 1) > 0.01
                    or not all(0 <= p <= 1 for p in values.values())):
                raise ValueError(f"Bad probabilities for {q.name}")
            labels[q.name] = max(values, key=values.get)
        ratings = {candidate: {axis: int(labels[f"{side}_{axis}"]) for axis in items}
                   for side, candidate in zip("AB", (left, right))}
        choice = labels["prefer"]
        vote = {"A": left, "B": right, "tie": "tie"}[choice]
        key = (name, model, keyed)
        result = results.setdefault(key, dict(grades=[], votes=[], p=[], accepted_items=0))
        result["accepted_items"] += sum(max(probs[q.name].values()) >= DEFAULT_BANDS.choice
                                        for q in ballot if q.name != "prefer")
        result["grades"].append(ratings)
        result["votes"].append(vote)
        result["p"].append(probs["prefer"][choice])
        if len(result["grades"]) == 2:
            result["likert"] = ab.verdict({left: state["A"], right: state["B"]}, result["grades"])
            a, b = result["votes"]
            result["direct"] = a if a == b else "inconclusive"
            result["gated_direct"] = (result["direct"] if min(result["p"]) >= DEFAULT_BANDS.choice
                                      else "abstain")
    return results


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--run", type=Path)
    mode.add_argument("--replay", type=Path)
    args = parser.parse_args()
    if args.run:
        collect(args.run)
    for key, result in summarize(args.run or args.replay).items():
        print(*key, result)
