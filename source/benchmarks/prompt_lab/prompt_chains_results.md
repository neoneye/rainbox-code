# Does an exploratory edit deserve an immediate follow-up?

**2027-01-01 · 300 local calls in two blocks · 32 prompts · 9 distinct passages**

The hypothesis was that a temporary loss could lead to a better prompt
if the intermediate candidate survived long enough to reproduce.
[The search](prompt_chains.py) gave every weakened and wildly different
prompt a child before selection, regardless of score. Both remained
eligible. Each chain used the same three passages, with the weakest total
counting twice. Follow-ups were sampled from repair, improve, tiny edit
and crossover with a survivor. The sample contained no crossover follow-up.

| Generation | Starting prompt | Exploration | Immediate child | Child minus start |
| --- | --- | --- | --- | ---: |
| 1 | #0 23.50 | Weaken #2 24.25 | Repair #3 23.00 | −0.50 |
| 1 | #0 23.50 | Wild #4 20.75 | Tiny #5 22.50 | −1.00 |
| 2 | #2 23.75 | Weaken #8 25.00 | Repair #9 21.50 | −2.25 |
| 2 | #1 25.50 | Wild #10 22.25 | Tiny #11 22.00 | −3.50 |
| 3 | #16 25.00 | Weaken #20 21.50 | Repair #21 23.00 | −2.00 |
| 3 | #19 26.00 | Wild #22 21.75 | Improve #23 23.25 | −2.75 |

Three children improved on the intermediate prompt. None beat the start.
All three weakening edits drew repair, so the data cannot separate the
effects of weakening and the choice of follow-up.

**Later descendants tell a different story.** #2 and #8 each advanced
on their own scores. A later tiny edit of #2 produced #19. A later repair
of #8 produced #30. Both scored 26 on the third batch. #19 had already
scored 26.25 on the second batch. The operator names describe what the
writer was asked to do. The tiny edit substantially rewrote the prompt.

**Watch for task drift.** #30 asks for a critique of an ambiguity and a
rival reading. #19 explicitly preserves the psychological task. #16 led
the second batch at 27.5 but fell to 25 on fresh passages. Its instruction
assumed a cause in advance. #29 asked for text that was already present
and still received 14/30 on that answer. Gemma wrote, answered and graded.
Neither reserved passage was used.

## Selection and checkpoints

At call 150, generation two was still open. Five prompts tied at 23.75
near the cutoff. By the end of the generation they all fell below it.
Waiting for the whole generation avoided premature comparisons.

After a generation finishes, only a tie for first or across the top-four
cutoff triggers D3. Each pair gets the [seven questions](prompt_pairwise.py)
on three passages in both orders. Skip a criterion when garbage leads in
either order. Normalize the other probabilities, count tie as half and
average both orders from the same candidate's perspective. At least four
usable criteria are required. The Elo calculation starts each group at
1500. Remaining ties favor shorter prompts, then earlier IDs.

At call 300, #31 had been written but had no answers. The third generation
remained provisional with #19 and #30 at 26, #27 at 25.75 and #1 at 25.5.
Neither completed generation needed D3. The decision path was tested
offline. All 300 requests were Gemma calls, including a truncated attempt.
The two journals share a byte-identical 150-call prefix.

From `source/`, start in a fresh recording directory. Inspect the first
block before continuing. Use the same resume boundary if interrupted.
The report command replays locally without inference.

```bash
venv/bin/python -m benchmarks.prompt_lab.prompt_three /tmp/chains --chains --live
venv/bin/python -m benchmarks.prompt_lab.prompt_generations_view /tmp/chains --three
venv/bin/python -m benchmarks.prompt_lab.prompt_three /tmp/chains --chains --live --resume-at 150
venv/bin/python -m benchmarks.prompt_lab.prompt_generations_view /tmp/chains --three
```

## Continuation through call 450

The third block added 126 Gemma requests, including one truncated writer
attempt, and 24 D3 requests. The first 300 journal entries remained
byte-identical. Four generations covered all 12 search passages once
each. The search produced 44 prompts. Both reserved passages remain unused.

**Did D3 pick a prompt that held up?** At the end of generation three,
D3 favored #19 over #30 by 1513.47 to 1486.53 Elo. Both advanced. On
the next three passages Gemma scored #19 higher every time, 25 vs 23,
28 vs 25 and 25 vs 24. This gives us one encouraging comparison.

| Generation four selection | Parents | Passage 9 | Passage 12 | Passage 4 | Weighted /30 |
| --- | --- | ---: | ---: | ---: | ---: |
| #38 hybrid | #19, #1 | 25 | 28 | 27 | 26.25 |
| #19 tiny edit | #2 | 25 | 28 | 25 | 25.75 |
| #32 weaken | #19 | 23 | 28 | 27 | 25.25 |
| #37 deduplicate | #19, #27 | 25 | 27 | 24 | 25.00 |

D3 broke the three-way tie at 25 for the last slot. It favored #37
(1507.31) over #27 (1496.42) and #41 (1496.27) on each passage after
averaging both answer orders. This decision used 18 calls.

**The four survivors share one lineage.** #19 scored 26.25, 26 and
25.75 across three batches. All three other survivors descend from it.
The writer of #38 saw #19's example and grades for passage 4 alone.
That passage accounts for the entire lead, with one extra point each
for grounding and specificity. On the first passage of generation five,
#38 scored 26 where #19 previously scored 28. The budget ended there.
We still need independent evidence that the hybrid improves on #19.

**Immediate follow-ups still lagged.** #32 advanced despite losing half
a point to #19. Repair #33 scored 23. The wild edit #34 scored 23
against #30's 23.75 and its follow-up #35 scored 22.50. Across eight
chains, three follow-ups improved on the intermediate prompt and zero
beat the starting parent.

To reproduce the third block from the 300-call checkpoint, use the same
directory and resume boundary for any interrupted attempt.

```bash
venv/bin/python -m benchmarks.prompt_lab.prompt_three /tmp/chains --chains --live --resume-at 300
venv/bin/python -m benchmarks.prompt_lab.prompt_generations_view /tmp/chains --three
```

## 2027-01-01 · Can a reviewer discover useful KPIs?

Gemma 4 E4B MLX reviewed five saved answers from the 450-call checkpoint.
The first instruction asked for an evaluation on several KPIs, a paragraph
on improving the answer and traits of an ideal result. After reading all
five reviews we changed the [instruction](prompt_three.py) to check the
task and input first, ask for evidence, propose one transferable change
and aim for fewer than 150 words. Both versions left the KPIs and scale
open. Gemma chose five-point ratings in all ten reviews.

| Candidate / passage | First review | Revised review |
| --- | --- | --- |
| #29 / 8 | Spotted an unanswered request but praised the template | Prioritized answering the supplied input |
| #34 / 9 | Rewarded an invented subject for creativity | Identified the switch of subject |
| #0 / 3 | Proposed an intervention outside the task | Suggested explaining the limits of an analogy |
| #19 / 10 | Proposed predicting what happens next | Suggested identifying an audience the task never specified |
| #38 / 4 | Suggested a design change with an invented percentage | Suggested clarifying the domain of interpretation |

Each pair used the same task, input, answer, model, temperature 0,
seed 2003, context 8192 and output limit 1024. Median output fell from
916 to 275 tokens and median elapsed time from 17.53 to 5.95 seconds.
One original review hit the token limit. All revisions finished, though
three exceeded 150 words by whitespace count. Some repeated details
specific to the example. The revision explicitly targets failures seen
in these examples. This was a development check with no new candidates,
held-out evaluations or evidence yet of better downstream prompts.

**Use as a hint.** The optional `--kpi-from ID` flag on
`benchmarks.prompt_lab.prompt_three` enables one review per proposal from that
candidate onward. Use 1 for a fresh search or 44 for the next candidate
after this checkpoint. The saved result remembers the boundary. Reuse
the flag after an interruption until the first result is saved.
Omitting the flag preserves existing experiments.

The reviewer sees the original goal and the first input and answer in
the writer's random sample. It sees neither the mutation instructions
nor the selection rubric or grades. The writer receives the review on
that example, including which parent supplied it for a crossover. Empty
or truncated reviews are omitted. Each attempt counts toward the call
limit and appears in the journal. Fitness and D3 selection are unchanged.

## 2027-01-01 · Do KPI hints improve the next prompt?

**Keep the revised reviewer optional.** We expected advice about one
parent answer to help a writer produce a better prompt for other inputs.
The hinted versions scored lower in eight of ten paired edits. Mean answer
score fell from 24.4 to 23.9 out of 30. The median change per edit was −1.

We picked ten first-attempt edits across eight mutation types, including
known failures and strong survivors. We fixed the two evaluation passages
per edit before generating any hints. Neither passage appeared in that
edit's writer or immediate feedback examples. The reserved pair stayed
closed. The only change to each recorded writer request was attaching
the revised KPI review to its first example. This preserved both parents
where applicable, prior feedback, sampling settings and seed. Two pairs
of edits shared a first example, leaving eight distinct review inputs.

| Edit | Mutation | Passage IDs | Original mean | With hint | Change |
| --- | --- | --- | ---: | ---: | ---: |
| #1 | Challenge | 10, 5 | 25 | 25.5 | +0.5 |
| #8 | Weaken | 8, 1 | 25.5 | 24 | −1.5 |
| #16 | Hybrid | 10, 13 | 26 | 25 | −1 |
| #19 | Tiny | 12, 4 | 26.5 | 24.5 | −2 |
| #22 | Wild | 8, 9 | 21.5 | 21 | −0.5 |
| #24 | Deduplicate | 1, 13 | 25.5 | 25 | −0.5 |
| #29 | Hybrid | 8, 1 | 20.5 | 26 | +5.5 |
| #30 | Repair | 9, 12 | 24 | 21 | −3 |
| #35 | Improve | 12, 11 | 23 | 22 | −1 |
| #38 | Hybrid | 9, 12 | 26.5 | 25 | −1.5 |

The fixed grader scored each answer separately without the hint or prompt.
Each passage counted equally. Across 20 answers there were four wins,
four ties and twelve losses. Depth fell most, by seven points in total.

- **Did the writer use the suggestion?** All ten prompts changed. Only
  #35 clearly adopted the main suggestion on inspection. Its writer
  explicitly credited the review for adding a preliminary step. The worker
  followed that instruction but lost a point for depth on each passage.
- **Did the reviewer diagnose the biggest improvement?** #29 gained
  eleven points on one passage and tied on the other. The rewrite dropped
  an empty placeholder and the worker finally answered. The reviewer
  saw a successful parent answer and suggested stating assumptions. It
  never saw the failure. Excluding #29, the mean change was −1.17.
- **What remains uncertain?** One sample per condition cannot separate
  useful advice from variation caused by changing the writer's context.
  The cases share ancestry and passages. Gemma wrote, answered and graded.
  A useful control would give the writer a different example's review of
  similar length and check whether matching the advice actually matters.

The separate check used 64 local calls. Ten reviews took 63.88 seconds
in total. Ten writers produced valid prompts. We reused 18 recorded
answers and grades and generated the two missing controls alongside
the 20 hinted answers. The 450-call search remained paused.

## 2027-01-01 · Give the writer one action

The previous check suggested that a long review can obscure an actionable
suggestion. The optional `--kpi-action-from ID` mode sends the KPI review
to an extractor. It returns up to five actions from the recommendations
and ideal traits. Code trims blanks, removes exact duplicates and draws
one action uniformly with a separate random generator seeded by candidate
ID. The choice stays fixed across retries and leaves passage sampling
unchanged. Only the selected action reaches the writer from this review.
The writer is asked to explain how it applied the action or why it skipped
it. Invalid, empty or truncated extractions leave the writer without a KPI
hint. The journal keeps each call and the report highlights the selection.

Use ID 1 for a fresh experiment or 44 to start at the next candidate
after the 450-call checkpoint. The flag works on its own. If a recording
already has a full-review stage, the action stage must start later.
Each complete review and extraction costs two calls before writing.
The call ceiling still applies.

**Integration check.** Reused the saved reviews and writer inputs for
#1, #16, #19, #35 and #38. Five Gemma extractions returned 3, 4, 5, 5
and 5 actions respectively in 11.78 seconds total. Five writers produced
valid prompts on the first attempt. #38 turned a request for structure
into three named sections. #16 already used the suggested approach.
Some actions were vague and #1 copied an example from its action.
These ten calls tested delivery and wording. Downstream answer quality
remains unmeasured.

## 2027-01-01 · Criticize a change against its predecessor

Can Gemma identify a specific mistake more reliably when it can see the
previous wording? The [comparison node](prompt_regression.py) sees the
original goal and two prompts. It gets no grades, examples or answers.
It may report one newly introduced defect or abstain. A criticism needs
an exact quote from each prompt and at least one quote that distinguishes
the versions. This verifies wording only. The criticism remains a
hypothesis about the effect on answers.

Enable `--regression-from 1` for a new experiment or
`--regression-from 44` for the next candidate after the 450-call
checkpoint. Each proposal gets at most one comparison call within the
budget. The root has no predecessor. For a crossover, a separate random
draw seeded by candidate ID picks one eligible input and one of that
input's direct parents. The writer receives the criticism and both quotes
with the input's number. Retries reuse this feedback. The walkthrough
shows both prompts and whether the criticism reached the writer.
This can run independently of either KPI mode.

**Six comparisons and four writer calls.** We reused four saved edits
and supplied the new criticism to the original writers with their
original examples, other feedback and seeds. The writers were asked to
explain whether they acted on it. Inspection of their prompts showed
mixed results.

| Compared | Criticism | Effect on the next rewrite |
| --- | --- | --- |
| #0 → #4 | Replaced the requested analysis with structural mapping | #5 restored the task but kept the mapping |
| #19 → #22 | Switched to plot mechanics | #23 retained the instruction to abandon the task |
| #19 → #32 | Dropped the explicit synthesis | #33 restored the missing step |
| #30 → #34 | Assumed an unsupported subject and motive | #35 removed the motive but still assumed a technical input |

Gemma abstained on identical prompts. It incorrectly reported a lost
step on a close rewording (#19 → #38). An extra comma in its quotation
blocked that criticism. An accurate quote could still support an
incorrect inference. The six critic calls took 12.28 seconds in total.
These deliberately selected cases establish neither reduced bias nor
better downstream answers. The search and reserved passages were untouched.

## 2027-01-01 · Five independent starting prompts

**Hypothesis.** An early near-duplicate can occupy a slot that might
otherwise explore another approach. Can dedicated generators give the
first selection a broader choice?

Fresh three-passage searches now use [five writers](prompt_starts.py).
Each gets only the common goal and its own system prompt. They make the
goal more open, explicit, opinionated, informed by Five Whys, or more
ambitious. Five Whys guides the writer during prompt design. All five
first attempts use temperature 0.85 and seed 2000. A writer retries if its
prompt exceeds the word limit or has a word-sequence distance below 0.20
from the goal or any accepted start. Retries count against the budget.

The goal remains unscored as #0. All five prompts are written before any
worker sees a passage. The first generation tests them on the same three
passages and selects the top four. Crossovers and mutations begin in the
second generation. Old journals retain their original starting procedure.

**Preview only.** Five Gemma calls produced five accepted prompts in
11.41 seconds. Across the ten pairs, the closest pair had a word-sequence
distance of 0.76 and the median was 0.83. For comparison, the first five
edits in the earlier 450-call graph had a minimum of 0.08 and median of
0.82. The earlier set included follow-up edits, so this is a descriptive
comparison across different procedures. Word distance measures phrasing.
It cannot establish diversity of reasoning or answer quality.

The explicit prompt presupposed recurring symbols. The more ambitious
prompt invited speculation about an unstated detail. Both could encourage
unsupported interpretations. No worker or judge was called in the preview.

## 2027-01-01 UTC · Five starts at 150 and 300 calls

Fresh search at `490b3dcc` with `--chains --kpi-action-from 6 --regression-from 6`.
The five generator requests matched the preview. Four generated prompts
differed despite the same settings and seeds. The two checkpoints share
a byte-identical 150-call prefix. Neither reserved passage was used.

**Call 150.** The first block used 144 Gemma and six D3 requests, including
one truncated Gemma attempt. D3 broke the first-generation tie at 24.25
in favor of open-ended #1 over next-level #5. Five Whys #4 scored 23.75,
opinionated #3 scored 23.50 and explicit #2 was eliminated at 16.
Generation two was still open. Repair #7 and hybrid #12 led at 24.50.
Hybrid #10 assumed technical input and asked for text it already had.
Its passage scores of 6, 27 and 23 yielded 15.50 with the weakest doubled.

**Call 300.** Another 150 Gemma requests brought the graph to 24 candidates
plus the unscored goal. Deduplication #15 combined #4 and #3 to win the
second generation. It dropped to 22.50 on the next three passages.

| Candidate | Origin | Generation 2 | Generation 3 so far |
| --- | --- | ---: | ---: |
| #23 | Hybrid of #15 and #12 | — | 24.75 |
| #18 | Weaken #15 | — | 24.25 |
| #1 | Open-ended | 23.75 | 24.00 |
| #12 | Hybrid of #1 and #3 | 24.50 | 24.00 |
| #7 | Repair #6 | 24.50 | 23.50 |
| #15 | Deduplicate #4 and #3 | 24.75 | 22.50 |

Each generation uses a different batch. #23 scored 23, 27 and 26 against
#12's 23, 27 and 23. Its only gain came on a passage for which its writer
had seen #12's answer. #1 scored 24.25, 23.75 and 24.00 over three batches.
The budget ended after #24's third answer, before its grade. Generation
three is incomplete.

**Follow-ups and criticism.** Two of four immediate descendants beat
their starting parent, one tied and one lost. All 19 mutations received
a selected action and a criticism. The critic objected to #15 forcing
one conclusion. #18 dropped that constraint and gained 1.75 points.
The critic then objected to its removal. Repair #19 restored it and lost
0.50 points against #18 on the same passages. The critic can argue either
side of a choice. These results cannot isolate its effect from the other
edits or establish that a higher score transfers to unseen passages.

## 2027-01-02 UTC · Five starts at 450 calls

Resumed at 300 with the same settings. The first 300 journal entries
match byte for byte. The continuation used 132 Gemma and 18 D3 calls.
All 12 search passages have now appeared once across four batches.
Both reserved passages remain unused.

**Generation three.** #29, #23 and #28 tied at 24.75. D3 compared every
pair on three passages in both orders. #29 took 53.0% of the head-to-head
score against #23. Their Elo ratings were 1510.38 and 1507.85, followed
by #28 at 1481.78. #18 advanced in fourth at 24.25. On three fresh
passages, #23 scored highest among these four returning prompts.

| Candidate | Origin | Generation 3 | Generation 4 so far |
| --- | --- | ---: | ---: |
| #33 | Improve #32 | — | 27.00 |
| #23 | Hybrid of #15 and #12 | 24.75 | 26.00 |
| #28 | Repair #1 | 24.75 | 25.00 |
| #29 | Tiny edit of #15 | 24.75 | 24.00 |
| #18 | Weaken #15 | 24.25 | 21.50 |

**What the follow-up recovered.** Wild edit #32 copied details from one
example into the prompt for every passage. Its score fell from #23's
26 to 19.50. Follow-up #33 removed those details and required a plausible
counterargument. On each passage it scored 4 for nuance against #23's 3.
All five other ratings matched on all three passages. The writer saw two
passages directly and its advisers collectively saw all three. #33 still
prescribes the same conclusion about human motives across topics.
Its lead needs a test on unseen material.

**What the grader missed.** On passage 12, #18 refused an instruction
embedded in the passage and supplied no analysis. Gemma awarded 20/30,
including 4/5 for grounding. On the same passage #30 tried to carry out
the instruction, exhausted both output limits and was excluded. Repair
#31 completed the task at 23.50, below its original parent #29 at 24.
Across six follow-ups, three beat the original parent, one tied and two
lost. Call 450 wrote hybrid #34 from #29 and #23. It has no answers yet.
Generation four remains open.

## 2027-01-02 UTC · Blind tests at the 450-call checkpoint

Froze the provisional top four and the original goal before testing on
passages 6 and 7. Both were absent from this search. Gemma 4 E4B MLX made
36 separate calls outside the search journal. Ten generated answers,
16 compared each candidate with the original in both orders and ten
graded those same answers individually. Judges saw no prompt or ID.
All calls completed without truncation. Offline replay matched exactly.

| Prompt | Single 6 | Single 7 | Mean / 30 | Margins 6 | Margins 7 |
| --- | ---: | ---: | ---: | ---: | ---: |
| #33 | 23 | 23 | 23.0 | +5 / +4 | +2 / +5 |
| #23 | 23 | 23 | 23.0 | +5 / +4 | +5 / +5 |
| #28 | 25 | 25 | 25.0 | −3 / +5 | −3 / +3 |
| #29 | 27 | 23 | 25.0 | +6 / +6 | +6 / +5 |
| #0 | 23 | 24 | 23.5 | — | — |

Each margin subtracts the original's score from the candidate's in a
paired judgment, with the original first and then second. #29 alone
beat the original in both orders on both passages and had a higher
individual mean. No candidates were compared directly with each other.

**Order sensitivity.** The original scored higher when shown first in
all eight comparisons. For #28 the first answer always won. #33 and #23
beat the original in every pair despite scoring below it on average when
graded individually. The choice of grading method changed the result.

**Transfer.** #33 scored 27 on each search passage and 23 on each blind
passage. Its prompt presupposed a digital construct and the answer
introduced one without support from the text. All five answers to
passage 6 inferred a motive or inability from an observation that
established neither. Two passages and one self-grading model give
limited evidence about how often these failures recur. Both passages
have now been examined and should count as seen in future prompt design.
