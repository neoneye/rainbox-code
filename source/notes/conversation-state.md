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

All three modes use the assistant's decision model. Each can change **at most
one item per human turn**. For “Call me Cedar. Use TSV for exports.” the
writer can save the name or the export preference. It does not queue a
second edit. Send independent changes separately to check each outcome.

| Answer mode | How it handles a proposed edit |
| --- | --- |
| Loop + State (`state`) | Applies the shared evidence and size checks below. A literal quote can still be a misunderstood instruction. |
| Loop + Guarded State (`state_guard`) | Also checks for questions and quotations, and verifies the target of replacements and removals. |
| Loop + Reviewed State (`state_review`) | Asks the model to review each valid change, including name assignments, against the request and all active items. Only `accept` changes the state. This mode skips the Guarded State rules. |

**A held change** leaves the valid prior items in place. The run saves a
snapshot with those items and the reason for the hold. The loop receives
a warning to confirm affected settings before relying on them. The user
may see a clarification question, but RainBox does not send one automatically.

### How Guarded State checks a change

- **Question or quotation.** Check the selected statement for an addition,
  or the full request for a replacement or removal. A question mark or
  paired inline quotation can hold the edit even when the user explicitly
  adopts quoted text.
- **Replacement.** A second judgment compares the request with the target.
  It must accept a lasting change to the same setting. A one-time override
  or a similar phrase about another subject fails this check.
- **Removal.** A call sees only the request and copies the fact to forget.
  Code checks that the phrase occurs in the request, guarding against an
  invented extraction. It must also occur in exactly one active quote,
  the proposed target. Matching ignores case, collapses whitespace and
  requires whole words. With “Use dark blue” and “Use pale blue” active,
  “Forget blue” is ambiguous. “Forget dark blue” identifies one item.

## What happens on Send

1. **Read the latest snapshot for this room and assistant.** A profile
   switch or a new context marker (for example, a notice that facts need
   rechecking) starts an empty set. Sidebar changes to tools, persona or
   pin preserve state. On a new turn, discard items whose source message
   was deleted or edited, even if the quoted words survived the edit.
2. **Check the request, then call `modify_state`.** An empty statement list,
   more than 100 statements or more than 6,000 characters produces
   `over_limit` before any state call. Otherwise the model sees the active
   quotes and numbered statements from the triggering message. It can
   propose `remember`, `replace` or `forget`. The other choices end the
   decision here. It sees no preceding assistant options for a bare “Use B”.
3. **Identify names in all three modes.** For `remember` or `replace` with
   a valid statement number, `identify_name` reads the whole new message
   alone. An explicit assignment selects the human or assistant slot before
   target validation. Code proposes adding or replacing that name. An
   empty name leaves the ordinary proposal intact.
4. **Validate and review.** Check the target and participant where applicable,
   the selected statement and the size limits. Guarded State checks questions
   and quotations during validation. An ordinary addition duplicating an
   active quote becomes `keep_settings`. When needed, `review_state` then
   checks the guarded target or reviews the full proposal in Reviewed State.
5. **Save before acting.** Under a short room lock, verify that the previous
   snapshot and source texts still match. Save the outcome and resulting
   items before any dependent action. A later tool failure leaves the choice
   intact. A retry of the latest unchanged request reuses the result.
   **Continue** wakes the assistant without a new user message and only
   reads state.
6. **Supply context to the loop.** The loop's criteria, decisions, second
   opinions and reply audits receive `<conversation_state authority="context_only">`
   when there are active items or a warning. State counts against the
   space available for optional room background. The current request takes
   precedence. A saved preference grants no permission, enforces no tool
   argument and proves nothing about what ran.

### Limits and names

The selected statement must fit in 240 characters, even for a short name.
At 24 active items a new addition returns `state full`. Nothing is evicted.
A valid replacement still fits, and a removal frees a slot. The loop gets
the general unresolved-update warning. The specific reason is in the trace.

An ordinary item points to the selected statement. A name points only to
the literal name within it. On the turn assigning `human_user_name`, the
decision validator checks that a reply begins with the name and a comma
and does not repeat the name. It can reject a draft for correction up to
twice per decision call, sharing that limit with argument errors. After
that the draft can proceed to the usual reply checks. Later turns require
no greeting. The prompt identifies `assistant_name` as the assistant's
own name, with no matching greeting rule.

## How to diagnose a missed change

Open the run at `/assistant`. The **Answer mode** card shows the outcome and
active count, or a read marked `retry` or `continue`. Check the step 0 calls
(`modify_state`, and when needed `identify_name` and `review_state`). Then
look at the decision prompt and the tool observation or final reply.

For example, after “Use CSV for future exports” and “Use TSV instead”, a
successful replacement leaves **one** item. Check that the quote changed
to TSV. If CSV remains, inspect the proposed action, target and any
guard or review verdict. If TSV reaches the prompt but the export uses
CSV, the failure is in applying the decision. A count alone
cannot distinguish these failures.

| What the run shows | What reaches the loop |
| --- | --- |
| `use_once`, `keep_settings`, or a review verdict of `temporary` or `unsupported` | Valid prior items without a warning. A missed correction classified as `keep_settings` is silent. |
| `uncertain`, `check evidence scope`, `check target`, a limit or validation failure, or `unavailable` after a state model call fails | Valid prior items plus the unresolved-update warning. The run records the outcome even if there are zero items. |
| **State unavailable** after a stale request or a conflict while saving | No snapshot on this run. The loop receives only the unavailable-state warning, with no active quotes. The earlier saved snapshot stays in the database. |

To correct a missed change, state it explicitly in a new message.
Forgetting removes an active item. The original conversation, older runs
and any separately stored long-term memory remain.

## Evidence and open questions

The [development replay](../benchmarks/conversation_state_modes.md#local-replay)
matched the expected set of source messages on **30 of 33 turns** for
Guarded State, **18** for State and **9** for Reviewed State. Guarded State
made 7/10 required edits and missed three additions. State made 6/10 and
removed one wrong item. Reviewed State made only 3/10. No mode made an
unwanted addition. One missed edit can affect many later turns.
The comparison predates the separate name check and scores source IDs,
so it can miss a wrong sentence within a message.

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
