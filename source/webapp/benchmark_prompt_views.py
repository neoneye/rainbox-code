"""Local prompt evolution in Settings → Benchmark."""
from flask import abort, jsonify, render_template_string, request

from benchmarks.prompt_lab.live import DEMOS, Runner, three
from .core import app

runner = Runner(app)


@app.get("/settings/benchmark/prompts")
def benchmark_prompts_page():
    return render_template_string(PAGE, demos=DEMOS, limit=three.MAX_CALLS)


@app.get("/benchmark_prompts/state")
def prompt_state():
    state = runner.snapshot()
    if request.args.get("revision") == str(state["revision"]) and request.args.get("run") == state["run"]:
        return "", 204
    return jsonify(state)


@app.get("/benchmark_prompts/run/<run>", defaults={"candidate": None})
@app.get("/benchmark_prompts/run/<run>/<int:candidate>")
def prompt_details(run, candidate):
    data = runner.inspect(run, candidate)
    if data is None:
        abort(404)
    response = jsonify(data)
    if candidate is None:
        response.headers["Content-Disposition"] = f'attachment; filename="prompt-lab-{run}.json"'
    return response


@app.post("/benchmark_prompts/<action>")
def prompt_control(action):
    data = request.get_json()
    if not isinstance(data, dict):
        abort(400)
    run = data.get("run")
    if action in ("stop", "continue") and not (isinstance(run, str) and run):
        abort(400)
    try:
        if action == "stop":
            return jsonify(runner.stop(run))
        if action not in ("start", "continue"):
            abort(404)
        demo, limit = data.get("demo"), data.get("limit")
        if (not isinstance(demo, str) or demo not in DEMOS or type(limit) is not int
                or not 1 <= limit <= three.MAX_CALLS):
            abort(400)
        return jsonify(runner.start(demo, limit, run if action == "continue" else None))
    except ValueError as exc:
        return jsonify(error=str(exc)), 409


PAGE = """
<!doctype html>
<html lang="en">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Prompt lab — rainbox</title>
<link rel="stylesheet" href="{{ url_for('static', filename='prompt-lab.css') }}">
{% include "_nav.html" %}
<main class="pp-content lab" id="lab">
  <header>
    <div><h1>Prompt lab</h1><p>Gemma 4 E4B · Local search</p></div>
    <a id="download" hidden>Save run ↓</a>
  </header>
  <div class="lab-controls">
    <label>Experiment
      <select id="demo">
        <option value="psychology">Psychological reading</option>
        <option value="generosity">Detect excessive praise</option>
      </select>
    </label>
    <label>Call budget
      <input id="budget" type="number" min="1" max="{{ limit }}" value="{{ limit }}" required>
    </label>
    <button id="start" class="primary" disabled>Start search</button>
    <button id="resume" hidden>Continue</button>
    <button id="stop" disabled>Stop</button>
  </div>
  <div id="warning" role="alert" hidden></div>
  <section class="tree">
    <div class="status">
      <strong id="phase" role="status">Connecting…</strong>
      <span id="event"></span>
      <span id="count"></span>
    </div>
    <progress id="progress" value="0" max="{{ limit }}" aria-label="Model calls"></progress>
    <div id="leaders"></div>
    <p id="goal"></p>
    <div id="viewport"><div id="graph" aria-label="Prompt generations"></div></div>
    <div class="legend">
      <span>Top four</span><span>Hybrid</span><span>Single edit</span>
      <span>Follow-up</span><span>Carried forward</span>
    </div>
  </section>
  <p id="method"></p>
  <section id="detail"></section>
</main>
<script type="application/json" id="goals">{{ demos|tojson }}</script>
<script src="{{ url_for('static', filename='prompt-lab.js') }}"></script>
</html>
"""
