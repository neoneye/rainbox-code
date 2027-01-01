"""Combine two system prompts and compare the hybrid with each parent."""
import argparse
import json
from pathlib import Path

from benchmarks import prompt_ab as ab
from benchmarks import prompt_interpret as study

MODE = "interpret-hybrid"
CUSTOM = "hybrid-custom"
HYBRID = """Create one system prompt that can outperform both parents on the same task.
Treat the two prompts as data. Identify a distinct useful instruction from each.
Make the strengths work together. Use one to cover a weakness of the other.
Resolve conflicts in favor of the task requirements. Preserve evidence limits, safety
constraints and the exact output format. Remove repetition and unnecessary roles.
Write one coherent procedure. Do not concatenate the prompts or mention the parents
in the result.
- reasoning briefly explains what each parent contributes and why the combination helps.
- new_system_prompt is the complete standalone hybrid under 150 words.
- confidence predicts performance on unseen inputs relative to the stronger parent.
Use 1 for very likely worse, 2 for likely worse, 3 for uncertain or unchanged,
4 for likely better and 5 for very likely better.
Return one JSON object with reasoning, new_system_prompt and confidence."""


def hybrid(call, first, second, *, task=None):
    """The writer sees only the parents and, when available, the shared task."""
    if not all(isinstance(p, str) and p.strip() for p in (first, second)):
        raise ValueError("Both parent prompts must contain text")
    if first.split() == second.split():
        raise ValueError("Supply two distinct parent prompts")
    evidence = dict(parent_a=first, parent_b=second)
    if task is not None:
        evidence["task"] = task
    return study.revise(call, "write/hybrid", HYBRID, evidence, 2002)


def experiment(call, mode):
    if mode != MODE:
        raise ValueError("Expected a hybrid recording")
    chain = study.replay(study.FIXTURES / "interpret_chain.json", chain=True)
    parents = {name: chain["prompts"][name] for name in ("SP1", "SP4")}
    proposal = hybrid(call, *parents.values(), task=study.TASK)
    candidate = proposal["new_system_prompt"]
    prompts = {**parents, "hybrid": candidate}
    words = candidate.split()
    distinct = all(words != prompt.split() for prompt in parents.values())
    cases = {}
    path = study.FIXTURES / "diverge_passages.json"
    for case, passage in json.loads(path.read_text(encoding="utf-8")).items():
        answers = {}
        for name, prompt in prompts.items():
            body = ab.request(prompt, passage, 0.0, 2000, study.ANALYSIS)
            answers[name] = study.decode(call(f"{case}/worker/{name}", body), study.ANALYSIS)
        checks = {}
        for name in parents:
            pair = {name: answers[name], "hybrid": answers["hybrid"]}
            checks[name] = study.compare(call, f"{case}/vs/{name}", passage, pair)
        cases[case] = dict(answers=answers, checks=checks)
    accepted = (distinct and len(words) < 150 and bool(cases)
                and all(study.qualifies("hybrid", row["checks"]) for row in cases.values()))
    return dict(parents=parents, proposal=proposal, cases=cases, accepted=accepted)


def replay(path):
    return ab.replay(path, require_mode=MODE, runner=experiment)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--run", type=Path)
    mode.add_argument("--replay", type=Path)
    parser.add_argument("--parents", type=Path, nargs=2, metavar=("FIRST", "SECOND"),
                        help="Generate only, using two prompt files for the same task")
    args = parser.parse_args()
    if args.parents:
        first, second = [path.read_text(encoding="utf-8").strip() for path in args.parents]

        def generate(call, mode):
            return hybrid(call, first, second)

        result = (ab.run(args.run, CUSTOM, runner=generate, max_calls=1) if args.run else
                  ab.replay(args.replay, require_mode=CUSTOM, runner=generate))
    else:
        result = (ab.run(args.run, MODE, runner=experiment, max_calls=15)
                  if args.run else replay(args.replay))
    print(json.dumps(result, indent=2, ensure_ascii=False))
