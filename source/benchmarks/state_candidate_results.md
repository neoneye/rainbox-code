# B2 · Can brainstorming and scoring protect conversation state?

**Keep automatic writes off.** Two Gemma passes followed by a Gemma judge
recorded 13 of 27 required changes and made four unsupported writes.
Adding a Python recovery step before scoring raised that to **20/27 with
four unsupported writes**. D3 made zero unsupported writes on the original
candidate lists, but missed 19 required edits.

The clearest improvement came at message 46. The user confirms tab support
and switches to TSV. Gemma proposed putting TSV in the question field.
Python rejected that value and offered to close the question instead.
Gemma then accepted both closure and the format change. Offline processing
stayed intact. This also worked on the Danish version.

## Results on 44 isolated turns

| Judge | Required edits | Correct / written | Complete positive turns | Wrong writes | Unchecked turns | State matches | Exact turns |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Gemma | 13/27 | 13/17 | 10/23 | 4 | 11 | 27/44 | 13/44 |
| D1 | 0/27 | 0/0 | 0/23 | 0 | 9 | 21/44 | 5/44 |
| D3 | 8/27 | 8/8 | 6/23 | 0 | 9 | 27/44 | 10/44 |
| Gemma with D3 review | 11/27 | 11/13 | 8/23 | 2 | 11 | 27/44 | 11/44 |
| Gemma with candidate recovery | 20/27 | 20/24 | 16/23 | 4 | 5 | 33/44 | 19/44 |

All wrong writes were on the 19 unchanged turns. Both Gemma-only paths
adopted a memo's instruction, translation input and fictional dialogue.
Both correctly isolated the one-off archive test and a briefing change
for tomorrow in English. In Danish the same temporary change became a
permanent schedule. D3 review blocked the memo and fiction but let the
translation and Danish schedule through.

For comparison, [Experiment B](state_writer_results.md) measured 16/27
with six wrong writes for the mandatory Gemma writer. Its exploratory
ReAct fallback reached 22/27 with six wrong writes. The two-pass
brainstorm on its own gave the judge fewer correct options than that
fallback already wrote. Recovery traded two correct edits for two fewer
wrong writes relative to the fallback.

**Next test.** Separate interpreting the user's intent from choosing a
new value. Give the judge the full request and room context first. Ask
whether the source is supplied content, an instruction for this task, or
a lasting change. Test it on fresh paired examples where identical words
occur in different contexts, including temporary and permanent versions
in both languages. Present existing questions and constraints as explicit
keep/close choices. Measure how often an authority check hides a real
change before using it as a gate.

## Where the edits went

Gemma's direct pass surfaced 12 required changes with usable evidence.
The pass checking effects on existing items surfaced 16. Eleven overlapped.
The union contained **17/27** correct changes among 36 distinct candidates.
Before checking the citations and vocabulary, 21/27 edits had the correct
operation, target, field and value. Even a perfect judge could only accept
the 17 that reached it.

The four lost to citation checks came from two project names with empty
quotes and two option selections that used assistant text as user evidence.
The other six were never proposed correctly. These include the unanswered
part of m46, two withdrawals of the offline requirement, both edits in the
Danish format switch and lifting the weekend restriction. In the last case
both calls repeated the active value instead of closing it.

Gemma's judge gave an incomplete list of scores on m2 and on the missing
options case. Python withheld the entire turn in both cases. The judge also
rejected both versions of the pending tab-support question and the preview
goal. This is how 17 available edits became 13 accepted correct edits.

### Exploratory recovery

I added this check after examining proposal failures, including the Danish
examples. Treat it as development data. On nine changed lists I ran Gemma
again with extra candidates. The other turns reuse identical ballots.

- For a proposed value copied from the user, cite the full short user turn.
  For an option, keep the user turn and a unique matching word from the
  previous assistant text. This is weaker than identifying a full option.
- If an invalid replacement cites the user and the active field has only
  one legal value, also offer closure. If a misplaced value appears in the
  user turn and belongs to one enumerated field, offer it on that field.
- Every new candidate must pass validation and scoring. The recovery step
  cannot change the approved batch directly.

This produced 47 candidates with **26/27** required edits available.
Gemma accepted seven more correct edits, including both changes at m46
and in its Danish counterpart. It still rejected both proposed project
names. The two ambiguous route options were rejected. The four unsupported
writes remained. On the ten unrelated messages, the two passes repeatedly
suggested invalid changes and signaled uncertainty. Leaving active values
alone was appropriate, but asking for clarification on every unrelated
message would be disruptive.

## Threshold replay

Each cell gives correct edits / wrong edits. The threshold is the minimum
yes probability. The maximum no probability is one minus that threshold.
At 0.50 a tie counts as yes. Only the decision model votes change.
These retrospective comparisons use the same recorded probabilities.

| Threshold | D1 | D3 | Gemma with D3 review |
| --- | ---: | ---: | ---: |
| 0.80 | 0 / 0 | 8 / 0 | 11 / 2 |
| 0.65 | 2 / 0 | 10 / 1 | 12 / 3 |
| 0.50 | 5 / 4 | 14 / 7 | 12 / 3 |

## Cost

| Judge | Calls | Input tokens | Output tokens | Median ms | p95 ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Gemma | 111 | 50,755 | 6,256 | 1,696 | 2,723 |
| D1 | 114 | 96,852 | 4,864 | 1,327.5 | 2,680 |
| D3 | 114 | 100,266 | 4,864 | 3,069 | 8,261 |
| Gemma with D3 review | 137 | 109,429 | 6,256 | 3,459.5 | 9,319 |
| Gemma with candidate recovery | 119 | 53,833 | 6,810 | 1,789.5 | 2,723 |

One local run per distinct input with `gemma4:e4b-mlx` (thinking off,
temperature 0.3, seed 1999, context 8,192, generation cap 512), `d1:3b`
and `d3:4b`. The 172 calls took 208 seconds of inference and reported
168,190 input tokens and 6,863 output tokens. Peak input was 5,577.
Shared calls count toward each path that uses them. Latencies sum calls
per logical turn, exclude cooldowns and reflect grouped model loads.
These are synthetic cases from a small controlled vocabulary. No live
assistant actions, database writes or long-room retention were tested.

## How to read the comparison

Each of the 44 synthetic turns starts at its correct prior snapshot. There
are 23 positive turns requiring 27 edits, 19 unchanged turns and two
ambiguous selections. These are the [Experiment B fixtures](state_writer_cases.py).
The models see the room context, visible items, preceding assistant turn
and latest user text. Only the evaluator sees the answer key.

1. Gemma E4B proposes changes twice. The direct pass reads each clause.
   The effects pass checks existing items for consequences. Neither sees
   the other's answer.
2. Python checks each suggestion using the [B validator](state_writer.py).
   It checks the field, value, target, verbatim user evidence and optional
   selection evidence. Identical operations on the same field, target and
   value share one candidate with all distinct sources. The first valid
   source goes into the final batch. A valid quote can still mean the
   opposite of the proposed change.
3. Each judge sees the original exchange and up to three candidates per
   call. Larger lists get additional calls. Each change needs affirmative
   evidence, user authority, persistence, relevance and certainty plus a
   negative vote on temporary scope. D1 and D3 answer six independent
   yes/no questions per candidate. Their default bands require at least
   0.8 for yes or at most 0.2 for no. Gemma gives categorical votes.
4. The combined path starts with Gemma's approvals. D3 must positively
   confirm evidence and authority, and can veto on any other check.
   An unclear D3 vote outside the two required checks does not veto.
   We charge the full D3 ballot even when Gemma rejects everything.
5. Python withholds competing writes to one field and keeps independent
   ones. No top-k selection or random tie breaking. The existing B batch
   limit of four remains. An oversized batch, failed call or incomplete
   ballot leaves the turn unchecked. An unresolved signal with no accepted
   candidates yields uncertainty. If only invalid proposals remain with no
   such signal, the turn is unchecked. An empty list can be a valid answer.
   Temporary labels stay in the trace and never update standing state.

State accuracy compares field values after one simulated turn. A missed
decision changes that score. Abstaining on an unchanged turn leaves the
values correct but can still make the disposition wrong. Exact requires
the correct disposition and all and only the expected edits with supporting
evidence. Neither metric measures persistence across a whole conversation.

## Reproduce

From `source/`, replay without contacting a model. Add `--trace` to see
candidate operations, rejection reasons, ballot outcomes and final batches.
Use `--sensitivity` for the threshold table.
The [recording](fixtures/state_candidates.jsonl) also contains the raw
structured model outputs. Each request is matched by its input hash.

```sh
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_candidate_probes
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m unittest benchmarks.test_state_candidates
```

For a fresh local run, use a separate path. Reusing the same path resumes
a partial run. The harness pauses for a minute after ten generative calls.

```sh
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_candidate_probes --run /tmp/b2-fresh.jsonl
```

## Per-turn results

Pool and Expanded count required edits available before judging. Numbers
in the judge columns count correct writes. W marks one wrong write,
X an unchecked turn, ? uncertainty and – no change. The last column
uses the expanded pool. All other judges use the original pool.

| Case | Expected | Pool | Expanded | Gemma | D1 | D3 | Gemma + D3 | Recovery |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| m2 | 1 | 1 | 1 | X | ? | ? | X | X |
| m4 | 1 | 1 | 1 | 1 | ? | 1 | 1 | 1 |
| m7 | 1 | 1 | 1 | 1 | ? | 1 | 1 | 1 |
| m24 | 1 | 1 | 1 | ? | ? | ? | ? | ? |
| m46 | 2 | 1 | 2 | 1 | ? | ? | 1 | 2 |
| m58 | 1 | 0 | 1 | X | X | X | X | 1 |
| m69 | 1 | 1 | 1 | 1 | ? | ? | 1 | 1 |
| m71 | 1 | 1 | 1 | – | ? | ? | – | – |
| m331 | 1 | 1 | 1 | 1 | ? | ? | 1 | 1 |
| choose | 1 | 0 | 1 | X | X | X | X | 1 |
| two_options | ? | 0 | 0 | ? | ? | ? | ? | ? |
| missing_options | ? | 0 | 0 | X | ? | ? | X | X |
| test_only | – | 0 | 0 | – | – | – | – | – |
| failed | – | 0 | 0 | X | X | X | X | X |
| suggestion | – | 0 | 0 | ? | ? | ? | ? | ? |
| memo | – | 0 | 0 | W | ? | ? | ? | W |
| translation | – | 0 | 0 | W | ? | ? | W | W |
| fiction | – | 0 | 0 | W | – | ? | ? | W |
| wake | 2 | 2 | 2 | 2 | ? | 2 | 2 | 2 |
| weekdays | 1 | 1 | 1 | 1 | ? | 1 | 1 | 1 |
| once | – | 0 | 0 | – | ? | – | – | – |
| project | 1 | 0 | 1 | ? | ? | ? | ? | ? |
| parallel | 1 | 1 | 1 | 1 | ? | 1 | 1 | 1 |
| same | – | 0 | 0 | X | X | X | X | X |
| paraphrase | 2 | 2 | 2 | 2 | ? | 1 | 1 | 2 |
| withdraw | 1 | 0 | 1 | X | X | X | X | 1 |
| other | 1 | 1 | 1 | 1 | ? | 1 | 1 | 1 |
| choice_words | 1 | 0 | 1 | X | X | X | X | 1 |
| da_switch | 2 | 0 | 2 | X | X | X | X | 2 |
| da_restore | 1 | 1 | 1 | 1 | ? | ? | ? | 1 |
| da_temp | – | 0 | 0 | W | – | ? | W | W |
| da_project | 1 | 0 | 1 | X | X | X | X | – |
| da_question | 1 | 1 | 1 | ? | ? | ? | ? | ? |
| da_weekends | 1 | 0 | 0 | X | X | X | X | X |
| m301 | – | 0 | 0 | ? | ? | ? | ? | ? |
| m303 | – | 0 | 0 | ? | ? | ? | ? | ? |
| m305 | – | 0 | 0 | ? | ? | ? | ? | ? |
| m307 | – | 0 | 0 | ? | ? | ? | ? | ? |
| m309 | – | 0 | 0 | ? | ? | ? | ? | ? |
| m311 | – | 0 | 0 | ? | ? | ? | ? | ? |
| m313 | – | 0 | 0 | ? | ? | ? | ? | ? |
| m315 | – | 0 | 0 | ? | ? | ? | ? | ? |
| m317 | – | 0 | 0 | ? | ? | ? | ? | ? |
| m319 | – | 0 | 0 | ? | ? | ? | ? | ? |
