"""Settings → Benchmark → Unified diff."""
from difflib import unified_diff

from flask import abort, jsonify, request

import db
from benchmarks import unified_diff as diff
from benchmarks.unified_diff_runner import MAX_REPEATS, Runner
from benchmarks.unified_diff_worker import FIRST_TOKEN_SECONDS
from .benchmark_views import render_benchmark_page
from .core import app

runner = Runner()
API = "/benchmark_unified_diff"


@app.get("/settings/benchmark/unified-diff")
def benchmark_unified_diff_page():
    cases = {}
    for case in diff.CASES:
        example = unified_diff(diff.SOURCE.splitlines(True), case.expected.splitlines(True),
                               "a/checklist.txt", "b/checklist.txt")
        cases[case.name] = dict(instruction=case.instruction, example="".join(example),
                                messages=diff.messages(case))
    return render_benchmark_page(
        "Unified diff",
        "Start a row to run all five edits, or use ▶ for one case. Use Select targets to "
        "compare reasoning settings. Start all includes visible remote providers and may "
        "incur charges. The score counts valid diffs. Any amount of matching context is allowed, "
        "including none. The Edit count shows how often the resulting file matches the request. "
        f"Samples stop after {FIRST_TOKEN_SECONDS}s without a first token. Reasoning counts as output.",
        runner.specs, {c.name: f"{c.difficulty.capitalize()} · {c.instruction}" for c in diff.CASES},
        "diff_state", "diff_start", "diff_stop", history_endpoint="diff_history",
        show_warmup_toggle=True, complete_first=False,
        diff_fixture=dict(cases=cases, source=diff.SOURCE, limit=MAX_REPEATS,
                          firstTokenLimit=FIRST_TOKEN_SECONDS),
    )


@app.get(API + "/state")
def diff_state():
    runner.ensure_targets_populated()
    return jsonify(runner.get_state())


@app.get(API + "/history")
def diff_history():
    return jsonify(db.benchmark_history(runner.spec_set))


@app.get(API + "/results")
def diff_results():
    return jsonify(runner.results(request.args.get("target_uuid"), request.args.get("case")))


@app.post(API + "/start")
def diff_start():
    targets = request.values.getlist("target_uuid")
    if not targets or request.is_json:
        abort(400, "Use target_uuid to select saved overrides.")
    try:
        repeats = int(request.values.get("repeats", "1"))
        if not 1 <= repeats <= MAX_REPEATS:
            abort(400, "Invalid sample count")
        indices = [int(request.values["bench"])] if "bench" in request.values else None
        started = runner.start(app, target_uuids=targets, bench_indices=indices,
                               warmup=request.values.get("warmup") == "1", num_trials=repeats)
    except ValueError as exc:
        abort(400, str(exc))
    return jsonify(started=started)


@app.post(API + "/stop")
def diff_stop():
    runner.stop()
    return jsonify(stopping=True)
