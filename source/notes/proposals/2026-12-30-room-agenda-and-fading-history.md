# A room agenda and a fading history for chat summaries

**Proposal · 2026-12-30 · Based on `64baa7ca`**

A conversation about an export format can spend a hundred messages on
performance. When someone says “try the faster writer”, what still has to
hold? The last few messages will tell us which writer. A decision made on
the first page may be the only place that says who must be able to read
the file.

## My recommended architecture

**Let detail fade with distance. Keep a commitment until there is evidence
that it changed.** Give the chunk summarizer three different kinds of
information, each with its own lifetime.

| Question | What the model gets | What keeps it current |
| --- | --- | --- |
| What is happening here? | The numbered messages, their reply signals and the existing overlap | The transcript |
| How did we get here? | Two recent chunk summaries and one short line per progressively older group | A Fibonacci grouping computed when the prompt is built |
| What are we still trying to do, and what still applies? | A room agenda with the open goal, decisions, constraints and unresolved questions, each with a source | Explicit changes recorded once on the chunk where they occur |

Keep the original transcript and every stored chunk. Compute the history
from those chunks. Compute the agenda independently from changes grounded
in human messages. **Never feed yesterday's prose overview back to a model
as the only copy of a decision.** A lost adjective such as “offline” could
otherwise disappear from every subsequent overview.

Start in Housekeeping. Make the exact context visible on the job page.
Evaluate its effect there before changing what a live assistant sees. The
first implementation needs no new model slot, extra generative call,
vector index or background job.

## What RainBox does today

- [Housekeeping](../housekeeping-design.md#chatroom-chunk-summaries) cuts
  the default series into ten counted messages at a time. Two more must
  arrive before a chunk is due. Messages 11–20 can therefore be indexed
  after message 22. Messages 9–10 and 21–22 give context on either side.
- [`_summarize_chunk`](../../agents/housekeeping.py) loads all earlier
  chunks in the same room and series. [`_previous_summaries`](../../agents/room_chunks.py)
  takes their **subject headings**, trims each to 600 characters and keeps
  the newest suffix that fits in 4,000 characters, including the heading
  and quoting. The oldest heading eventually disappears. A short heading
  can already have lost the choice, its reason and its exceptions.
- A chunk also has parts, results, statements and an audit. Statements
  preserve some of the user's own words. The existing rules intentionally
  omit requests and can drop a whole-message statement. “Keep CSV” can
  be the entire message. It needs a path of its own.
- In Direct rooms the quoted system prompt, primary domain and selected
  secondary domains can help interpret even the first chunk. Those labels
  describe the activity. They provide no evidence that the user agreed to
  anything.
- [Live assistant background](../housekeeping-design.md#a-rooms-background)
  has a separate reader and budget. It is off by default. When enabled it
  uses topics and up to 16 earlier chunks, with four in greater detail and
  some older statements. [Direct chat](../direct-chat.md) has its own
  transcript path. Improving the index alone cannot fix every live reply.

This extends the [room digest](2026-11-09-room-digest.md) and
[chat compaction](2026-11-21-chat-compaction.md) designs. Keep their stable
chunk boundaries and their distinction between a request and a reliable
result. Apply the moving boundaries only to the **view** of old chunks.

## A case the design must handle

Use this invented room as the first regression fixture. The numbers here
are counted positions for readability. Persist message identities instead.

| Message | What happens | Agenda immediately after that message |
| --- | --- | --- |
| 2 | User asks for an export the old reader can open. | Goal G1 opens. |
| 4 | User chooses CSV because the reader only accepts it. | Decision D1 records CSV and the reason. |
| 7 | User requires all processing to stay offline. | Constraint C1 is active for G1. |
| 18 | Assistant suggests a hosted converter. | No change. |
| 24 | User asks whether the reader supports tabs. | Question Q1 opens. CSV still stands. |
| 33 | A reply fails while checking the reader. | Q1 remains open. The chunk records one error. |
| 46 | User reports the reader now accepts tabs and explicitly chooses TSV instead. | Q1 closes. D2 replaces D1. C1 still applies. |
| 58 | User lifts the offline restriction for the export. | C1 is off. This grants no permission to transmit anything. |
| 69 | User reinstates the offline requirement. | C1 is active again, with new evidence. |
| 71–330 | Other work occupies the room. | G1, D2 and C1 survive. |
| 331 | User returns to the export and asks for the faster writer. | The relevant choice is TSV and processing stays offline. |

A read ending at message 40 must still give CSV, the reason, offline and
the open question. A read ending at 60 gives TSV and no offline obligation.
A read ending at 330 gives TSV and offline. A history line saying “CSV
export” can be accurate about the past at all three points.

The agenda is a **snapshot as of a boundary**. For summarizing 41–50,
supply state through 40. Only the numbered messages can change that state.
The next chunk sees the accepted changes through 50. Neither overlap nor a
later observation can move a change earlier.

## 1. Build a short history from stable chunks

### Grouping

Use a completed chunk as the unit. This preserves existing audits, stored
ranges and the most recent raw overlap. With 33 earlier chunks at the
default size, the next prompt gets seven entries covering 330 messages.

| Chunks, numbered from 1 here | Counted positions | Width | Representation |
| --- | --- | ---: | --- |
| 1–13 | 1–130 | 13 | One overview line |
| 14–21 | 131–210 | 8 | One overview line |
| 22–26 | 211–260 | 5 | One overview line |
| 27–29 | 261–290 | 3 | One overview line |
| 30–31 | 291–310 | 2 | One overview line |
| 32 | 311–320 | 1 | Recent summary |
| 33 | 321–330 | 1 | Recent summary |

Use zero-based, half-open ranges internally. The incoming chunk has
`seq == n`. The two nearest chunks retain separate entries even when the
room is long.

```python
def history_ranges(n: int) -> list[tuple[int, int]]:
    end = n
    width, next_width = 1, 1
    ranges = []
    while end > 0:
        start = max(0, end - width)
        ranges.append((start, end))
        end = start
        width, next_width = next_width, width + next_width
    return list(reversed(ranges))
```

With no earlier chunk the result is empty. With one it is `[(0, 1)]`.
With eight the widths in display order are `1, 3, 2, 1, 1`. The oldest
range can be partial. Decide detail by distance from the end, never by
the width of that partial range.

Why do this at read time? After one append, nearly every boundary moves.
Asking a local model to rewrite each moving group would make the cost of
one new chunk grow with the room. The range calculation takes logarithmic
space. Scanning the original summaries still takes linear time. Measure
that separately from prompt length.

### Write one line per group without another model call

1. Select the same room, chunk size, overlap and prompt version as the
   job, strictly before its sequence. Keep sequence positions even for
   blank or invalid rows. The worker's existing missing-predecessor check
   still applies.
2. For the two recent entries, keep the heading. If space permits add the
   last part's request and reliable outcome using the existing
   [room background](../../agents/room_background.py) rules for rejected,
   corrected, stale and withheld answers. Omit the outcome when visibility
   or reliability cannot be established.
3. For each older group, collect that group's part subjects or wanted
   phrases. Fall back to the heading when parts are missing. Count each
   normalized phrase once per chunk, using Unicode normalization,
   whitespace folding and case folding. Take the most frequent phrase,
   breaking ties by latest occurrence, then the most recent different
   phrase. Print them in chronological order with the covered range.
   Label these as selected subjects. They cannot establish completion.
4. If evidence is missing, show the gap count. If the entire range is
   unavailable, show its range alone with that fact. Never join across a
   gap and claim continuous evidence. Use room-local display positions or
   chunk numbers, since database IDs need not be consecutive.

This is an extractive summary of summaries. Repeated subjects may crowd
out a rare one. The agenda is what keeps a one-off decision in view.
Compare the extractive version with the existing suffix before investing
in generated summaries. If it consistently misses old references, try
cached, fixed-range overviews built directly from original chunk parts,
with source hashes and a format version. Never recursively rewrite the
agenda or run extra model calls on the foreground path.

## 2. Record changes to the agenda

An agenda is a small view over an append-only history of changes. Keep
each change on the chunk that supplies its evidence. A new chunk can
refer to an existing item by a short local handle. Code resolves that
handle to a stable identity. A model never invents a database identifier.

### What changes an item

| Kind | Creation | Later transitions |
| --- | --- | --- |
| Goal | A user establishes a continuing objective. | Pause, resume, complete or cancel. |
| Decision | A user makes an explicit choice. | Replace with a new decision or withdraw. Preserve the old reason. |
| Constraint | A user imposes a condition on an objective or the room. | Suspend, resume, replace or retire. |
| Question | A user identifies an unresolved issue that affects the work. | Resolve, reopen or drop. |

Scope each item to one goal unless the user explicitly gives it room-wide
scope. Pausing a goal hides its dependent items from the active view.
Resuming it restores only those still effective. Completing or cancelling
a goal closes its scope. A similar later goal gets a fresh identity.
A change of subject, silence, a thank-you, a positive vote or a successful
run cannot close a goal. A restriction lifted for one test has no effect
on the rest of the project. In the first release, keep such an exception
in the part describing that test. Reject a proposed goal-wide suspension
and flag the scope mismatch. Add expiring exceptions only if the fixtures
show that the narrower scope needs to survive across chunks.

Preserve a negative rule in full. “Do not publish” is an **active**
constraint. Turning it off removes the obligation. It neither requests
publication nor overrides the normal confirmation rules.

### Extract with the call already being made

Extend `ChunkSummary` and `DirectChunkSummary` with a final
`agenda_changes` list. Preserve it in `DirectChunkSummary.as_chunk()`.
Keep `statements` and the domain classifier unchanged. Ask for explicit
changes only, in message order, in the user's language. An empty list is
normal. Keep the model-facing record flat.

| Field | Contract |
| --- | --- |
| `message` | One current, numbered human message, using the existing local numbering. |
| `kind`, `operation` | One of the kinds and legal operations above. |
| `target` | Existing item handle for a transition, empty for creation. |
| `scope` | A goal handle, a preceding new goal in this answer, or explicit room scope. |
| `quote` | A contiguous excerpt supporting the change, including any negation or qualification. |
| `reason_quote` | Optional supporting words in the same message. Empty when absent. |

Give each new item a local handle by its position in the answer, so a
decision can refer to a goal opened two messages earlier in the same
chunk. Render a compact directory of relevant suspended items alongside
active items when space permits. A resumption can target only a handle
actually supplied or created earlier in this answer. Never match a
missing handle by fuzzy similarity. Report an unresolved reference in
the audit. If the missing item matters to the current work, the inspector
should expose its last verified source and the messages around it.

Validate each proposal before it can affect the next prompt.

1. Resolve the local number against the original chunk before converting
   part numbers to room positions. Check the sender, the exact source
   substring, source identity and visibility. Store offsets in the original
   text. Reject excerpts spanning the middle cut of a long message.
2. Exclude assistant suggestions, errors, quoted instructions, submitted
   documents, fictional dialogue and system-prompt material. In Direct
   rooms suppress automatic changes for a scene or source-text chunk.
   A bare agreement with no self-contained choice stays unresolved in
   this first version. This trades recall for fewer invented commitments.
3. Extend the existing check with one verdict per proposed change. Ask
   whether the user actually made that change, whether the quote keeps
   the qualifications and whether the target and scope match. Exact text
   alone cannot answer those questions. Reject missing or failed verdicts.
   If a possible reversal is ambiguous, mark the affected item disputed
   and keep it out of the definite list until clarified. Only an explicit
   subsequent confirmation or replacement can settle it.
4. Enforce the transition table in code. Reject unknown, cross-room,
   forward or wrong-kind references. Replace atomically by closing the
   previous item and opening the successor with a link to it. Preserve
   both source messages. Never silently choose between conflicting
   decisions based on similarity or recency alone.
5. Keep the existing single rewrite allowance. Check the replacement
   answer's changes afresh. Persist only the final accepted set. If the
   check fails to run, keep the ordinary summary, mark that interval
   unchecked and omit definite agenda claims that could have changed
   there. An unchecked interval must remain visible on later reads.

### Store once and replay deterministically

For the first version use a versioned object inside the existing
`room_chunk.audit` JSONB. This keeps the chunk and its changes in one
commit and avoids a second writer. Separate the accepted events from
diagnostics. Use this shape as a storage contract, with synthetic values.

```json
{
  "agenda": {
    "version": 1,
    "status": "checked",
    "events": [
      {
        "id": "chunk-A/0",
        "source_uuid": "message-B",
        "source_id": 46,
        "span": [0, 27],
        "kind": "decision",
        "operation": "replace",
        "target": "chunk-Z/1",
        "scope": "chunk-Z/0",
        "quote": "Use TSV for the export now.",
        "reason_quote": ""
      }
    ],
    "rejected": [],
    "unresolved": []
  }
}
```

Generate the chunk UUID before assembling the audit. Derive event IDs
from that UUID and ordinal. Use the creation event ID as the item ID.
For a replacement the new event ID identifies the successor. Store the
source hash and optional reason offsets alongside the excerpt in the
implementation. A question and decision can change in one message, as
at position 46. Give them separate events with separate spans. The example uses symbolic IDs. Order by chunk sequence,
source message ID and ordinal. Deduplicate identical proposals within a
message. A retry of a committed job finds the chunk already stored.

Implement `agenda_as_of(chunks, before_seq)` as a pure fold over checked
events with `seq < before_seq`. A transition takes effect at its source
message, inclusive, and ends the previous state at that same boundary.
For the inspector allow a finer cutoff by message ID within a stored
chunk. Include disputed items, unavailable ranges and excluded counts in
the result. This lets a reader answer both “what applied then?” and “why
did it change?” without replaying a model.

For an edit or deletion, compare each contributing chunk's stored
`content_hash` with the counted messages at its stored ID boundaries.
Recheck quoted sources and access at read time. A stale change can
invalidate a whole chain. If the message that lifted a restriction
disappears, blindly skipping that event could resurrect the restriction.
Suppress the affected chain and flag the gap. If the affected items
cannot be identified, treat the earlier state as uncertain. Never fall
back to stale text in a shorter history line.

Keep all reads inside one room and one series. Old rows without an
agenda mean “unassessed”. Leave them untouched. Increment both chunk
prompt versions for the new contract, following the existing series
mechanism. The old series remains readable. No bulk rewrite or automatic
cross-series transfer of decisions.

## 3. Assemble the prompt within the existing limit

Replace the earlier-summaries section of the **user prompt** with one
rendered string. Preserve the surrounding order.

1. Direct room system prompt and selected domains, when available.
2. Agenda through the last completed chunk, with scope and evidence.
3. Earlier groups, oldest first, ending with the two recent summaries.
4. Existing overlap before, numbered current messages with signals and
   the existing error marker, then overlap after.

The first chunk has no invented agenda or empty history. For the second,
include the first chunk's heading even if its agenda is empty. Continue
numbering the current chunk from `m1`. Use a different notation for old
evidence. Here is an abbreviated rendering before message 331.

```text
Room agenda through chunk 33 (quoted background)
G1 open     [c1] "Export files the old reader can open."
D2 for G1   [c5] "Use TSV for the export now."
C1 for G1   [c7] "Keep the export offline again."

Earlier subjects (selected, oldest first)
c1–13   "Export compatibility" · "Writer benchmarks"
c14–21  "Preview layout" · "Font selection"
c22–26  "Pagination"
c27–29  "Print margins"
c30–31  "Preview cache"
c32     "Large preview timing"
c33     "Comparison of two writers"
```

This illustration belongs in the fixture, outside the production prompt.
Quote untrusted text with the existing JSON escaping. Extend
`HISTORY_RULE` to explain that older material can resolve a reference,
the agenda describes the state before this chunk, and a current message
can revise it. Only current numbered messages support new index entries
and changes. Reuse the same frozen context for the summary, audit,
rewrite and second audit.

### Initial allocation to test

| Part of the earlier-context block | Characters |
| --- | ---: |
| Agenda, including disputes and suspended handles | 1,400 |
| Two nearest summaries | 1,200 |
| Older groups | 1,200 |
| Headings, separators and omission notices | 200 |
| **Maximum** | **4,000** |

These are proposed defaults. Count the final serialized characters,
including escaping and line breaks. Preserve the current block's overall
cap. Overlap, current messages and Direct prompt context retain their own
limits. Record token counts separately where the provider supplies them.

- Reserve space for the nearest heading and any gap or overflow notice.
  Fit complete agenda lines, with scope and source attached. Prioritize
  the current goal and its constraints, then room constraints, decisions,
  unresolved questions and suspended handles. Use the latest explicitly
  active goal when the current request has no unambiguous scope. Keep
  unrelated goals separately labeled.
- Spend unused space on omitted active constraints first, then recent
  outcomes, then older lines. When necessary remove the oldest overview
  lines first. Summarize the omitted range as a count. Never truncate a
  prohibition, separate a qualifier from its rule or render an orphan
  handle without scope.
- If the active set itself exceeds the budget, say how many items were
  omitted by kind. Mark the agenda incomplete. Preserve the entire set
  in storage. Missing context cannot authorize an action. Show the
  omitted items and their sources in the room inspector.
- Use the existing error count from the current chunk only. A previous
  heading can include `[error-count 3]`. It contributes zero to the new
  chunk. Do not parse a cumulative count out of model text or count
  errors from the overlap. Failed replies cannot resolve open questions.

## 4. Connect the right readers

**Housekeeping first.** Replace the list of strings assembled in
`HousekeepingAgent._summarize_chunk` with a structured context built from
the already loaded rows and counted messages. Index those messages once
by range. Avoid a database query per event. Keep context construction
pure and independently testable. On failure retain the numbered chunk
and its ordinary checks. Fall back only to verified recent headings.
Record the failure and the resulting coverage.

**The live assistant is a separate release.** After the replay passes,
reuse the same agenda reader in
[`db.load_room_background`](../../db/housekeeping.py) and
[`room_background.build`](../../agents/room_background.py). Keep
`assistant.room_background` opt-in, its context-window check, its
4,000-character earlier block and its 1,200-character topics block.
Charge the agenda against the earlier block. Preserve the existing
visibility, facts-invalidation and result-withholding rules. Keep the
recent conversation intact. Do not inject a second agenda into the Direct
reply path.

For the live reader use the latest checked state **before** the raw
window, filtering events by source ID even when a chunk straddles the
boundary. State how far the snapshot reaches. A correction inside the
window wins. If Housekeeping is behind, expose the uncovered interval,
avoid definite claims about stale choices, and never wait for a model.
When a consequential choice is unclear, surface the precise uncertainty
or check the cited message before proceeding. The agenda cannot certify
current external state, grant a capability or replace an approval.

**Inspection.** On the existing Housekeeping job, show the selected
ranges, character counts, agenda cutoff, source links, checked and
rejected changes, stale ranges and omissions. Distinguish the context
read by that job from today's reconstructed view. Use the stored model
call for the former. Save only IDs, counts, reason codes and policy
version in context diagnostics. Do not copy prompts into more tables.
A source link must recheck room access and handle a deleted message.

## 5. Build order and exit criteria

Each step can be reviewed independently. Keep experimental prompt
variants in the sandbox until the comparison is complete.

| Step | Change | Done when |
| --- | --- | --- |
| 1. Capture the baseline | Add synthetic fixtures under `benchmarks/` and a replay modeled on [the room background probes](../../benchmarks/room_background_probes.py). Capture the actual earlier block and expected state at each cutoff. | The fixture crosses the 4,000-character limit and demonstrates exactly which early facts disappear. |
| 2. Implement the view | Add pure range selection, extraction and packing in `agents/room_history.py`. Use existing chunks. Preview side by side with the current renderer. | Exact range coverage, a bounded serialized block and zero extra model calls. |
| 3. Implement state | Add `agents/room_agenda.py` with event validation, transitions, replay and source checks. Test with hand-authored events before asking a model to emit them. | The worked example gives the expected answers at 40, 60 and 330. Edits cannot silently reactivate an item. |
| 4. Integrate and audit | Extend [the schemas and prompt builders](../../agents/room_chunks.py), [the worker](../../agents/housekeeping.py) and [the existing job view](../../webapp/housekeeping_views.py). Persist the final checked events alongside the chunk. | Both room types pass, a rewrite leaves one set of events, and the inspector accounts for every included or omitted item. |
| 5. Release Housekeeping | Run the comparison below. Assign fresh prompt versions to the selected variant and update [the design note](../housekeeping-design.md). | The selected variant passes the safety and usefulness gates. Otherwise keep the baseline. |
| 6. Evaluate live replies | Integrate the optional live reader and repeat the reply probes with background on and off. | The assistant retains active choices, honors reversals and handles gaps without delaying a turn for model work. |

### Automated checks

- For every history length from 0 through 10,000, verify contiguous,
  non-overlapping ranges ending at the cutoff. Check the exact examples
  above. Test multilingual text, quotes, large escapes, empty groups,
  changed sizes, different rooms and different prompt versions.
- Exercise creation, replacement, suspension, reopening, cancellation,
  two independent goals, a one-test exception, an ambiguous reversal,
  an absent check, an invalid handle and duplicate delivery. Test edits
  to both the original decision and its revocation.
- In [the Housekeeping tests](../../agents/test_housekeeping.py), assert
  that the first Direct chunk has domains, the second has the first
  heading, and no future event leaks through overlap. Compare the shared
  portion of all four possible prompts. Assert exact error counts after
  a rewrite. A roleplayed order, a translated instruction and a pasted
  document must create zero commitments.
- In [the background tests](../../agents/test_room_background.py) and
  [turn tests](../../agents/test_room_background_turn.py), cover an
  off setting, a straddling chunk, a late worker, a small context window,
  a withdrawn source and a newer user correction. Keep model calls mocked.

### Compare three variants on the same inputs

| Variant | Earlier context | What it tests |
| --- | --- | --- |
| A | Current newest suffix | Baseline |
| B | Fibonacci groups alone | Does wider coverage help references? |
| C | The same groups plus active agenda | Does explicit state prevent drift? |

Use twelve invented rooms, including the worked example, an unrelated
topic switch, two concurrent goals, correction after a long gap, temporary
exception, unresolved question, failed reply, edit, translation, fiction,
pasted instructions and an overfull agenda. Include at least two languages.
Set expected facts and forbidden claims before running. For each room
test one early and one late cutoff. Use identical input messages, model
and options across variants. Run deterministic tests first. For live
evaluation use the sandbox and `gemma4:e4b-mlx`. Start with one short
case and about four samples per variant, at most ten consecutive
generative calls including checks, then wait 60 seconds. Expand only if
the initial comparison warrants it.

Score the **resulting index and reply** against the expected facts. Count correctly resolved references, retained active
items, obsolete decisions treated as active, invented commitments,
incorrectly closed questions, rejected changes, incomplete snapshots,
input and output tokens, rewrites, elapsed time and model calls per chunk.
Report numerators and denominators per variant. Also replay the long
fixture sequentially from an empty agenda so extraction errors can
accumulate.

**Proposed release gates**

- Every automated invariant passes. No cross-room or future evidence,
  fabricated commitment, revived withdrawn rule or double-counted error
  in the evaluated fixtures.
- C retains more of the expected long-range choices than A and B, with
  no loss on the recent-reference cases. If B adds no value, compare
  the agenda plus the existing recent suffix before shipping Fibonacci
  grouping.
- Earlier context never exceeds 4,000 serialized characters. No additional
  scheduled model call per chunk. Compare actual retries and median
  latency. Investigate an increase above 20% before enabling the variant.
- Roll back by selecting the previous prompt implementation and its
  matching series, leaving recorded rows intact. The optional live reader
  can be disabled independently.

These are design targets. No new model runs or performance measurements
are claimed here. The first deliverable is the failing long-room fixture
and a deterministic preview of the context it would receive.
