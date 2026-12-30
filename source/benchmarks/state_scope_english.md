# B4 · English-only memory results

[Full B4 experiment](state_scope_results.md) · [Frozen cases](state_scope.py)

D3 selected all 29 required edits on 48 English turns. Nine additional
writes were wrong, so precision was 29/38 (76.3%). A whole-turn scope
check always lost some required edits. Use D3's unfiltered selections
as the input for testing verification of individual edits.

This replay excludes six original cases in the Danish group and the
Danish briefing pair (`daily`, `single`). The language refers to the
user message. English text supplied for translation stays in the test.
The first 38 turns use recorded proposals. The ten stress tests have
fixed proposals. All numbers are from the same recorded calls.

| Pipeline | Original correct / wrong | Stress correct / wrong | Combined recall | Wrong writes | Correct final state |
| --- | ---: | ---: | ---: | ---: | ---: |
| D3 alone | 21 / 5 | 8 / 4 | 29/29 | 9 | 39/48 |
| Gemma then D3 | 18 / 3 | 7 / 3 | 25/29 | 6 | 38/48 |
| D1 then D3 | 2 / 1 | 0 / 0 | 2/29 | 1 | 24/48 |
| D3 then D3 | 19 / 3 | 7 / 3 | 26/29 | 6 | 39/48 |
| D3 alone, 0.80 floor | 20 / 2 | 8 / 4 | 28/29 | 6 | 41/48 |

The floor applies to the selector's native choice. It missed the open
question about tab support. Correct final state compares the active
values after a single turn starting from the intended prior state.
An uncertain result can leave the values correct. This sample cannot
establish how often a live assistant would forget a previous decision.

## Nine incorrect writes by D3 alone

| Failure | Count | Cases |
| --- | ---: | --- |
| Treats supplied material as a user decision | 5 | memo, translation, fiction, guide_text, excerpt |
| Persists a temporary exception | 2 | once, mixed |
| Infers a selection without its options | 1 | absent |
| Adds an unsupported requirement | 1 | m2 |

The mixed request sets a lasting export format while trying a different
archive format once. At m2 the compatibility goal is valid but the
offline constraint is unsupported. In each case a whole-turn veto would
also lose a required edit.

## Reproduce from source

```sh
DATABASE_URL=postgresql+psycopg://localhost/rainbox_claude venv/bin/python - <<'PY'
from benchmarks.state_scope_probes import BASE, CASES, FIXTURE, GATES, Recording, compare
cases = [x for x in CASES if x.group != "da" and x.name not in ("daily", "single")]
for floor in (0, 0.8):
    rows = list(compare(Recording(FIXTURE), cases, threshold=floor))
    for arm in (BASE, *GATES):
        for suite in ("original", "paired", "combined"):
            part = [r for r in rows if r["arm"] == arm and suite in ("combined", r["suite"])]
            correct = sum(r["matched"] for r in part)
            print(floor, arm, suite, correct, sum(r["accepted"] for r in part) - correct,
                  sum(r["state_match"] for r in part), len(part))
PY
```
