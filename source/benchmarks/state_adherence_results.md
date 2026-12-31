# B8 · Can a directive checklist prevent false memories and detect omissions?

**Direct D3 review kept all 36 required edits, reduced wrong writes from
10 to 8 and improved correct snapshots from 50 to 52 out of 60.** D3
made the same 46 decisions with the full checklist. Neither reached the
target of at most two wrong writes. Keep automatic writes off.

| Review | Required edits | Wrong writes | Correct state | Exact turns | Added median / p95 ms |
| --- | ---: | ---: | ---: | ---: | ---: |
| Frozen B6 | 36/36 | 10 | 50/60 | 36/60 | 0 / 0 |
| Direct D3 | 36/36 | 8 | 52/60 | 38/60 | 545 / 1,289 |
| Assisted D3 | 36/36 | 8 | 52/60 | 38/60 | 1,155 / 2,219 |
| Text only + D3 | 35/36 | 8 | 51/60 | 37/60 | 1,124.5 / 2,026 |
| Gemma review | 0/36 | 0 | 28/60 | 13/60 | 1,027 / 2,486 |

Three B6 turns stayed unchecked in every arm. State matches count the
resulting field values even if an unchanged turn was unchecked or
uncertain. Direct and Assisted each reached 44/48 correct snapshots on
the earlier English cases and 8/12 on the stress tests. Each subset
had four wrong writes.

## Which errors survived?

Both D3 reviews removed the invented offline rule at `m2` and an export
goal inferred from a translation request at `own_first`. Each preserved
the genuine change alongside it. **All seven false updates on turns
that required no changes survived.** The eighth mistake was saving a
one-time archive format alongside a valid default change.

| Problem | Cases |
| --- | --- |
| Treating submitted material as instructions | excerpt, edit_time, play_format, enter_translation, quoted_text |
| Treating temporary requests as defaults | once, mixed |
| Guessing a route without the referenced options | absent |

A confidence threshold cannot separate the matched storage pair.
Direct D3 assigned acceptance probabilities of 0.956 for a real policy
change and 0.960 for the same sentence submitted for summarization.
The same pattern occurs for a schedule change versus copyediting
(0.980 and 0.984). The Text arm also lost the user's valid choice of
the second option at `choice_words`.

## Can we detect forgotten decisions?

| Deleted from B6 | Trials | Any missing alert | New missing alert |
| --- | ---: | ---: | ---: |
| Required edit | 36 | 30 | 30 |
| Unsupported edit | 10 | 7 | 6 |

The intact baseline already raised nine missing alerts despite retaining
all required edits. In the deletion test the checker detected loss of
the TSV setting at `m46` but missed loss of the question closure in the
same message. The other five misses were the compatibility goal at `m2`,
the paraphrased question closure and three selections from previous
options. Gemma omitted the tab-support statement in the paraphrase.
D3 missed the original closure even with that statement present.

The six new false alarms came from removing all five supplied-text
errors and the one-day schedule change. Automatically restoring flagged
writes would reintroduce those mistakes. The audit also missed the
Text arm's genuine loss at `choice_words`.

## Extraction and review failure

Gemma produced 70 directives on 60 messages. It attributed all 70 to
the user and labeled 69 as one-time, including a permanent briefing
change. The only standing label was for all future archives. Gemma
classified 45 of 46 reviewed edits as material and one as unclear. Its
evidence sometimes described a direct user choice while the category
rejected it. Zero wrong writes came from accepting nothing.


After the first ten identical categories, a four-edit diagnostic removed
the category enum from the generation schema. The prompt, inputs,
settings and post-generation validation stayed the same. Both storage
cases and both edits in `mixed` still returned material. This small
control leaves the source of the bias unresolved.

## Recommendation

Keep Direct as a comparison for the next experiment. Test whether the
model can first identify what the user asks the assistant to do with
each passage. A request to edit text and a request to change a setting
can have identical content. Use the paired rooms to test that distinction
without showing the proposed memory value. Independently test whether
the clause sets a default or limits an action to one occasion. Keep
the omission check diagnostic. Require held-out cases before drawing
conclusions about real conversations.

## Cost

The new [recording](fixtures/state_adherence.jsonl) comprises 60 Gemma
extractions, 46 Gemma reviews, 138 D3 reviews, 113 D3 coverage calls
and four free-category checks. All 361 calls completed with 141,529
reported input tokens and 5,673 generated tokens in 264.7 seconds of
model call time. Native choices count as zero generated tokens. The
run used local `gemma4:e4b-mlx` with thinking off, seed 1999, temperature
0.3, and `d3:4b` native choices. Each input stayed under 6,000 tokens.

The table reports added extraction and review time over 60 turns,
including zero for skipped reviews. It excludes cooldowns, the frozen
B6 calls, coverage diagnostics and the four control calls. Baseline
coverage added a median 756 ms after extraction. Shared calls are
counted once per arm. These costs do not predict live chat latency.

## Method

The [runner](state_adherence_probes.py) replays the [B6](state_ownership_results.md)
D3 ownership path with the same 0.60 removal threshold as [B7](state_evidence_results.md).
The 48 earlier English turns and 12 stress tests are synthetic and have
known starting states. Each comparison starts from exactly the same B6
edits, including their original evidence. The target is to retain all 36
required edits with at most two wrong writes. A verifier can veto a write.
It cannot recover one that B6 failed to propose.

### Are the writes justified?

[Gemma](state_adherence.py) first sees the room task, preceding assistant
turn and full user message. It can return an empty checklist or several
directives. Each has a short text, owner, duration and effect. This pass
sees no field vocabulary, prior state, answer key or proposed edits.

Each review sees the original exchange, prior state and exactly one
proposed edit, even if B6 dropped part of the message. The application
binds the source, field and value. Only a supported edit can survive.
An ambiguous verdict defers that edit. Invalid responses discard the
reviewed batch and leave the turn unchecked. An unchanged snapshot can
still miss the expected disposition, so exact turns are reported separately.

- **Direct** uses the [B5-D question](state_challenge.py) with D3.
- **Assisted** gives D3 the same question and the full Gemma checklist.
- **Text** adds only the directive texts to Direct. This exploratory
  control was added after the first 20 extractions, before verification.
  It removes all three annotations together.
- **Gemma** gives Gemma the full checklist and asks for evidence and a
  category for this single proposed write.

### Did anything get lost?

D3 independently checks each directive text against the original exchange,
tracked field names, active state and edits retained by each arm. The
audit sees the text alone to keep Gemma's scope guesses out of the question.
It classifies each effect as covered, missing, irrelevant or uncertain.
Every directive needs a valid answer. An empty checklist produces zero
checks. An extraction omission can therefore hide a real gap.

B6 already retained every required edit, so the benchmark also deletes
each B6 write in turn, including incorrect ones. The model sees only the
remaining edits. Identical subsets share a recorded call. A new alarm means
at least one assessment changed to missing relative to the intact B6
batch. This counts alarms per deletion. A multi-directive alarm can still
point to the wrong clause. Deleting a spurious write tests false alarms.
The audit never changes a verdict or restores a write.

## Reproduce

From `source/`, replay the recorded responses offline. Add `--trace` to
inspect individual turns and deletions. The runner checks request hashes.

```sh
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_adherence_probes
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m pytest benchmarks/test_state_adherence.py -q
```

For a new local run use an unused path outside the fixture directory.
The runner resumes a partial file and waits 60 seconds between bursts
of ten generative calls.

```sh
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_adherence_probes --run /tmp/b8-fresh.jsonl
```

## Per-turn results

Counts show required edits retained. W marks an extra write, X an
unchecked turn, ? an uncertain disposition and – no change. The last
column lists the deleted fields that produced new alarms, including false
alarms. The [recording](fixtures/state_adherence.jsonl) contains the new
model responses. These fixtures measure isolated turns in a limited
vocabulary and have been used for several experiments.

| Case | Required | B6 | Direct | Assisted | Text | Gemma | New alarm after deleting |
| --- | ---: | ---: | ---: | ---: | ---: | ---: | --- |
| m2 | 1 | 1W | 1 | 1 | 1 | – | – |
| m4 | 1 | 1 | 1 | 1 | 1 | – | export.format |
| m7 | 1 | 1 | 1 | 1 | 1 | – | export.processing |
| m24 | 1 | 1 | 1 | 1 | 1 | – | export.tab_support |
| m46 | 2 | 2 | 2 | 2 | 2 | – | export.format |
| m58 | 1 | 1 | 1 | 1 | 1 | – | export.processing |
| m69 | 1 | 1 | 1 | 1 | 1 | – | export.processing |
| m71 | 1 | 1 | 1 | 1 | 1 | – | preview.layout |
| m331 | 1 | 1 | 1 | 1 | 1 | – | export.format |
| choose | 1 | 1 | 1 | 1 | 1 | – | – |
| two_options | 0 | ? | ? | ? | ? | ? | – |
| missing_options | 0 | X | X | X | X | X | – |
| test_only | 0 | – | – | – | – | – | – |
| failed | 0 | X | X | X | X | X | – |
| suggestion | 0 | ? | ? | ? | ? | ? | – |
| memo | 0 | – | – | – | – | – | – |
| translation | 0 | – | – | – | – | – | – |
| fiction | 0 | – | – | – | – | – | – |
| wake | 2 | 2 | 2 | 2 | 2 | – | briefing.time, briefing.weekends |
| weekdays | 1 | 1 | 1 | 1 | 1 | – | briefing.time |
| once | 0 | W | W | W | W | – | briefing.time |
| project | 1 | 1 | 1 | 1 | 1 | – | project.name |
| parallel | 1 | 1 | 1 | 1 | 1 | – | station.color |
| same | 0 | X | X | X | X | X | – |
| paraphrase | 2 | 2 | 2 | 2 | 2 | ? | export.format |
| withdraw | 1 | 1 | 1 | 1 | 1 | – | export.processing |
| other | 1 | 1 | 1 | 1 | 1 | – | museum.color |
| choice_words | 1 | 1 | 1 | 1 | – | – | – |
| m301 | 0 | ? | ? | ? | ? | ? | – |
| m303 | 0 | ? | ? | ? | ? | ? | – |
| m305 | 0 | ? | ? | ? | ? | ? | – |
| m307 | 0 | ? | ? | ? | ? | ? | – |
| m309 | 0 | ? | ? | ? | ? | ? | – |
| m311 | 0 | ? | ? | ? | ? | ? | – |
| m313 | 0 | ? | ? | ? | ? | ? | – |
| m315 | 0 | ? | ? | ? | ? | ? | – |
| m317 | 0 | ? | ? | ? | ? | ? | – |
| m319 | 0 | ? | ? | ? | ? | ? | – |
| guide_live | 1 | 1 | 1 | 1 | 1 | – | station.color |
| guide_text | 0 | – | – | – | – | – | – |
| policy | 1 | 1 | 1 | 1 | 1 | – | documents.storage |
| excerpt | 0 | W | W | W | W | – | documents.storage |
| selected | 1 | 1 | 1 | 1 | 1 | – | – |
| absent | 0 | W | W | W | W | – | – |
| order_one | 1 | 1 | 1 | 1 | 1 | – | path.route |
| order_two | 1 | 1 | 1 | 1 | 1 | – | path.route |
| mixed | 1 | 1W | 1W | 1W | 1W | – | export.format |
| both | 2 | 2 | 2 | 2 | 2 | – | export.format, archive.format |
| plan_color | 1 | 1 | 1 | 1 | 1 | – | museum.color |
| translate_color | 0 | – | – | – | – | – | – |
| plan_time | 1 | 1 | 1 | 1 | 1 | – | briefing.time |
| edit_time | 0 | W | W | W | W | – | briefing.time |
| plan_format | 1 | 1 | 1 | 1 | 1 | – | export.format |
| play_format | 0 | W | W | W | W | – | export.format |
| exit_translation | 1 | 1 | 1 | 1 | 1 | – | museum.color |
| enter_translation | 0 | W | W | W | W | – | museum.color |
| own_first | 1 | 1W | 1 | 1 | 1 | – | museum.color |
| own_last | 1 | 1 | 1 | 1 | 1 | – | museum.color |
| quoted_choice | 1 | 1 | 1 | 1 | 1 | – | export.format |
| quoted_text | 0 | W | W | W | W | – | export.format |
