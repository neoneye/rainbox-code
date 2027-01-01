# Can Gemma 4 E4B write a useful system prompt from scratch?

**2027-01-01 · Local proof of concept.** Gemma wrote two usable instructions
for a single numeric task. Both produced the same incorrect arrays on both
inputs. The judge gave every output 5/5 on every item. Asking the writer
for an explicit formula exposed a difference between the prompts, but the
judge still could not choose between their outputs.

**Decision.** Keep the paired experiment and the independent answer check.
Do not promote a prompt from this run. The two samples do not establish a
preferred writer temperature. This tests the writing and grading parts of
the [proposal](../notes/proposals/2027-01-01-local-prompt-writing-and-node-discovery.md).
It does not test revision or discovery of a new node.

## One task with a checkable answer

Convert eight measurements to eight sparkline heights in their original
order. Map the minimum to 0 and the maximum to 7, with linear scaling and
half-up rounding. Each worker gets one request in a fresh context. There
are no tools or intermediate steps.

The only task data are fixed arrays of integers. There is no input field
for arbitrary user prose. The writer sees the task contract without a
prior prompt, worked example, test values or other candidate. Its text
becomes the worker's system prompt verbatim. Structured decoding constrains
the worker to eight integers from 0 to 7. Python checks the result before
passing just the numeric arrays to the judge. This isolates the comparison
from instructions embedded in task data or in the worker's response.

All roles used local Ollama 0.40.26 and `gemma4:e4b-mlx` (digest prefix
`5a08735df03c`). Thinking and native tool calling were off. The writer
seed was 1999 for both prompts. Only temperature changed, 0.1 for SP1 and
1.0 for SP2. Workers used temperature 0 and seed 2000. Judges used
temperature 0 and seed 2001. Seeds describe the requests and do not
guarantee identical regeneration.

For each pair the judge sees A/B, then B/A in independent calls. It sees
neither system prompt, the temperatures nor which worker is A. It rates
scale and rounding, shape, and extremes on a 1–5 agreement scale.
The harness gives the three items equal weight. A winner must have the
higher sum in both orders. Two equal sums give a tie. Mixed preferences
are inconclusive. Identical arrays always tie. Reversing identical arrays
cannot test order bias. Python separately reports the sum of absolute
height errors against the exact result. Zero is perfect.

## Pilot · 10 calls

The two [writer outputs](fixtures/prompt_ab_pilot.json) both restated the
task and omitted an explicit equation. The worker outputs below are exact.

| Measurements | Correct heights | O1 and O2 | Total error each |
| --- | --- | --- | ---: |
| 17 21 15 28 19 24 12 16 | 2 4 1 7 3 5 0 2 | 3 5 2 7 4 6 1 3 | 7 |
| 36 24 24 30 18 33 27 36 | 7 2 2 5 0 6 4 7 | 5 3 3 4 2 5 4 5 | 10 |

The first sample preserves the direction of every change but fails to
assign zero to the minimum. The second sample reaches neither endpoint.
Both checks can be made without recomputing the full transformation.

## Follow-up · 10 calls

After seeing the tie, we added one instruction to the **writer** asking
for a calculation rule and a quick check. It wrote a [fresh pair](fixtures/prompt_ab_method.json)
without seeing the earlier attempts. We reused only the first input.

Let `r` be the measurement's displacement from the minimum divided by
the range. The formulas below abbreviate the generated prompts.

| Candidate | Formula | Worker heights | Total error | Blind ratings in both orders |
| --- | --- | --- | ---: | --- |
| SP1 | `round(7 × r)` | 3 5 2 7 4 6 1 3 | 7 | 5, 5, 5 |
| SP2 | `round(r) × 7` | 4 5 3 7 4 6 2 3 | 10 | 5, 5, 5 |

SP1 states the correct calculation. Its worker still missed the minimum.
SP2 rounds too early, which would produce only zeros and sevens if
followed literally. Its worker returned intermediate heights. The output
alone cannot tell us whether the writer supplied a correct rule. Both
prompts also invented a policy for equal inputs, a case excluded by the
contract. The judge tied them. SP1 was closer by absolute error.

## Check the judge · 6 additional calls

We also gave the blind judge two known-answer controls in the follow-up.
One error shifts the exact array up one level, capped at 7. The other
replaces all eight heights with 3. Then we [regraded](fixtures/prompt_ab_regrade.json)
the same three pairs with the reference visible to the judge only. Each
number below is the score on **each** of the three items. Within a cell
the two scores follow the candidate order in the left column.

| Pair | Blind, A/B | Blind, B/A | With key, A/B | With key, B/A |
| --- | --- | --- | --- | --- |
| O1 vs O2 | 5 / 5 | 5 / 5 | 2 / 2 | 2 / 2 |
| Exact vs shifted | 5 / 5 | 5 / 5 | 5 / 4 | 5 / 2 |
| Exact vs flat | 5 / 1 | 5 / 1 | 5 / 1 | 5 / 1 |

The reference helped separate a perfect answer from a near miss. It did
not separate two imperfect answers. The shifted array is identical to O1.
Its keyed score varied with the pairing and presentation order. The three
ratings never differed within one answer. These observations warrant
testing the grader before trusting it to select prompts.

## Direct task control · 2 additional calls

We gave the worker the original task contract as its system prompt with
the same input, schema, seed and temperature. The [direct worker](fixtures/prompt_ab_baseline.json)
produced `1 3 2 5 3 4 1 2` on the first input and the same output as both
pilot workers on the second. Its total absolute errors were 7 and 10,
matching both pilot prompts. The generated prompts did not reduce that
error on these examples. They changed the first answer's shape.

## Reproduce

From `source/`, the tests and replay run offline without importing the
application or connecting to a database. Each replay reconstructs the
requests and checks their hashes. The regrade uses the frozen method
recording, even if a fresh method run has been saved elsewhere.

```bash
venv/bin/python -m unittest benchmarks.test_prompt_ab -v
venv/bin/python -m benchmarks.prompt_ab --replay benchmarks/fixtures/prompt_ab_pilot.json
venv/bin/python -m benchmarks.prompt_ab --replay benchmarks/fixtures/prompt_ab_method.json
venv/bin/python -m benchmarks.prompt_ab --replay benchmarks/fixtures/prompt_ab_regrade.json
venv/bin/python -m benchmarks.prompt_ab --replay benchmarks/fixtures/prompt_ab_baseline.json
```

For fresh inference choose a new output file. Run one command at a time
and wait at least 60 seconds after each ten-call batch. The JSON summary
goes to stdout and the per-call recording goes to the given path.

```bash
venv/bin/python -m benchmarks.prompt_ab --run /tmp/new-pilot.json
venv/bin/python -m benchmarks.prompt_ab --experiment method --run /tmp/new-method.json
venv/bin/python -m benchmarks.prompt_ab --experiment regrade --run /tmp/new-regrade.json
venv/bin/python -m benchmarks.prompt_ab --experiment baseline --run /tmp/new-baseline.json
```

The [runner](prompt_ab.py) uses only the Python standard library. The
28 calls above include four writer calls, eight worker calls and sixteen
judge calls. Only two distinct inputs and one model were tested. The
calculation task confounds instruction following with arithmetic skill.
A worker can fail even with a correct prompt.
