# An office building of domain experts

**2027-01-02 · Research proposal.** The four arrangements below have
not been compared in RainBox. No live assistant or room settings change.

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

## Open a room when the building lacks a skill

Suppose a visitor cannot turn around. The meeting requests an accessibility
review. Record the unresolved question, the evidence behind the request,
why the current rooms cannot answer it and what would count as a useful
contribution. A room can begin with one specialist and host up to three.
A single local model can fill several roles in separate calls.

1. Check for an existing expert. If a necessary fact is missing, ask for
   it. Inventing an expert cannot establish the dimensions of the gallery.
2. If a method is missing, use the [prompt writer](2027-01-01-local-prompt-writing-and-node-discovery.md)
   to draft a temporary specialist. Give it only the relevant constraints.
   A generated title conveys no credentials, extra permissions or tools.
3. Allow one new room per case initially. Charge its design and consultation
   to the case. Close it afterwards. Keep its instructions and trace for
   evaluation separately from any client material.
4. Replay from the request with three alternatives on the same budget.
   Create the specialist, let an existing expert reconsider, or spend the
   calls checking the evidence. Reuse the specialist only if its method
   helps on fresh cases. Retire duplicates and record why.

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
Hide the answer key. Require the selected format or clarification, the standing preference,
and the source message IDs. Check all three. A correct guess based on a
superseded instruction fails. Vary wording and reverse the default in
fresh cases before drawing conclusions.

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
Count routing, passes, grading by a model and retries against each limit. Five cases cost at
most **130 calls** for the table. Reserve up to 20 for diagnostic replays.
Stop at 150, cool for 60 seconds after every ten calls and allow manual
Stop throughout. Record incomplete cases. The Python answer key costs
no model calls. Later test D1 or D3 for bounded routing decisions.

The second control matters. If one generalist catches the same mistakes
by rereading, the extra opportunity to reconsider may explain the gain.
Compare exact successes, unnecessary clarifications, regressions, calls,
tokens and elapsed time per case. Five cases can expose a failure. They
cannot establish a winning organization.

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
