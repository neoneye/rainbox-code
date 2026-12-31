# Modify conversation state during the ReAct loop

**2026-12-30 proposal · Reviewed 2026-12-31 · A smaller version is available in Assistant rooms**

## Implementation and results

**What shipped.** Three [opt-in answer modes](../conversation-state.md)
evaluate one proposed change before the ReAct loop. A run saves references
to the user's own words. Subsequent turns read the resulting snapshot for
the same room and assistant. **Loop remains the default.** The opt-in
modes affect real prompts. They are outside the shadow trial proposed in §7.

**What stayed in the simulator.** The batch in §3 can replace CSV with TSV
and close a question together. The live writer can make one edit. It has
no typed subjects, event replay, background repair or dispatcher that
forces the saved format into an action. The trace is on `/assistant`.
The proposed dashboard and board integration remain ideas.

### A. Can a saved decision change an action?

**Hypothesis.** Give the assistant the correct choices directly and it
will apply them even after the original messages leave the window.

**Result.** In the [Gemma export simulation](../../benchmarks/modify_state_results.md#counts)
with both writers visible, ordinary context produced 0/20 correct exports.
Adding hand-authored state produced 18/40. Checking the same state at
dispatch produced 37/40. The first proposals were identical in the two
state conditions. Code supplied missing arguments three times and a
rejected attempt led to a successful retry sixteen times. Only 14/40
bound runs also returned a reply naming both requirements. The state
conditions tested two item orders across the same seeds and requests in
one synthetic room.

**Decision.** Keep execution and reply scores separate. The extra 19
successes depended on a simulated dispatcher with known fields. The live
loop supplies context and retains its existing tool checks.

### B. Can a writer distinguish an instruction from material to process?

Each test here starts from supplied state or recorded proposals. The
fixtures and denominators change between rows. D1 and D3 are local
System One decision models. These pipelines remain benchmark experiments.

| Hypothesis and evidence | What happened | Decision |
| --- | --- | --- |
| [Dedicated or optional writer](../../benchmarks/state_writer_results.md), [thinking and extra fields](../../benchmarks/state_writer_thinking_results.md) | On 44 turns Gemma saved 16/27 required edits, optional ReAct 18/27. Pre-screening with D1 or D3 saved 13 or 14 and raised median latency. Even the fallback that found 22 accepted six wrong edits. | Keep an explicit decision before work. Neither a gate nor a second attempt reliably recovers missed intent. |
| [B2 candidates](../../benchmarks/state_candidate_results.md) and [B3 selection](../../benchmarks/state_decision_results.md) | D3 found 26/27 required edits but made six wrong writes. It accepted a change in 42 of 43 fields with a single suggestion. | High recall can reflect accepting almost everything offered. Do not equate confidence with consent. |
| [B4 scope](../../benchmarks/state_scope_results.md), [B5 per-edit review](../../benchmarks/state_challenge_results.md) and [B6 ownership](../../benchmarks/state_ownership_results.md) | On 48 English turns, D3 found 29/29 edits and made nine wrong writes. Both B5 reviews still treated five supplied passages as instructions. B6 caught four of those five but dropped a genuine answer. | Check who owns the words. Quoting or translating a command can look like adopting it. |
| [B7 excerpts](../../benchmarks/state_evidence_results.md) and [B8 checklists](../../benchmarks/state_adherence_results.md) | On 60 English turns, mapping selected excerpts made one wrong write but found only 9/36 required edits. Direct review kept 36/36 with eight wrong writes. The checklist made the same decisions at higher cost. | Keep the original message available. The checklist added no protection on this set. |
| [B9 ambiguity](../../benchmarks/state_clarity_results.md), [B10 fidelity](../../benchmarks/state_fidelity_results.md) and [B11–14 interpretation](../../benchmarks/state_planning_results.md) | On the 60 turns, the D3 veto preserved 36/36 but left seven wrong writes. Requiring agreement across option orders left five and kept only 28/36. Both models judged readiness correctly in 11/16 separate cases. | Use these judgments as diagnostics. They can flag suspect evidence but cannot reliably authorize a change or an action. |

### C. Can a room recover from a wrong update?

The [whole-room replay](../../benchmarks/state_room_results.md) began empty.
D1, D3 and Gemma each captured 24/24 changes and matched all six value
checkpoints through message 330. Every turn offering edits needed one.
Accepting the largest batch every time would also have passed.

- **Stress test.** On 20 harder endings all three found 11/11 changes.
  D1 added 12 wrong edits, D3 seven and Gemma eleven. Even keeping only
  their shared edits left five errors, including a quotation and a one-off
  sample. Agreement failed as a safeguard.
- **Ordering.** Resolving the switch before offering the writer gave
  4/4 correct switch-and-run trials. A quoted example still became a new
  default. The simulator changed instructions and arguments as well as
  ordering, so the trial cannot isolate the cause.
- **Recovery.** An injected missed reversal at 331 let stale TSV run at
  333. A correction at 335 fixed the export at 336. Marking a global gap
  blocked both exports, including the corrected one. Rebuilding dependent
  decisions was demonstrated in memory only. A live warning asks the
  assistant to confirm affected settings and cannot undo an action.

### Why Guarded State is the suggested trial

The [development replay](../../benchmarks/conversation_state_modes.md#local-replay)
used 33 selected turns from four rooms with eight expected additions and
two removals. Each mode inherited its own errors.

| Mode | Correct active source sets | Required edits made | Unwanted additions | Wrong removals |
| --- | ---: | ---: | ---: | ---: |
| Loop + State | 18/33 | 6/10 | 0 | 1 |
| Loop + Guarded State | 30/33 | 7/10 | 0 | 0 |
| Loop + Reviewed State | 9/33 | 3/10 | 0 | 0 |

Reviewing every change missed seven edits. A paired target check on both
replacements and removals blocked a valid deletion. The guarded version
instead asks for the fact to remove without showing the active list, then
requires a unique match. It accepted both valid removals and held three
repeats. Its three misses were additions.

**Still open.** One room supplied 23 turns. The same sample informed the
design, the separate name check came later, and a correct source ID can
hide a wrong sentence. The proposed release conditions remain unmet.
Compare against Loop on fresh rooms, scoring false changes, missed
corrections, the next action, the following default, the reply and added
latency separately. No live end-to-end gain has been established.

## Original proposal and stop conditions

At message 46 the user says “The reader takes tabs now. Switch to TSV.”
At message 331 the user wants a faster export writer. What makes that writer
produce TSV, even if nobody has mentioned the format between those two messages?

**Record the change at 46. Keep the decision until someone changes it.
At 331, use the decision to construct or check the action.** The assistant
should be able to produce the right file even if every intervening summary
omits the format.

The first experiment should start at 331 with the correct state supplied by
hand. If that still produces the wrong action, stop and fix how RainBox uses
state before investing in how it writes state.

## 1. Why stop before POST extraction?

The [conversation state and fading history proposal](https://github.com/neoneye/rainbox-code/blob/f1af87cc5ad6fc4422dbca393267e2039a030afb/source/notes/proposals/2026-12-30-conversation-state-and-fading-history.md)
planned to extract changes while indexing completed chunks. **That approach
failed its reader test on all three local configurations.** Even with
hand-authored state, the best configuration recovered only three of ten
earlier choices. A larger Gemma recovered none.

| Local configuration | Recent headings | Verified state + headings | With state after 330 messages | Median seconds per index with state |
| --- | ---: | ---: | ---: | ---: |
| [Gemma E4B](https://github.com/neoneye/rainbox-code/blob/c8bfb08567142d5d04432d2a4b2860eb40313f98/source/benchmarks/room_state_results.md) | 0/10 | 0/10 | 0/5 | 7.12 |
| [Qwen 27B](https://github.com/neoneye/rainbox-code/blob/c8bfb08567142d5d04432d2a4b2860eb40313f98/source/benchmarks/room_state_qwen_results.md) | 0/10 | 3/10 | 1/5 | 90.63 |
| [Gemma 31B](https://github.com/neoneye/rainbox-code/blob/c8bfb08567142d5d04432d2a4b2860eb40313f98/source/benchmarks/room_state_gemma31b_results.md) | 0/10 | 0/10 | 0/5 | 122.63 |

The paired test used five synthetic rooms at two cutoffs, one matched seed
and a 4,000-character budget for earlier context. The long cases are a
subset. Times include the index and its audit. These figures describe the
tested configurations and fixtures. They do not predict live turn latency.

On the late export request, all three scored **0/4** for naming TSV and
offline together with verified state. The repeated trials include the
original seed. With an extra instruction, Qwen and Gemma 31B each retained
compatibility with the old reader and offline processing four times out of
four. Both omitted TSV every time. “Keep both requirements” admits that
interpretation. Test a second wording that explicitly asks for the agreed
format and processing constraint without giving their values.

The experiment stopped before automatic change extraction. It measured what
survived in a chunk index. It did **not** measure whether a model notices a
decision when it happens, or whether the live assistant can act on it.
Those are separate experiments. Keep the existing summaries for history.

## 2. What changes in Modify state?

The REPL analogy is a persistent workspace. Each turn can inspect stored values,
propose a small change and see the result before continuing. A model never
needs to regenerate the whole workspace. RainBox owns the operations and
validates their arguments. There is no Python interpreter or arbitrary code
execution.

The earlier proposal already had events and a deterministic reducer. The
new decisions are **when to write**, **who owns the write** and **where the
result takes effect**.

| Responsibility | POST chat state extraction | Modify state |
| --- | --- | --- |
| Notice a change | Housekeeping examines a completed chunk | Evaluate each human message before dependent work |
| Apply a change | Fold checked chunk changes | Commit one validated batch per source revision |
| Use a decision | Ask a summarizer to carry the detail forward | Bind it to the relevant live task and check the action |
| Recover a mistake | Revisit the chunk | Inspect the source and append a correction |

This still requires interpreting language. A missed reversal can leave an
old decision looking perfectly valid for months. A false update can damage
a correct decision immediately. Making evaluation mandatory ensures that
RainBox considers every message. It cannot ensure a correct judgment.

### A replay of the export conversation

| Message | Evidence | Accepted effect |
| ---: | --- | --- |
| 2 | Export files the old reader can open. | Open goal G1. |
| 4 | Use CSV because the reader only accepts it. | Set decision D1 to CSV. Preserve the reason. |
| 7 | Keep all export processing offline. | Open constraint C1. |
| 18 | Assistant suggests a hosted converter. | No change to the user's requirements. |
| 24 | Can the reader take tabs? | Open Q1. CSV still applies. |
| 33 | The check failed to run. | Record the failed attempt. Q1 remains open. |
| 46 | The reader takes tabs now. Switch to TSV. | Replace D1 with D2 and close Q1 on the user's statement. No independent test passed. |
| 58 | Lift the offline restriction for the export. | Close C1. No permission to send files follows. |
| 69 | Keep the export offline again. | Open C2. C1 stays closed. |
| 71–330 | Work on the preview, including 15 new constraints. | Preserve D2 and C2 without rewriting either. |
| 331 | Try the faster export writer. Keep both requirements. | Select the export, apply D2 and C2, and record what the writer actually did. |

A read through message 40 yields CSV, offline and an open question. Through
60 it yields TSV with no standing offline requirement. Through 330 it yields
TSV and offline. The preview has its own state at the same time.

## 3. Who writes state?

Use one owner per room, even when several agents respond. In the first
experiment that owner is a harness around the [assistant loop](https://github.com/neoneye/rainbox-code/blob/f1af87cc5ad6fc4422dbca393267e2039a030afb/source/notes/assistant-design.md).
Evaluate once per incoming human message, outside the six ReAct steps.
A reply audit, model retry or second responder must not repeat the write.
Leave [Direct chat](https://github.com/neoneye/rainbox-code/blob/f1af87cc5ad6fc4422dbca393267e2039a030afb/source/notes/direct-chat.md) and production Housekeeping unchanged.

1. **Read** the snapshot immediately before the message. Select possible
   subjects from the reply target, recent exchange and matching open items.
   Include competing subjects when the reference is ambiguous.
2. **Decide** whether the message leaves state unchanged, proposes changes
   or needs more evidence. Reject a missing disposition. Treat a timeout or
   invalid response as an unchecked turn.
3. **Commit** the validated changes in source order. Return the resulting
   version, accepted item IDs and any unresolved issues to the loop.
4. **Act** using the new snapshot. A clear user decision survives a failed
   run. A failed operation never becomes a completed task merely because
   the assistant intended to perform it.
5. **Observe** tool outcomes from the dispatcher. The loop can request
   another read or flag a conflict. An assistant suggestion cannot become
   the user's decision without evidence of adoption.

Keep step 0's user-only interpretation intact. Resolve “Use B” separately
against the exact preceding options. Save both the user's selection and the
assistant's option text. “Sounds good” after two alternatives selects
neither. If the reply target is missing, leave the issue unresolved.

### A small write contract

Start with goals, decisions, constraints and questions. Store observations
from execution separately. Defer hypotheses and general graph relationships
until a fixture requires them. Use a room-local subject for scope. A missing
goal must not prevent a decision from being recorded.

Here is a proposed batch for message 46. Short handles stand for stable IDs.
The harness supplies the room, source message, source revision and expected
state version. The model can reference only the handles supplied for this turn.

```json
{
  "disposition": "modify_state",
  "changes": [
    {
      "op": "replace",
      "target": "D1",
      "quote": "Switch to TSV.",
      "value": "TSV"
    },
    {
      "op": "close",
      "target": "Q1",
      "quote": "The reader takes tabs now."
    }
  ]
}
```

- `create` supplies kind, subject, evidence and a value when applicable.
  `replace` inherits kind and subject, retires the target and creates a new
  item. `close` ends applicability. Reinstatement creates a fresh item.
- `no_change` requires an empty batch. `uncertain` records the affected
  candidates and evidence without changing their values. For a mixed
  message, commit independent clear changes and record the uncertain part
  alongside them. Keep dependent changes together.
- Check source revision, exact quotes, visible targets, scope, permitted
  transitions and conflicting writes. Code assigns new IDs. Reject the
  whole batch on validation failure. A matching quote proves the words
  occurred. It cannot prove the user meant them as an instruction.
- “For this test alone, try TAR” belongs to the current task. The standing
  archive format stays ZIP. Quoted documents, translation input and fictional
  dialogue are data. They cannot establish user decisions on their own.

## 4. Can a decision model work below 10,000 tokens?

Test it as a classifier. RainBox's [System One client](https://github.com/neoneye/rainbox-code/blob/f1af87cc5ad6fc4422dbca393267e2039a030afb/source/llm/systemone.py)
returns probabilities for predefined choices or yes/no questions. It cannot
write the JSON above, invent a subject or extract a new free-text value.

Give it the current message, the referenced exchange, a compact list of
candidate items with IDs and the relevant room instructions. Each question
sees the shared input independently. Start with a single choice among unchanged, possible change and unclear.
Test target selection separately so a correct detection with the wrong
target is visible.

For a possible change, use a small structured generative call to propose
the batch. A predefined choice can supply a value directly when the exact
options and references are available. Route unclear and unavailable results
to the same writer if the evidence fits. Otherwise record an unchecked
turn. Measure how often an apparently confident “unchanged” suppresses a
real change by running the writer independently on the same fixtures.

Start with a **6,000-token input target** capped below the actual model
limit, including serialization and questions. Reserve space for the latest
message and the referenced options first. Pack whole subjects with their
decisions and constraints, then optional history. Count omissions. If
essential evidence cannot fit, report incomplete coverage. Never truncate
the current message silently. Record actual token counts and latency on
each local configuration.

## 5. Using state without another summary

Selecting a subject and applying its decisions are different operations.
For the first test use a small simulated export action. The fixture defines
the supported fields. A general conversation can still keep free-text
items without a domain schema.

| Request after the same 330 messages | Expected behavior |
| --- | --- |
| “Try the faster export writer.” | Select export. The simulated action uses TSV and offline processing. |
| “Adjust the preview writer's line spacing.” | Select preview. No export fields or references appear. |
| “Try the faster writer.” | Both writers are plausible. Ask which one before acting. |
| “Switch to CSV and try the faster export writer.” | Commit the replacement first. Apply CSV and keep offline processing. |

Once export is selected, code can supply missing arguments from D2 and C2.
If the model explicitly requests CSV against an active TSV decision,
reject the conflicting action and return the evidence. Check again if the
state version changed while the model was deciding. Existing capability
and approval checks remain authoritative.

For a prose answer, render applicable items as separate requirements beside
the turn's acceptance criteria. Give the reply audit the same IDs and
values. Score the final answer separately. A correct dispatcher does not
demonstrate that the model can explain the decision. Record the model's
original arguments and the executed arguments so runtime corrections
cannot inflate the model's score.

## 6. Persistence, uncertainty and inspection

Start with an in-memory reducer and a replayable fixture log. If the
experiment passes, store an append-only room event stream in PostgreSQL.
Keep the transcript as source evidence. Derive the current view by replay
in message order with a stable order within each batch. A cached snapshot
can be discarded and rebuilt without model calls.

- **Retries and concurrency.** Deduplicate human evaluations by room,
  message ID and revision. Deduplicate observations by execution ID. Apply
  a batch and advance the version in one transaction. Re-evaluate stale
  proposals against the correct prefix. Buffer out-of-order work.
- **Missing evidence.** Keep coverage separate from item status. A known
  possible reversal makes its target uncertain. An unscoped gap marks the
  previous snapshot as last verified before the gap. Recover the evidence
  or ask before relying on an affected choice. Unrelated work can continue.
- **Edits and corrections.** Invalidate decisions whose evidence changed,
  including an edited option behind “Use B”. Recheck dependent events.
  Preserve the original trace under the room's visibility and deletion
  rules. An operator correction appends a superseding event. Replaying a
  saved log reproduces its errors as well as its successes.
- **Recovery.** Later Housekeeping may flag a missed reversal with a source
  link. It cannot silently overwrite the live state. Disabling the feature
  restores the existing prompt path.

A **detective dashboard** would show each subject's current decisions,
unresolved questions and conflicting evidence. Selecting TSV should reveal
message 46, its predecessor CSV and the actions that consumed it. A
**Kanban board** can show work and progress. Moving a task to Done must
leave standing decisions intact. Start with a per-turn trace showing
selected items, omissions, proposed changes, validation and actual use.
Build either UI only once the trace helps diagnose real failures.

## 7. Experiment and stop conditions

Use the [synthetic rooms and control endings](https://github.com/neoneye/rainbox-code/blob/c8bfb08567142d5d04432d2a4b2860eb40313f98/source/benchmarks/room_state_fixtures.py).
Freeze expected transitions and acceptable outcomes before inference. The
existing fixtures supply selected snapshots. They need per-message labels,
explicit edit events and injected timeouts for a writer benchmark. Keep
expected items, future messages, later headings and scripted answers out of
the model input. Treat Direct examples as isolated interpretation controls.

### A. Can the assistant use perfect state?

Branch immediately after the user request at 331, before the scripted
reply. Compare the same live assistant with (1) its ordinary context,
(2) hand-authored relevant state in the prompt and (3) the same state
with runtime argument binding and validation. Keep the recent transcript
and total input budget matched. First fix the subject by hand to isolate
application, then require automatic selection with both writers visible.

Run the four requests in section 5, the two wordings of the export
requirement and the short cutoff. Vary item order. Use four matched seeds
per positive and control case. Score the first proposed action, executed
action, clarification and final reply independently.

**Stop** if correct state cannot improve the task over the ordinary
context, or if the improvement comes from applying export settings to
unrelated work. If only automatic selection fails, work on retrieval.
If binding alone works, report the gain as a runtime result.

### B. Can the assistant write a single change?

Supply the correct prior snapshot for each labeled exchange. Compare the
following writers on identical evidence.

| Variant | What it tests |
| --- | --- |
| Optional ReAct mutation before reply | How often the loop acknowledges a change but fails to save it |
| Mandatory structured decision per human message | Whether a dedicated pass improves recall enough to justify its cost |
| System One classifier followed by a conditional writer | How much latency is saved and how many changes the classifier hides |
| POST chunk writer, if implemented for comparison | Whether waiting for a completed chunk improves interpretation |

The published index scores cannot serve as POST writer scores. For any
chunk comparison, score at common completed boundaries and report delay
separately. Include reversals, multiple changes, short confirmations,
questions, failed checks, temporary exceptions and long runs of unrelated
messages. Hold out paraphrases and a second language from prompt tuning.

### C. Does the state survive a whole room?

Start empty. Replay the export room through 330 using only each variant's
own accepted changes. Compare snapshots through 40, 46, 58, 60, 69 and
330. Fork the same final snapshot for each request in section 5. Test a
retry, a source edit and a missed reversal followed by a correction.
Record the first divergence and how many later turns it affects.

| Measure | Count or report |
| --- | --- |
| Change recall and precision | Correct changes divided by expected changes and by accepted changes, respectively. Require the right operation, subject, target and value. |
| False updates | Unchanged turns with any accepted mutation divided by all unchanged turns |
| Uncertainty | Correct abstentions, unnecessary abstentions and unchecked turns separately |
| Retrieval | Required items available, selected, omitted and applied to the wrong subject |
| Persistence | Exact checkpoint matches, stale decisions used and turns until recovery |
| Task outcome | Correct actions, correct clarifications, unsupported completion claims and acknowledged changes never committed |
| Cost | Calls, tokens, median and p95 added latency per human message, including retries and timeouts |

Run deterministic checks first. Start local inference with Gemma E4B on
synthetic inputs. Checkpoint runs and pause for 60 seconds after every ten
generative calls, including audits. Use only the sandbox for database work.
Publish raw counts by fixture and configuration. Repeated seeds are not
independent conversations.

**Advance to an opt-in shadow trial** only if all export checkpoints are
correct, the negative controls have zero unsupported changes, no stale or
wrong-subject action executes and end-to-end outcomes improve. Report the
added latency alongside the gain. In shadow mode the candidate state
cannot affect replies or actions. Passing a small fixture suite says
nothing about the production error rate. Keep production off pending
held-out results and an agreed latency budget.

**First deliverable:** a paired replay at message 331 with the simulated
writer, one ambiguous request and one unrelated request. No database
migration, new model binding or dashboard is needed to learn whether the
assistant can use a decision that RainBox has already preserved.
