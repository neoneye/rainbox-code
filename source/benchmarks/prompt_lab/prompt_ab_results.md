# Can Gemma 4 E4B write a useful system prompt from scratch?

**2027-01-01 · Local proof of concept.** Gemma wrote two usable instructions
for a single numeric task. Both produced the same incorrect arrays on both
inputs. The judge gave every output 5/5 on every item. Asking the writer
for an explicit formula exposed a difference between the prompts, but the
judge still could not choose between their outputs.

**Decision.** Keep the paired experiment and the independent answer check.
Do not promote a prompt from this run. The two samples do not establish a
preferred writer temperature. This tests the writing and grading parts of
the [proposal](../../notes/proposals/2027-01-01-local-prompt-writing-and-node-discovery.md).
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
venv/bin/python -m unittest benchmarks.prompt_lab.test_prompt_ab -v
venv/bin/python -m benchmarks.prompt_lab.prompt_ab --replay benchmarks/prompt_lab/fixtures/prompt_ab_pilot.json
venv/bin/python -m benchmarks.prompt_lab.prompt_ab --replay benchmarks/prompt_lab/fixtures/prompt_ab_method.json
venv/bin/python -m benchmarks.prompt_lab.prompt_ab --replay benchmarks/prompt_lab/fixtures/prompt_ab_regrade.json
venv/bin/python -m benchmarks.prompt_lab.prompt_ab --replay benchmarks/prompt_lab/fixtures/prompt_ab_baseline.json
```

For fresh inference choose a new output file. Run one command at a time
and wait at least 60 seconds after each ten-call batch. The JSON summary
goes to stdout and the per-call recording goes to the given path.

```bash
venv/bin/python -m benchmarks.prompt_lab.prompt_ab --run /tmp/new-pilot.json
venv/bin/python -m benchmarks.prompt_lab.prompt_ab --experiment method --run /tmp/new-method.json
venv/bin/python -m benchmarks.prompt_lab.prompt_ab --experiment regrade --run /tmp/new-regrade.json
venv/bin/python -m benchmarks.prompt_lab.prompt_ab --experiment baseline --run /tmp/new-baseline.json
```

The [runner](prompt_ab.py) uses only the Python standard library. The
28 calls above include four writer calls, eight worker calls and sixteen
judge calls. Only two distinct inputs and one model were tested. The
calculation task confounds instruction following with arithmetic skill.
A worker can fail even with a correct prompt.

## Can D1 or D3 judge the same outputs?

**2027-01-01 · 24 additional local System One requests.** We froze the
follow-up outputs and both control pairs. No writer or worker ran again.
The original pilot pairs were identical, so we skipped them. For the
distinct worker outputs the direct vote of **both judges always favored
the first position**. Neither judge reliably identified the lower-error
output O1.

The [comparison](prompt_ab_judges.py) uses the RainBox System One client.
Each request contains the task, measurements and anonymized candidates.
Half also contain the correct heights. Each model answers six independent
five-way Choice questions, one per candidate and Likert item, plus a
separate A/B/tie question. This changes the interface as well as the
model compared with Gemma. No judge sees the prompt identities or errors.

Each cell below gives **Likert winner / direct winner** using the most
probable option for each question, before applying a confidence threshold.
A dash means the two orders disagree. Likert uses the same sum and
order check as the pilot. The direct vote is independent of that sum.

| Candidates | Key visible | D1 3B | D3 4B |
| --- | --- | --- | --- |
| O1 vs O2 | No | O2 / — | — / — |
| O1 vs O2 | Yes | O2 / — | — / — |
| Exact vs shifted | No | Shifted / Shifted | Shifted / Shifted |
| Exact vs shifted | Yes | Exact / Exact | Exact / — |
| Exact vs flat | No | — / Exact | Exact / Exact |
| Exact vs flat | Yes | Exact / Exact | Exact / Exact |

Both models preferred the shifted array over a perfect answer in both
orders without the key, even though its minimum is 1. Agreement across
models and orders would have rewarded an error. With the key, both
models' Likert sums favored the exact answer. D3's direct vote still
followed position on this pair.

RainBox normally requires a Choice probability of at least 0.8. Requiring
that in **both** orders leaves three direct decisions, all correct and
all on the flat control. D3 cleared it with and without the key. D1
cleared it only with the key. For individual Likert questions D1 cleared
0 of 72 and D3 cleared 5 of 72. Treat the raw winners above as diagnostic.
Median time per seven-question request was 0.50 seconds for D1 and
4.09 seconds for D3 across 12 requests each, including model loading.

**Decision.** Keep the exact check for this task. D3 is worth testing
as a screen for obvious errors. Neither model earned a role selecting
between similar prompts here. The next test could isolate one question
such as whether the minimum was mapped to zero. This single numeric
task does not establish how the models judge conversation quality.

To replay the [recorded probabilities](fixtures/prompt_ab_judges.jsonl)
offline or run a fresh comparison from `source/`, use the commands below.
The live run checks that both models are installed locally and pauses
60 seconds after each of the first two eight-request batches.

```bash
venv/bin/python -m unittest benchmarks.prompt_lab.test_prompt_ab_judges -v
venv/bin/python -m benchmarks.prompt_lab.prompt_ab_judges --replay benchmarks/prompt_lab/fixtures/prompt_ab_judges.jsonl
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.prompt_lab.prompt_ab_judges --run /tmp/new-judges.jsonl
```
