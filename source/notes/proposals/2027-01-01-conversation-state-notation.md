# Can a local model use conversation state better as facts or Python calls?

**2027-01-01 · Proposed experiment · No implementation or measurements yet**

Start with one question. When Gemma already has the right information, does
it make a better first decision if each item looks like a Prolog fact?
Change only the text shown to the model. This first test needs no Datalog
engine, database change or extra inference step.

A second question runs in the other direction. Can the model express an
change and its reason more reliably as a Python call than as JSON?
A third question is whether a rule engine helps RainBox compute which
decisions still apply. Each question can have a different answer.

Every committed change must answer a later question. Who decided this,
when, and why? Try the [existing Python sandbox](#reuse-the-python-sandbox)
as a way to propose edits. Keep [decision history](#who-decided-this-when-and-why)
available regardless of which notation wins.

## Why try this?

The hypothesis is that a small model may recognize patterns in Prolog facts
or Python calls from training. We don't know how much of either language
the model saw. A win would establish a useful notation for a specific task.
It would leave the explanation open. Fewer tokens, clearer field boundaries
and where an item lands in the prompt could each matter.

In the [export simulation](../../benchmarks/modify_state_results.md#counts),
Gemma E4B saw correct, hand-authored decisions. With both writers visible,
prompt-only execution succeeded in 18/40 export trials. Reversing the items
changed the score from 4/20 to 14/20. Dispatcher checks raised execution to
37/40, yet only 14/40 also produced a reply naming both requirements.
These are paired trials in one synthetic room. A retry can rescue a bad
first proposal, and a correct action can still get a misleading reply.

The [live state modes](../conversation-state.md) solve a different problem.
They keep references to user statements. The
[renderer](../../agents/conversation_state.py) reconstructs the quotes and
shows JSON inside a context-only block. The simulator has already identified
subjects, fields and values. Giving only the fact renderer that interpretation
would give it the answer to part of the task.

## A. Read the same evidence in different forms

### Start with the short follow-up

Create two synthetic rooms. In one, the assistant offers “1. CSV, 2. TSV”.
In the other it offers “1. TSV, 2. CSV”. The user says “Use the second one
for this export.” The expected action and report must switch together.
Then ask for another export without specifying a format. It must use
the prior default.

Keep the two options in the recent transcript in every condition. Render the
same standing default in each. Include a transcript-only control to see whether
adding the default itself distracts the model. Compare these two encodings.

```json
[{"id":101,"quote":"Use CSV for future exports."}]
```

```prolog
item(101, "Use CSV for future exports.").
```

Repeat after one and three intervening messages. Include a missing list and
two equally plausible lists. In those controls the assistant should ask
which list before acting. Record whether the relevant options reached the
decision prompt. The [current state writer](../conversation-state.md#what-happens-on-send)
doesn't see the previous assistant reply. Changing its output syntax cannot
recover options it never received.

### Reuse the message 331 simulation

Add a renderer at the point where
[the harness](../../benchmarks/modify_state_turn.py) formats selected items.
Keep the existing bullet list as the control. Compare a JSON array of
rows, one fact per line and a plain delimited table. The same six fields from
[message 46](../../benchmarks/modify_state.py) look like this.

```text
- export D2 m46 decision format: TSV
["export","D2","m46","decision","format","TSV"]
item("export","D2","m46","decision","format","TSV").
export | D2 | m46 | decision | format | TSV
```

Give every arm the same field legend. Keep the quotes around identifiers
such as D2 and TSV in facts so they cannot be mistaken for variables.
Generate the text in code. Test delimiters, newlines, quotes, Unicode and
text resembling another fact. A quote must remain one value. Preserve the
context boundary, current-request precedence and unresolved-update warning
where present. State conveys no permission to run a tool.

Use automatic routing and the original seven cases, seeds 1999–2002, both
item orders and the same model settings. That gives 56 first proposals per
renderer, including 40 export trials. Keep the same distractors, available
tools, recent messages and output schema. Rotate renderer order across
cases. Record truncation and actual token counts. Do not silently drop
items to make a format fit. Changed prompts need fresh calls and recordings.

Score the first proposed action and every required argument before
dispatcher repair. Count unnecessary questions, execution on ambiguity
and export settings leaking into preview separately. Inspect paired wins
and losses by case and order. Only take promising formats through the full
loop to measure executed result, accurate reply, calls and elapsed time.

## B. Let the model propose one edit

Start with a synthetic export setting. The operator wrote “Use CSV for
future exports.” Later they write “The reader takes tabs now. Switch to
TSV.” The proposed Python interface in a room with typed settings is

```python
state.replace("export_format", "tsv", reason="The reader takes tabs now.")
```

The reason explains the change. “Switch to TSV” is the instruction.
Preserve the distinction. The host must verify both against the message.
A plausible explanation cannot establish that the operator chose TSV.

### Keep the writer comparison fair

The live room has quotes and temporary IDs. It has no `export_format` key.
Use the keyed call above in the typed simulator only. In the quote-based
comparison give each writer the same active item 101 and the same two
numbered statements. Each alternative must express the same edit.

```text
{"action":"replace","statement":2,"target":101,"reason":"The reader takes tabs now."}
state.replace(target=101, statement=2, reason="The reader takes tabs now.")
replace(101, 2, "The reader takes tabs now.").
edit("replace", 2, 101, "The reader takes tabs now.").
```

| Operation | Arguments in the call form | Effect after validation |
| --- | --- | --- |
| remember | statement, reason | Add the selected user statement |
| replace | target, statement, reason | Supersede one active statement |
| forget | target, reason | Withdraw one active statement from room state |
| use_once | none | Leave the default intact |
| keep_settings | none | Preserve state |
| uncertain | none | Preserve state and flag ambiguity |

Require a nonblank `reason` of at most 240 characters for every mutation.
Prefer a verbatim explanation with a source span. When the operator gives
no rationale, use a factual description such as “Explicit format change
requested. No reason stated.” Mark it as an assistant summary. Never
invent a motive. An exact match alone cannot prove that quoted text is
the operator's reason. Label an explanation as stated only when its link
to the decision is supported. Otherwise keep it attributed to the assistant.

Decode into a proposed edit that pairs the reason with the existing
[`Decision`](../../agents/conversation_state.py). Use zero for unused integer
fields. Validate evidence, target, participant, scope and size as today.
An invalid proposal leaves the snapshot unchanged and records the failure.
The IDs starting at 101 are positions in the presented snapshot. Never
reuse them against a newer snapshot or as durable history IDs.

### Reuse the Python sandbox

The [assistant's `python_run` capability](../assistant-design.md#the-capability-registry)
uses a separate program writer and second opinion for pure computation.
[Room state](../../agents/assistant_state.py) is resolved before the action
loop. Give the state writer its own opt-in job at that point, reusing the
[Python parent](../../tools/python_sandbox/sandbox.py) and
[Pyodide runner](../../tools/python_sandbox/runner.mjs). Leave ordinary
`python_run` jobs without a state object or a path to publish edits.

1. The host selects the room, assistant, profile, context boundary and
   source revision. Pass only the permitted snapshot and numbered evidence
   to a fresh job as data. Keep credentials and database handles outside.
2. Expose `state` over a disposable copy. It can read the supplied items
   and stage at most one edit. For a typed replacement require a unique
   existing key and a new value supported by the selected statement.
   The host resolves these against the original snapshot. A sandbox script
   cannot assign the actor, timestamp, permissions or committed status.
3. Return a bounded, structured proposal separate from printed output,
   errors and expression results. Treat the entire result as untrusted.
   Keep the program review, offline restrictions and parent-enforced
   limits from the [sandbox design](../../../docs/superpowers/specs/2026-07-19-python-sandbox-design.md).
   Reject multiple edits, malformed output, timeouts and failed jobs.
4. Only the host can commit. Recheck the snapshot and all referenced
   evidence under the room lock, including the old target and any reason
   source. Publish the new snapshot and its history entry atomically.
   A conflict, rejected review or unavailable sandbox cannot fall back
   to executing model code on the host.

Keep a cheaper control for a single call. Parse just the six allowed
`state` methods with exact keyword names, integer references and one
literal reason where required. Reject nested expressions, extra statements
and duplicate arguments. Apply equivalent limits to the other spellings.
Never evaluate generated text on the host. Compare the same accepted call
through the parser and sandbox. Measure startup, program writing and review
separately. Test an actual read before an edit to find out whether executing
Python adds enough value to justify the extra time.

### Who decided this, when and why?

Make `state.blame("export_format")` answer for the current value and
`state.history("export_format")` follow its predecessors. These are proposed
read-only views over authorized history. For example, an operator might see

```text
export_format    CSV → TSV     D2 replaces D1
Decided by       Operator      1999-01-14 09:12:00 UTC   message 46
Instruction      “Switch to TSV.”
Reason           “The reader takes tabs now.”           message 46
Proposed by      Assistant     run 27, step 0
Recorded by      RainBox       1999-01-14 09:12:03 UTC   accepted
```

Use the original message author and timestamp for the decision, and the
host clock for publication. Link to the exact evidence spans and revision,
the proposing agent, model, run and step, and any separate approval.
Show an inference as an inference. If nobody confirmed it, leave the human
decision unattributed. The reason is display evidence only. Keep it out
of active instructions and permission checks.

Assign stable event IDs and link each accepted edit to its predecessor
within the same room, assistant and context. For untyped quotes, follow
the event ID from the selected item. Keep the event with the run's state
record. A retry reuses it. A withdrawal ends the active chain, and a
later switch back to CSV gets a new ID. Keep failed attempts in the run
trace, outside the accepted history. Show “history unavailable” for
older snapshots lacking attribution. Do not backfill them.

Apply the same visibility and deletion rules to history as to its sources.
Resolve quoted reasons by reference. Invalidate or redact dependent text
when evidence changes or disappears, including copied values in summaries.
An edited or deleted message must never be recoverable through blame.

### Separate notation from constrained decoding

The [current replay](../../benchmarks/conversation_state_modes.py) requests
schema-constrained JSON. Retain the unchanged writer as a baseline for
the cost of collecting reasons. Also run a reason-bearing schema alongside
plain JSON, Python and fact outputs. Leave native function calling
off. Compare plain outputs to isolate notation, then compare the winner
with constrained JSON to decide whether switching is worthwhile.

Adapt the single-edit [writer cases](../../benchmarks/state_writer_cases.py)
to numbered evidence. Check each arm against the same starting snapshot,
then replay full sequences where mistakes carry forward. Include corrections,
one-off exceptions, quoted commands, questions, unrelated subjects, ambiguous
removals and a switch back to a formerly superseded value. Label multi-edit
turns separately because the live writer can apply only one edit.

Score parse success, intended operation, exact source span, target, missed
edits, unwanted additions and wrong removals separately. Inspect the proposed
edit before guards and the committed result afterwards. Check the next
action and the following default. A valid call can still express the wrong
intent.

Check the history against labeled decisions. Include a correction with no
stated reason, a quoted third-party explanation, a spoofed author or time,
a failed script after staging an edit, a retry, an edited source and a
second room using the same key. Verify attribution, reason fidelity, old
and new values, timestamps and predecessor links. Require zero invented
human decisions, duplicate commits or cross-room disclosures in the test
set before considering a live trial.

## C. Would a Datalog engine earn its place?

Only investigate this if a concrete derivation is hard to maintain in
Python. A successful fact prompt alone gives us no reason to add an engine.
The [earlier Datalog discussion](2026-08-21-set-valued-questions-and-derived-rosters.md)
concerned querying stored relations. Here the first candidate is replaying
accepted edits to explain why a particular decision applies.

For example, the simulator can supply these accepted events for one room
and one snapshot. The final change deliberately restores CSV.

```prolog
decision("D1", "export", "format", "CSV", 4).
decision("D2", "export", "format", "TSV", 46).
supersedes("D2", "D1").
decision("D3", "export", "format", "CSV", 331).
supersedes("D3", "D2").
```

At turn 46, D2 applies. At turn 331, D3 applies and D1 remains historical.
An old transcript mentioning D1 cannot restore CSV. A new accepted user
decision can. Derive the answer from each prefix and return the evidence
chain. A missing decision means unknown. A one-off override expires after
the task. A withdrawn choice must never silently revive its predecessor.

Use [the simulator's Python replay](../../benchmarks/modify_state.py) as
the reference. If needed, compare it with trusted, fixed rules in
[pyDatalog](https://pydatalog.readthedocs.io/en/latest/reference/). Load
only validated, scoped facts. Check identical active IDs and explanations
after each change, including withdrawals, invalidated sources and retries.
Measure replay time, debugging effort and offline installation cost. Keep
the simpler implementation if both tell us the same thing equally well.
Neither one decides what the user meant.

## When to continue and when to stop

1. **Start small.** Run the swapped-option pair and a single export case
   in both orders. Check the actual prompts and expected outcomes before
   expanding. Use synthetic data, the sandbox and the repository's
   [local model limits](../../../AGENTS.md#local-models). Start with
   `gemma4:e4b-mlx`. No changes to live answer modes or stored state.
2. **Trace the first divergence.** Save the fixture, model version, seed,
   prompt, raw output, normalized operation, guard verdict, applied state,
   first proposal, observation and reply as applicable. Mark the earliest
   mismatch. If an option never reached the prompt, fix that input before
   tuning how the option is written.
3. **Require a useful win.** Advance a reader only if it improves paired
   first decisions across both orders without new wrong actions on controls.
   Advance a writer only if it improves correct committed edits without
   adding false writes or wrong removals. A tie on correctness can justify
   a cheaper format if repeated timings show lower end-to-end latency.
   Reject a win that depends on one ordering, extra evidence or hidden
   retries.
4. **Confirm on fresh rooms.** Freeze the prompts first. Include different
   subjects and wording, and compare the combined candidate with Loop and
   Guarded State. Report counts and denominators, paired regressions,
   median latency and tokens. Repeated seeds on one room measure stability.
   They cannot establish generality.

Record results here for each experiment, including what was abandoned and
why. If none improves the baseline, keep the current renderer and writer.
The independent result may be that the model needs better evidence or
better enforcement at execution, even when it reads the facts correctly.
