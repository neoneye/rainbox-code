"""Settings pages for the Unified diff and Python substitution benchmarks."""
from difflib import unified_diff

from flask import abort, jsonify, request

import db
from benchmarks import python_substitution, unified_diff as diff
from benchmarks.unified_diff_runner import MAX_REPEATS, Runner
from benchmarks.unified_diff_worker import FIRST_TOKEN_SECONDS
from .benchmark_views import render_benchmark_page
from .core import app

runner = Runner()
API = "/benchmark_unified_diff"
python_runner = Runner(python_substitution.SPEC_SET)
PYTHON_API = "/benchmark_python_substitution"


def _runner(python):
    return python_runner if python else runner


@app.get("/settings/benchmark/unified-diff")
def benchmark_unified_diff_page():
    return _page(False)


@app.get("/settings/benchmark/python-substitution")
def benchmark_python_substitution_page():
    return _page(True)


def _page(python):
    cases = {}
    for case in diff.CASES:
        if python:
            example = case.expected
            messages = python_substitution.messages(case)
        else:
            example = "".join(unified_diff(diff.SOURCE.splitlines(True), case.expected.splitlines(True),
                                           "a/checklist.txt", "b/checklist.txt"))
            messages = diff.messages(case)
        cases[case.name] = dict(instruction=case.instruction, example=example, messages=messages)
    if python:
        title = "Python substitution"
        prefix, api = "substitution", PYTHON_API
        metric = ("The model writes Python to edit a numbered checklist in the ReAct sandbox. "
                  "The score counts programs that produce the requested file. ")
    else:
        title = "Unified diff"
        prefix, api = "diff", API
        metric = ("The score counts valid diffs. Any amount of matching context is allowed, "
                  "including none. The Edit count shows how often the resulting file matches the request. ")
    return render_benchmark_page(
        title, metric +
        "Start a row to run all five edits, or use ▶ for one case. Use Select targets to "
        "compare reasoning settings. Start all includes visible remote providers and may "
        f"incur charges. Samples stop after {FIRST_TOKEN_SECONDS}s without a first token. Reasoning counts as output.",
        _runner(python).specs, {c.name: f"{c.difficulty.capitalize()} · {c.instruction}" for c in diff.CASES},
        prefix + "_state", prefix + "_start", prefix + "_stop", history_endpoint=prefix + "_history",
        show_warmup_toggle=True, complete_first=False,
        diff_fixture=dict(cases=cases, source=python_substitution.NUMBERED if python else diff.SOURCE,
                          python=python, results=api + "/results", limit=MAX_REPEATS,
                          firstTokenLimit=FIRST_TOKEN_SECONDS),
    )


@app.get(API + "/state")
@app.get(PYTHON_API + "/state", endpoint="substitution_state", defaults={"python": True})
def diff_state(python=False):
    selected = _runner(python)
    selected.ensure_targets_populated()
    return jsonify(selected.get_state())


@app.get(API + "/history")
@app.get(PYTHON_API + "/history", endpoint="substitution_history", defaults={"python": True})
def diff_history(python=False):
    return jsonify(db.benchmark_history(_runner(python).spec_set))


@app.get(API + "/results")
@app.get(PYTHON_API + "/results", endpoint="substitution_results", defaults={"python": True})
def diff_results(python=False):
    return jsonify(_runner(python).results(request.args.get("target_uuid"), request.args.get("case")))


@app.post(API + "/start")
@app.post(PYTHON_API + "/start", endpoint="substitution_start", defaults={"python": True})
def diff_start(python=False):
    targets = request.values.getlist("target_uuid")
    if not targets or request.is_json:
        abort(400, "Use target_uuid to select saved overrides.")
    try:
        repeats = int(request.values.get("repeats", "1"))
        if not 1 <= repeats <= MAX_REPEATS:
            abort(400, "Invalid sample count")
        indices = [int(request.values["bench"])] if "bench" in request.values else None
        started = _runner(python).start(
            app, target_uuids=targets, bench_indices=indices,
            warmup=request.values.get("warmup") == "1", num_trials=repeats,
        )
    except ValueError as exc:
        abort(400, str(exc))
    return jsonify(started=started)


@app.post(API + "/stop")
@app.post(PYTHON_API + "/stop", endpoint="substitution_stop", defaults={"python": True})
def diff_stop(python=False):
    _runner(python).stop()
    return jsonify(stopping=True)
