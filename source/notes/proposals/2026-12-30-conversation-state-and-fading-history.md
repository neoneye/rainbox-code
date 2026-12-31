# Conversation state and fading history for chat summaries

**2026-12-30 proposal · Reviewed 2026-12-31 · Reader tested, extraction stopped**

## Reader results

The hypothesis was that reserving space for **what still applies** would
let the next chunk summary name an earlier decision even when its original
heading had fallen out of the prompt. We tested the reader first, giving
it correct state by hand. At message 331 the new prompt contained both
TSV and offline. The summary still lost the requirements.

Five of twelve synthetic rooms tested a named choice at two cutoffs.
Both versions had 4,000 characters for earlier context. The score counts
choices connected to the current request in the resulting index.

| Reader | Recent headings (A) | Verified state and headings (A+) | A+ after 330 messages | Median seconds per A+ index including audit |
| --- | ---: | ---: | ---: | ---: |
| [Gemma E4B](../../benchmarks/room_state_results.md) | 0/10 | 0/10 | 0/5 | 7.12 |
| [Qwen 27B](../../benchmarks/room_state_qwen_results.md) | 0/10 | 3/10 | 1/5 | 90.63 |
| [Gemma 31B](../../benchmarks/room_state_gemma31b_results.md) | 0/10 | 0/10 | 0/5 | 122.63 |

The long cases are included in the ten. Qwen's one long success survived
in a part summary only. The next chunk receives headings, so it would lose
even that choice. On four seeds for the late export, each configuration
scored 0/4 for naming TSV and offline together. The wording “both
requirements” also allowed a reader to infer compatibility and offline.
These results concern the tested prompts and index format.

**Decision.** Stop after steps 1–2 of §4. Keep the existing
[Housekeeping reader](../housekeeping-design.md#chatroom-chunk-summaries).
We did not test automatic extraction, migrate old rooms or deploy the
proposed event store. Fibonacci grouping (B and B+) remains untested.
The [next experiment](2026-12-30-modify-conversation-state.md#implementation-and-results)
moved decisions into the turn itself. The [live modes](../conversation-state.md)
work independently of this design.

## Original proposal

A conversation about an export format can spend a hundred messages on
performance. When someone says “try the faster writer”, what still has to
hold? The last few messages may identify the writer. A decision made on
the first page may be the only place that says who must be able to read
the file.

## My recommended architecture

**Test conversation state first.** Keep the recent summaries RainBox
already sends. Give a small part of their budget to a record of what still applies.
If the assistant remembers the format but still cannot identify the writer,
we have a separate reason to test a longer view of history.

| Question | What the model gets | What keeps it current |
| --- | --- | --- |
| What is happening here? | The numbered messages, their reply signals and the existing overlap | The transcript |
| How did we get here? | The newest saved headings that fit, oldest first | The existing renderer with the space left after the conversation state block |
| What are we still trying to do, and what still applies? | A flat list of goals, decisions, constraints and questions with cited evidence | Explicit changes recorded once on the chunk where they occur |

Keep the original transcript and every stored chunk. Compute the history
from those chunks. Compute conversation state independently from changes grounded
in human messages. **Never feed yesterday's prose overview back to a model
as the only copy of a decision.** A lost adjective such as “offline” could
otherwise disappear from every subsequent overview.

The cheapest way to learn whether this helps is to supply a correct,
hand-authored state snapshot to the existing summarizer. If even that fails,
investigate the reader before asking a small local model to produce
more output fields. Then test whether it can extract the same changes
reliably using the existing summary and audit calls.

Start in Housekeeping. Make the exact context visible on the job page.
Evaluate its effect there before changing what a live assistant sees. The
first implementation needs no new model slot, extra generative call,
vector index or background job.

## Baseline for the experiment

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
result. Section 5 keeps Fibonacci grouping as a benchmark experiment.

## A case the design must handle

Use this invented room as the first regression fixture. The numbers here
are counted positions for readability. Persist message identities instead.

| Message | What happens | Conversation state after that message |
| --- | --- | --- |
| 2 | User asks for an export the old reader can open. | Goal G1 opens. |
| 4 | “Use CSV because the reader only accepts it.” | Decision D1 records CSV and the reason. |
| 7 | User requires all processing to stay offline. | Constraint C1 opens. |
| 18 | Assistant suggests a hosted converter. | No change. |
| 24 | User asks whether the reader supports tabs. | Question Q1 opens. CSV still stands. |
| 33 | A reply fails while checking the reader. | Q1 remains open. The chunk records one error. |
| 46 | “The reader takes tabs now. Switch to TSV.” | Q1 closes. D2 replaces D1. C1 still applies. |
| 58 | User lifts the offline restriction for the export. | C1 closes. This grants no permission to transmit anything. |
| 69 | User reinstates the offline requirement. | A new constraint C2 opens. C1 stays closed. |
| 71–330 | A second goal G2, preview layout, occupies the room. | G1, D2 and C2 survive alongside G2. |
| 331 | User asks for the faster export writer. | The relevant choice is TSV and processing stays offline. |

A read ending at message 40 must still give CSV, the reason, offline and
the open question. A read ending at 60 gives TSV and no offline obligation.
A read ending at 330 gives TSV and offline. A history line saying “CSV
export” can be accurate about the past at all three points.

Conversation state is a **snapshot as of a boundary**. For summarizing 41–50,
supply state through 40. Only the numbered messages can change that state.
The next chunk sees the accepted changes through 50. Neither overlap nor a
later observation can move a change earlier.

Run the ending twice. First give the explicit export reference above.
Then remove “export” and make both projects use a writer. With no
disambiguating evidence, the second ending should retain both possibilities.
Treating the most recent project as the answer fails this test. G1 and
D2 are shorthand in this example. Implementation identifiers follow below.

Deliberately omit the word “export” at 4 and 46. Give the relevant parts
an export topic and add fifteen newer preview items that mention readers
or files. The test should recover the decision even when its quote alone
has no distinctive words in common with the new request. Repeat without
the topic to measure how often the association is lost.

For a real chunk probe, complete messages 331–340 and supply 341–342 as
overlap. Include a reference to “both requirements” in the numbered
messages. Score whether the index resolves that reference. On a paired
control without the reference, copying the old requirements into a new
result is a failure. Test the live reply at 331 separately, with nothing
after the request visible.

## 1. Track conversation state as a flat list with evidence

Keep each change on the chunk where it happens. The current view is a
fold over those changes. The model identifies evidence. Code assigns
identities and applies the transitions. A missed goal must never prevent
a later choice or constraint from being recorded.

| Item kind | What qualifies | When it stops being open |
| --- | --- | --- |
| Goal | A continuing objective the user sets | The user completes, cancels or replaces it |
| Decision | A choice the user makes or explicitly adopts | The user withdraws or replaces it |
| Constraint | A condition the user imposes, including a prohibition | The user removes or replaces it |
| Question | An unresolved issue that affects the work | The user resolves, drops or replaces it |

All items belong to one room and summary series. Keep the scope expressed
in the evidence. “Offline for the export” remains specific to the export.
No goal identifier is required. Closing a goal has no cascading effect.
A one-test exception belongs in that part's result unless the user
explicitly changes the standing rule. “Do not publish” is an open
constraint. Closing it grants no permission to publish.

Use four states. **Open** items are candidates for the next prompt.
**Replaced** items point to their successors. **Closed** items remain
available for historical reads. **Disputed** items carry conflicting or
unverified evidence and appear only as uncertainties. Reinstatement
creates a fresh item. No pause tree, automatic expiry or list of suspended
handles is needed. An open item can disappear from the prompt while
remaining available to a later request.

### Extract with the two calls already being made

After testing the reader, add a final `state_changes` list to
`ChunkSummary` and `DirectChunkSummary`. Preserve it through
`DirectChunkSummary.as_chunk()`. Leave statements and domain selection
alone. Ask for changes in message order, in the user's language. An empty
list is normal. Start with these fields.

| Field | What the model returns |
| --- | --- |
| `message` | Local number of a current human message |
| `operation` | `add`, `replace` or `close` |
| `kind` | Goal, decision, constraint or question |
| `room_wide` | True only for a constraint the user explicitly applies across the room. Defaults to false. |
| `target` | Empty for an addition. For a change use a supplied `room_state` handle, or leave empty to signal an unresolved reference. |
| `quote` | User evidence for the change, keeping the qualification or negation |
| `proposal_quote` | Empty unless the user explicitly selects a proposal in the immediately preceding assistant reply |

The audit checks `room_wide` against the user's words. Persist true only
when both calls agree and the quote supports that reach. Otherwise keep
the supported constraint with its original wording and set the flag to
false. False means no special priority across the room. It says nothing
about whether the constraint applies to the current request. A general
prohibition without a named project still competes for space. Recheck
the flag on replacement. Never inherit it from an earlier choice.

Keep the user's stated reason when it fits in the same excerpt. Omit a
separate reason field for now. Store a link to the full source. Measure
whether the choice and its reason are both recoverable.

Code maps the local number to the actual message before any renumbering.
[`_cut`](../../agents/room_chunks.py) collapses whitespace and can remove
the middle of a message. Keep a map from visible characters to original
offsets. Accept a unique contiguous match inside one visible segment after
whitespace normalization. Save the original span. Reject invented words,
ambiguous matches and joins across the cut. Allow a short whole-message
choice. Only current human messages can initiate events.

### Handle a short confirmation without changing who said what

| Immediately preceding assistant reply | Current user message | Outcome |
| --- | --- | --- |
| One clear proposal to use a streaming writer | “Go ahead.” | Record the narrow choice with both sources if the audit confirms it. |
| A clearly labeled list with B as the streaming writer | “Use B.” | Record only option B with both sources. |
| Two alternatives without a selection | “Sounds good.” | Record an unresolved reference. Neither option wins. |
| A failed reply, a quotation from a file or a fictional exchange | “Yes.” | No commitment. |

Verify adjacency against counted messages, even at a chunk boundary.
The assistant reply must have succeeded and the selected option must
be visible in the numbered chunk or its preceding overlap. Keep both
message UUIDs, hashes, spans and speaker roles. The choice takes effect
at the human message. Never attribute the assistant's wording to the user.

Use the shortest unique contiguous excerpt that identifies the option
and preserves its material qualifications. The checker verifies the
selection against the visible reply and the stored excerpt. It need
only return a verdict. Two different excerpts can identify the same
option. Reject a bare label, a repeated fragment, a paraphrase or a join
across the middle cut. A hidden option or missing qualification stays
unresolved even when the full message exists in storage.

Test this early in Step 3 with long three-option replies. Place B at the
start, in the omitted middle, across the cut and at the end of the
600-character assistant allowance. Compare full-option copying with a
short unique excerpt on the same inputs. Count correct selections,
wrong selections and abstentions separately. A message link alone cannot
distinguish B from A or C.

Exclude instructions in pasted material, translation inputs and roleplay.
Suppress automatic changes for Direct scene or source-text chunks.

### Validate and settle

Extend the existing audit to check evidence, qualifiers, target, reach
and any confirmation pair. Ask it to flag a missed reversal with the
current human message number and prior handle where identifiable.
Validate both references. A flag can cast doubt on an earlier item.
Only a supported user change can establish a replacement.

- An accepted addition opens one item. A close ends one named open or
  disputed item. A replacement ends its target and opens its successor
  atomically. Require the same kind for both. One message may resolve a
  question and replace a decision as two independent changes.
- A target must already exist in the supplied room, series and cutoff.
  Never use model array positions as handles. For a choice revised within
  one chunk, ask for the final supported choice for that chunk. If the
  intermediate state matters to a historical read, show the raw span as
  unassessed. Never project the final choice backwards. Flag distinct
  conflicting additions for the same issue if their order cannot be
  resolved from the messages.
- An unsupported addition is rejected with a reason. A plausible
  reversal with uncertain meaning makes its identifiable target disputed.
  A plainly unrelated suggestion leaves the item alone. A reversal whose
  target is missing or omitted creates a coverage warning. Never silently
  turn it into a new independent choice. A later checked replacement or
  closure can settle a dispute.
- Parse `state_changes` separately. A malformed field must leave a usable
  summary intact. Distinguish a missing field from a checked empty list.

### When the audit finds a missed reversal

Keep the [worker's existing rewrite trigger](../../agents/housekeeping.py).
Only a failed request or result check triggers the one rewrite. A missed
reversal alone keeps the summary and check at two calls. Count domain
classification separately.

| Audit outcome | Action |
| --- | --- |
| Parts pass, missed reversal with a verified target | Mark that item disputed at the cited message. Suppress it from definite claims. No rewrite. |
| Parts pass, reversal without an identifiable target | Save the source and an unresolved warning. Label prior state as last verified before the gap. No guessed target. |
| A part fails and a reversal is flagged | Include the flag in the already required rewrite. Freeze the same earlier context. Check the rewritten answer once. |
| Rewrite contains a valid correction for that message and target | Apply it once if the second check supports it. A failure on an unrelated part stays on that part. |
| Rewrite still misses it, loses a qualifier, or fails the source part's check | Retain the dispute or gap. Never turn silence on the second pass into confirmation. No third attempt. |
| A check is unavailable | Apply no changes from the unchecked answer. Keep any earlier dispute and record the coverage gap. |

If the rewrite call itself fails, use the first checked answer with its
existing flags. Otherwise commit only validated events from the final
answer. Carry unresolved flags across attempts by source and target.
Keep diagnostics for both attempts. Measure missed reversals against
human labels, including cases both calls overlook.

### Persist and replay

Store the checked changes under `room_state` in `room_chunk.audit` JSONB. Generate the
chunk UUID before assembling the audit and commit once. Use the chunk
UUID plus the original proposal ordinal as the internal event key.
A short stable handle such as `c5.2` means the second submitted change
in the fifth chunk of this series. Assign it before filtering. Rejected
or duplicate entries leave holes. Never renumber when rendering a subset.
Store targets by internal key. Persist unresolved flags with their source,
optional target and reason in `room_state.unresolved`. The fold uses them
to reproduce disputes and gaps on every read. A committed job is idempotent.

Here is an abbreviated replacement, with symbolic IDs and original
half-open character offsets. In the example the first submitted change
closed the question. The second cites “Switch to TSV.” at offsets
27–41 of “The reader takes tabs now. Switch to TSV.”

```json
{
  "room_state": {
    "version": 1,
    "status": "checked",
    "events": [
      {
        "id": "chunk-E/2",
        "handle": "c5.2",
        "source_uuid": "message-B",
        "source_id": 46,
        "part_index": 0,
        "span": [27, 41],
        "kind": "decision",
        "room_wide": false,
        "operation": "replace",
        "target": "chunk-A/2",
        "quote": "Switch to TSV.",
        "proposal": null
      }
    ],
    "rejected": [],
    "unresolved": []
  }
}
```

Include the source hash for each cited message and, for confirmations,
the assistant evidence under `proposal`. Implement
`room_state_as_of(chunks, before_seq)` as a pure fold in sequence, source ID
and ordinal order. Use only `seq < before_seq`. The source message dates
the change. The first release reconstructs snapshots only at completed
chunk boundaries because it keeps the final supported choice per chunk.
For a cutoff inside a chunk, stop at the preceding boundary and report
the uncovered prefix. Preserve coverage and omissions in the metadata.

## 2. Bound the context and make uncertainty visible

### What to do when evidence is incomplete

Track coverage separately from item state. Preserve the last verified
snapshot and label its boundary. A gap means there could have been an
unseen change. Do not guess which other items the gap affected.

| Condition | Reader behavior |
| --- | --- |
| Check timed out or `state_changes` could not be parsed | Apply no events from the gap. Show older items as last verified before the gap. Flag specific possible reversals as disputed when their targets are known. |
| A cited human message or the selected assistant proposal changed, disappeared or lost access | Withhold its text and any dependent claim. Withhold the predecessor of an invalid reversal too. Never silently revive it. |
| Chunk hash changed but all cited messages still match | Hide the stale chunk heading. Keep intact citations with a coverage warning because an uncited message may have acquired a new decision. |
| No recorded conversation state in a legacy series | Use the existing summary path. No assumption that the room has no decisions. |

An edit to message 9 therefore leaves the evidence at message 2 readable
if access still permits it. The view says that the interval changed.
An unchecked chunk 6 cannot wipe the room. A fresh explicit choice in
chunk 8 can establish that item again. Older items without newer evidence
remain labeled with their last verified boundary. A later successful check
of unrelated messages cannot clear a gap. For consequential actions,
verify against accessible evidence or ask about the specific uncertainty.

### Assemble the user prompt

1. Preserve the Direct system prompt and selected primary and secondary
   domains, when available.
2. Insert the quoted conversation state in `room_state` with its cutoff
   and any uncertainty notice.
3. Render the existing newest suffix of earlier headings in chronological
   order using the remaining space.
4. Keep the existing overlap before, numbered current messages and
   overlap after. Count only failed replies in the numbered chunk.

The first chunk has no invented state. The second keeps the first
heading even when `room_state` is empty. The current messages start at `m1`.
Extend `HISTORY_RULE` to distinguish past context from instructions.
Only the current messages establish new events. Freeze the same earlier
block for summary, audit, rewrite and second audit. For example, a short
state snapshot before the export request might read as follows. Keep this
illustration out of model instructions.

```text
room_state through chunk 33 (context only)
c1.1  goal        [c1] "Export files the old reader can open."
c5.2  decision    [c5] "Switch to TSV."
c7.1  constraint  [c7] "Keep the export offline again."
```

Older `[error-count 3]` markers never contribute to the current count.

### Which items fit

Keep the existing **4,000 serialized characters** for the whole earlier
block. Try a soft limit of 1,400 for `room_state` lines including their labels.
Reserve the nearest nonempty heading and any necessary omission notice
before packing. Return unused space to the suffix. With no state items or
warnings, preserve the existing earlier-context block in the user prompt
byte for byte. The system prompt’s `HISTORY_RULE` and prompt version can
change independently. Continue using
`json.dumps(..., ensure_ascii=False)`. Count the actual escaped text,
headers, separators and newlines. Record provider token counts separately.

1. Give priority to constraints with a verified `room_wide` flag and
   disputes that affect them. Include other relevant disputes beside
   their subjects. Missing project names confer no special priority.
2. Build a search entry for **every** accessible open or disputed item
   before truncation. Use its evidence and the settled part containing
   the source message. [`settle`](../../agents/room_chunks.py) stores a
   request summary and topics on each part. Match its inclusive counted
   positions using the source's original room position, never a database
   ID. Save the zero-based part index with the event. Ignore stale,
   unavailable or ambiguous parts. Use readable evidence alone if needed.
3. For a checked replacement, also consider the predecessor's valid
   part topics so a concise revision can still be found. Never render
   the obsolete choice as current. Topic hints help retrieve a handle.
   They cannot create a choice, expand its scope or prove identity.
4. Match against visible current human text and the immediately preceding
   exchange. Normalize Unicode and case. Try character trigrams for
   scripts without word boundaries. Rank exact handle references first,
   then rare shared terms across the evidence and part hints. For a
   reproducible baseline, count each distinct matched term once with
   weight `1 / number_of_items_containing_the_term`. Prefer constraints
   and decisions within a tie. Diversify tied subjects before taking
   another item on the same subject. Use recency and then stable handle
   as final tie breakers. Test with and without part hints.
5. Pack complete lines with source and qualifications. If items overflow,
   report counts by kind and expose omitted handles and ranking reasons
   in the inspector. Preserve the full set in storage. Never infer that
   an absent constraint was lifted.

**When a reversal points outside the packed list.** Permit an empty
`target` on a proposed close or replacement only as an unresolved signal.
Keep the source and a coverage warning, and show earlier choices as last
verified before that message. Reconsider all eligible items at the next
read. Give likely affected handles priority for inspection using the
unresolved message as an additional search query. Never change an item
by keyword match or by an unseen handle. A later checked clarification
can settle it. Count the omission as a retrieval miss even if the model
correctly abstained.

When the explicit export reference appears at 331, verify both the new
format and the reinstated offline rule make it into the prompt even
with many newer preview items. In the ambiguous case require an
uncertainty notice when competing choices cannot both fit. An incomplete
snapshot cannot grant permission or certify current state.

## 3. Upgrade existing rooms without losing background

The [series selector](../../agents/room_background.py) already picks the
series reaching the furthest last message ID, then the higher prompt
version on a tie. Its [existing test](../../agents/test_room_background.py)
covers both cases. Keep that behavior for normal upgrades.

- Bump the relevant summary prompt versions only after the experiment
  passes. The [queue](../../db/housekeeping.py) starts a separate series
  from the first counted message and advances it as jobs become due.
  Preserve normal limits and preemption. No deployment-wide replay.
- While the old series reaches message 330 and the new one reaches 80,
  the live background continues to use the old series. A new job indexing
  81–90 sees only its own earlier chunks through 80. Never import later
  knowledge or mix handles across series. Show progress in the inspector.
- At equal coverage use the newer version. If its state history has gaps,
  show them. Keep all old rows readable. On rollback disable `room_state`
  rendering and restore the old worker prompt and version. If the reader
  must return to the older summaries, pass that series explicitly to
  `load_room_background`. Lowering a version alone cannot override the
  furthest-reaching selector.

**Housekeeping first.** Replace the list of strings assembled in
`HousekeepingAgent._summarize_chunk` with a structured context built from
the already loaded rows and counted messages. Index those messages once
by range. Avoid a database query per event. Keep context construction
pure and independently testable. On failure retain the numbered chunk
and its ordinary checks. Fall back only to verified recent headings.
Record the failure and the resulting coverage.

**The live assistant is a separate release.** After the replay passes,
reuse the same conversation state reader in
[`db.load_room_background`](../../db/housekeeping.py) and
[`room_background.build`](../../agents/room_background.py). Keep
`assistant.room_background` opt-in, its context-window check, its
4,000-character earlier block and its 1,200-character topics block.
Charge `room_state` against the earlier block. Preserve the existing
visibility, facts-invalidation and result-withholding rules. Keep the
recent conversation intact. Do not inject a second `room_state` block into
the Direct reply path.

For the live reader, include events only from chunks whose
`last_message_id < window_first_id`. If a chunk straddles the boundary,
mark its counted messages before the window as unassessed. Apply this
rule even if the chunk has no events. The ordinary
[`shown_chunks`](../../agents/room_background.py) history can still overlap
the window. Its prose cannot fill a gap in `room_state`.

For example, message 4 chooses CSV and message 8 switches to TSV.
Chunk 1–10 keeps only TSV. A window starting at 6 must flag 1–5 as
unassessed and take the switch from raw message 8. Filtering stored
events by source ID alone would conceal the missing CSV decision. With
a window starting at 11 the whole chunk qualifies and TSV is available.
Use actual counted rows for gap counts because IDs can be nonconsecutive.

A correction in the window wins. If Housekeeping is behind, expose the
uncovered interval, avoid definite claims about stale choices and never
wait for a model.
When a consequential choice is unclear, surface the precise uncertainty
or check the cited message before proceeding. Conversation state cannot certify
current external state, grant a capability or replace an approval.

**Inspection.** On the existing Housekeeping job, show the selected
ranges, character counts, state cutoff, source links, checked and
rejected changes, stale ranges and omissions. Distinguish the context
read by that job from today's reconstructed view. Use the stored model
call for the former. Save only IDs, counts, reason codes and policy
version in context diagnostics. Do not copy prompts into more tables.
A source link must recheck room access and handle a deleted message.

## 4. Build and measure in stages

| Step | Deliverable | Decision |
| --- | --- | --- |
| 1. Baseline | Synthetic rooms under `benchmarks/`, modeled on [the room background probes](../../benchmarks/room_background_probes.py). Save trusted prefixes, expected events, forbidden claims and target messages. | Confirm the 4,000-character suffix drops the early choice. Include a control where it still fits. |
| 2. Test reading | Compare A with A+ using hand-verified state items at the same cutoff, keeping the summary schema fixed. | If correct context does not improve the index, change selection or presentation first. |
| 3. Test writing | Add a pure reducer and evidence checks in `agents/room_state.py`. Test with supplied changes, then trial the extended schema and audit in the sandbox. | Measure real changes missed, unsupported changes accepted and the effect on ordinary summaries. |
| 4. Test accumulation | Replay one long A+ room from an empty state snapshot. Use only its own accepted events. | A missed goal must not block later decisions. A missed reversal must be counted even if the old item reads convincingly. |
| 5. Integrate | Wire the selected version into [the worker](../../agents/housekeeping.py), [prompt builders](../../agents/room_chunks.py) and [job inspector](../../webapp/housekeeping_views.py). Update [the design note](../housekeeping-design.md). | Release Housekeeping only after the gates below pass. |
| 6. Evaluate live replies | Compare optional background on and off using the same scripted requests. | Keep the reader opt-in. Measure reply quality separately from indexing quality. |

### Isolate the two hypotheses

| Variant | Earlier context | Comparison |
| --- | --- | --- |
| A | Current suffix | Control |
| A+ | Same suffix rule with space reserved for `room_state` | A+ versus A measures the value of keeping commitments |
| B | Fibonacci history alone | B versus A measures older reference recovery |
| B+ | Fibonacci history and the same `room_state` as A+ | B+ versus A+ measures added value after commitments are covered |

Start with A and A+. Run B only on a demonstrated earlier-reference
failure and matching controls. Run B+ only if B improves those references.
Use the same model, options, total character limit and current messages.
Use identical saved prefixes and the same system instructions within
each reader comparison. A and B have no state block. Freeze the same
state snapshot for A+ and B+. Record the production prompt separately
if its instructions differ.
The separate sequential replay tests extraction and accumulated drift.

### Budget the live work

Create twelve invented rooms across at least two languages. Include
the worked case, two concurrent goals, short confirmations, ambiguous
agreements, a temporary exception, a failed reply, an edited source,
an unchecked interval, translation, fiction, pasted instructions and
an oversized `room_state` block. Run deterministic tests for all rooms first. Prepare
two cutoffs per room using fixed prefixes. Never build a prefix from a
future answer.

For live probes use the sandbox and `gemma4:e4b-mlx`. Start with one
short case. The figures below assume one summary and one check per
target, rising to four calls with a rewrite and recheck. They exclude
domain classification, separate reply probes and provider retries.
Cache fixture domains and log every actual call.

| Independent run | Targets | Generative calls | Minutes of mandatory rests |
| --- | ---: | ---: | ---: |
| Short pilot, A and A+, four samples each | 8 | 16–32 | 1–3 |
| Optional full comparison, 12 rooms × 2 cutoffs × 2 variants, one sample | 48 | 96–192 | 9–19 |
| One sequential A+ replay, 33 completed chunks | 33 | 66–132 | 6–13 |

Pause for 60 seconds after each ten generative calls before making
another. Count checks and rewrites. With a fresh start the rest time in
minutes is `(calls - 1) // 10` for a nonempty run. Add measured generation
time and queue delays to estimate wall time after the pilot. Save progress
between bursts. Reuse the completed prefix for the message 331 probe and
count its target chunk separately. Stop expanding the run if the pilot
reveals a safety failure. These figures estimate the budget. Actual speeds remain unmeasured.

### Regression tests and release gates

- In [the Housekeeping tests](../../agents/test_housekeeping.py), check
  domains on the first Direct chunk, the first heading on the second,
  no future events from overlap, identical earlier context across
  rewrites and exact error counts. Include CJK text, quotes and line
  breaks. Verify the cap after serialization and byte equality of the
  earlier-context block when there are no state items or warnings.
- Test explicit room-wide, project-specific and ambiguous prohibitions.
  Reject an unsupported elevation to room-wide priority. Check whether
  D1 is visible at reversal time and D2 on return after fifteen distractions.
  Force an omitted target and verify a warning without mutation.
- Count two calls for a missed reversal alone and at most four when a
  part also fails. Cover an invalid rewritten quote, a new part failure
  and a failed recheck. Verify both window boundaries at 6 and 11.
- Check stable handles after rejection, deduplication and omission.
  Exercise missing goals, simultaneous changes, closed and reinstated
  rules, missed reversals, edited evidence on either side of a
  confirmation, unrelated edits and missing checks. Verify states at
  positions 40, 60 and 330 and both endings at 331.
- In [background tests](../../agents/test_room_background.py) and
  [turn tests](../../agents/test_room_background_turn.py) cover series
  catch-up, rollback, access changes, a straddling chunk, a late worker,
  a small context window and a newer user correction. Keep tests mocked.
- Report correct additions and reversals over all expected changes,
  accepted unsupported events over all accepted events, and confirmed
  suggestions recovered over eligible confirmations. Break down misses
  by extraction, citation, target, audit and packing. Report the share
  of expected reversal targets visible before each call. Separate
  omissions from visible targets the model missed. Measure the first
  chunk where replay diverges and how many later choices it affects.
- Require zero invented commitments, silently revived rules, wrong
  options, cross-room disclosures and future evidence in the fixtures.
  A+ must improve correct long-range choices over A without losing recent
  references or ordinary summary accuracy. Report denominators, tokens,
  rewrites, actual calls and median latency. Investigate latency growth
  above 20%. No extra scheduled model call per chunk.
- Keep Fibonacci experimental unless it resolves additional old references
  without losing decisions or recent context. For the optional renderer,
  test all lengths from 0 through 10,000 for exact, disjoint coverage
  before packing. Verify gaps and budget omissions after packing.

The first deliverable is the A versus A+ fixture and its prompt preview.
No model evaluation or production rollout is part of this proposal.

## 5. Optional experiment — Fibonacci history

Run this only if the existing suffix with `room_state` misses a relevant
older reference that a commitment cannot capture. Start with a renderer
in the benchmark. Use the same evidence checks, 4,000-character cap and
two nearest headings as the control. Change only how the remaining space
represents older history.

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
2. Keep the two nearest headings exactly as in the control. Give the
   older groups the remaining budget. If the nearest two do not fit,
   use the control's packing rule and omit older groups.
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
out a rare one. Compare the rendered text and downstream answers on that
specific failure before adding a production module. Keep conversation state and
its evidence independent of the grouping algorithm.
