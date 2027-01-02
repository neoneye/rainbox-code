# Can Gemma write prompts for punctuation and grammatical subjects?

**2027-01-01 · Local pilot.** All 18 punctuation responses contained the
intended sentence. All 18 subject responses identified the intended noun
phrase when read without regard to case. The useful differences appeared
in exact copying, formatting and the accuracy of the accompanying notes.

We supplied two tasks from the [task generator proposal](../../notes/proposals/2027-01-01-a-system-prompt-that-creates-tasks.md).
The generator itself remains untested. This follows the
[numeric pilot](prompt_ab_results.md) with tasks that require no arithmetic.

## What reached the caller

| Task | System prompt | Exact answer in a valid response | Also obeyed empty vs nonempty list rule | Invalid format |
| --- | --- | ---: | ---: | ---: |
| Fix punctuation | Direct brief | 5/6 | 5/6 | 1 |
| Fix punctuation | SP1 | 6/6 | 5/6 | 0 |
| Fix punctuation | SP2 | 6/6 | 5/6 | 0 |
| Identify subject | Direct brief | 6/6 | 6/6 | 0 |
| Identify subject | SP1 | 3/6 | 3/6 | 1 |
| Identify subject | SP2 | 3/6 | 3/6 | 3 |
| Identify subject | Same SP2 with JSON schema, follow-up | 6/6 | 6/6 | 0 |

An exact answer must parse and match the frozen key, including case.
Markdown allows one answer line and up to three dash bullets. JSON requires
`answer` and `issues` without a fence. The second score also requires an
empty list for clean punctuation input and at least one observation for
other inputs. Neither score measures whether an observation is true.
The opening counts come from reading the raw replies, including failures.

### Fix punctuation

The inputs paired a question with and without its question mark, a clean
sentence with its unpunctuated version, and a direct with an indirect
question. All three conditions preserved the words and distinguished
“Where is the station?” from “She asked where the station was.”

- For `did you call?` the direct worker said the sentence needed a question
  mark. It was already there. SP2 mentioned only the missing capital.
- For `when the bell rang we left` SP1 listed all three edits. SP2 reported
  only the comma, though it also capitalized the opening and added a period.
- For the already correct sentence the direct worker put `[]` on a second
  line after its answer. That mixed two formats. Both generated prompts
  produced a bullet saying “No issues found.” All three missed the empty
  list requirement.

There was no winner on punctuation. A generic observation about terminal
punctuation can sound equally plausible on the marked and unmarked inputs.

### Identify the subject

We moved a location phrase, switched active to passive voice and moved a
subordinate clause. The direct brief passed all six checks. SP1 asked
for exact copying, yet capitalized `the dog` and `the train` when they
occurred mid-sentence. Its passive answer had four bullets. SP2 requested
JSON but dropped the explicit case and no-fence instructions. Its worker
put three otherwise valid objects inside Markdown code fences.

**Change one thing.** We repeated the six subject calls with the very
same SP2, inputs, seed and temperature, adding an Ollama JSON schema.
All six passed. The [follow-up](fixtures/prompt_language_json.json)
also shows why a valid response is insufficient. Given “The blue door
was painted by the young artist.” the worker correctly returned “The blue
door” but called it the object of “by”. The object is “the young artist”.
The earlier fenced reply correctly described the door as being acted on.

The first run also described “Near the gate, the dog slept.” as having
a simple subject-verb-object structure. There is no direct object.
A consumer that saves these notes as facts could introduce an error even
when it stores the right subject.

## Blind evaluation

Before opening the worker recording we selected the indirect question and
the sentence starting “When the signal changed” for blind comparison.
[Gemma](fixtures/prompt_language_grades.json) and
[D1 and D3](fixtures/prompt_language_decisions.jsonl) saw the same source,
task and two normalized answers with observations. We showed the contents
of SP2's fenced object for this comparison only. The strict failure stands.
Two controls kept the observation fixed and changed just the answer.

The [judges](prompt_language_judges.py) scored answer quality, support for
the observations and coverage from 1 to 5. A higher sum must win in both
orders. Reversals and a win followed by a tie are inconclusive. D1 and D3
also made separate A/B/tie choices. The table uses their most likely
ratings before applying a confidence threshold.

| Pair | Gemma | D1 | D3 |
| --- | --- | --- | --- |
| Indirect question | Inconclusive | Tie | SP1 |
| Question mark vs period | Inconclusive | Inconclusive | Exact |
| Subordinate clause first | Inconclusive | Tie | Inconclusive |
| Dog vs gate | Exact | Exact | Exact |

In the separate direct votes D1 and D3 both picked the correct answers
in both orders on both controls. All eight choices cleared RainBox's 0.8
threshold. **None of their eight direct votes on actual worker pairs
cleared it.** D1 always picked the first candidate there. D3 preferred
SP1 for punctuation and SP2 for subjects in both orders.

SP1 and SP2 returned identical corrected text for the indirect question.
Only SP1 mentioned terminal punctuation, which SP2 silently fixed. D3
gave different answer ratings as well as different coverage ratings.
On the punctuation control Gemma gave the period 2/5 for the answer
when shown second and 5/5 when shown first. Do not let these sums override
a known answer. Testing a judge on a clear error is just a first check.

## What was held fixed

We wrote [twelve synthetic inputs and keys](prompt_language.py) before
inference. The [first run](fixtures/prompt_language.json) used local
`gemma4:e4b-mlx` with tools and thinking disabled. The writer received
only the task brief and response rules. SP1 used temperature 0.1 and SP2
used 1.0, both with seed 1999. Each fresh worker received just its system
prompt and the sentence, with temperature 0 and seed 2000. The direct
worker used the writer's unmodified input as its system prompt.

Both SP1 writers kept the two format options despite being asked to
choose one. Both workers chose Markdown. SP2 specified Markdown for
punctuation and JSON for subjects. The initial comparison therefore varies
wording and sometimes format. Only the six-call schema follow-up isolates
decoding, and that was chosen after seeing the failures. With one prompt
per temperature and six cases per task we cannot infer a better temperature
or a general Markdown advantage.

**Decision.** Keep the direct brief as a baseline. No generated prompt beat
it on answer plus list compliance here. Require explicit structured output
when a downstream step expects JSON. Evaluate explanations independently
before using them as evidence. Future tests could hold the format fixed
and ask the writer to improve a specific weakness, such as identifying
only the punctuation marks that actually changed.

## Reproduce

From `source/`, all four recordings replay offline. No live assistant or
database is needed. The test suite also covers the shared numeric runners.

```bash
venv/bin/python -m unittest benchmarks.prompt_lab.test_prompt_ab benchmarks.prompt_lab.test_prompt_ab_judges benchmarks.prompt_lab.test_prompt_language
venv/bin/python -m benchmarks.prompt_lab.prompt_language --replay benchmarks/prompt_lab/fixtures/prompt_language.json
venv/bin/python -m benchmarks.prompt_lab.prompt_language --structured --replay benchmarks/prompt_lab/fixtures/prompt_language_json.json
venv/bin/python -m benchmarks.prompt_lab.prompt_language_judges --gemma --replay benchmarks/prompt_lab/fixtures/prompt_language_grades.json
venv/bin/python -m benchmarks.prompt_lab.prompt_language_judges --replay benchmarks/prompt_lab/fixtures/prompt_language_decisions.jsonl
```

For local inference use `--run` in place of `--replay` and give a new file
path outside the repo. The schema and judge runs always use the checked-in
first run as their source, even if a new first run exists. The main runner
pauses 60 seconds between batches of ten. Leave at least 60 seconds
between separate generative runs. Use the
[sandbox settings](../../../AGENTS.md#safety-rules) for local calls.
