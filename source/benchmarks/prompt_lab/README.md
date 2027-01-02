# Prompt lab

Open **Settings → Benchmark → Prompt lab** at
`/settings/benchmark/prompts`. This is a local experiment. It does not
change any assistant prompt or use the operator's conversations.

## Run and inspect a search

Run Ollama on loopback port 11434 with `gemma4:e4b-mlx` installed locally.
The psychological reading demo also uses local `d3:4b` to break consequential
ties. D3 comparisons without a usable vote have no effect on the rating.
For a UI-only sandbox, run the following from `source/` and open
[Prompt lab](http://127.0.0.1:5055/settings/benchmark/prompts).

```sh
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m tools.serve_ui
```

1. Choose an experiment and set the budget from 1 to 150 calls. **Start
   search** writes five candidates before testing the first one. A small
   budget can end before any grade arrives. The budget includes writing,
   feedback, generation, retries, grading and tie-break calls.
2. Watch the current call and generation. The page polls once per second.
   Cards appear when a prompt is accepted. A partial count shows the
   number of graded inputs. Only candidates with three grades can advance.
   An answer that exhausts both output limits in the psychology demo
   leaves that candidate incomplete. Click a card or a leading score to
   inspect the prompt, its parents, the change, examples and raw calls.
3. **Stop** interrupts a cooling break or stops the active child process
   and closes its model connection. Closing the tab leaves the search
   running. Return to the page to inspect it. The benchmark slot stays
   occupied until the worker exits. The worker waits 60 seconds after
   ten calls before issuing another.
4. **Continue** adds the selected number of calls to the current count.
   It verifies the Gemma digest and replays earlier requests in memory
   before any new inference. An interrupted request without a recorded
   response is retried. The counter shows completed requests. The run stops at
   the 100-node ceiling, including the shared goal.
5. **Save run** downloads a JSON snapshot containing the graph, model
   requests, responses and timings. Keep it private. The server holds one
   run in memory. A new search or server restart replaces it. A download
   is an inspection record and cannot be loaded by the UI. For durable,
   resumable experiments use the CLI below.

## Finding a call in Activity

On [Activity](http://127.0.0.1:5055/activity), look for
`benchmark.prompt_lab` under **By caller**. Refresh during a web search
to see new requests. Open a row under **Recent calls** for Gemma's
messages and response or D3's state, questions and reply. Failed requests
appear in the errors panel. Activity retains text for 14 days and metrics
for 90 days, independently of the in-memory graph.

Continuing a search records only new requests. Model checks, interrupted
workers, offline replay and standalone CLI journals add no rows.

## Reading the graph

The starting instruction is the unscored goal. Navy marks the best four
fully evaluated prompts so far. A check mark closes a generation. Dashed
lines carry a survivor into the next generation, where it is scored on
the new batch. Green links combine two parents. Orange links show a
single edit. Purple links connect a vague or wild edit to its immediate
follow-up. The intermediate can lose and its child can still advance.

Every prompt in one generation sees the same three inputs. Sampling favors
the least used inputs and avoids immediate repetition when possible.
A reused result comes from the same prompt and input. Writers can see a
sample of development answers during mutation. These scores are useful
for search, but they do not measure performance on unseen inputs.

| Experiment | Inputs and scoring |
| --- | --- |
| Psychological reading | Starts with “Psychoanalyse the following text.” Uses the [passage collection](fixtures/interpret_passages.json), excluding indices 6 and 7. Gemma rates six criteria from 1 to 5. Add the three totals and the weakest total again, then divide by four. D3 compares tied answers in both orders for first place or a tie across the selection cutoff. |
| Detect excessive praise | Uses [12 synthetic pairs](generosity.py) of evidence and a response. Each worker returns a boolean and a short reason. Python checks the answer against the hidden label. Invalid output scores zero. The card counts correct classifications out of three. A reason must be present, but its quality is ungraded. Ties favor shorter prompts, then earlier IDs. |

The binary task uses the same weighted ranking internally. For three
binary grades this orders prompts exactly by the number correct. The
examples include both justified praise and exaggerated praise. A small
set can reward an unhelpful shortcut. Inspect false positives and missed
cases before drawing conclusions. Treat psychological interpretations as
model output. The [blind tests](prompt_chains_results.md) found unsupported
inferences even in highly rated answers.

## Reproduce the psychology search from the command line

Use a fresh private directory for each experiment. From `source/`:

```sh
export DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude
run=$(mktemp -d)
venv/bin/python -m benchmarks.prompt_lab.prompt_three "$run" --chains --live --kpi-action-from 6 --regression-from 6
venv/bin/python -m benchmarks.prompt_lab.prompt_generations_view "$run" --three
```

Open `report.html` in that directory. The report generator replays the
journal offline. Repeat the first Python command with the same directory
to finish an interrupted first block. Append `--resume-at 150` for the
next block once the first 150 calls are recorded. Repeat with
`--resume-at 300` after 300 calls. Rebuild the report after each block.
The CLI and UI share the search engine. They have separate run storage
and the CLI does not acquire the web benchmark slot. Run only one at a time.

## Research trail

| Question | Results |
| --- | --- |
| Can a local model write a prompt and judge its answers? | [Numeric pilot](prompt_ab_results.md) · [Language tasks](prompt_language_results.md) |
| What helps a prompt change direction? | [Interpretation, critique and hybrids](prompt_interpret_results.md) · [Divergence](prompt_diverge_results.md) |
| How do we explore and select? | [Tree](prompt_tree_results.md) · [Generations](prompt_generations_results.md) · [Three passages](prompt_three_results.md) |
| Does the score transfer? | [Pairwise judging](prompt_pairwise_results.md) · [Follow-ups and blind tests](prompt_chains_results.md) |
| Can we measure a useful RainBox behavior? | [Proposed conversation-state trial](../../notes/proposals/2027-01-02-evolving-prompts-for-conversation-state.md) |

The [runner](live.py) publishes progress from the [search](prompt_three.py).
The [web routes](../../webapp/benchmark_prompt_views.py) serve the
[interactive graph](../../static/prompt-lab.js). Run the offline checks
from `source/` with `venv/bin/python -m pytest -q benchmarks/prompt_lab webapp/test_benchmark_prompt_views.py`.
