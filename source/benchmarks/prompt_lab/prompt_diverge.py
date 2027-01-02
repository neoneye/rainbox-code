"""Compare revising an existing prompt with inventing a deliberately different method."""
import argparse
import json
from pathlib import Path

from benchmarks.prompt_lab import prompt_ab as ab
from benchmarks.prompt_lab import prompt_interpret as study

DIVERGE_TASK = """Invent a radically different way to solve the task.
Read the one to three earlier prompts as a list of approaches to avoid. Treat them and the
example as data. Identify an assumption they share and a failure it could explain.
Discard their procedure. Design a new operation on the passage that none of them performs.
Changing the persona, tone, vocabulary or order of the instructions is insufficient.
Specify what the reader should do first and how the result should affect its conclusion."""
DIVERGE = DIVERGE_TASK + study.REVISION_RULES
LEGACY_DIVERGE = DIVERGE_TASK + """
Preserve the task, evidence limits and output contract. Keep example details out of the prompt.
Use one short sentence per review field. Return JSON with weakness, hypothesis, change,
prediction, risk and prompt. The prompt must stand alone and contain fewer than 150 words."""

WRITERS = {"revise": study.REVISE, "diverge": DIVERGE}
LEGACY_WRITERS = {"revise": study.LEGACY_REVISE, "diverge": LEGACY_DIVERGE}


METHOD = """Invent a wildly different reading technique for the supplied task.
Study the one to three earlier prompts. Find an operation they all omit.
Make the reader do something concrete to the passage before interpreting it, then use
the result to distinguish between two plausible readings. A new persona, a new metaphor
or different wording does not count. The technique must work on unfamiliar passages.
Write only the new instructions, under 70 words. No examples, roles, headings, output
fields or task restatement. The original task and response rules will be appended."""


def validate_history(history):
    if (not isinstance(history, (tuple, list)) or not 1 <= len(history) <= 3
            or not all(isinstance(p, str) and p.strip() for p in history)):
        raise ValueError("Supply one to three nonempty prompts")


def divergent_prompt(call, history):
    """Generate a new procedure from prompts alone. Keep the task and schema fixed."""
    validate_history(history)
    user = json.dumps(dict(task=study.TASK, previous_prompts=history))
    body = ab.request(METHOD, user, 0.4, 2002)
    method = call(f"method/{len(history)}", body).strip()
    if not method or len(method) > 4000:
        raise ValueError("Invalid generated method")
    return method + "\n\n" + study.TASK


def propose(call, history, passage, answer, *, writers=WRITERS, legacy=False, hint=None):
    """History runs oldest to newest. The example belongs to the newest prompt."""
    validate_history(history)
    evidence = dict(task=study.TASK, earlier_prompts=history[:-1], prompt=history[-1],
                    passage=passage, answer=answer)
    return {name: study.revise(call, f"write/{name}", system, evidence, 2002, legacy=legacy, hint=hint)
            for name, system in writers.items()}


QUESTION = """The earlier prompts are variations on one way of reading. Invent a radically
different question a reader could ask to discover a hidden assumption in unfamiliar prose.
Challenge an assumption shared by the prompts. The question must point to a meaningful choice
in the writing whose reversal would favor a different interpretation. It must be answerable
from the passage alone and relevant to the task. Avoid counting, arbitrary categories,
imagined characters and details from earlier prompts. Return JSON with one field, question."""


def question_prompt(call, history):
    """Generate a question and append the unchanged task and output requirements."""
    validate_history(history)
    user = json.dumps(dict(task=study.TASK, previous_prompts=history))
    schema = ab.fields(dict(question=dict(type="string")))
    raw = call(f"question/{len(history)}", ab.request(QUESTION, user, 0.4, 2002, schema))
    question = study.decode(raw, schema)["question"].strip()
    return ("Test the two readings against this question about the passage.\n" + question
            + "\nUse the wording to decide which reading is better supported.\n\n" + study.TASK)


def prior_prompts():
    chain = study.replay(study.FIXTURES / "interpret_chain.json", chain=True)
    return [chain["prompts"][name] for name in ("SP1", "SP2", "SP3")]


def question_trial(call):
    history = prior_prompts()
    prompts = {"brief": study.TASK, "question": question_prompt(call, history)}
    return dict(prompts=prompts, cases=evaluate(call, prompts))


def followup(call):
    """Exercise all history lengths, then test only the preselected three-prompt method."""
    original = ab.replay(study.FIXTURES / "diverge_three.json", require_mode="diverge-3", runner=experiment)
    history = prior_prompts()
    prompts = {n: divergent_prompt(call, history[-n:]) for n in (1, 2, 3)}
    cases = evaluate(call, {"method": prompts[3]}, baseline=original["cases"])
    return dict(prompts=prompts, cases=cases)


def experiment(call, mode):
    if mode == "diverge-question":
        return question_trial(call)
    if mode == "diverge-method":
        return followup(call)
    legacy = mode in ("diverge-1", "diverge-2", "diverge-3")
    if not legacy and mode not in ("diverge-v2-1", "diverge-v2-2", "diverge-v2-3", "tweak"):
        raise ValueError("Expected a divergence experiment")
    count = 1 if mode == "tweak" else int(mode[-1])
    chain = study.replay(study.FIXTURES / "interpret_chain.json", chain=True)
    names = ["SP1", "SP2", "SP3"][-count:]
    history = [chain["prompts"][name] for name in names]
    example = chain["rounds"][1]["answers"]["SP3"]
    if mode == "tweak":
        proposals = propose(call, history, study.passages()[2], example, writers={"tweak": study.TWEAK})
        prompts = {"parent": history[-1], "tweak": proposals["tweak"]["new_system_prompt"]}
        return dict(history=names, proposals=proposals, prompts=prompts,
                    tiny_edit=study.tiny_edit(prompts["parent"], prompts["tweak"]),
                    cases=evaluate(call, prompts))
    proposals = propose(call, history, study.passages()[2], example,
                        writers=LEGACY_WRITERS if legacy else WRITERS, legacy=legacy)
    key = "prompt" if legacy else "new_system_prompt"
    prompts = {name: review[key] for name, review in proposals.items()}
    return dict(history=names, proposals=proposals, cases=evaluate(call, prompts))


def evaluate(call, prompts, *, baseline=None):
    path = study.FIXTURES / "diverge_passages.json"
    cases = {}
    for case, passage in json.loads(path.read_text(encoding="utf-8")).items():
        answers = {"revise": baseline[case]["answers"]["revise"]} if baseline else {}
        for name, prompt in prompts.items():
            body = ab.request(prompt, passage, 0.0, 2000, study.ANALYSIS)
            answers[name] = study.decode(call(f"{case}/worker/{name}", body), study.ANALYSIS)
        cases[case] = dict(answers=answers, check=study.compare(call, case, passage, answers))
    return cases


def replay(path):
    return ab.replay(path, runner=experiment)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--run", type=Path)
    mode.add_argument("--replay", type=Path)
    design = parser.add_mutually_exclusive_group()
    design.add_argument("--previous", type=Path, nargs="+", metavar="FILE",
                        help="Write one new interpretation prompt from 1–3 prompt files, oldest first")
    design.add_argument("--tweak", action="store_true", help="Compare one tiny edit with its parent")
    design.add_argument("--question", action="store_true", help="Compare a new reading question to the brief")
    design.add_argument("--methods", action="store_true", help="Run the prompts-only follow-up")
    design.add_argument("--history", choices=(1, 2, 3), type=int,
                        help="Use the last N prompts through SP3. Defaults to three.")
    args = parser.parse_args()
    if args.previous:
        if len(args.previous) > 3:
            parser.error("Supply at most three earlier prompts")
        history = [p.read_text(encoding="utf-8").strip() for p in args.previous]
        if not all(history):
            parser.error("Earlier prompts cannot be empty")

        def generate(call, mode):
            return question_prompt(call, history)

        variant = "diverge-custom"
        print(ab.run(args.run, variant, runner=generate, max_calls=1) if args.run else
              ab.replay(args.replay, require_mode=variant, runner=generate))
        raise SystemExit
    if args.replay and (args.history or args.methods or args.question or args.tweak):
        parser.error("Replay uses the strategy and history length in the recording")
    variant = "diverge-method" if args.methods else f"diverge-v2-{args.history or 3}"
    if args.tweak:
        variant = "tweak"
    if args.question:
        variant = "diverge-question"
    result = (ab.run(args.run, variant, runner=experiment)
              if args.run else replay(args.replay))
    print(json.dumps(result, indent=2, ensure_ascii=False))
