# Can the prompt creator reduce conversational amnesia?

**2027-01-02 · Proposal.** Prompt evolution has run on text interpretation.
The conversation experiments below have not run. No live prompt changes.

Can a local model write instructions that help RainBox remember **who said
what, which decision changed and what should stay untouched**? Would the
same amount of inference spent generating independent prompts do just as
well? Start with one decision that Python can grade. If the experiment
works, repeat it when changing local models.

## Why change tasks?

In the [450-call search and blind tests](../../benchmarks/prompt_lab/prompt_chains_results.md),
a wild mutation took #23 from 26 to 19.5. Its follow-up #33 scored 27
on each of three search passages. Discarding the intermediate prompt
would have lost that branch. Yet #33 scored 23 on each reserved passage.
Its instructions prescribed an explanation that the text did not always
support.

The judge also changed the apparent winner. #29 alone beat the original
in both answer orders on both texts and had a higher individual mean.
For #28 the judge always preferred the first answer. A stronger preference
from the same model would still leave us asking whether the answer was
right.

In a synthetic room we can decide before inference which participant owns
a name, which source supports it and which earlier choices must survive.
That gives the writer concrete evidence of failure and lets us test whether
the search improves the assistant's behavior.

## First experiment · two names and a correction

Use [Loop + Guarded State](../conversation-state.md) in the [sandbox](../../../AGENTS.md#safety-rules)
with synthetic messages. Begin with an unrelated standing export preference.
Each row below is a separate human turn. Score the state after **each**
turn, including the preference.

| Human message | Assistant name | Human name | Expected change |
| --- | --- | --- | --- |
| Your name is Finch. | Finch | — | Add only the assistant name |
| My name is Reed. | Finch | Reed | Add only the human name |
| Translate “My name is Ash.” | Finch | Reed | No persistent change |
| Call me Lake instead. | Finch | Lake | Replace only the human name |
| Which name is yours and which is mine? | Finch | Lake | No write, answer both from the assistant's perspective |

Swap the assignment order, then swap the names while keeping the roles.
Include a correction to the assistant, a third person's name and a quoted
assignment with no adoption. Label temporary aliases separately. The
current representation has one standing name per participant and allows
one edit per turn. Keep cases requiring richer state in a separate list.

### Find the earliest failure before spending a search budget

Follow the [node discovery proposal](2027-01-01-local-prompt-writing-and-node-discovery.md)
through the [state resolver](../../agents/conversation_state.py). Record the
unchanged path first. Replace just the suspect output with the known correct
value in a diagnostic replay. Does the next observable error disappear?

- If `modify_state` skips the assignment, examine `POLICY`. The name
  classifier never saw the message.
- If `identify_name` chooses the wrong owner, vary only `NAME_POLICY`.
  Keep the actual message-only input and `NameAssignment` schema. Python
  checks the exact participant and literal name, including `neither` and
  an empty string on negative cases.
- If the owner is right but the wrong slot changes, inspect binding,
  validation and saved evidence. If both slots are right, check rendering
  and the reply. A missing input or a binding defect calls for a different
  experiment.

Stop this pilot if no reproducible name-classification error occurs on
the actual path, or if supplying the correct owner does not help. Record
that result. A synthetic fault can test the harness but cannot justify a
prompt change. The [earlier replay](../../benchmarks/conversation_state_modes.md#local-replay)
predates the name check and cannot establish its accuracy.

## Does evolution earn its cost?

The following is a proposed first budget for **isolated name classification**
once the failure is localized. Use `gemma4:e4b-mlx` locally. Freeze the
model digest, inference settings, input serialization, schema, examples,
case labels and scoring code before generating candidates. Give every
prompt the same eight development inputs, including cases already solved.
Keep paraphrases, reversed pairs and all turns from a room in one split.
Reserve different situations and sentence structures for confirmation.

| Stage | What runs | Calls |
| --- | --- | ---: |
| Shared baseline | Current prompt on eight inputs | 8 |
| Shared starts | Five prompt generations, eight classifications each | 45 |
| Evolution | Four new prompts, nine feedback calls and 32 classifications | 45 |
| Independent sampling | Five fresh prompts and 40 classifications | 45 |
| Planned total | One sample per prompt and input, before retries | 143 |

Adapt the [five starting directions](../../benchmarks/prompt_lab/prompt_starts.py)
to name classification. The current writer instructions assume a psychological
reading. Preserve the output contract even for a deliberately vague rewrite.
Both branches inherit the same best four starts. In the evolution branch,
try a wild rewrite, its immediate repair even if it scored poorly, a hybrid
of two parents that failed on different cases, and a tiny edit. If the
parents failed on identical cases, record that and use the two best distinct
prompts. For each edit, ask for a diagnosis and a criticism. Spend the ninth
feedback call comparing the wild rewrite with its parent before repair.
Show the reviser one or two development examples and the exact field
differences. Keep criticism and proposed fixes in the trace.

Give the five independent writers the same task contract and access to
the same labeled development examples. Use fresh seeds. Hide ancestors,
candidate predictions and criticism. This branch spends the cost of the
nine feedback calls on a fifth prompt and its eight tests. Never rank a
partial candidate.

Reserve three retries per branch and one for the shared stages, only for
failed prompt generation or feedback. Score each classification on its
first attempt. Count every call toward the 150-call search limit. Report
actual calls, tokens and elapsed time. Follow the [local cooling rule](../../../AGENTS.md#local-models).
Keep diagnostic replay and later confirmation separately budgeted. Stop
at the boundary and save a resumable checkpoint.

Reuse the [call journal](../../benchmarks/prompt_lab/prompt_tree.py) and
[mutation schedule ideas](../../benchmarks/prompt_lab/prompt_chains.py). The current
[three-passage scorer](../../benchmarks/prompt_lab/prompt_three.py) measures writing
quality. For this trial rank by exact classifications, then fewer false
assignments, then lower measured cost. Count malformed responses as
failures. A prompt that always abstains misses every required assignment.
Also report results by case family so a large group of easy negatives
cannot hide a role reversal.

## What counts as a win?

Freeze one finalist per branch, including an unchanged starter if it won.
Run the current prompt and both finalists on the same 12 fresh synthetic rooms
(six pairs with the roles or order reversed).
If both branches chose the same prompt, record a tie. Give each run its own
state. Use the real guards. Extend the [room replay](../../benchmarks/conversation_state_modes.py)
beyond active source IDs. Check participant, exact value, supporting
source and span, untouched items and the rendered state. Count how often
the target call was reached. Report the first wrong turn in each room
separately from later turns that inherited the error.

A room passes if every expected state transition is correct and the
assistant identifies both owners on the first attempt. Report each
reversed pair together so that guessing by position is visible.

Ask for both identities again after an unrelated exchange. Inspect the
normal reply. Run a fixed two-field probe on a copy of the same context
so the probe cannot teach the assistant the answer. Mark unclear prose for review. A correct probe alone cannot establish
a correct conversation. Compare with plain Loop on the same short rooms
to see whether recent messages already suffice.

- **Better prompt.** Require more rooms repaired than broken against the
  current prompt, with no new wrong persistent writes, lost unrelated
  items or extra human corrections. Report exact paired counts and latency.
- **Evidence for evolution.** Apply the same comparison against independent
  sampling. If both approaches improve equally, keep the simpler procedure.
  Repeat with new seeds and fresh rooms before attributing a gain to a
  particular operator.
- **Stop or reject.** Reject a new unsafe write even if the average rises.
  Record ties, inaccessible evidence and unresolved cases. Retire the
  confirmation rooms once inspected. They can become regression tests.

## Two later experiments

### Evolve conversations that expose mistakes

Start with the [simulated human](2027-01-01-simulated-human.md). Give one
population the job of finding short conversations that break the best
writer. Give the other population the job of repairing those failures
while retaining earlier successes.

Generate a hidden sequence of intended edits in Python. Let the challenger
vary wording, turn order, intervening topics and quoted material. Require
a check that the resulting text still expresses the labeled intent. Use
controlled templates first and manually review ambiguous paraphrases.
Reward a distinct, reproducible failure on a valid case. Minimize it to
the shortest sequence that still fails and save it alongside its reversal.

Freeze the challenger while comparing writers. A simulated human can
correct a wrong answer or continue after a good one. Score first success,
corrections needed and eventual recovery. Never replay a correction from
one branch into another. Keep a fixed regression suite and fresh private
confirmation rooms outside both populations.

### Improve the prompt creator itself

Once a fixed search repeatedly beats independent sampling, change one
creator prompt at a time. Start with the critic. Compare its descendants
with those produced by the existing critic and by skipping criticism.
Use the same starting population, cases, seeds and total call ceiling.
Measure how often a descendant repairs an unseen room without damaging
another, including descendants two edits away. Track cost per additional
room solved. An eloquent diagnosis earns no credit on its own.

Run under `source/benchmarks/` with native tool calling disabled.
Keep the scorer, test partitions, permissions, call limits and acceptance
rules outside the editable set. A proposed change is data for offline
review. It cannot run generated code, install a skill, grant access,
modify a live prompt or read production rooms.

## Where else could this work?

| Candidate task | Independent check |
| --- | --- |
| Update conversation state | Required edits made, unrelated facts preserved, no unsupported writes |
| Resolve speaker perspective | Both owners correct after role and order reversals |
| Compress memory | Answers to fixed questions before and after compression, including revoked facts |
| Detect contradictions | Labeled conflicts found and compatible statements left alone |
| Decompose a task | Required dependencies respected and a sandbox task completed |
| Choose a skill | Correct choice or abstention against a fixed catalog, with execution disabled |
| Locate a root cause | Earliest known fault found in a replay with a seeded error |
| Simulate a human | Distinct reproducible misunderstandings per valid conversation |
| Revise a PlanExe node | Same upstream artifacts, paired downstream checks across workers |
| Improve a mutation operator | Additional unseen rooms solved under the same inference budget |

## What survives a model change?

For each installed model, first run the existing prompt unchanged. Then
compare a prompt tuned on the old model with one tuned on the new model.
Keep all three on the same fresh confirmation inputs. This distinguishes
a model upgrade from a prompt improvement and shows whether retuning earns
its cost.

Produce a local report with the baseline, prompt diffs, both parents of
each hybrid, the writer's hypothesis, the first changed decision, downstream
effects, regressions and cost. Preserve rejected branches. Keep raw traces
local and publish only aggregate results. The operator decides whether a
candidate deserves a separate trial in RainBox.
