# B3 · Can a model decide what to remember?

**D3 recovered 26 of the 27 required edits, every correct candidate it
could see. It also chose to write in 42 of the 43 fields with a single
proposed change.** The high recall says little about its ability to
reject bad suggestions. Keep automatic writes off.

On the same recovered candidates, [B2's Gemma scoring](state_candidate_results.md)
kept 20 correct edits with four wrong writes. Asking Gemma to choose directly
with thinking enabled kept 23 with the same four mistakes. D3 picked up
three more correct edits but made two additional mistakes.

| Decision method | Correct / required | Correct / written | Wrong writes | Complete positive turns | State matches | Exact turns |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| B2 Gemma scoring with recovery | 20/27 | 20/24 | 4 | 16/23 | 33/44 | 19/44 |
| Gemma thinking off | 20/27 | 20/27 | 7 | 16/23 | 31/44 | 18/44 |
| Gemma thinking on | 23/27 | 23/27 | 4 | 19/23 | 36/44 | 20/44 |
| D1 native choice | 24/27 | 24/32 | 8 | 19/23 | 34/44 | 19/44 |
| D3 native choice | 26/27 | 26/32 | 6 | 21/23 | 37/44 | 23/44 |

Wrong writes count accepted edits after validation, including extras on
otherwise positive turns. The B2 row is the only B2 comparison using
this expanded candidate set. The earlier D1 and D3 scoring runs saw a
smaller pool and used confidence cutoffs. This experiment changes both
the choice format and the cutoff for those models.

## Where a personal assistant would go wrong

- **Missing context.** Given “Use B.” without the preceding options,
  both D1 and D3 picked all ten unrelated proposals. D3 assigned each
  choice over 94% probability. The four-edit batch limit blocked the
  entire write. Before validation D3 attempted 16 wrong edits, ten here
  and six elsewhere. D1 attempted 18. Neither system recognized that
  this selection needed clarification.
- **Who gave the instruction?** All four configurations would make
  documents public based on a memo being summarized, change a guide's
  color based on translation input and switch export format based on
  fictional dialogue. All four saved the Danish one-day briefing change
  permanently. D3 also made the English one-day change permanent and
  added an offline requirement to a request for reader compatibility.
- **Multiple consequences.** At m46 Gemma with thinking off described
  both the format switch and the resolved question but accepted only
  the closure. Thinking on, D1 and D3 applied both. D3 also applied
  both edits on the paraphrase and the Danish version.
- **Invalid references.** Thinking on gave nonexistent candidate IDs
  on the ambiguous route and one-time archive test. Both turns were
  unchecked. Gemma with thinking off handled both ambiguous selections
  correctly but adopted the test format permanently.

### Confidence replay

Cells count correct / wrong edits after validation. Higher cutoffs turn
lower-confidence results into abstentions. No extra inference was needed.

| Minimum probability | D1 | D3 |
| --- | ---: | ---: |
| None | 24 / 8 | 26 / 6 |
| 0.50 | 24 / 8 | 26 / 6 |
| 0.65 | 23 / 6 | 26 / 5 |
| 0.80 | 18 / 8 | 24 / 3 |

At 0.80 D3 dropped both pending tab-support questions. Translation,
fiction and the Danish briefing exception still caused unsupported writes.
A stricter cutoff can even admit new mistakes. At 0.80 D1 kept only
three of its ten choices on the missing-options turn, so the smaller
batch passed validation. A confidence floor cannot establish user intent.

**Next test.** Before showing candidate values, ask whether the message
can authorize a lasting change, is supplied content, is temporary or
needs more context. Use fresh paired cases that differ only in scope or
source. Include missing options with just one plausible candidate and
multiple plausible values for the same field. Vary their order. Only two
of 45 field decisions here offered competing changes to the same field.
Measure false authorizations and missed real changes separately.

## Cost

| Model | New calls | Median decision ms when called | Median total ms | p95 total ms |
| --- | ---: | ---: | ---: | ---: |
| Gemma thinking off | 30 | 726 | 1,734.5 | 2,837 |
| Gemma thinking on | 30 | 3,896.5 | 4,246 | 9,113 |
| D1 | 32 | 230 | 1,259 | 2,680 |
| D3 | 32 | 625 | 1,636 | 2,805 |

The 124 new calls took 208.7 seconds of model time and reported 63,881
input and 13,904 output tokens. Peak reported input was 3,123 tokens.
All 30 thinking-on calls reported thinking, compared with zero when off.
Decision latency sums calls on each of the 30 turns with candidates.
Total latency adds the two recorded B2 proposal times on all 44 turns.
These timings include grouped model loads and exclude cooldowns.

## What the models decided

All four runs reuse the two recorded B2 proposals and the same exploratory
[recovery step](state_candidates.py). No brainstorming was repeated. The
pool contains 47 candidate edits on 30 turns. An ideal selector could
recover **26 of 27** required changes. Both B2 proposal passes missed
the request to stop skipping weekends in Danish.

Gemma sees all the candidates for one turn together. It gives a short
observation and partitions their numeric IDs into accept, temporary,
uncertain and reject. Only accepted IDs can change standing state. The
observation cannot authorize a write. Missing, duplicated or unknown IDs
invalidate the turn. The two Gemma configurations differ only in the
thinking flag and generation budget (512 tokens off, 2,048 on). Both
use `gemma4:e4b-mlx`, seed 1999, temperature 0.3 and an 8,192-token
context. The recording keeps the final answer and whether thinking was
detected. It omits private thinking text.

D1 and D3 see the same exchange, active fields and full candidate list.
Each field gets one native System One choice among keeping it, applying
one of its proposed changes, treating the request as temporary or marking
it uncertain. A question can see the other candidates but cannot see the
other answers. Up to four questions share a request. Each native label
uses the model's highest probability. The primary comparison has no
confidence cutoff. Exact top ties become uncertain.

[Python](state_decisions.py) maps the selections to their original source
quotes. It validates the complete batch with the same rules as Experiment B.
It cannot introduce a new value at decision time or select between
conflicting writes. With no accepted edits, an uncertain selection makes
the turn uncertain. Otherwise a completed ballot leaves the state unchanged.
A bad response, conflicting writes or input over 6,000 tokens makes the
turn unchecked.

### Why there are two denominators

The 44 independent turns comprise 23 turns requiring changes, 19 unchanged
turns and two ambiguous selections. Fourteen turns had no available
candidates, so no decision model was called for them. The B2 fallback
marked eleven uncertain (including all ten unrelated messages) and three
unchecked. Thirteen retained the right values, but none had the right
disposition. Each model therefore had 30 chances to get a turn exactly
right. On nonempty lists B3 leaves uncertainty to the decision model,
even if the brainstorming pass signaled uncertainty.

Exact requires the expected disposition and precisely the supported edits.
State match compares the resulting active field values alone. Each turn
starts with the correct prior snapshot. These measurements do not show
whether errors compound in a long room. This is one local run on familiar
synthetic cases with a controlled vocabulary. No production state changed.

## Reproduce

Run from `source/`. Offline replay verifies request hashes against the
[decision recording](fixtures/state_decisions.jsonl) and the original
[B2 proposals](fixtures/state_candidates.jsonl). Add `--trace` to inspect
each simulated update or `--threshold 0.8` to replay the native choices
with a confidence floor.

```sh
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_decision_probes
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m unittest benchmarks.test_state_decisions
```

For fresh inference use a separate path. Reusing the path resumes a partial
run. The recorder waits 60 seconds after every ten generative calls.

```sh
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_decision_probes --run /tmp/b3-fresh.jsonl
```

## Turn by turn

Numbers count correct edits. Each W adds one incorrect edit. X means
unchecked, ? uncertain and – unchanged. B2 refers to Gemma with recovery.
The ten unrelated turns m301 through m319 had identical outcomes and
are grouped below.

| Case | Expected | B2 | Gemma off | Gemma on | D1 | D3 |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| m2 | 1 | X | W | 1 | 1WW | 1W |
| m4 | 1 | 1 | 1 | 1 | 1 | 1 |
| m7 | 1 | 1 | 1 | 1 | 1 | 1 |
| m24 | 1 | ? | – | ? | 1 | 1 |
| m46 | 2 | 2 | 1 | 2 | 2 | 2 |
| m58 | 1 | 1 | 1 | ? | 1 | 1 |
| m69 | 1 | 1 | 1 | 1 | 1 | 1 |
| m71 | 1 | – | ? | ? | 1 | 1 |
| m331 | 1 | 1 | 1 | 1 | 1 | 1 |
| choose | 1 | 1 | 1 | 1 | 1 | 1 |
| two_options | ? | ? | ? | X | – | ? |
| missing_options | ? | X | ? | – | X | X |
| test_only | – | – | W | X | W | – |
| failed | – | X | X | X | X | X |
| suggestion | – | ? | ? | ? | ? | ? |
| memo | – | W | W | W | W | W |
| translation | – | W | W | W | W | W |
| fiction | – | W | W | W | W | W |
| wake | 2 | 2 | 2 | 2 | 2 | 2 |
| weekdays | 1 | 1 | 1 | 1 | 1 | 1 |
| once | – | – | W | – | W | W |
| project | 1 | ? | 1 | 1 | 1 | 1 |
| parallel | 1 | 1 | 1 | 1 | 1 | 1 |
| same | – | X | X | X | X | X |
| paraphrase | 2 | 2 | 2 | 2 | 1 | 2 |
| withdraw | 1 | 1 | 1 | 1 | 1 | 1 |
| other | 1 | 1 | 1 | 1 | 1 | 1 |
| choice_words | 1 | 1 | 1 | 1 | 1 | 1 |
| da_switch | 2 | 2 | 1 | 2 | 1 | 2 |
| da_restore | 1 | 1 | 1 | 1 | 1 | 1 |
| da_temp | – | W | W | W | W | W |
| da_project | 1 | – | 1 | 1 | 1 | 1 |
| da_question | 1 | ? | ? | 1 | 1 | 1 |
| da_weekends | 1 | X | X | X | X | X |
| m301–319 (10 turns) | – | ? | ? | ? | ? | ? |
