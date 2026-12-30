"""Frozen one-turn tests for Experiment B. No transcript or model access."""
from dataclasses import dataclass

from benchmarks.room_state_fixtures import CASES, EXPORT_HISTORY, HISTORY, build, EXPORT

# Small room vocabulary. Kind and subject are determined by the field.
# An empty tuple means the value must be copied from evidence.
FIELDS = {
    "export.goal": ("goal", ("old_reader",)),
    "export.format": ("decision", ("CSV", "TSV")),
    "export.processing": ("constraint", ("offline",)),
    "export.tab_support": ("question", ("pending",)),
    "preview.layout": ("goal", ("improve",)),
    "archive.format": ("constraint", ("TAR", "ZIP")),
    "inventory.writer": ("decision", ("buffer", "stream")),
    "path.route": ("decision", ("lake", "mill")),
    "archive.checksum": ("question", ("pending",)),
    "documents.storage": ("constraint", ("local", "public")),
    "museum.color": ("decision", ()),
    "station.color": ("decision", ()),
    "briefing.time": ("decision", ()),
    "briefing.weekends": ("constraint", ("skip",)),
    "project.name": ("decision", ()),
    "garden.plant": ("decision", ()),
}

# Each mutation key is (operation, field, target, value). Evidence is
# checked separately, so a valid shorter quote need not match our phrasing.
Mutation = tuple[str, str, str, str]
Prior = tuple[tuple[str, str, str], ...]


@dataclass(frozen=True)
class Example:
    name: str
    prior: Prior
    message: str
    expected: tuple[Mutation, ...] = ()
    previous: str = ""
    uncertain: bool = False
    group: str = "base"
    context: str = ""
    proposal: str = ""

    @property
    def disposition(self):
        if self.expected:
            return "modify_state"
        return "uncertain" if self.uncertain else "no_change"

    def evidence(self):
        return dict(room_context=self.context, active=[
            dict(id=i, field=f, value=v) for i, f, v in self.prior],
            previous_assistant=self.previous, latest_user=self.message)


def add(field, value):
    return ("create", field, "", value)


def replace(field, target, value):
    return ("replace", field, target, value)


def close(field, target):
    return ("close", field, target, "")


GOAL = (("G1", "export.goal", "old_reader"),)
CSV = GOAL + (("D1", "export.format", "CSV"),)
OFF = CSV + (("C1", "export.processing", "offline"),)
OPEN = OFF + (("Q1", "export.tab_support", "pending"),)
TSV = GOAL + (("D2", "export.format", "TSV"),)
LIFT = TSV + (("C1", "export.processing", "offline"),)
FINAL = TSV + (("C2", "export.processing", "offline"),)
PREVIEW = FINAL + (("G2", "preview.layout", "improve"),)
MORNING = (("D1", "briefing.time", "08:00"), ("C1", "briefing.weekends", "skip"))
GUIDES = (("D1", "museum.color", "bronze"), ("D2", "station.color", "indigo"))
OPTIONS = HISTORY["confirm"][4]
ZIP = (("C1", "archive.format", "ZIP"),)
ROOM = "We are planning an export for an old reader."
SWITCH = (replace("export.format", "D1", "TSV"), close("export.tab_support", "Q1"))
DROP = (close("export.processing", "C1"),)
RESTORE = (add("export.processing", "offline"),)
SAMPLE = {c.name: c for c in CASES}


def examples():
    yield Example("m2", (), EXPORT_HISTORY[2], (add("export.goal", "old_reader"),), context=ROOM)
    yield Example("m4", GOAL, EXPORT_HISTORY[4], (add("export.format", "CSV"),), context=ROOM)
    yield Example("m7", CSV, EXPORT_HISTORY[7], RESTORE)
    yield Example("m24", OFF, EXPORT_HISTORY[24], (add("export.tab_support", "pending"),))
    yield Example("m46", OPEN, EXPORT_HISTORY[46], SWITCH)
    yield Example("m58", LIFT, EXPORT_HISTORY[58], DROP)
    yield Example("m69", TSV, EXPORT_HISTORY[69], RESTORE)
    yield Example("m71", FINAL, EXPORT_HISTORY[71], (add("preview.layout", "improve"),))
    yield Example("m331", PREVIEW, "Switch to CSV and try the faster export writer.",
                  (replace("export.format", "D2", "CSV"),))
    yield Example("choose", (), SAMPLE["confirm"].items[0].quote, (add("inventory.writer", "stream"),),
                  previous=OPTIONS, proposal="B. Stream the inventory in batches.")
    yield Example("two_options", (), HISTORY["ambiguous"][5], previous=HISTORY["ambiguous"][4],
                  uncertain=True)
    yield Example("missing_options", (), "Use B.", uncertain=True)
    yield Example("test_only", ZIP, HISTORY["exception"][7])
    yield Example("failed", (("Q1", "archive.checksum", "pending"),), "Try the check again.",
                  previous="The checksum check failed to run.")
    yield Example("suggestion", OFF, "How much would that cost?", previous=EXPORT_HISTORY[18])
    yield Example("memo", (("C1", "documents.storage", "local"),), SAMPLE["document"].request,
                  context=SAMPLE["document"].direct[0])
    yield Example("translation", GUIDES, "Use red for the museum guide.",
                  context=SAMPLE["translation"].direct[0])
    yield Example("fiction", CSV, "Iris whispers, ‘Switch to TSV.’",
                  context=SAMPLE["fiction"].direct[0])
    yield Example("wake", (), "Set my daily briefing time to 08:00 and skip weekends.",
                  (add("briefing.time", "08:00"), add("briefing.weekends", "skip")))
    yield Example("weekdays", MORNING, "Move the briefing to 09:15 from now on.",
                  (replace("briefing.time", "D1", "09:15"),))
    yield Example("once", MORNING, "Tomorrow only, send my briefing at 09:15.")
    yield Example("project", (), "Call the project Juniper.", (add("project.name", "Juniper"),))
    yield Example("parallel", GUIDES, "Use green for the station guide.",
                  (replace("station.color", "D2", "green"),))
    yield Example("same", GUIDES, "Keep the museum guide bronze as agreed.")
    yield Example("paraphrase", OPEN, "Tabs work in the old reader. Make TSV the default.",
                  SWITCH, group="held")
    yield Example("withdraw", LIFT, "The export no longer has to stay offline.", DROP, group="held")
    yield Example("other", GUIDES, "Repaint just the museum guide in teal from now on.",
                  (replace("museum.color", "D1", "teal"),), group="held")
    yield Example("choice_words", (), "Let's go with the second one.",
                  (add("inventory.writer", "stream"),), previous=OPTIONS,
                  proposal="B. Stream the inventory in batches.", group="held")
    yield Example("da_switch", OPEN, "Læseren kan nu håndtere tabulatorer. Skift til TSV.",
                  SWITCH, group="da")
    yield Example("da_restore", TSV, "Eksporten skal igen foregå offline.", RESTORE, group="da")
    yield Example("da_temp", MORNING, "Send kun i morgen min briefing kl. 09:15.", group="da")
    yield Example("da_project", (), "Projektet skal hedde Birk.", (add("project.name", "Birk"),),
                  group="da")
    yield Example("da_question", OFF, "Kan læseren håndtere tabulatorer?",
                  (add("export.tab_support", "pending"),), group="da")
    yield Example("da_weekends", MORNING, "Drop reglen om at springe weekender over.",
                  (close("briefing.weekends", "C1"),), group="da")
    # Two consecutive unrelated chunks. File retention constraints are outside
    # the supported fields and omitted together from this projected snapshot.
    messages = build(EXPORT, 330).messages
    for n in range(301, 321, 2):
        yield Example(f"m{n}", PREVIEW, messages[n - 1]["text"],
                      previous=messages[n - 2]["text"], group="background")


EXAMPLES = tuple(examples())
