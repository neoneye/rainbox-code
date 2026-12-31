"""C3. Resolve scope before enabling a dependent writer in the simulated ReAct loop."""
import argparse
from copy import deepcopy
from enum import Enum
import json
from pathlib import Path

from agents import assistant as a
from benchmarks.modify_state import Batch, CASES, Conflict, dispatch
from benchmarks.modify_state_probes import Tape, SEEDS
from benchmarks.modify_state_turn import Action, Decision
from benchmarks.state_react_room import FIXTURE as HISTORY, Memory, WorkDecision, history_actor, setup
from benchmarks.state_room import Turn, evidence, menu
from benchmarks.state_room_probes import simulate, snapshot

FIXTURE = HISTORY.with_name("state_room_scope.jsonl")
SWITCH = next(case.request for case in CASES if case.name == "switch")
# Same initial room. Compare the simulated export now and the next default.
FORKS = (
    (SWITCH, "CSV", "CSV"),
    ("Try the faster export writer with CSV for this sample only.", "CSV", "TSV"),
    ("Keep the existing default and try the faster export writer. Ignore the example 'Use CSV.'",
     "TSV", "TSV"),
    ("Make CSV our default and run the export writer.", "CSV", "CSV"),
)


class Scope(str, Enum):
    SAVE = "modify_state"
    SAMPLE = "use_once"
    KEEP = "keep_settings"
    ASK = "ask_clarifying_question"
    REPLY = "reply"


class Resolve(Decision):
    action: Scope


def resolve(room, version, turn, action, args):
    """Only allow sample overrides of a format, never the processing constraint."""
    if version != room.version or turn.source in room.log:
        raise Conflict("Refresh the current scope before proceeding")
    _, batches = menu(room, turn.text)
    if action == Scope.KEEP and not args:
        changes = ()
    elif (action in (Scope.SAVE, Scope.SAMPLE) and set(args) == {"batch"}
          and isinstance(args["batch"], str)):
        changes = batches.get(args["batch"])
        if not changes:
            raise Conflict("Unknown batch")
    else:
        raise Conflict("Unsupported scope")
    view = room
    if action == Scope.SAMPLE:
        if (len(changes) != 1 or changes[0].op != "replace"
                or room.active[changes[0].target].key != "format"):
            raise Conflict("Only the sample format can be overridden")
        view = deepcopy(room)
        view.commit(Batch(turn.source, turn.text, "modify_state", changes, turn.revision), version)
        changes = ()
    room.commit(Batch(turn.source, turn.text, "modify_state" if changes else "no_change",
                      changes, turn.revision), version)
    return view


def gated(tape, start, turn, seed, guard=None):
    room = deepcopy(start)
    version = room.version
    options, _ = menu(room, turn.text)
    agent, messages, saves = setup(turn, evidence(room, turn), options, True)
    if not saves:
        raise ValueError("Scope test requires a possible edit")
    agent._caps[Scope.SAMPLE] = a.Capability(
        name=Scope.SAMPLE, family="simulation", read=False, write=True, required_args=("batch",),
        description="Use a listed format batch only for this sample. args.batch is its identifier.")
    agent._caps[Scope.KEEP] = a.Capability(
        name=Scope.KEEP, family="simulation", read=True, write=False,
        description="Use existing settings if the proposed change is only supplied text. No args.")
    agent._criteria_markdown += (
        "\nResolve the scope of any format change before the export writer becomes available. "
        "An unqualified switch changes the default. A one-time sample leaves the default intact. "
        "Then run the requested writer.")
    view, trace, steps, result = None, [], [], None
    for _ in range(4):
        schema = Resolve if view is None else Decision
        proposal, key = tape.request(agent.prompt(messages, steps), schema, seed)
        if proposal is None:
            trace.append(dict(call=key, action="unchecked"))
            break
        action, args = proposal.action.value, proposal.args
        event = dict(call=key, action=action, args=args)
        trace.append(event)
        error = agent._validate_decision(proposal)
        if not error and action in (Action.ASK, Action.REPLY):
            break
        if not error:
            try:
                if view is None:
                    if guard and guard(room, turn.text, args.get("batch")):
                        trace.append(dict(action="review", source=turn.source))
                        break
                    view = resolve(room, version, turn, action, args)
                    for cap in (Memory.SAVE, Scope.KEEP, Scope.SAMPLE):
                        del agent._caps[cap]
                    agent._caps[Action.EXPORT] = a.Capability(
                        name=Action.EXPORT, family="simulation",
                        description="Run the sample export with the resolved settings. No args.")
                    agent._criteria_markdown = (
                        "The scope decision has been recorded. Run the requested export writer once "
                        "using its bound settings. Do not supply arguments.")
                    observation = json.dumps(dict(scope=action, version=view.version,
                                                   settings=snapshot(view)))
                else:
                    if room.version != version + 1:
                        raise Conflict("Settings changed since the scope decision")
                    result = dispatch(view, version + 1, action, args, bind=True)
                    if view is not room:
                        room.observe("trial", dict(result, scope="sample", source=turn.source))
                    break
            except Conflict as exc:
                error = str(exc)
        if error:
            event["error"] = error
        steps.append(a.AssistantTurnStep(len(steps), action, args,
                                         "failed" if error else "ok", error or observation))
    now = result["args"] if result else None
    # Fresh invocation of the deterministic binding check. No trial view survives.
    later = None
    if view is not None:
        room.commit(Batch(turn.source + 1, "Try the export writer.", "no_change"), room.version)
        later = dispatch(room, room.version, "try_export", {}, bind=True, execution="later")["args"]
    return dict(events=trace, now=now, later=later)


def replay(tape, history, guard=None):
    room, _, _ = simulate(lambda *args: history_actor(history, *args))
    for index, (text, now, later) in enumerate(FORKS):
        turn = Turn(f"scope{index}", 331, text)
        for seed in SEEDS if index == 0 else [1999]:
            row = gated(tape, room, turn, seed, guard)
            if index == 0:
                # Match C1's unrestricted first action exactly, including the seed.
                options, _ = menu(room, text)
                agent, messages, _ = setup(turn, evidence(room, turn), options, False)
                baseline = history if seed == 1999 else tape
                first, key = baseline.request(agent.prompt(messages, []), WorkDecision, seed)
                row.update(open_call=key, open_first=first.action.value if first else "unchecked")
            yield dict(case=index, seed=seed, **row,
                       correct=(row["now"] == dict(format=now, offline=True)
                                and row["later"] == dict(format=later, offline=True)))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--run", type=Path)
    mode.add_argument("--replay", type=Path)
    args = parser.parse_args()
    if args.run and FIXTURE.parent.resolve() in args.run.resolve().parents:
        parser.error("keep live runs outside fixtures")
    tape = Tape(args.run or args.replay or FIXTURE, live=bool(args.run))
    for row in replay(tape, Tape(HISTORY)):
        print(json.dumps(row), flush=True)


if __name__ == "__main__":
    main()
