# Does a vaguer prompt open up a new direction?

**2027-01-01 · Gemma 4 E4B MLX · 16 prompts · 150 calls · about 33 minutes**

The hypothesis was that dropping a successful procedure could give later
mutations room to discover another one. One branch found a different way to
tie the leader. We did not establish that it escaped a local optimum.

- **#0 → #5.** The original four-word instruction already left the method
  open. The writer switched to a question about unspoken tensions. Its
  weighted score rose from 23 to 24.5. Its best score (28) came on the
  passage neither the writer nor its diagnostic step saw. The change in
  focus makes it hard to attribute this gain to vagueness alone.
- **#1 → #6.** This was the clearer test. Removing the leader's explicit
  request to consider a competing interpretation cost two points on each
  of three fresh passages. Every nuance score fell from 5 to 3. All other
  ratings stayed the same. The critic also confused its own instruction
  to criticize brutally with the prompt it was reviewing.
- **#5 → #13.** A repair added a test for a human analogy. The diagnostic
  step saw the first two examples and their ratings. The writer saw that
  feedback and the third example without ratings. The biggest gains came
  on the two examples seen indirectly. All three influenced the edit.

## Second generation

| Prompt | Origin | First | Second | Third | Weighted /30 |
| --- | --- | ---: | ---: | ---: | ---: |
| #13 | Repair #5 | 27 | 28 | 23 | 25.25 |
| #1 | Challenge #0 | 26 | 25 | 25 | 25.25 |
| #8 | Merge #1 and #4 | 25 | 25 | 24 | 24.50 |
| #4 | Repair #0 | 25 | 25 | 24 | 24.50 |
| #5 | Generalize #0 | 24 | 24 | 25 | 24.25 |
| #6 | Generalize #1 | 24 | 23 | 23 | 23.25 |
| #0 | Original | 23 | 23 | 23 | 23.00 |

The weakest passage counts twice. Shorter prompts win ties, followed by
earlier IDs. #13 won the length tiebreak. #1 scored 25 or 26 on all six
passages across both generations. All six crosses scored below their
stronger parent on the same batch. Only #8 reached the top four.

Gemma wrote, answered and graded. The two reserved passages stayed unused.
A useful follow-up would compare #13 and #1 on fresh passages, checking
whether #13 forces an analogy where the evidence is weak.

## Limits and replay

Each generation draws three distinct passages, favoring the least used
and breaking ties randomly after deprioritizing the previous batch.
The first two batches covered six different passages. Five writers saw
one example and ten saw two. Feedback steps sampled independently.

The run stopped at the first limit, 150 calls or 100 prompt nodes including
the root. The journal contains 15 writer calls, 16 feedback calls, 60 worker
calls and 59 grades. Call 150 produced the last answer for #15. Its missing
grade excludes it from the provisional ranking. There were no retries.
The runner pauses for one minute between groups of ten calls.

From `source/`, the first command starts live inference in a new directory.
The second replays the journal offline and writes `report.html` there.
Keep the journal, generated text and interactive report local.

```bash
venv/bin/python -m benchmarks.prompt_three /tmp/three-passages --live
venv/bin/python -m benchmarks.prompt_generations_view /tmp/three-passages --three
venv/bin/python -m unittest benchmarks.test_prompt_three
```
