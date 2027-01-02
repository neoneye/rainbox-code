# Can branching find a better reading prompt?

**2027-01-01 · Local Gemma 4 E4B MLX.** Four finalists tied at 45/60,
one point above the original. **#77 was the only one the blind judge
preferred on both unseen passages in both orders.** Every answer on the
second passage broke the quotation limit, including #77 and the original.
Keep #77 as a lead for another experiment. No prompt earned adoption.

## What we tried

The hypothesis was that a poor prompt can have a useful descendant. Like
SnakeBot6, the search keeps the tree, reuses strong paths, samples alternatives,
narrows branching with depth and ranks outcomes directly. There is no UCT
or statistical value backup. A simulation here means actually running the
edited prompt on a passage and grading its answer.

We used the [project prose task](prompt_interpret.py) and the first four
[public passages](fixtures/interpret_passages.json). The original goal alone
is #0. A mutation edits the procedure before the goal. The instructions
about evidence, answer length, JSON and avoiding diagnosis stay in force.
This lets the model try a different method while keeping failures comparable.

- The first 100 prompts used the same cross-room memory passage. Parent
  selection cycled between the best available prompt, a random alternative
  and the winner of a random sample of up to four.
- The writer received a diagnosis, explanation, harsh critique or no hint
  in rotation. It could repair, loosen, reword, invent, reverse, hybridize,
  trim, challenge or rearrange the method. These are instructions to the
  writer. A label alone cannot establish that the writer followed it.
- Twelve leaders answered the PlanExe passage. Ranking favored fewer failed
  passages, then total points, the weaker of the two scores, shorter prompts
  and earlier IDs. We mutated each of four survivors twice and ranked those
  twelve prompts by the same rule.
- After freezing the four finalists we compared each against #0 on review
  records and the simulated human. The judge saw the passage and anonymous
  answers in both orders. A win required a higher total both times.
  A split decision or one tied order counted as inconclusive.

## What moved

An initial ten-call pilot gave the writer the example. Two of its first
three edits mentioned the shape of the work or memory. We stopped that pilot,
withheld the raw example from the writer and screened for words specific to
the search passage. Hints can still convey details. The screen also rejects
some potentially legitimate wording. The pilot is excluded from all counts.

The first 100 answers were all different, yet 70 quoted “what keeps failing,
what was settled” with or without the trailing period. The most elaborate
methods were sometimes invisible in the answers. For instance, #21 requested
a probabilistic graph and produced an inference about anxiety. The worker's
JSON gives no evidence that it built or used a graph.

Five prompts scored 23 on memory and 22 on PlanExe. The baseline scored 22
on both. Method length decided which four advanced, dropping the 33-word
repair #1. None of the eight follow-up children improved the combined score.
The strongest child, #102, scored 44. Trimming #77 into #105 raised PlanExe
to 23 but dropped memory to 17.

The completed tree reached depth seven. The run took about 45 minutes for
375 local calls, including 37 cooling breaks. Five additional mutations
were screened out before execution, three over 70 words and two duplicates.
The writer was asked for at most 50 words. The hard cutoff allowed some
overshoot. Three of the first 100 answers exceeded the quotation limit.

## Blind results

Each pair gives the finalist's point margin over the original with the
original first, then the finalist first. A positive margin favors the edit.

| Finalist | Added words | Memory + PlanExe | Review records | Simulator |
| --- | ---: | ---: | ---: | ---: |
| #7 trim | 16 | 23 + 22 | +3, +2 | +5, 0 |
| #69 hybrid | 25 | 23 + 22 | +5, −2 | +4, 0 |
| #77 repair | 26 | 23 + 22 | +3, +5 | +6, +7 |
| #73 challenge | 30 | 23 + 22 | +3, +5 | +5, 0 |

All five answers used the same valid quote on review records. All five
also used the same **14-word** quote on the simulator passage, where the
maximum was 12. The second column of comparisons measures preference
among answers that all failed a requirement.

### Reading the four paths

1. **#7, trim.** The diagnosis said the answer failed to explain the
   consequence. Repair #1 asked for ramifications. #7 cut that instruction
   back to naming a tension and offering an alternative. The score stayed
   at 23 even though the answer never explained what losing continuity costs.
2. **#69, hybrid.** A chain through #3, #6, #43 and #50 ended in a crossover
   with #1. Most of the final wording comes from the donor, including
   “significant ramifications”. The worker added a fear of unresolved
   failure that the passage gives little reason to infer.
3. **#77, repair.** The branch through #16 and #73 shifted from professional
   anxiety to a structural problem. On PlanExe the method foregrounded
   resource barriers. Calling that an asymmetry of power goes further than
   the chosen quote about a first-pass plan.
4. **#73, challenge.** A 17-point parent (#16) led to a 23-point child.
   Asking for an ambiguity helped it find the line about the shape of work.
   Its inference of profound professional anxiety illustrates how a good
   score can coexist with poor calibration.

## Where I would investigate next

On the review passage, #77 noticed that treating a review as a nested blob
could make it opaque. The competing explanation was storage efficiency.
Both readings connect to the schema. On the simulator passage, it inferred
a lack of deep predictive modeling from the decision to begin with a small
experiment. The passage says very little about that capability. The judge
still favored #77 by six and seven points.

The next experiment should separate choosing evidence from interpreting
it. Make quote selection an inspectable step, enforce the length limit
there and hold the selected evidence fixed while comparing interpretations.
Then check the judge against independent human ratings, especially for
unsupported claims. The same model wrote, answered and graded here. Two
unseen passages and a one-point selection margin cannot establish a
general improvement.

## Replay and inspect

From `source/`, use a fresh directory for a new run. Passing the same
directory with `--live` resumes an interrupted recording after checking the
model digest and replaying the recorded requests. The two commands without
`--live` require a complete local recording and issue no inference requests.

```bash
venv/bin/python -m benchmarks.prompt_lab.prompt_tree /tmp/prompt-tree --live
venv/bin/python -m benchmarks.prompt_lab.prompt_tree /tmp/prompt-tree
venv/bin/python -m benchmarks.prompt_lab.prompt_tree_view /tmp/prompt-tree
venv/bin/python -m unittest benchmarks.prompt_lab.test_prompt_tree
```

Open `report.html` in that directory. Each walk follows the primary parent
from #0. Expand a call for its prompts, raw response, sampling options and
schema. Hybrid donors have their own links. The journal (`calls.jsonl`),
model metadata, derived tree and HTML stay local. The runner cools down
for 60 seconds after every ten calls when more work remains.
