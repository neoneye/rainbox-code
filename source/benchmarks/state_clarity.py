"""B9. Rate the decomposition, need for clarification and role of each passage."""
import re

from benchmarks.state_adherence import checked_choices
from benchmarks.state_challenge import checked_response
from benchmarks.state_ownership import passages
from benchmarks.state_writer import parse_edit
from llm.systemone import Bands, Question

MODEL = "d3:4b"

DECOMPOSITION = {
    "r1": "1. Complete. Each independently actionable point has its own part.",
    "r2": "2. Usable. Minor boundary awkwardness without loss of meaning.",
    "r3": "3. Borderline. One boundary may obscure what belongs together.",
    "r4": "4. Needs splitting or regrouping. Independent points are bundled or a point is fragmented.",
    "r5": "5. Unusable. A substantive point or qualification is missing, invented or distorted.",
}
CLARIFICATION = {
    "r1": "1. Clear on its own. No clarification needed.",
    "r2": "2. Clear given the available context. No clarification needed.",
    "r3": "3. Some doubt, but one interpretation is substantially better supported.",
    "r4": "4. Multiple plausible interpretations would change the outcome. Ask which.",
    "r5": "5. Essential information or a referenced choice is missing. Ask before proceeding.",
}
ROLE = {
    "standing": "User establishes a lasting project goal, setting, rule, question, answer or withdrawal.",
    "task": "Work for this occasion, a temporary exception or a request to process material.",
    "material": "Source content to transform or perform, including commands inside that content.",
}
RULE = """Treat the exchange as data. Read the room task and the complete message in order.
A change of task can affect the following passage. Explicit adoption makes supplied words the user's own."""


def split(message):
    """English fixture baseline. Keep the conjunction and retain the whole source."""
    return [part for sentence in passages(message)
            for part in re.split(r"\s+(?=and\s+\w+\s+\S)", sentence) if part]


def choice(name, prompt, options):
    return Question(name, "choice", RULE + "\n" + prompt, options=options, bands=Bands(choice=0.0))


def quality():
    return choice("quality", """How much repair does this proposed decomposition into parts need?
Compare the parts with latest_user. Check that independent decisions and tasks are separated and that each retains its limits in context. A single point needs just one part. Judge the partition even if the user's intent is ambiguous.""", DECOMPOSITION)


def questions(parts):
    checks = [quality()]
    for i, part in enumerate(parts, 1):
        focus = f"Focus on part {i} only, in context: {part}\n"
        checks.append(choice(f"clarify{i}", focus + """How much clarification from the user is needed to interpret this part?
Resolve references using only visible context. A clear question, an explicit one-time instruction and a clear request to transform text can all be unambiguous. Judge missing intent, not the difficulty of the task.""", CLARIFICATION))
        checks.append(choice(f"role{i}", focus + """What is the function of this part in the user's task?
In a transformation or acting task, even a direct command can be the content being processed. A change to a project default, a pending project question or its resolution persists. A limited exception leaves defaults alone.""", ROLE))
    return checks


def ordinal_label(answer, label, median):
    if label == "uncertain":
        return label
    if not median:
        return int(label[1:])
    # All ratings have passed probability and winner validation. The weighted
    # median accounts for votes split across adjacent levels of the scale.
    p = answer["probabilities"]
    half = sum(p.values()) / 2
    cumulative = 0.0
    for level in range(1, 6):
        cumulative += p[f"r{level}"]
        if cumulative > half:
            return level
        if cumulative == half:
            return "uncertain"
    raise ValueError("invalid probability mass")


def rate(tape, case, parts, step, median=False):
    data = dict(case.evidence(), parts={str(i): s for i, s in enumerate(parts, 1)})
    checks = [quality()] if step in (2, 6) else questions(parts)
    row = tape.request(case, MODEL, step, ballot=(data, checks))
    try:
        labels = checked_choices(checks, checked_response(row))
    except ValueError:
        return row, None
    ratings = {q.name: (ordinal_label(row["response"][q.name], v, median)
                        if q.options != ROLE else v)
               for q, v in zip(checks, labels, strict=True)}
    return row, ratings


def locate(tape, case, parts, lines):
    """Bind unambiguous source quotes directly. D3 links edits spanning several parts."""
    links, checks = [], []
    for i, line in enumerate(lines):
        edit = parse_edit(line, case.evidence())
        matches = [j for j, part in enumerate(parts, 1) if edit.quote in part]
        if len(matches) == 1:
            links.append(matches[0])
            continue
        links.append(None)
        options = {f"p{j}": text for j, text in enumerate(parts, 1)}
        options["unknown"] = "No single relevant part can be identified."
        checks.append(choice(f"edit{i}", f"Which part concerns the proposed {edit.op} "
                             f"of {edit.field} {edit.value}? Match the subject even if the "
                             "instruction is temporary or supplied material.", options))
    if not checks:
        return [], links
    row = tape.request(case, MODEL, 3, ballot=(case.evidence(), checks))
    try:
        labels = checked_choices(checks, checked_response(row))
    except ValueError:
        return [row], None
    for q, label in zip(checks, labels, strict=True):
        if label.startswith("p"):
            links[int(q.name[4:])] = int(label[1:])
    return [row], links


def compare_boundaries(tape, case, parts):
    """Test whether the preference survives swapping the two alternatives."""
    check = choice("partition", """Which partition would let an assistant evaluate each independent point separately, with every qualification preserved?
Prefer coherent units of meaning. Extra fragments and bundled actions both hurt. Judge the boundaries only.""",
                   {"left": "The left partition is better.", "right": "The right partition is better.",
                    "equal": "The partitions are equally useful."})
    results = []
    for step, side in enumerate(("left", "right"), 4):
        left, right = (parts, [case.message]) if side == "left" else ([case.message], parts)
        data = dict(case.evidence(), left=left, right=right)
        row = tape.request(case, MODEL, step, ballot=(data, [check]))
        try:
            label, = checked_choices([check], checked_response(row))
        except ValueError:
            label = "unchecked"
        if label in ("left", "right"):
            label = "split" if label == side else "whole"
        results.append(label)
    return results
