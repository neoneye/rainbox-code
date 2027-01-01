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
venv/bin/python -m benchmarks.prompt_three /tmp/chains --chains --live
venv/bin/python -m benchmarks.prompt_generations_view /tmp/chains --three
venv/bin/python -m benchmarks.prompt_three /tmp/chains --chains --live --resume-at 150
venv/bin/python -m benchmarks.prompt_generations_view /tmp/chains --three
```
