# Can Gemma invent a different way to read a passage?

**2027-01-01 · Experiment 6.** Changing the writer instruction at a fixed
temperature produced a different method. None of the three designs showed
a consistent gain. The strongest warning came from an apparently successful
answer to a nonsensical instruction.

## What changed

[Experiments 3–5](prompt_interpret_results.md) varied temperature for
the initial prompts. They then used one revision instruction at a fixed
temperature. Here we held the writer at 0.4 with seed 2002 throughout.
The [new benchmark](prompt_diverge.py) accepts one to three previous
prompts, oldest first. We took SP1, SP2 and SP3 from the diagnostic chain.
The two [test passages](fixtures/diverge_passages.json) concern
[restarting with context](../../notes/proposals/2026-06-30-memory-design-patterns.md)
and [what a changed conversation makes disappear](../../notes/proposals/2027-01-01-simulated-human.md).
Neither passage went to the writers.

We used local `gemma4:e4b-mlx` for all 28 calls. Each pair of workers saw
the same input at temperature 0 and seed 2000. Gemma graded anonymous
answers in both orders on the same six 1–5 items as before. A winner
must have a higher total both times. These are exploratory comparisons
on two passages using a single model for writing, answering and judging.

| New strategy | Compared with | Restart | Conversation replay |
| --- | --- | --- | --- |
| [Replace the method](fixtures/diverge_three.json) | Existing improver | Tie | Existing improver |
| [Invent a procedure](fixtures/diverge_methods.json) | Same recorded improver answers | New procedure | Inconclusive |
| [Invent a question](fixtures/diverge_question.json) | Unmodified task brief | Task brief | Tie |

The controls differ. These rows cannot establish a ranking of the three
writers. The last two trials reuse the test passages after seeing the
preceding failures.

### 1 · Replace the method

Both writers received identical history, SP3's input about database
storage and its answer. Only the writer's system prompt changed. The
existing improver shifted the focus toward structural tensions. Its rival
asked the worker to map two data structures onto an executive and an
auditor. That is a different procedure, but it assumes future passages
also describe two data structures. The worker invented both roles when
the new text was about evaluating conversations.

The rival also renamed all three response fields. Constrained decoding
kept the original keys, so a valid worker response hid an invalid instruction.

### 2 · Keep the task fixed and invent just the procedure

We removed the example input and answer. The writer received the task
and only the most recent N prompts. Code appended the original task
verbatim. No procedure was chosen based on its score.

| History | Proposed procedure |
| --- | --- |
| SP3 | Fold the text into thirds and read the strips in sequence. |
| SP2, SP3 | Count prepositions and use the count to select a concept. |
| SP1, SP2, SP3 | Count vowels and choose between unspecified categories. |

Only the three-prompt version ran downstream. The answer about scope
control beat the existing improver in both orders. The output showed
no evidence that counting vowels helped. The task appended by the runner
was sufficient to elicit a coherent reading. We did not isolate the effect
of counting and would reject this instruction despite the win.

### 3 · Invent a question about meaning

Give the writer a narrower job. It must ask how reversing a choice in the
wording would change which reading is better supported. The runner wraps
the question in a short instruction and appends the unchanged task.
With three earlier prompts Gemma asked whether emphasizing success over
difficulty would shift the tension from internal struggle to external
resistance. This is a different approach, although it presupposes a
struggle that the source may never describe.

The task alone won 22–17 and 23–18 on restart. The two versions tied
18–18 in both orders on conversation replay. Keep the question writer
available for exploration. No candidate replaces the assistant's prompts.

## Reproduce

From `source/`, the following commands replay all three recordings offline.

```bash
venv/bin/python -m unittest benchmarks.prompt_lab.test_prompt_diverge
venv/bin/python -m benchmarks.prompt_lab.prompt_diverge --replay benchmarks/prompt_lab/fixtures/diverge_three.json
venv/bin/python -m benchmarks.prompt_lab.prompt_diverge --replay benchmarks/prompt_lab/fixtures/diverge_methods.json
venv/bin/python -m benchmarks.prompt_lab.prompt_diverge --replay benchmarks/prompt_lab/fixtures/diverge_question.json
```

For a single new interpretation prompt, supply one to three plain-text
prompt files, oldest first. The command prints the ready-to-use system
prompt. The recording holds the model response and a request hash.
Use the same files in the same order with `--replay` to reproduce it.

```bash
venv/bin/python -m benchmarks.prompt_lab.prompt_diverge --run /tmp/new-question.json --previous first.txt second.txt third.txt
```

For the experiments use `--run` with a fresh output file and one of
`--history 3`, `--methods` or `--question`. The first also accepts 1 or 2.
The methods follow-up uses the checked-in comparison. Allow 60 seconds
between batches per the [local limits](../../../AGENTS.md#local-models).
