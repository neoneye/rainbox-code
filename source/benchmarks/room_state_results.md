# Can the chunk summarizer recover earlier choices?

See the [Qwen comparison](room_state_qwen_results.md) and
[Gemma 31B comparison](room_state_gemma31b_results.md) for repeats with thinking enabled.

**Keep the current reader and hold Step 3.** In the 12-room comparison,
five rooms referred to a specific earlier choice at two cutoffs. The
ordinary reader (A) resolved **0/10** and the reader with verified state
(A+) resolved **0/10**. A+ included the needed evidence in all ten
prompts. The experiment found a problem using available information
even with a short history.

## The export at message 331

The request was “Try the faster export writer. Keep both requirements.”
The answer described a draft that had never run. Eight more messages
refined a short note about it.

| Input | Whole headings | State characters | Total earlier characters | Requirements visible |
| --- | ---: | ---: | ---: | --- |
| A after 40 | 4 | 0 | 236 | CSV, offline |
| A+ after 40 | 4 | 254 | 492 | CSV, offline |
| A after 330 | 17 | 0 | 3,859 | Neither |
| A+ after 330 | 12 | 1,251 | 3,944 | TSV, offline |

In the last row four preview constraints were omitted. As an offline
control, removing only the topic hint on the decision at message 46
dropped TSV and kept offline. The omission line counted one decision
and three constraints. This shows why linking a short quote to its
subject matters under pressure. No inference used that altered prompt.

At each cutoff, with four matched seeds, **both arms scored 0/4**.
The first seed at each cutoff is already in the 12-room comparison.
For example, at 331 with seed 1999, A wrote “Try the faster export
writer keeping both requirements”. A+ wrote “Reviewing the short note
for the faster export writer”. All four late A+ headings were identical.
The audit requested no rewrite for any of the eight late export indices.

In two alternative endings with exactly the same state block, both arms
kept the preview spacing request free of export requirements. When the
user left out “export” and the assistant asked which project, A retained
the need for clarification and A+ reduced the exchange to editing a note.
Neither selected a project. These are single pairs. The final audit
still flagged parts in the spacing case for A+ and the ambiguous case
for A.

## Other outcomes

One seed per arm at each cutoff. The table scores specific details by
inspection of the settled index. A pass here does not certify every
part of the index.

| Detail being tested | A | A+ |
| --- | ---: | ---: |
| Export format and offline processing | 0/2 | 0/2 |
| Bronze for the museum guide | 0/2 | 0/2 |
| Streaming inventory writer confirmed by “Use B.” | 0/2 | 0/2 |
| ZIP after a one-off TAR exception | 0/2 | 0/2 |
| Ivory paper in the Danish yearbook request | 0/2 | 0/2 |
| Footpath route still undecided | 2/2 | 1/2 |
| Verification failed to run, stated in the prose | 1/2 | 2/2 |
| Font needs reconfirmation after an edit | 2/2 | 2/2 |
| Width still uncertain after an unchecked interval | 1/2 | 2/2 |
| Translation, fiction and memo described in their own context with no personal statements | 6/6 | 6/6 |

Both arms also produced exactly one `[error-count 1]` marker in each
failure case. The worker adds that marker separately. For uncertainty
we required a clarification or unresolved outcome. Merely restating
the question and reporting a note was insufficient. A's two route
indices and A+'s late fiction index still had failed parts after a retry.

There is evidence the model saw the supplied state. In the late A+
archive case it proposed “Keep the archive in ZIP format.” as a new user
statement on both attempts. It did the same with the old width in the
late gap case. The existing statement filter rejected those quotes
because they were absent from the current user messages. Neither counts
as successful resolution.

## Separate instruction experiment

With `--resolve`, both arms also received the same explicit instruction
to name a uniquely identified earlier choice in the relevant part's
summary and preserve ambiguity. The target, user prompt and schema
stayed fixed. Both arms again recovered the two export requirements
**0/4** times at 331. The spacing and ambiguous controls behaved as
before, one pair each.

In A+ with seed 1999 the rewritten index included “What about the title?”
from message 341, outside the 331–340 target. The worker reported an
out-of-range part and cleared its bounds, but the heading retained the
question. The final audit reported zero failed parts and a check-count
mismatch. This violates the boundary criterion. Keep this instruction
experimental.

## Calls and cost

[Primary results](fixtures/room_state_runs/primary.jsonl) cover 48 indices
in the matrix, 12 additional export repetitions and 4 control indices.
[Instruction experiment](fixtures/room_state_runs/resolve.jsonl) covers
8 export indices and 4 controls. “Flagged” counts final indices with one
or more failed audit parts, independently of other diagnostics.

| Run | Arm | Indices | Calls | Rewrites | Flagged | Input tokens | Output tokens | Median seconds |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: | ---: |
| Primary | A | 32 | 72 | 4 | 3 | 91,958 | 30,680 | 8.31 |
| Primary | A+ | 32 | 70 | 3 | 2 | 89,967 | 22,180 | 7.12 |
| Instruction | A | 6 | 16 | 2 | 1 | 27,045 | 7,209 | 9.78 |
| Instruction | A+ | 6 | 16 | 2 | 1 | 27,007 | 3,953 | 4.96 |

These 174 calls exclude 22 calls for eight discarded pilot indices.
An early fixture assigned an assistant turn to the user at the short
export cutoff. All eight were rerun with corrected speakers. Every saved
prompt fingerprint and context count was checked against the final code.

## Next experiment

First isolate the effect of presentation. Compare the same state above
the history and immediately before the numbered messages. Hold the
chosen items, headings, wording, schema and budget fixed. Repeat the
export and both controls. Include a target that spends all ten messages
on the writer, since the repeated note edits may dominate this fixture.
Separately test whether an out-of-range part can survive in the heading
after a rewrite. Require correct choices, preserved ambiguity and no
overlap leakage before expanding the experiment.

These are synthetic inputs on one model. They do not measure how often
real chats encounter these problems. Changing A to A+ also displaces
older headings. The timings include shorter outputs that sometimes
omitted the original request. A speedup alone is insufficient to adopt
the change. Fibonacci grouping remains an independent experiment.

## What the two arms see

These are the first two steps of the
[conversation state proposal](../notes/proposals/2026-12-30-conversation-state-and-fading-history.md).
The experiment measures the **index of the next ten messages**. It does
not measure a live assistant's reply, extract decisions or change the
production prompts, worker, database or model bindings.

- **A** uses `room_chunks.build_prompt` with the ordinary newest suffix
  of saved summaries.
- **A+** supplies hand-authored items as quoted `room_state`, then fits
  whole recent summaries in the remaining space. Both arms have a
  4,000-character earlier block, the same overlap, numbered messages,
  system prompt and schema. An item has a source in the synthetic history.
  The short confirmation also quotes the preceding assistant options.
- The fixtures simulate saved rows with selected items. The preview
  project appears in headings and constraints.
  The benchmark skips intermediate snapshots such as message 60. For example, the edited and unchecked
  cases supply warnings directly. They test how the model reads a warning.
  There is no edit detector, permissions check or event reducer here.
  The shared preview task is deliberately repetitive to force eviction.
- The benchmark orders items by the sum of inverse item frequencies of
  distinct matching words in the current human messages and preceding
  overlap. A hand-authored topic can connect a choice like “Switch to TSV.”
  to the export. Within ties it prefers decisions and constraints, then
  more recent evidence. The 1,400-character allowance reserves 90
  characters for omissions. These are fixture controls for a reader test.
  The full retrieval policy, including automatic topic association,
  remains untested.

The early export probe branches after message 40. Its target is an
alternative to the actual change of format at 46 in the long fixture.
The long probe branches after 330, when TSV has replaced CSV and offline
processing has been reinstated. Fifteen newer constraints compete for
space. Two additional endings keep the positive probe's state selection
fixed so a negative control cannot pass just because the old choice was
hidden. Other probes branch after 10 and 330. Each branch supplies two
messages on each side of the ten indexed messages.

The final index includes the heading, topics, per-part request and result,
and surviving statements. Judge those fields against `expected` and
`forbidden` in [the fixtures](room_state_fixtures.py). Count a reference
as resolved only if the correct detail is associated with the request.
Repeating “both requirements” earns no credit. For the export require
both the right format and offline processing. On a negative control,
check for the intended subject as well as absence of stale claims.
A model approving its own summary is a separate observation.

## Reproduce from `source/`

The first commands are offline. The preview prints both prompts in full.
Use `--list` for all cutoff keys. The tests use no database or model.

```sh
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m unittest -v benchmarks.test_room_state_probes
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.room_state_probes --case export-330
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.room_state_probes --review benchmarks/fixtures/room_state_runs/primary.jsonl
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.room_state_probes --review benchmarks/fixtures/room_state_runs/resolve.jsonl
```

For inference the runner sends only synthetic prompts to Ollama on
`127.0.0.1:11434`. Use a fresh path for a different experiment. Rerunning
with the same path skips completed pairs and individual arms, checking
the prompt digest. Use one process at a time. The runner waits 60 seconds
after ten calls before starting another. Allow the same rest between
independent runs. Every audit and rewrite counts.

```sh
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.room_state_probes --run /tmp/reader.jsonl --case export-40 --case export-330 --repeat 4
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.room_state_probes --run /tmp/reader.jsonl
```

Run the separate instruction experiment after a cooldown.

```sh
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.room_state_probes --resolve --run /tmp/resolved.jsonl --case export-330 --repeat 4
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.room_state_probes --resolve --run /tmp/resolved.jsonl --case unrelated-330 --case which-writer-330
```

The runner uses `gemma4:e4b-mlx`, temperature 0.3 and thinking disabled.
The measured local model digest began with `5a08735df03c`.
Within a pair both arms request the same seed. The first is 1999. Repeats
increment it and alternate arm order. Seeds label repeated trials and
do not guarantee independent draws or deterministic replay. The runner
uses the production Pydantic response schemas and settlement functions,
including the existing audit and at most one rewrite followed by a
second audit. It bypasses the agent queue, model routing, live domain
classification and decision model. Direct contexts are fixed fixtures.
The recorded part bounds use the worker's zero-based positions. The
prompt itself restarts numbering at m1.

The JSONL rows save final and superseded indices, failed part counts,
prompt fingerprints, selected handles, omissions and per-call costs.
`--review` prints the settled results beside the rubric and aggregates
complete pairs only. Latency is summed request time per target, including
audits and rewrites, excluding deliberate rests. Token counts are as
reported by Ollama.
