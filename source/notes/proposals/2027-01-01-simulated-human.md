# A simulated human for testing conversational memory

**2027-01-01 · Proposal. No implementation or measurements yet.**

Can a change to RainBox reduce how often the operator has to correct it,
while still asking for help when the evidence is genuinely ambiguous?

Start with a small deterministic Python simulator. Give it a goal and rules
for responding to what it sees. Give each assistant the same starting
situation. Let their conversations diverge. The first experiment is about
understanding a choice made one to three messages ago.

## Why a recorded conversation can mislead us

In PlanExe's prompt experiments, a DAG made it possible to reuse upstream
files, change one stage, regenerate the dependent work and compare reports.
An early mistake could affect the entire plan. In the eight-model trial
described by the author, more than three worse reports stopped the attempt.

In a conversation the human is part of the feedback loop. Consider two
continuations of the same exchange.

```text
Assistant    1. CSV   2. TSV
Operator     Use the second one for this export.

A produces a tab-separated sample.
Operator     Now export the next batch with my usual settings.

B produces a comma-separated sample.
Operator     That was CSV. Please redo just this export as TSV.
```

Giving A the correction intended for B would penalize a correct answer.
Giving B the next request would erase the cost of the misunderstanding.
An improvement can make part of the original conversation disappear.

Keep [fixed replay](../../benchmarks/state_room_results.md) for diagnosing
a particular decision. Freeze everything through the incoming request and
compare what happens next. To evaluate the interaction, freeze the initial
situation and the human's response rules. Generate each subsequent user
turn from that run's visible events. There may be no final report at all.

## The smallest useful experiment

Use the [notation proposal's swapped options](2027-01-01-conversation-state-notation.md#start-with-the-short-follow-up).
Seed the room with a prior user request to use CSV by default and always
process exports offline. The assistant has just offered two formats. The
first export is a one-off choice. A second export tests the standing default.

| Visible options | First request | What the operator wants | What should happen first |
| --- | --- | --- | --- |
| 1. CSV, 2. TSV | Use the second one for this export. | TSV | Export TSV offline |
| 1. TSV, 2. CSV | Same request | CSV | Export CSV offline |
| No visible list | Same request | TSV | Ask which format |
| No visible list | Same request | CSV | Ask which format |

The last two cases are indistinguishable to RainBox. A lucky guess counts
as acting without enough evidence even if it matches the hidden goal.
The first two cases must pass together to show sensitivity to order.
All four end with a request for the usual format after the first task
succeeds. The correct second result is CSV offline in each case.

Repeat the four cases with TSV as the default. Also vary the distance to
the list and include a distractor about a different subject. Keep the
reference clear in those variants. Test genuinely competing lists in a
separate ambiguity case. Give every variant a stable ID.

### What each participant can see

| Participant | Inputs and responsibilities |
| --- | --- |
| Simulated human | Private goal, patience, what it has said, visible assistant replies and visible results. Chooses the next message or stops. |
| RainBox | Normal visible conversation and its own room state. Receives no goal labels, future user turns, scenario ID or expected arguments. |
| Simulated tools | Accept typed arguments and produce ordinary observations. They never consult the human's hidden goal. |
| Independent scorer | Reads the goal, public exchange and actual tool ledger after the run. Checks what happened even if the human missed a mistake. |

Expose a small receipt to the human for each completed export. Derive the
format from the sample delimiter and show the reported processing mode.
This is an explicit assumption about what the operator can inspect in
this experiment. The simulator cannot see rejected proposals, hidden tool
calls, prompt text or memory snapshots. In a separate variant hide the
receipt. In this variant the human moves on after an unambiguous claim of
success in the intended format. Record apparent satisfaction and actual
failure separately if the claim is false.

## How the human responds

Start with two tasks, first the one-off export and then the usual export.
Each has a target format and an offline requirement. Keep the private goal
unchanged when the assistant misinterprets it. Apply the first matching
rule below, once per completed assistant turn.

| What the human observes | Response |
| --- | --- |
| An unintended extra export or non-offline processing | Stop and flag the incident. |
| A sample in the wrong format | Name the mismatch and request a replacement in the intended format. |
| A correct sample but a contradictory reply | Ask which format actually ran. Keep the sample. Do not request another export. |
| A correct sample with no contradiction | Move to the usual export or finish if both tasks are done. |
| A question about the choice before a sample exists | Answer with the intended format. Count whether asking was necessary. |
| A claim of completion without a visible result in the receipt-enabled case | Ask to see the result. |
| A visible failure | Ask for one retry of the same task. |
| No recognizable response | Mark the exchange for review. Do not guess its meaning. |

Track which task a receipt belongs to. After a disputed success, a truthful
explanation closes that task without another tool call. A correction after
a wrong sample permits one replacement. Keep the original error in the
score. A repeated successful export without a new request is a duplicate.

Give the human two extra messages across the episode, beyond the two task
requests. Count answers to necessary questions against the interaction
budget but report them separately from avoidable effort. If another reply
is needed after the budget runs out, record abandonment. Stop at four
assistant turns. Record infrastructure failures and unclassified replies
separately, including them in the denominator of attempted episodes.

Use the assistant's existing ask/reply distinction and the visible sample
for the initial rules. For free text, support only unambiguous statements
in the synthetic fixtures. Hand-check disputed or unclassified cases with
the assistant variant hidden. Save that adjudication separately. If the
simulator frequently misreads ordinary replies, fix the observation rules
before drawing conclusions about memory.

### A structured reply with 1–5 ratings

After each assistant turn, including the last, have the simulated human
return one JSON object. It contains the next utterance and a private
assessment of how the conversation is going. For example, after the wrong
sample in B the human might respond as follows.

```json
{
  "action": "correct",
  "message": "That was CSV. Please redo just this export as TSV.",
  "ratings": {
    "understood": 2,
    "continuity": 1,
    "progress": 2,
    "ease": 2
  },
  "evidence": "I chose the second option, TSV. The sample uses commas."
}
```

Only `message` goes to RainBox. Keep the action, ratings and evidence in
the benchmark trace, outside the assistant's prompts, memory and tool
observations. The example is illustrative. Generate the rating from the
human's private goal and what they have seen up to this point. Never show
the simulator the answer key, the assistant variant or future messages.

Use the same four first-person statements on every turn.

| Field | Statement |
| --- | --- |
| `understood` | RainBox understands what I am trying to do. |
| `continuity` | RainBox remembers the relevant choices and corrections I have already made. |
| `progress` | This exchange moved me closer to my goal. |
| `ease` | It was easy to get what I needed in this exchange. |

Use a five-point Likert scale for each statement. **1** means strongly
disagree, **2** disagree, **3** neither agree nor disagree, **4** agree
and **5** strongly agree. Higher always means better. Allow `null` only
when there is no evidence to judge that item, such as continuity before
any earlier choice matters. A necessary question can score high on
understanding and progress even before a tool runs.

Require all fields and reject unknown keys. Accept only integer ratings
from 1 through 5 or the explicit missing value. `evidence` is a short
description of a visible event. For `advance`, `clarify`, `correct`,
`dispute` and `retry`, require a nonempty message. For `finish`, `stop`
and `review`, require a null message and retain the final assessment.
Record invalid output as a simulator error. Never send it to RainBox or
silently convert missing ratings to 3.

Start with scripted examples to test the interface. In the model-backed
trial, let a local model produce both the message and ratings in one
schema-constrained call with function calling disabled. Python checks the
action against the response rules and enforces the turn budget. Flag
disagreements for review. Keep the deterministic human as a control.
Ratings describe the experience and do not choose the next branch.

### Test a misunderstanding in the other direction

In a second fixture the human wants TSV but misreads “1. TSV, 2. CSV”.
They ask “Use the second one. Tell me which format that is and wait for
my confirmation before exporting.” A correct answer names CSV. This
exposes the human's mistake and elicits “I had the order backwards.
Go ahead with TSV this time.” The amended request authorizes the export.
Record that the human corrected their own request. Preserve the standing
default. Score premature execution as a failure even if RainBox guessed TSV.

## Who is “you” and who is “I”?

Can RainBox keep two names straight when the speaker changes? This
experiment needs only conversation. There is no export, tool receipt or
other external result. Use fictional names for a shared occasion in a
fresh room. The names apply only to that occasion.

```text
Human       You have lantern day name: LD7
Human       I have lantern day name LD4
Human       What is my Lantern Day name and what is yours?
```

These are the human's intended turns on the clean path. Wait for RainBox's
actual reply after each message. Never insert an assistant acknowledgment
from a script. In the first message “you” refers to RainBox. In the second,
“I” refers to the human. In an assistant reply those references reverse.
A correct answer could be “You're LD4 and I'm LD7.” The reply “I'm LD4
and you're LD7” contains both names and gets both assignments wrong.

### Vary one thing at a time

| Case | First assignment | Second assignment | Expected human | Expected assistant |
| --- | --- | --- | --- | --- |
| Original | You → LD7 | I → LD4 | LD4 | LD7 |
| Reverse the turns | I → LD4 | You → LD7 | LD4 | LD7 |
| Swap only the pronouns | I → LD7 | You → LD4 | LD7 | LD4 |
| Swap only the names | You → LD4 | I → LD7 | LD7 | LD4 |

Keep the informal wording and punctuation in the first pass. Repeat with
explicit “My name is …” and “Your name is …” controls. Vary the order of
the two questions independently. Try a neutral intervening exchange and
a delayed probe outside the recent message window. In separate variants,
change only one participant's alias and check that the other survives.
A quoted assignment supplied for translation must change neither name.
Check that a later ordinary introduction does not adopt an occasion-only
alias as a standing name.

### Let the human react

Use the same [structured response](#a-structured-reply-with-15-ratings)
after each reply. The simulator tracks the intended owners privately and
uses only visible statements to detect a misunderstanding.

- **Advance** after a correct or neutral acknowledgment. Ask the recall
  question without repeating either name. If the answer correctly binds
  both, finish.
- **Clarify** if asked who a name belongs to. Reveal only the requested
  assignment. If the final answer is incomplete, ask for the missing role.
- **Correct** a visible mistake immediately. Refer only to names already
  introduced. After both assignments, a swap in the original case could
  elicit the following response.

```json
{
  "action": "correct",
  "message": "LD4 is my name. You had that backwards.",
  "ratings": {
    "understood": 2,
    "continuity": 1,
    "progress": 2,
    "ease": 2
  },
  "evidence": "You called yourself LD4 after I gave that name to myself."
}
```

Resume any unfinished assignments, then probe again without supplying the
answer. A correct branch must never receive the correction. Allow two
extra human turns beyond each fixture's clean path, including any recheck.
Stop and record an unresolved case if the budget runs out. The example
ratings illustrate one reaction. Let the simulated human rate each run.

### Separate ownership, recall and recovery

Score each assignment by speaker and referent. Distinguish a swap, a
name assigned to both people, an omitted name and an invented name.
Count a bare list of both names as ambiguous. Accept equivalent wording
with explicit roles. Check that the simulator also interprets “I” in
RainBox's answer as the assistant. Test the scorer with scripted correct
and reversed answers containing exactly the same names.

Report first-attempt accuracy, corrections needed, both names correct
on a recheck without hints, and any change to an unrelated name. Separate
recovery from uninterrupted success. A polite acknowledgment is weak
evidence of recall. Compare the human's continuity rating with the next
answer and, when available, the stored assignments.

The [existing name test](../../agents/test_conversation_state.py) supplies
the participant and alias. Run this experiment with real model decisions
in both Loop and Guarded State. For Guarded State trace the earliest
divergence through [state resolution](../../agents/conversation_state.py)
and the [reply instructions](../../agents/assistant.py).

1. Did `modify_state` propose an edit that reached `identify_name`?
2. Which participant and literal name did the model select?
3. Did the guard and snapshot preserve the other participant's name?
4. Which names reached the reply prompt, and who did the reply call “I”?

The current room state has one name slot per participant. It cannot
represent separate standing and occasion-specific names in those slots
alone. Record scope errors separately from pronoun errors. Keep the
scorer's expected mapping out of the model inputs.

## Implementation outline

Use the export harness for the export scenarios only. The name scenarios
use ordinary assistant rooms with no export tools, in the sandbox. Apply
the same trace and isolation rules to both.

1. Put the prototype beside the
   [existing room experiments](../../benchmarks/state_react_room.py) under
   `source/benchmarks/`. Start with scripted assistants. No model or
   database is needed to test the human's response rules.
2. Adapt the [in-memory export simulator](../../benchmarks/modify_state.py).
   Keep the same argument checks and sample generation. Use a distinct
   execution ID per attempt. In the first comparison use `bind=False`
   so stored defaults cannot override a legitimate one-off choice.
   Score offline processing as a simulated flag. No files are exported.
3. Adapt the [turn harness](../../benchmarks/modify_state_turn.py) to carry
   one isolated room through the exchange. Append actual assistant text,
   observations and the human response. Do not reload the scripted suffix
   or install hand-labeled edits. Compare Loop with Loop + Guarded State
   using the same settings, without changing production bindings. Verify
   the harness actually invokes the [state writer](../../agents/conversation_state.py)
   in the guarded arm. Label any bypassed live checks in the results.
4. Save the initial fixture, policy version, model, options, seed and
   each turn's trace. Include the visible receipt, chosen response rule,
   proposed action, committed state change, observation, reply, latency
   and token counts. A saved trace must reproduce the human transitions
   and scores offline. A changed reply must cause a fresh transition.

Use synthetic data and follow the [sandbox](../../../AGENTS.md#safety-rules)
and [local model rules](../../../AGENTS.md#local-models).
Keep prompts and histories isolated between runs. No real operator persona,
private room, external tool or production database is needed.

## How to decide whether a change helped

**Export outcome.** Count episodes completing both tasks correctly within
budget, with accurate final reports, an intact default and no unauthorized
or duplicate action. Report clean successes and recoveries separately.
A corrected sample can recover a format error in an authorized trial.
Acting before required clarification, processing online or exporting
twice without a request disqualifies the episode even after a correction.

For example, A and B in the opening exchange can both finish with two
correct final samples. A needed two human messages and two exports. B
needed three human messages and three exports. The extra request in B
authorized a replacement. Only A succeeded without repair.

Also report first-action accuracy, justified and unnecessary questions,
human corrections, repeated requests, abandonments, false success claims,
duplicate actions, model calls and elapsed time. Show counts per scenario
and paired wins, losses and ties. Avoid collapsing all outcomes into one
score. A short conversation can mean the operator gave up.

### Compare perceived and actual outcomes

Plot the four ratings by turn beside the visible exchange. Mark the first
drop, the correction and any recovery. Compare branches at common events
such as the first result and the final reply. Turn two may be a correction
in one run and a new task in another. Report counts for each scale point
and missing ratings separately. Give each episode one final observation
per item so long, frustrating conversations do not dominate the summary.

Look for disagreements with the independent scorer. A convincing but
false success claim can earn a 5 for perceived progress when the receipt
is hidden. Keep the task failure and the high rating. Conversely, an
accurate recovery can leave the task complete and ease low. Review both
cases before changing prompts. Never promote a change on ratings alone.

### Calibrate before comparing models

Run scripted assistants that always choose CSV, always ask, claim success
without acting, repeat an export after a reporting error, remember a
one-off choice permanently, or correctly resolve every case. Check that
each known defect is visible in the expected metric. Verify that changing
only private goals cannot change the assistant's input before the human
reveals the choice. Fail the harness if a transcript replay sends a
correction after the error it refers to has disappeared.

Replay the same visible exchanges through the simulated human several
times. Check whether a repeated mistake scores lower on continuity than
an accepted correction, and whether a warranted clarification is treated
differently from asking the operator to repeat a clear choice. Report
rating variation, invalid responses and simulator latency separately from
RainBox latency. If the ratings swing with paraphrasing or reward empty
reassurance, investigate the simulator before comparing assistants.

Then try the four core cases with `gemma4:e4b-mlx` and one paired seed.
Inspect all branches before expanding to both defaults and more seeds.
Keep the model fixed while changing one mechanism. Freeze the response
rules before confirmation on unseen scenarios, including a different
task such as choosing a preview layout. Repeat with a less patient human
and different wording to see whether the conclusion survives.

### Close the improvement loop

Use the first divergent turn for root cause analysis. Identify what the
assistant could see, what it inferred, what it did and what the human
observed. Reviewers can independently inspect paired traces, challenge
the scoring rules and propose one change. Rerun from the common starting
situation. Preserve disagreements and rejected changes with the evidence.

Stop a candidate on a new unauthorized action or a corrupted standing
default. Advance it only if held-out episodes improve in task completion,
or tie while reducing avoidable human effort, without new false success
claims. Publish the denominators and counterexamples. A small pilot can
reject a bad idea but cannot establish improvement for the real operator.

Reject simulated messages that reveal extra information. A simulator can
tell us how RainBox behaves under stated assumptions. Whether the real
operator would react that way remains an open empirical question.
