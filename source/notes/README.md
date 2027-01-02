# Notes index

One line per document. Design docs describe **current state** (git holds the
history); `proposals/` holds design-time intent and reviews.

## Start here

- [overview.md](overview.md) — what rainbox consists of: launcher and core,
  the agent roles and their classes, the model toolkit, group chat.
- [setup.md](setup.md) — install: venv, the Postgres databases, pgvector,
  model providers; the first run and the pages to open.
- [code-layout.md](code-layout.md) — which package and which file holds
  what, including the `webapp/` package.

## Operating rainbox

- [operator-guide.md](operator-guide.md) — start the app, pages map, chat
  workflow, memory commands, evals, backup, troubleshooting.
- [backup.md](backup.md) — encrypted database backups (age + zstd): keys,
  scheduling, git push, restore, threat model.
- [testing.md](testing.md) — running the suite, the sandbox database, marker
  tests, known failures.
- [cleanups.md](cleanups.md) — the deferred-work backlog: what is stale,
  untidy or wrong, where it is, and why it was left.
- [deep-research-tryout.md](deep-research-tryout.md) — operator walkthrough
  for `python -m research`: model group setup, search keys, example runs,
  troubleshooting.

## Subsystem designs

- [supervisor-design.md](supervisor-design.md) — the core runtime: the
  inbox→journal queue, spawn-on-demand child processes, heartbeat watchdog,
  recovery, routing, the agent class hierarchy.
- [supervisor-walkthrough.md](supervisor-walkthrough.md) — the same runtime
  step by step: spawning an agent, the supervisor loop, the agent process,
  heartbeat and kill, the socket wire format, journal routing.
- [agent-loop-assessment.md](agent-loop-assessment.md) — the supervisor
  judged as a loop for running AI agents: what is right, what is missing,
  how it compares, where to go next.
- [settings-design.md](settings-design.md) — typed operator settings: the
  code-owned registry, DB → env → default resolution with provenance, the
  /settings/configuration page, Q&A repopulate actions.
- [assistant-design.md](assistant-design.md) — the ReAct loop: capability
  registry, acceptance-criteria step 0, write tiers (log-and-undo /
  confirm), undo ledger, controls, trace, worker-failure recovery, chat
  notices, inspector.
- [conversation-state.md](conversation-state.md) — what the three opt-in
  Assistant modes carry between turns, how to check a change in the trace,
  and what the experiments established.
- [housekeeping-design.md](housekeeping-design.md) — the work that follows a
  turn: one queue, giving way to a new message, the job log and its pages;
  a room's chunk summaries and topics, and the room's background a turn is
  given from them.
- [second-opinion-design.md](second-opinion-design.md) — the independent LLM
  review that gates `python_run` before execution: verdict, prompts, model
  binding, fail-open policy, inspector rendering.
- [prompt-design.md](prompt-design.md) — versioned system prompts: folder
  tree, clone lineage + diff, explicit Edit → Save, direct-chat linking.
- [persona-design.md](persona-design.md) — the /persona page:
  a folder tree of assistant personas with append-only revisions.
- [cron-design.md](cron-design.md) — the scheduler: folder tree, action
  types, firing, outcomes, retries, reminders.
- [kanban-design.md](kanban-design.md) — boards as a coordination ledger:
  worker leases, authority dispatcher, serializations, assistant
  capabilities.
- [find-uuid-design.md](find-uuid-design.md) — the cross-table uuid
  resolver behind /find and the assistant's `find_uuid` action:
  exact/substring/fuzzy/mention passes, sources, ranking, Q&A shields.
- [git-design.md](git-design.md) — the /git page: registered-repo pointers,
  the guarded tree save, read-only inspection (two rev-parse reads, fixed
  argv, 5 s timeout), deliberate non-goals.
- [../commander/DESIGN.md](../commander/DESIGN.md) — the /commander page,
  a component of its own in `source/commander/`: the two-panel file
  manager, its keys, the Action wizard and each of its actions (the eight
  that change the disk, and Download, Go to, Filter, Search, Sort, Open, Reveal), the
  inspector and its modes, editing a file's text or its bytes, the
  workers, who may use it.
- [profile-design.md](profile-design.md) — person profiles: the
  field-registry-driven form + validator, sparse data JSONB, the
  server-owned `dynamic` and `calibration` subtrees, built-in locale
  templates.
- [profile-guidance.md](profile-guidance.md) — the profile-driven prompt
  blocks (formatting guide + knowledge calibration): architecture, the
  default-off switches, and the verification/enablement runbook (tests →
  browser → prompt inspection → live evals → release gate).
- [direct-chat.md](direct-chat.md) — one-to-one operator↔model rooms:
  turn lifecycle, model resolution (room pick → global default), linked
  system prompts, streaming rows, transcript editing.
- [skills-design.md](skills-design.md) — procedural skills: file format,
  overlay resolution, inert candidates, retrieval + injection budgets.
- [qa-system.md](qa-system.md) — the curated Q&A knowledge base: registry,
  retrieval, dynamic handlers, shields; links to the design-only
  [follow-up navigation and gap-discovery proposal](proposals/2026-07-21-qa-followup-questions.md).
- [voice-and-services.md](voice-and-services.md) — the side services map:
  Whisper STT, Kokoro TTS, Telegram and Discord bridges, multimodal demo proxy.
- [llm-providers.md](llm-providers.md) — the Ollama-first provider registry
  (also Jan and LM Studio): sync, resolution, probes, adding a provider.
- [deep-research.md](deep-research.md) — the research pipeline: pluggable
  web search, SSRF-guarded fetching, subtask researchers, cited reports,
  injection posture.
- [benchmarks.md](benchmarks.md) — the benchmark harnesses and their
  killable subprocess runner shape.

## Memory

- [memory-architecture.md](memory-architecture.md) — the full memory system:
  claims/evidence/tombstones, governed writes, retrieval, embeddings,
  review UI, telemetry, eval loop.
- [memory-overview.md](memory-overview.md) — the short version: claims and
  evidence, the chat commands, what a chat turn retrieves, feedback and
  evals.
- [memory-commands.md](memory-commands.md) — the operator chat commands
  (remember / forget / confirm / correct / recall / explain).
- [memory-trust-hardening-tryout.md](memory-trust-hardening-tryout.md) —
  hands-on verification guide for the trust guarantees.
- [relevance-telemetry.md](relevance-telemetry.md) — the retrieval_event
  log: producers, stages, rollups, interpretation.
- [eval-loop.md](eval-loop.md) — feedback → eval case → run → gate →
  optimizer.
- [eval-playbook.md](eval-playbook.md) — the practical eval workflow.
- [evals-design.md](evals-design.md) — the `evals/` framework internals:
  case model, run lifecycle, scoring math, comparison/gate/optimizer/monitor
  mechanics, extension points.
- `memory-systems/` — comparative survey of external memory systems.

## Data & frontend conventions

- [data-model.md](data-model.md) — the Postgres tables and design notes.
- [postgres-layer.md](postgres-layer.md) — the tables at a glance by
  feature, column conventions, and the queue helpers in `db/`.
- [chat-frontend-rules.md](chat-frontend-rules.md) — the /chat idle-cost
  rules (no polling, SSE, streaming) and template-editing gotchas.
- [ui-left-panel-tree.md](ui-left-panel-tree.md) — the shared folder-tree
  pattern (/chat, /cron, /kanban, /git, /settings/bridges) and its porting checklist.
- [ui-tree-persistence.md](ui-tree-persistence.md) — how a tree page saves:
  the PUT never creates or deletes, create/delete are their own endpoints.
- [ui-modals.md](ui-modals.md) — the app-wide modal pattern.
- [ui-modal-rename.md](ui-modal-rename.md) — renaming is modal-confirmed
  (click-to-rename name display, Cancel/Rename only) and why.
- [ui-kebab-menu.md](ui-kebab-menu.md) — the 3-dot overflow menu pattern:
  fixed positioning, viewport clamping (flip above when below won't fit).

## Proposals & reviews

For conversation state, start with the
[implementation and results](proposals/2026-12-30-modify-conversation-state.md#implementation-and-results).
The [reader results](proposals/2026-12-30-conversation-state-and-fading-history.md#reader-results)
explain why the summary experiment stopped before extraction.
The [notation experiment](proposals/2027-01-01-conversation-state-notation.md)
proposes testing Prolog-style facts, Python-style edits and rule-based replay separately.
The [simulated human proposal](proposals/2027-01-01-simulated-human.md)
describes how to compare conversations when the operator's next reply
depends on what the assistant does.
The [local prompt writing and node discovery proposal](proposals/2027-01-01-local-prompt-writing-and-node-discovery.md)
asks whether a local model can improve a downstream prompt, judge the
result or identify a missing step.
The [prompt evolution proposal](proposals/2027-01-02-evolving-prompts-for-conversation-state.md)
asks whether evolving a local prompt repairs more memory errors than
generating fresh prompts on the same budget. It starts with name ownership.
The [specialist prompts proposal](proposals/2027-01-02-specialists-and-prompt-hybrids.md)
asks whether a hybrid can inherit different strengths from two prompts
that tie overall but excel on different inputs.
The [office of domain experts proposal](proposals/2027-01-02-office-of-domain-experts.md)
compares referrals, group conversations, a bulletin board and competing
teams. Its [room builder](proposals/2027-01-02-office-of-domain-experts.md#when-the-receptionist-calls-the-room-builder)
chooses a local template and explores a new design with optional cloud
assistance when the catalog falls short.
The [task generator proposal](proposals/2027-01-01-a-system-prompt-that-creates-tasks.md)
asks whether a local model can invent language tasks that expose repeatable
errors. It also describes how to compare Markdown and JSON answers.

- `proposals/` — dated design proposals and reviews; start with
  [2026-06-25-security-review-mitigations.md](proposals/2026-06-25-security-review-mitigations.md)
  (the open control-plane findings referenced throughout the docs above).
