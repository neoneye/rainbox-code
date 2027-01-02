"""The diff grid and worker must agree on which override made each patch."""
import json
import signal
import time
from types import SimpleNamespace
from uuid import uuid4

import pytest

import db
from benchmarks import runner as shared, unified_diff as diff, unified_diff_worker as worker
from benchmarks.exclusion import _BenchmarkSlot
from benchmarks.unified_diff_runner import Runner
from webapp import benchmark_unified_diff_views as views
from webapp.core import app


def config(provider, *overrides, available=True, decision=False):
    cfg = SimpleNamespace(provider=provider, model_name="same", effective_display_name="Friendly",
                          arguments={"temperature": 0.1}, available=available, systemone=decision)
    return cfg, [SimpleNamespace(uuid=uuid4(), overrides=args, display_name="", effective_display_name="t0.1")
                 for args in overrides]


HIGH = {"additional_kwargs": {"extra_body": {"reasoning": {"effort": "high"}}}}


@pytest.fixture
def tree(monkeypatch):
    models = [config("ollama", {"thinking": False}, {"thinking": True}),
              config("lm_studio", {}, HIGH), config("openrouter", HIGH),
              config("jan", {"should_use_structured_outputs": False}),
              config("unsloth_studio", HIGH), config("ollama", {}, decision=True),
              config("jan", {}, available=False), config("ollama")]
    monkeypatch.setattr(db, "list_model_configs_with_overrides", lambda: models)
    structured = {ov.uuid for cfg, ovs in models if not cfg.systemone for ov in ovs
                  if ov.overrides.get("should_use_structured_outputs", True)}
    monkeypatch.setattr(db, "member_uses_structured_output", structured.__contains__)
    monkeypatch.setattr(views, "runner", Runner())
    monkeypatch.setattr(shared, "SLOT", _BenchmarkSlot())
    monkeypatch.setattr(db, "record_benchmark_result", lambda **kw: None)
    return models


def test_grid_lists_available_overrides_by_uuid_even_without_structured_output(tree):
    client = app.test_client()
    page = client.get("/settings/benchmark/unified-diff")
    assert page.status_code == 200
    assert 'href="/settings/benchmark/unified-diff" class="pp-active"' in page.text
    assert '<th>Target</th>' in page.text and 'id="start-btn"' in page.text
    assert "Ollama models" not in page.text
    for case in diff.CASES:
        assert case.name in page.text
    targets = client.get(views.API + "/state").json["targets"]
    assert [t["uuid"] for t in targets] == [str(o.uuid) for _, ovs in tree[:5] for o in ovs]
    assert [t["provider"] for t in targets] == [
        "ollama", "ollama", "lm_studio", "lm_studio", "openrouter", "jan", "unsloth_studio"]
    assert all(t["model_display_name"] == "Friendly" for t in targets)
    assert [t["reasoning"] for t in targets[:4]] == ["off", "on", "default", "high"]
    assert [t["provider"] for t in targets if t["plain_only"]] == ["jan"]


def test_default_diff_targets_match_basic_by_uuid_order_and_label(tree):
    tree[0][1][0].effective_display_name = "t0.2 c32k struct tool"
    tree[0][1][1].effective_display_name = "t0.2 c32k struct tool reasoning"
    tree[1][1][1].effective_display_name = "Custom name"
    basic = shared.BenchmarkRunner("general")
    basic.ensure_targets_populated()
    targets = app.test_client().get(views.API + "/state").json["targets"]
    visible = [t for t in targets if not t["plain_only"]]
    keys = ("uuid", "provider", "model_display_name", "display_name")
    assert [[t[k] for k in keys] for t in visible] == [
        [t[k] for k in keys] for t in basic.get_state()["targets"]]
    assert len(visible) == 6
    for page in ("basic", "unified-diff"):
        html = app.test_client().get("/settings/benchmark/" + page).text
        assert 'id="complete-first">' in html


@pytest.mark.parametrize("provider,args", [
    ("ollama", {"thinking": False}), ("ollama", {"thinking": True}),
    ("lm_studio", HIGH), ("openrouter", HIGH), ("unsloth_studio", HIGH), ("jan", {})])
def test_plain_chat_preserves_the_override_and_omits_secrets(monkeypatch, provider, args):
    uid = uuid4()
    resolved = dict(args, temperature=0.75, api_key="not-for-export")
    calls, events = [], []

    def resolve(target):
        assert target == uid
        return provider, "same", resolved

    def prepare(*settings):
        calls.append(settings)

        def stream_chat(messages):
            assert [m.content for m in messages] == [m["content"] for m in diff.messages(diff.CASES[0])]
            patch = "--- a/checklist.txt\n+++ b/checklist.txt\n@@ -0,0 +1 @@\n+Morning shift\n"
            yield SimpleNamespace(delta="")
            if provider == "ollama":
                yield SimpleNamespace(additional_kwargs={"thinking_delta": "private"})
            else:
                delta = SimpleNamespace(content=None, reasoning_content="private")
                yield SimpleNamespace(raw=SimpleNamespace(choices=[SimpleNamespace(delta=delta)]))
            yield SimpleNamespace(delta=patch[:8])
            yield SimpleNamespace(delta=patch[8:])

        return SimpleNamespace(stream_chat=stream_chat)

    monkeypatch.setattr(db, "resolved_model_kwargs", resolve)
    monkeypatch.setattr(worker.llm, "prepare_llm", prepare)
    trials = []
    result = worker.BenchmarkUnifiedDiff(uid, "prefix", 2, worker.CallBudget(0, events.append)).run(trials.append)
    assert calls[0] == (provider, "same", resolved)
    assert len(trials) == result.correct == 2
    assert trials[0].diff_row["target_uuid"] == str(uid)
    assert "not-for-export" not in str(trials + events)
    assert "private" not in str(trials + events)
    for i, trial in enumerate(trials):
        row = trial.diff_row
        assert row["chunks"] == 3 and row["reasoning_chars"] == 7
        assert row["content_chars"] == len(row["reply"])
        progress = [e for e in events if e["t"] == "diff_progress" and e["sample"] == i]
        assert progress[0]["ttft"] is None and progress[0]["chunks"] == 0
        assert progress[1]["ttft"] == row["ttft"] and 0 <= row["ttft"] <= row["seconds"]
        assert progress[1]["chunks"] == 1 and progress[1]["reasoning_chars"] == 7
        assert progress[1]["reasoning_chunks"] == 1 and progress[1]["content_chunks"] == 0
        assert progress[2]["content_chars"] == 8 and progress[2]["content_chunks"] == 1
        assert row["reasoning_chunks"] == 1 and row["content_chunks"] == 2
        assert "reply" not in str(progress)


@pytest.mark.parametrize("thinking,returned", [(True, ""), (True, "sample"), (False, "")])
def test_python_substitution_sends_ollama_override_and_counts_stream(monkeypatch, thinking, returned):
    """Exercise the real config merge and Ollama adapter up to the HTTP boundary."""
    import httpx
    import db.model_config as configs

    parent, target = uuid4(), uuid4()
    cfg = SimpleNamespace(provider="ollama", model_name="test-model",
                          arguments=dict(thinking=not thinking, temperature=0.1, context_window=8192))
    override = SimpleNamespace(model_config_uuid=parent, overrides=dict(thinking=thinking, temperature=0.2))
    monkeypatch.setattr(configs, "get_model_config", lambda key: cfg if key == parent else None)
    monkeypatch.setattr(configs, "get_model_config_override", lambda key: override if key == target else None)
    sent = []
    code = 'append("bottom")'

    def send(client, request, **kwargs):
        sent.append(json.loads(request.content))
        frames = [
            dict(message=dict(role="assistant", content="", thinking=returned), done=False),
            dict(message=dict(role="assistant", content=code, thinking=returned), done=False),
            dict(message=dict(role="assistant", content=""), done=True),
        ]
        return httpx.Response(200, request=request, text="\n".join(map(json.dumps, frames)))

    monkeypatch.setattr(httpx.Client, "send", send)
    bench = worker.BenchmarkPythonSubstitution(target, "append_text", 1, worker.CallBudget(0, lambda ev: None))
    monkeypatch.setattr(bench, "_score", lambda row: None)
    row = bench.run(lambda trial: None).trials[0].diff_row
    assert "error" not in row, row.get("error")
    payload, = sent
    assert payload["model"] == cfg.model_name and payload["think"] is thinking
    assert payload["options"]["temperature"] == 0.2 and payload["options"]["num_ctx"] == 8192
    # Replay the same Ollama frames through Settings > Models > Test streaming.
    stats = list(worker.llm.stream_test_streaming(*db.resolved_model_kwargs(target)))[-1]
    assert row["reasoning_chunks"] == stats["reasoning_chunks"] == (2 if returned else 0)
    assert row["reasoning_chars"] == stats["reasoning_len"] == 2 * len(returned)
    assert row["content_chunks"] == stats["content_chunks"] == 1
    assert row["content_chars"] == stats["content_len"]
    assert row["chunks"] == (2 if returned else 1)
    assert row["reply"] == code and row["content_chars"] == len(code)


def test_valid_wrong_edit_counts_for_grid_but_not_for_edit(tree, monkeypatch):
    uid = tree[0][1][0].uuid
    runner = views.runner
    runner.ensure_targets_populated()
    patch = "--- a/checklist.txt\n+++ b/checklist.txt\n@@ -0,0 +1 @@\n+Evening shift\n"
    replies = iter([patch, "not a patch"])
    client = SimpleNamespace(stream_chat=lambda messages: iter([SimpleNamespace(delta=next(replies))]))
    monkeypatch.setattr(db, "resolved_model_kwargs", lambda _: ("ollama", "same", {}))
    monkeypatch.setattr(worker.llm, "prepare_llm", lambda *args: client)
    saved = []
    monkeypatch.setattr(db, "record_benchmark_result", lambda **kw: saved.append(kw))

    # As in the child process, the worker's signal timer runs on the main thread.
    bench = worker.BenchmarkUnifiedDiff(uid, "prefix", 2, worker.CallBudget(0, lambda ev: None))
    result = bench.run(lambda trial: None)
    assert result.correct == result.mistakes == 1
    assert runner.spec_set != "unified_diff"  # Legacy history measured edit correctness.

    def stream(module, request, emit, cancel):
        emit(dict(t="bench_status", bi=0, status="running"))
        for trial in result.trials:
            emit(dict(t="trial", bi=0, correct=trial.correct, elapsed=trial.elapsed,
                      had_error=trial.error is not None, diff_row=trial.diff_row))
        emit(dict(t="bench_status", bi=0, status="done"))
        return False

    monkeypatch.setattr(shared, "stream_target_subprocess", stream)
    browser = app.test_client()
    assert browser.post(views.API + f"/start?bench=0&target_uuid={uid}&repeats=2").json["started"]
    runner._thread.join(3)
    cell = browser.get(views.API + "/state").json["targets"][0]["benchmarks"][0]
    assert cell["correct"] == cell["valid"] == 1 and cell["edits"] == 0
    assert cell["mistakes"] == 1 and cell["failures"] == 0
    first, second = browser.get(views.API + "/results").json
    assert first["valid"] and not first["correct"] and first["actual"].startswith("Evening shift")
    assert not second["valid"] and not second["correct"]
    assert saved[0]["correct"] == 1 and saved[0]["spec_set"] == runner.spec_set
    monkeypatch.setattr(db, "benchmark_history", lambda key: {"suite": key})
    assert browser.get(views.API + "/history").json == {"suite": saved[0]["spec_set"]}


@pytest.mark.parametrize("block", ["prepare", "open", "read"])
def test_first_token_deadline_and_recovery(monkeypatch, block):
    assert worker.FIRST_TOKEN_SECONDS == 30
    monkeypatch.setattr(worker, "FIRST_TOKEN_SECONDS", 0.1)
    monkeypatch.setattr(db, "resolved_model_kwargs", lambda _: ("ollama", "same", {}))
    original = signal.getsignal(signal.SIGALRM)
    closed, attempts, events = [], [], []

    def prepare(*args):
        attempts.append(1)
        if len(attempts) == 1 and block == "prepare":
            time.sleep(2)

        def chunks():
            try:
                yield SimpleNamespace(delta="")
                if len(attempts) == 1:
                    time.sleep(2)
                yield SimpleNamespace(delta="--- a/checklist.txt\n")
                time.sleep(0.15)  # Generation after the first token may exceed the deadline.
                yield SimpleNamespace(delta="+++ b/checklist.txt\n@@ -0,0 +1 @@\n+Morning shift\n")
            finally:
                closed.append(True)

        def stream_chat(messages):
            if len(attempts) == 1 and block == "open":
                time.sleep(2)
            return chunks()

        return SimpleNamespace(stream_chat=stream_chat)

    monkeypatch.setattr(worker.llm, "prepare_llm", prepare)
    result = worker.BenchmarkUnifiedDiff(uuid4(), "prefix", 2, worker.CallBudget(0, events.append)).run(lambda t: None)
    failed, passed = result.trials
    assert result.failures == result.correct == 1
    assert failed.diff_row["first_token_timeout"] and "No first token" in failed.error
    assert failed.diff_row["ttft"] is None and failed.diff_row["chunks"] == 0
    assert 0.09 <= failed.elapsed < 1
    assert passed.correct and passed.elapsed >= 0.15
    assert passed.diff_row["ttft"] < 0.1
    assert events[-1]["chunks"] == 2 and events[-1]["content_chars"] == len(passed.diff_row["reply"])
    assert len(closed) == (2 if block == "read" else 1)
    assert signal.getsignal(signal.SIGALRM) == original
    assert signal.getitimer(signal.ITIMER_REAL)[0] == 0


def test_empty_stream_and_interrupted_patch_are_failures(monkeypatch):
    monkeypatch.setattr(db, "resolved_model_kwargs", lambda _: ("ollama", "same", {}))

    def broken():
        yield SimpleNamespace(delta="partial")
        raise OSError("disconnected")

    responses = iter([iter([]), broken()])
    client = SimpleNamespace(stream_chat=lambda messages: next(responses))
    monkeypatch.setattr(worker.llm, "prepare_llm", lambda *args: client)
    result = worker.BenchmarkUnifiedDiff(uuid4(), "append", 2, worker.CallBudget(0, lambda e: None)).run(lambda t: None)
    assert result.failures == 2
    empty, partial = result.trials
    assert empty.diff_row["ttft"] is None and "without a token" in empty.error
    assert partial.diff_row["reply"] == "partial" and partial.diff_row["ttft"] is not None
    assert "disconnected" in partial.error


@pytest.mark.parametrize("query", ["target_uuid=unknown", "bench=-1", "bench=5", "repeats=0", "repeats=11"])
def test_bad_request_never_starts_a_worker(tree, query):
    if not query.startswith("target_uuid"):
        query += f"&target_uuid={tree[0][1][0].uuid}"
    assert app.test_client().post(views.API + "/start?" + query).status_code == 400
    assert not views.runner.get_state()["running"]
    assert shared.SLOT.holder() is None


def test_missing_selection_never_runs_every_provider(tree):
    client = app.test_client()
    assert client.post(views.API + "/start").status_code == 400
    assert client.post(views.API + "/start", json={"models": ["old-client"]}).status_code == 400


def test_single_target_progress_and_stop(tree, monkeypatch):
    from threading import Event

    started = Event()

    def stream(module, request, emit, cancel):
        emit(dict(t="bench_status", bi=1, status="running"))
        emit(dict(t="diff_progress", bi=1, sample=0, started=time.monotonic(), ttft=0.25, chunks=4))
        started.set()
        return cancel.wait(3)

    monkeypatch.setattr(shared, "stream_target_subprocess", stream)
    client = app.test_client()
    uid = str(tree[1][1][1].uuid)
    assert client.post(views.API + "/start", data={"target_uuid": uid}).json["started"]
    assert started.wait(2)
    state = client.get(views.API + "/state").json
    assert state["current_run_index"] == 0 and state["total_targets"] == 1
    target = next(t for t in state["targets"] if t["uuid"] == uid)
    live = target["benchmarks"][1]["stream"]
    assert live["chunks"] == 4 and live["ttft"] == 0.25 and state["clock"] >= live["started"]
    assert client.post(views.API + "/stop").json["stopping"]
    views.runner._thread.join(3)
    assert views.runner.get_state()["aborted"]
    assert shared.SLOT.holder() is None


def test_compare_and_rerun_one_cell_without_overwriting_its_neighbor(tree, monkeypatch):
    first, second = [str(ov.uuid) for ov in tree[0][1]]
    requests = []

    def stream(module, request, emit, cancel):
        requests.append(request)
        bi, = request["bench_indices"]
        emit(dict(t="bench_status", bi=bi, status="running"))
        for i in range(request["repeats"]):
            emit(dict(t="diff_progress", bi=bi, sample=i, chunks=1, ttft=0.5))
            emit(dict(t="trial", bi=bi, correct=False, elapsed=1, had_error=False,
                      diff_row=dict(target_uuid=request["target_uuid"], reply="patch", git_check=True,
                                    ttft=i + 0.5, content_chars=5, reasoning_chars=4)))
        emit(dict(t="bench_status", bi=bi, status="done", content_chars=0, reasoning_chars=0))
        return False

    monkeypatch.setattr(shared, "stream_target_subprocess", stream)
    client = app.test_client()
    url = views.API + f"/start?bench=2&target_uuid={first}"
    assert client.post(url + f"&target_uuid={second}&repeats=2").json["started"]
    views.runner._thread.join(3)
    assert client.post(url).json["started"]
    views.runner._thread.join(3)
    assert [r["target_uuid"] for r in requests] == [first, second, first]
    assert all(r["skip_warmup"] for r in requests)
    state = client.get(views.API + "/state")
    assert "patch" not in state.text
    cells = [t["benchmarks"][2] for t in state.json["targets"][:2]]
    assert [c["git_check"] for c in cells] == [1, 2]
    assert [c["trials_total"] for c in cells] == [1, 2]
    assert all("stream" not in c for c in cells)
    assert [c["ttft"] for c in cells] == [0.5, 1]
    assert [c["content_chars"] for c in cells] == [5, 10]
    assert [c["reasoning_chars"] for c in cells] == [4, 8]
    tree[0][1].reverse()
    client.get(views.API + "/state")
    rows = client.get(views.API + f"/results?target_uuid={second}&case=replace_one").json
    assert len(rows) == 2 and all(r["target_uuid"] == second for r in rows)
    assert len(client.get(views.API + "/results").json) == 3


def test_cooldown_includes_previous_worker(monkeypatch):
    events = []
    monkeypatch.setattr(worker.time, "sleep", events.append)
    budget = worker.CallBudget(9, events.append)
    budget.before_call()
    budget.before_call()
    assert events[0]["streak"] == 10 and events[1]["t"] == "cooling"
    assert events[2] == 60 and events[3]["streak"] == 1


def test_python_substitution_has_its_own_page_and_the_same_targets(tree, monkeypatch):
    from benchmarks import python_substitution as task

    monkeypatch.setattr(views, "python_runner", Runner(task.SPEC_SET))
    client = app.test_client()
    page = client.get("/settings/benchmark/python-substitution")
    assert page.status_code == 200
    assert 'href="/settings/benchmark/python-substitution" class="pp-active"' in page.text
    for route in ("state", "start", "stop", "results", "history"):
        assert views.PYTHON_API + "/" + route in page.text
    assert "1:Workshop checklist" in page.text and "23:Return the key" in page.text
    fixture = json.loads(page.text.split('id="fixture">', 1)[1].split('</script>', 1)[0])
    assert len(fixture["cases"]) == 10
    for case in task.CASES:
        preview = fixture["cases"][case.name]
        assert preview["source"] == task.numbered(case)
        assert preview["example"] == case.expected
        assert preview["messages"] == task.messages(case)
    targets = client.get(views.PYTHON_API + "/state").json["targets"]
    other = client.get(views.API + "/state").json["targets"]
    assert [b["name"] for b in targets[0]["benchmarks"]] == [c.name for c in task.CASES]
    assert [b["name"] for b in other[0]["benchmarks"]] == [c.name for c in diff.CASES]
    for field in ("uuid", "provider", "reasoning", "plain_only"):
        assert [t[field] for t in targets] == [t[field] for t in other]
    assert client.post(views.PYTHON_API + "/start").status_code == 400
    assert client.post(views.PYTHON_API + "/start?target_uuid=unknown").status_code == 400
    monkeypatch.setattr(db, "benchmark_history", lambda key: {"name": key})
    assert client.get(views.PYTHON_API + "/history").json == {"name": task.SPEC_SET}
    assert client.get(views.API + "/history").json != {"name": task.SPEC_SET}


@pytest.mark.parametrize("name,program", [
    ("prepend_newline", 'insert(1, "")'),
    ("append_text", 'append("bottom")'),
])
def test_python_score_counts_edits_and_tracks_sandbox_time_separately(tree, monkeypatch, name, program):
    from benchmarks import python_substitution as task

    uid = tree[1][1][1].uuid
    runner = Runner(task.SPEC_SET)
    monkeypatch.setattr(views, "python_runner", runner)
    monkeypatch.setattr(db, "resolved_model_kwargs", lambda _: ("lm_studio", "same", HIGH))
    events, requests = [], []
    bi, case = next((i, c) for i, c in enumerate(task.CASES) if c.name == name)
    replies = iter(["pass", program, "invalid"])

    def stream_chat(messages):
        assert messages[0].content == task.SYSTEM
        assert messages[1].content.endswith(task.numbered(case))
        yield SimpleNamespace(delta=next(replies))

    monkeypatch.setattr(worker.llm, "prepare_llm", lambda *args: SimpleNamespace(stream_chat=stream_chat))

    def score(case, reply):
        return dict(valid=reply != "invalid", correct=reply == program, sandbox_seconds=1.5)

    monkeypatch.setattr(task, "score", score)
    _, cls, kwargs = runner.specs[bi]
    bench = cls(uid, budget=worker.CallBudget(0, events.append), **dict(kwargs, num_trials=3))
    result = bench.run(lambda trial: events.append(dict(t="trial", bi=bi, correct=trial.correct,
                       elapsed=trial.elapsed, had_error=trial.error is not None, diff_row=trial.diff_row)))
    assert result.correct == 1 and result.mistakes == 2
    assert all(e["bi"] == bi for e in events if e["t"] == "diff_progress")
    assert sum("sandbox_started" in e for e in events) == 3

    def stream(module, request, emit, cancel):
        requests.append(request)
        emit(dict(t="bench_status", bi=bi, status="running"))
        for event in events:
            emit(event)
        emit(dict(t="bench_status", bi=bi, status="done"))
        return False

    monkeypatch.setattr(shared, "stream_target_subprocess", stream)
    client = app.test_client()
    url = views.PYTHON_API + f"/start?bench={bi}&target_uuid={uid}&repeats=3"
    assert client.post(url).json["started"]
    runner._thread.join(3)
    assert requests[0]["spec_set"] == task.SPEC_SET and requests[0]["bench_indices"] == [bi]
    state = client.get(views.PYTHON_API + "/state")
    assert case.instruction not in state.text
    target = next(t for t in state.json["targets"] if t["uuid"] == str(uid))
    cell = target["benchmarks"][bi]
    assert cell["valid"] == 2 and cell["correct"] == cell["edits"] == 1
    assert cell["sandbox_seconds"] == 4.5 and cell["sandbox_runs"] == 3
    rows = client.get(views.PYTHON_API + f"/results?target_uuid={uid}&case={case.name}").json
    assert len(rows) == 3 and all(r["benchmark"] == task.SPEC_SET for r in rows)
    assert rows[1]["request"]["reasoning"] == "high"
    assert rows[1]["total_seconds"] == pytest.approx(rows[1]["seconds"] + 1.5)
    assert client.get(views.API + "/results").json == []
