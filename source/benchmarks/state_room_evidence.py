"""C6. Offline stop before committing a batch supported only inside a quotation."""
from functools import partial
import re

from benchmarks.modify_state_probes import Tape
from benchmarks.state_react_room import history_actor
from benchmarks.state_room import decide, menu, proposals
from benchmarks.state_room_scope import FIXTURE, HISTORY, replay
from benchmarks.state_room_stress import FIXTURE as STRESS, MODELS, REACT, earned_room, trials
from benchmarks.state_writer_probes import Recording

# Limited to paired inline delimiters in this synthetic experiment.
QUOTED = re.compile(r"""(?<!\w)'[^'\n]+'(?!\w)|"[^"\n]+"|«[^»\n]+»|“[^”\n]+”|‘[^’\n]+’""")


def needs_review(room, text, label):
    outside = QUOTED.sub(" ", text)
    if outside == text:
        return False
    _, batches = menu(room, text)

    def signature(change):
        return change.op, change.target, change.subject, change.key, change.value

    remaining = {signature(c) for c in proposals(room, outside)}
    return any(signature(c) not in remaining for c in batches.get(label, ()))


def guarded(start, actor, turn, state, options):
    call, label = actor(turn, state, options)
    return call, "unchecked" if needs_review(start, turn.text, label) else label


def report():
    start = earned_room()
    actors = {model: partial(decide, Recording(STRESS), model) for model in MODELS}
    actors["react"] = partial(history_actor, Tape(REACT))
    for model, actor in actors.items():
        rows = list(trials(start, partial(guarded, start, actor)))
        print(model, "matched", sum(r["matched"] for r in rows),
              "wrong", sum(r["wrong"] for r in rows),
              "held", [r["case"] for r in rows if r["gap"]])
    for row in replay(Tape(FIXTURE), Tape(HISTORY), guard=needs_review):
        print(row["case"], row["seed"], row["events"][-1]["action"], row["now"], row["later"])


if __name__ == "__main__":
    report()
