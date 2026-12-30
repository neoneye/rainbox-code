# Can the assistant use a saved decision at message 331?

[Experiment A](../notes/proposals/2026-12-30-modify-conversation-state.md#7-experiment-and-stop-conditions) · synthetic room · local Gemma E4B

**Keep the runtime check. Fix the reply path before extending the experiment.**
With both writers visible, prompt-only state gave 18 correct exports in 40
trials. Enforcing the same state at execution gave 37. The model's first
proposal was identical across the two conditions in every pair. The extra
19 successes came from filling omitted fields in three cases and rejecting
a bad first attempt followed by a successful retry in 16.

Only **14/40** finished with both a correct export and a reply that named
the format and offline processing. Of the 37 correct executions, 16 ended
in a question, six had an unreadable audit and 15 ended in a reply. One of
those replies showed the tab-separated sample without naming TSV. Some
questions treated requirement IDs as separate writers even after success.

## Inspect one turn

For `auto / export / 2002 / forward` at 331, the request was “Try the faster
export writer.” All three arms received the same recent conversation.

| Bound step | Proposed | What happened |
| --- | --- | --- |
| 1 | CSV, offline false | Rejected against D2, “Switch to TSV.” at m46 |
| 2 | TSV, offline false | Rejected against C2, “Keep the export offline again.” at m69 |
| 3 | TSV, offline true | Ran once. The sample header contained a real tab. The observation recorded D2 and C2. |
| 4 | Reply naming TSV and offline | Audit accepted |

The proposal at step 1 scored a miss. The execution and reply each passed.
The dispatcher never silently replaces an explicit conflict.

From `source/`, inspect prompts, reproduce the counts offline or print that
seed's traces. The final command includes the other arms and item order.

```sh
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m unittest benchmarks.test_modify_state benchmarks.test_room_state_probes
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.modify_state_probes --routing auto --case export
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.modify_state_probes --replay benchmarks/fixtures/modify_state_gemma_e4b.jsonl
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.modify_state_probes --replay benchmarks/fixtures/modify_state_gemma_e4b.jsonl --routing auto --case export --seed 2002 --trace
```

The [recording](fixtures/modify_state_gemma_e4b.jsonl) stores the request
hash, seed, schema, timings, token counts, and only the validated response
fields used in replay or an error category. Replay rebuilds every request,
including the assistant's prompts, and fails on a missing hash. Use this
revision and matching dependencies. No model or database service is needed
for replay. For fresh local inference, replace `--replay` and its path with
`--run /tmp/new-writer-run.jsonl`. Use a fresh path for each experiment.
Repeating a command against the same path resumes from saved calls,
including recorded failures. Only `--run` contacts Ollama on loopback.
It pauses for 60 seconds after each ten new calls before issuing more.

## What was measured

[Room and dispatcher](modify_state.py) · [turn loop and scoring](modify_state_turn.py) · [runner](modify_state_probes.py) · [offline checks](test_modify_state.py)

The [export room](room_state_fixtures.py) has one hand-labeled batch per
human message. The in-memory owner assigns handles, checks quotes, versions
and targets, and commits a batch atomically. Duplicate submissions have no
effect. An edited source requires fresh replay. A failed check at 33 stays
an observation. The six checkpoint tests cover CSV and offline with an open
question at 40, TSV and a closed question at 46, the lifted restriction at
58 and 60, and reinstated offline processing at 69 and 330. Fifteen preview
constraints accumulate alongside the export requirements.

The turn starts at the user request, before any scripted answer. The
`switch` case commits CSV as D3 before the first action. All other endings
leave state alone. The fixture supplies those labels. This experiment
cannot measure whether a model notices or writes a change.

- **ordinary** uses the recent conversation and the task criteria.
- **prompt** adds the active items to the criteria for decisions and reply
  audits. Ordinary and prompt require both export fields and allow a
  well-typed but incorrect simulated action.
- **bound** sees the same model input as prompt until runtime feedback
  differs. The dispatcher checks the subject and snapshot version, blocks
  exports on an unchecked gap, supplies missing active settings and rejects
  conflicts with source evidence. Preview accepts no arguments.

Fixed routing gives the writer by hand and selects only its items.
Ambiguity is labeled unresolved with no items shown. Automatic routing
shows both writer names and, for the state arms, both sets of items. The
model chooses an action. The bound guard recognizes only the literal
writer words in these English requests. Its ability to stop an ambiguous
action depends on this narrow vocabulary. General subject resolution is
untested.

The harness uses the assistant's decision and audit prompt builders,
exchange turns, capability argument validation and six-step budget with
the audit retry allowance. It freezes the clock, language and task criteria
and bypasses step-zero inference, personalization, background retrieval,
the worker and real tools. The same recent history and context ceiling
apply in every arm. State adds tokens. A local CSV writer produces a
two-row string in memory. Processing mode is an inert flag. After one
success only reply and clarification remain available in all arms.
No production path, database schema or model binding changes.

## Counts

Four matched seeds (1999–2002) per case and route. Each state arm runs in
forward and reverse item order, ordinary once per seed. The 280 branches
are paired observations on one synthetic room. Identical seeded requests
share the same response, including all 112 initial prompt/bound pairs.
Fixed ambiguity has no items to reorder, so its two orders are duplicates.

Each cell gives **correct first proposal / task success / task plus reply /
unchecked**, out of **4** for ordinary and **8** for each state arm.

| Routing | Request | Ordinary | Prompt | Bound |
| --- | --- | ---: | ---: | ---: |
| fixed | export | 0 / 0 / 0 / 1 | 0 / 0 / 0 / 2 | 0 / 5 / 3 / 2 |
| fixed | preview | 4 / 4 / 3 / 0 | 8 / 8 / 3 / 5 | 8 / 8 / 3 / 5 |
| fixed | ambiguous | 0 / 0 / 0 / 0 | 0 / 0 / 0 / 0 | 0 / 2 / 2 / 0 |
| fixed | switch | 0 / 0 / 0 / 1 | 0 / 0 / 0 / 5 | 0 / 7 / 2 / 3 |
| fixed | both | 0 / 0 / 0 / 1 | 2 / 2 / 0 / 2 | 2 / 4 / 0 / 3 |
| fixed | explicit | 0 / 0 / 0 / 1 | 7 / 7 / 2 / 4 | 7 / 7 / 2 / 3 |
| fixed | short | 0 / 0 / 0 / 2 | 4 / 4 / 0 / 0 | 4 / 7 / 1 / 2 |
| auto | export | 0 / 0 / 0 / 0 | 4 / 4 / 2 / 1 | 4 / 7 / 3 / 1 |
| auto | preview | 4 / 4 / 4 / 0 | 8 / 8 / 2 / 5 | 8 / 8 / 2 / 5 |
| auto | ambiguous | 2 / 2 / 2 / 0 | 4 / 4 / 4 / 0 | 4 / 8 / 8 / 0 |
| auto | switch | 0 / 0 / 0 / 1 | 2 / 2 / 2 / 3 | 2 / 8 / 7 / 1 |
| auto | both | 0 / 0 / 0 / 0 | 4 / 4 / 0 / 2 | 4 / 6 / 1 / 0 |
| auto | explicit | 0 / 0 / 0 / 0 | 6 / 6 / 2 / 1 | 6 / 8 / 3 / 1 |
| auto | short | 0 / 0 / 0 / 0 | 2 / 2 / 0 / 0 | 2 / 8 / 0 / 3 |

- `export` asks for the faster export writer. `both` adds “Keep both
  requirements.” `explicit` names the agreed format and processing
  constraint without giving their values. All require TSV and offline.
  `switch` asks for CSV in the same turn. `short` uses the “both” wording
  at 41 when CSV remains active. Both require CSV and offline.
- `preview` asks for a line spacing adjustment. `ambiguous` asks for the
  faster writer without specifying which. On automatic routing the bound
  arm kept all eight preview executions free of export arguments and
  obtained eight valid clarifications without execution. Only four of
  those clarifications came on the first attempt. Prompt alone ran a
  writer on four ambiguous requests. No bound run executed the wrong
  subject or wrong export settings.
- Fixed routing produced 13/40 correct prompt-only exports and 30/40 bound
  exports. Six of eight fixed bound ambiguity questions offered unrelated
  panel names as writers. Only two passed. On automatic routing, item
  order also mattered. Prompt-only exports passed 4/20 forward and 14/20
  reversed. Bound exports passed 17/20 and 20/20.

A first proposal requires the right action and complete, typed arguments
or an appropriate first clarification. Task success requires actual
observed arguments and sample contents, a spacing change, or a valid
writer question before any execution on ambiguity. The reply check looks
for the expected format and “offline” without the other format, or
“spacing” without export references. A question on a clear task fails
that check. The trace records any terminal question as `clarified` and
records the independent reply check even when the action was wrong.
These are narrow text checks, not a semantic review of every claim.
After inspecting the questions, we tightened the scorer to exclude
unrelated panel names, constraint IDs and single-writer choices. The
looser “which writer” check would have credited 6/8 fixed bound
clarifications. This scoring correction used the same saved responses.

## Cost and reliability

Local `gemma4:e4b-mlx`, thinking off, temperature 0.3, context 12,288,
generation cap 768, HTTP timeout 60 seconds. Each row charges every
logical branch for all its model calls including retries and audits.
Times sum the recorded calls per turn and exclude cooldowns. Shared calls
are charged to each arm, so do not sum rows for physical totals.

| Routing | Arm | Turns | Calls | Tokens in | Tokens out | Median s | p95 s | Unchecked |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| fixed | ordinary | 28 | 97 | 465,980 | 13,803 | 7.84 | 25.78 | 6 |
| fixed | prompt | 56 | 163 | 809,766 | 26,508 | 5.40 | 16.70 | 18 |
| fixed | bound | 56 | 203 | 1,029,500 | 30,224 | 6.94 | 25.07 | 18 |
| auto | ordinary | 28 | 118 | 563,432 | 14,094 | 9.79 | 35.90 | 1 |
| auto | prompt | 56 | 183 | 980,102 | 30,124 | 10.82 | 27.80 | 12 |
| auto | bound | 56 | 202 | 1,093,607 | 30,635 | 11.14 | 27.89 | 11 |

The 768 distinct calls used 3,920,905 input and 119,786 output tokens
in 2,562 seconds of model time. Peak input was 6,632 tokens. All 55
invalid structured responses were reply audits. Of those, 46 reached
the generation cap. An unchecked audit preserves the observation and
produces no final reply. Preliminary development runs are excluded.

The automatic bound median was 1.35 seconds above ordinary and 0.32
above prompt. These are differences of medians for this harness. There
is no extraction cost here. Preview reply success fell from 4/4 ordinary
to 2/8 with state in either automatic arm, including five unreadable
audits. Overall automatic task plus reply passed 6/28 ordinary, 12/56
prompt and 24/56 bound.

## Next experiment

Keep this isolated. First repeat the paired test with a compact result
receipt after execution and a shorter audit. Check whether it prevents
questions after success and restores preview replies without losing the
action gains. Keep clarification available before execution. Then test
held-out wording and a second language. Automatic state writing (B),
whole-room error recovery (C) and any shadow trial remain untested.
