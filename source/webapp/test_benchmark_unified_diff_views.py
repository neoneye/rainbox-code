"""The diff grid and worker must agree on which override made each patch."""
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
    calls = []

    def resolve(target):
        assert target == uid
        return provider, "same", resolved

    def prepare(*settings):
        calls.append(settings)

        def chat(messages):
            assert [m.content for m in messages] == [m["content"] for m in diff.messages(diff.CASES[0])]
            patch = "--- a/checklist.txt\n+++ b/checklist.txt\n@@ -0,0 +1 @@\n+Morning shift\n"
            return SimpleNamespace(message=SimpleNamespace(content=patch))

        return SimpleNamespace(chat=chat)

    monkeypatch.setattr(db, "resolved_model_kwargs", resolve)
    monkeypatch.setattr(worker.llm, "prepare_llm", prepare)
    trials = []
    result = worker.BenchmarkUnifiedDiff(uid, "prefix", 2, worker.CallBudget(0, calls.append)).run(trials.append)
    assert calls[0] == (provider, "same", resolved)
    assert len(trials) == result.correct == 2
    assert trials[0].diff_row["target_uuid"] == str(uid)
    assert "not-for-export" not in str(trials)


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
        started.set()
        return cancel.wait(3)

    monkeypatch.setattr(shared, "stream_target_subprocess", stream)
    client = app.test_client()
    uid = str(tree[1][1][1].uuid)
    assert client.post(views.API + "/start", data={"target_uuid": uid}).json["started"]
    assert started.wait(2)
    state = client.get(views.API + "/state").json
    assert state["current_run_index"] == 0 and state["total_targets"] == 1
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
            emit(dict(t="trial", bi=bi, correct=False, elapsed=1, had_error=False,
                      diff_row=dict(target_uuid=request["target_uuid"], reply="patch", git_check=True)))
        emit(dict(t="bench_status", bi=bi, status="done"))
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
