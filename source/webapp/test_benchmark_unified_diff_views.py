"""Offline UI and worker checks for the unified diff benchmark."""
import threading

import pytest

from benchmarks import unified_diff as diff
from benchmarks import unified_diff_runner as live
from benchmarks.exclusion import _BenchmarkSlot
from webapp import benchmark_unified_diff_views as views
from webapp.core import app


@pytest.fixture
def runner(monkeypatch):
    instance = live.Runner(app)
    monkeypatch.setattr(views, "runner", instance)
    monkeypatch.setattr(live, "SLOT", _BenchmarkSlot())
    monkeypatch.setattr(views, "targets", lambda: {"small": "a", "large": "b"})
    monkeypatch.setattr(live.activity, "record_direct_call", lambda **kw: None)
    yield instance
    instance.cancel.set()
    if hasattr(instance, "thread"):
        instance.thread.join(timeout=3)


def test_page_and_picker(runner):
    client = app.test_client()
    page = client.get("/settings/benchmark/unified-diff")
    assert page.status_code == 200
    assert 'href="/settings/benchmark/unified-diff" class="pp-active"' in page.text
    for case in diff.CASES:
        assert case.name in page.text
    assert client.get(views.API + "/models").json == {"models": ["large", "small"]}


def test_only_local_text_models(monkeypatch):
    def fake(path, body=None):
        if path == "tags":
            return {"models": [dict(name="small", digest="a"), dict(name="embed", digest="b"),
                               dict(name="remote", digest="c", remote_host="elsewhere")]}
        assert path == "show" and body["model"] != "remote"
        return {"capabilities": ["completion" if body["model"] == "small" else "embedding"]}

    monkeypatch.setattr(diff, "ollama", fake)
    assert live.targets() == {"small": "a"}


@pytest.mark.parametrize("data", [
    {}, {"models": ["unknown"]}, {"models": ["small", "small"]}, {"models": ["small"], "case": "x"},
    {"models": ["small"], "repeats": True}, {"models": ["small"], "repeats": 11},
])
def test_bad_request_never_starts_a_worker(runner, data):
    assert app.test_client().post(views.API + "/start", json=data).status_code == 400
    assert not runner.state["running"] and not hasattr(runner, "thread")


def test_selected_case_and_incremental_results(runner, monkeypatch):
    calls = []
    monkeypatch.setattr(live.activity, "record_direct_call", lambda **kw: calls.append(kw))

    def worker(module, request, emit, cancel):
        body = request["body"]
        assert request["digest"] == {"small": "a", "large": "b"}[body["model"]]
        if body["model"] == "large":
            emit({"error": "failed"})
        else:
            emit({"message": {"content": "--- a/checklist.txt\n+++ b/checklist.txt\n"
                                         "@@ -0,0 +1 @@\n+Morning shift\n"}})
        return False

    monkeypatch.setattr(live, "stream_target_subprocess", worker)
    client = app.test_client()
    data = {"models": ["small", "large"], "case": "prefix", "repeats": 2}
    run = client.post(views.API + "/start", json=data).json["run"]
    runner.thread.join(3)
    state = client.get(views.API + "/state?run=previous&after=2").json
    assert state["offset"] == 0 and state["status"] == "Complete" and state["total"] == 4
    assert state["rows"][0]["correct"]
    assert [r["request"]["options"]["seed"] for r in state["rows"]] == [1999, 2000] * 2
    tail = client.get(views.API + f"/state?run={run}&after=2").json
    assert tail["rows"] == state["rows"][2:]
    assert tail["rows"][0]["error"] == "failed"
    assert len(calls) == 4 and calls[-1]["error"] == "failed"
    assert live.SLOT.holder() is None


def test_stop_and_exclusion(runner, monkeypatch):
    started = threading.Event()

    def worker(module, request, emit, cancel):
        started.set()
        return cancel.wait(3)

    monkeypatch.setattr(live, "stream_target_subprocess", worker)
    client = app.test_client()
    run = client.post(views.API + "/start", json={"models": ["small"]}).json["run"]
    assert started.wait(2)
    assert client.post(views.API + "/start", json={"models": ["large"]}).status_code == 409
    assert client.post(views.API + "/stop", json={"run": "stale"}).status_code == 409
    assert not runner.cancel.is_set()
    assert client.post(views.API + "/stop", json={"run": run}).status_code == 200
    runner.thread.join(2)
    assert runner.snapshot()["status"] == "Stopped" and not runner.rows
    assert live.SLOT.holder() is None


def test_stop_during_cooldown_between_runs(runner, monkeypatch):
    runner.streak = 10
    runner.last_call = live.time.monotonic()
    waiting = threading.Event()

    def wait(seconds):
        assert 0 < seconds <= 60
        waiting.set()
        return True

    monkeypatch.setattr(runner.cancel, "wait", wait)
    runner.start({"small": "a"}, diff.CASES, 1)
    runner.thread.join(2)
    assert waiting.is_set() and runner.snapshot()["status"] == "Stopped"
    assert not runner.rows and live.SLOT.holder() is None
