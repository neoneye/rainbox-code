# Which prompts should have children together?

**2027-01-02 · Proposal.** The retrospective below uses saved scores.
The selection rule and hybrid experiment have not been implemented or run.

A prompt can be a poor choice for everyday use and still be the best
parent for a specific skill. Can a small local model identify what each
parent does well and combine those instructions in one prompt that works
on unfamiliar inputs?

## The case for keeping specialists

Imagine these scores out of 30 on the same three passages. [Prompt lab](../../benchmarks/prompt_lab/README.md)
counts the weakest passage twice when computing fitness.

| Prompt | A | B | C | Fitness | What it offers |
| --- | ---: | ---: | ---: | ---: | --- |
| SP1 | 25 | 25 | 25 | 25.00 | Reliable across all three |
| SP2 | 29 | 18 | 19 | 21.00 | Best on A |
| SP3 | 18 | 29 | 19 | 21.00 | Best on B |
| SP4 | 19 | 18 | 29 | 21.00 | Best on C |

SP1 is the natural choice to use today. For the next generation, try
crossing SP2 with SP3. Can their child retain the gains on A and B
without inheriting both weaknesses on C? If so, SP4 offers a specific
reason to try another cross. Keep SP1 as the benchmark throughout.

All four survive a four-place cutoff here. Add three more prompts scoring
24 on every passage and the current rule drops **all three specialists**.
The best score available on each passage falls from 29 to 25. Those
four points represent an opportunity. A single child may never recover
them, and one high grade could be luck.

## What other search methods suggest

| Work | Idea worth testing in RainBox |
| --- | --- |
| [EvoPrompt](https://arxiv.org/abs/2309.08532) | Have an LLM perform mutation and crossover on readable instructions. Keep the resulting text and parentage inspectable. |
| [PhaseEvo](https://openreview.net/pdf?id=xp2RfmDTQJ) | Use the pattern of successes and failures to find different parents. Two very different wordings may make exactly the same mistakes. Use failed examples for targeted repairs. |
| [GEPA, §3.1 and Appendix D.1](https://arxiv.org/html/2507.19457v2) | Reflect on execution traces. Track leaders per input, prune dominated candidates and sample parents in proportion to how many inputs they lead. Its Merge operator combines improvements to different modules descended from a common ancestor. RainBox would need to combine two strategies inside one instruction. |
| [Promptbreeder](https://arxiv.org/abs/2309.16797) | Evolve the mutation instructions themselves. Later, compare two hybrid writers by the performance of their children with the same parents and budget. Keep the writer fixed while testing parent selection. |

A prompt dominates another if it scores at least as well on every shared
input and better on at least one. All four example prompts are
non-dominated. Only SP2, SP3 and SP4 lead a passage. This distinction
matters because a rule that keeps only passage winners could lose SP1.

## Did the search actually discard a specialist?

The saved score vectors come from the [five-start, 450-call search](../../benchmarks/prompt_lab/prompt_chains_results.md).
For each completed generation, the table lists every prompt that led a
passage, including ties, after removing dominated prompts.

| Generation | Fully scored | Non-dominated passage leaders | Four selected, in order |
| --- | ---: | --- | --- |
| 1 | 5 | #1, #5 | #1, #5, #4, #3 |
| 2 | 16 | #12, #15 | #15, #7, #12, #1 |
| 3 | 16 | #23, #28, #29 | #29, #23, #28, #18 |

**No such leader was lost in these three generations.** In generation
three we already had the interesting parents. Their identical fitness
hid three different reasons to keep them.

| Parent | Passage 8 | Passage 1 | Passage 13 | Fitness |
| --- | ---: | ---: | ---: | ---: |
| #29 | **28** | 27 | 22 | 24.75 |
| #28 | 23 | **29** | 24 | 24.75 |
| #23 | 23 | 27 | **26** | 24.75 |

The [scheduler](../../benchmarks/prompt_lab/prompt_chains.py) already
visits all six pairs of four survivors when the budget permits. It
alternates hybridization with removing redundant instructions. Call 450
wrote #34 from #29 and #23. It had no answers yet. On the next batch
#29 beat #23 on one passage and lost on the other two. A
specialty inferred from a single batch needs confirmation.

There is also a reason to protect exploration separately. In the unfinished
fourth generation, #23 scored 26/26/26 and its wild edit #32 scored
16/23/23. Even a Pareto filter would discard #32. Its guaranteed follow-up
#33 scored 27/27/27, then 23/23 on the two blind passages. It could
prescribe a conclusion without supporting evidence. Preserve the follow-up
and test the conclusion independently.

## Proposed search rule

1. **Keep four places.** At the end of a generation, use only prompts
   with complete scores on the same three inputs. Keep the current
   fitness winner. Among non-dominated passage leaders, repeatedly pick
   the one covering the most still-uncovered passage maxima. Break ties
   by existing rank. Fill spare places by rank. With three passages this
   guarantees coverage in at most four places. Record when it changes
   the existing selection. This is a deterministic adaptation of GEPA.
2. **Choose a pair for a reason.** After rescoring survivors on the new
   batch, find each parent's largest advantage over the other. Rank pairs
   by the smaller of those two advantages. Require a positive advantage
   in both directions. Prefer different starting branches on ties, then
   stable IDs. Give the first hybrid slot to the strongest qualifying
   pair. If none qualifies, keep the ordinary schedule. Visit each pair
   once and preserve the exploratory edits and their immediate follow-ups.
3. **Show the writer both strengths.** Give it both prompts and two
   examples, one output from each parent where it led the other by most.
   Include both parents' scores for each passage. Ask which instruction might
   explain each advantage, where it could fail, and what the child should
   inherit. Record that reasoning separately from the executable prompt.
   A useful inheritance is a method such as checking a rival explanation.
   Copying the subject matter or prescribing a motive is a failure.
4. **Show the evidence on the navy cards.** Distinguish the overall
   leader from passage leaders. On a hybrid edge show both score vectors,
   the two advantages, the examples shown, and the proposed inherited
   instructions. After grading, show gains and regressions against each
   parent on each input. Mark an unfinished cross as pending.

For #29 and #23 the advantages in generation three were 5 and 4, so
the pair scores 4. For #29 and #28 they were 5 and 2, so the pair
scores 2. This measures a trade-off. It cannot tell us whether either
prompt caused its apparent advantage.

## First experiment · can the writer use the evidence?

Freeze #29 and #23 and their generation-three outputs. The ordinary
[writer](../../benchmarks/prompt_lab/prompt_three.py) samples one or two
examples. Test the choice of evidence first, before changing which
parents survive.

- Write four children with two randomly sampled distinct passages, one
  example per parent. Write four more using the two largest opposing
  advantages. Use the same writer instructions, score fields, model,
  temperature, four paired seeds and parent order in both groups. Balance
  parent order across seeds. Disable optional advisers in both groups.
  Log any coincident example selections.
- Before writing, set aside six **new** passages, including cases where
  the text gives no basis for a proposed motive. The two previous blind
  passages are now known. Keep all six away from writers and advisers.
  Grade all eight children and both parents on all six, with prompt IDs
  hidden. Inspect unsupported claims blind to origin. Report disagreements
  with the grader. A refusal with no analysis is a failed answer.
- Budget eight writing calls plus ten prompts × six passages × two
  calls for generation and grading, or **128 calls**. Stop at 150
  including retries, with the usual cooling breaks. Report incomplete
  pairs. Keep all children in the comparison to avoid picking a lucky one.
- Compare the two groups by paired seed and passage. Report mean score,
  weakest passage, unsupported claims and how often a child matches or
  beats the better parent on each passage. Also compare each child's
  mean against the stronger parent's mean. The per-passage maximum is
  an ambitious reference because it can switch parents after seeing
  the grades.

If targeted evidence gives no gain on fresh passages, or raises grades
while adding unsupported claims, drop that change. If it helps on fresh
passages without more unsupported claims, repeat with other parent pairs.
One pair cannot establish a general advantage.

Test survivor selection separately on a generation where it actually
changes the four. Fork the same checkpoint, hold the writer, pair
schedule policy, inputs and call budget fixed, and compare the current
cutoff with passage coverage. If both select the same four, skip that
trial. For a test with an independent answer key, use the
[conversation-state experiment](2027-01-02-evolving-prompts-for-conversation-state.md).
Can the child correctly assign a name **and** ignore a quoted assignment
when each parent succeeds at only one of those decisions?
