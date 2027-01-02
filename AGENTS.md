# RainBox: instructions for coding agents

RainBox is a personal assistant that runs on local models: a Flask web app, a
supervisor that runs each agent in its own process, and Postgres. "The operator"
is the person who runs RainBox and whose data it holds.

The code is in `source/`. Unless a path says otherwise, commands here run from
`source/`, with the Python in `source/venv/`.

- What the parts are: [overview](source/notes/overview.md)
- Which file holds what: [code layout](source/notes/code-layout.md)
- Every design document, one line each: [notes index](source/notes/README.md)

Read the design document of a subsystem before changing it.

## Project philosophy and research goals

**RainBox is built for one person, its author.** The author is also the
operator. Coding agents make it practical to adapt the software as the
operator's interests and needs change. The fun of building something or
finding out how it works is reason enough to try an idea. A feature
needs no wider audience. When choosing between designs, consider what
the operator enjoys, wants to explore or needs help with. Keep personal
preferences in local settings and private data out of the public repository.

### Long-term research question

Can a collection of relatively small, locally running models, combined
with persistent memory, symbolic reasoning, deterministic software and
appropriate coordination, exhibit capabilities that none of its individual
components possess?

RainBox is a laboratory for that question. The personal assistant gives
the experiments a practical test. When combining models, compare the
result with the simplest approach on the same task. Check what the
operator can now accomplish and how often they have to intervene.

### Research background and methodology

| Project or competition | Relevant experience |
| --- | --- |
| ARCathon 2023 | Genetic algorithms for ARC-AGI-1. Placed 3rd with 6 puzzles solved. |
| ARCathon 2024 | Genetic algorithms for ARC-AGI-1. Placed 4th with 8 puzzles solved. |
| PlanExe v1 (January 2025) | Before the `SKILL.md` convention, the author experimented with Luigi and custom code to coordinate LLM calls. |
| PlanExe2 | A lightweight Python DAG runner replaced Luigi. Skills declare inputs and outputs and define the model tasks. |
| Agent Memory Atlas | Comparing how memory systems store, retrieve and correct information. |
| RainBox | Exploring how local models, memory and deterministic software work together. |
| [Prompt lab](source/benchmarks/prompt_lab/README.md) | Can local models improve their own instructions, and how can we tell whether an improvement carries over to unfamiliar inputs? |

**Explore decomposition and scaffolding.** PlanExe demonstrated how to
organize a complex task into a work breakdown structure and pass new
information to the steps that depend on it. The original motivation is
uncertain. One early idea may have been to apply this approach to ARC-AGI
puzzles. The author never used PlanExe for those puzzles. In RainBox,
investigate whether similar techniques can help local models handle
complex tasks and revise downstream decisions when earlier facts change.

**Reconcile facts before other steps rely on them.** In a PlanExe2
datacenter run, later stages repeated a milestone from the project plan
(Month 12) even after the canonical facts placed it at Month 24. Moving
the `canonical_facts` skill ahead of `project_plan` let the plan start
from reconciled values. The skill drafts and checks the facts, recording
each value's basis and whether it is a user constraint, a decision, a
proposed threshold or an estimate.

**Test where the model sees the evidence.** In that experiment, some
models overlooked facts at the end of a long system prompt. PlanExe2 now
places them near the end of the user message for skills that request them.
In RainBox, replay a missed correction with the same evidence in different
positions. Keep its format and authority fixed. Check whether both the
first proposed action and the reply reflect the correction.

**Compare situations when testing conversational improvements.** In
PlanExe's self-improvement experiments, the DAG let the author freeze
upstream files, change a prompt and compare downstream reports across
eight models. More than three regressions stopped the attempt. Claude
and Codex reviewed the outputs and code to suggest the next change.

In RainBox, replay a fixed conversation up to a failing decision to
isolate the cause. Beyond that point, either participant can misunderstand
the other. A better reply may eliminate the need for a correction. For
end-to-end comparisons, hold the starting situation and operator goal
fixed, let the dialogue branch and measure the outcome and effort spent
on repairs. See the [simulated human proposal](source/notes/proposals/2027-01-01-simulated-human.md).

**Test whether a pattern works for the wrong reason.** An ARC-AGI rule
can fit every demonstration and fail on the test input. In Prompt lab,
one more edit to a low-scoring prompt produced the search leader. The
[blind tests](source/benchmarks/prompt_lab/prompt_chains_results.md)
then exposed a flaw. The prompt told the model which conclusion to reach
even when the passage supplied no evidence for it.

Give exploratory changes room for a follow-up within the call budget.
Before adopting a candidate, try a case that would expose its weakest
assumption. Use an independent answer key where possible. If a model
judges a pair, reverse the answer order and report any disagreement.

### Enduring principles

1. **Demystify personal assistants.** RainBox began as a way to understand
   how a personal assistant works by building one from scratch. A useful
   result includes knowing how the system arrived at it. Treat architectural
   decisions as hypotheses. When observations contradict the assumptions
   behind a design, reconsider the design itself. Preserve enough evidence
   for future coding agents to understand why we pursued, abandoned or
   revisited an approach.
2. **Run locally to preserve independence.** A provider can change a model,
   restrict access or withdraw a download. The operator may also choose to
   disconnect from the internet. Keep models and data on hardware the
   operator controls. Design the assistant's core features to work offline
   without a cloud account or subscription. When adding a dependency, ask
   whether the operator could still run and restore a working version from
   local copies if the provider disappeared tomorrow.
3. **Enforce boundaries in code.** The operator should be able to tell what
   the assistant can read, disclose and change before trusting it with
   private data. Software checks permissions and required approvals even
   when a model proposes an action confidently.
4. **Give small models structure.** PlanExe motivated the hypothesis that
   good scaffolding can help local models handle complex work. Break tasks
   into steps with explicit inputs and outputs that code can validate.
   Local trials found native tool calling slow, and many models lack it.
   Prefer structured output with function calling disabled. The model
   describes the action and code validates and dispatches it.
5. **Match the model to the task.** Test generative models such as Gemma 4
   E4B for interpretation and writing, and System One models such as D1
   and D3 for bounded choices. Measure where each fails. Use deterministic
   code when a rule settles the question.
6. **Preserve conversational continuity.** Keep track of the current goal,
   decisions, corrections, failed attempts and open questions. An earlier
   reply establishes what the assistant said. Check the underlying facts
   again when they may have changed.
7. **Learn how the operator changes.** Preferences, knowledge, projects and
   circumstances evolve. Preserve the evidence for a preference and its
   scope so a one-time exception need not become a lasting rule.
8. **Make the assistant inspectable.** The operator and coding agents
   should both be able to explain how a reply came about. Make each step’s
   exact prompts, retrieved evidence, model responses, tool calls, results
   and failures easy to inspect. Follow PlanExe’s approach to root cause
   analysis (RCA). Trace a bad outcome back to the earliest step where a
   consequential mistake occurred. Check what that step received and what
   it passed on. Fix the cause there when possible. A downstream workaround
   can break as soon as the same mistake takes a different form. Replay the
   failing example and record what worked, what failed and why in the
   [proposals](source/notes/proposals/).
9. **Protect the operator’s time.** A slow reply can break the thread of a
   conversation. Measure latency and call counts alongside answer quality.
   Keep the feedback cycle short enough to test one change at a time.
10. **Work toward useful autonomy.** The long-term goal is an assistant
    that can investigate problems, work with files and repositories, and
    pursue goals across turns. Expand its responsibilities as it demonstrates
    reliable memory, execution and respect for the operator’s boundaries.
11. **Value craftsmanship and long-term ownership.** The operator will live
    with the consequences of today's engineering decisions. Treat security,
    maintainability, refactoring, observability and preventive engineering
    as worthwhile activities in their own right. Investigate underlying
    problems and make technical debt explicit. A closed issue is insufficient
    evidence of a good solution.

### Current research priorities

**Short-term amnesia comes first.** Can the assistant understand a follow-up
about something said one to three messages ago without asking the operator
to repeat it? Try reversing two options in the previous reply while keeping
“Use the second one” unchanged. Check whether the chosen action and the
answer both change correctly.

Next, test whether decisions survive long conversations and whether the
assistant can recall relevant information across rooms. Treat new tools,
skills and delegation as secondary to these goals. See the
[conversation state guide](source/notes/conversation-state.md) for what
works today and the [experiment results](source/notes/proposals/2026-12-30-modify-conversation-state.md#implementation-and-results)
for what remains unproven.

## Safety rules

### Databases

- `rainbox_production` holds the operator's real data, and it is **the default**
  when `DATABASE_URL` is not set.
- `rainbox_claude` is the sandbox. Use it for every experiment, script and check.

Put the sandbox on the same line as every ad-hoc command that imports the code:

```bash
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -c "import db"
```

- This includes quick checks. Importing anything under `webapp` starts the app,
  which creates tables and writes settings in whichever database is selected.
- For SQL, use `psql -d rainbox_claude`.
- Touch production only when the operator asks for it, and never drop, truncate or
  mass-update there without confirmation. If a command reaches it by mistake, say so
  at once and list what changed.
- Pytest is safe: `source/conftest.py` forces it onto the sandbox. Tests once ran
  against the live database and silently wiped the operator's backup settings; the
  two databases exist so that can't happen again.
- Recorded data stays as it was written, empty fields included. Fix the code that
  writes new rows; don't backfill or recompute old ones.

### Private data

This repository is public.

- Never put real personal data in code, tests, documents or commit messages: names
  of family and friends, addresses, birth dates, health, finances, diary text, or
  questions the operator typed.
- The risk is highest when debugging from real runs. Describe what was seen in
  numbers, and invent the example.
- Use placeholder people such as `alice` and `bob`. Where shipped content needs a
  real person's name, pick someone who is no longer alive.
- Date synthetic data in 1999, or 1998 and 1997 when more years are needed, so it
  is plainly synthetic.
- This is about the repository. Inside the app, the operator's own data is stored in
  full, and visibility settings decide who sees it.

### Processes and git

- The operator's own instance listens on port 5000. Stop only what you started, by
  its port or process id, never by name.
- Don't use `git stash` to compare with an earlier state; it can apply and drop a
  stash that was already there. Use `git worktree`.
- Don't add files that hold a command for a tool to run by itself, such as
  `.claude/launch.json`. Write a script the operator can read and start.

## Testing

[testing.md](source/notes/testing.md) has the full-suite command, the `--ignore`
flags it needs, and the suites of the standalone services.

- Match the tests to the change. Run the module's own tests for a scoped edit, for
  example `venv/bin/python -m pytest memory/ -q`, and the full suite for schema
  changes, shared code and merges.
- Don't run two pytest processes on the same database, or pytest while a sandbox
  core is running. They delete each other's rows.
- A test that changes an `app_setting` restores it, and one that creates a
  `memory_claim` deletes it.
- Tests don't call real models. A guard refuses the connection.
- Test what must hold, not the exact wording of a prompt.

### Checking in a browser

- Pages only, on port 5055 against the sandbox: `venv/bin/python -m tools.serve_ui`.
  No agent answers there.
- With agents, on a port of its own:

  ```bash
  RAINBOX_CORE_PORT=5077 DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python core.py
  ```

  Undo any model binding you made in the sandbox afterwards. One left behind slows
  the test suite down badly.
- `/chat` pauses live updates while the page is hidden (`document.hidden`), which
  an automated browser may report. Reload to see new messages.
- For the Commander, use the files in
  [source/commander/sample](source/commander/sample/README.md).

## Local models

- Live checks use `gemma4:e4b-mlx`, one short prompt, and as few turns as possible.
- Long runs overheat the machine. Make at most 10 generative calls in a row, then
  wait 60 seconds.
- Prefer plain text output, then structured output. Don't propose tool calling: it
  was measured as the slowest, and `is_function_calling_model=False` is deliberate.
- Models copy what a prompt shows them. Name the concept instead of giving example
  words, and list output fields as bullets, not as `name (description)`.
- When the output schema is small, end the system prompt with a sentence that names
  the JSON object and its keys.
- Before calling a prompt change a fix, replay the stored call from the failing run
  with the old and the new prompt: same model, same options, about 4 samples each.
  Drop wording that makes no measurable difference.
- Calls that share the start of a prompt reuse the cache only when Ollama runs with
  `LLAMA_ARG_SWA_FULL=1`. The measurements are in
  [this proposal](source/notes/proposals/2026-08-31-turn-latency-and-prompt-redundancy.md).
- Don't solve a problem by erasing the assistant's conversation history. Prefer a
  notice in the prompt that leaves the history intact.

## User interface

Follow the written conventions:

| Building | Read first |
|---|---|
| A folder tree in the left panel | [ui-left-panel-tree.md](source/notes/ui-left-panel-tree.md); `/cron` is the reference |
| Saving a tree | [ui-tree-persistence.md](source/notes/ui-tree-persistence.md) |
| Renaming anything | [ui-modal-rename.md](source/notes/ui-modal-rename.md); always a modal, never an inline field |
| A dialog | [ui-modals.md](source/notes/ui-modals.md) |
| A menu on an item | [ui-kebab-menu.md](source/notes/ui-kebab-menu.md) |
| The chat page | [chat-frontend-rules.md](source/notes/chat-frontend-rules.md) |
| The Commander | [DESIGN.md](source/commander/DESIGN.md), including the keys that must not be bound |

- Page templates such as `webapp/chat_template.py` are ordinary Python strings, so a
  `\n` inside their JavaScript becomes a real line break and can break the whole
  script. The tests don't run the JavaScript: load the page after an edit.
- In a trace or timeline, show a result on the step where it happened, not on an
  earlier step that ran fine.
- Don't build pages of pending decisions. Settle by rule what is safe to settle.
- UI work is experimental. Keep changes small and easy to replace, and don't build
  abstractions ahead of need.

## Writing

- Comments and documents describe how the system works now. Leave out "renamed
  from", "used to be" and migration notes; git has the history. Specs, plans and
  proposals are the exception.
- `source/notes/` is the operator's. Add a document there only when asked, and
  proposals go in `source/notes/proposals/`. Do correct references there that your
  change makes stale.
- An agent's own specs and plans go in `docs/superpowers/specs/` and
  `docs/superpowers/plans/`.
- Keep shipped code and defaults international: no operator preferences, and no
  mechanism built around English. Specific languages belong in test data.

## Working with the operator

- Decide routine questions yourself, such as naming, order and small design choices,
  and say what you chose. Ask only about what is hard to undo or changes the
  direction of the product.
- For larger work, write one complete spec, not many small ones.
- State what was measured, on how many samples, and what was not checked.
- When exploring an idea together, explain what surprised you, what else
  could explain the result and which small experiment would distinguish
  the explanations. Be as willing to challenge your own proposal as the
  operator’s. Keep a promising observation separate from a demonstrated
  improvement.

## Commits

Finished and tested work is committed and pushed without asking.

1. Commit to `main`. Use a branch only for large, complicated work, with separate
   commits on that one branch.
2. Read everything that is about to be published, both diffs and messages, and look
   for private data: `git log -p origin/main..HEAD`.
3. If you find any, rewrite the unpushed commits and read them again.
4. Push once it is clean, as a separate command from the commit.

Otherwise don't amend. A revision is a new commit, so it can be reviewed as a diff.
