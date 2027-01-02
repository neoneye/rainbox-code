from unittest.mock import patch

import webapp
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
