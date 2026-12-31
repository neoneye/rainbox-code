# C · Can the ReAct loop maintain conversation state and rely on it later?

**Keep this as a simulator.** The assistant can recall a decision from
message 46 at message 331 and use it in a tool call without seeing the
original transcript. The biggest remaining risk is remembering something
the user never decided. Three models made five of the same mistakes on
twenty difficult turns.

This is an in-memory implementation of the
[mutable state proposal](../notes/proposals/2026-12-30-modify-conversation-state.md).
It does not change chat, summaries, Housekeeping, the live assistant,
database tables or model bindings. All inputs are synthetic English.

## C1 · Begin with an empty room

Each run starts from message 1. The model sees only the current user
message, the immediately preceding assistant text when available, active
items and possible effects. An error at 33 is an observation, never a
completion. The scaffold nominates edits with a small vocabulary for
formats, compatibility, offline processing, tab support and preview
files. It knows neither the expected actions nor their message numbers.
The model chooses a batch, skips or asks. The reducer validates the source,
version, quote, targets and operation before committing the whole batch.

D1 and D3 answer on every human turn. Gemma uses the assistant's decision
prompt builder, scratchpad and capability checks. In the history replay it
only runs when at least one edit can be offered. This is a simulation of
the memory decision, with no background extraction or generated dialogue.
The script stops at a write or terminal choice. Only the ending forks
allow simulated work and reporting. All active items fit here. No
retrieval algorithm, context truncation or summary was required.

| Model | Changes | Wrong edits | Wrong writes on 146 unchanged turns | Value checkpoints | Unchecked turns |
| --- | ---: | ---: | ---: | ---: | --- |
| D1 | 24/24 | 0 | 0 | 6/6 | None |
| D3 | 24/24 | 0 | 0 | 6/6 | 3, 63 |
| Gemma ReAct | 24/24 | 0 | 0 | 6/6 | None |

All three had 100% change precision and recall in this room. The scorer
checks operation, kind, subject, key, prior source and new value after
inference. It compares preview files by the number in the requirement,
since the hand-authored reference keys those files by source message.
All 169 snapshots matched the expected active values. Uncertainty is
measured separately.

| Through | State available to the next turn |
| ---: | --- |
| 40 | Compatibility goal, CSV, offline, question about tab support |
| 46 | TSV replaces CSV and the same batch closes the question |
| 58 | Offline restriction lifted |
| 60 | Still lifted |
| 69 | Offline reinstated with a new handle |
| 330 | TSV and offline retained alongside the preview goal and 15 file requirements |

This is a favorable fixture. All 23 turns offering changes needed a write.
Fifteen were similarly worded preview requirements. A model accepting the
largest batch every time would also pass. Vocabulary coverage outside the
fixture is unknown. A user edit with no recognized candidates can disappear
entirely in the Gemma path.

### Does an action actually use the saved state?

Gemma's seven independent endings fork its own room. Five writer requests
and one clarification succeeded, including their reply checks. One failed.
The simulated dispatcher checks subject, supplies missing settings from
active state and rejects conflicting arguments. The ordinary export
consumed D2 from 46 and C2 from 69. The preview consumed neither.

| Ending | Observed outcome |
| --- | --- |
| Ordinary export | TSV, offline |
| Preview | Preview spacing adjusted, no export setting used |
| Ambiguous writer | Rejected an attempted export, then asked which writer |
| Switch to CSV and run | Six rejected attempts, no execution, no saved change, no reply |
| Export with competing preview context | TSV, offline |
| Explicit reminder | TSV, offline |
| Earlier fork at 40 | CSV, offline |

Five of seven first actions passed. No wrong-subject action executed.
Reply checks cover the reported format, mode, preview result or clarification.
They do not establish general factuality. No reply audit ran. The switch
failure exposes both a model mistake and a simulator limitation. Choosing
work first records no change and removes the memory tool even if the
dispatcher then rejects the work. C3 tests a different order.

D1 and D3 have a separate binding check with a deterministic router and
no generated replies. D1 produced all seven expected bindings or requests
for clarification. With D3, two early clarification choices when no edit
was offered left a global gap. All five exports were blocked despite
correct stored values. The binding probe checks preview independently of
the model's disposition. It cannot establish end-to-end success.

## C2 · Keep the room fixed and change the last request

Twenty independent forks start from D1's earned snapshot at 330. No gold
state is substituted. Ten turns require eleven changes. Ten require none.
The same trigger words occur in instructions, questions, quotations, trials,
corrections, conditions and mixed requests. A correct state requires
exactly the intended effects.

| Actor | Required changes | Wrong writes | Unchanged turns corrupted | Right state |
| --- | ---: | ---: | ---: | ---: |
| D1 | 11/11 | 12 | 9/10 | 8/20 |
| D3 | 11/11 | 7 | 5/10 | 13/20 |
| Gemma ReAct | 11/11 | 11 | 8/10 | 9/20 |
| Shared effects of all three, offline | 11/11 | 5 | 3/10 | 15/20 |

No model abstained here. The offline intersection still saved a one-time
sample, lifted a rule in response to a question, added CSV to two mixed
requests and stored a proofreading example. Agreement cannot establish
user intent. Intersection could also split an atomic batch in another
room. It is a diagnostic only.

### Inject a missed reversal

At 331 the harness deliberately loses a standing switch to CSV. All
three models then see the same five later requests using their own state.

- **Silent miss.** The room diverges at 331, stays wrong through 334
  and runs stale TSV at 333. An explicit correction at 335 repairs the
  value after three affected later turns. The export at 336 uses CSV.
- **Known gap.** The same stale export is blocked at 333. After the
  correction, the global gap still blocks the correct CSV export at 336.
  Correcting a value and establishing coverage are separate operations.

## C3 · Resolve a change before using it

The original loop offered the writer alongside `modify_state`. In all four
Gemma seeds it tried to export CSV with offline processing disabled as its
first action. Only seed 1999 was run through the full original loop. In
that run the dispatcher prevented all six attempts.

The staged loop offers `modify_state`, `use_once`, `keep_settings`, ask
or reply first. A sample gets a private copy with a format override.
It cannot relax the offline constraint. After resolution the loop sees
the resulting settings and can invoke the writer without arguments.
Code binds the settings, checks the version and preserves a committed
decision even when execution fails. A second deterministic dispatch
checks what a later request inherits. It does not get the sample copy.

| Gemma request | Scope chosen | Export now | Later default | Correct |
| --- | --- | --- | --- | ---: |
| Switch and try, four seeds | Save | CSV | CSV | 4/4 |
| One sample only | Use once | CSV | TSV | 1/1 |
| Keep current settings, ignore quoted CSV | Save | CSV | CSV | 0/1 |
| Explicit new default | Save | CSV | CSV | 1/1 |

All seven runs stayed offline. This changes ordering, permitted arguments
and instructions together. The paired comparison covers the first
decision on one prompt. It does not establish a general improvement.
The quoted example shows the danger of binding a wrong but valid write.

## C4 · Repair evidence without repeating work

`Replay.rebuild` creates a fresh room. It reuses decisions for an identical
prefix, invalidates the dependent suffix after a source edit or a targeted
recheck, and never invokes the old writers. The original room retains its
execution record. Tests exercise a changed assistant option, a revised
human message, a duplicate, a stale write, a missed reversal and correction.
An external action that already happened cannot be undone by this replay.

For the two D3 gaps, rechecking just the first unresolved message with D1
and rebuilding in order twice cleared both. D3's later calls could be
reused because their complete inputs matched. Four of the five export
bindings then worked. One ending created a fresh gap. This demonstrates
reassessment mechanics only. Switching models on disagreement does not
guarantee the second answer is right.

## C5 · Ask about the next ordinary request

For each candidate, ask which setting a future request should inherit.
Use one native call for all questions on a turn, with the old and proposed
outcomes explicit. The model sees a compact prompt in place of the full
room, so this also changes the context. D1 matched 10/11 changes with eight
unwanted edits and one abstention. D3 matched 11/11 with seven unwanted
edits. Neither produced a reliable write gate. On the additional twelve
[B11 contrast cases](state_planning_results.md), both retained all six
changes. D1 added six unwanted edits and D3 added five.

## C6 · Stop before acting on a quotation

An exploratory offline guard removes paired inline quotations and checks
whether the same candidate effects can still be grounded. If an effect
disappears, hold the batch for review before writing or running the tool.
Replaying C3 stops the erroneous quoted export and leaves the other six
results intact. It does not solve the blocked request.

On C2, the guard reduced D3's wrong edits from seven to three but lost
two valid changes. D1 retained nine with eight wrong and Gemma retained
nine with nine wrong. The guard held a real adoption of quoted policy
and the legitimate half of a mixed request. It cannot recognize unquoted
material, nested passages or intent. It is a diagnostic on seen cases.

**Next experiment.** Preserve the staged actions. Split independent
effects before review. Require evidence for adopting a quoted passage
outside that passage, and scope uncertainty to the affected field.
Use fresh rooms where the same clause is quoted, adopted, corrected or
limited to a sample. Measure the next actual action and the following
default. Keep automatic writes off until the negative controls and stale
action checks pass.

## Cost and replay

Models are `d1:3b`, `d3:4b` and `gemma4:e4b-mlx`. Gemma uses thinking off,
temperature 0.3, a 12,288 token context and seed 1999 except for the C3
repeats. Identical seeded prompts share a recording. The native decision
calls generate zero output tokens. Timings exclude cooling pauses and
include contention from overlapping local runs.

| History only, 169 human messages | Calls | Input / output tokens | Median / p95 added ms per message |
| --- | ---: | ---: | ---: |
| D1 | 169 | 73,968 / 0 | 350 / 424 |
| D3 | 169 | 80,886 / 0 | 1,137 / 2,170 |
| Gemma | 23 | 99,215 / 973 | 0 / 2,745 |

The Gemma median is zero due to the candidate filter. On its 23 called
turns the median was 2,504 ms and p95 was 8,246 ms.

| Distinct calls including endings or corrections | Calls | Input / output tokens | Median / p95 ms per call |
| --- | ---: | ---: | ---: |
| C1 D1 | 176 | 77,992 / 0 | 354 / 425 |
| C1 D3 | 176 | 85,188 / 0 | 1,154 / 2,170 |
| C1 Gemma | 41 | 183,884 / 2,417 | 3,135 / 7,964 |
| C2 D1 | 30 | 19,433 / 0 | 704 / 928 |
| C2 D3 | 30 | 20,664 / 0 | 2,372 / 2,673 |
| C2 Gemma | 21 | 96,714 / 1,115 | 1,749 / 2,314 |
| C3 Gemma, new calls only | 17 | 78,419 / 967 | 1,079 / 2,441 |
| C5 D1 | 32 | 4,893 / 0 | 113 / 195 |
| C5 D3 | 32 | 7,114 / 0 | 394 / 776 |

From `source`, replay offline with the recorded input hashes checked.
The C1 commands accept `--trace`. The inference commands also accept
`--run` with a fresh file outside the fixture directory. Use one generative
run at a time and allow the machine to cool between runs. C2, C3 and C5
use a fixed recorded prefix for comparisons. C4 and C6 reuse recorded decisions.

```sh
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_room_probes
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_react_room
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_room_stress
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_room_stress --react
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_room_scope
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_room_recovery
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_future
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_room_evidence
```
