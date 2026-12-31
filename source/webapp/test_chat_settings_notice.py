"""The next human Send carries one net change into the chat and the prompt."""
from unittest.mock import patch
from uuid import UUID, uuid4

import pytest

import db
from agents.assistant import AssistantActionName, DIARY_NOW_AVAILABLE, DIARY_RECHECK
from agents.config import ASSISTANT_UUID
from agents.test_assistant_plan import GOOD, _agent, _payload, _reply, app_ctx, room
from webapp.core import app


def send(room_id, text="Try again."):
    with patch("webapp.chat_api._maybe_trigger_chat_agents") as trigger:
        response = app.test_client().post(
            f"/chat/api/rooms/{room_id}/messages", json={"text": text})
    assert response.status_code == 201
    message = UUID(response.get_json()["uuid"])
    trigger.assert_called_once_with(room_id, db.get_human_user().uuid, message)
    return message


def notices(room_id):
    return [row for row in db.list_room_messages(room_id)
            if (row["meta"] or {}).get("room_settings_notice")]


def test_coalesces_until_send_and_ignores_reverted_edits(room):
    room_id, _ = room
    client = app.test_client()
    for family, enabled in (("diary", True), ("memory", False), ("python", False),
                            ("python", True), ("memory", False)):
        assert client.put(f"/chat/api/rooms/{room_id}/tools/{family}",
                          json={"on": enabled}).status_code == 200
    assert not notices(room_id)
    assert client.post(f"/chat/api/rooms/{room_id}/messages", json={"text": " "}).status_code == 400
    db.post_chat_message(room_id, db.get_human_user().uuid, "", kind="wake")
    assert not notices(room_id)
    msg = send(room_id)
    change = db.get_chat_message_by_uuid(msg)["meta"]["room_settings_change"]
    assert change == {"on": ["diary"], "off": ["memory"]}
    notice, = notices(room_id)
    assert notice["kind"] == "notice" and notice["meta"]["room_settings_notice"] == str(msg)
    assert "Diary" in notice["text"] and "Memory" in notice["text"]
    assert "Python" not in notice["text"]
    db.set_member_tool_family(room_id, ASSISTANT_UUID, "diary", False)
    db.set_member_tool_family(room_id, ASSISTANT_UUID, "diary", True)
    assert "room_settings_change" not in db.get_chat_message_by_uuid(send(room_id))["meta"]
    assert len(notices(room_id)) == 1


def test_failed_send_rolls_back_both_rows_and_leaves_change_pending(room):
    from webapp.chat_api import _post_room_message

    room_id, _ = room
    db.set_member_tool_family(room_id, ASSISTANT_UUID, "diary", True)
    original = db.post_chat_message

    def fail_notice(*args, **kwargs):
        if kwargs.get("kind") == "notice":
            raise RuntimeError("notice failed")
        return original(*args, **kwargs)

    with patch.object(db, "post_chat_message", fail_notice), pytest.raises(RuntimeError, match="notice failed"):
        _post_room_message(db.get_chatroom(room_id), db.get_human_user().uuid, "Failed request")
    db.session.rollback()
    assert len(db.list_room_messages(room_id)) == 1
    send(room_id)
    assert len(notices(room_id)) == 1


def test_pending_settings_are_local_to_the_room_and_ignore_agent_posts(room):
    room_id, _ = room
    human = db.get_human_user()
    other = db.create_chatroom("Other room", human.uuid, [ASSISTANT_UUID], room_type="assistant")
    try:
        db.set_member_tool_family(room_id, ASSISTANT_UUID, "diary", True)
        send(other.uuid)
        assert not notices(other.uuid)
        response = app.test_client().post(
            f"/chat/api/rooms/{room_id}/messages",
            json={"text": "Status", "sender_uuid": str(ASSISTANT_UUID)})
        assert response.status_code == 201 and not notices(room_id)
        send(room_id)
        assert len(notices(room_id)) == 1
    finally:
        db.delete_chatroom(other.uuid)


def test_persona_and_version_are_tracked_only_after_creation(room):
    room_id, _ = room
    person, pin = uuid4(), uuid4()
    db.set_member_persona(room_id, ASSISTANT_UUID, persona_uuid=person, initial=True)
    send(room_id)
    assert not notices(room_id)
    db.set_member_persona(room_id, ASSISTANT_UUID, persona_revision_uuid=pin)
    first = send(room_id)
    assert db.get_chat_message_by_uuid(first)["meta"]["room_settings_change"] == {
        "version_changed": True}
    db.set_member_persona(room_id, ASSISTANT_UUID, persona_uuid=None)
    second = send(room_id)
    assert db.get_chat_message_by_uuid(second)["meta"]["room_settings_change"] == {
        "version_changed": True, "persona_changed": True}
    assert len(notices(room_id)) == 2


@pytest.mark.parametrize("room", ["loop", "state_guard", "plan", "both"], indirect=True)
def test_current_request_and_each_answer_arm_see_change_once(room, monkeypatch):
    room_id, _ = room
    db.set_member_tool_family(room_id, ASSISTANT_UUID, "diary", True)
    message = send(room_id)
    send(room_id, "Later queued request")
    agent = _agent({**GOOD, "modify_state": [{"action": "keep_settings", "statement": 0, "target": 0}]})
    monkeypatch.setattr("diary.retrieval.diary_available", lambda *args: (True, "available"))
    monkeypatch.setattr("agents.assistant._disabled_capability_names", lambda: set())
    agent._slot_models = lambda slot: ([uuid4()], None, "test")
    mode = db.member_answer_mode(room_id, ASSISTANT_UUID)
    prompts = []

    def decide(**kwargs):
        messages = kwargs["messages"]
        assert str(messages[-1]["uuid"]) == str(message)
        prompts.append(agent._build_user_prompt(**kwargs))
        prompts.append(agent._build_acceptance_criteria_prompt(messages))
        prompts.append(agent._build_reply_audit_prompt(
            "Done.", messages=messages, scratchpad=[]))
        return _reply("Done.")

    agent._decide_next_step = decide
    head = agent._plan_head

    def capture(messages):
        result = head(messages)
        prompts.append(result[0])
        return result

    agent._plan_head = capture
    agent.handle(uuid4(), _payload(room_id, message))
    assert len(prompts) == {"loop": 3, "state_guard": 3, "plan": 1, "both": 4}[mode]
    for prompt in prompts:
        assert prompt.count("<room_settings_change>") == 1
        assert "Diary" in prompt
    assert DIARY_RECHECK in prompts[0]
    if mode != "plan":
        assert DIARY_NOW_AVAILABLE in prompts[1]
    if mode == "state_guard":
        assert agent._run.metadata_["conversation_state"]["boundary"] == 0
    assert len(notices(room_id)) == 1
    messages = [m for m in db.list_room_messages(room_id) if m["kind"] == "message"]
    agent._caps.pop(AssistantActionName.DIARY_QUERY, None)
    trigger = next(i for i, m in enumerate(messages) if str(m["uuid"]) == str(message))
    unavailable = agent._build_acceptance_criteria_prompt(messages[:trigger + 1])
    assert DIARY_NOW_AVAILABLE not in unavailable
    assert DIARY_RECHECK not in agent._build_user_prompt(
        messages=messages[:trigger + 1], scratchpad=[], step_index=0)
    send(room_id, "New task")
    messages = [m for m in db.list_room_messages(room_id) if m["kind"] == "message"]
    assert "<room_settings_change>" not in agent._build_acceptance_criteria_prompt(messages)
