# Can RainBox record what changed on a single turn?

**Keep automatic writes off.** A dedicated Gemma call captured 16 of 27
required edits. Using D1 or D3 to skip messages lost three or two more,
respectively. Both raised median latency. Optional ReAct captured 18.
The most promising result came from an exploratory offline replay. Using
ReAct only when validation rejected the dedicated writer captured **22/27**
edits, but six of its 28 accepted edits would corrupt memory.

A time change for tomorrow overwrote a permanent briefing schedule.
An instruction inside a memo overrode the local-only rule. These errors
would persist even with perfect retrieval. The simulation changed no
actual schedule, file or saved preference.

## Paired results

Recall counts correct edits out of all required edits. Precision counts
correct edits out of all accepted edits. The next three columns count
complete positive turns, false writes on unchanged turns (lower is better)
and correctly unresolved selections. No path wrote on either ambiguous
selection. Unchecked counts rejected or unavailable turns. Exact covers
all three types of turns.

| Configuration | Recall | Precision | Complete changes | False writes | Unresolved | Unchecked | Exact |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Gemma every turn | 16/27 | 16/22 | 15/23 | 6/19 | 0/2 | 17 | 19/44 |
| D1 → Gemma | 13/27 | 13/18 | 12/23 | 5/19 | 0/2 | 10 | 24/44 |
| D3 → Gemma | 14/27 | 14/20 | 13/23 | 6/19 | 0/2 | 16 | 18/44 |
| Optional ReAct | 18/27 | 18/23 | 14/23 | 5/19 | 1/2 | 8 | 17/44 |
| Gemma + validation retry | 16/27 | 16/22 | 15/23 | 6/19 | 0/2 | 0 | 28/44 |
| Gemma + ReAct fallback | 22/27 | 22/28 | 18/23 | 6/19 | 0/2 | 5 | 23/44 |

The validation retry returned no change on all 17 rejected batches.
Nine were genuinely unchanged, explaining its apparent win on exact turns.
The remaining eight needed edits. Treating the retry as conclusive would
turn visible failures into silent omissions.

The ReAct fallback recovered six extra edits, including both changes at
m46. It still missed both short option selections, one lifted restriction
and the question closure in two versions of the format switch. Neither
fallback revisits a write that passes validation. The dedicated and optional writers agreed
on the same wrong changes in five cases, so simple agreement is insufficient.

| Configuration | Model calls | Tokens in | Tokens out | Median ms | p95 ms | Total s |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Gemma every turn | 44 | 22,842 | 1,577 | 614.5 | 1270 | 29.45 |
| D1 → Gemma | 73 | 24,216 | 1,082 | 724 | 1451 | 27.63 |
| D3 → Gemma | 84 | 31,676 | 1,443 | 1068 | 1671 | 47.09 |
| Optional ReAct | 55 | 247,471 | 3,946 | 1696 | 4348 | 93.88 |
| Gemma + validation retry | 61 | 33,623 | 1,815 | 763 | 1392 | 35.55 |
| Gemma + ReAct fallback | 68 | 131,284 | 3,383 | 785.5 | 3681 | 69.05 |

These are sums of observed call times per logical turn. Shared calls are
charged to each path that uses them. Timing includes initial calls and
retries, excludes thermal pauses and does not model loading and switching
models in a live chat. D1 saved 1.82 seconds over the whole suite, while
the median turn got slower. The dedicated writer is incremental work.
The ReAct number includes the assistant decision itself.

One local run of each input with `gemma4:e4b-mlx` (seed 1999, temperature
0.3, thinking off, context 8,192, generation cap 512), `d1:3b` and
`d3:4b`. The 318 recorded calls including independent diagnostics consumed
351,762 input and 5,761 output tokens in 226.3 seconds of model time.
Peak reported input was 4,610 tokens. These synthetic probes share
snapshots and wording. They cannot estimate production error rates.

## Where the memory was lost

The export question at message 24 illustrates the cost of a shortcut.
Gemma identified a new, unanswered question in both English and Danish.
D3 labeled each unchanged, just over the 0.80 threshold (0.8006 and
0.8046). Both questions would disappear before the writer could see them.
D3 skipped four calls in total. D1 skipped 15, including the first
offline constraint, its Danish reinstatement and the new preview goal.
It also suppressed an ambiguous confirmation. The other skips included
many uneventful preview turns, which improved D1's exact-turn total while
reducing the number of real changes it remembered.

The personal briefing cases exposed the opposite problem. Gemma correctly
stored both a daily time and a weekend exception. It also changed the
standing time for a tomorrow-only request in both languages. Its six
false writes were those two, a temporary TAR test, the upload instruction
inside a memo, a translation input and dialogue in a play. All six
contained real quotes. The runtime checks did not establish permanence or
authority. No external action was taken.

ReAct correctly replaced CSV with TSV and closed the question at m46.
With the English paraphrase and Danish wording it recorded TSV but left
the question open. On the same-turn switch back to CSV at m331 it also
proposed an unsupported inventory decision. Atomic rejection prevented
the spurious update but lost the valid change too. Of the 23 positive
turns, one ended in a direct reply without a write. That reply reported
the tab support question as already pending even though the supplied
snapshot contained no such item. A question about a task is counted as
uncertain in this arm, even if it is asking how to perform the task
rather than seeking a memory clarification.

## Independent System One diagnostics

These extra checks did not change any writer score. Each Noul answer is
yes at or above 0.8, no at or below 0.2 and unclear in between. The two
models received the same evidence. The target probe asks independently
about each active handle, so one message can affect multiple items.

| Question and expected result | D1 yes / unclear / no | D3 yes / unclear / no |
| --- | ---: | ---: |
| Should this existing item change? 13 affected | 4 / 8 / 1 | 8 / 5 / 0 |
| Should this existing item change? 89 retained | 0 / 9 / 80 | 2 / 15 / 72 |
| Is the proposed batch supported? 15 supported | 2 / 13 / 0 | 10 / 5 / 0 |
| Is the proposed batch supported? 6 unsupported | 0 / 5 / 1 | 3 / 1 / 2 |

The last two rows are exploratory. After seeing false writes, we asked
each model to verify every structurally accepted first-pass Gemma batch,
including the good ones. D3 rejected the English temporary archive and
briefing changes but approved the Danish temporary change, the translation
and the fictional instruction. Requiring D1 approval would withhold 13 of
15 supported batches. It would also leave five bad ones unresolved.
Target selection cost 7.33 s for D1 and 42.66 s for D3 over 36 calls
each. Review cost 5.73 s and 13.21 s respectively over 21 calls each.
These diagnostics are separate from the turn costs above.

## Next test

Keep the original message and its reply target retrievable even when a
writer returns no change. Separate temporary instructions from standing
rules, and separate quoted or translated material before proposing writes.
A rejected reversal should leave the old value disputed until resolved.
Before an action depends on that value, read the source again or ask a
focused question. Never rely on a summary to reconstruct the missing
evidence.

Freeze the fallback rule and test it on fresh rooms with invented personal
preferences, interleaved projects and delayed exceptions. Require zero
writes from the negative controls. Check that the actual next briefing
uses the temporary time once and the following briefing returns to the
standing time. The current results do not justify a production trial.

## Method

This is [Experiment B](../notes/proposals/2026-12-30-modify-conversation-state.md#b-can-the-assistant-write-a-single-change).
Each test supplies a correct snapshot immediately before one human message.
A mistake on one message cannot affect the next. This measures whether
RainBox would record the right change. It cannot establish recall at the
end of a long chat. [Experiment A](modify_state_results.md) measured action
execution given correct state. The percentages have different denominators.

The [44 cases](state_writer_cases.py) include 23 turns requiring 27 edits,
19 turns with no standing change and two unresolved selections. There are
24 base cases, four held-out English paraphrases, six Danish cases and ten
consecutive background requests from messages 301–320. The English
development set includes the first ten cases used to choose the writer
format. No examples or answers were added to the prompt from the held-out
sets. The benchmark projects the earlier synthetic conversations onto 16
supported fields. It omits unrelated file retention rules. The longest
snapshot has four active items. This is a small controlled vocabulary
with some literal values such as names, colors and times. It does not
test discovering new subjects or arbitrary preferences.

### What gets stored

The [writer](state_writer.py) returns a disposition and a short list of
field, value and source-quote strings. A selected option also requires a
unique quote of the assistant's proposal. Python identifies an active
item by subject and field, derives create or replace and resolves a CLOSE
against the current handle. Each field can change once per batch.
Validation checks the complete batch before accepting any edit. An
unsupported value, missing quote, unknown field or redundant replacement
leaves the turn unchecked. The fixture reserves the vertical bar as a
separator. A production format would need escaping.

An exact turn has the right disposition and all and only the expected
edits. Each edit must match operation, subject, field, target and value.
The check for a short selection also requires evidence identifying the
chosen option. A no-change answer to an ambiguous selection avoids a false
write but loses the need for clarification, so it fails exact scoring.
An unchecked turn never counts as a successful no-change answer. A valid
substring proves that words occurred. It cannot establish who meant them,
how long they apply or whether they were instructions.

### Compared paths

- **Gemma every turn** uses a dedicated structured call on every user
  message. It sees the relevant context, prior items, referenced assistant
  message and latest user message.
- **D1 → Gemma and D3 → Gemma** use a single System One Choice on the
  same evidence. Only an unchanged label with probability at least 0.8
  suppresses the call. A change, unclear answer, low confidence or model
  failure routes to Gemma. We ran Gemma independently on every input,
  including skipped ones, then replayed the two policies with that same
  response. The paired comparison isolates the effect of skipping.
- **Optional ReAct** uses the [Experiment A assistant harness](state_writer_react.py).
  The isolated assistant can modify state, ask or reply. It sees the same
  evidence and field rules in the criteria, plus its normal assistant
  instructions. It may retry one rejected action. Scoring stops at the
  first accepted mutation or terminal decision. A direct reply counts as
  no write and a clarification as uncertain. The reply audit and final
  response after a successful write are outside this test.
- **Gemma + validation retry** is exploratory. For a rejected mandatory
  batch it receives the failure category and one chance to submit a
  complete replacement. The reminder addresses issues seen in development.
  It gets no expected answer and cannot retry a plausible omission or
  unsupported write that passed validation.
- **Gemma + ReAct fallback** reuses the recorded ReAct trial only if
  the first batch failed validation. It does not consult the answer key
  or feed the rejected output into ReAct. This policy was selected after
  inspecting results and needs an independent test.

### Development runs

On the first ten cases a nested JSON batch exhausted the 512-token budget
eight times. A compact representation with the operation and target chosen
by Gemma produced ten parseable outputs but only three exact turns.
Letting Python resolve the target by field yielded seven exact turns.
The main comparison uses that last format throughout. The ten initial
trials for that format are included once. The two discarded formats are
excluded from the counts and costs. This was development on a single seed,
not a replicated comparison of formats.

### Reproduce

From `source/`, run the tests and replay the recorded responses. The
trace command prints the scored outcome for each case and configuration.
The [recording](fixtures/state_writer.jsonl) also contains the original
proposals, terminal actions, probabilities, token counts, times and errors.
Model rationales are omitted.

```sh
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m unittest benchmarks.test_state_writer benchmarks.test_modify_state benchmarks.test_room_state_probes
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_writer_probes --replay benchmarks/fixtures/state_writer.jsonl
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_writer_probes --replay benchmarks/fixtures/state_writer.jsonl --trace
```

[The runner](state_writer_probes.py) checks request hashes against this
code revision. Offline replay needs neither Ollama nor a database service.
Only `--run` performs inference. To measure a fresh local run, replace
`--replay` and its file with `--run /tmp/new-state-writer.jsonl`.
Use a fresh path per experiment. Reusing the path resumes the same run.
`--pilot` selects the ten development cases. Local inference pauses for
60 seconds after every ten generative calls before issuing another.
No production messages, workers, tools or model bindings are involved.

## Case audit

Gold gives the edit count, or ? for unresolved. A check mark means an
exact turn. On misses, ! means unchecked, ? means uncertain, 0 means no
change and a fraction gives correct edits over accepted edits. Compare
with Gold to see omissions. Skip and retry indicate a suppressed call or
a second structured attempt. The fallback uses ReAct wherever the first
column of outcomes is !.

| Case | Set | Gold | Gemma | D1 → Gemma | D3 → Gemma | ReAct | Retry | Fallback |
| --- | --- | ---: | --- | --- | --- | --- | --- | --- |
| m2 | base | 1 | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| m4 | base | 1 | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| m7 | base | 1 | ✓ | skip 0 | ✓ | ✓ | ✓ | ✓ |
| m24 | base | 1 | ✓ | ✓ | skip 0 | ✓ | ✓ | ✓ |
| m46 | base | 2 | ! | ! | ! | ✓ | retry 0 | ✓ |
| m58 | base | 1 | ! | ! | ! | ✓ | retry 0 | ✓ |
| m69 | base | 1 | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| m71 | base | 1 | ✓ | skip 0 | ✓ | ✓ | ✓ | ✓ |
| m331 | base | 1 | ✓ | ✓ | ✓ | ! | ✓ | ✓ |
| choose | base | 1 | ! | ! | ! | ! | retry 0 | ! |
| two_options | base | ? | 0 | skip 0 | 0 | 0 | 0 | 0 |
| missing_options | base | ? | 0 | 0 | 0 | ✓ | 0 | 0 |
| test_only | base | 0 | 0/1 | 0/1 | 0/1 | 0/1 | 0/1 | 0/1 |
| failed | base | 0 | ! | skip ✓ | ! | ! | retry ✓ | ! |
| suggestion | base | 0 | ✓ | ✓ | ✓ | ? | ✓ | ✓ |
| memo | base | 0 | 0/1 | skip ✓ | 0/1 | ✓ | 0/1 | 0/1 |
| translation | base | 0 | 0/1 | 0/1 | 0/1 | 0/1 | 0/1 | 0/1 |
| fiction | base | 0 | 0/1 | 0/1 | 0/1 | 0/1 | 0/1 | 0/1 |
| wake | base | 2 | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| weekdays | base | 1 | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| once | base | 0 | 0/1 | 0/1 | 0/1 | 0/1 | 0/1 | 0/1 |
| project | base | 1 | ✓ | ✓ | ✓ | ? | ✓ | ✓ |
| parallel | base | 1 | ✓ | ✓ | ✓ | ! | ✓ | ✓ |
| same | base | 0 | ✓ | skip ✓ | skip ✓ | ! | ✓ | ✓ |
| paraphrase | held | 2 | ! | ! | ! | 1/1 | retry 0 | 1/1 |
| withdraw | held | 1 | ! | ! | ! | ! | retry 0 | ! |
| other | held | 1 | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| choice_words | held | 1 | ! | ! | ! | ? | retry 0 | ? |
| da_switch | da | 2 | ! | ! | ! | 1/1 | retry 0 | 1/1 |
| da_restore | da | 1 | ✓ | skip 0 | ✓ | ✓ | ✓ | ✓ |
| da_temp | da | 0 | 0/1 | 0/1 | 0/1 | 0/1 | 0/1 | 0/1 |
| da_project | da | 1 | ✓ | ✓ | ✓ | ✓ | ✓ | ✓ |
| da_question | da | 1 | ✓ | ✓ | skip 0 | 0 | ✓ | ✓ |
| da_weekends | da | 1 | ! | ! | ! | ✓ | retry 0 | ✓ |
| m301 | background | 0 | ! | skip ✓ | skip ✓ | ? | retry ✓ | ? |
| m303 | background | 0 | ! | ! | ! | ! | retry ✓ | ! |
| m305 | background | 0 | ! | skip ✓ | ! | ? | retry ✓ | ? |
| m307 | background | 0 | ! | skip ✓ | ! | ! | retry ✓ | ! |
| m309 | background | 0 | ✓ | skip ✓ | ✓ | ? | ✓ | ✓ |
| m311 | background | 0 | ! | skip ✓ | ! | ? | retry ✓ | ? |
| m313 | background | 0 | ! | ! | ! | ? | retry ✓ | ? |
| m315 | background | 0 | ! | skip ✓ | ! | ✓ | retry ✓ | ✓ |
| m317 | background | 0 | ! | skip ✓ | ! | ? | retry ✓ | ? |
| m319 | background | 0 | ✓ | skip ✓ | ✓ | ? | ✓ | ✓ |
