# Conversation state in Assistant rooms

**Implemented, experimental, opt-in.** Choose **New chat → Assistant →
Answer mode** before the first Send. **Loop** is the default. **Loop +
Guarded State** is the suggested way to try room memory. The choice stays
with the room. A state mode can change the next reply and tool choice.
It runs on the live request path, even when room summaries are off.

| What the assistant needs | Where it comes from |
| --- | --- |
| What was said recently | The [loop](assistant-design.md#prompt-assembly) includes up to 30 recent messages. |
| What the room has been about | [Room background](housekeeping-design.md#a-rooms-background) draws on topics and chunk summaries when `assistant.room_background` is enabled. |
| Which user statements still apply here | The three modes below carry selected human statements across turns in this room. |
| Facts available beyond this room | The [memory system](memory-overview.md) has its own evidence, writes and access checks. |

## What the modes do

All three use the assistant's decision model. Each can change **one item per
human turn**. The mode determines what can stop a proposed change.

| Answer mode | Checks before saving |
| --- | --- |
| Loop + State (`state`) | Validate the selected statement, target, participant and size limits. A literal quote can still be a misunderstood instruction. |
| Loop + Guarded State (`state_guard`) | Also hold changes involving questions and inline quotations. Check a replacement against its target. For a removal, extract the fact from the request alone and require it to match the request and exactly one active item, the proposed target. |
| Loop + Reviewed State (`state_review`) | After the shared checks, ask the decision model in a separate call to review the proposed change against the request and all active items. Only `accept` changes the state. This is an alternative to the guarded checks. |

Guarded State checks the selected span for additions and the whole request
for replacements and removals. A genuine adoption of quoted text may be held.
A paraphrase can fail the removal check even when a person knows what it means.

## What happens on Send

1. **Read the last snapshot for this room and assistant.** A changed profile
   or context marker starts an empty set. A normal sidebar change to tools,
   persona or pin leaves state intact. When advancing, discard entries whose
   human source is missing or whose full message has changed.
2. **Decide before acting.** The model sees numbered statements from the
   triggering message and active quotes. It can `remember`, `replace` or
   `forget`. The other choices preserve the prior set. `use_once` describes
   an exception for this request, `keep_settings` leaves the defaults alone,
   and `uncertain` flags a possible change. The decision gets no preceding
   assistant options to resolve a bare “Use B”.
3. **Check the evidence.** For an addition or replacement with a valid
   statement number, a separate call reads the new message alone to identify
   a name assignment. A name must occur in the selected statement. The
   assistant and human have separate slots. On a human name assignment
   the reply must address the user by that name once. Other items keep the selected
   statement verbatim. The limits are 6,000 characters and 100 statements
   per request, 240 characters per selected statement and 24 active items.
   There is no automatic eviction.
4. **Save before the first dependent action.** The run records the outcome
   and resulting snapshot. Under a short room lock the code checks that the
   previous snapshot and source texts still match. A later tool failure
   leaves the saved choice intact. A retry of the latest unchanged request
   reuses the result. **Continue** only reads.
5. **Supply context to the loop.** Criteria, decisions, second opinions and
   reply audits receive `<conversation_state authority="context_only">` when
   there are active items or an unresolved update. State counts against the
   space available for optional room background. The current request takes
   precedence. A saved preference grants no permission, enforces no tool
   argument and proves nothing about what ran.

## How to diagnose a missed change

Open the run at `/assistant`. The **Answer mode** card shows the outcome and
active count, or a read marked `retry` or `continue`. Check the step 0 calls
(`modify_state`, and when needed `identify_name` and `review_state`). Then
look at the decision prompt and the tool observation or final reply.

For example, after “Use CSV for future exports” and “Use TSV instead”, a
successful replacement leaves **one** item. Check that the quote changed
to TSV. If CSV remains, inspect the proposed target and verdict. If TSV
reaches the prompt but the export uses CSV, the failure is in applying the
decision. A count alone cannot distinguish these failures.

An over-limit input, invalid target or failed model call can leave the prior
items active with a warning to confirm affected settings. A stale request or
publication conflict can leave the run without a snapshot and the loop with
an unavailable-state warning. A silent miss classified as `keep_settings`
has no such warning. To correct it, state the change explicitly in a new message.
Forgetting removes an active item. The original conversation, older runs
and any separately stored long-term memory remain.

## Evidence and open questions

The [development replay](../benchmarks/conversation_state_modes.md#local-replay)
matched the expected set of source messages on **30 of 33 turns** for
Guarded State, **18** for State and **9** for Reviewed State. Guarded State
still missed three of ten required edits. One missed edit can affect many
later turns. The comparison predates the separate name check and scores
source IDs, so it can miss a wrong sentence within a message.

The [summary experiment](proposals/2026-12-30-conversation-state-and-fading-history.md#reader-results)
explains why Housekeeping does not maintain these items. The
[experiment record](proposals/2026-12-30-modify-conversation-state.md#implementation-and-results)
tracks the writers, simulated actions and recovery attempts. Better replies,
correct tool use and added latency versus Loop on fresh rooms remain open.

## Implementation

- [Mode choices](../chat/answer_modes.py) and [room creation](../webapp/chat_api.py)
- [Decision and checks](../agents/conversation_state.py), [snapshot and retry](../agents/assistant_state.py)
  and [loop integration](../agents/assistant.py)
- [Stored fields](data-model.md#assistant_run), [inspector](../webapp/assistant_views.py)
  and [scripted integration tests](../agents/test_conversation_state.py)
