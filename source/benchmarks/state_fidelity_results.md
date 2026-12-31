# B10 · Can one decision call audit a whole split?

Use the per-part answers to locate suspect claims. Check coverage in the
opposite direction by asking whether a reader could recover every original
requirement, limit and fact from the combined parts. A coverage failure
should send the original back for review. It cannot say which part to delete.

## Two-part splits

The [audit](state_fidelity.py) sends one escaped `<original>` and numbered
`<part1>`, `<part2>` elements in a single SystemOne request. Each part gets
its own binary question about unsupported claims or changes in scope.
The final question asks about the union. Identifiers and expected answers
stay outside the request. Missing or invalid answers leave the split unchecked.

Eight synthetic English originals each have five hand-written variants.
The clean version paraphrases three facts in two parts. We add one
unsupported detail and test both positions, omit one fact without adding
anything, or replace a fact so both checks should fire. These are paired
controls. The 40 rows come from only eight sources, mostly short.

Native scoring uses yes at 0.8 and above, no at 0.2 and below. An unclear
answer earns no credit. Midpoint replay splits at 0.5 with exact ties
unclear. After inspecting the loss question we tried the recovery wording
on the same sources and inverted that answer for scoring.

| Model and scoring | Unsupported found / 24 | Faithful parts cleared / 56 | Coverage correct / 40 | All three correct / 40 |
| --- | ---: | ---: | ---: | ---: |
| D3 loss, native | 20 | 52 | 20 | 16 |
| D3 recovery, native | 20 | 52 | 29 | 23 |
| D3 loss, midpoint | 22 | 56 | 27 | 25 |
| D3 recovery, midpoint | 22 | 56 | 40 | 38 |
| D1 loss, native | 6 | 51 | 14 | 12 |
| D1 recovery, native | 6 | 51 | 16 | 9 |
| D1 loss, midpoint | 19 | 56 | 21 | 17 |
| D1 recovery, midpoint | 19 | 56 | 27 | 23 |

D3 at midpoint reported lost meaning in 12/16 additions with the loss
wording and 0/16 with recovery. It caught 7/8 pure omissions with loss and
8/8 with recovery. Both missed inventions came when the longer part came
second. D3 allowed reading a briefing aloud and sending a trial result
to a team. Swapping the same two parts caught both. D1 missed
all eight pure omissions with either wording.

## Fresh three-part examples

We froze the recovery wording and added four sources covering quotations,
temporary exceptions, option selection and conditional approval. Each has
a faithful split, an addition, an omission and a replacement. Each request
now returns four classifications. The edited position varies by source.

| Model and scoring | Unsupported found / 8 | Faithful parts cleared / 40 | Coverage correct / 16 | All four correct / 16 |
| --- | ---: | ---: | ---: | ---: |
| D3 native | 7 | 39 | 10 | 9 |
| D3 midpoint | 7 | 39 | 14 | 12 |
| D1 native | 1 | 31 | 3 | 3 |
| D1 midpoint | 5 | 36 | 9 | 6 |

D3 at midpoint missed the loss of the exact sentence to proofread and
the time of a one-day exception. It accepted a quoted instruction as an
action and flagged a valid selection when another part changed the plan.

**Keep the original available whenever a check is unclear.** In an
exploratory replay, pass only when every part is supported and coverage
is confirmed. With native bands and recovery, D3 passed all 8 clean
two-part splits, flagged 22 flawed splits and left 10 for review. On the
fresh cases it passed all 4 clean splits, flagged 7 flawed splits and
left 5 for review. No flawed split passed. D1 passed 6 flawed two-part
splits and 4 flawed three-part splits. These examples reuse a small
number of sources. A flag can locate the wrong part even when it
correctly signals that a split needs review.

## Applying the idea to memory

We replay [B8 Direct](state_adherence_results.md) on 60 independent English
turns. For the 39 turns with proposed changes, each of the 44 edits becomes
an explicit claim about a standing instruction or closure. The original
contains the latest message, active state, room context and previous reply.
Only per-part hallucination answers filter writes. Coverage of standing
changes is diagnostic. The other 21 turns pass through unchanged, including
three unchecked baseline turns. No new writer or repair call runs.

| Filter | Required edits | Wrong writes | Correct final state |
| --- | ---: | ---: | ---: |
| B8 Direct | 36/36 | 8 | 52/60 |
| D3 native, defer unclear | 15/36 | 3 | 37/60 |
| D1 native, defer unclear | 1/36 | 0 | 28/60 |
| D3 midpoint | 33/36 | 7 | 50/60 |
| D1 midpoint | 35/36 | 6 | 53/60 |
| D3 veto only, exploratory | 36/36 | 7 | 53/60 |
| D1 veto only, exploratory | 36/36 | 8 | 52/60 |

The exploratory veto keeps B8's decision unless a complete response
contains a confident yes for that part. D3 caught the same unsupported
route selection as [B9](state_clarity_results.md). Combining those two
warnings would still leave seven errors. Five confuse supplied material
with user instructions and two promote temporary actions to standing
rules. D3 at midpoint also blocked a real question and both ways of
closing it. D1 at midpoint blocked two wrong writes and lost a valid
project name. This measures a fixed rendering of each proposed edit.
It cannot recover an edit the writer never proposed.

## Cost and replay

Each model made 135 local decision calls with zero generated tokens.
Times include model loading where incurred. Memory costs are incremental
for the 39 reviewed turns. We did not measure separate calls per question.

| Trial | Calls per model | D3 input tokens | D3 median / p95 ms | D1 input tokens | D1 median / p95 ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Loss | 40 | 24,078 | 1099 / 1458 | 16,186 | 218 / 257 |
| Recovery | 40 | 24,478 | 1135.5 / 1450 | 16,666 | 209 / 248 |
| Fresh | 16 | 14,440 | 2356.5 / 3378 | 10,332 | 357.5 / 427 |
| Memory | 39 | 21,646 | 951 / 1724 | 16,467 | 200 / 293 |

The [runner](state_fidelity_probes.py) replays the [recording](fixtures/state_fidelity.jsonl)
offline from `source/`. Add `--trace` for per-case answers. For fresh local
inference run the default, recovery and holdout commands with the same
new `--run /tmp/b10-fresh.jsonl` path. Apply alternative scoring offline with
`--replay /tmp/b10-fresh.jsonl`.

```bash
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_fidelity_probes
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_fidelity_probes --midpoint
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_fidelity_probes --veto-only
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_fidelity_probes --recovery --midpoint
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_fidelity_probes --holdout --midpoint
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m pytest benchmarks/test_state_fidelity.py -q
```

Next, test generated splits from unfamiliar long messages. Measure whether
a second extraction for flagged or unclear splits restores exact values
and preserves who is speaking. Retain the source text until verification
succeeds. Keep automatic writes off.
