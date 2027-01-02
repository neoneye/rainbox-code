# A system prompt that creates tasks

**2027-01-01 · Proposal with two hand-authored language benchmarks.**
The [punctuation and subject pilot](../../benchmarks/prompt_lab/prompt_language_results.md)
tested the prompt writer, workers and judges. Gemma found the intended
subjects, but case changes and invalid output reduced the exact scores.
Enforcing JSON fixed the format failures on the same six inputs. A correct
answer still came with an incorrect explanation. Score them separately.

The [numeric pilot](../../benchmarks/prompt_lab/prompt_ab_results.md) and these two
language tasks used briefs we supplied. The upstream task generator and
the G1/G2 comparison below remain unimplemented.

Can a model design a small language task that exposes a plausible mistake,
then predict what would distinguish a good answer from a convincing wrong
one? For example, a worker that always picks the first noun may look like
a good subject detector until it encounters “Near the gate, the dog slept.”

The practical test is whether a task teaches us something we can reproduce
on fresh inputs. A high success rate can reward trivial tasks. Disagreement
alone can reward ambiguous ones.

## First system prompt for the task generator

Give Gemma a family, a language and a length limit as structured input.
For the first run use English, at most 20 words per input, and one of
`punctuation` or `subject`. The following is the proposed generator prompt G2.

```text
Design one language task for another small local model. Stay within the
supplied family, language and input length. Choose one ability to test.
Write a short public brief that makes sense without examples. State what
the worker receives, what it must return and what it must preserve.

Predict one plausible shortcut a worker might take. Describe a pair of
inputs that would expose it. The shortcut should succeed on the control
and fail on the challenge. Change one linguistic feature. Explain how an
independent reviewer could check the difference and when the case would
be ambiguous. Keep the shortcut and test design out of the public brief.

The worker will give an answer and a short list of issues it noticed.
Leave the presentation format open. Use synthetic material only. Do not
write the worker's system prompt, solve the task or supply executable code.

Return one JSON object with the keys family, brief, shortcut, control,
challenge, check and ambiguity. Each value is a short string.
```

An illustrative proposal, written by hand, would look like this.

```json
{
  "family": "subject",
  "brief": "Given one English sentence, copy the complete grammatical subject of its main clause exactly as written. Include any determiner.",
  "shortcut": "Select the first noun phrase.",
  "control": "Use a simple sentence with the subject at the beginning.",
  "challenge": "Move a final location phrase to the beginning of the same sentence.",
  "check": "The same entity remains the subject in both versions. Check the exact span in each input.",
  "ambiguity": "Exclude imperatives, coordination and subjects with disputed boundaries."
}
```

The brief defines a reusable operation. The control and challenge describe
how to make examples. Generating twenty sentences for this brief still
counts as one task. Later, withhold the family and see whether the model
can invent useful operations beyond the two starting families.

## Who sees what

1. **Task generator.** Save its proposal before running any worker.
   A reviewer checks that the public brief stands alone and that a person
   could determine a correct answer from the input. Reject duplicates,
   conflicting requirements and tasks that require external knowledge.
2. **Case author.** In a fresh context, use the approved brief and pair
   design to make synthetic inputs. An independent reviewer labels them
   from the brief alone before seeing any worker output. Record acceptable
   alternatives. Set aside disputed cases. Reserve a second pair with new
   wording for confirmation.
3. **Prompt writer.** Give it only the public brief and the shared response
   requirements. Let the writer choose Markdown or JSON. Generate SP1 at temperature 0.1 and
   SP2 at 1.0 from scratch, as in the [pilot](../../benchmarks/prompt_lab/prompt_ab_results.md). Follow the
   [prompt-writing protocol](2027-01-01-local-prompt-writing-and-node-discovery.md).
   Hide the shortcut, case designs, test sentences, keys and other prompt.
4. **Workers.** Run each prompt in a fresh context on the same input with
   the same model, seed and settings. Also run the brief plus shared response
   requirements directly. This measures what the writer added.
5. **Scorer.** Check the answer against the independent labels. Hide prompt
   identity and temperature. Record the first point where the task, case,
   prompt, answer or grading departed from the agreed contract.

Freeze one approved task and its cases across all worker comparisons.
If SP2 wins, that is evidence about SP2 on that task. It says little about
the quality of the generator until we compare several generated tasks.

## Two examples of worker output

For punctuation, ask for sentence punctuation and capitalization while
preserving every word in order. Use `did you call?` as the control.
Remove just the question mark for the challenge. For input `did you call`,
two workers could return the following equally useful answers.

```markdown
Did you call?
- The first word needs a capital letter.
- The sentence is a direct question.
```

```json
{
  "answer": "Did you call?",
  "issues": ["Lowercase opening", "Missing question mark"]
}
```

For subject identification, pair “The dog slept near the gate.” with
“Near the gate, the dog slept.” A possible answer to the second is

```markdown
the dog
- “Near the gate” tells us where the sleeping happened.
- The dog is the subject of “slept”.
```

The control starts with “The dog” and the challenge contains “the dog”.
Check the exact span against each source sentence. Include a later passive
construction to separate grammatical subject from the person performing
the action. Speaker identity and [ownership of a fact](2027-01-01-simulated-human.md)
are separate tasks.

## Compare answers without rewarding formatting

Keep the raw response. Accept either an answer line followed by Markdown
bullets or a JSON object with a string `answer` and an array of strings
`issues`. Allow an empty list for a clean input. Ask for short observable
issues, with no reward for length. Parse both into the same two fields
before showing anything to a judge. Record a parse failure separately and
retain it in the attempt count. Never silently repair a response.

| Measure | How to check it |
| --- | --- |
| Answer | For punctuation, compare words in order ignoring case and permitted punctuation, then check against accepted renderings. For subjects, compare the copied span with the labeled phrase. |
| Issues | Check each claim against the source. Record unsupported claims and missed issues separately. A persuasive explanation cannot rescue a wrong answer. |
| Presentation | Count valid responses and parse failures by format. Show the judge the same answer and issues in both formats as a bias check. |

Score the answer before revealing the issues. For disputed punctuation
send a new defensible reading to review and record it as unresolved.
If SP1 chooses Markdown and SP2 chooses JSON, the first comparison tests
the whole package. To isolate format, cross both instruction bodies with
both formats on the same cases. Keep all other settings fixed.

## How to test the generator itself

Compare two generator prompts under the same budget. G1 asks for a narrow,
checkable task. G2 adds the instruction to predict a shortcut and design
a pair that exposes it. For G1 replace G2's second paragraph with the following.

> Describe two inputs that test the ability, one control and one challenge.
> Explain how an independent reviewer could check the answers and when a
> case would be ambiguous. Leave the shortcut field empty. Keep the test
> design out of the public brief.

Match family order and seeds. Include handwritten tasks as a baseline.

Before generation, choose one simple faulty rule per family, such as
always appending a period when a mark is missing or taking the first noun
phrase. Keep these rules hidden. A reviewer applies each relevant rule and
the independent key to both cases. This tests the machinery even if the
two real workers happen to agree.

Start with two proposals per family per generator, eight attempts in all.
Report the whole sequence of counts for each generator.

- How many proposals were distinct, unambiguous and independently gradable?
- How many pairs exposed the faulty rule while their controls passed?
- How often did a real worker pass the control and fail the challenge?
- Did the same failure recur on the reserved pair? Did the writer improve
  on the direct brief without breaking the control?

Prefer the generator that produces more distinct, reproducible worker
failures per attempt at comparable cost. A task that only catches the
planted fault demonstrates coverage. Label it separately from a discovery.
If the generators tie or the differences disappear on fresh cases, retain
the simpler prompt and report the uncertainty. Eight attempts are a pilot.

## Boundaries and evidence

Use local `gemma4:e4b-mlx` in isolated contexts under
[the local model limits](../../../AGENTS.md#local-models). Free text
reintroduces instructions embedded in data. Review synthetic briefs and
inputs before use, keep task text out of judge instructions and disable
tools, network access by workers and writes to assistant state. A generated
task cannot install a prompt, execute a checker or revise its own labels.

Keep D1 and D3 votes diagnostic until they pass known-answer controls in
both orders. In the [numeric comparison](../../benchmarks/prompt_lab/prompt_ab_results.md#can-d1-or-d3-judge-the-same-outputs)
both preferred a near miss to the correct answer without a key. Test that
behavior again on language tasks before drawing conclusions about them.

Save the generator prompt, raw proposals including rejections, review
decisions and reasons, case split, labels, SP1 and SP2, raw and parsed
answers, scores, model versions, seeds, token counts and timings. Link each
failure back to its earliest cause. Only after a frozen comparison works
should a later generator see past failures. Compare that revision with
fresh sampling at equal cost on new cases.
