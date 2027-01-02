# Can crossover improve a four-word prompt?

**2027-01-01 · Gemma 4 E4B MLX · 97 prompts · 383 calls · about 82 minutes.**
All four finalists beat the original on both held-out texts in both answer
orders. All four belong to the same family. Only one still explicitly
requests psychoanalysis.

The original worker received exactly this system message.

> Psychoanalyse the following text.

The writer could replace the entire prompt and leave the worker free to
choose its answer format. There was no fixed suffix or worker schema.

## Where the family came from

- **#4** added a question about alternative interpretations. Its first
  answer scored 27/30 against the original's 23. The grader gave it 5/5 for
  grounding despite speculation about a therapeutic session in a passage
  about chat rooms.
- **#13** combined #4 with #6, which asked for a rival interpretation.
  This was the first hybrid retained. Its two-step procedure continued
  through #28 and #39.
- **#56** came from a single edit to #39. The writer explicitly shifted
  toward critical reading. It asked for a reading, an evidence-based
  objection and a synthesis. That procedure appears in every finalist.
- **#48** was a fresh start in generation four. Its distinctive focus on
  hidden assumptions reached #76 through #51. It also introduced a text
  placeholder that caused trouble in another branch.

## Did crossing two prompts help?

We froze the best four at each boundary. From generation two onwards,
each pair produced one child. Three pairs per round used synthesis and
three used redundancy removal. Four individual edits, one invention and
one fresh start filled the remaining slots. Inventions saw prior approaches
to avoid. Fresh starts saw only the goal and writing instructions.

| Generation | Selection text | Selected prompts | Above / equal / below stronger parent |
| --- | --- | --- | --- |
| 1 | Rooms | 4, 6, 9, 2 | — |
| 2 | Rooms | 20, 4, 13, 6 | 0 / 2 / 4 |
| 3 | PlanExe | 4, 13, 30, 28 | 0 / 5 / 1 |
| 4 | PlanExe | 48, 39, 4, 13 | 0 / 3 / 3 |
| 5 | Simulator | 51, 56, 50, 4 | 3 / 2 / 1 |
| 6 | Simulator | 63, 51, 56, 50 | 1 / 0 / 5 |
| 7 | Evidence | 56, 76, 81, 63 | 0 / 1 / 5 |
| 8 | Evidence | 86, 56, 76, 81 | 0 / 2 / 4 |

Of 42 crosses, **4 beat the stronger parent, 15 tied and 23 lost** on
the same input. Nine advanced immediately. #49, #50 and #51 were the
three improvements in generation five, all involving #48. None of the
four improvements survived unchanged to the final four. The word-sequence
distance between survivors fell from a median of 82% to 46%. No diversity
penalty influenced selection.

Every two generations the text changed and the surviving prompts were
evaluated on the new text. The ranking used only the current passage.
Equal totals favored the highest minimum rating, then grounding, calibration,
shorter wording and earlier ID. The original was scored as a reference
on each new text. The same model wrote, answered and graded.

## Finalists

The last two columns give point margins over the original in both
presentation orders, original first then finalist first. The two approved
diary passages entered the experiment only after selection.

| Prompt | Origin | Final selection /30 | Developer | Dreams |
| --- | --- | ---: | ---: | ---: |
| #86 | Merge #56 and its child #81 | 29 | +6, +6 | +6, +7 |
| #56 | Reverse #39 | 29 | +6, +6 | +6, +8 |
| #76 | Hybrid #51 and #56 | 28 | +5, +6 | +6, +6 |
| #81 | Reorder #56 | 28 | +1, +8 | +6, +6 |

#86 outranked #56 on brevity. They received identical final selection
ratings. #76 explicitly retained psychoanalysis. #81 put the objection
first. We never compared the finalists directly against each other on
the diary passages.

The same reference answer received different scores depending on its
position and opponent. In the dreams test it scored 23 in first position
and 17 or 18 in second. Order reversal preserved the winner in all eight
comparisons. The exact margins deserve caution.

The central uncertainty is task drift. A model can earn high marks for
examining rival readings while missing the original aim. An independent
reviewer could evaluate whether each answer addresses the goal, cites
evidence for each claim and leaves genuine uncertainty open.

## A separate test of the placeholder

#50 inherited the suffix `TEXT TO ANALYZE: [Insert Text Here]` from #48.
It claimed the text was missing before referring to details from it.
It still scored 27/30. Four generation-six descendants kept the suffix.
Three asked for the text that was already present.

After freezing the results we removed exactly the suffix and its leading
space from each of those four prompts. We reused the same simulator input,
model, seed, options and grading rubric. These eight extra calls had no
effect on selection.

| Prompt | Original | Without suffix |
| --- | ---: | ---: |
| #62 | 25 | 27 |
| #64 | 15 | 23 |
| #66 | 15 | 25 |
| #69 | 15 | 27 |

All four responded to the passage after removal. This is evidence for
one inherited failure mode on one model and passage. The original #62
also produced an analysis, so the suffix alone did not guarantee failure.
A useful next experiment would compare the same frozen prompts with a
separate check for unfilled placeholders before running the worker.

## Running locally

From `source/`, supply an unused directory for fresh inference. Repeat
with the same directory to resume after an interruption. The journal
checks every recorded request before continuing. Only the first command
runs the local model.

```bash
venv/bin/python -m benchmarks.prompt_lab.prompt_generations /tmp/generations --live
venv/bin/python -m benchmarks.prompt_lab.prompt_generations /tmp/generations
venv/bin/python -m benchmarks.prompt_lab.prompt_generations_view /tmp/generations
venv/bin/python -m unittest benchmarks.prompt_lab.test_prompt_generations
```

Open `report.html` locally. Choose a finalist to highlight both sides of
its ancestry or expand a generation to see the four surviving prompts.
The raw journal and generated interpretations stay local. The run
included three truncated attempts. Only complete answers were graded.
