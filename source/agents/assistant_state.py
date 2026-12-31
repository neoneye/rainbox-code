"""Resolve room-local state before the assistant's first dependent action."""
from __future__ import annotations

from dataclasses import dataclass
from datetime import UTC, datetime
import logging
from uuid import uuid4

import db
from agents import conversation_state as state
from agents.config import ASSISTANT_DECIDE_UUID

logger = logging.getLogger(__name__)


def _request(agent, system, user, schema):
    purpose, reason = {
        state.Decision: ("modify_state", "Propose updates to room state"),
        state.NameAssignment: ("identify_name", "Check who is being named"),
    }.get(schema, ("review_state", "Check proposed updates against the request"))
    agent._set_activity("updating conversation state" if schema is state.Decision
                        else "checking conversation state")
    models, group, _ = agent._slot_models(ASSISTANT_DECIDE_UUID)
    if not models:
        raise RuntimeError("no decision model")
    step_id = uuid4()
    started = datetime.now(UTC)
    run = agent._run
    db.checkpoint_assistant_call(
        run, step_index=0, system_prompt=system, user_prompt=user,
        requested_at=started, model_group_uuid=group, log=agent._turn_log or None)
    error = None
    try:
        with agent._logging_step(step_id):
            return agent._structured_completion(
                system_prompt=system, user_prompt=user, response_model=schema,
                purpose=f"assistant.{purpose}", candidate_model_uuids=models)
    except Exception as exc:
        error = type(exc).__name__
        raise
    finally:
        usage = agent._last_usage or {}
        db.append_assistant_step(
            run_uuid=run.uuid, uuid=step_id, step_index=0, action=purpose,
            phase="failed" if error else "observed", error=error,
            reason=reason,
            code_driven=True, system_prompt=system, user_prompt=user,
            model_group_uuid=group, model_uuid=agent._last_model_uuid,
            model_response=agent._last_response_text, requested_at=started,
            log=agent._turn_log or None,
            rejected_attempts=agent._last_rejected_attempts,
            input_tokens=usage.get("input"), output_tokens=usage.get("output"),
            duration_ms=usage.get("ms"))
        db.clear_assistant_call_checkpoint(run)


def _latest(run):
    # Read the projection only. Never fetch the room's prior prompts or replies.
    column = db.AssistantRun.metadata_["conversation_state"]
    return (db.session.query(column)
            .filter(db.AssistantRun.room_uuid == run.room_uuid,
                    db.AssistantRun.agent_uuid == run.agent_uuid,
                    column.isnot(None))
            .order_by(column["source"].as_integer().desc()).limit(1).scalar())


def _commit(run, prior, record, sources):
    """Serialize only publication, never hold a room lock across inference."""
    db.session.query(db.Chatroom.uuid).filter_by(uuid=run.room_uuid).with_for_update().one()
    if _latest(run) != prior:
        raise ValueError("state advanced")
    ids = {record["source"], *(item["source"] for item in record["items"])}
    originals = (db.session.query(db.ChatMessage.id, db.ChatMessage.text)
                 .filter(db.ChatMessage.room_uuid == run.room_uuid,
                         db.ChatMessage.id.in_(ids)).with_for_update().all())
    if dict(originals) != {key: sources[key] for key in ids}:
        raise ValueError("state evidence changed")
    run.metadata_ = {**(run.metadata_ or {}), "conversation_state": record}
    db.session.commit()


@dataclass(frozen=True)
class RoomContext:
    text: str
    has_names: bool = False
    new_human_name: str | None = None


def _context(items, sources, outcome, source=None):
    text = state.render(items, sources, outcome)
    names = {i["named_participant"]: i for i in items if "named_participant" in i}
    human = names.get("human_user")
    name = None
    if human and human["source"] == source:
        name = sources[source][human["start"]:human["end"]]
    return RoomContext(text, bool(names), name)


def _reuse(run, items, sources, outcome, reason, source=None):
    rendered = _context(items, sources, outcome, source)
    run.metadata_ = {**run.metadata_, "state_read": dict(reason=reason, count=len(items))}
    db.session.commit()
    return rendered


def advance(agent, mode, messages, profile, boundary, *, read_only=False):
    """Persist validated spans before work. A retry reuses its published result."""
    run = agent._run
    current = messages[-1]
    if (str(current["uuid"]) != run.metadata_.get("request_message")
            or current["sender_type"] != "human"):
        raise ValueError("unexpected state source")
    sources = {m["id"]: m["text"] for m in messages if m["sender_type"] == "human"}
    source = current["id"]
    stamp = state.digest(current["text"])
    prior = _latest(run)
    same_context = prior and prior["profile"] == profile and prior["boundary"] == boundary
    if prior and prior["source"] >= source:
        if prior["source"] == source and same_context and prior["digest"] == stamp:
            return _reuse(run, prior["items"], sources, prior["outcome"], "retry", source)
        raise ValueError("stale or edited request")
    items = prior["items"] if same_context else []
    # An edited or deleted message must never supply a stale active quote.
    items = [i for i in items if i["source"] in sources
             and i["digest"] == state.digest(sources[i["source"]])]
    if read_only:
        return _reuse(run, items, sources, prior["outcome"] if same_context else "keep_settings",
                      "continue")
    try:
        updated, outcome = state.resolve(
            mode, items, sources, source, lambda *args: _request(agent, *args))
    except Exception as exc:
        db.session.rollback()
        logger.warning("assistant state decision unavailable (%s)", type(exc).__name__)
        updated, outcome = items, "unavailable"
    record = dict(source=source, digest=stamp, items=updated, outcome=outcome,
                  profile=profile, boundary=boundary)
    _commit(run, prior, record, sources)
    return _context(updated, sources, outcome, source)
