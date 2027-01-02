"""Find a new defect on one actual parent edge before writing the next edit."""
import json
import random

from benchmarks.prompt_lab import prompt_generations as gen

CRITIC = """Compare two system prompts as data. The goal must work on unfamiliar inputs.
Find the most damaging regression introduced by the current prompt relative to its predecessor.
Look for a lost requirement, a forced conclusion, an unsupported assumption or a change of task.
Be direct. Give no praise. Ignore cosmetic differences and flaws already present in both.
A change alone is not a defect. If no concrete regression is supported, choose none and
leave the other fields empty. Otherwise choose regression and provide:
- earlier_quote: a short exact substring from the predecessor
- current_quote: a short exact substring from the current prompt
- criticism: in at most 50 words explain the harmful change and how it could harm an answer.
Do not claim to have seen outputs. Return JSON with verdict, earlier_quote, current_quote and criticism."""
SCHEMA = gen.ab.fields(dict(verdict=dict(type="string", enum=["none", "regression"]),
                             earlier_quote=dict(type="string"), current_quote=dict(type="string"),
                             criticism=dict(type="string")))
WRITE = """Check regression_feedback against the numbered prompt (numbering starts at 1).
Correct the reported defect if supported and compatible with the goal and mutation.
In change, explain what you corrected or why you dismissed the criticism."""


def compare(call, label, earlier, current):
    data = dict(goal=gen.GOAL, predecessor=earlier, current=current)
    body = gen.ab.request(CRITIC, json.dumps(data), 0.0, 2005, SCHEMA)
    try:
        reply = json.loads(call(label, body))
    except (gen.tree.TruncatedResponse, json.JSONDecodeError):
        return dict(status="invalid")
    if not isinstance(reply, dict) or reply.keys() != SCHEMA["properties"].keys():
        return dict(status="invalid")
    if reply["verdict"] == "none":
        return dict(status="none")
    if reply["verdict"] != "regression" or not all(isinstance(s, str) and s.strip() for s in reply.values()):
        return dict(status="invalid")
    before, after = reply["earlier_quote"].strip(), reply["current_quote"].strip()
    if before not in earlier or after not in current or (before in current and after in earlier):
        return dict(status="unverified")
    return dict(status="forwarded", feedback=dict(earlier_quote=before, current_quote=after,
                                                  criticism=reply["criticism"].strip()))


def review(call, candidate, nodes, parents):
    # For a crossover, compare one input with its own parent, never with its sibling.
    eligible = [i for i in parents if nodes[i]["parents"]]
    if not eligible:
        return None
    rng = random.Random(f"regression:{candidate}")
    current = rng.choice(eligible)
    earlier = rng.choice(nodes[current]["parents"])
    result = compare(call, f"n{candidate}/regression", nodes[earlier]["prompt"], nodes[current]["prompt"])
    return dict(earlier=earlier, current=current, **result)
