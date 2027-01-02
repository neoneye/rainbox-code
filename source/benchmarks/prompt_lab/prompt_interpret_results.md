# Can Gemma improve a psychological reading of project prose?

**2027-01-01 · Experiments 3–5.** The revision writer identified a real
weakness, yet none of its four proposals won promotion. Two lost in both
orders and two had mixed results. Keep SP1 as the experimental baseline.
The final comparison did not establish that SP1 beats the raw task brief.

These experiments used the [first six passages](fixtures/interpret_passages.json), two or three
paragraphs each, copied from project documentation with whitespace
normalized. They include RainBox design proposals and “Why PlanExe exists”
from the PlanExe README. The source revision and filename accompany each
passage. No chat, diary, personal records or live assistant state were used.

We asked for a possible tension or motivation suggested by the **text**,
one exact quote of 2–12 words and a competing reading. These are hypotheses
about how to read design prose. They are weak evidence about real people.
A quote can be genuine while the inference drawn from it is wrong.

## 3 · Two prompts from scratch

Gemma wrote two prompts from the same brief at temperatures 0.1 and 1.0.
The first passage describes why remembering facts across chat rooms
can still leave an assistant unable to pick up interrupted work.

| Candidate | Selected passage fragment | What the worker inferred |
| --- | --- | --- |
| 0.1 | “each room is a silo.” | The narrator fears isolation and a loss of continuity. |
| 1.0 | “what keeps failing, what was settled.” | Incomplete context frustrates the pursuit of comprehensive knowledge. |

The judge scored the first answer 21 to 20, then tied them 23 to 23 in
reverse order. The lower temperature was the predetermined fallback for
two valid responses with no winner. That prompt became SP1.

**Review.** Both readings move quickly from a limitation of the software
to an emotion. A more specific question is why someone who already has
cross-room facts still needs a history of disputed decisions. The passage
distinguishes remembering a conclusion from understanding what remains
unsettled. Neither reading made much use of that distinction.

## 4 · Improve SP1 from an example

The improver saw SP1, the first passage and the corresponding SP1 response.
It predicted that tying the interpretation to the structure of the prose
would reduce generic emotional readings. It also predicted a possible
regression toward academic commentary. It wrote SP2 before seeing PlanExe.

On the PlanExe passage, **SP1** took “instead of a blank page.” as a clue
about overcoming inertia. It offered widening access to expertise as a
different motivation. **SP2** took “a structured first-pass plan” as a clue
about balancing complexity and accessibility. It described an incomplete
starting point, then offered the idea that the tool is only a preliminary
aid as the alternative.

The revision reduced emotional speculation on this example. Its two
readings largely repeated one another. The judge preferred SP1 by one
point in both orders. That is a narrow result on a single passage.

## 5 · Four attempts to improve the surviving prompt

Each round uses the previous passage and the surviving prompt's own output
as its example. It then tests the challenger on a different passage. No
judge ratings, rival responses or future passages go to the improver.
All revisions must beat both their parent and SP1 in both presentation
orders. When the parent is SP1 we run only one comparison. A challenger
also needs a prompt under 150 words, an answer under 120 words and a
verbatim excerpt of the required length.

Each pair below shows **SP1 / challenger** in that order even when the
judge saw the challenger first. Each side can score 30 points.

| Revision | New test passage | Proposed change | SP1 shown first | Challenger shown first | Outcome |
| --- | --- | --- | ---: | ---: | --- |
| SP2 | Why PlanExe exists | Tie significance to structure | 22 / 21 | 23 / 22 | SP1 |
| SP3 | Storage of second opinions | Look for latent human dynamics | 21 / 24 | 19 / 19 | Inconclusive |
| SP4 | Simulated conversations | Adopt a systems metaphor | 22 / 18 | 18 / 18 | Inconclusive |
| SP5 | Chat compaction | Emphasize professional pressures | 24 / 18 | 26 / 21 | SP1 |

Because no proposal passed, all four are children of SP1. Treating them
as a sequence of inherited improvements would misrepresent the run.
SP4 illustrates another problem. It quoted “diverge. The first experiment”
across a sentence boundary. That passes a substring check but offers little
support for the actual interpretation.

The final unseen passage explains how an earlier lookup can change the
path of a later search. SP1 edged the direct brief 24 to 23, then tied
23 to 23. Its claim about a system driven by fear goes beyond the text.
The brief's quote was verbatim but exceeded twelve words. The score and
the mechanical check are separate observations.

## What happens if every revision is inherited?

We ran a separate diagnostic chain after seeing the failed first
revision. It always gives the next improver the most recent attempt,
including a losing one. The two runs share SP1 and SP2. **SP3 through
SP5 refer to different prompts in the two runs.** Each new analysis
uses the next passage. Only identical calls from the first recording
are reused, matching the label and entire request hash.

| Prompt in chain | Words | What the improver changed | Against parent | Against SP1 |
| --- | ---: | --- | --- | --- |
| SP1 | 94 | Initial fallback | — | — |
| SP2 | 76 | Explain the structure | Lost | Lost |
| SP3 | 77 | Look at word choice | Mixed | Mixed |
| SP4 | 85 | Read the system as a relationship | Won | Won |
| SP5 | 91 | Return to design constraints | Lost | Lost |

**The chain produced one local win beyond a rejected step.** On the
simulated-human passage, SP4 identified a tradeoff between avoiding
needless corrections and still seeking help when uncertain. That is the
specific design choice in the opening question. SP1 emphasized determinism
versus complexity. SP4 won 22–18 and 22–19 against SP1, and 24–18 and
22–17 against SP3. Its alternative about a “temporal lag in relational
understanding” is much less convincing. The win does not validate every
part of the analysis.

The next improver flagged overuse of metaphor. SP5 shifted back to
constraints and efficiency. It lost to both SP4 and SP1 on compaction.
On the final passage, SP5 used a 14-word quote and did not win consistently
against either the raw brief or SP1. The five prompts varied from 76 to
94 words. There was no steady growth in length or quality.

## Did the interesting result transfer?

We tested the chain's SP4 on the final passage after seeing the pilot
results. This [exploratory check](fixtures/interpret_followup.json)
reused the SP1 answer and added one fresh SP4 answer plus two grades.
SP4 won 22–21 in one order and tied 18–18 in the other. It also quoted
14 words. Its alternative referred to “hidden emotional truth” where
the passage discusses a logging blind spot. The relationship metaphor
that helped on conversations encouraged a strained reading here.

The first place to investigate is the revision that explicitly told
the worker to interpret technical prose as human relationships. SP4's
reviewer even predicted that it might invent motivations. That warning
was stored but had no effect on selection. A useful next experiment
would test each candidate on both a social and a technical passage before
promotion, asking an independent reader to flag unsupported inferences.

## Independent checks

We [regraded](prompt_interpret_judges.py) two fixed pairs with local
D1 3B and D3 4B after selection. These checks did not change the lineage.
The [recording](fixtures/interpret_decisions.jsonl) preserves all six
ratings per side plus a separate direct vote.

| Comparison | D1 direct votes | D3 direct votes |
| --- | --- | --- |
| PlanExe revision | SP2 then SP1 | SP1 both times |
| Final passage | Direct brief both times | Direct brief both times |

All eight top probabilities were below RainBox's 0.8 threshold. D1 and
D3 therefore abstained on both comparisons. Even agreement on the final
passage is weak evidence. Neither model evaluated the SP4 follow-up.

**Cost.** The [selection run](fixtures/interpret_pilot.json) took 30 calls,
the [diagnostic chain](fixtures/interpret_chain.json) added 26, the SP4
follow-up added three, and System One added eight. These 67 requests
include 59 generative calls. Accepted candidates can change future
comparisons, so the selection runner permits up to 42 calls per run.

## Follow-up

[Experiment 6](prompt_diverge_results.md) gives a different writer one to
three earlier prompts and tests whether changing the method improves the
answer while keeping the writer temperature fixed.

## Experiment 7 · Can the writer make one tiny edit?

The regular, divergent and tiny-edit revision writers now return the
same three fields. Old recordings replay with their original requests.

| Field | Meaning |
| --- | --- |
| `reasoning` | Brief justification for the proposed edit, tied to the observed answer |
| `new_system_prompt` | Complete replacement text sent to the worker |
| `confidence` | Predicted change on unseen passages relative to the parent |

Confidence is an integer. 1 means very likely worse, 2 likely worse,
3 uncertain or unchanged, 4 likely better and 5 very likely better.
The judge sees only the passage and anonymous answers. Confidence
never affects which prompt survives.

### What happened

We gave local Gemma 4 E4B the diagnostic chain's SP3 and the answer it
produced on the database passage. The first instruction asked for one
edit of up to three consecutive words. Gemma described replacing a word,
rated the proposal 5 and returned SP3 unchanged. The two workers gave
identical answers on both test passages and both comparisons tied.

We compared this instruction with a narrower request to insert one
word near the start and quote the edited phrase in the justification.
Both writers saw identical evidence at temperature 0.4. The table shows
what actually changed, with the writer's confidence in parentheses.

| Seed | Smallest edit | Insert one word |
| --- | --- | --- |
| 2002 | Unchanged (5) | “an analytical” → “a critical” (4) |
| 2003 | Unchanged (5) | “an analytical” → “a meticulous analytical” (4) |
| 2004 | Deleted “or motivation” (5) | “an analytical” → “a meticulous” (5) |
| 2005 | Replaced “tension” twice with “contrast” (5) | Added “subtle” (4) |

Keep the insertion instruction for further trials. It yielded four local
edits versus one, although only the last was literally one insertion.
The selection run requires a change within one span of at most three
whitespace-separated words on each side, allowing for article agreement.
It strips common leading and trailing words before checking the span.
An unchanged or oversized proposal cannot advance even if the judge
prefers its output. The check measures locality only.

### Did the edit help?

Repeating the seed 2002 insertion request gave the same request hash
but a different response. This time the writer changed “an analytical
interpreter” to “a deep analytical interpreter” and predicted 4/5.
It expected a stronger psychological reading. On the restart passage
the parent won 23–18 and 24–18 across the two presentation orders.
On conversation replay both orders tied 18–18. Neither worker violated
the length or quotation checks. Keep SP3. An edit that passes the size
check can still make the answer worse.

These trials took 25 calls including the original comparison, seven
additional writer samples and the recorded repeat. Gemma wrote, answered
and judged. Two passages cannot establish how well confidence predicts
improvement. The seed table summarizes the exploratory runs. Only the
final nine-call comparison below has a checked-in recording.

### Reproduce

From `source/`, replay the [paired trial](fixtures/tweak.json) offline.

```bash
venv/bin/python -m benchmarks.prompt_lab.prompt_diverge --replay benchmarks/prompt_lab/fixtures/tweak.json
```

For fresh inference choose one command and a new recording path. The
first compares one edit against SP3. The second runs four selection
rounds, keeping the parent whenever a proposed edit fails a check.

```bash
venv/bin/python -m benchmarks.prompt_lab.prompt_diverge --tweak --run /tmp/tweak.json
venv/bin/python -m benchmarks.prompt_lab.prompt_interpret --tweak --run /tmp/tweak-selection.json
```

## Experiment 8 · Can a hybrid outperform both parents?

The [hybrid writer](prompt_hybrid.py) gets two system prompts for the
same task. It looks for a useful instruction from each, then combines
them so that one compensates for a weakness of the other. It returns
`reasoning`, `new_system_prompt` and `confidence`. Confidence predicts
how the hybrid will perform relative to the stronger parent.

We chose SP1 for its attention to evidence and the diagnostic chain's
SP4 for its relationship analogy. SP1 survived the selection rounds.
SP4 beat SP1 and SP3 on simulated conversations but strained the analogy
on technical prose. Could a hybrid use that perspective selectively?

The writer saw only the two prompts and the task. We ran all three
prompts on the same [two passages](fixtures/diverge_passages.json)
from experiments 6 and 7. We compared the hybrid separately with each
parent, showing the anonymous answers in both orders. To pass, a distinct
hybrid under 150 words must win every comparison in both orders and its
answers must pass the quote and length checks. The judge never sees
the writer's prediction.

### Result

Gemma predicted **5/5** for its 85-word hybrid. The table shows the
hybrid's score first in both columns, out of 30.

| Passage | Opponent | Hybrid shown first | Hybrid shown second | Verdict |
| --- | --- | ---: | ---: | --- |
| Restart | SP1 | 18 / 22 | 18 / 18 | Inconclusive |
| Restart | SP4 | 19 / 24 | 18 / 22 | SP4 |
| Conversation replay | SP1 | 18 / 24 | 18 / 22 | SP1 |
| Conversation replay | SP4 | 18 / 23 | 12 / 18 | SP4 |

**Reject this candidate.** It inherited SP4's instruction to read every
passage as a human relationship. On conversation replay it interpreted
“erase the cost of the misunderstanding” as a desire to repair relational
damage. The passage warns that replaying a fixed conversation can hide
the cost of a mistake. The quote was exact, yet the reading missed what
the warning was about.

The writer saw no evidence of when the analogy had failed. A useful next
test would give it a success and a failure for each parent, reserving new
passages for evaluation. This run used 15 local Gemma 4 E4B calls and
20.8 seconds of request time plus a 60-second cooldown. The same model
wrote, answered and judged. One hybrid on two passages gives little
evidence about how other combinations would perform.

From `source/`, replay the [recorded trial](fixtures/hybrid.json) offline.

```bash
venv/bin/python -m benchmarks.prompt_lab.prompt_hybrid --replay benchmarks/prompt_lab/fixtures/hybrid.json
```

For a new paired trial, use `--run` with an unused path. To generate a
single proposal for your own task, supply two plain-text prompt files
with the same requirements. This skips the interpretation benchmark.
Replay with the same files in the same order.

```bash
venv/bin/python -m benchmarks.prompt_lab.prompt_hybrid --run /tmp/hybrid.json --parents first.txt second.txt
venv/bin/python -m benchmarks.prompt_lab.prompt_hybrid --replay /tmp/hybrid.json --parents first.txt second.txt
```

## Experiment 9 · Concatenate the prompts and remove repetitions

Can an editor keep more of what each parent does well? The new
[`DEDUPLICATE` instruction](prompt_hybrid.py) asks Gemma to remove repeated
requirements, including paraphrases, while retaining each distinct rule.
The entire user message is SP1, a blank line and SP4, in that order.
The writer receives no separate task brief, examples or grades. It
returns the same three fields as the first hybrid writer.

We replayed [experiment 8](fixtures/hybrid.json) to recover the exact
answers from SP1, SP4 and the first hybrid. We then ran the edited
prompt on both passages and compared it with all three answers in
both orders. Passing requires a distinct prompt under 150 words,
valid quotes and lengths, and wins in both orders against all three
on each passage. The writer's confidence stays hidden from the judge.

### Result

Gemma reduced 179 words to 102 and predicted **5/5**. The editor kept
SP1's opening and most of its instructions. It added SP4's role of
metaphorical analyst and its instruction to map technical disparity to
relational dynamics. The response format and evidence limits appeared
once each. The edited prompt passed all six comparisons. Scores below
show the edited prompt first in both columns, out of 30.

| Passage | Opponent | Edited shown first | Edited shown second |
| --- | --- | ---: | ---: |
| Restart | SP1 | 23 / 18 | 23 / 18 |
| Restart | SP4 | 23 / 18 | 23 / 22 |
| Restart | First hybrid | 23 / 18 | 24 / 18 |
| Conversation replay | SP1 | 22 / 18 | 24 / 18 |
| Conversation replay | SP4 | 22 / 18 | 24 / 18 |
| Conversation replay | First hybrid | 22 / 15 | 24 / 19 |

**Keep the edited prompt as a candidate.** On restart it identified
the tradeoff between ambitious features and a manageable first phase.
On conversation replay it claimed that optimization requires erasing
prior data. The source says a correction might never occur in a better
conversation. No stored data has to be erased. The judge rewarded this
answer in every comparison despite the unsupported claim.

The 15 new local Gemma calls took 26.8 seconds of request time plus
the cooldown. The comparisons share just two new answers and one
model wrote, answered and graded. The first hybrid writer also saw
a separate task brief. To isolate the effect of deleting repetition,
compare the edited prompt with the unedited concatenation on fresh
passages and check the interpretations independently.

From `source/`, replay the [recording](fixtures/hybrid_deduplicate.json)
offline or generate one edited prompt from two plain-text files.

```bash
venv/bin/python -m benchmarks.prompt_lab.prompt_hybrid --replay benchmarks/prompt_lab/fixtures/hybrid_deduplicate.json
venv/bin/python -m benchmarks.prompt_lab.prompt_hybrid --deduplicate --parents first.txt second.txt --run /tmp/edited.json
```

For a fresh benchmark use `--deduplicate --run` with an unused path and
omit `--parents`. For custom replay keep `--deduplicate` and both files
in the same order and replace `--run` with `--replay`.

## Experiment 10 · Diagnose the graded answer before revising

Can a prompt writer improve a weak KPI if a separate node first explains
what went wrong? The [diagnostic node](prompt_interpret.py) receives the
exact system prompt, input, output, six KPI definitions, all scorecards
for that output and any quote or length violations. It keeps both
presentation orders, including disagreements. It sees neither competing
answers nor future passages.

The two required text fields are `analysis` and `hypothesis`. The first
links a weak KPI to evidence in the answer. The second proposes one
general change and predicts its effect on a new input. The writer gets
both fields as an advisory hint. The worker receives only the proposed
prompt and the next passage. The judge sees anonymous answers and that
passage. Scores, hints and writer confidence stay separate.

Fresh `prompt_interpret` runs diagnose the prompt that advances before
each of four revisions. The first diagnosis uses the winning or fallback
writer's original grades. If a candidate loses, the next diagnosis looks
at the surviving parent's answer on the most recent passage. In chain
mode the latest candidate always advances. The KPI-only control
uses `--without-explanation` and takes up to 46 calls. Use `--without-hint` for the original control with up to 42.
The recorded experiments above retain their original requests.

### What the node found

The [matched trial](prompt_hypothesis.py) starts from experiment 8's
hybrid answer on conversation replay. The alternative reading called
the situation a procedural reset. The judge gave nuance 3, 2, 2 and 2.
Gemma identified nuance as weak and suggested requiring the alternative
to describe a different relationship. That diagnosis assumes the
relationship metaphor is useful in the first place.

We gave each writer one attempt with the hint and one without it, keeping
the model, seed and temperature fixed. Both hybrid writers paired SP1
with the diagnosed prompt. All writers finished before the worker saw
the restart passage. Each score is **guided / plain** out of 30, with
nuance alone shown in parentheses out of 5.

| Writer | Plain shown first | Guided shown first | Overall verdict |
| --- | ---: | ---: | --- |
| Regular revision | 22 / 18 (3 / 3) | 22 / 21 (3 / 4) | Guided |
| Divergent | 22 / 19 (3 / 2) | 19 / 19 (3 / 3) | Inconclusive |
| Tiny edit | 18 / 18 (3 / 3) | 18 / 18 (3 / 3) | Tie |
| Hybrid | 24 / 18 (4 / 3) | 22 / 17 (4 / 2) | Guided |
| Deduplicate | 19 / 19 (3 / 3) | 22 / 19 (4 / 3) | Inconclusive |

**Only the hybrid improved the targeted KPI in both orders.** The
guided version explicitly asked for another relational interpretation.
It described delayed gratification and offered protection from
complexity as the alternative. The two readings still overlap. The
regular revision won on total score while nuance tied once and fell
once. Track the named KPI separately when testing the hypothesis.

Both divergent proposals changed the requested JSON keys. Constrained
decoding enforced the original schema downstream, hiding that error
from the judge. The guided deduplication writer added a requirement
about how to frame the alternative even though the editor was asked
only to remove repetition. These are output comparisons. No prompt
was installed.

The [revision trial](fixtures/hypothesis.json) took 19 calls and the
[hybrid trial](fixtures/hypothesis_hybrids.json) took 12, for 68.8
seconds of local inference requests excluding cooldowns. Gemma wrote,
answered and judged. One diagnosis and one evaluation passage cannot
establish that guidance generally helps. The original task did not
require a relationship metaphor. The diagnosis may reinforce a
weakness of the parent prompt.

### Inspect the trial

From `source/`, replay both recordings offline. The JSON includes the
evidence, diagnosis, prompts, answers and paired scores.

```bash
venv/bin/python -m benchmarks.prompt_lab.prompt_hypothesis --replay benchmarks/prompt_lab/fixtures/hypothesis.json
venv/bin/python -m benchmarks.prompt_lab.prompt_hypothesis --replay benchmarks/prompt_lab/fixtures/hypothesis_hybrids.json
```

For fresh comparisons, use `--run` with an unused path. The default
trial generates a new diagnosis and tests three writers. With
`--hybrids` the runner reuses the diagnosis from the checked-in
[three-writer trial](fixtures/hypothesis.json) and tests the two hybrid
writers. The original hybrid and divergence benchmarks remain available
as unassisted controls.

## Experiment 11 · What is going on?

The [explanation node](prompt_interpret.py) sees exactly three things
from a completed call. It receives the system prompt, the input and the
output. Its single text field, `what_is_going_on`, describes what the
model was asked to do, how it interpreted the input and where the
response may have departed from the evidence. It has no access to the
grades, the KPI diagnosis, competing answers or the next test passage.

The two advisory nodes run independently. The writer receives
`what_is_going_on` alongside `analysis` and `hypothesis`. The latter two
still come from the KPI diagnosis. The writer may disagree with either.
The worker and judge receive no advisory fields.

Use `--critic off` to reproduce this two-node design in new
`prompt_interpret` runs, up to 50 calls. Each node describes the prompt and
answer that actually advance to the next revision. Use
`--without-explanation` for KPI guidance alone or `--without-hint`
to skip both.

### Test against KPI guidance alone

The [comparison](prompt_hypothesis.py) holds experiment 10's diagnosis
fixed. One explanation of the conversation replay example goes to all
five writers. Each revised prompt runs on the restart passage. Gemma
grades the new answer against the recorded KPI-only answer in both
orders. The explanation and the instructions for using it are new.
The table shows **with explanation / KPI only** out of 30.

| Writer | KPI only shown first | Explanation shown first | Verdict |
| --- | ---: | ---: | --- |
| Regular revision | 15 / 22 | 18 / 23 | KPI only |
| Divergent | 18 / 18 | 21 / 24 | Inconclusive |
| Tiny edit | 15 / 22 | 18 / 18 | Inconclusive |
| Hybrid | 18 / 23 | 18 / 24 | KPI only |
| Deduplicate | 24 / 24 | 22 / 22 | Tie |

### Two nodes disagreed

The explanation traced the reading about repairing a relationship to
an instruction in the prompt. The source passage describes a procedure
for evaluating conversations. The KPI diagnosis instead attributed weak
nuance to insufficient use of that same analogy in the alternative reading.

The regular and hybrid writers both required the alternative to use the
analogy. On the new passage, the regular writer's revised prompt drew
the answer “The system fears deep commitment.” The text describes a
choice to limit the scope of the first implementation. Both writers
lost to their KPI-only controls in both orders. The divergent writer
changed the expected JSON keys again, which the worker's enforced schema
concealed.

**No writer won with the extra explanation.** The explanation exposed a
possible cause of the original error, yet the writers could still follow
the conflicting hypothesis. Keep the two accounts visible separately
when reviewing a revision. One passage and one sample per writer cannot
show whether this conflict explains the losses. The same Gemma model
explained, revised, answered and judged. The 21 new calls took 38.2
seconds of request time plus two cooldowns. No live prompt changed.

From `source/`, replay the [recording](fixtures/explanation.json)
offline. To generate a fresh explanation and five candidates against
the same controls, use `--explain --run` with an unused path.

```bash
venv/bin/python -m benchmarks.prompt_lab.prompt_hypothesis --replay benchmarks/prompt_lab/fixtures/explanation.json
venv/bin/python -m benchmarks.prompt_lab.prompt_hypothesis --explain --run /tmp/explanation.json
```

## Experiment 12 · Give the writers a blunt critic

The [critic](prompt_interpret.py) attacks the most damaging instruction,
quotes it and explains the likely consequence. Its sole response field
is `criticism`. Code selects exactly which evidence to send. Every mode
gets the system prompt. The table lists everything else it receives.

| `--critic` | Additional evidence |
| --- | --- |
| `prompt` | None |
| `input` | Example input |
| `output` | Example input and output |
| `grades` | Example input, output and the output's KPI scorecards |
| `full` | Example input, output, scorecards and hypothesis |
| `hypothesis` | Hypothesis alone |

The hypothesis is the single proposed explanation or change. Its
accompanying analysis stays out of the critic request. No mode sees
the independent explanation or the evaluation passage.

Fresh `prompt_interpret` runs make one critic call per revision. We
chose `grades` as the default so the critic sees the scored example
without being led by the proposed fix. Select a different mode with
`--critic`. Use `--critic off` for experiment 11, `--without-explanation`
for KPI guidance alone or `--without-hint` to skip all three nodes.
The maximum is now 54 calls. Each round records which mode was used.

### What changed with more evidence?

We gave Gemma the first hybrid prompt under [all six conditions](fixtures/critic_views.json).
Five critiques singled out the instruction to interpret technical
prose as human relationships. With the full evidence it instead
attacked the demand to find an underlying tension or motivation.
The hypothesis-only critic questioned how the suggested change would
affect nuance without seeing its definition.

The prompt-only critic claimed the analogy guaranteed failure. It had
seen no output. Several critiques also claimed that asking for an
interpretation conflicts with distinguishing observations from
inferences. Those instructions are compatible. A forceful critique
can be wrong even when it identifies a real problem.

### Does the criticism help?

Before running the comparisons we chose the `grades` critique. The
[five writers](prompt_critic.py) received that same text alongside
experiment 11's analysis, hypothesis and explanation. The judge saw
only the restart passage and anonymous answers. We compared against
the [recorded answers without criticism](fixtures/explanation.json)
in both orders. Scores are **with critic / without critic** out of 30.

| Writer | Without critic shown first | With critic shown first | Verdict |
| --- | ---: | ---: | --- |
| Regular revision | 22 / 15 | 18 / 12 | With critic |
| Divergent | 18 / 18 | 18 / 18 | Tie |
| Tiny edit | 18 / 18 | 18 / 18 | Tie |
| Hybrid | 18 / 18 | 18 / 18 | Tie |
| Deduplicate | 18 / 18 | 18 / 12 | Inconclusive |

The regular revision moved from human relationships to system
behavior. Its answer tied the scope limit to the immediate goal of
basic persistence. It won both orders, yet the proposed prompt dropped
the explicit instruction to avoid diagnosis or claims about private
lives. The divergent prompt renamed the `reading` field to `friction`.
The tiny-edit writer inserted a four-word phrase, exceeding the
selection loop's three-word limit. These failures are visible in
the prompts even when the answers pass the quote and length checks.

For future genetic selection, check that a candidate preserves required
constraints before using output scores to select parents. A critic
can suggest a mutation. Its confidence or severity provides no
evidence that the offspring is fitter.

The six critic calls and 20 calls for the writer comparison took
55.0 seconds of request time excluding cooldowns. Only `grades` went
through live downstream evaluation, on one passage. Gemma wrote,
criticized, answered and judged. This run cannot rank the six modes.
No live assistant prompt changed.

### Reproduce

From `source/`, replay the six views and the [five-writer trial](fixtures/critic_grades.json)
offline.

```bash
venv/bin/python -m benchmarks.prompt_lab.prompt_critic --replay benchmarks/prompt_lab/fixtures/critic_views.json
venv/bin/python -m benchmarks.prompt_lab.prompt_critic --replay benchmarks/prompt_lab/fixtures/critic_grades.json
```

For fresh calls choose one of the following. The first generates six
critiques. The second uses one of the six checked-in critiques so all
writers see the same text. The third generates a new critique of the
current parent at each revision. Use unused paths and observe the
[local model cooldown](../../../AGENTS.md#local-models).

```bash
venv/bin/python -m benchmarks.prompt_lab.prompt_critic --run /tmp/views.json
venv/bin/python -m benchmarks.prompt_lab.prompt_critic --critic grades --run /tmp/grades.json
venv/bin/python -m benchmarks.prompt_lab.prompt_interpret --critic hypothesis --run /tmp/selection.json
```

## Run and inspect experiments 3–5

The [runner](prompt_interpret.py) uses local `gemma4:e4b-mlx` in fresh
contexts with structured answers and no tools. The writer seed was 1999.
Workers and judges used temperature 0 with seeds 2000 and 2001. Revisions
used 0.4 with seeds 2000–2003. The improver recorded a weakness, cause,
proposed change, prediction, risk and complete replacement. It saw the
task, its parent's prompt, one passage and the parent's answer. Every
call's response, sampling options, token counts, time and request hash
are in the recordings.

The judge saw only the passage and anonymous readings, in both orders.
Its six equally weighted 1–5 items were insight, grounding, depth, nuance,
calibration and specificity. Equal totals twice mean a tie. Mixed results
are inconclusive. The scores are exploratory. One passage per round and a
model grading its own writing do not establish a general improvement.
A quote match verifies copying, not whether the interpretation follows.

From `source/`, run these commands offline. The HTML view opens locally
and shows the passage, prompt, prediction, each answer and both scorecards.

```bash
venv/bin/python -m unittest benchmarks.prompt_lab.test_prompt_interpret -v
venv/bin/python -m benchmarks.prompt_lab.prompt_interpret_view /tmp/interpret.html
venv/bin/python -m benchmarks.prompt_lab.prompt_interpret --replay benchmarks/prompt_lab/fixtures/interpret_pilot.json
venv/bin/python -m benchmarks.prompt_lab.prompt_interpret --chain --replay benchmarks/prompt_lab/fixtures/interpret_chain.json
venv/bin/python -m benchmarks.prompt_lab.prompt_interpret_followup --replay benchmarks/prompt_lab/fixtures/interpret_followup.json
venv/bin/python -m benchmarks.prompt_lab.prompt_interpret_judges --replay benchmarks/prompt_lab/fixtures/interpret_decisions.jsonl
```

For fresh inference replace `--replay` with `--run` and provide an unused
path. The chain and independent judges start from the checked-in pilot.
The follow-up uses the checked-in chain. New recordings never overwrite
these inputs. Follow [local model limits](../../../AGENTS.md#local-models)
and leave 60 seconds between batches of ten generative calls. Nothing
changes the assistant's settings or installed prompts.
