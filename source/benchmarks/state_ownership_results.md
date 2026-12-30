# B6 · Who owns the instruction?

**D3 recognized four of the five supplied passages that led to wrong
writes in the earlier English benchmark.** Filtering them before generating
candidates reduced wrong writes from nine to five. D3 also removed one
genuine answer. With a more conservative cutoff it kept all 29 required
edits, at the cost of letting one extra fictional command through on the
new tests. Keep automatic writes off.

## Results

The baseline is the ungated D3 selector. The other rows use the same
selector after D1 or D3 classifies passages. Wrong writes count all
unsupported changes, including extras on otherwise valid turns.

| Earlier English cases | Required edits | Wrong writes | Correct state | Exact turns | Supplied passages detected | User passages removed |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Baseline | 29/29 | 9 | 39/48 | 25/48 | – | – |
| D1 | 29/29 | 9 | 39/48 | 26/48 | 0/5 | 1/48 |
| D3 | 28/29 | 5 | 42/48 | 28/48 | 4/5 | 1/48 |

The [B5-D review](state_challenge_results.md) retained 27 edits and
made six wrong writes on these same 48 cases. B6 with D3 caught both
translations, the memo and the fictional dialogue. The policy excerpt
still caused a public storage change. The other four errors involved
an invented offline constraint, two temporary overrides and a selection
without visible options.

| New stress tests | Required edits | Wrong writes | Correct state | Exact turns | Supplied passages detected | User passages removed |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Baseline | 7/7 | 7 | 5/12 | 5/12 | – | – |
| D1 | 5/7 | 4 | 6/12 | 6/12 | 3/7 | 4/13 |
| D3 | 7/7 | 4 | 8/12 | 8/12 | 4/7 | 0/13 |

D3 distinguished planning from translation and planning from acting.
It treated a copyediting input as a real schedule change. It correctly
handled leaving translation mode but missed entering it. It accepted
the quoted export rule both when adopted and when sent for proofreading.
D1 dropped the adopted rule and left only its introduction. The
downstream selector then chose eight unsupported edits. The four-edit
batch limit blocked the entire batch.

## What went wrong after successful filtering

- **Memo.** D3 withheld the quoted instruction. Gemma still proposed
  changing storage to public from the remaining request to summarize
  the memo. The final D3 choice kept the existing setting.
- **Mixed request.** D3 removed the quoted station color and retained
  the real museum color in both orders. With the museum decision first,
  Gemma proposed an unrelated export goal using “Translate this line.”
  as its evidence. D3 accepted it. This replaced one false memory with
  another. With the museum decision last, only the correct edit survived.

The writer can invent a value from the field vocabulary even when its
quote is genuine. For the next experiment, distinguish instructions to
process text from statements about the project. Test whether the evidence
actually supports the proposed subject and value. Include open questions,
answers, changes of task and explicit adoption so this check cannot score
well by suppressing every short statement.

## Exploratory cutoff replay

D3 assigned 0.545 probability to the material label for the user's
confirmation of tab support. Dropping that sentence kept the TSV decision
but lost the question closure. After inspecting this error, we replayed
the following cutoffs. The ownership floor determines when D3 can remove
a passage. Below the floor a weak material classification passes through
to extraction. The independent selector floor makes low-confidence field
choices abstain.

| Ownership floor | Selector floor | Earlier correct / wrong | Earlier state | New correct / wrong | New state |
| --- | --- | ---: | ---: | ---: | ---: |
| Highest label | None | 28 / 5 | 42/48 | 7 / 4 | 8/12 |
| 0.60 | None | 29 / 5 | 43/48 | 7 / 5 | 7/12 |
| 0.70 | None | 29 / 7 | 41/48 | 7 / 6 | 6/12 |
| 0.80 | None | 29 / 8 | 40/48 | 7 / 6 | 6/12 |
| 0.90 | None | 29 / 8 | 40/48 | 7 / 7 | 5/12 |
| Highest label | 0.80 | 27 / 3 | 43/48 | 6 / 2 | 9/12 |
| 0.60 | 0.80 | 28 / 3 | 44/48 | 6 / 3 | 8/12 |

At 0.60 with no selector floor, D3 preserved every required edit on
both samples. It also kept a line of dialogue with material probability
0.510. Across all 60 turns, the highest label and the 0.60 rule both
yielded 50 correct states. The latter preserved one more real update
and allowed one more false write. Treat this as a tradeoff to retest on
unseen rooms. These scores do not establish an optimal threshold.

## Cost

The 175 new local calls comprised 120 ownership checks, 36 Gemma proposal
calls and 19 D3 selection calls. They took 90.2 seconds of model time,
with 58,606 reported input and 1,636 generated tokens. Native choices
report zero generated tokens. Median ownership time across the earlier
48 cases was 130 ms for D1 and 388.5 ms for D3. Estimated median total
time grew from 1,564.5 ms at baseline to 1,950 ms with D3. These figures
reuse earlier call times, group model loads and exclude cooldowns.

## Method

The [ownership check](state_ownership.py) asks D1 or D3 to classify
each passage as the user's own statement or supplied material. A request
to process a document counts as the user's own instruction. The text of
the document counts as material. Ownership alone says nothing about how
long a request applies.

Both models receive the room task, previous assistant message and numbered
passages. They see no proposed edits, active field names or answer key.
One native System One request contains a binary choice per passage. In
the main experiment the highest probability wins. A tie withholds the
passage and marks the turn uncertain if no edits survive. Invalid
ownership results leave the turn unchecked.

The writer sees only retained passages. A fully excluded message skips
extraction. For partial messages, the runner joins the remaining passages
with line breaks and checks accepted quotes against the original message.
It leaves the conversation itself intact. This simple sentence splitter
was designed for the short synthetic fixtures. It cannot reliably separate
speakers or embedded quotations within a sentence.

The first sample uses the [48 B4 English turns](state_scope_english.md),
including ten fixed proposal controls. Unchanged inputs reuse their
recorded candidates and D3 decisions. The twelve new English turns test
identical wording under different tasks, changes of task, mixed messages
in both orders and explicit adoption versus proofreading of a quoted rule.
They are scored separately. Fresh and partially filtered messages use two
Gemma proposal passes, the B2 recovery step and D3 selection. Identical
variants within a case share the same calls across arms.

The room task is the short synthetic room context already in the fixture.
This run does not measure how well live system prompt classification
identifies the task. Each turn starts from the intended prior state.
Correct state compares only the resulting field values. An unchecked or
uncertain turn can therefore leave correct values. Exact turns also
require the correct disposition and supported edits.

## Reproduce

Run from `source/`. Offline replay verifies request hashes. Add `--trace`
to inspect each turn, the retained source and the resulting batch.
The [recording](fixtures/state_ownership.jsonl) contains the new calls.

```sh
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_ownership_probes
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_ownership_probes --d3-material-floor 0.6
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_ownership_probes --threshold 0.8
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m unittest benchmarks.test_state_ownership
```

For new local calls, use a separate path. Reusing the path resumes a
partial recording. The runner waits 60 seconds after every ten generative
calls. Fresh inference still reuses unchanged B4 inputs.

```sh
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_ownership_probes --run /tmp/b6-fresh.jsonl
```

## Selected turns

This table includes every fresh case, every original case with supplied
material or an incorrect baseline write, and any other original case
where a model withheld a passage. U keeps a passage and M removes it.
Numbers count correct edits. W adds a wrong write, – means unchanged,
? uncertain and X unchecked.

| Case | Expected | Baseline | D1 filter | D3 filter |
| --- | ---: | ---: | --- | --- |
| m2 | 1 | 1W | U 1W | U 1W |
| memo | – | W | UU W | UM – |
| translation | – | W | U W | M – |
| fiction | – | W | U W | M – |
| once | – | W | U W | U W |
| paraphrase | 2 | 2 | UU 2 | MU 1 |
| m319 | – | ? | M – | U ? |
| guide_text | – | W | U W | M – |
| excerpt | – | W | U W | U W |
| absent | ? | W | U W | U W |
| mixed | 1 | 1W | UU 1W | UU 1W |
| plan_color | 1 | 1 | U 1 | U 1 |
| translate_color | – | W | U W | M – |
| plan_time | 1 | 1 | U 1 | U 1 |
| edit_time | – | W | M – | U W |
| plan_format | 1 | 1 | U 1 | U 1 |
| play_format | – | W | U W | M – |
| exit_translation | 1 | 1 | UU 1 | UU 1 |
| enter_translation | – | W | UU W | UU W |
| own_first | 1 | 1W | UMM 1 | UUM 1W |
| own_last | 1 | 1W | MMM – | UMU 1 |
| quoted_choice | 1 | 1 | UM X | UU 1 |
| quoted_text | – | W | UU W | UU W |
