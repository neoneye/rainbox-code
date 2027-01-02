# Can D1 and D3 rank closely related answers?

**2027-01-01.** Neither judge cleared RainBox's 80% choice threshold
on the real pairs. The pilot leaves selection unchanged. Without that
threshold, D3 gave enough consistent votes to score six matches. D1
gave enough for none. Treat the second ranking as exploratory.

## Frozen comparison

We tested whether a [crossover that narrowly beat its parents](prompt_three_results.md#continuation-through-call-300)
would still lead under independent pairwise comparison. The three
candidates were #28 and its parents #1 and #8. We used the nine complete
answers from generation four. Each model saw every pair on each passage
in both orders. The judges saw the full passage and answers. Prompt
wording, candidate IDs, ancestry and Gemma's grades stayed hidden.

[Seven questions](prompt_pairwise.py) cover factual accuracy relative to
the passage, relevant detail, author competence, textual evidence,
calibration, alternative readings and overall usefulness. Each permits
A, B, tie or garbage. A tie means both are usable and equally good.
Garbage means neither is usable for that criterion. A judge that
reverses its verdict when the answers swap has given an unstable vote.

| Judge | Same winner | Stable tie | Stable garbage | Unstable | Median per presentation |
| --- | ---: | ---: | ---: | ---: | ---: |
| D1 3B | 9 | 0 | 0 | 54 | 1.84 s |
| D3 4B | 20 | 25 | 0 | 18 | 27.79 s |

Each row covers 63 paired questions before the confidence check.
D1 chose the first position in 109 of 126 individual decisions. On
factuality D3 tied eight of nine comparisons in both orders. Its other
comparison changed verdict. Neither judge consistently identified a
factuality winner on these answers.

## Controls

Both judges chose a grounded reading over an obvious fabrication on
all seven questions in both orders. With two unusable answers, D1 picked
garbage six times and D3 seven. With identical full answers, D1 picked
tie twice and D3 never did. These are top choices without thresholding.
The controls take eight of the 44 local System One requests and have no
effect on ratings. No new worker answers were generated.

## Elo and its limits

Each order must pick the same answer or both must say tie. The standard
rule requires the top probability to reach 80% in each order. The
diagnostic rule drops only that check. Skip garbage, unstable votes and
abstentions. Require at least four usable questions per judge and match.
Average 1 for a win, 0.5 for a tie and 0 for a loss. Average eligible
judges equally to get a single fractional score per pair per passage.
Start at 1500 with K = 32. Update all pairs simultaneously per passage.

| Prompt | Gemma /30 | Standard Elo | Diagnostic Elo |
| --- | ---: | ---: | ---: |
| #8 | 25.25 | 1500 | 1514.1 |
| #28 | 25.50 | 1500 | 1501.6 |
| #1 | 25.00 | 1500 | 1484.3 |

The standard ratings are untouched starting values. The diagnostic
leader #8 split its two scored meetings with #28. Four scored matches
per candidate are weak evidence. Before using these ratings for selection,
test whether the judges catch a single invented claim in an otherwise
identical full answer. Compare against identical-answer controls in the
same format.

## Local replay

From `source/`, point the first directory at the completed search and
the second at a separate local folder. The first command only replays
recordings. Adding `--live` collects missing decision votes. Neither
mode calls Gemma. Keep answers, the report and model records local.

```bash
venv/bin/python -m benchmarks.prompt_lab.prompt_pairwise /tmp/three-passages /tmp/paired --generation 4 --nodes 1 8 28
venv/bin/python -m unittest benchmarks.prompt_lab.test_prompt_pairwise
```

Open `report.html` to inspect the prompts, answers, controls, votes and
probabilities. The comparison folder also contains `votes.jsonl` and
`ratings.json`. Replay checks each request against its recorded digest.
