# An office building of domain experts

**2027-01-02 · Research proposal.** The office experiments have not run.
No live settings change.

Imagine visiting an office building. Each room houses one to three domain
experts. The receptionist can send you to a room, borrow a specialist for
a meeting, or open a room that did not exist when you arrived.

**How much does the receptionist need to understand before the right
people can find one another?** A good referral might solve a problem in
one visit. The most interesting contribution might come from someone the
receptionist would never have thought to invite.

**[Start with one correction](#start-with-case-4).** Can three specialists
catch a mistake that a direct answer and three general reviews both miss?
The [implementation plan](#implementation-order-and-acceptance-checks)
starts with nine calls to one local model. Routing and room creation
can wait until we know whether the assignments help.

## The same visit, four ways

A fictional museum wants visitors to notice how their memory of a painting
changes. It has one gallery, one painting, no cameras and no budget for
screens. A psychologist, an exhibition designer and a conservator occupy
different rooms.

### A · Send the client to the experts

The receptionist picks rooms and gives each a question. The psychologist
suggests recalling a detail before looking again. The designer suggests
a second viewing. The conservator checks the proposed materials. The
receptionist combines the reports.

Test the route separately from the advice. Run the original route again
alongside a version with a known useful room added. If only the latter
consistently repairs the answer, investigate why the receptionist missed
that room. If the expert still fails, inspect the brief.

### B · Borrow the experts for a meeting

Invite individuals into a temporary group chat. The designer proposes
covering the painting between viewings. The conservator objects to anything
touching the frame. The psychologist picks up on the objection. What if
the visitor turns around, sketches one detail from memory, then turns back?

Leave the direction of the conversation open. A speaker can question a
colleague, revise a view or invite another participant. The client can
watch the exchange and interrupt. Stop on a decision, a request for
missing evidence, a repeated exchange or the budget limit.

Part of the appeal is watching an unexpected idea develop. Preserve the
exchange even if the final summary loses the interesting part. Also watch
for a confident first speaker whose mistake everyone else repeats.

### C · Let the experts find the case

Post a short, permitted brief on a shared bulletin board. Each room can
pass, contribute a finding, challenge a claim, ask a question or identify
missing expertise. A new constraint can attract an expert who passed on
the original question. The conservator might only become interested when
someone proposes covering the frame.

Keep observations, hypotheses, objections and decisions distinct. Each
entry names its author, supporting sources and the entry it responds to.
If someone retracts a claim, flag conclusions that depended on it. Three
experts repeating one observation still have one source.

This tests whether experts recognize their own relevance better than a
central router does. Count the cost of asking rooms that decline.

### D · Let independent teams compete

Give two teams the same brief. Let one develop the visitor experience and
the other start from the physical constraints. Keep their work separate
until an evaluator sees both proposals without team identities. Allow a
tie or rejection of both. If the teams found complementary solutions,
try a hybrid in a separate trial and check every original constraint again.

## First experiment · can the office remember a correction?

Build a command-line benchmark under `source/benchmarks/`. Start with
arrangement A and fix the route in Python. Every specialist gets the
same synthetic conversation. Each call starts fresh. This tests whether
the model can use a correction in recent messages. Whether
[room memory](../conversation-state.md) saves it is a separate question.

### Start with case 4

The client changes their mind about how long an instruction should last.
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

Ask for one JSON object with the same fields in every decision.

- `now` gives the format for this batch (`CSV` or `TSV`) or `ask` when
  clarification is necessary.
- `next` gives the default for the next export (`CSV` or `TSV`).
- `scope` gives the duration after any correction (`once` or `standing`).
- `sources` gives one message ID for each of four roles. The `offer`
  lists the options, `scope` settles the duration and `default` establishes
  the default for the next export. Tell every decision maker explicitly
  that `choice` cites the message **attempting** to select an option,
  even when `now` is `ask`.

### Make three predictions in nine calls

| Group | Independent reviews | Final decision | Calls |
| --- | --- | --- | ---: |
| Direct | None | Messages alone | 1 |
| Generalists | Three reviews of the whole decision | Messages and three notes | 4 |
| Specialists | One review each of reference, scope and evidence | Messages and three notes | 4 |

Direct gives a one-call baseline. Match the two review groups on model,
call count and token limits. Change only the review assignments between
them. Measure what they actually spend.

| Assignment | Question for the reviewer |
| --- | --- |
| General | What must the decision maker consider to answer the whole request correctly? |
| Reference | Which option does the request identify, and is the list it refers to clear? |
| Scope | Which instructions apply to this batch and which apply to future batches? |
| Evidence | Which parts of earlier messages still support a decision and which have been superseded? |

Give each reviewer the task and the original ordered list of
`{id, role, text}` messages. Each returns a short JSON note such as
`{"finding":"The correction changes only the duration.","sources":["m3","m4"]}`.
Keep examples out of prompts. Reviewers cannot see one another's notes.

Give the final call the original messages and the notes in slot order
without author names. For Direct, pass an empty list. Use the same final
prompt throughout. Treat notes as suggestions and cite original messages.
Keep case numbers, group names, other predictions and grades out of prompts.
Never execute an export, update state or read a real conversation.

Use [`prompt_ab.request` and `fields`](../../benchmarks/prompt_lab/prompt_ab.py)
with local `gemma4:e4b-mlx`, structured output, no tools, temperature 0.3
and a 4,096-token context. Request seeds 1999, 2000 and 2001 by review
slot in both groups and 2002 for each final call. Start with `num_predict`
of 128 per review and 192 per decision.

### What can we reproduce?

[Prompt lab](../../benchmarks/prompt_lab/prompt_interpret_results.md#did-the-edit-help)
sent Gemma the same insertion request twice. The request hash and seed
2002 matched. The first edit used “critical” and the second used “deep”.
**A seed records a requested setting.** Matching seeds guarantee neither
identical responses nor independent samples.

Differences in the order of numerical operations can change rounding.
An update to Ollama or to Apple's Metal framework could change the
calculation. The two responses alone cannot tell us why they differed.

- **Offline replay** feeds saved responses and failures to the same
  scorer. The same journal and scoring rules must give the same grades
  and recorded costs, even on a machine without the model.
- **Fresh inference** sends a new request and records a new observation,
  even when every input matches. A fresh visit regenerates its notes.
  If a note changes, the final call has different input. To measure
  variation in that call alone, resend its complete saved request,
  including the original notes.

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

In all five keys, `offer` is m2 and `choice` is m3, the message containing
the selection instruction. In case 5 the duration is clear even though
the preset is missing. In case 2 a mistaken permanent change would
produce the right two formats. Scoring scope separately catches it.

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

Check cases 1 and 2 together. Reversing the list must change only the
current format. In cases 3 and 4 the correction must preserve the choice
and restore the old default.

### Implementation order and acceptance checks

The files and commands below are proposed. The benchmark needs no
database, running RainBox instance, web page or agent processes.

1. **Write the scorer** in `benchmarks/office.py`. Keep messages separate
   from the hand-written keys. In `benchmarks/test_office.py` accept all
   five keys. Then change only the duration in case 2, cite m3 for scope
   in case 4 and guess a format in case 5. Check the three distinct errors.
2. **Run one case with scripted replies.** Implement
   `visit(messages, arm, call)` in `office.py`. Pass in a function
   `call(label, body)` that returns text, as in [Prompt lab's tests](../../benchmarks/prompt_lab/test_prompt_tree.py).
   Grade outside the visit. Verify the 1 + 4 + 4 call sequence and who
   sees each note. Changing a hidden key must leave all requests identical.
3. **Record and replay** in `benchmarks/office_probes.py`. Reuse
   [`record_call` and the journal pattern](../../benchmarks/prompt_lab/prompt_tree.py).
   Schedule Direct, Generalists and Specialists for case 4 first, then
   repeat for 1, 2, 3 and 5. The full run has **15 decisions and a ceiling
   of 45 calls**, including the initial nine.
4. **Test failures** with fake transport and clock. Inject an unknown ID,
   a truncated note and a timeout. Check that dependent calls are skipped.
   Resume after nine calls and verify one more call before cooling.
   Replay with networking disabled. Reject changed requests, missing
   results for completed steps and unexpected records.
5. **Test variation** with a fake model that returns different decisions
   for two identical requests. Both fresh attempts must reach the fake.
   Replay must recover both decisions in order with zero calls. Key
   recordings by run and attempt ID. A request hash checks the input
   and must never collapse two observations.

After implementation, run these checks from `source/` in the
[sandbox](../../../AGENTS.md#safety-rules).

```sh
export DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude
venv/bin/python -m pytest -q benchmarks/test_office.py
run=$(mktemp -d)
venv/bin/python -m benchmarks.office_probes --live "$run"
venv/bin/python -m benchmarks.office_probes --replay "$run"
# Continue only after checking that no case 4 output was truncated.
venv/bin/python -m benchmarks.office_probes --live "$run" --all
venv/bin/python -m benchmarks.office_probes --replay "$run"
```

**Inspect case 4 before `--all`.** Save the raw baseline before editing
any prompt. Compare each output token count with its limit. Separate
`done_reason=length` from malformed JSON, timeouts and valid but wrong
decisions. If a call hit the length limit, keep the miss and stop this
run. In a separate nine-call check, double only the affected limits
for all groups. Keep the prompts fixed. Report both attempts separately.
One successful repeat cannot establish that the higher limit helped.

Only `--live` may contact Ollama on loopback. Verify the model is local.
Extending a run reuses its recorded prefix. For a fresh repeat, use
a new directory. Refuse to append live calls if the model digest,
runtime, hardware, fixtures, prompts or inference options have changed.
Record unavailable details as unknown. After an Ollama or OS update,
run the unchanged baseline again before testing a design change.

| Private file | Contents |
| --- | --- |
| `model.json` | Run ID, model and digest, Ollama version, inference backend and version if known, OS build, chip, code revision, fixture and prompt fingerprints, run limits |
| `calls.jsonl` | Start record with attempt ID, case, group, step, parent IDs and exact request. Finish record with the same ID, raw response or error, stop reason, seconds and input/output tokens |
| `result.json` | One row per case and group, linked attempt IDs, prediction, expected answer, field checks, status and cost totals |

Write the start record before dispatch. Ctrl-C must stop during a call
or cooling break. Charge unfinished attempts and mark them incomplete
on resume. [Wait 60 seconds](../../../AGENTS.md#local-models) after every
ten attempts before sending another, including across restarts. Replay
checks labels and bodies in order and recomputes the report from the
journal. Keep raw records local. As with [Prompt lab's CLI](../../benchmarks/prompt_lab/README.md#finding-a-call-in-activity),
leave Activity untouched.

### What would justify another experiment?

The proof of concept is complete when the scripted checks pass and
offline replay reproduces the full comparison, even if Direct wins.
Show the five cases side by side. Report both kinds of accuracy,
unnecessary questions, missed ambiguity, wrong future defaults and
incomplete visits by cause. Report calls, tokens and elapsed time with
cooling time separate.

**The pilot stops at 45 calls.** One decision moves a group’s score by
20 percentage points. If Direct solves all five, try harder cases. If
generalists match specialists, extra attempts could explain any gain
over Direct. Neither result establishes a reliable ranking.

Count a repair when a control misses a decision and the specialists
get it right. A regression is the reverse. If the specialists repair
more than they break against **each** control, introduce no new wrong
defaults and ask on case 5, test whether that lead survives repetition.

1. **Repeat the whole comparison twice** in fresh directories. Hold
   the environment, messages, prompts, seeds and schedule fixed.
   Include every case and every miss. The original and two repeats
   cost at most **135 calls**. Report different environments separately.
2. **Report variation by case.** For each group, show how many of the
   three attempts got the decision right and how many were exact.
   List alternative decisions and failures. Flag cases where only
   citations changed. These are still five situations. If either repeat
   fails any of the three conditions above, report the lead as unstable.
3. **Test transfer separately.** If the lead holds, try new cases with
   changed wording, standing formats and message IDs. Rotate role seeds
   and group order in a separate check. Later, compare the proposed
   action and actual reply in a [simulated turn](../../benchmarks/modify_state_turn.py).

### Did a note change the decision?

For one disputed case, freeze the original final request. Compare four
fresh calls with the original notes against four with only the first
wrong note corrected. If all notes were sound, remove the relevant
one to see whether it mattered. Alternate which version goes first
within pairs. Count decision changes, citation changes and failures
on both sides. If the original often succeeds again unchanged, the
apparent repair may be ordinary variation.

Keep these eight diagnostic calls outside the scores. With three full
passes the ceiling is **143 calls**. Apply the same cooling rule across
directories. A pilot stopped for truncation ends with the separate
limit check. Never splice its results into a complete run.

## Later comparison · who should choose the experts?

If the assignments help, compare all four arrangements on the same
five cases. Freeze the model, three assignments, evidence, decision
schema and Python scorer. Keep room creation off. Use the two controls
below in this separate run. The generalist now sees its earlier work.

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

Give the five multi-call arrangements the same total context and output
allowances. Count routing, passes, votes and retries. Five cases cost at
most **130 calls**. Reserve up to 20 for fresh diagnostic calls. Stop at
150 and apply the same cooling and interruption rules. Report actual
cost alongside results. Try D1 or D3 for bounded choices separately.

## What travels between rooms?

PlanExe could specify a sequence of steps in advance. Someone still had to
decide which upstream information each step needed and where to put it.
A tiny system prompt moves some of that work into context construction.

Give each expert a short assignment, a list of permitted evidence types
and a small output contract. Python assembles the actual context. Record
which evidence was available, selected, omitted and in what order. Keep
the original conversation intact. An expert can ask for a missing source
by ID. Code checks access before supplying it.

**Borrowing an expert brings the method.** A psychologist joining the
museum meeting brings no notes about previous clients. An office room is
a grouping of expertise. The operator's [chat room](../conversation-state.md)
remains the boundary for the conversation. Apply the same visibility
checks to derived board entries and meeting summaries as to their sources.

The [topic experts proposal](2026-11-25-topic-experts-and-life-overview.md)
asks how to make personal knowledge available. First try this experiment
with no personal profile. Later, compare the same decision with a relevant
fact supplied, available on request, or absent. Include cases where the
correct response is to ask the client.

## When the receptionist calls the room builder

Suppose a visitor cannot turn around. The museum meeting needs an
accessibility review. The receptionist checks the directory. If no room
covers the request, it sends the builder the unresolved question, the
closest matches and why they fell short, the permitted evidence, the
available budget and what a useful answer would accomplish.

**A missing room and a missing template are different discoveries.** An
accessibility review might fit the same draft, critique and revision
process as a technical review. The builder can open a new room without
inventing a new way to work. If the missing ingredient is the width of
a doorway, ask for the measurement.

The four arrangements above describe how people across the office work
together. A template describes how one room produces its contribution.
The receptionist can borrow one expert whose answer takes several calls.

### Start with a small local catalog

Try five templates within a working range of three to ten. Keep the
builder itself simple at first. Python supplies the catalog and enforces
the limits. A local model selects a template and explains its choice.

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

In the [first builder test](#first-builder-test), the builder only chooses
a catalog entry. Later, let it propose a full room description. Name the
template revision, one to three roles, the local model and instruction
for each step, the evidence and earlier outputs in delivery order, the
expected result, the stopping rule and the cost ceiling.
Use the [prompt writer](2027-01-01-local-prompt-writing-and-node-discovery.md)
where a role needs new instructions. Python validates the description
against the template, available models and access rules before execution.
The room cannot grant itself tools, data access or a larger budget.

For the museum, T2 might give a designer the brief, give a reviewer the
draft and the visitor's constraints, then return the specific objections
to the designer. If the reviewer never saw the constraint about turning,
repair that handoff before trying a different template.

Open at most one temporary room during a visit. Charge construction and
use to the visit. Close it afterwards. If the task recurs, compare the room
with letting an existing expert reconsider or check the evidence again
on the same budget. Register a reusable room only after it helps on fresh
cases. Keep the method separate from the client's material.

### When every template performs poorly

Run the catalog comparison offline. Decide in advance what counts as an
acceptable result, which mistakes disqualify an answer and what the task
can afford. Keep a record of each template tried and why any was skipped.
An untested template or an exhausted budget leaves the question open.

Trace the first consequential mistake. Did the receptionist miss an
existing room? Did the builder choose poorly? Did the expert lack evidence,
misread a sound brief or receive an unusable prompt? Did the judge reward
a wrong answer? Compare fresh samples of the unchanged step and the
proposed repair with the same upstream evidence. If the repair holds
up, keep the simpler architecture and record the fix.

If every applicable template still fails repeatedly, describe the shared
failure and the operation the catalog seems to lack. For example, every
room might notice a correction yet leave earlier conclusions in place.
A candidate template could track which claims depend on the corrected
fact and revisit only those claims. Test whether that helps more than
simply rereading the corrected brief.

### Invite a cloud model to help design a template

The operator can review and explicitly share a research brief with a
frontier model. Use an abstract task, synthetic reproductions, failed
graphs and their scores, local model limitations and the inference budget.
Keep private requests, profiles, raw traces, credentials and held-out
cases local. If offline, save the brief for later. The current request
can end with a qualified answer or an explicit unresolved question.

Ask the consultant to challenge the diagnosis first. Could an existing
template handle the task? If a new one is justified, request a reusable
graph, the purpose of each step, expected failure modes and a case that
would disprove the idea. Review the design together. The cloud model
has no role in operating the finished room.

Run the proposed graph locally against the strongest existing template
and a simpler repair under equal limits. Keep the answer key independent
of the designer. Require gains on unseen cases in at least two task
families before adding a general template. Success on export corrections
alone tells us little about judging praise or designing an exhibition.
A domain-specific success can stay with that room. Keep a versioned
catalog entry with the hypothesis, provenance, model requirements,
measured costs, wins, regressions and the reason to adopt, merge,
retire or reject it.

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

Register all five templates and record a new choice before scoring.
Require the same two output fields on every path. For T3, return the
evidence match supporting the chosen verdict. Allow T5 to exit
early only when the check supplies a verdict and supporting evidence.
Otherwise call the specialist. Never add an uncounted writing step.

Use zero-based indices 0, 1, 4 and 5 in `generosity.CASES` for
development. They cover tests and schedules with both labels. Use
`passages()` for the worker inputs. Score predictions against a separate
Python key so fresh inputs need no lookup in the demo array.

Freeze the configurations and select the best fixed template by
development accuracy. Prefer fewer calls, then fewer tokens on ties.
Open four fresh synthetic cases on other topics, two per label. Include
a pair with identical praise where only the evidence changes. Check the
verdict, count false accusations and missed exaggerations separately,
and inspect whether the reason cites real evidence. Count invalid
answers and unresolved comparisons as incomplete.

The five templates together cost at most 13 calls per case, or 104 for
eight cases. In a separate 150-call block, reserve the other 46 for
selection, construction, retries and fresh diagnostic calls. Apply the
same cooling and interruption rules as in the first experiment.

Compare the builder's choice with T1 and the best fixed template chosen
on development cases. Use the same recorded template outcomes for all
three comparisons. If the builder selects T1, score that same T1
recording once and credit both strategies with its result. Show
selection and construction calls, tokens and latency separately from
running the room. Include them in the first visit and show the cost
per visit if the same room handles all four fresh cases.

Count every incomplete case as a miss. For this pilot, require a correct
verdict on both sides of the matched pair and at least three of four
fresh cases. Prefer the cheaper method on ties.

If an alternative succeeds where the chosen room fails, investigate
selection. If every room makes the same mistake, investigate shared
inputs and grading before requesting a new design.
This pilot can reveal a bad choice. Repeat across task families before
claiming the builder can choose well.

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
