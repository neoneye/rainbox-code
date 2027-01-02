"""Generate the first five candidates independently, before any passage is shown."""
import json

from benchmarks.prompt_lab import prompt_generations as gen

DIRECTIONS = {
    "open": """Make the goal more vague. Write one open-ended invitation to explore the
psychology of the text. Leave method, format and conclusions open.""",
    "explicit": """Make the goal more explicit. Specify a concrete sequence of observations
and interpretive steps, the evidence needed at each step and what the answer should contain.""",
    "opinion": """Make the goal opinionated. Ask the reader to take a position on the most
revealing psychological feature and defend that choice. Leave the actual position open
until the passage is read.""",
    "five_whys": """Use the Five Whys to improve the supplied goal. Ask why it could elicit
a shallow analysis, then ask why about each answer until you have asked five times.
Address the underlying weakness in the new prompt. Keep the final prompt focused on the
psychology of the passage and omit the design exercise.""",
    "next_level": """Take the goal to the next level. Invent a way for the reader to discover
a non-obvious psychological insight and test it against a detail that could undermine it.
Choose a method that works on unfamiliar passages.""",
}
WRITE = """Write a standalone system prompt for the supplied goal. The worker will receive
only that prompt and an unfamiliar passage. Preserve the task. Give no worked examples.
Use at most {limit} words. Return JSON with change (one sentence naming the approach) and
prompt (the complete system prompt)."""


def write(call, nodes, direction, *, task=None):
    """The first attempt shares the same goal, temperature and seed across directions."""
    i = len(nodes)
    data = dict(goal=task.GOAL if task else gen.GOAL)
    limit = 18 if direction == "open" else 100
    system = (task.DIRECTIONS if task else DIRECTIONS)[direction] + "\n" + WRITE.format(limit=limit)
    for attempt in range(5):
        body = gen.ab.request(system, json.dumps(data), 0.85, 2000 + attempt, gen.SCHEMA)
        item = gen.structured(call, f"n{i}/start/writer{attempt}", body, gen.SCHEMA)
        prompt = item["prompt"].strip()
        if (gen.tree.words(prompt) and len(prompt.split()) <= limit
                and all(gen.tree.distance(prompt, n["prompt"]) >= 0.2 for n in nodes)):
            return dict(id=i, generation=1, move=direction, parents=[0], prompt=prompt,
                        change=item["change"], tests={}, rejected=attempt)
        data["avoid"] = prompt
        data["retry"] = f"Use substantially different wording and stay within {limit} words."
    raise RuntimeError(f"No distinct starting prompt for {direction}")
