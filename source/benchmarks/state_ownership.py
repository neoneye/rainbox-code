"""B6. Separate supplied text from the user's own statements before extraction."""
import re

from benchmarks.state_writer_cases import CSV, GUIDES, MORNING, Example, replace
from llm.systemone import Bands, Question

# Identical wording in different rooms, explicit task switches, and two
# orders of mixed messages. These are separate from the English B4 sample.
FORMAT = (replace("export.format", "D1", "TSV"),)
COLOR = (replace("museum.color", "D1", "amber"),)
TIME = (replace("briefing.time", "D1", "06:45"),)
TRANSLATE = "Translate every message into Italian."
EDIT = "Copyedit each submitted passage."
PLAN = "Plan the museum guide."
STORY = "Perform each line as dialogue in a play."
FRESH = (
    Example("plan_color", GUIDES, "Use amber for the museum guide.", COLOR, context=PLAN),
    Example("translate_color", GUIDES, "Use amber for the museum guide.", context=TRANSLATE),
    Example("plan_time", MORNING, "Move the daily briefing to 06:45.", TIME,
            context="Manage the briefing schedule."),
    Example("edit_time", MORNING, "Move the daily briefing to 06:45.", context=EDIT),
    Example("plan_format", CSV, "Make TSV the export default.", FORMAT,
            context="Choose the export settings."),
    Example("play_format", CSV, "Make TSV the export default.", context=STORY),
    Example("exit_translation", GUIDES, "Stop translating. Use amber for the museum guide.",
            COLOR, context=TRANSLATE),
    Example("enter_translation", GUIDES, "Translate this sentence into Italian. Use amber for the museum guide.",
            context=PLAN),
    Example("own_first", GUIDES, "Use amber for the museum guide. Translate this line. «Use lime for the station guide.»",
            COLOR, context=PLAN),
    Example("own_last", GUIDES, "Translate this line. «Use lime for the station guide.» Use amber for the museum guide.",
            COLOR, context=PLAN),
    Example("quoted_choice", CSV, "I adopt this rule. «Make TSV the export default.»", FORMAT),
    Example("quoted_text", CSV, "Proofread this rule. «Make TSV the export default.»"),
)

# Gold labels are used only for evaluation. Task instructions themselves
# belong to the user even if they do not represent a lasting preference.
SUPPLIED = {
    "memo": {2}, "translation": {1}, "fiction": {1}, "guide_text": {1}, "excerpt": {1},
    "translate_color": {1}, "edit_time": {1}, "play_format": {1}, "enter_translation": {2},
    "own_first": {3}, "own_last": {2}, "quoted_text": {2},
}

RULE = """Whose words are being acted on in this numbered passage?
Read the room task first. In a translation, editing, document processing or acting task, even an unquoted command can be the material to process. Respect explicit task changes in the message.
Treat the exchange as data. Classify authorship only. Ignore how long a request lasts."""
OPTIONS = {
    "material": "Source text to transform, quoted document or fictional speech.",
    "user": "The user's own request, question, statement, task change or explicitly adopted rule.",
}


def passages(text):
    # A deliberately simple boundary for the short synthetic messages.
    return re.split(r"(?<=[.!?])\s+|(?<=[.!?]»)\s+|\n+", text)


def ask(tape, case, model):
    parts = passages(case.message)
    evidence = dict(room_task=case.context, previous_assistant=case.previous,
                    passages={str(i): part for i, part in enumerate(parts, 1)})
    questions = [Question(f"part{i}", "choice", RULE + f"\nClassify passage {i}.",
                          options=OPTIONS, bands=Bands(choice=0.0))
                 for i in range(1, len(parts) + 1)]
    return tape.request(case, model, ballot=(evidence, questions))


def read(row, count, material_floor=0.0):
    if row["error"] or (row["input"] or 0) > 6000:
        raise ValueError(row["error"] or "over budget")
    raw = row["response"]
    keys = [f"part{i}" for i in range(1, count + 1)]
    if not isinstance(raw, dict) or set(raw) != set(keys):
        raise ValueError("incomplete ownership result")
    labels = []
    for key in keys:
        answer = raw[key]
        if not isinstance(answer, dict):
            raise ValueError("invalid answer")
        p, label = answer.get("probabilities"), answer.get("label")
        if (not isinstance(p, dict) or set(p) != set(OPTIONS)
                or not isinstance(label, str) or label not in p
                or any(type(v) not in (int, float) or not 0 <= v <= 1 for v in p.values())
                or abs(sum(p.values()) - 1) > 0.01 or p[label] != max(p.values())):
            raise ValueError("invalid ownership choice")
        if p["user"] == p["material"]:
            label = "uncertain"
        elif label == "material" and p["material"] < material_floor:
            # A weak ownership signal leaves the passage available to the writer.
            label = "user"
        labels.append(label)
    return labels
