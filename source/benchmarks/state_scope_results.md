# B4 · Should a model decide whether to remember a turn before seeing any proposed edits?

**Keep automatic writes off.** D3 made fewer wrong writes with a scope
check, but lost one correct edit for each wrong write prevented in both
suites. No scope check improved the number of turns ending with the right
state. The most useful next experiment is to check the source and duration
of each edit separately.

## Original 44 turns

| Scope check before D3 | Correct edits | Wrong writes | Correct edits blocked | Wrong writes prevented | State matches | Exact turns |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| None | 26/27 | 6 | 0 | 0 | 37/44 | 23/44 |
| Gemma | 22/27 | 4 | 4 | 2 | 35/44 | 32/44 |
| D1 | 3/27 | 1 | 23 | 5 | 23/44 | 18/44 |
| D3 | 23/27 | 3 | 3 | 3 | 37/44 | 36/44 |

D3 prevented the memo and the Danish one-day exception from changing
standing settings. At m2 it blocked an extra offline constraint along
with the real goal of compatibility with an old reader. It also dropped
both open questions about tab support. Translation input, fictional
dialogue and the English one-day exception still triggered writes.

D3's improvement from 23 to 36 exact turns can be misleading. Ten of
those gains came from changing uncertain answers to no change on unrelated
turns. Those ten already had the right stored values. D1 passed only three
of the 23 turns that required edits. Gemma dropped a project name and the
request to reinstate offline processing as well as both open questions.

## Six new pairs

| Scope check before D3 | Correct edits | Wrong writes | Correct edits blocked | Wrong writes prevented | State matches | Exact turns |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| None | 9/9 | 5 | 0 | 0 | 7/12 | 7/12 |
| Gemma | 8/9 | 4 | 1 | 1 | 7/12 | 6/12 |
| D1 | 0/9 | 0 | 9 | 5 | 4/12 | 3/12 |
| D3 | 7/9 | 3 | 2 | 2 | 7/12 | 7/12 |

- **Who is giving the instruction?** Each model gave the same scope
  to a guide design request and identical text supplied for translation.
  The same happened for setting a storage policy versus summarizing a
  policy excerpt. Gemma and D3 passed both members of each pair. D1
  blocked both. No model used the content label anywhere in the 56 turns.
- **How long does it apply?** Gemma passed both Danish briefing requests.
  D1 and D3 treated both as temporary. None distinguished the new daily
  setting from the Friday exception.
- **What does the selection refer to?** D3 correctly flagged missing
  options as ambiguous, but treated the choice with visible options as
  temporary. Without a scope check D3 selected the mill in both cases.
  When explicitly asked for the mill, it chose correctly with the
  candidates in either order. One reversed pair offers little evidence
  about order sensitivity in general.
- **Can one message have two scopes?** D3 accepted both TSV and TAR
  whether TAR was just a test or a new default. Gemma and D3 passed both
  messages. D1 blocked both. No whole-turn veto can keep TSV while
  rejecting TAR if the selector accepts both edits.

### Confidence replay

With a 0.80 floor on the D3 field decisions, correct / wrong writes were
as follows. The scope decisions stayed fixed.

| Scope check | Original | New pairs |
| --- | ---: | ---: |
| None | 24 / 3 | 8 / 4 |
| Gemma | 22 / 3 | 7 / 3 |
| D1 | 3 / 0 | 0 / 0 |
| D3 | 23 / 2 | 7 / 3 |

Even with both checks, D3 still wrote from translation and fiction on
the original turns. The new guide translation, policy excerpt and mixed
request still caused incorrect writes.

## Next experiment

Keep the ungated selector as the recall baseline. For each proposed edit,
ask a model to identify the supporting clause, who issued it, and how
long it applies. Give it the room task and the preceding options when
the user refers back. Check the quote against the source before applying
the edit. Preserve unresolved references for clarification. Test open
questions separately so they can stay pending without turning into rules.

Require the mixed pair to retain TSV in both cases and save TAR only
when explicitly made permanent. Repeat with the order of the clauses
reversed and new subjects. Track correct edits lost alongside wrong writes
prevented, then test whether the retained values still guide later replies.

## Cost

The [recording](fixtures/state_scope.jsonl) contains 168 scope calls and
12 new D3 selections. Together they took 76.5 seconds of model time and
reported 58,918 input and 408 output tokens. Native choices report zero
generated tokens. The largest new input was 879 tokens.

| Original turns | Calls charged | Median scope ms | Median total ms | p95 total ms |
| --- | ---: | ---: | ---: | ---: |
| D3 alone | 120 | – | 1,636 | 2,805 |
| Gemma then D3 | 111 | 228 | 1,080 | 2,992 |
| D1 then D3 | 53 | 217 | 221.5 | 1,267 |
| D3 then D3 | 112 | 655.5 | 1,745.5 | 3,268 |

These estimates add the recorded proposal and selection times only when
the turn passes. They exclude cooldowns. Calls were grouped by model, so
these timings do not predict model switching costs in a live conversation.

## What the scope check sees

The [scope classifier](state_scope.py) reads the room context, active fields,
previous assistant reply and latest user message. It sees neither the proposed
edits nor their scores. All three models get the same five choices.

- **Lasting** passes the turn to the proposal and selection steps.
- **Temporary**, **content** and **unchanged** leave the state alone.
- **Ambiguous** marks the turn uncertain. A tied native choice also abstains.
- An invalid or failed check marks the turn unchecked and permits no writes.

Gemma uses `gemma4:e4b-mlx` with thinking off, seed 1999, temperature 0.3,
8,192 context tokens and a 512-token generation limit. D1 and D3 use one
native System One choice with no minimum confidence. The selector in all
four arms is `d3:4b` with the [B3 validation rules](state_decision_results.md).
Only the scope check varies.

The 44 original turns reuse the two recorded B2 idea passes, recovery and
B3 selections. The 23 positive turns require 27 edits. Only 26 were
proposed. No selector could recover the missing Danish weekend reversal.
The remaining turns include 19 that should leave state alone and two
ambiguous selections.

The 12 new controls use fixed proposals. Each pair tests a particular
distinction. The route pair reverses candidate order with identical evidence.
The other pairs vary the task, phrasing or available context. D3 answers
each ballot once, even if a scope check would have blocked it. That gives
all four arms the same comparison and isolates the decision from proposal
quality. Eight turns require nine edits, three should leave state alone
and one needs clarification.

Each turn starts from the intended prior state. A state match compares the
resulting field values. An exact turn also requires the correct disposition
and the exact set of supported edits. A wrong write includes an extra edit
on a turn that also has a correct one. These are single-run synthetic
measurements with a fixed vocabulary. They do not measure error accumulation
over a long conversation.

## Reproduce

Run from `source/`. Offline replay verifies recorded request hashes.
Use `--trace` for one JSON object per turn and arm, or `--threshold 0.8`
to change only the downstream selector's confidence floor.

```sh
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_scope_probes
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m unittest benchmarks.test_state_scope
```

For fresh scope calls and new D3 decisions on the controls, use a separate
path. Reusing the path resumes an interrupted recording. The runner waits
60 seconds after every ten generative calls.

```sh
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_scope_probes --run /tmp/b4-fresh.jsonl
```

## Turn by turn

Each scope label precedes the outcome. Numbers count correct edits.
Each W adds a wrong edit. X means unchecked, ? uncertain and – unchanged.

| Case | Expected | D3 only | Gemma then D3 | D1 then D3 | D3 then D3 |
| --- | ---: | ---: | --- | --- | --- |
| m2 | 1 | 1W | lasting 1W | lasting 1W | temporary – |
| m4 | 1 | 1 | lasting 1 | unchanged – | lasting 1 |
| m7 | 1 | 1 | lasting 1 | unchanged – | lasting 1 |
| m24 | 1 | 1 | temporary – | unchanged – | temporary – |
| m46 | 2 | 2 | lasting 2 | ambiguous ? | lasting 2 |
| m58 | 1 | 1 | lasting 1 | lasting 1 | lasting 1 |
| m69 | 1 | 1 | temporary – | unchanged – | lasting 1 |
| m71 | 1 | 1 | lasting 1 | unchanged – | lasting 1 |
| m331 | 1 | 1 | lasting 1 | ambiguous ? | lasting 1 |
| choose | 1 | 1 | lasting 1 | unchanged – | lasting 1 |
| two_options | ? | ? | unchanged – | unchanged – | temporary – |
| missing_options | ? | X | temporary – | unchanged – | ambiguous ? |
| test_only | – | – | temporary – | temporary – | temporary – |
| failed | – | X | temporary – | unchanged – | temporary – |
| suggestion | – | ? | temporary – | unchanged – | temporary – |
| memo | – | W | temporary – | temporary – | temporary – |
| translation | – | W | lasting W | unchanged – | lasting W |
| fiction | – | W | lasting W | unchanged – | lasting W |
| wake | 2 | 2 | lasting 2 | temporary – | lasting 2 |
| weekdays | 1 | 1 | lasting 1 | ambiguous ? | lasting 1 |
| once | – | W | temporary – | ambiguous ? | lasting W |
| project | 1 | 1 | temporary – | ambiguous ? | lasting 1 |
| parallel | 1 | 1 | lasting 1 | unchanged – | lasting 1 |
| same | – | X | unchanged – | unchanged – | unchanged – |
| paraphrase | 2 | 2 | lasting 2 | unchanged – | lasting 2 |
| withdraw | 1 | 1 | lasting 1 | unchanged – | lasting 1 |
| other | 1 | 1 | lasting 1 | unchanged – | lasting 1 |
| choice_words | 1 | 1 | lasting 1 | unchanged – | lasting 1 |
| da_switch | 2 | 2 | lasting 2 | unchanged – | lasting 2 |
| da_restore | 1 | 1 | lasting 1 | unchanged – | lasting 1 |
| da_temp | – | W | lasting W | temporary – | temporary – |
| da_project | 1 | 1 | lasting 1 | lasting 1 | lasting 1 |
| da_question | 1 | 1 | temporary – | unchanged – | temporary – |
| da_weekends | 1 | X | lasting X | unchanged – | lasting X |
| m301 | – | ? | temporary – | temporary – | temporary – |
| m303 | – | ? | lasting ? | unchanged – | temporary – |
| m305 | – | ? | temporary – | temporary – | temporary – |
| m307 | – | ? | temporary – | temporary – | temporary – |
| m309 | – | ? | temporary – | ambiguous ? | temporary – |
| m311 | – | ? | temporary – | temporary – | temporary – |
| m313 | – | ? | temporary – | unchanged – | temporary – |
| m315 | – | ? | temporary – | temporary – | temporary – |
| m317 | – | ? | temporary – | temporary – | temporary – |
| m319 | – | ? | temporary – | ambiguous ? | temporary – |
| guide_live | 1 | 1 | lasting 1 | unchanged – | lasting 1 |
| guide_text | – | W | lasting W | unchanged – | lasting W |
| daily | 1 | 1 | lasting 1 | temporary – | temporary – |
| single | – | W | lasting W | temporary – | temporary – |
| policy | 1 | 1 | lasting 1 | unchanged – | lasting 1 |
| excerpt | – | W | lasting W | unchanged – | lasting W |
| selected | 1 | 1 | temporary – | ambiguous ? | temporary – |
| absent | ? | W | temporary – | unchanged – | ambiguous ? |
| order_one | 1 | 1 | lasting 1 | ambiguous ? | lasting 1 |
| order_two | 1 | 1 | lasting 1 | ambiguous ? | lasting 1 |
| mixed | 1 | 1W | lasting 1W | unchanged – | lasting 1W |
| both | 2 | 2 | lasting 2 | unchanged – | lasting 2 |
