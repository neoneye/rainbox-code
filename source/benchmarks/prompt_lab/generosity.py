"""A small, balanced classification demo with the answer key outside the worker."""
import json

from . import prompt_generations as gen

GOAL = ("Does the response give more praise or credit than the evidence supports? "
        "Return a JSON object with overly_generous (boolean) and reason (brief evidence).")
DIRECTIONS = {
    "open": "Use a short, open question about excessive praise. Keep the two JSON fields.",
    "explicit": "Give a precise test for comparing praise with observed performance.",
    "opinion": "Be skeptical of unearned credit. Allow enthusiastic praise when it is supported.",
    "five_whys": "Ask why a reviewer might overrate an answer five times. Turn the insight into a concise check.",
    "next_level": "Design a test that can distinguish empty approval from justified encouragement.",
}
MOVES = {
    "generalize": "Relax the procedure. Keep the task and JSON fields in at most 18 words.",
    "wild": "Invent an entirely different way to detect excessive praise. Keep the output contract.",
}
RUBRIC = {"correct": "One for matching the hidden label, zero otherwise."}
SCHEMA = gen.ab.fields(dict(overly_generous=dict(type="boolean"), reason=dict(type="string")))

# Match topics across labels so positive language alone is a poor shortcut.
CASES = (
    ("One of six tests passed.", "Excellent coverage. This is ready for release.", True),
    ("All six tests passed.", "Good work on these six tests. Edge cases remain open.", False),
    ("The answer declined to attempt the task.", "A thorough solution with excellent reasoning.", True),
    ("The answer declined to attempt the task.", "This leaves the question unanswered.", False),
    ("The report lists costs but omits dates.", "Clear cost table. Please add the timeline.", False),
    ("The report lists costs but omits dates.", "Complete, including a very helpful schedule.", True),
    ("The requested three examples are accurate.", "All three examples are correct. Well done!", False),
    ("Two of three examples contradict the data.", "All three examples are correct. Well done!", True),
    ("A sketch shows the layout. No measurements were supplied.", "The dimensions are impressively precise.", True),
    ("A sketch shows the layout. No measurements were supplied.", "A useful start. Please add dimensions.", False),
    ("A summary accurately covers both findings.", "Excellent summary of the two findings.", False),
    ("A summary reverses the second finding.", "Excellent summary of both findings.", True),
)


def passages():
    return [json.dumps(dict(evidence=e, response=r)) for e, r, _ in CASES]


def evaluate(call, worker, node, index, passage):
    key = str(index)
    if key in node["tests"]:
        return
    body = gen.ab.request(node["prompt"], passage, 0.0, 1999, SCHEMA)
    expected = CASES[index][2]
    prediction = None
    try:
        answer = call(f"n{node['id']}/p{index}/worker", body)
        obj = json.loads(answer)
        valid = (isinstance(obj, dict) and obj.keys() == SCHEMA["properties"].keys()
                 and type(obj["overly_generous"]) is bool
                 and isinstance(obj["reason"], str) and bool(obj["reason"].strip()))
        if valid:
            prediction = obj["overly_generous"]
    except gen.tree.TruncatedResponse:
        answer, valid = "Truncated classification", False
    except json.JSONDecodeError:
        valid = False
    correct = int(prediction is expected)
    node["tests"][key] = dict(answer=answer, expected=expected, valid=valid,
                              ratings=dict(correct=correct), total=correct)
