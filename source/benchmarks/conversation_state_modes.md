# Choosing a conversation state mode

Choose **New chat → Assistant → Loop + Guarded State** to try room memory.
Loop stays selected by default. Each room keeps the choice it started with.
The run on `/assistant` shows what happened and how many statements were active.
See the [current implementation and trace guide](../notes/conversation-state.md)
and the [experiments behind the design](../notes/proposals/2026-12-30-modify-conversation-state.md#implementation-and-results).

## What changes in a turn

The three experimental modes use the ReAct loop. A preliminary decision runs
on its decision model before criteria and tool selection. It sees numbered
statements from the triggering human turn and the currently active quotes.
It chooses one statement to remember, replace or forget, or leaves the state
alone. A one-time request leaves the previous default intact. A model cannot
supply new wording or select a future message.

- **State** applies the proposed edit if its references and size are valid.
- **Guarded State** holds questions and inline quotations for clarification.
  A replacement needs a second judgment comparing the proposed target with
  the request. For a removal a second call sees only the request and copies
  the fact being withdrawn. The phrase must occur in the request and uniquely
  identify the proposed active item after case and whitespace normalization.
- **Reviewed State** asks the same model in a separate call to review every
  valid proposal against the full list and request.

For a proposed addition or replacement with a valid statement number, one
extra model call checks the full human message in isolation for an explicit
name assignment. A name must occur in the selected statement. The human and
assistant have separate name slots, so a change to one leaves the other
intact. The reply acknowledges a new human name by addressing the user
directly. A missing salutation or a repeated name can trigger a bounded retry
on that turn.

Each run records the resulting active source IDs, offsets, content digests,
participant for a name, context boundary, profile and outcome in its
metadata. The next turn checks the original text before reusing a span. It
drops stale sources and starts empty after a context marker or profile
switch. Concurrent updates are checked under a short room lock after
inference. A retry of the latest request reuses the saved result. Continue
can read state only.

The active quotes travel as context in criteria, decisions, second opinions
and reply audits. The current request takes precedence. Tool permissions and
the separate long-term memory system stay unchanged. Removing a statement
from active state leaves the transcript, previous run records and any
separate long-term memory intact.

## Local replay

The recorded comparison predates the separate name check. The sample contained 33
selected human messages from four real assistant rooms, including four
Danish queries. It emphasized preferences, corrections, requests to forget
and questions with overlapping wording. Each room started empty. One room
accounted for 23 turns. The excerpts include gaps. Eight additions and two
removals were labeled before the first run. No tools ran and no chat records
changed. Only aggregate results are published.

The local model was `gemma4:e4b-mlx` with thinking off, seed 1999, temperature
0.3, a 12,288 token context and a 768 token response cap. Identical inputs
could share a response within a run. Each mode inherited its own mistakes.

| Mode | Exact active sources after turn | Required edits made | Unwanted additions | Wrong removals |
| --- | ---: | ---: | ---: | ---: |
| State | 18/33 | 6/10 | 0 | 1 |
| Guarded State | 30/33 | 7/10 | 0 | 0 |
| Reviewed State | 9/33 | 3/10 | 0 | 0 |

An early version that asked for two lists of IDs made 5/10 required edits
and matched 9/33 states in all three modes. With one edit and only the
question and quotation checks, Guarded State matched 27/33 and made 6/10
edits. It removed a different item on a repeated request. Asking a second
call to judge the pair for both replacements and removals prevented that
mistake but also blocked a valid deletion, dropping the score to 22/33.
The final phrase check held all three repeats and accepted both valid removals.
All three misses were additions. One was classified as no change, one
as an invalid edit and one as a change whose target failed review.

These are development results on the same small sample used to refine the
design. One deletion can count against many subsequent turns. Scoring checks
which source messages remained active, so it can miss a wrong sentence
inside the right message. The replay measures state updates only. It does
not measure model-generated replies, tool execution, or improvement over
Loop or Plan. Scripted integration tests separately check that active state
reaches ReAct beyond its 30-message window.

## Name assignment check

In a separate local replay, the model identified the participant and copied
the exact name in eight of eight trials across two assignments and four seeds.
It returned an empty name for one request for suggestions and eight ordinary
state updates. In eight of those nine controls it still selected a participant,
so an empty name must leave the ordinary update alone. These trials test one
exchange and a small set of controls. They do not measure general accuracy.

## Limits

The decision can capture one change per turn and up to 24 active statements.
It holds updates beyond 6,000 input characters, 100 statements or 240
characters per selected statement. No automatic eviction occurs. An unavailable
model or unresolvable target leaves prior entries in place and tells the loop
to check affected settings. Quote detection is conservative and may block
deliberate adoption. Paraphrases and languages without word breaks can
fail the literal removal check. A correction that needs context outside the active
quotes can still be missed. Test on fresh annotated rooms before changing
the default.

## Repeat with a private sample

The [runner](conversation_state_modes.py) calls the current `resolve`
function, including name checks on eligible proposals. A new run tests the
current code. The table above describes the earlier version.

Use a local JSON file outside the repository. Each inner list is a room in
chronological order. Each `active` array names the one-based source turns
expected to be active after that message. The model never sees these arrays.

```json
[
  [
    {"text": "Always export diagrams as SVG.", "active": [1]},
    {"text": "Try PDF for this sample only.", "active": [1]},
    {"text": "Forget the rule to always export diagrams as SVG.", "active": []}
  ]
]
```

From `source`, with local Ollama running, the command prints counts only.
It waits a minute after every ten distinct generative calls.

```sh
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.conversation_state_modes /private/tmp/annotated-rooms.json
```
