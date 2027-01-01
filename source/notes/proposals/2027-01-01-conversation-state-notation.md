# Can a local model use conversation state better as facts or Python calls?

**2027-01-01 · Proposed experiment · No implementation or measurements yet**

Start with one question. When Gemma already has the right information, does
it make a better first decision if each item looks like a Prolog fact?
Change only the text shown to the model. This first test needs no Datalog
engine, database change or extra inference step.

A second question runs in the other direction. Can the model express an
edit more reliably as `state.replace(target=101, statement=2)` than as JSON?
A third question is whether a rule engine helps RainBox compute which
decisions still apply. Each question can have a different answer.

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
rows, one fact per line and a plain delimited table. For example, the same six fields from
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

Give every writer the same active item 101 (“Use CSV for future exports.”)
and the same two numbered statements, “The reader changed.” and “Use TSV
instead.” Compare these alternative outputs for exactly one replacement.

```text
{"action":"replace","statement":2,"target":101}
state.replace(target=101, statement=2)
replace(101, 2).
edit("replace", 2, 101).
```

The last form uses a fixed relation for every operation. The preceding
form uses a predicate per operation. Both are data. In all four arms,
the model selects evidence. RainBox supplies the actual text and binds
the source message, room, assistant and snapshot version.

| Operation | Arguments in the call form | Effect after validation |
| --- | --- | --- |
| remember | statement | Add the selected user statement |
| replace | target, statement | Supersede one active statement |
| forget | target | Withdraw one active statement from room state |
| use_once | none | Leave the default intact |
| keep_settings | none | Preserve state |
| uncertain | none | Preserve state and flag ambiguity |

Normalize every output to the existing
[`Decision`](../../agents/conversation_state.py). Use zero for unused fields.
The IDs starting at 101 are positions in the presented snapshot. Never
reuse them against a newer snapshot. Keep the existing evidence, name,
target, size and stale-source checks. A failed parse or check leaves the
snapshot unchanged and records the reason. Never turn failure into a
successful `keep_settings`.

### A small language with no Python execution

Accept one bounded expression with a fixed vocabulary and integer references.
For the Python spelling, recognize only the exact `state` receiver, one of
the six method names and the required keyword arguments. A tiny grammar
suffices. Reject extra text, duplicate keys, strings as values, expressions,
nested calls and multiple operations. For the fact spellings allow only the
specified predicates, arities and action names. Limit input length before
parsing. Never pass model text to `eval`, `exec`, a logic interpreter or SQL.
Test that malformed and stale proposals produce no writes.

If a task later needs explicit reads, try a separate read-only vocabulary
such as `state.get(target=101)` against a frozen, room-scoped snapshot.
Measure the extra round trip against supplying that same evidence up front.
A read cannot grant permission or commit an edit.

### Separate notation from constrained decoding

The [current replay](../../benchmarks/conversation_state_modes.py) requests
schema-constrained JSON. Keep that control and add plain
JSON alongside plain Python and fact outputs. Leave native function calling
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
