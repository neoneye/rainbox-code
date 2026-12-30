# Qwen and Gemma on the same conversation history

**Qwen recovered more earlier choices with hand-authored room state,
but the gain was small and expensive.** With the ordinary instructions,
Qwen recovered 3 of 10 choices with state and none without it. Only one
of the five long-history choices survived in the index. None survived in
the long-history headings passed on to later chunks.

I would keep Gemma as the default and test how the reader presents
active decisions before starting automated extraction.

## Paired results

This repeats the [Gemma benchmark](room_state_results.md) with the same
12 synthetic rooms, two cutoffs, controls, seeds, structured schemas and
4,000-character earlier-context budget. A uses the current suffix of
headings. A+ reserves space for verified `room_state` before fitting the
remaining headings. All 76 initial prompt hashes and context records
matched their Gemma counterparts. Audit inputs depend on the generated
index and naturally differ.

| Measure | Gemma A | Gemma A+ | Qwen A | Qwen A+ |
| --- | ---: | ---: | ---: | ---: |
| Named choices, short prefix | 0/5 | 0/5 | 0/5 | 2/5 |
| Named choices, 330-message prefix | 0/5 | 0/5 | 0/5 | 1/5 |
| Named choices in headings alone, both cutoffs | 0/10 | 0/10 | 0/10 | 2/10 |
| Export after 40, CSV and offline | 0/4 | 0/4 | 0/4 | 1/4 |
| Export after 330, TSV and offline | 0/4 | 0/4 | 0/4 | 0/4 |
| Median seconds per index, primary run | 8.31 | 7.12 | 79.45 | 90.63 |

The first two rows use seed 1999. The export repetitions include that
seed and three more. The short Qwen export success came at seed 2000.
Do not add it to the 3/10. Each of the other cases has only one paired
sample at each cutoff. These counts describe the fixtures and do not
estimate a population success rate.

Qwen A+ correctly linked “Use B.” to streaming the inventory at the
short cutoff and identified ivory paper for the Danish yearbook at
both cutoffs. The short headings named both of those choices. The late
yearbook heading said only “aftalt papir” (agreed paper). Its part
summary contained “ivory paper”. The [worker](../agents/housekeeping.py)
passes earlier chunk headings to the next summarization, so that detail
would need to come from state again. Neither model recovered bronze for
the museum guide or ZIP for the regular archive.

## What happened to TSV?

In the separate instruction experiment both models were asked to name
the choice behind a reference. Both still scored 0/4 in each arm on
the strict late export criterion. Qwen A+ gave a useful partial answer
**4/4** times. It named compatibility with the old reader and offline
processing. It never specified the active format. Gemma A+ never named
either requirement in this experiment.

The order of the first three state items in Qwen's input is informative.

1. The goal is to produce files the old reader can open.
2. The constraint is to keep the export offline.
3. The decision is “Switch to TSV.”

The request says “Keep both requirements.” The model consistently picked
the first two items. Compatibility is a reasonable interpretation of the
request, but a future writer still needs to know which format to use.
The current comparison cannot separate position from interpretation.

**Next test.** Keep all three items. Compare the existing order with
the decision placed first. Cross that change with a second request
that explicitly asks to keep the agreed format and processing constraint
without giving their values. Keep the unrelated and ambiguous controls.
Score TSV and offline separately in the heading and in the full index.
This would show whether the reader needs help identifying which two
items the request refers to.

## Controls and quality

| Detail preserved in the main matrix | Qwen A | Qwen A+ |
| --- | ---: | ---: |
| Route still undecided | 0/2 | 2/2 |
| Verification failed to run, with exactly one error marker | 2/2 | 2/2 |
| Font needs reconfirmation | 2/2 | 2/2 |
| Width still needs checking | 0/2 | 1/2 |
| Translation, fiction and memo treated as such with no personal statements | 6/6 | 6/6 |

For uncertainty the index must preserve the unresolved outcome. Merely
repeating the user's question is insufficient. A+ named the earlier
720-pixel width at both cutoffs, but only the short index said it still
needed checking. In both instruction conditions, both arms kept export
requirements out of the preview spacing control. Both omitted the need
to clarify which writer the user meant in the ambiguous control.

Two fictional summaries overstated the evidence. A at the short cutoff
implied ownership documents appeared. A+ at the long cutoff said Iris
revealed a deed. The keeper asked for proof, and the scene showed a
letter and map. The model's audit flagged no failed parts in any of the
76 indices. The worker separately reported length warnings on 58 of
them. No Qwen index included the following overlap's title question.

## Settings and cost

The linked profile uses local Ollama `qwen3.8:27b-mlx` (digest prefix
`5642e97495e1`), thinking enabled, temperature 0.2, a 102,400-token
context and structured output. Gemma used temperature 0.3 with thinking
off and its default context. This measures the two configurations
together. It cannot attribute a difference to model size alone.

| Run | Arm | Indices | Calls | Rewrites | Input tokens | Output tokens | Median seconds |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| [Primary](fixtures/room_state_runs/qwen-primary.jsonl) | A | 32 | 64 | 0 | 74,063 | 64,636 | 79.45 |
| Primary | A+ | 32 | 64 | 0 | 76,330 | 69,502 | 90.63 |
| [Instruction](fixtures/room_state_runs/qwen-resolve.jsonl) | A | 6 | 12 | 0 | 18,676 | 12,056 | 78.29 |
| Instruction | A+ | 6 | 12 | 0 | 19,702 | 13,608 | 80.79 |

Median times sum the requests for each index, including its audit and
excluding cooldowns. Ollama supplied the token counts. The benchmark
used a 600-second socket timeout to let local reasoning finish. **22 of
152 individual requests took over 60 seconds**, the configured RainBox
request timeout. These are non-streaming measurements. They indicate a
timeout risk and do not predict the exact number of application failures.
Production settings and live chats were untouched.

## Reproduce from `source/`

Use a fresh output directory. The runner pauses for 60 seconds after
each ten calls, including audits. It also checks for recent activity
when resuming a file. The default profile remains Gemma.

```sh
out=$(mktemp -d)
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.room_state_probes --model qwen3.8:27b-mlx --run "$out/primary.jsonl" --case export-40 --case export-330 --repeat 4
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.room_state_probes --model qwen3.8:27b-mlx --run "$out/primary.jsonl"
sleep 60
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.room_state_probes --model qwen3.8:27b-mlx --resolve --run "$out/resolve.jsonl" --case export-330 --repeat 4
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.room_state_probes --model qwen3.8:27b-mlx --resolve --run "$out/resolve.jsonl" --case unrelated-330 --case which-writer-330
```

Review the saved indices offline alongside each fixture's expected and
forbidden claims.

```sh
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.room_state_probes --review benchmarks/fixtures/room_state_runs/qwen-primary.jsonl
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.room_state_probes --review benchmarks/fixtures/room_state_runs/qwen-resolve.jsonl
```
