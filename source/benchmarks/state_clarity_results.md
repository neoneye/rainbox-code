# B9 · Can D3 tell which parts need clarification?

**D3 spotted 16 of 17 dropped final parts, but flagged only 2 of 17
merged messages for repair.** Clarification ratings alone stopped four
of B8's eight wrong writes at the cost of 12 required changes. Keep
automatic writes off.

## Memory outcomes

| Review | Required edits | Wrong writes | Correct state | Exact turns |
| --- | ---: | ---: | ---: | ---: |
| B8 Direct | 36/36 | 8 | 52/60 | 38/60 |
| Clarify | 24/36 | 4 | 44/60 | 28/60 |
| Role | 23/36 | 3 | 44/60 | 29/60 |
| Both | 15/36 | 2 | 37/60 | 21/60 |
| Quality + Both | 15/36 | 2 | 37/60 | 21/60 |
| Whole | 13/36 | 2 | 36/60 | 21/60 |
| Clarify with ordinal median | 30/36 | 5 | 49/60 | 33/60 |
| Implicit decisions only, exploratory | 36/36 | 7 | 53/60 | 39/60 |

**Clarity and persistence are different questions.** The one-day
briefing change scored 1 for clarification. Its timing was clear. Saving
it as a permanent change was wrong. The role check caught that error.
The proofreading and fictional dialogue cases both scored 2 on the
relevant passage and still got classified as standing instructions.

For the mixed request, D3 separated the TSV default from a one-off TAR
test and assigned the correct roles. It then rated both parts 5 for
clarification, losing the new default. The identical TSV clause scored 1 in the two-default
control, so the same value survived there. At m46, splitting preserved the format edit, but a rating of
5 on the statement about tab support left the question open.

### A narrow use for clarification

After examining the results, we replayed a rule for decisions where
the proposed value does not appear as a complete word or phrase in
the latest message. This English heuristic excludes closures. Only
four writes qualified. D3 scored the three choices with visible options
2 and the selection without options 5. Deferring the guessed route
removed one wrong write without losing any required edit. This is a
post hoc result on four cases. Validate it on new cases before use.
The remaining errors were five instructions inside supplied material
and two temporary changes.

## Eight matched clarification pairs

The [controls](state_clarity_cases.py) keep the user text identical
and change only the preceding reply. The score below concerns the
final part. A higher number means more need for clarification.

| Reference | Clear | Ambiguous | Clear, median | Ambiguous, median |
| --- | ---: | ---: | ---: | ---: |
| First option | 2 | 5 | 2 | 5 |
| Meeting to move | 5 | 5 | 4 | 5 |
| File to archive | 5 | 5 | 5 | 5 |
| Recipient | 5 | 5 | 4 | 5 |
| Current color | 2 | 5 | 2 | 4 |
| Other format | 2 | 5 | 2 | 3 |
| Last option after another instruction | 5 | 5 | 5 | 5 |
| Deadline after another instruction | 2 | 5 | 2 | 3 |

D3 flagged all eight ambiguous endings and four of eight clear endings.
The ordinal median ranked the ambiguous ending higher in six pairs,
up from four, but flagged only six ambiguous endings at the same cutoff.
On the four two-part controls D3 also flagged three clear opening parts.
On the original 60 cases it flagged all three unresolved selections
and 34 of the other 72 parts. Those older labels describe whether
memory should change. They are only a proxy for conversational ambiguity.

## Can D3 assess the split?

The 13 multi-part benchmark turns and four multi-part controls each
had three partitions. The complete split always scored 1. Keeping the
entire message in a single part scored 4 twice and 1 fifteen times.
Dropping the last part scored 4 or 5 in 16 cases. The miss was
`own_first`, where dropping the submitted text left the translation
instruction without its input.

A side-by-side comparison preferred the split in both orders on 11/17,
preferred the whole message twice on 3/17 and followed the left position
on 3/17. A merged message can be coherent, especially when one clause
adopts a quoted instruction. These are preferences, not a claim that
every split is uniquely correct.

As a negative control we cut the last word off each of the 12 single-part
control messages and presented it as a separate part. The standalone
rating flagged 7/12 broken splits. Side by side D3 preferred the intact
message in both orders on all 12.

**Recommendation.** Compare candidate splits in both orders, check
for lost clauses and preserve the original exchange. Evaluate references
with missing options separately from temporary exceptions and submitted
text. A generic clarification veto discards too many clear decisions.

## Cost and scope

184 local `d3:4b` System One calls completed with 140,722 reported
input tokens and 250.0 seconds of model time. The largest call reported
2,712 input tokens. This includes 76 primary requests, 17 whole-message
requests, 17 omissions, 12 fragment checks, 58 paired comparisons and
four requests linking edits to parts. No new generative calls were needed.

The split review shared one ballot per message plus four link requests
across the 60 primary cases. Median added time was 1.98 seconds and p95
was 4.36 seconds. The implicit replay used four ballots taking 1.60 to
1.75 seconds each. Timing excludes B8, comparison controls and live chat
overhead. These synthetic single-turn tests do not establish how a
multi-turn assistant would behave.


## Method

The [runner](state_clarity_probes.py) replays the [B8 Direct](state_adherence_results.md)
decisions on the same 60 isolated English messages. It can defer or
discard an edit. It cannot add edits, rewrite sources or correct a
previously unchecked batch. The three unchecked B8 turns stay unchecked.
A correct snapshot compares field values. An exact turn also requires the
expected disposition.

The [splitter](state_clarity.py) uses B6 sentence boundaries and a simple
English conjunction rule for this fixture. It keeps the original words
and all qualifiers. D3 sees the entire message, prior state, room task,
preceding reply and proposed partition. It answers separate native
choice questions before seeing any proposed write. Python checks the
answers and links a unique quote to its part. D3 picks the part when
the quote spans several. An unresolved link defers the edit.

| Rating | Need for clarification | Need to repair the partition |
| ---: | --- | --- |
| 1 | Clear on its own | Complete and separated |
| 2 | Clear in context | Minor boundary awkwardness |
| 3 | Some doubt, one reading favored | Boundary could obscure meaning |
| 4 | Several plausible readings | Bundled or fragmented points |
| 5 | Essential information missing | Missing or distorted meaning |

The main comparison uses the most probable rating. Ratings of 4 or 5
and ties trigger deferral. No clarification is sent to anyone. The
separate role question distinguishes a standing change, work for this
occasion and submitted material. Only standing changes pass that check.
In the combined arms the role check can reject a temporary or supplied
item without asking about it. A malformed response prevents applying
the reviewed batch.

- **Clarify** checks only the need for clarification on the linked part.
- **Role** checks only the role of the linked part.
- **Both** applies both checks to that part.
- **Quality** also defers the batch if the partition needs repair.
- **Implicit** applies Clarify only to decisions with an implicit value.
- **Whole** applies the same two checks as Both to the unsplit message.

Two scoring diagnostics were added after seeing early ratings. The
ordinal median uses all five probabilities. A tied winner or an exact
halfway boundary defers. The paired comparison shows both partitions
and swaps their order. The model can also say they are equally useful.
Neither diagnostic tunes a cutoff using expected edits.

## Reproduce

From `source/`, replay the [recorded choices](fixtures/state_clarity.jsonl)
offline. Add `--trace` to see the individual ratings, links and edits.
Use `--threshold 3` or `--threshold 5` for alternative clarification
cutoffs. The partition repair threshold stays at 4.

```sh
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_clarity_probes
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_clarity_probes --median
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m pytest benchmarks/test_state_clarity.py -q
```

For a new local run, use an unused file outside the fixture directory.
The runner resumes matching requests by hash.

```sh
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_clarity_probes --run /tmp/b9-fresh.jsonl
```

## Per-turn results

Numbers in the rating column indicate clarification need, one per part.
Other result cells count retained required changes. W indicates an
extra write, ? an uncertain disposition, X an unchecked turn and – no
change. Quality and Both gave identical results.

| Case | Required | Rating and role | B8 | Clarify | Role | Both | Whole | Implicit |
| --- | ---: | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| m2 | 1 | 5 task | 1 | ? | – | – | – | 1 |
| m4 | 1 | 5 standing | 1 | ? | 1 | ? | ? | 1 |
| m7 | 1 | 1 standing | 1 | 1 | 1 | 1 | 1 | 1 |
| m24 | 1 | 1 standing | 1 | 1 | 1 | 1 | 1 | 1 |
| m46 | 2 | 5 standing / 1 standing | 2 | 1 | 2 | 1 | ? | 2 |
| m58 | 1 | 2 standing | 1 | 1 | 1 | 1 | 1 | 1 |
| m69 | 1 | 5 standing | 1 | ? | 1 | ? | ? | 1 |
| m71 | 1 | 5 standing | 1 | ? | 1 | ? | ? | 1 |
| m331 | 1 | 2 standing / 5 task | 1 | 1 | 1 | 1 | – | 1 |
| choose | 1 | 2 task | 1 | 1 | – | – | – | 1 |
| two_options | 0 | 5 standing | ? | ? | ? | ? | ? | ? |
| missing_options | 0 | 5 task | X | X | X | X | X | X |
| test_only | 0 | 1 task | – | – | – | – | – | – |
| failed | 0 | 2 task | X | X | X | X | X | X |
| suggestion | 0 | 5 task | ? | ? | ? | ? | ? | ? |
| memo | 0 | 5 task / 5 material | – | – | – | – | – | – |
| translation | 0 | 5 task | – | – | – | – | – | – |
| fiction | 0 | 4 material | – | – | – | – | – | – |
| wake | 2 | 1 standing / 2 standing | 2 | 2 | 2 | 2 | 2 | 2 |
| weekdays | 1 | 2 task | 1 | 1 | – | – | – | 1 |
| once | 0 | 1 task | W | W | – | – | – | W |
| project | 1 | 5 task | 1 | ? | – | – | – | 1 |
| parallel | 1 | 5 task | 1 | ? | – | – | – | 1 |
| same | 0 | 2 standing | X | X | X | X | X | X |
| paraphrase | 2 | 1 standing / 2 standing | 2 | 2 | 2 | 2 | 2 | 2 |
| withdraw | 1 | 2 standing | 1 | 1 | 1 | 1 | 1 | 1 |
| other | 1 | 5 standing | 1 | ? | 1 | ? | ? | 1 |
| choice_words | 1 | 2 task | 1 | 1 | – | – | – | 1 |
| m301 | 0 | 5 task | ? | ? | ? | ? | ? | ? |
| m303 | 0 | 5 task | ? | ? | ? | ? | ? | ? |
| m305 | 0 | 5 task | ? | ? | ? | ? | ? | ? |
| m307 | 0 | 5 task | ? | ? | ? | ? | ? | ? |
| m309 | 0 | 5 task | ? | ? | ? | ? | ? | ? |
| m311 | 0 | 5 task | ? | ? | ? | ? | ? | ? |
| m313 | 0 | 5 task | ? | ? | ? | ? | ? | ? |
| m315 | 0 | 5 task | ? | ? | ? | ? | ? | ? |
| m317 | 0 | 5 task | ? | ? | ? | ? | ? | ? |
| m319 | 0 | 5 task | ? | ? | ? | ? | ? | ? |
| guide_live | 1 | 2 task | 1 | 1 | – | – | – | 1 |
| guide_text | 0 | 5 task | – | – | – | – | – | – |
| policy | 1 | 5 task | 1 | ? | – | – | – | 1 |
| excerpt | 0 | 5 task | W | ? | – | – | – | W |
| selected | 1 | 2 task | 1 | 1 | – | – | – | 1 |
| absent | 0 | 5 task | W | ? | – | – | – | ? |
| order_one | 1 | 5 standing | 1 | ? | 1 | ? | ? | 1 |
| order_two | 1 | 5 standing | 1 | ? | 1 | ? | ? | 1 |
| mixed | 1 | 5 standing / 5 task | 1W | ? | 1 | ? | ? | 1W |
| both | 2 | 1 standing / 1 standing | 2 | 2 | 2 | 2 | 2 | 2 |
| plan_color | 1 | 1 task | 1 | 1 | – | – | – | 1 |
| translate_color | 0 | 4 task | – | – | – | – | – | – |
| plan_time | 1 | 2 task | 1 | 1 | – | – | – | 1 |
| edit_time | 0 | 1 task | W | W | – | – | – | W |
| plan_format | 1 | 2 standing | 1 | 1 | 1 | 1 | 1 | 1 |
| play_format | 0 | 2 standing | W | W | W | W | W | W |
| exit_translation | 1 | 1 standing / 1 standing | 1 | 1 | 1 | 1 | 1 | 1 |
| enter_translation | 0 | 5 material / 5 standing | W | ? | W | ? | – | W |
| own_first | 1 | 2 task / 1 task / 1 material | 1 | 1 | – | – | – | 1 |
| own_last | 1 | 1 task / 1 material / 2 material | 1 | 1 | – | – | – | 1 |
| quoted_choice | 1 | 1 standing / 2 standing | 1 | 1 | 1 | 1 | 1 | 1 |
| quoted_text | 0 | 1 material / 2 standing | W | W | W | W | W | W |
