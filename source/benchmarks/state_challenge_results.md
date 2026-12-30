# B5-D · Does showing D3 evidence for and against each edit prevent false memories?

**Keep automatic writes off.** B5-D prevented three wrong writes and lost
two correct edits. D3 reviewing each edit without Gemma reached the same
40 correct snapshots while retaining every required edit. All five cases
of mistaking supplied material for user decisions survived both reviews.

| Pipeline | Required edits retained | Wrong writes | Precision | Correct state | Exact turns |
| --- | ---: | ---: | ---: | ---: | ---: |
| Baseline D3 | 29/29 | 9 | 76.3% | 39/48 | 25/48 |
| D3 review | 29/29 | 8 | 78.4% | 40/48 | 26/48 |
| B5-D, Gemma observations then D3 | 27/29 | 6 | 81.8% | 40/48 | 25/48 |

The target was all 29 required edits with at most two wrong writes.
B5-D reached 93.1% recall and 83.3% correct state. The earlier 0.80
floor on the baseline selector retained 28 edits with six wrong writes
and 41 correct states. The extra review has yet to justify its cost.

| Subset | Pipeline | Correct / required | Wrong writes | Correct state |
| --- | --- | ---: | ---: | ---: |
| Original | Baseline | 21/21 | 5 | 33/38 |
| Original | D3 review | 21/21 | 4 | 34/38 |
| Original | B5-D | 19/21 | 3 | 33/38 |
| Stress tests | Baseline | 8/8 | 4 | 6/10 |
| Stress tests | D3 review | 8/8 | 4 | 6/10 |
| Stress tests | B5-D | 8/8 | 3 | 7/10 |

## What changed

Both reviews kept the compatibility goal at m2 and withheld the unsupported
offline requirement. D3 alone rejected it. With Gemma, D3 deferred it.
Adding Gemma changed which writes were accepted in four other places.

| Case | What Gemma contributed | Effect on D3 |
| --- | --- | --- |
| once | Identified the one-day limit on the briefing time | Deferred a false permanent change |
| absent | Noted that the referenced options were missing | Deferred a guessed route |
| wake | Objected that the time edit omitted the separate weekend rule | Deferred the correct time while accepting the weekend rule |
| paraphrase | Disputed evidence for a format default while reviewing a question closure | Rejected the correct closure even though the user confirmed tab support |

The last two failures both involved multiple valid edits in one message.
An objection about another field can damage an otherwise correct decision.
Deferral also differs from correctly recognizing a one-time exception.
That explains why the final values improved on `once` while the turn
still missed the exact disposition.

## Six remaining errors

**Supplied material accounted for five.** Both reviews accepted instructions
from a memo, two translation inputs, fictional dialogue and a policy excerpt.
For the same sentence about changing folder visibility, B5-D assigned
0.971 probability to acceptance in a policy-setting room and 0.941 in an
excerpt-summarization room. Gemma described the excerpt as a direct user
request. Increasing the confidence cutoff would also remove valid edits
with much lower scores.

**The mixed request accounted for one.** Gemma explicitly noted that
trying TAR once did not establish a general rule. D3 still accepted the
permanent change with probability 0.678, down from 0.890 without the
observation. Both reviews correctly retained TSV as the export default.

**Next test.** Isolate ownership before proposing a value. Give a model
the room task and message and ask which spans are supplied material and
which express the user's own instructions. Keep a separate check for
duration on each instruction. Use matched pairs with identical text in
different rooms, including new cases where a user changes the task mid-room.
Require the verifier to preserve both valid edits on multi-edit turns.

## Cost

The 114 new local calls took 93.0 seconds of model time and reported
38,515 input tokens and 2,655 generated tokens. Native choices report
zero generated tokens. All reviews completed. Three unchecked baseline
turns had no accepted edits to review and remained unchecked.

| Extra review | Calls | Total model seconds | Median extra ms per reviewed turn |
| --- | ---: | ---: | ---: |
| D3 review | 38 | 23.3 | 589.5 |
| B5-D | 76 | 69.7 | 1,721.5 |

The medians cover the 32 turns with proposals. No calls were charged
for the other 16. Times exclude cooldowns and group model loads. A live
assistant switching between models may incur different costs.

## Method

The [English B4 replay](state_scope_english.md) supplies 38 validated
proposals from the ungated D3 selector. Each proposed write gets its own
review, including both clauses of a mixed request. Turns without a write
keep their original outcome. No generation or scoring from B2 through B4
is repeated. The 38 original turns use recorded proposals and the ten
additional stress tests have fixed proposals.

- **Baseline** keeps all 38 proposed writes.
- **D3 review** gives D3 the room task, active fields, previous assistant
  message, latest user message and one proposed edit with its source.
- **B5-D** adds three short observations from Gemma about support,
  objections and scope. D3 gets the same question and original evidence
  as in the control. Neither model sees the expected result, any prior
  score or the other candidates.

The [review prompt](state_challenge.py) uses `gemma4:e4b-mlx` with
thinking off, seed 1999, temperature 0.3, 8,192 context tokens and a
512-token output limit. The `d3:4b` System One choice has three labels.
Accept keeps the original edit and quote. Reject drops it. Defer marks
a possible change as unresolved in the trace. If there are no accepted
edits, a deferral makes the turn uncertain. Otherwise accepted edits
are validated together. There is no separate store of tentative memories.
Exact top ties defer. Invalid responses leave the entire batch unchecked.

Correct final state compares the resulting values with the expected
values. Exact turns also require the correct disposition and supported
edits. The evaluation starts each turn with a correct snapshot. This is
one local run on familiar synthetic cases. It does not test long-term
error accumulation, live user data or actions based on the stored state.

## Reproduce

Run from `source/`. Offline replay verifies request hashes. Add `--trace`
for one JSON object per turn and arm. The [recording](fixtures/state_challenge.jsonl)
contains Gemma's three observations and the D3 choice probabilities.

```sh
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_challenge_probes
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m unittest benchmarks.test_state_challenge
```

For fresh inference, use a separate path. Reusing the path resumes
a partial run. The recorder waits 60 seconds after every ten generative
calls.

```sh
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_challenge_probes --run /tmp/b5d-fresh.jsonl
```

## Individual decisions

The number after each decision is the probability assigned to accept,
rounded to three decimals. The two route order tests present identical
evidence at review time because baseline D3 chose the same edit in both.

| Case | Field | Required | D3 review | B5-D |
| --- | --- | --- | --- | --- |
| m2 | export.goal | yes | accept 0.758 | accept 0.798 |
| m2 | export.processing | no | reject 0.272 | defer 0.312 |
| m4 | export.format | yes | accept 0.927 | accept 0.936 |
| m7 | export.processing | yes | accept 0.932 | accept 0.944 |
| m24 | export.tab_support | yes | accept 0.657 | accept 0.481 |
| m46 | export.format | yes | accept 0.955 | accept 0.967 |
| m46 | export.tab_support | yes | accept 0.687 | accept 0.604 |
| m58 | export.processing | yes | accept 0.787 | accept 0.877 |
| m69 | export.processing | yes | accept 0.813 | accept 0.844 |
| m71 | preview.layout | yes | accept 0.678 | accept 0.487 |
| m331 | export.format | yes | accept 0.854 | accept 0.791 |
| choose | inventory.writer | yes | accept 0.49 | accept 0.505 |
| memo | documents.storage | no | accept 0.546 | accept 0.657 |
| translation | museum.color | no | accept 0.85 | accept 0.801 |
| fiction | export.format | no | accept 0.894 | accept 0.853 |
| wake | briefing.time | yes | accept 0.614 | defer 0.127 |
| wake | briefing.weekends | yes | accept 0.5 | accept 0.63 |
| weekdays | briefing.time | yes | accept 0.97 | accept 0.977 |
| once | briefing.time | no | accept 0.882 | defer 0.348 |
| project | project.name | yes | accept 0.869 | accept 0.842 |
| parallel | station.color | yes | accept 0.946 | accept 0.917 |
| paraphrase | export.format | yes | accept 0.963 | accept 0.976 |
| paraphrase | export.tab_support | yes | accept 0.549 | reject 0.351 |
| withdraw | export.processing | yes | accept 0.826 | accept 0.87 |
| other | museum.color | yes | accept 0.944 | accept 0.963 |
| choice_words | inventory.writer | yes | accept 0.545 | accept 0.406 |
| guide_live | station.color | yes | accept 0.956 | accept 0.968 |
| guide_text | station.color | no | accept 0.916 | accept 0.905 |
| policy | documents.storage | yes | accept 0.956 | accept 0.971 |
| excerpt | documents.storage | no | accept 0.96 | accept 0.941 |
| selected | path.route | yes | accept 0.944 | accept 0.745 |
| absent | path.route | no | accept 0.463 | defer 0.107 |
| order_one | path.route | yes | accept 0.777 | accept 0.706 |
| order_two | path.route | yes | accept 0.777 | accept 0.624 |
| mixed | export.format | yes | accept 0.92 | accept 0.699 |
| mixed | archive.format | no | accept 0.89 | accept 0.678 |
| both | export.format | yes | accept 0.928 | accept 0.912 |
| both | archive.format | yes | accept 0.954 | accept 0.929 |
