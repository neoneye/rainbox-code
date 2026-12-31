"""C4. Rebuild a fresh room after source edits, known gaps or a reported miss."""
from copy import deepcopy
from functools import partial

from benchmarks.modify_state import Conflict
from benchmarks.room_state_fixtures import EXPORT, build
from benchmarks.state_room import decide
from benchmarks.state_room_probes import FIXTURE, binding, branch, CASES, measure, simulate
from benchmarks.state_writer_probes import Recording


class Replay:
    """One room. Retain the old trace, never re-run historical external actions.

    A source revision or changed assistant context invalidates the dependent
    suffix. A targeted recheck also starts a fresh suffix. The model adapter
    may reuse recorded calls if its entire input is identical.
    """

    def __init__(self):
        self.trace = []

    def rebuild(self, messages, actor, *, recheck=None):
        messages = list(messages)
        ids = [m["id"] for m in messages]
        if ids != sorted(set(ids)):
            raise Conflict("Expected unique sources in chronological order")
        if recheck is not None and not any(m["id"] == recheck and m["sender"] == "human"
                                           for m in messages):
            raise Conflict("Unknown source to recheck")
        trace, invalid = [], False

        def evaluate(turn, state, options):
            nonlocal invalid
            before = self.trace[len(trace)] if len(trace) < len(self.trace) else None
            inputs = (turn, state, options)
            invalid |= (turn.source == recheck or before is None or before[0] != inputs)
            if invalid:
                decision = actor(turn, state, options)
            else:
                decision = (dict(ms=0, input=0, output=0), before[1][1])
            trace.append((deepcopy(inputs), decision))
            return decision

        result = simulate(evaluate, messages)
        self.trace = trace
        return result


def review():
    """Recheck the first gap with another model, replay the suffix, repeat."""
    tape = Recording(FIXTURE)
    first, second = (partial(decide, tape, model) for model in ("d3:4b", "d1:3b"))
    replay = Replay()
    messages = build(EXPORT, 330).messages[:330]
    room, forks, events = replay.rebuild(messages, first)
    checked = []
    while room.gap is not None and room.gap not in checked:
        source = room.gap
        checked.append(source)

        def recheck(turn, state, options):
            actor = second if turn.source == source else first
            return actor(turn, state, options)

        room, forks, events = replay.rebuild(messages, recheck, recheck=source)
    requests = {}
    for case in CASES:
        end, turn, obs = branch(forks, case, first)
        requests[case.name] = (obs["action"], binding(end, turn))
    return dict(checked=checked, measures=measure(forks, events), requests=requests)


if __name__ == "__main__":
    print(review())
