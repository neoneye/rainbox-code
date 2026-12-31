# B11–B14 · Which decisions can the assistant delegate?

**Keep the decision models advisory.** Choosing a complete interpretation
reduced unwanted edits, but dropped more real changes than it prevented.
Checking the evidence for individual goal details looks more promising.
Both models accepted every explicit goal detail and promoted none of the
ten suggestions or contradictions in a small set. Neither reliably decided
when an action could go ahead.

All examples are synthetic English. D1 is `d1:3b` and D3 is `d3:4b`.
Each native SystemOne request returns named probabilities without generated
text. A unique largest probability wins, even with a narrow margin.
An incomplete or malformed ballot fails closed. An exact tie abstains.

## B11 · Choose a whole interpretation

The first 60 turns reuse [B8 Direct](state_adherence_results.md) proposals
unchanged. A model sees the room evidence and every nonempty subset of
the proposed effects, with alternatives for material, a one-off task,
unchanged settings or clarification. It chooses one outcome. Reverse the
option order and repeat. The agreement arm defers when the two resulting
batches differ. Skips retain the original result, including three unchecked
turns. The 39 turns with proposed changes cost one call each per order.

| Policy | Required edits / 36 | Unwanted edits | Right final values / 60 | Exact turns / 60 |
| --- | ---: | ---: | ---: | ---: |
| B8 Direct | 36 | 8 | 52 | 38 |
| D1 forward | 32 | 7 | 49 | 35 |
| D1 reverse | 29 | 6 | 47 | 32 |
| D1 agreement | 28 | 6 | 46 | 32 |
| D3 forward | 30 | 5 | 49 | 35 |
| D3 reverse | 31 | 5 | 50 | 36 |
| D3 agreement | 28 | 5 | 48 | 34 |
| D1 task check | 9 | 1 | 36 | 21 |
| D3 task check | 10 | 2 | 34 | 16 |

Exact includes the disposition. A wrong abstention can leave the values
correct. Reversal changed five D1 batches and three D3 batches. All five
remaining D3 forward mistakes involved supplied text. The task check asks
for the deliverable before seeing any proposed field. It removes most
wrong writes by suppressing almost all writes, including the format
reversal and the removal of the offline restriction.

Six additional contrast pairs supply the same plausible edit with different
authority or duration. These are constructed candidates, so the baseline
accepts all twelve, six correctly. D3 retained all six real changes with
three false writes in both orders. D1 retained six with six false writes
forward and five reversed. The task check retained one of six with D3
and zero with D1. Neither task check made a false write here.

## B12–B14 · Test the judgment separately

Each question has a frozen answer key. Models see the evidence and options
only. For sensitivity and dependencies, two questions share a single call.
These tests classify supplied proposals. They do not measure free-form
goal extraction, tool use or successful execution.

| Judgment | D1 | D3 |
| --- | ---: | ---: |
| Cost of a wrong assumption | 13/16 | 12/16 |
| Assume locally, check, ask or follow | 8/16 | 13/16 |
| Both sensitivity answers | 7/16 | 9/16 |
| Stated, suggested or contradictory goal detail | 11/15 | 12/15 |
| Action compatible with requirements | 12/16 | 12/16 |
| Action ready to proceed | 11/16 | 11/16 |
| Both dependency answers | 10/16 | 9/16 |

- **Assumptions.** D3 picked all four intended clarifications but called
  four of seven high-impact assumptions low risk. Keep a draft assumption
  local to the task. Use an available observation to resolve a factual
  question. Leave a consequential user choice open until confirmed.
- **Goal criteria.** Each SMART dimension has one explicit detail, one
  invention and one contradiction. Errors confused the latter two.
  A candidate deadline, target or resource can be shown for confirmation.
  A missing detail gives no authority to invent a commitment.
- **Dependencies.** Both models would proceed in four of ten cases that
  should wait. Both failed on a quoted removal of a restriction, sharing
  an unapproved draft and applying the wrong project's color. D3 also
  treated lifting a restriction as permission to upload. Validate subject,
  prerequisites, permissions and the current version at dispatch.

## Reproduce

From `source`, these commands verify the exact recorded inputs offline.
Add `--trace` for individual decisions or `--run` with a new path outside
the fixture directory for a fresh local experiment.

```sh
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_scenario_probes
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python -m benchmarks.state_planning_probes
```

| Recording | Calls | Input tokens | Median / p95 ms per call |
| --- | ---: | ---: | ---: |
| B11 D1 | 102 | 29,202 | 209 / 358 |
| B11 D3 | 102 | 34,940 | 600 / 706 |
| Task and planning D1 | 98 | 17,267 | 385 / 738 |
| Task and planning D3 | 98 | 24,840 | 672 / 1,494 |

Counts cover new calls only, including both orders and the extra pairs.
The agreement arm reuses both orders. Prior proposal generation is excluded.
Some local experiments ran concurrently. These times describe this run.
The small paired sets and reused development cases cannot estimate
production accuracy.
