"""C. Synthetic, turn-by-turn memory actions in the in-memory ReAct simulator.

Candidate grounding knows a small English vocabulary, never message positions
or expected checkpoints. Only the acting model can choose to commit a change.
"""
from dataclasses import dataclass
from itertools import combinations
import re

from benchmarks.modify_state import Batch, Change, Conflict, Room
from benchmarks.state_scenarios import choice, read_choices


@dataclass(frozen=True)
class Turn:
    name: str
    source: int
    text: str
    previous: str = ""
    revision: int = 1


def proposals(room, text):
    """Offer possible effects, including competing or incomplete ones."""
    active = {(i.subject, i.key): i for i in room.active.values()}

    def propose(subject, kind, key, value):
        prior = active.get((subject, key))
        if not prior:
            yield Change("create", text, subject=subject, kind=kind, key=key, value=value)
        elif prior.value != value:
            yield Change("replace", text, target=prior.handle, value=value)

    if re.search(r"\bold reader\b|\bcompatibility\b", text, re.I):
        yield from propose("export", "goal", "compatibility", "old reader")
    for value in dict.fromkeys(re.findall(r"\b(?:CSV|TSV)\b", text)):
        yield from propose("export", "decision", "format", value)
    if re.search(r"\boffline\b", text):
        current = active.get(("export", "offline"))
        if current:
            yield Change("close", text, target=current.handle)
        else:
            yield from propose("export", "constraint", "offline", "offline")
    if re.search(r"\btabs?\b", text, re.I):
        current = active.get(("export", "tabs"))
        if current:
            yield Change("close", text, target=current.handle)
        else:
            yield from propose("export", "question", "tabs", "tab support")
    if re.search(r"\bpreview\b", text, re.I):
        yield from propose("preview", "goal", "layout", "preview layout")
    for number in dict.fromkeys(re.findall(r"\bfile (\d+)\b", text, re.I)):
        yield from propose("preview", "constraint", f"file-{number}", text)


def describe(room, change):
    if change.op == "create":
        return f"add {change.subject} {change.kind} {change.key} = {change.value}"
    old = room.active[change.target]
    target = f"{old.handle} {old.subject} {old.key}"
    if change.op == "close":
        return f"resolve {target}" if old.kind == "question" else f"lift {target}"
    return f"replace {target} with {change.value}"


def menu(room, text):
    items = tuple(proposals(room, text))
    if len(items) > 3:
        raise Conflict("too many proposals for this simulator")
    options = {
        "continue": "No lasting change. Carry out a one-time task, process material or discuss.",
        "clarify": "An intended change is ambiguous. Ask before relying on it.",
    }
    batches = {}
    for size in range(1, len(items) + 1):
        for changes in combinations(items, size):
            targets = [(c.target, c.subject, c.key) for c in changes]
            if len(set(targets)) != size:
                continue
            key = f"modify{len(batches) + 1}"
            batches[key] = changes
            options[key] = "Modify standing memory. " + " AND ".join(describe(room, c) for c in changes)
    return options, batches


def evidence(room, turn):
    return dict(previous=turn.previous, user=turn.text, active={
        i.handle: f"{i.subject} {i.kind} {i.key} = {i.value}" for i in room.active.values()
    })


ACTION = """Choose the next memory action for this user's message. Use all changes the user
establishes for later turns. Track goals, decisions, constraints and open project questions.
An answered question closes even when a setting also changes. A failed operation resolves nothing.
Keep standing settings during trials or when editing supplied text. Never store an assistant proposal.
If there is no applicable change in the menu, continue."""


def decide(tape, model, turn, state, options):
    questions = [choice("action", ACTION, options)]
    call = tape.request(turn, model, ballot=(state, questions))
    try:
        label = read_choices(call, questions)["action"]
    except ValueError:
        label = "unchecked"
    return call, label


def step(room, turn, actor):
    """Evaluate once per source. Return an observation for the next ReAct step."""
    prior = room.log.get(turn.source)
    if prior:
        if prior.revision != turn.revision or prior.text != turn.text:
            raise Conflict("edited source requires replay")
        return {"action": "duplicate", "version": room.version}
    version = room.version
    options, batches = menu(room, turn.text)
    call, label = actor(turn, evidence(room, turn), options)
    changes = batches.get(label, ())
    disposition = ("modify_state" if changes else
                   "no_change" if label == "continue" else "unchecked")
    room.commit(Batch(turn.source, turn.text, disposition, changes, turn.revision), version)
    return dict(action=label, version=room.version, disposition=disposition,
                offered=len(batches), effects=[options[label]] if changes else [],
                handles=[i.handle for i in room.active.values() if i.source == turn.source],
                gap=room.gap, ms=call["ms"], input=call["input"], output=call["output"])
