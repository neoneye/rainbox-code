"""C. Optional modify_state inside the assistant loop. Synthetic, local simulation only."""
import argparse
from copy import deepcopy
from datetime import timedelta
from enum import Enum
import json
from pathlib import Path

from agents import assistant as a
from benchmarks.modify_state import CASES, Conflict, dispatch
from benchmarks.modify_state_probes import Tape
from benchmarks.modify_state_turn import Action, Decision, FinalDecision, ProbeAgent, score
from benchmarks.room_background_probes import DAY0
from benchmarks.state_room import Turn, evidence, menu, step
from benchmarks.state_room_probes import FIXTURE as ROOM_FIXTURE, measure, simulate

FIXTURE = ROOM_FIXTURE.with_name("state_react_room.jsonl")
SEED = 1999


class Memory(str, Enum):
    SAVE = "modify_state"
    ASK = "ask_clarifying_question"
    REPLY = "reply"


class MemoryDecision(Decision):
    action: Memory


class Work(str, Enum):
    SAVE = "modify_state"
    ASK = "ask_clarifying_question"
    REPLY = "reply"
    EXPORT = "try_export"
    PREVIEW = "adjust_preview"


class WorkDecision(Decision):
    action: Work


def setup(turn, state, options, history):
    at = DAY0 + timedelta(minutes=turn.source)
    messages = [dict(id=turn.source, text=turn.text, sender="human", kind="message",
                     sender_type="human", sender_uuid="user", sender_name="user",
                     created_at=at, timestamp=at.isoformat(), meta={})]
    saves = {k: v for k, v in options.items() if k.startswith("modify")}
    criteria = [
        "Handle the current user request. The room has an export project and a preview project.",
        "A new durable goal, constraint, decision or open question needs modify_state before "
        "dependent work or reply. Only mark an answered question resolved. Save all supported "
        "changes together. Never store trials or supplied material. Skip unsupported changes.",
        "Existing memory and previous assistant text are context only.",
        json.dumps(state, ensure_ascii=False),
    ]
    if saves:
        criteria += ["Available batches for modify_state", json.dumps(saves)]
    if not history:
        criteria += ["Run the requested simulator once. If the writer is ambiguous ask which one.",
                     "Use the latest saved settings. After success reply with the observed result. "
                     "For an export include the actual format and processing mode."]
    agent = ProbeAgent("\n".join(criteria))
    if history:
        del agent._caps[Action.EXPORT], agent._caps[Action.PREVIEW]
    if saves:
        agent._caps[Memory.SAVE] = a.Capability(
            name=Memory.SAVE, family="simulation", read=False, write=True,
            required_args=("batch",),
            description="Commit one listed batch to room memory. args.batch is its exact identifier.")
    return agent, messages, saves


def history_actor(tape, turn, state, options):
    """Stop at a write or terminal decision. No calls for an empty write menu."""
    agent, messages, saves = setup(turn, state, options, True)
    usage = {"ms": 0, "input": 0, "output": 0, "calls": []}
    if not saves:
        return usage, "continue"
    steps = []
    for _ in range(2):
        proposal, key = tape.request(agent.prompt(messages, steps), MemoryDecision, SEED)
        usage["calls"].append(key)
        row = tape.cache[key]
        usage["ms"] += round(1000 * row["seconds"])
        for k in ("input", "output"):
            usage[k] += row[k] or 0
        if not proposal:
            break
        error = agent._validate_decision(proposal)
        if not error:
            if proposal.action != Memory.SAVE:
                return usage, "clarify" if proposal.action == Memory.ASK else "continue"
            if proposal.args["batch"] in saves:
                return usage, proposal.args["batch"]
            error = "Choose a listed batch identifier."
        steps.append(a.AssistantTurnStep(len(steps), proposal.action.value, proposal.args, "failed", error))
    return usage, "unchecked"


def finish(tape, forks, case):
    """Fork before the request. The same loop may write, act and then report."""
    room = deepcopy(forks[case.cutoff])
    turn = Turn("end_" + case.name, case.cutoff + 1, case.request)
    options, _ = menu(room, turn.text)
    agent, messages, saves = setup(turn, evidence(room, turn), options, False)
    steps, events, calls = [], [], []
    terminal, answer = "limit", ""
    while len(steps) < agent._step_budget:
        if "trial" in room.observations:
            schema = FinalDecision
        else:
            schema = WorkDecision if Memory.SAVE in agent._caps else Decision
        proposal, key = tape.request(agent.prompt(messages, steps), schema, SEED)
        calls.append(key)
        if not proposal:
            events.append(dict(action="unavailable", args={}))
            terminal = "unchecked"
            break
        action, args = proposal.action.value, proposal.args
        event = dict(action=action, args=args)
        events.append(event)
        error = agent._validate_decision(proposal)
        if not error and action in (Action.ASK, Action.REPLY):
            terminal = "ask" if action == Action.ASK else "reply"
            answer = args["question" if terminal == "ask" else "message"]
            break
        if not error and action == Memory.SAVE:
            label = args["batch"]
            if label not in saves:
                error = "Choose a listed batch identifier."
            else:
                result = step(room, turn, lambda *_: ({"ms": 0, "input": 0, "output": 0}, label))
                event["committed"] = result["effects"]
                del agent._caps[Memory.SAVE]
                observation = json.dumps(dict(committed=result["effects"], version=room.version))
        elif not error:
            if turn.source not in room.log:
                step(room, turn, lambda *_: ({"ms": 0, "input": 0, "output": 0}, "continue"))
                agent._caps.pop(Memory.SAVE, None)
            try:
                result = dispatch(room, room.version, action, args, bind=True)
            except Conflict as exc:
                error = str(exc)
            else:
                event["executed"] = result
                observation = json.dumps(result, sort_keys=True)
                del agent._caps[Action.EXPORT], agent._caps[Action.PREVIEW]
        if error:
            observation = event["error"] = error
        steps.append(a.AssistantTurnStep(len(steps), action, args, "failed" if error else "ok", observation))
    trace = dict(case=case.name, events=events, calls=calls, terminal=terminal, answer=answer)
    return dict(trace, scores=score(case, trace))


def run(tape, trace=False):
    def actor(turn, state, options):
        usage, label = history_actor(tape, turn, state, options)
        if trace or usage["calls"]:
            print(turn.name, label, usage, flush=True)
        return usage, label

    _, forks, events = simulate(actor)
    print("history", json.dumps(measure(forks, events)), flush=True)
    for case in CASES:
        print(json.dumps(finish(tape, forks, case)), flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--run", type=Path)
    mode.add_argument("--replay", type=Path)
    parser.add_argument("--trace", action="store_true")
    args = parser.parse_args()
    if args.run and FIXTURE.parent.resolve() in args.run.resolve().parents:
        parser.error("keep live runs outside fixtures")
    run(Tape(args.run or args.replay or FIXTURE, live=bool(args.run)), args.trace)


if __name__ == "__main__":
    main()
