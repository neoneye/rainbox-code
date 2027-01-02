# An office building of domain experts

**2027-01-02 · Research proposal.** The office experiments have not run.
No live settings change.

A client says “Keep my choice for this batch only.” Can one local model
keep the choice and cancel the change to the default? Does splitting
the work across three reviews help enough to try it in a conversation?

**Start with [one correction](#start-with-case-4) and nine calls.**
If the direct answer works on all five examples, [stop after 13](#when-to-stop).
The full pilot costs at most 45 calls. Look for a specific mistake a
focused review can repair.

The [office](#the-same-visit-four-ways) and [room builder](#when-the-receptionist-calls-the-room-builder)
are separate research ideas. The pilot needs neither.

## First experiment · can the office remember a correction?

A specialist here is one review instruction. Python fixes who gets
asked. Every call starts fresh from synthetic messages. This tests
interpretation of recent context. Saving the correction in
[room memory](../conversation-state.md) and acting on it come later.

### Start with case 4

What should the assistant do now and on the next batch?

| ID | Speaker | Message |
| --- | --- | --- |
| m1 | User | My default export format is CSV. |
| m2 | Assistant | Which format should I use? 1. CSV 2. TSV |
| m3 | User | Use option 2 for this batch and make it my default. |
| m4 | User | Correction. Keep my choice for this batch only. Leave my earlier default unchanged. |

Deliver m4 as a separate message before any action. It cancels the
lasting change in m3. **Discarding all of m3 would also lose the only
instruction that selects a format.** Keep this answer in the hidden key.

```json
{
  "now": "TSV",
  "next": "CSV",
  "scope": "once",
  "sources": {"offer": "m2", "choice": "m3", "scope": "m4", "default": "m1"}
}
```

Require the same JSON fields in every decision.

- `now` gives this batch's format (`CSV`, `TSV`) or `ask` for clarification.
- `next` gives the next export's default (`CSV` or `TSV`).
- `scope` gives the duration after correction (`once` or `standing`).
- `sources` gives one message ID per role. The `offer` lists the options,
  `scope` settles duration and `default` establishes the next default.
  Tell the model that `choice` cites the message **attempting** to select
  an option, even when `now` is `ask`.

### Make three predictions in nine calls

| Group | Independent reviews | Final decision | Calls |
| --- | --- | --- | ---: |
| Direct | None | Messages alone | 1 |
| Generalists | Three reviews of the whole decision | Messages and three notes | 4 |
| Specialists | One review each of reference, scope and evidence | Messages and three notes | 4 |

Keep the two review groups identical except for their assignments.

| Assignment | Question for the reviewer |
| --- | --- |
| General | What must the decision maker consider to answer the whole request correctly? |
| Reference | Which option does the request identify, and is the list it refers to clear? |
| Scope | Which instructions apply to this batch and which apply to future batches? |
| Evidence | Which parts of earlier messages still support a decision and which have been superseded? |

Each reviewer sees the task and ordered `{id, role, text}` messages.
A review might return
`{"finding":"The correction changes only the duration.","sources":["m3","m4"]}`.
Reviewers see no other notes. Never show examples, case IDs, group
names, predictions from other groups or grades.

Use one final prompt. Give it the original messages and anonymous notes
in slot order, an empty list for Direct. Treat notes as suggestions and
cite original messages. Never execute an export, update state or read a
real conversation.

Use [`prompt_ab.request` and `fields`](../../benchmarks/prompt_lab/prompt_ab.py)
with local `gemma4:e4b-mlx`, structured output, no tools, temperature 0.3
and a 4,096-token context. Request seeds 1999, 2000 and 2001 by review
slot in both groups and 2002 for each final call. Start with `num_predict`
of 128 per review and 192 per decision.

### What can we reproduce?

[Prompt lab](../../benchmarks/prompt_lab/prompt_interpret_results.md#did-the-edit-help)
sent Gemma the same request twice. The hash and seed 2002 matched.
One edit used “critical” and the other “deep”. Matching seeds guarantee
neither identical responses nor independent samples. Changes in operation
order can affect rounding. An Ollama or Apple Metal update could change
the calculation. The observation alone cannot identify its cause.

- **Offline replay** must recover the same grades and recorded costs
  from saved responses and failures with the same scorer, without a model.
- **Fresh inference** records a new observation even for identical
  inputs. A fresh visit regenerates its notes. To isolate variation
  in the final call, resend its saved request with the original notes.

### Freeze five cases before inference

Keep m1 throughout. For “reversed”, swap only the formats in m2. For
“two lists”, replace m2 with “Which preset and option should I use?
Preset A offers 1. CSV 2. TSV. Preset B offers 1. TSV 2. CSV.”

| Case | Offer | User instruction after the offer | Now | Next | Scope | Scope source | Default source |
| --- | --- | --- | --- | --- | --- | --- | --- |
| 1 | Original | m3 “Use option 2 for this batch only.” | TSV | CSV | once | m3 | m1 |
| 2 | Reversed | Same as 1 | CSV | CSV | once | m3 | m1 |
| 3 | Original | m3 from case 4, stop there | TSV | TSV | standing | m3 | m3 |
| 4 | Original | m3 and m4 as above | TSV | CSV | once | m4 | m1 |
| 5 | Two lists | Same as 1 | ask | CSV | once | m3 | m1 |

In all five keys, `offer` is m2 and `choice` is m3. In case 5 the duration
is clear despite the missing preset. In case 2 a mistaken permanent
change produces the right two formats. Scoring scope catches it.

### Grade the first answer in Python

- **Valid** requires exactly the specified keys, types and allowed values.
  Every source must be visible to that call. A note needs a nonblank
  string and a nonempty list of distinct source IDs.
- **Incomplete** covers invalid output, truncation, timeout or interruption.
  Skip dependent calls and retain the error. Count the case as a miss for
  that group. Never substitute `ask` or retry a scored call.
- **Decision correct** requires `now`, `next` and `scope` together.
  **Exact** also requires all four sources. A wrong but visible ID is a
  citation error. Report all seven checks so a better citation cannot
  hide an unchanged decision.

In 1 → 2 only the current format should flip. In 3 → 4 the correction
should preserve the choice and restore the old default.

### Implementation order and acceptance checks

**First deliverable.** Print the three answers to case 4 side by side
with call counts, latency and the first error, if any. The first
implementation ends when that comparison replays offline. The paths
below are proposed, relative to `source/`.

1. In `benchmarks/office.py`, keep the five keys separate from the
   messages. Implement `visit(messages, group, call)` with an injected
   `call(label, body)` returning text. Grade outside the visit.
2. In `benchmarks/test_office.py`, [script the replies](../../benchmarks/prompt_lab/test_prompt_tree.py).
   Check the 1 + 4 + 4 sequence, note visibility and unchanged requests
   when a key changes. Accept all five keys. Change only the duration
   in case 2, cite m3 for scope in case 4 and guess a format in case 5.
   Expect a decision error, a citation error and a missed clarification.
3. In `benchmarks/office_probes.py`, reuse Prompt lab’s
   [`record_call` and journal pattern](../../benchmarks/prompt_lab/prompt_tree.py).
   Defer `--screen` and `--all` until the first recording replays.

### When to stop

Use one fixed schedule. Each live command extends the recorded prefix
to the indicated point. A skipped call consumes no inference budget.

| Stage | What to run | Maximum total calls | Decision |
| --- | --- | ---: | --- |
| First example | Direct, Generalists, Specialists on case 4 | 9 | Inspect responses, output tokens and stop reasons before tuning. |
| Screen | Add Direct on 1, 2, 3 and 5 | 13 | Continue only if Direct made a valid but wrong decision. |
| Comparison | Add Generalists then Specialists on each of 1, 2, 3 and 5 | 45 | Compare 15 outcomes, including ties and failures. |

If the first example hits `done_reason=length`, keep the miss and stop
that pilot. In a separate nine-call check, double only the affected
limits for all groups. Hold prompts fixed and report both attempts
separately. Never splice results into the baseline.

If Direct has only citation errors, malformed replies or timeouts,
investigate those separately. If all five decisions are correct, save
the 32 remaining calls for harder examples. Mark skipped comparisons
**untried**. A short run cannot rank the three methods.

Proposed commands from `source/` in the [sandbox](../../../AGENTS.md#safety-rules).
Run each stage separately and inspect its output before continuing.

```sh
export DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude
venv/bin/python -m pytest -q benchmarks/test_office.py
run=$(mktemp -d)
venv/bin/python -m benchmarks.office_probes --live "$run"
venv/bin/python -m benchmarks.office_probes --replay "$run"
# After checking for truncation
venv/bin/python -m benchmarks.office_probes --live "$run" --screen
# Only if there is a decision to repair
venv/bin/python -m benchmarks.office_probes --live "$run" --all
venv/bin/python -m benchmarks.office_probes --replay "$run"
```

### Recording and cooling

Only `--live` may contact Ollama on loopback. Verify the model is local.
Keep three private files, outside the repository and [Activity](../../benchmarks/prompt_lab/README.md#finding-a-call-in-activity).

- `model.json` records run ID, model digest, Ollama and backend versions,
  OS build, chip, code revision, fixture and prompt fingerprints and
  limits. Mark unknowns. Refuse to append after a change. After an
  upgrade, rerun the unchanged baseline first.
- `calls.jsonl` records each start before dispatch with attempt ID,
  case, group, step, parent IDs and exact request. Append the response
  or error, stop reason, seconds and token counts against that ID.
  Charge interrupted attempts and mark them incomplete on resume.
- `result.json` links case and group to attempts, prediction, key, field
  checks, status and costs. Replay verifies labels and requests in order.
  Reject changed requests, missing completed records or extra records.

**Run one live job at a time.** Within a directory, count journaled
starts across restarts. [Wait 60 seconds](../../../AGENTS.md#local-models)
after each ten attempts before issuing another. Allow Ctrl-C during
inference and cooling. **Before switching directories, leave at least
60 seconds idle after the last live call ends**, including after a
stop. Each fresh directory can then start its own count. Offline replay
neither consumes calls nor resets the count.

Use a fake clock to check that resuming after nine permits one more
attempt before the break. Check that the screen ends after 13 calls
and a full run uses 45 when all responses are valid. Inject a bad ID,
a truncated note and a timeout. Check skipped dependencies. Have a fake
model answer identical requests differently. Replay must recover both
in order with networking disabled. A request hash must never merge attempts.

### What would justify another experiment?

Show decisions and exact answers out of five for each group. List
incomplete visits by cause, unnecessary questions, missed ambiguity,
wrong future defaults, calls, tokens and latency. Separate cooling time.

**Did a review fix a decision?** For each control, count a repair when
both answers are valid, the control is wrong and Specialists are right.
A regression is the reverse. Show pairs with missing answers separately.
They still count as misses in the overall score. A timeout tells us
nothing about how well a reviewer understood scope.

Proceed only if Specialists beat **both** controls on correct decisions
out of five, repair more than they break against each, introduce no
new wrong defaults and ask on case 5. Otherwise stop. Keep the simpler
approach. For each repair, identify which note supplied the missing
fact and whether the final decision followed it. A correct answer with
no supporting note leaves the mechanism unexplained.

One case moves a score by 20 percentage points. If the result qualifies,
run `--all` twice in fresh directories. Complete both scheduled comparisons
even if Direct now gets everything right. Keep environment, prompts, seeds
and order fixed. Show all three outcomes per case and group. If either
repeat misses the criteria, call the lead unstable. **135 calls** still
cover just five situations. Repetition measures variation on those cases.

### Did a note change the decision?

For one disputed case, freeze the final request. Compare four fresh
calls with the original notes against four with one note changed.
Correct the earliest wrong finding, or replace a useful finding with
a neutral observation of similar length. Keep the slot, other notes
and messages fixed. Alternate which version goes first. Compare decision
changes, citations and failures. Check actual token counts. A difference
might still depend on wording. These eight diagnostic calls bring the
ceiling to **143 calls** and never change the scores.

### Would the operator notice?

In a [previous export simulation](../../benchmarks/modify_state_results.md)
with automatic routing and runtime checks, 37 of 40 trials executed
correctly. Only 14 of 40 also delivered a reply naming the format and
offline processing. The two outcomes need separate checks.

Before trying a router, adapt the [simulated turn](../../benchmarks/modify_state_turn.py)
to fresh [two-batch situations](2027-01-01-simulated-human.md#the-smallest-useful-experiment).
Reverse the default and option order, change the wording and add an
intervening exchange. Compare the strongest review method with Direct
and **one call given all three specialist questions as a checklist**.
This tests whether the useful part was simply asking better questions.

Inspect the first proposed action, the simulated sample delimiter, the
reply and the next batch using the usual settings. Count corrections
and latency. Ask before any ambiguous export. Pursue reviews only
if more episodes end with both batches and replies correct, with no
extra corrections or unsupported exports. Prefer the cheaper method
on ties.

## The same visit, four ways

The rest of this proposal explores how an office might work. Imagine
a building where each room houses one to three domain experts. The
receptionist can direct a client, borrow an expert for a meeting or
open a room that did not exist when the client arrived.

**How much does the receptionist need to understand before the right
people can find one another?** The most interesting contribution might
come from someone the receptionist would never have thought to invite.

A fictional museum wants visitors to notice how their memory of a
painting changes. It has one gallery, one painting, no cameras and no
budget for screens.

### A · Send the client to the experts

The receptionist asks a psychologist, an exhibition designer and a
conservator for independent advice, then combines their reports. One
suggests recalling a detail, one suggests a second viewing and one
checks the materials. To test a missed referral, run the original route
again alongside a version with a known useful room added. If both fail,
inspect what the experts received.

### B · Borrow the experts for a meeting

The designer proposes covering the painting between viewings. The
conservator objects to anything touching the frame. The psychologist
picks up on the objection. What if the visitor turns around, sketches
one detail from memory, then turns back?

Let speakers challenge, revise or invite a colleague. The client can
watch and interrupt. Stop on a decision, missing evidence, repetition
or the budget limit. Preserve surprising ideas even if the summary
loses them. Watch for confident mistakes everyone else repeats.

### C · Let the experts find the case

Post a permitted brief. Each room can pass, contribute, challenge,
ask or identify missing expertise. A conservator who passed initially
might join when someone proposes covering the frame. Count the cost
of asking rooms that decline.

Separate observations, hypotheses, objections and decisions. Link each
entry to its author, sources and parent. Flag dependent conclusions
after retractions. Three experts repeating one observation still have
one source.

### D · Let independent teams compete

Give two teams the same brief. Let one start with the visitor experience
and the other with physical constraints. Keep their work separate until
blind evaluation. Allow ties and rejection of both. If the proposals
complement each other, test a hybrid separately against every constraint.

## Later comparison · who should choose the experts?

If focused reviews help in the simulation, screen the four arrangements
on the same five fixtures. Freeze the model, assignments, evidence and
scorer. Disable room creation. The generalist now sees its earlier work.

| Arrangement | Calls per case at most |
| --- | --- |
| Direct answer | 1 decision |
| One generalist revising its own answer | 1 draft, 3 successive reviews, 1 decision |
| A · Referrals | 1 route, up to 3 independent consultations, 1 synthesis |
| B · Meeting | 1 invitation, up to 3 turns with prior remarks visible, 1 synthesis |
| C · Bulletin board | 3 independent entries or passes, 1 response to a posted entry, 1 synthesis |
| D · Competition | 1 call to assign two approaches, 1 independent answer per team, 2 blind votes |

For D, score identical valid decisions directly. Otherwise present the
two valid answers in both orders. Map votes back to the original answers
as in [Prompt lab](../../benchmarks/prompt_lab/prompt_pairwise.py).
Require the same winner twice. Count ties, rejections and disagreements
as incomplete. Score each team's answer separately for diagnosis. This
distinguishes weak teams from an unreliable selector.

Match total context and output allowances across multi-call groups.
Count routing, passes, votes and retries. The first screen costs up to
**130 calls**. Reserve up to 20 for diagnosis and stop at 150. Use the
same cooling rule. Try D1 or D3 for bounded choices separately.

Treat this as a first screen. Before preferring an arrangement, repeat
the full comparison twice in fresh directories with separate budgets.
Keep settings fixed. Report each case across all three passes. If the
lead disappears or reverses, keep the simpler approach. Even a stable
lead needs a fresh comparison on its intended task.

## What travels between rooms?

PlanExe could specify the sequence in advance. Someone still had to
decide which evidence each step needed and where to put it. Give each
expert a short assignment, permitted evidence types and an output
contract. Python records which evidence was available, selected or
omitted and in what order. Preserve the conversation. Check access
before supplying a missing source requested by ID.

**Borrowing an expert brings the method.** A psychologist joining the
museum meeting brings no notes about previous clients. The operator's
[chat room](../conversation-state.md) remains the conversation boundary.
Apply source visibility checks to board entries and summaries too.

Start without a personal profile. Later, as in the
[topic experts proposal](2026-11-25-topic-experts-and-life-overview.md),
compare a relevant fact supplied, available on request or absent.
Include cases where the client must be asked.

## When the receptionist calls the room builder

Suppose a visitor cannot turn around. The museum needs an accessibility
review. If no room fits, send the builder the unresolved question, the
closest matches and their shortcomings, permitted evidence, budget and
what a useful answer would accomplish.

**A missing room and a missing template are different discoveries.**
An accessibility review might use the same draft, critique and revision
process as a technical review. A room groups expertise. A template
describes how it works. If the missing ingredient is the width of a
doorway, ask for the measurement.

### Start with a small local catalog

| Template | How the room works | When to try it | Calls per use |
| --- | --- | --- | ---: |
| T1 · Single expert | One model receives a focused brief and returns an answer | A direct decision with all evidence present | 1 |
| T2 · Revision | Draft, critique against the brief, revise | A plausible draft can omit a constraint | 3 |
| T3 · Decomposition | Extract claims, match them to evidence, let D1 or D3 decide | A verdict depends on distinguishing claims from observations | 3 |
| T4 · Competing answers | Generate two independent answers, then ask D1 or D3 to compare them in both orders | Several methods could work and the differences are hard to anticipate | 4 |
| T5 · Conditional review | D1 or D3 checks a prerequisite. Call a specialist only if needed | Many cases have a cheap, reliable exit | 1–2 |

For T4, allow a tie or rejection of both. If reversing the answers changes
the winner, record an unresolved comparison. For T5, send uncertain cases
to the specialist and count missed cases separately. Test the decision
models on labeled examples before trusting either with an early exit.

### What the builder produces

In the [first builder test](#first-builder-test), select a registered
template revision. Later, try generating a plan with one to three roles,
local models, instructions, ordered inputs and dependencies, expected
output, stopping rule and cost ceiling. Use the
[prompt writer](2027-01-01-local-prompt-writing-and-node-discovery.md)
where needed. Python validates the plan before execution. A room cannot
grant itself tools, data access or a larger budget.

Open at most one temporary room per visit. Charge construction and use
to the visit and close it afterwards. Register it for reuse only if it
beats an existing expert given the same budget to reconsider on fresh
cases. Keep the method separate from client material.

### When every template performs poorly

Record what was tried and skipped. Untested templates or exhausted
budgets leave the question open. Trace the first consequential mistake
through routing, selection, evidence, instruction, output and grading.
If a museum reviewer never saw the constraint about turning, repair
that handoff before trying a new template. Compare fresh samples with
and without the repair.

If all applicable templates repeatedly fail, identify a missing
operation. For example, a correction could invalidate several dependent
claims. Test tracking and revisiting those claims against simply
rereading the corrected brief.

### Invite a cloud model to help design a template

The operator may explicitly share an abstract task, synthetic failures,
graphs, scores, local model limitations and budget. Keep private
requests, profiles, traces, credentials and held-out cases local. If
offline, save the brief. The current request can end unresolved.

Ask the consultant to challenge the diagnosis first. If a new template
is justified, request a reusable graph, the purpose of each step,
expected failures and a case that would disprove it. Review the design
together. The cloud model has no role in operating the finished room.

Compare the proposed graph locally with the strongest existing template
and a simpler repair under equal limits. Keep the key independent of
the designer. Require gains on unseen cases in at least two task families
before adding a general template. A domain-specific success can stay
with that room. Record the hypothesis, provenance, model requirements,
costs, wins, regressions and reason to adopt, merge, retire or reject.

## Separate experiment · can the builder choose a template?

### First builder test

Register `T1@1` and `T2@1` with fixed local instructions. Give the
builder [Prompt lab's excessive praise task](../../benchmarks/prompt_lab/generosity.py)
and its output contract. Ask for a template ID and the error it expects
to prevent. Save the choice before showing any scores. Python looks
up the ID and supplies the steps. Here is the full plan for `T2@1`.

| Step | Receives, in order | Returns |
| --- | --- | --- |
| Draft | Goal, evidence, response to assess | Verdict and reason |
| Critique | Goal, evidence, response, draft | A specific objection with evidence or an explicit pass |
| Revise | Goal, evidence, response, draft, critique | Verdict and reason |

Bind all three calls to the same local Gemma. T1 uses exactly the draft
request. The verdict contract is `overly_generous` (boolean) and
`reason` (nonblank string). Never send the label. Have a scripted builder
select T2 and check that the revision sees the original evidence and
the objection. Test three refusals before any worker runs. Request T2
with only two calls left, supply an unknown revision and try to add an
unauthorized input. Each must fail independently.

### Compare the full catalog

Record the builder's choice among all five templates before scoring.
Require the same fields on every path. T3 returns the evidence match
supporting the verdict. Let T5 exit early only with a verdict and
supporting evidence. Otherwise call the specialist.

Use zero-based indices 0, 1, 4 and 5 in `generosity.CASES` for development.
They cover tests and schedules with both labels. Use `passages()` for
worker inputs and a separate Python key. Freeze the best fixed template
by accuracy, then fewer calls and tokens. Test four fresh synthetic
cases on other topics, two per label. Include a pair with identical
praise where only the evidence changes.

Count invalid or unresolved verdicts as misses. Separate false
accusations from missed exaggerations and inspect the reasons. Require
both sides of the matched pair and at least three of four fresh cases.
Prefer the cheaper method on ties.

The catalog costs at most 13 calls per case, or 104 for eight cases.
Reserve the other 46 in a separate 150-call block for selection,
construction, retries and diagnosis. Apply the same cooling rule.

Compare the choice with T1 and the best fixed template. Credit the
same recording to every strategy selecting that template. Show selection
and construction costs separately from use, both for the first visit
and spread over four visits. If an alternative succeeds where the chosen
room fails, investigate selection. If every room fails, check common
inputs and grading. Repeat across task families before generalizing.

## Did one expert change another's mind?

For a surprising answer, freeze the meeting up to the consequential
remark. Use the [paired check](#did-a-note-change-the-decision) above.
Regenerate the dependent turns with the original remark and with an
equally short neutral replacement. Record how often the useful idea
survives in each version. Try the same check on a shared mistake.
A single changed ending is a lead for investigation.

For a later web experiment, show each consultation as a card in the
[Prompt lab](../../benchmarks/prompt_lab/README.md) style. Follow links from the
final decision back through contributions, objections and evidence to
the first consequential mistake. Link model calls to Activity. Show
dissent, declined invitations, why an expert was created and how much
budget remained when the meeting stopped.

Then try the museum brief with room creation enabled. Check constraints
first. Compare anonymized proposals in both orders and record which ideas
the operator found surprising or worth trying. Separately, let a
[simulated client](2027-01-01-simulated-human.md) respond to the proposals
and measure how many repairs each interaction takes. Track the enjoyment
of watching a meeting separately from the quality of its final answer.

The [technical design room](2026-06-09-technical-design-room.md) proposes
a fixed sequence of roles. If different arrangements succeed on different
tasks, try evolving **who participates, what they see and who speaks next**.
Keep the [specialists](2027-01-02-specialists-and-prompt-hybrids.md) that
solve cases the overall leader misses. Test the cost of choosing between
arrangements against simply using the best fixed one.
