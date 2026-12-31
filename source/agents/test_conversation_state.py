"""State modes wired to the real room, scripted local decisions and real run records."""
import json
from uuid import uuid4

import pytest

import db
from agents import conversation_state as state
from agents.config import ASSISTANT_DECIDE_UUID
from agents.test_assistant_plan import _agent, _payload, _reply, app_ctx, room
from chat.answer_modes import STATE_MODES


def edit(action, statement=0, target=0):
    return dict(action=action, statement=statement, target=target)


def resolve(text, decision, mode="state", items=None, verdict="accept", owner="neither", name=""):
    def ask(system, user, schema):
        if schema is state.NameAssignment:
            return schema(participant=owner, name=name)
        if schema is state.Review:
            assert json.loads(user)["proposed"] == decision
            return schema(verdict=verdict)
        return schema(**decision)

    return state.resolve(mode, items or [], {1: "Use CSV.", 2: text}, 2, ask)


@pytest.mark.parametrize("text", ['He said "use CSV".', "Use CSV?", "CSV？", "«CSV»"])
def test_guard_holds_questions_and_quotes(text):
    proposal = edit("remember", 1)
    assert resolve(text, proposal)[0]
    assert not resolve(text, proposal, "state_guard")[0]


def test_gate_and_scope():
    proposal = edit("remember", 2)
    text = "One task. Always use TSV."
    items, _ = resolve(text, proposal)
    assert state.visible(items, {2: text}) == [{"id": 101, "quote": "Always use TSV."}]
    with pytest.raises(ValueError):
        state.visible(items, {2: "Edited."})
    assert not resolve(text, proposal, "state_review", verdict="temporary")[0]
    assert not resolve(text, edit("replace", 1, 101))[0]
    assert not resolve("x" * 241, edit("remember", 1))[0]
    assert not resolve("x" * 6001, edit("remember", 1))[0]


def turn(room_id, msg_id, decision=None, verdict="accept", fact=None,
         owner="neither", name=""):
    agent = _agent({"modify_state": [decision] if decision else [],
                    "identify_name": [dict(participant=owner, name=name)],
                    "review_state": [dict(verdict=verdict) if fact is None else dict(fact=fact)]})
    agent._slot_models = lambda slot: (
        [uuid4()] if slot == ASSISTANT_DECIDE_UUID else [], None, "test")
    prompts = []

    def decide(**kwargs):
        prompts.append(agent._build_user_prompt(**kwargs))
        return _reply("Done.")

    agent._decide_next_step = decide
    agent.handle(uuid4(), _payload(room_id, msg_id))
    return prompts[0], agent._run


@pytest.mark.parametrize("room", STATE_MODES, indirect=True)
def test_persistent_state_before_decide_and_across_turns(room):
    room_id, _ = room
    human = db.get_human_user().uuid

    def post(text):
        return db.post_chat_message(room_id, human, text).uuid

    first = post("Always use <csv>.")
    second = post("Use TSV instead.")
    prompt, run = turn(room_id, first, edit("remember", 1))
    assert "Use TSV" not in prompt
    snapshot = run.metadata_["conversation_state"]
    assert snapshot["outcome"] == "remember"
    assert len(snapshot["items"]) == 1
    assert "Always use" not in json.dumps(snapshot)
    assert '<conversation_state authority="context_only">' in prompt
    assert "&lt;csv&gt;" in prompt
    steps = db.session.query(db.AssistantStep).filter_by(run_uuid=run.uuid).all()
    assert any(step.action == "modify_state" for step in steps)
    assert any(step.action == "review_state" for step in steps) == (
        run.metadata_["answer_mode"] == "state_review")
    retry, repeated = turn(room_id, first)
    assert "conversation_state" in retry
    assert not db.session.query(db.AssistantStep).filter_by(
        run_uuid=repeated.uuid, action="modify_state").count()
    _, changed = turn(room_id, second, edit("replace", 1, 101))
    assert changed.metadata_["conversation_state"]["outcome"] == "replace"
    for _ in range(32):
        post("Another message.")
    prompt, _ = turn(room_id, post("Which format?"), edit("keep_settings"))
    section = prompt.split("<conversation_state ", 1)[1].split("</conversation_state>")[0]
    assert "TSV" in section and "csv" not in section
    _, failed = turn(room_id, post("Next task."))
    assert failed.metadata_["conversation_state"]["outcome"] == "unavailable"
    assert (failed.metadata_["conversation_state"]["items"]
            == changed.metadata_["conversation_state"]["items"])
    prompt, forgotten = turn(room_id, post("Forget TSV."), edit("forget", target=101),
                             fact="TSV" if run.metadata_["answer_mode"] == "state_guard" else None)
    assert forgotten.metadata_["conversation_state"]["items"] == []
    assert "<conversation_state " not in prompt


@pytest.mark.parametrize("room", ["state_guard"], indirect=True)
def test_continue_reads_only_and_edits_invalidate_old_evidence(room):
    room_id, _ = room
    human = db.get_human_user().uuid
    first = db.post_chat_message(room_id, human, "Use CSV.").uuid
    turn(room_id, first, edit("remember", 1))
    wake = db.post_chat_message(room_id, human, "", kind="wake").uuid
    prompt, run = turn(room_id, wake)
    assert run.metadata_["state_read"]["count"] == 1
    assert "conversation_state" not in run.metadata_
    assert "<conversation_state " in prompt
    db.session.query(db.ChatMessage).filter_by(uuid=first).one().text = "Revised."
    db.session.commit()
    next_id = db.post_chat_message(room_id, human, "Which format?").uuid
    prompt, run = turn(room_id, next_id, edit("keep_settings"))
    assert not run.metadata_["conversation_state"]["items"]
    assert "<conversation_state " not in prompt


@pytest.mark.parametrize("room", ["state_guard"], indirect=True)
def test_guard_checks_only_the_exact_item_before_removing_it(room):
    room_id, _ = room
    human = db.get_human_user().uuid

    def post(text):
        return db.post_chat_message(room_id, human, text).uuid

    turn(room_id, post("Keep the diagrams."), edit("remember", 1))
    turn(room_id, post("Use CSV."), edit("remember", 1))
    prompt, run = turn(room_id, post("Forget the font."), edit("forget", target=102),
                       fact="font")
    snapshot = run.metadata_["conversation_state"]
    assert snapshot["outcome"] == "check target"
    assert len(snapshot["items"]) == 2
    review = db.session.query(db.AssistantStep).filter_by(
        run_uuid=run.uuid, action="review_state").one()
    assert json.loads(review.user_prompt) == {"request": "Forget the font."}
    assert "Use CSV." in prompt.split("<conversation_state ", 1)[1]


@pytest.mark.parametrize("room", ["state"], indirect=True)
def test_context_marker_and_stale_request(room):
    from agents.config import ASSISTANT_UUID

    room_id, _ = room
    human = db.get_human_user().uuid
    first = db.post_chat_message(room_id, human, "Use CSV.").uuid
    turn(room_id, first, edit("remember", 1))
    db.post_chat_message(room_id, ASSISTANT_UUID, "Context changed.",
                         meta={"context_invalidation": {"reason": "profile"}})
    second = db.post_chat_message(room_id, human, "Use TSV.").uuid
    _, changed = turn(room_id, second, edit("remember", 1))
    assert len(changed.metadata_["conversation_state"]["items"]) == 1
    _, stale = turn(room_id, first, edit("remember", 1))
    assert "conversation_state" not in stale.metadata_
    third = db.post_chat_message(room_id, human, "Which format?").uuid
    prompt, _ = turn(room_id, third, edit("keep_settings"))
    section = prompt.split("<conversation_state ", 1)[1].split("</conversation_state>")[0]
    assert "TSV" in section and "CSV" not in section


@pytest.mark.parametrize("action", ["uncertain", "keep_settings", "use_once"])
def test_non_writes_ignore_spurious_indices(action):
    assert resolve("One task.", edit(action, 1, 101)) == ([], action)


def test_guarded_forget_requires_unique_grounded_phrase():
    def matches(fact, request, target=101):
        return state.removal_matches(
            request, [{"id": 101, "quote": "Use dark blue."},
                      {"id": 102, "quote": "Use pale blue."}],
            target, lambda *args: state.Removal(fact=fact))

    assert matches("dark blue", "Forget DARK  BLUE.")
    assert not matches("dark blue", "Forget the size.")
    assert not matches("dark blue", "Forget dark blue.", target=102)
    assert not matches("blue", "Forget blue.")
    assert not matches("ark", "Forget ark.")


@pytest.mark.parametrize("room", STATE_MODES, indirect=True)
def test_distinct_room_names_survive_wrong_replacement_targets_and_history_cut(room):
    from agents.assistant import ADDRESS_HUMAN, ROOM_NAME_INSTRUCTIONS

    room_id, _ = room
    human = db.get_human_user().uuid

    def post(text):
        return db.post_chat_message(room_id, human, text).uuid

    # No prior name exists even though the model chose replace.
    prompt, _ = turn(room_id, post("Your name here is Harbor."),
                     edit("replace", 1, 0), owner="assistant", name="Harbor")
    assert '"assistant_name": "Harbor"' in prompt
    assert ADDRESS_HUMAN not in prompt
    # The human's request points at the bot's id. Never repurpose that slot.
    msg = post("I'm the organizer. Call me Cedar.")
    prompt, run = turn(room_id, msg, edit("replace", 2, 101), owner="human_user", name="Cedar")
    snapshot = run.metadata_["conversation_state"]
    assert len(snapshot["items"]) == 2
    assert "Cedar" not in json.dumps(snapshot)
    assert ROOM_NAME_INSTRUCTIONS in prompt and ADDRESS_HUMAN in prompt
    assert '"human_user_name": "Cedar"' in prompt and '"assistant_name": "Harbor"' in prompt
    for _ in range(32):
        post("More work.")
    prompt, _ = turn(room_id, post("Who is who?"), edit("keep_settings"))
    assert ADDRESS_HUMAN not in prompt
    assert '"human_user_name": "Cedar"' in prompt and '"assistant_name": "Harbor"' in prompt
    prompt, run = turn(room_id, post("Call me Maple."), edit("remember", 1),
                       owner="human_user", name="Maple")
    assert len(run.metadata_["conversation_state"]["items"]) == 2
    assert '"human_user_name": "Maple"' in prompt and '"assistant_name": "Harbor"' in prompt


def test_reject_invented_alias_and_keep_legacy_quotes():
    assert not resolve("Call me Cedar.", edit("remember", 1), owner="human_user", name="Oak")[0]
    assert not resolve("Call me Cedar?", edit("remember", 1), "state_guard",
                       owner="human_user", name="Cedar")[0]
    old = dict(source=1, start=0, end=8, digest=state.digest("Use CSV."))
    assert '"quote": "Use CSV."' in state.render([old], {1: "Use CSV."}, "keep_settings")


def test_empty_alias_preserves_preference_and_cannot_replace_a_name():
    text = "Always use CSV."
    items, outcome = resolve(text, edit("remember", 1), owner="human_user", name=" ")
    assert outcome == "remember"
    assert state.visible(items, {2: text}) == [{"id": 101, "quote": text}]
    named = [dict(source=1, start=4, end=7, digest=state.digest("Use CSV."),
                  named_participant="assistant")]
    assert resolve(text, edit("replace", 1, 101), items=named) == (named, "check participant")


def test_decline_self_assignment_then_accept_direct_address():
    from agents.assistant import enabled_capabilities
    from agents.assistant_state import RoomContext

    agent = _agent(None)
    agent._caps = enabled_capabilities()
    agent._conversation_state = RoomContext("room names", True, "Cedar")
    validate = agent._decide_validator()
    with pytest.raises(ValueError, match="human_user_name"):
        validate(_reply("I will be Cedar."))
    with pytest.raises(ValueError, match="human_user_name"):
        validate(_reply("Cedar, I will respond as Cedar."))
    validate(_reply("Cedar, I'll use that name for you."))
    agent._conversation_state = RoomContext("room names", True)
    agent._decide_validator()(_reply("Here is your report."))
