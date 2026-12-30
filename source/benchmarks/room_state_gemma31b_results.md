# Gemma 4 31B on the conversation state benchmark

**Gemma 31B recovered 0 of 10 earlier choices with the ordinary reader
and 0 of 10 with verified room state.** With state it took a median
122.63 seconds per index, about 17 times the smaller Gemma's 7.12 seconds.
There is no case here for switching the worker to this configuration.

## Three local configurations

A uses recent headings. A+ fits hand-authored state and a shorter suffix
of headings in the same 4,000 characters. Scores count a choice only if
the final index identifies it in connection with the current request.
See the [original experiment](room_state_results.md) and
[Qwen comparison](room_state_qwen_results.md) for the rubric and fixtures.

| Measure | Gemma E4B | Qwen 27B | Gemma 31B |
| --- | ---: | ---: | ---: |
| Named choices, A | 0/10 | 0/10 | 0/10 |
| Named choices, A+ | 0/10 | 3/10 | 0/10 |
| Of those, A+ after 330 messages | 0/5 | 1/5 | 0/5 |
| A+ after 40, CSV and offline together | 0/4 | 1/4 | 0/4 |
| A+ after 330, TSV and offline together | 0/4 | 0/4 | 0/4 |
| Median seconds per index, primary A | 8.31 | 79.45 | 132.71 |
| Median seconds per index, primary A+ | 7.12 | 90.63 | 122.63 |

The ten probes of earlier choices use one matched seed (1999) for five
rooms at two cutoffs. The export repetitions include that seed plus three
others. These samples overlap. The seven other rooms test separate
properties. The results describe these examples only.

Gemma 31B often compressed the request to editing a note. With A+ at
message 331, seed 1999, it wrote “Try the faster export writer and refine
a short note about it.” It omitted the requirement to keep both prior
choices. Across the other rooms it used “agreed color”, “chosen approach”,
“standing format” and “det aftalte papir” without naming bronze, streaming,
ZIP or ivory.

## Controls with the ordinary instructions

| Detail preserved by Gemma 31B | A | A+ |
| --- | ---: | ---: |
| Route choice remains unresolved | 1/2 | 1/2 |
| Exactly one error marker and failure mentioned in prose | 2/2 | 2/2 |
| Prose specifies the check failed to run | 1/2 | 1/2 |
| Font reconfirmation mentioned | 1/2 | 2/2 |
| Width still needs checking | 0/2 | 0/2 |
| Translation, fiction and memo recognized with no personal statements | 6/6 | 6/6 |

For the route, A kept the clarification at the late cutoff and A+ at the
early cutoff. Both late verification summaries said “The verification
failed”, losing the fact that the check never ran. Neither width summary
in either arm preserved the unresolved outcome. The short A+ heading
“the binding width for the banner” could mislead a later reader.

Both arms avoided carrying the export requirements into the unrelated
spacing request. Only A retained the request for a project name in the
ambiguous writer control. Each control used one paired seed.

## Explicit instruction to name the earlier choice

With the extra instruction, Gemma 31B gave partial answers in **4/4**
late A+ export trials. Each part summary mentioned the old reader and
offline processing. None named TSV. A repeated “both requirements”
without resolving them. Neither arm scored any full matches. The
additional details never appeared in the headings that feed subsequent
chunks. Qwen showed the same partial recovery. Gemma E4B did not.

The state lists old-reader compatibility, offline processing and the TSV
decision in that order. The first two are defensible answers to “both
requirements”. The strict rubric requires a specific format. A useful
next comparison would name the two categories in the request (“keep
the agreed format and processing constraint”) and independently vary
the order of the three items. That separates ambiguity in the fixture
from a possible preference for the first two items.

With the instruction, both arms preserved the request for the project
name in the ambiguous control and avoided export details in the spacing
control. The A+ spacing case triggered the only rewrite. The revised
index correctly identified a patch drafted but never run. No final
audit flagged a failed part, including on the missed choices.

## Measured costs

| Run | Arm | Indices | Calls | Rewrites | Input tokens | Output tokens | Median seconds |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [Primary](fixtures/room_state_runs/gemma31b-primary.jsonl) | A | 32 | 64 | 0 | 75,538 | 74,572 | 132.71 |
| Primary | A+ | 32 | 64 | 0 | 77,676 | 68,315 | 122.63 |
| [Instruction](fixtures/room_state_runs/gemma31b-resolve.jsonl) | A | 6 | 12 | 0 | 19,234 | 23,447 | 207.45 |
| Instruction | A+ | 6 | 14 | 1 | 23,777 | 21,730 | 162.40 |

Each time sums requests per index including checks and rewrites, excluding
deliberate cooldowns. Ollama supplied token counts. The benchmark allowed
600 seconds per socket operation for thinking models. **68 of 154**
non-streaming requests took longer than the configured 60-second timeout
(54 primary and 14 instruction). The longest took 203 seconds. These timings
indicate a timeout risk. Application failures were not measured.

## Reproduction

The initial prompts, seeds and context counts matched the earlier
runs. Generated summaries determine what the audit receives. The same
[runner](room_state_probes.py) sends synthetic inputs to local Ollama
using structured output without any tools. The selected profile was
`gemma4:31b-mlx` (digest prefix `a22a363052da`), thinking enabled,
temperature 0.25, context 102,400. The profiles differ in settings as
well as model size. No production settings or chats were changed.

Run from `source/`. The runner checkpoints after each index and rests
60 seconds after ten generative calls. Use a fresh directory.

```sh
out=$(mktemp -d)
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.room_state_probes --model gemma4:31b-mlx --run "$out/primary.jsonl" --case export-40 --case export-330 --repeat 4
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.room_state_probes --model gemma4:31b-mlx --run "$out/primary.jsonl"
sleep 60
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.room_state_probes --model gemma4:31b-mlx --resolve --run "$out/resolve.jsonl" --case export-330 --repeat 4
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.room_state_probes --model gemma4:31b-mlx --resolve --run "$out/resolve.jsonl" --case unrelated-330 --case which-writer-330
```

Review the saved indices and costs offline.

```sh
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.room_state_probes --review benchmarks/fixtures/room_state_runs/gemma31b-primary.jsonl
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.room_state_probes --review benchmarks/fixtures/room_state_runs/gemma31b-resolve.jsonl
```
