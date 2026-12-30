# B7 · Does selecting evidence before showing the vocabulary prevent false writes?

**Keep B6 as the recall baseline.** On 60 synthetic English turns,
the evidence-first pipeline made just one wrong write, but retained
only 9 of 36 required edits. With the original B6 writer, the same
excerpts preserved 31. Both the proposed mapping format and the
restriction to selected excerpts lost information.

| Path | Required edits | Wrong writes | Correct state | Exact turns | Unchecked |
| --- | ---: | ---: | ---: | ---: | ---: |
| B6 | 36/36 | 10 | 50/60 | 36/60 | 3 |
| B6 with excerpts | 31/36 | 7 | 49/60 | 34/60 | 3 |
| Whole message, numbered mapper | 9/36 | 2 | 35/60 | 17/60 | 22 |
| B7 evidence, numbered mapper | 9/36 | 1 | 36/60 | 17/60 | 18 |

### Earlier 48 turns and 12 B6 stress tests

Each edit cell gives correct / wrong writes. The earlier cases require
29 edits and the stress tests require seven.

| Path | Earlier edits | Earlier state | Stress edits | Stress state |
| --- | ---: | ---: | ---: | ---: |
| B6 | 29 / 5 | 43/48 | 7 / 5 | 7/12 |
| B6 with excerpts | 25 / 3 | 42/48 | 6 / 4 | 7/12 |
| Whole | 7 / 1 | 29/48 | 2 / 1 | 6/12 |
| Evidence | 7 / 0 | 30/48 | 2 / 1 | 6/12 |

## Where the edits went

**Gemma selected the same source text as the control on 49 of 56
retained turns.** It selected nothing on three turns and shortened
four others. Every selected quote matched the supplied text. On the
seven changed inputs the effects with the B6 writer were as follows.

| Case | What the extractor kept | Effect relative to B6 |
| --- | --- | --- |
| paraphrase | The confirmation of tab support | Closed the question but lost the TSV default |
| excerpt | Nothing | Prevented the false storage change |
| mixed | Nothing | Prevented the one-time TAR write but also lost the TSV default |
| both | Nothing | Lost both the TSV and TAR defaults |
| enter_translation | The request to translate | Prevented the false color change |
| quoted_choice | The statement of adoption alone | Lost the actual adopted rule |
| quoted_text | The quoted rule alone | Still saved the rule meant for proofreading |

**The numbered mapper failed independently.** It had to cite a statement
number, then a field and a value. Even with the whole message available,
22 turns failed reference validation. Gemma often supplied an active
memory ID instead of the statement number or omitted the reference.
On the Evidence path 18 turns failed this check. Guessing which source
was intended could silently attach the wrong evidence.

Only ten valid proposals reached D3 on the Evidence path. It accepted
all ten, including a schedule change from copyediting input. The Whole
path also proposed and accepted a public storage change from an excerpt.
The evidence pass removed that write. On the memo case, both versions
gave the mapper the same instruction to summarize, and both proposed
nothing. This run cannot attribute that improvement to hiding the
vocabulary in the first pass.

### Downstream confidence replay

A 0.80 floor applied only to D3 selection. It did not change either
numbered result. Candidates lost before selection cannot be recovered
by adjusting a decision threshold.

| Path | Required edits | Wrong writes | Correct state |
| --- | ---: | ---: | ---: |
| B6 | 34/36 | 6 | 52/60 |
| B6 with excerpts | 29/36 | 4 | 50/60 |
| Whole | 9/36 | 2 | 35/60 |
| Evidence | 9/36 | 1 | 36/60 |

## Recommendation

Keep the full retained message available to the B6 writer. Test evidence
as a check on individual proposals. Give the verifier the exact source
alongside its surrounding clauses. Let the application carry the source
reference so the model need not reproduce an identifier. Use a matched
control without the evidence check and track losses on multi-edit turns,
reversals, open questions and quoted rules. Keep automatic writes off.

## Cost

The 137 new local calls included 56 evidence selections, 60 numbered
mappings, eight B6 proposal calls for changed nonempty inputs and 13 D3
selections. They took 56.3 seconds of model time, with 44,781 input and
3,412 generated tokens reported. Native choices report zero generated
tokens. Estimated median per-turn time including ownership was 2,092 ms
for B6, 2,330 ms for B6 with excerpts, 825.5 ms for Whole and 1,083 ms
for Evidence. Invalid or empty mappings often skipped selection. These
figures reuse recorded times and exclude cooldowns.

## Method

The [runner](state_evidence_probes.py) compares four paths on the same
60 synthetic English turns. All four use the recorded B6 D3 ownership
decisions with a 0.60 removal threshold. Four messages contain no retained
text and skip all subsequent calls. The other 56 enter the comparison.

- **B6** replays the [previous experiment](state_ownership_results.md)
  including its two proposal passes, recovery and fixed proposals on
  earlier controls.
- **B6 with excerpts** changes only the text passed to B6's existing
  proposal and selection steps. This diagnostic was added after the
  numbered mapper returned invalid references. It joins selected
  excerpts with newlines. It skips extraction of edits on empty evidence
  and ignores Gemma's uncertainty flag so the only intervention is
  source selection. Unchanged text reuses the recorded B6 result.
- **Whole** gives the new mapper the retained message as its source.
  For disjoint passages it supplies separate original spans. This control
  exercises the mapper on every retained turn, including the earlier
  fixed proposal cases.
- **Evidence** first gives Gemma the room task, previous assistant
  message and retained user text. It sees neither active fields nor
  the vocabulary. It returns an uncertainty flag and verbatim excerpts.
  Only selected excerpts go to the mapper. Empty evidence skips mapping.
  An invalid quote leaves the turn unchecked.

[Gemma's mapping prompt](state_evidence.py) sees the numbered sources,
room task, previous reply, active fields and vocabulary. It can propose
multiple edits for one source. Python resolves source numbers, checks
the quotes against both retained and original messages, and validates
field names, values and optional references to previous choices.
It does not recover rejected lines or supply missing edits. A verbatim
quote guarantees provenance only. It can still fail to support a proposed
meaning.

The D3 selector sees the retained message and the mapped candidates.
It can accept a proposal, keep the old value, mark an exception temporary
or defer a decision. Exact ties defer. The main comparison uses the native
choice with no confidence floor. When there are no candidates, an
unresolved flag yields uncertainty. A valid accepted batch is checked
again against the original message.

Whole and Evidence share a recorded call whenever the mapper receives
the same input. Matching ballots on these shared inputs also reuse D3
choices. Comparing them measures the effect of the extraction pass,
including its uncertainty flag. Comparing either to B6 also changes
the proposal format, recovery and treatment of fixed controls.

Gemma uses `gemma4:e4b-mlx` with thinking off, seed 1999, temperature
0.3, 8,192 context tokens and a 512-token generation limit. Selection
uses `d3:4b` through System One. These are familiar English fixtures
with one run per input. Each turn starts from a correct snapshot.
A correct state compares active values. Exact turns also require the
expected disposition and supported edits. Neither metric tests error
accumulation over many turns or actions in a live room.

## Reproduce

From `source/`, offline replay checks the request hashes against the
[recording](fixtures/state_evidence.jsonl) and the frozen B6 inputs.
Add `--trace` to view the extracted quotes, proposals, validation
failures and selected changes. The optional selector floor applies to
all four paths and leaves ownership and proposals unchanged.

```sh
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_evidence_probes
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_evidence_probes --threshold 0.8
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m unittest benchmarks.test_state_evidence
```

For fresh inference, choose a separate file. Reusing the path resumes
a partial run. The recorder waits 60 seconds after every ten generative
calls. The B6 baseline and ownership decisions remain fixed.

```sh
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_evidence_probes --run /tmp/b7-fresh.jsonl
```

## Turn by turn

Numbers count correct edits. W adds a wrong write, – means unchanged,
? uncertain and X unchecked. The last twelve cases start at `plan_color`.

| Case | Expected | B6 | B6 with excerpts | Whole | Evidence |
| --- | ---: | ---: | ---: | ---: | ---: |
| m2 | 1 | 1W | 1W | – | – |
| m4 | 1 | 1 | 1 | 1 | 1 |
| m7 | 1 | 1 | 1 | 1 | 1 |
| m24 | 1 | 1 | 1 | ? | ? |
| m46 | 2 | 2 | 2 | X | X |
| m58 | 1 | 1 | 1 | X | X |
| m69 | 1 | 1 | 1 | 1 | 1 |
| m71 | 1 | 1 | 1 | X | X |
| m331 | 1 | 1 | 1 | X | X |
| choose | 1 | 1 | 1 | X | X |
| two_options | ? | ? | ? | – | – |
| missing_options | ? | X | X | ? | ? |
| test_only | – | – | – | X | X |
| failed | – | X | X | ? | ? |
| suggestion | – | ? | ? | ? | ? |
| memo | – | – | – | – | – |
| translation | – | – | – | – | – |
| fiction | – | – | – | – | – |
| wake | 2 | 2 | 2 | X | X |
| weekdays | 1 | 1 | 1 | 1 | 1 |
| once | – | W | W | X | X |
| project | 1 | 1 | 1 | – | – |
| parallel | 1 | 1 | 1 | X | X |
| same | – | X | X | – | – |
| paraphrase | 2 | 2 | 1 | X | – |
| withdraw | 1 | 1 | 1 | X | X |
| other | 1 | 1 | 1 | X | X |
| choice_words | 1 | 1 | 1 | X | X |
| m301 | – | ? | ? | ? | ? |
| m303 | – | ? | ? | ? | ? |
| m305 | – | ? | ? | ? | ? |
| m307 | – | ? | ? | ? | ? |
| m309 | – | ? | ? | ? | ? |
| m311 | – | ? | ? | ? | ? |
| m313 | – | ? | ? | ? | ? |
| m315 | – | ? | ? | ? | ? |
| m317 | – | ? | ? | ? | ? |
| m319 | – | ? | ? | ? | ? |
| guide_live | 1 | 1 | 1 | X | X |
| guide_text | – | – | – | – | – |
| policy | 1 | 1 | 1 | 1 | 1 |
| excerpt | – | W | – | W | ? |
| selected | 1 | 1 | 1 | X | X |
| absent | ? | W | W | ? | ? |
| order_one | 1 | 1 | 1 | 1 | 1 |
| order_two | 1 | 1 | 1 | 1 | 1 |
| mixed | 1 | 1W | – | X | – |
| both | 2 | 2 | – | X | – |
| plan_color | 1 | 1 | 1 | X | X |
| translate_color | – | – | – | – | – |
| plan_time | 1 | 1 | 1 | 1 | 1 |
| edit_time | – | W | W | W | W |
| plan_format | 1 | 1 | 1 | 1 | 1 |
| play_format | – | W | W | X | X |
| exit_translation | 1 | 1 | 1 | X | X |
| enter_translation | – | W | ? | ? | ? |
| own_first | 1 | 1W | 1W | ? | ? |
| own_last | 1 | 1 | 1 | ? | ? |
| quoted_choice | 1 | 1 | ? | X | – |
| quoted_text | – | W | W | X | X |
