"""An annotated replay uses independent snapshots and scores carried errors."""
import json

from benchmarks.conversation_state_modes import compare


def test_replay_never_supplies_gold_to_the_model():
    def ask(system, user, schema):
        data = json.loads(user)
        if "message" in data:
            return schema(participant="neither", name="")
        if "proposed" in data:
            return schema(verdict="unsupported")
        assert set(data) == {"active", "user"}
        if data["user"][0]["text"].startswith("Use"):
            return schema(action="remember", statement=1, target=0)
        return schema(action="keep_settings", statement=0, target=0)

    scores = compare([
        [{"text": "Use CSV.", "active": [1]},
         {"text": "Use TSV?", "active": [1]},
         {"text": "Next task.", "active": [1]}],
        [{"text": "Another room.", "active": []}]], ask)
    assert scores["state"]["matched_state"] == 2
    assert scores["state"]["false_turns"] == scores["state"]["wrong_add"] == 1
    assert scores["state_guard"]["matched_state"] == 4
    assert scores["state_guard"]["required"] == scores["state_guard"]["hit"] == 1
    assert scores["state_review"]["matched_state"] == 1
    assert scores["state_review"]["hit"] == 0
