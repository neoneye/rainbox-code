import json
from unittest.mock import patch
from uuid import uuid4

import pytest

import db
import webapp
from benchmarks.prompt_lab import live
from webapp import benchmark_prompt_views as views


def test_prompt_page_and_api():
    client = webapp.app.test_client()
    with patch.object(views, "runner", views.Runner()) as runner:
        body = client.get("/settings/benchmark/prompts").get_data(as_text=True)
        assert "Prompt lab" in body and "prompt-lab.js" in body
        for action in ("start", "continue", "stop"):
            assert client.post("/benchmark_prompts/"+action, json={}).status_code == 400
        for demo, limit in [("psychology", 0), ("unknown", 1), ("generosity", 151), ("psychology", True)]:
            assert client.post("/benchmark_prompts/start", json=dict(demo=demo, limit=limit)).status_code == 400
        with patch("benchmarks.prompt_lab.live.invoke", side_effect=ValueError("offline")):
            resp = client.post("/benchmark_prompts/start", json=dict(demo="psychology", limit=1))
            runner.thread.join(3)
        assert resp.status_code == 200
        run = resp.json["run"]
        state = client.get("/benchmark_prompts/state").json
        assert state["error"] == "offline"
        assert client.get("/benchmark_prompts/state", query_string=dict(run=run, revision=state["revision"])).status_code == 204
        assert client.post("/benchmark_prompts/stop", json=dict(run="stale")).status_code == 409
        assert client.get("/benchmark_prompts/run/stale").status_code == 404
        assert client.get("/benchmark_prompts/run/"+run+"/0").status_code == 404
        assert "attachment" in client.get("/benchmark_prompts/run/"+run).headers["Content-Disposition"]


@pytest.fixture
def lab_calls(monkeypatch):
    # Isolate these rows even if the sandbox already has prompt searches.
    caller = f"benchmark.prompt_lab.{uuid4().hex[:8]}"
    monkeypatch.setattr(live, "CALLER", caller)
    monkeypatch.setattr(views, "runner", live.Runner(views.runner.app))
    with webapp.app.app_context():
        rows = db.session.query(db.LlmCall).filter_by(caller=caller)
        yield rows
        rows.delete(synchronize_session=False)
        db.session.commit()


def test_activity_counts_only_new_worker_requests(lab_calls):
    client = webapp.app.test_client()
    prompts = iter(["Examine the author's intentions.", "Identify the evidence for every claim."])

    def child(module, request, emit, stop):
        if request["body"] is None:
            emit(dict(value="digest"))
        else:
            reply = json.dumps(dict(change="edit", prompt=next(prompts)))
            emit(dict(value=dict(message=dict(content=reply), done_reason="stop",
                                 prompt_eval_count=40, eval_count=12,
                                 prompt_eval_duration=3000000, eval_duration=7000000)))
        return False

    with patch.object(live, "stream_target_subprocess", side_effect=child):
        run = None
        for action in ("start", "continue"):
            res = client.post("/benchmark_prompts/" + action, json=dict(demo="generosity", limit=1, run=run))
            run = res.json["run"]
            views.runner.thread.join(5)
            assert views.runner.snapshot()["status"] == "finished"
    rows = lab_calls.order_by(db.LlmCall.started_at).all()
    assert len(rows) == 2
    for row, record in zip(rows, views.runner.inspect(run)["calls"]):
        assert row.ok and row.provider == "ollama" and row.model == record["body"]["model"]
        assert row.messages == record["body"]["messages"] and row.response_text == record["response"]
        assert (row.prompt_tokens, row.completion_tokens, row.prefill_ms, row.decode_ms) == (40, 12, 3, 7)
    page = client.get("/activity").get_data(as_text=True)
    assert live.CALLER in page and f'/activity/call/{rows[0].uuid}' in page
    assert b"Examine the author" in client.get(f"/activity/call/{rows[0].uuid}").data


def test_activity_records_failed_call_but_skips_stop(lab_calls):
    body = dict(model="test-model", messages=[dict(role="user", content="test")])
    for failure in (RuntimeError("worker unavailable"), live.three.LimitReached("stopped")):
        with patch.object(live, "invoke", side_effect=failure), pytest.raises(type(failure)):
            views.runner._invoke(body)
    row = lab_calls.one()
    assert not row.ok and "worker unavailable" in row.error_text and row.messages == body["messages"]


def test_activity_failure_does_not_change_the_answer(lab_calls):
    body = dict(model="test-model", messages=[])
    reply = dict(message=dict(content="answer"))
    with patch.object(live, "invoke", return_value=reply), \
            patch.object(live.activity, "record_direct_call", side_effect=RuntimeError("unavailable")):
        assert views.runner._invoke(body) == reply
    assert lab_calls.count() == 0


def test_activity_shows_decision_questions_and_raw_reply(lab_calls):
    body = dict(model=live.chains.D3, state=dict(A="first", B="second"))
    probabilities = dict(A=0.7, B=0.1, tie=0.1, garbage=0.1)
    reply = dict(answers={q.name: dict(probabilities=probabilities) for q in live.chains.pairs.QUESTIONS})
    with patch.object(live, "invoke", side_effect=lambda cancel, data: live.chains.invoke(data)), \
            patch.object(live.systemone, "verify_local", return_value=("digest", "version")), \
            patch.object(live.systemone, "_http", side_effect=[reply, TimeoutError()]):
        views.runner._invoke(body)
        views.runner._invoke(body)
        views.runner._invoke(dict(body, state="x" * 25000))
    success, failure = lab_calls.order_by(db.LlmCall.started_at).all()
    assert success.ok and success.model == live.chains.D3 and json.loads(success.response_text) == reply
    assert json.loads(success.messages[0]["content"]) == body["state"]
    assert [m["role"] for m in success.messages[1:]] == ["question"] * len(reply["answers"])
    assert not failure.ok and "timeout" in failure.error_text
