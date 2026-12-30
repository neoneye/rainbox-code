"""An optional state action in the isolated ReAct harness from Experiment A."""
from datetime import timedelta
from enum import Enum
import json

from agents import assistant as a
from benchmarks.modify_state_turn import Action, ProbeAgent
from benchmarks.room_background_probes import DAY0
from benchmarks.state_writer import Batch, RULES, validate


class Choice(str, Enum):
    MODIFY = "modify_state"
    ASK = "ask_clarifying_question"
    REPLY = "reply"


class Decision(a.AssistantStepDecision):
    action: Choice


def setup(case):
    context = case.evidence()
    request = context.pop("latest_user")
    agent = ProbeAgent("Handle the user's request. A persistent change only takes effect "
                       "through modify_state before replying. Ask if a choice is unresolved.\n"
                       + RULES + "\nRoom data\n" + json.dumps(context, ensure_ascii=False))
    del agent._caps[Action.EXPORT], agent._caps[Action.PREVIEW]
    agent._caps[Choice.MODIFY] = a.Capability(
        name=Choice.MODIFY, family="simulation",
        description="Save one batch of durable changes. args.changes is a list of "
        "strings using the vertical bar format in the criteria.",
        optional_args=frozenset({"changes"}), read=False, write=True)
    at = DAY0 + timedelta(minutes=1)
    messages = [dict(id=1, text=request, sender="human", kind="message", sender_type="human",
                     sender_uuid="user", sender_name="user", created_at=at,
                     timestamp=at.isoformat(), meta={})]
    return agent, messages


def optional(case, recording):
    """Stop at a validated write, direct answer, clarification or two failed attempts."""
    agent, messages = setup(case)
    steps, calls = [], []
    for step in range(2):
        row = recording.request(case, "react", step, (agent.prompt(messages, steps), Decision))
        calls.append(row)
        if row["response"] is None:
            break
        try:
            proposal = Decision.model_validate(dict(row["response"], reason="omitted"))
        except ValueError:
            break
        error = agent._validate_decision(proposal)
        action = proposal.action
        if not error and action == Choice.MODIFY:
            try:
                batch = Batch(disposition="modify_state", changes=proposal.args.get("changes"))
                error = validate(case.evidence(), batch).error
            except ValueError:
                error = "Provide a list of complete changes."
            if not error:
                return calls, batch.model_dump(), action.value
        if not error:
            status = "uncertain" if action == Choice.ASK else "no_change"
            return calls, dict(disposition=status, changes=[]), action.value
        steps.append(a.AssistantTurnStep(step, action.value, proposal.args, "failed", error))
    return calls, None, "unchecked"
