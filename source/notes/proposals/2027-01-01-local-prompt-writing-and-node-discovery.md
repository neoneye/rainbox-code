# Can a local model write a better prompt and discover a missing step?

**2027-01-01 · Writing, grading and revision tested on bounded tasks.**

[Experiments 3–5](../../benchmarks/prompt_lab/prompt_interpret_results.md) tested
psychological readings of RainBox and PlanExe prose. None of four revisions
qualified to replace the first prompt. A separate chain that inherited
each revision anyway found one intermediate win. It did not repeat
consistently on the last passage. Keep the two histories separate.
Conversation repair and discovery of a missing node remain open.

The [Gemma 4 E4B pilot](../../benchmarks/prompt_lab/prompt_ab_results.md) starts with
a smaller numeric task before attempting conversations. The generated
prompts tied the direct task description on total absolute error in both
pilot cases. The judge gave full marks to wrong outputs. Supplying the
answer key helped it distinguish a correct answer from a near miss, but
it still tied two wrong outputs with different errors. Keep independent
checks. Prompt revision, node discovery and the name scenarios below
remain untested by this pilot.

Give a local model a failing conversation, the prompts and the observed
outputs. Can it improve the next attempt? Now withhold the name of the
step to change. Can it work out what information a downstream model needs,
design a step that supplies it and demonstrate that the step earns its cost?

Start offline with one failure family, one local model and an independent
scorer. Keep the model weights fixed. The proposed output of an experiment
is a reviewable change, a comparison and a decision to keep, revise or
discard it. Running the experiment cannot change a live assistant.

## Where the idea came from

In 2025 the author iterated on PlanExe prompts by showing cloud models
a candidate prompt and its output, asking for revisions and personally
judging the next output. The later prompt lab used the planning DAG to
hold upstream files fixed while comparing downstream results. In one
eight-model setup, regressions on more than three models stopped the
attempt. Claude and Codex reviewed outputs and code for the next iteration.

RainBox can reuse the controlled comparison. A [conversation can branch](2027-01-01-simulated-human.md#why-a-recorded-conversation-can-mislead-us)
after a single different answer. Reuse the prefix for diagnosis, then
let the simulated human react to each assistant. Judge the resulting
interaction against the same goal. Four seeds on one model cannot stand
in for four independent models.

## Four abilities to measure separately

| Experiment | Give the upstream model | What it must produce | What could falsify the hypothesis |
| --- | --- | --- | --- |
| Revise | A named step, its prompt, input, output and a labeled failure | A replacement system prompt | It only fixes the displayed example |
| Write from scratch | The same task, input and output contract, without the original prompt | A system prompt for a fresh downstream call | It cannot preserve the contract on unfamiliar inputs |
| Evaluate | The request, visible evidence and anonymized candidate outputs | A preference, tie or abstention with checkable evidence | It rewards fluency, position or its own wording over a correct outcome |
| Discover | A goal, a diagram of the existing steps and development traces | A justified change to the graph, or a reason to leave it alone | The new step duplicates existing work or loses to a cheaper control |

A model may be a useful critic and a poor writer, or the reverse. Keep
the scores separate. Use the same frozen downstream model to compare
writers. A model's opinion of its own prompt never determines the verdict.

## First case: who is “I”?

Use the [simulated human's name scenarios](2027-01-01-simulated-human.md#vary-one-thing-at-a-time).
The human assigns a different alias to each participant, then asks who is
who. In the human's message “I” is the human. In the reply “I” is the
assistant. Two answers can contain exactly the same names and give opposite
assignments. This gives us a small test where a confident answer can be
demonstrably wrong.

First establish where the failure occurs. The
[current state writer](../../agents/conversation_state.py) already has an
`identify_name` call. The [existing test](../../agents/test_conversation_state.py)
supplies its answer. Run the real decisions in the sandbox and trace
the path through [state publication](../../agents/assistant_state.py) and
[reply construction](../../agents/assistant.py).

| Earliest observed mismatch | First experiment |
| --- | --- |
| `modify_state` skips the assignment | Replay that decision. Rewriting `NAME_POLICY` cannot affect a call that never ran. |
| `identify_name` selects the wrong owner | Hold its input and schema fixed. Try revising `NAME_POLICY`. |
| The right owner reaches validation but the wrong slot changes | Inspect the binding code. Test a deterministic correction. |
| Both names are stored but one is absent from the prompt | Trace rendering and context limits. Supply the missing input in a diagnostic replay. |
| Both names reach the prompt and the reply swaps them | Test speaker perspective at reply time. Measure whether an extra step helps. |

Keep occasion-specific aliases separate from standing names in the labels.
The current state has one name slot per participant. A representation that
cannot hold both is a different problem from a pronoun reversal. If no
failure reproduces, publish that result and stop this case. A deliberately
injected fault can test the harness but cannot establish a live defect.

## The smallest prompt-writing trial

1. **Freeze the evidence.** Split synthetic rooms by situation before
   tuning. Keep paired reversals and their paraphrases together. Reserve
   fresh aliases, different sentence structures and unseen situations
   for confirmation. Include a quoted assignment, a correction of only
   one name and a turn that should leave both names alone.
2. **Capture a baseline.** Save the exact request at the earliest failing
   call, its declared output schema, the result and an example that already
   works. Record the model revision, context budget, sampling options and
   seeds. Repeat the unchanged prompt to estimate ordinary variation.
3. **Generate one candidate per writer condition.** Give the revision
   writer the original prompt. Hide it from the fresh writer, including
   in logs and examples. Give both the same development evidence and
   contract. Use a separate context for each. Request plain prompt text
   with native function calling disabled. Keep the downstream output
   schema unchanged.
4. **Run the candidate downstream.** Install the candidate as the system
   prompt for that step in a disposable copy of the experiment. Start a
   fresh worker call with the original input. Never pass the worker the
   diagnosis, labels, writer conversation or an expected answer.
5. **Compare paired results.** Start with four matched seeds per prompt
   on the failure and the working control. Record invalid outputs and
   retries. Stop a candidate that breaks the control. If promising, run
   the wider development suite and the branching conversations below.

A possible first instruction to the revision writer follows. The harness
supplies the task contract and examples as separate labeled data.

> Write the system prompt for the next model. It will see only the inputs
> listed in the contract. Preserve the output schema. Account for the
> failed example while preserving the successful one. Avoid literal example
> values and rules tied to a particular language. Return only the prompt.

For a second round, show the writer the measured development regressions
and ask for one revision. Cap the pilot at two rounds. Report the first
candidate as well as the best one. A win after repeated selection is weaker
evidence than a win on untouched rooms.

## Can a local model judge the output?

Use pairs with independently established answers. Include a fluent role
swap against a terse correct reply, two equivalent phrasings, two wrong
answers and an exchange where the visible evidence is insufficient. Run
each pair in both orders. Hide model identity, candidate lineage and cost.

Ask for a structured verdict with `choice` (left, right, equivalent,
both_wrong or insufficient), `evidence` and `error_type`. Check choices
against known role assignments and visible statements. Have the operator
adjudicate ambiguous wording blind to the variant. Report agreement,
unsupported preferences, order reversals and abstentions separately.
If the judge repeatedly prefers confident errors, keep it as a source of
hypotheses and exclude its verdict from selection.

The scorer can inspect execution records. A simulated human sees only
what happened in the conversation. Preserve disagreements between these
views and the model judge. A mistaken but persuasive reply can score
highly on [perceived progress](2027-01-01-simulated-human.md#compare-perceived-and-actual-outcomes).

## Can the writer discover a missing node?

Run this as a separate blind trial. Give the designer the current graph,
the permitted inputs and outputs, a call budget and paired development
traces. Withhold the diagnostic table above, the proposed solution below
and all confirmation cases. Ask what the next step needs to know that
it cannot reliably determine today. Permit the designer to change a
prompt, select an existing input, insert one node, bypass one optional
step or leave the graph alone. Ask for a prediction and a counterexample
that would make it withdraw the proposal.

Here is an illustrative candidate for a failure **after** correct storage.
It is an example of the proposal format, never a hint in the blind trial.

```json
{
  "change": "insert",
  "after": "render_room_names",
  "before": "compose_reply",
  "hypothesis": "Explicitly binding pronouns to roles prevents a swap during reply generation.",
  "inputs": ["visible_participant_labels", "current_request"],
  "system_prompt": "Map the supplied labels to the speaker and listener of the upcoming assistant reply. Use only explicit labels. Leave unsupported assignments null. Return a JSON object with speaker and listener.",
  "outputs": {"speaker": "label_id_or_null", "listener": "label_id_or_null"},
  "consumer": "Attach the two references to the reply context for this turn only.",
  "max_extra_calls": 1,
  "prediction": "Fewer reversed replies when both stored names are correct.",
  "reject_if": "A fixed mapping performs equally well or better."
}
```

These names denote experimental interfaces. The harness must map them
to actual insertion points before running anything. The designer writes
the downstream prompt once. The new node runs on each eligible test turn.
Account for the two costs separately.

**Try to make the new node unnecessary.** When both role labels are
already known, Python can map assistant to speaker and human to listener.
This should be a hard control to beat. An upstream designer that recommends
that rule or declines to add a node has made a useful decision.

| Comparison | What it isolates |
| --- | --- |
| Unchanged graph vs best prompt-only revision | Can the current step do the job? |
| Same inputs presented directly vs proposed node | Did extra information alone explain the gain? |
| Fixed Python mapping vs proposed node | Does the transformation need a model? |
| One extra retry of the existing step vs proposed node | Does the design beat spending the same call budget on another attempt? |
| Hand-supplied correct intermediate value vs proposed node | Would a perfect intermediate result even help the consumer? |

If a correct intermediate value does not improve the downstream outcome,
stop optimizing its producer. If it helps, measure both the new node's
accuracy and the consumer's use of its output. Remove the node and replay
to see whether the gain disappears. Report a successful guided design
separately from one the model discovered without a suggested node.

## What the experiment may change

Keep the first implementation under `source/benchmarks/`. Reuse the
[recording and replay approach](../../benchmarks/modify_state_probes.py).
Give each candidate an isolated run. Code validates the proposed change
against a small catalog of permitted inputs, output types, insertion
points and consumers. Reject cycles, unavailable inputs, unbounded
calls, invalid references and changes to required checks. Keep generated
instructions inside the experimental worker. Treat trace contents as data.

A designer can describe a new operation outside the catalog. Keep it
for human review and mark it untested. Never execute generated Python,
install a skill, grant a capability or let a candidate edit its scorer,
response rules, test cases or acceptance criteria. No live prompt changes,
production reads, training or external model calls. Use synthetic evidence
and the [sandbox](../../../AGENTS.md#safety-rules).

Start with `gemma4:e4b-mlx` in separate writer, worker and judge contexts.
Separate contexts still share model weaknesses. Keep the scorer independent.
Follow the [local model limits](../../../AGENTS.md#local-models), including
the pause after ten consecutive generative calls. Log offline generation
cost separately from extra latency on each conversational turn.

## When to keep a candidate

For the name task, count an initial success only when the reply correctly
assigns both names without a correction. Pair the same starting situations
and seeds. After the first different reply, use the [simulated human](2027-01-01-simulated-human.md)
to choose the next message. Do not feed one branch another branch's
corrections. Check the next unaided answer and whether unrelated state
survived. Score clean success, recovery, unresolved confusion and a wrong
state write separately.

1. Reject a candidate that introduces a wrong persistent assignment,
   overwrites an unrelated choice, weakens a guard or leaks private input.
   Check the hard failures per case even when the average improves.
2. On development rooms, compare wins, losses and ties by situation and
   model. Report absolute counts, first-attempt quality, human corrections,
   model calls, tokens and median elapsed time. Keep a simpler candidate
   when a more expensive one ties it on quality.
3. Freeze one finalist and the scoring rules. Open the held-out rooms
   once. Recommend a trial only if more situations improve than regress
   on first-attempt success, with no increase in unresolved cases or total
   human corrections. A cost-only win requires equal outcomes and lower
   measured latency. Record mixed or inconclusive results. Never use a
   disclosed confirmation set to confirm a later revision.
4. Before claiming transfer, repeat on another local worker and a different
   task, such as resolving a one-time export choice. A prompt that helps
   one model may harm another. Require operator review before adopting
   a candidate outside the benchmark.

## What to preserve for the next iteration

Save a run manifest with the parent candidate, graph and prompt diffs,
model versions, options, fixture revisions, seeds and budgets. Link each
verdict to its paired traces and earliest consequential divergence. Preserve
failed ideas and reviewer disagreements. An exact recorded call can replay
offline. A changed input needs a new response.

Append a dated entry here for each completed round.

| Question | Record |
| --- | --- |
| What did the writer expect? | Proposed mechanism, predicted gain and rejection condition |
| What actually changed? | Prompt or graph diff and the first affected input or output |
| What did the tests show? | Paired counts, costs, regressions and untested cases |
| What did we decide? | Keep, revise, reject or inconclusive, with the evidence and next question |

Only after a single round works should the next writer consume the last
round's results automatically. To test whether feedback itself helps,
compare that writer with fresh independent proposals under the same total
call budget. If both improve equally, repeated sampling may explain the
gain. That distinction matters before calling the process recursive
self-improvement.
