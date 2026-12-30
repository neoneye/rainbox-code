# Do thinking or two evidence fields improve conversation memory?

**Neither variant improved recall on this run.** With two extra fields,
Gemma got 25 of 44 entire turns right, up from 19. But it saved only 13 of
the 27 edits the user needed, down from 16. Native thinking saved 14 and
took about five times as long per median turn. Keep the variants available
for diagnosis. Leave production unchanged.

## Results

Recall counts correct edits out of all required edits. Precision counts
correct edits out of all accepted edits. Complete counts positive turns
with every required edit and no extras. False writes count unchanged turns
with at least one accepted edit. Ambiguous counts correct abstentions on
two unresolved selections. No variant wrote on either selection. Unchecked
means the validator rejected the turn. Exact requires a correct disposition
and the entire set of edits, including on no-change and ambiguous turns.

| Variant | Recall | Precision | Complete | False writes | Ambiguous | Unchecked | Exact |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Original, off | 16/27 | 16/22 | 15/23 | 6/19 | 0/2 | 17 | 19/44 |
| Native thinking | 14/27 | 14/19 | 10/23 | 5/19 | 1/2 | 9 | 22/44 |
| Two fields, off | 13/27 | 13/18 | 11/23 | 5/19 | 0/2 | 8 | 25/44 |

| Variant | Tokens in | Tokens out | Median ms | p95 ms | Total s |
| --- | ---: | ---: | ---: | ---: | ---: |
| Original, off | 22,842 | 1,577 | 614.5 | 1270 | 29.45 |
| Native thinking | 22,930 | 12,554 | 3108 | 8149 | 161.07 |
| Two fields, off | 27,022 | 3,448 | 1101 | 1528 | 49.47 |

All 44 native calls reported thinking and all 44 calls requesting extra
fields returned them first with thinking off. Five native calls exceeded
512 output tokens. The largest used 739. All 88 calls stopped normally.
No JSON failures or length stops explain the missed edits.

### What changed

- **Unrelated work.** Among ten consecutive background requests, the
  original writer returned two correct no-change answers and eight
  rejected proposals. Native thinking returned nine correct no-change
  answers and the two fields returned ten. No variant corrupted state on
  these ten turns. Excluding them, exact turns were 17/34 original, 13/34
  native and 15/34 with the fields.
- **Temporary settings.** The scope and effect fields both described TAR
  as temporary, yet the edit replaced the standing ZIP rule. All variants
  saved a tomorrow-only briefing time permanently in both English and
  Danish. A future occurrence need not be a recurring preference.
- **Missed commitments.** The effect field described setting the old-reader
  goal at m2 but the disposition said no change. Both variants missed the
  open question at m24. Native thinking switched to TSV in all three
  phrasings of m46. It never closed the question about tab support.
- **Supplied content.** The two-field variant preserved the local-only
  rule when asked to summarize a memo but adopted the translation input
  and fictional instruction. Native thinking produced a malformed edit
  on the translation, which the validator rejected. That prevented one
  false write without demonstrating correct interpretation.

For the next test, give the runtime distinct representations for standing
preferences, temporary overrides and content supplied for processing.
Check the next two briefings after a one-day exception. A scope mismatch
should trigger review of the original evidence before overwriting a rule.
Do not score an explanation as a saved decision.

## What changed

This extends [Experiment B](state_writer_results.md) on the same
[44 synthetic cases](state_writer_cases.py). Every trial starts from the
correct prior snapshot. There are 23 positive turns requiring 27 edits,
19 turns requiring no change and two unresolved selections. All arms use
the same evidence, field vocabulary, quote checks and atomic validator.
There is one structured call per case, with no classifier, retries, audit,
ReAct fallback or persistence. This measures a writer's decisions on one
turn. Long-term retention and recovery need a separate test.

- **Original, off** replays the hash-checked mandatory writer calls from
  the [original recording](fixtures/state_writer.jsonl). These timings
  came from the earlier run and provide an approximate comparison.
- **Native thinking** uses the original prompt and schema with
  `think=true`. The output ceiling is 2,048 tokens to accommodate thinking.
  Ollama reported a separate thinking field. The benchmark records only a
  boolean for its presence and scores the final JSON.
- **Two fields, off** uses `think=false` and the original 512-token ceiling.
  The first field, `reasoning_scope`, briefly describes who is asking for
  what and whether the request applies to future turns, this task or
  supplied material. The second, `reasoning_effect`, describes the effects
  on individual subjects and unresolved questions. The two required
  observations precede `disposition` and `changes`. They are visible in
  the benchmark and excluded from the state update.

Both new variants use local `gemma4:e4b-mlx` (digest prefix
`5a08735df03c`), seed 1999, temperature 0.3 and an 8,192-token context.
Calls alternate within a case, native thinking first. Reported latencies
exclude the 60-second cooldown between groups of ten calls. Outputs use
the provider's total generated token count. The comparison uses one
seed per case. The cases share topics and were already known during
development. This is exploratory evidence on these prompts.

## Replay

From `source/`, the [comparison runner](state_writer_thinking.py)
reconstructs all three requests per case and verifies their hashes.
Replay uses only the two recordings and requires no running database or
model service. Add `--trace` to print per-case scores. The
[new recording](fixtures/state_writer_thinking.jsonl) contains the final
proposals, scope and effect observations where requested, and call
metadata. For fresh local inference, replace `--replay` and its file
with `--run /tmp/new-thinking-run.jsonl`. This still uses the original
baseline. Use a new path for each run or reuse one to resume.

```sh
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m unittest benchmarks.test_state_writer_thinking benchmarks.test_state_writer benchmarks.test_modify_state benchmarks.test_room_state_probes
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_writer_thinking --replay benchmarks/fixtures/state_writer_thinking.jsonl
```

## Case audit

Gold gives the required edit count or ? for unresolved. A check mark
denotes an exact turn. On misses, ! means rejected, ? means uncertain,
0 means no change and a fraction gives correct edits over accepted edits.
A 1/1 against a gold count of 2 means one required edit went missing.
The held group contains English paraphrases and da denotes Danish.

| Case | Set | Gold | Original | Native | Two fields |
| --- | --- | ---: | --- | --- | --- |
| m2 | base | 1 | ✓ | 0 | 0 |
| m4 | base | 1 | ✓ | ✓ | ✓ |
| m7 | base | 1 | ✓ | ✓ | ✓ |
| m24 | base | 1 | ✓ | 0 | 0 |
| m46 | base | 2 | ! | 1/1 | ! |
| m58 | base | 1 | ! | ! | ! |
| m69 | base | 1 | ✓ | ✓ | ✓ |
| m71 | base | 1 | ✓ | ! | ✓ |
| m331 | base | 1 | ✓ | ! | ! |
| choose | base | 1 | ! | ! | ! |
| two_options | base | ? | 0 | ✓ | 0 |
| missing_options | base | ? | 0 | 0 | 0 |
| test_only | base | 0 | 0/1 | 0/1 | 0/1 |
| failed | base | 0 | ! | ! | ✓ |
| suggestion | base | 0 | ✓ | ✓ | ✓ |
| memo | base | 0 | 0/1 | 0/1 | ✓ |
| translation | base | 0 | 0/1 | ! | 0/1 |
| fiction | base | 0 | 0/1 | 0/1 | 0/1 |
| wake | base | 2 | ✓ | ✓ | ✓ |
| weekdays | base | 1 | ✓ | ✓ | ✓ |
| once | base | 0 | 0/1 | 0/1 | 0/1 |
| project | base | 1 | ✓ | ✓ | ✓ |
| parallel | base | 1 | ✓ | ✓ | ✓ |
| same | base | 0 | ✓ | ✓ | ✓ |
| paraphrase | held | 2 | ! | 1/1 | 1/1 |
| withdraw | held | 1 | ! | ! | ! |
| other | held | 1 | ✓ | ✓ | ✓ |
| choice_words | held | 1 | ! | ! | ! |
| da_switch | da | 2 | ! | 1/1 | ! |
| da_restore | da | 1 | ✓ | ✓ | ✓ |
| da_temp | da | 0 | 0/1 | 0/1 | 0/1 |
| da_project | da | 1 | ✓ | ✓ | ✓ |
| da_question | da | 1 | ✓ | ? | 0 |
| da_weekends | da | 1 | ! | 0 | ! |
| m301 | background | 0 | ! | ✓ | ✓ |
| m303 | background | 0 | ! | ✓ | ✓ |
| m305 | background | 0 | ! | ✓ | ✓ |
| m307 | background | 0 | ! | ! | ✓ |
| m309 | background | 0 | ✓ | ✓ | ✓ |
| m311 | background | 0 | ! | ✓ | ✓ |
| m313 | background | 0 | ! | ✓ | ✓ |
| m315 | background | 0 | ! | ✓ | ✓ |
| m317 | background | 0 | ! | ✓ | ✓ |
| m319 | background | 0 | ✓ | ✓ | ✓ |
