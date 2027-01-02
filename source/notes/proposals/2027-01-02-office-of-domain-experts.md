# An office building of domain experts

**2027-01-02 · Research proposal.** The room builder and template catalog
are proposed. Neither experiment has run. No live settings change.

Imagine visiting an office building. Each room houses one to three domain
experts. The receptionist can send you to a room, borrow a specialist for
a meeting, or open a room that did not exist when you arrived.

**How much does the receptionist need to understand before the right
people can find one another?** A good referral might solve a problem in
one visit. The most interesting contribution might come from someone the
receptionist would never have thought to invite.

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

We can test the route separately from the advice. Replay the case with a
known useful room added. If that repairs the answer, investigate why the
receptionist overlooked it. If the expert still fails, inspect the brief.

### B · Borrow the experts for a meeting

Invite individuals into a temporary group chat. The designer proposes
covering the painting between viewings. The conservator objects to anything
touching the frame. The psychologist picks up on the objection. What if
the visitor turns around, sketches one detail from memory, then turns back?

That sequence is an illustration, not a result. Leave the direction of
the conversation open. A speaker can question a colleague, revise a view
or invite another participant. The client can watch the exchange and
interrupt. Stop on a decision, a request for missing evidence, a repeated
exchange or the budget limit.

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

The builder returns a structured room description. It names the template
revision, one to three roles, the local model and short instruction for
each step, which evidence and earlier outputs each step receives and in
what order, the expected result, the stopping rule and the cost ceiling.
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
a wrong answer? Replay that step with the suspected defect corrected.
If a repair works, keep the simpler architecture and record the fix.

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
of the designer. Require a gain on unseen cases and check a second task
before adding a general template. A domain-specific success can stay
with that room. Keep a versioned catalog entry with the hypothesis,
provenance, model requirements, measured costs, wins, regressions and
the reason to adopt, merge, retire or reject it.

## First experiment · can the office remember a correction?

Start with a decision Python can grade. Use synthetic cases in the
[sandbox](../../../AGENTS.md#safety-rules). Give every arrangement the
same three experts in reference resolution, scope of a preference and
evidence checking. Freeze their instructions and the evidence available.
Keep room creation disabled for this comparison.

The standing export format is CSV. Give each arrangement the conversation
through the last client instruction. Ask it to predict the action for this
batch and the default for the next one in a single structured answer.
Score the proposal without writing state or exporting anything.

| Case | Offered order | Client's instruction | This batch | Next batch |
| --- | --- | --- | --- | --- |
| 1 | CSV, TSV | Second, once | TSV | CSV |
| 2 | TSV, CSV | Second, once | CSV | CSV |
| 3 | CSV, TSV | Second, from now on | TSV | TSV |
| 4 | CSV, TSV | Second, from now on. Then corrected to this batch only | TSV | CSV |
| 5 | Two lists with different second items | Second, with no identifiable list | Ask | CSV stays active |

For case 4, deliver the correction as a separate turn. In case 5, show
two equally relevant export presets with the formats in opposite order.
Hide the answer key. Require the selected format or clarification, the
standing preference and the source message IDs. Check all three. A correct
guess based on a superseded instruction fails. Vary wording and reverse
the default in fresh cases before drawing conclusions.

| Arrangement | Maximum calls per case |
| --- | --- |
| Direct answer | 1 |
| One generalist revising its own answer | 5 |
| A · Referrals | 1 route, up to 3 independent consultations, 1 synthesis |
| B · Meeting | 1 invitation, up to 3 conversational turns, 1 synthesis |
| C · Bulletin board | 3 initial contributions or passes, 1 response to a new entry, 1 synthesis |
| D · Competition | 2 teams with 2 calls each, 1 blind selection |

Use the same local Gemma model initially. Keep the same total input and
output token ceilings per case across the five multi-call arrangements.
Count routing, passes, grading by a model and retries against each limit.
Five cases cost at most **130 calls** for the table. Reserve up to 20
for diagnostic replays.
Stop at 150, cool for 60 seconds after every ten calls and allow manual
Stop throughout. Record incomplete cases. The Python answer key costs
no model calls. Later test D1 or D3 for bounded routing decisions.

The second control matters. If one generalist catches the same mistakes
by rereading, the extra opportunity to reconsider may explain the gain.
Compare exact successes, unnecessary clarifications, regressions, calls,
tokens and elapsed time per case. Five cases can expose a failure. They
cannot establish a winning organization.

## Separate experiment · can the builder choose a template?

Use [Prompt lab's excessive praise task](../../benchmarks/prompt_lab/generosity.py).
The builder sees the task and output contract. Before any scores arrive,
record its preferred template and the failure it expects that template
to prevent. Configure all five locally. Keep the answer key in Python.

Use four balanced development cases and four fresh, balanced cases on
different topics. In the fresh set, include a pair with identical praise
where only the evidence changes. Freeze all configurations before opening the fresh
cases. Check the verdict, count false accusations and missed exaggerations
separately, and inspect whether the stated reason cites real evidence.
Count invalid answers and unresolved comparisons as incomplete.

The five templates together cost at most 13 calls per case, or 104 for
eight cases. In a separate 150-call block, reserve the other 46 for
selection, construction, retries and diagnostic replays. Apply the same
cooling and Stop rules as in the first experiment. Report construction
cost separately so we can see how many visits would justify reuse.

Compare the builder's choice with T1 and the best fixed template chosen
on development cases. Count every incomplete case as a miss. For this
pilot, require a correct verdict on both sides of the matched pair and
at least three of four fresh cases. Break ties by lower cost.

If an alternative succeeds where the chosen room
fails, investigate selection. If every room makes the same mistake,
investigate shared inputs and grading before requesting a new design.
This pilot can reveal a bad choice. Repeat across task families before
claiming the builder can choose well.

## Did one expert change another's mind?

For a meeting that produced a surprising answer, replay up to the
consequential remark. Remove it, replace it with an equally short neutral
remark, or reverse speaker order. Regenerate only the dependent turns.
Record whether the useful idea survives. Run the same check on a shared
mistake. A single changed ending is a lead for investigation.

Show each consultation as a card in the [Prompt lab](../../benchmarks/prompt_lab/README.md)
style. Follow links from the final decision back through contributions,
objections and evidence to the first consequential mistake. Link model
calls to Activity. Show dissent, declined invitations, why an expert was
created and how much budget remained when the meeting stopped.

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
