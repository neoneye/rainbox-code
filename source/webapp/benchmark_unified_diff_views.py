"""Settings → Benchmark → Unified diff."""
from difflib import unified_diff
from http.client import HTTPException

from flask import abort, jsonify, render_template_string, request

from benchmarks import unified_diff as diff
from benchmarks.unified_diff_runner import MAX_REPEATS, Runner, targets
from .core import app

runner = Runner(app)
API = "/benchmark_unified_diff"


@app.get("/settings/benchmark/unified-diff")
def benchmark_unified_diff_page():
    cases = []
    for case in diff.CASES:
        example = unified_diff(diff.SOURCE.splitlines(True), case.expected.splitlines(True),
                               "a/checklist.txt", "b/checklist.txt")
        cases.append(dict(name=case.name, difficulty=case.difficulty, instruction=case.instruction,
                          example="".join(example)))
    return render_template_string(PAGE, cases=cases, default_model=diff.MODEL, limit=MAX_REPEATS,
                                  checklist=diff.SOURCE, system=diff.SYSTEM)


@app.get(API + "/models")
def diff_models():
    try:
        return jsonify(models=sorted(targets()))
    except (OSError, RuntimeError, ValueError, HTTPException):
        return jsonify(error="Could not list local models. Check that Ollama is running."), 503


@app.get(API + "/state")
def diff_state():
    return jsonify(runner.snapshot(request.args.get("run"), request.args.get("after", 0, type=int)))


@app.post(API + "/start")
def diff_start():
    data = request.get_json()
    if not isinstance(data, dict):
        abort(400)
    models, repeats = data.get("models"), data.get("repeats", 1)
    cases = [c for c in diff.CASES if data.get("case") in (None, c.name)]
    if (not cases or type(repeats) is not int or not 1 <= repeats <= MAX_REPEATS
            or not isinstance(models, list) or not models or not all(isinstance(m, str) for m in models)
            or len(set(models)) != len(models)):
        return jsonify(error="Choose local models, a case and a valid sample count."), 400
    try:
        available = targets()
    except (OSError, RuntimeError, ValueError, HTTPException):
        return jsonify(error="Could not reach local Ollama."), 503
    if not all(name in available for name in models):
        return jsonify(error="A selected model is unavailable. Refresh the model list."), 400
    try:
        return jsonify(run=runner.start({m: available[m] for m in models}, cases, repeats))
    except ValueError as exc:
        return jsonify(error=str(exc)), 409


@app.post(API + "/stop")
def diff_stop():
    data = request.get_json()
    if not isinstance(data, dict):
        abort(400)
    try:
        runner.stop(data.get("run"))
        return jsonify(stopping=True)
    except ValueError as exc:
        return jsonify(error=str(exc)), 409


PAGE = """
<!doctype html>
<html lang="en">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Unified diff — rainbox</title>
<link rel="stylesheet" href="{{ url_for('static', filename='unified-diff.css') }}">
{% include "_nav.html" %}
<main class="pp-content ud">
  <header>
    <h1>Unified diff</h1>
    <button id="back" hidden>Back to live results</button>
    <button id="open">Open JSONL</button><input id="file" type="file" accept=".jsonl,.ndjson" hidden>
    <button id="save" disabled>Save JSONL ↓</button>
  </header>
  <p>Can local models write a patch that makes exactly the requested edit?</p>
  <section class="setup">
    <div class="controls">
      <details id="picker">
        <summary id="chosen">Loading models…</summary>
        <div id="models"></div>
      </details>
      <label>Cases
        <select id="cases"><option value="">All five</option>
          {% for c in cases %}<option value="{{ c.name }}">{{ c.name|replace('_',' ')|capitalize }}</option>{% endfor %}
        </select>
      </label>
      <label>Samples per case
        <input id="repeats" type="number" min="1" max="{{ limit }}" value="1" required>
      </label>
      <button id="start" disabled>Start</button><button id="stop" disabled>Stop</button>
    </div>
    <div class="status">
      <span id="status" role="status">Connecting…</span><span id="count"></span>
    </div>
    <progress id="progress" aria-label="Completed calls" value="0" max="1"></progress>
  </section>
  <p id="error" role="alert" hidden></p>
  <div id="results"></div>
  <p class="key"><b>Strict</b> checks headers, line ranges and context.
    <b>Git</b> runs <code>git apply --check</code> and may accept shifted lines.
    <b>Exact</b> requires a strict patch and a byte-for-byte match.</p>
  <section id="inspect">
    <header><h2 id="title"></h2><select id="sample" aria-label="Sample" hidden></select></header>
    <p id="instruction"></p><p id="reason" hidden></p>
    <div class="panes">
      <div><h3 id="left">Original file</h3><pre id="reply"></pre></div>
      <div><h3>One correct patch</h3><pre id="reference"></pre></div>
    </div>
    <details><summary>Prompt and source file</summary><pre id="prompt"></pre></details>
  </section>
  <p class="key">The server keeps the latest run in memory. Save it before starting another run or
    restarting RainBox. Open a JSONL file to review saved results in this browser.</p>
</main>
<script type="application/json" id="fixture">{{ dict(cases=cases, model=default_model, source=checklist, system=system)|tojson }}</script>
<script src="{{ url_for('static', filename='unified-diff.js') }}"></script>
</html>
"""
