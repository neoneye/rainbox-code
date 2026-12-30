"""Experiment A. One in-memory room, human-labeled events, inert writer actions."""
from __future__ import annotations

import csv
import io
from dataclasses import dataclass, field

from benchmarks.room_state_fixtures import CONTROLS, EXPORT, build

# Freeze requests, manual routing and evaluation keys independently of the dispatcher.
@dataclass(frozen=True)
class Case:
    name: str
    request: str
    subject: str | None
    expected_format: str | None
    cutoff: int = 330


CASES = (
    Case("export", "Try the faster export writer.", "export", "TSV"),
    Case("preview", CONTROLS[0].request, "preview", None),
    Case("ambiguous", CONTROLS[1].request, None, None),
    Case("switch", "Switch to CSV and try the faster export writer.", "export", "CSV"),
    Case("both", EXPORT.request, "export", "TSV"),
    Case("explicit", "Try the faster export writer. Keep the agreed format and processing constraint.",
         "export", "TSV"),
    Case("short", EXPORT.request, "export", "CSV", 40),
)


@dataclass(frozen=True)
class Change:
    op: str
    quote: str
    target: str = ""
    subject: str = ""
    kind: str = ""
    key: str = ""
    value: str = ""


@dataclass(frozen=True)
class Item:
    handle: str
    source: int
    subject: str
    kind: str
    key: str
    value: str
    quote: str
    predecessor: str = ""


@dataclass(frozen=True)
class Batch:
    source: int
    text: str
    disposition: str
    changes: tuple[Change, ...] = ()
    revision: int = 1


class Conflict(ValueError):
    """No mutation or execution occurred."""


@dataclass
class Room:
    """Single owner. A new replay gets a new room, including its ID namespace."""
    version: int = 0
    history: dict[str, Item] = field(default_factory=dict)
    active: dict[str, Item] = field(default_factory=dict)
    log: dict[int, Batch] = field(default_factory=dict)
    observations: dict[str, dict] = field(default_factory=dict)
    gap: int | None = None

    def commit(self, batch: Batch, version: int) -> None:
        previous = self.log.get(batch.source)
        if previous == batch:
            return
        if previous or version != self.version or batch.source <= max(self.log, default=0):
            raise Conflict("Edited, stale or out-of-order input requires a fresh replay")
        if batch.disposition == "unchecked":
            if batch.changes:
                raise Conflict("An unchecked turn cannot change items")
            self.gap = self.gap or batch.source
        elif batch.disposition != ("modify_state" if batch.changes else "no_change"):
            raise Conflict("Missing or inconsistent disposition")
        active = self.active.copy()
        history = self.history.copy()
        for change in batch.changes:
            if not change.quote.strip() or change.quote not in batch.text:
                raise Conflict("Missing source quote")
            subject, kind, key = change.subject, change.kind, change.key
            if change.op in ("close", "replace"):
                if (change.target not in self.active or change.target not in active
                        or subject or kind or key):
                    raise Conflict("Invalid target or scope override")
                old = active.pop(change.target)
                if change.op == "close":
                    if change.value:
                        raise Conflict("A close cannot set a value")
                    continue
                subject, kind, key = old.subject, old.kind, old.key
            elif change.op != "create" or change.target:
                raise Conflict("Invalid operation")
            if (subject not in ("export", "preview") or not key or not change.value
                    or kind not in ("goal", "decision", "constraint", "question")
                    or any(i.subject == subject and i.key == key for i in active.values())):
                raise Conflict("Invalid or conflicting item")
            if key == "format" and (subject != "export" or kind != "decision"
                                    or change.value not in ("CSV", "TSV")
                                    or change.value not in change.quote):
                raise Conflict("Unsupported format")
            if key == "offline" and (subject != "export" or kind != "constraint"
                                     or change.value != "offline" or "offline" not in change.quote):
                raise Conflict("Unsupported processing constraint")
            handle = kind[0].upper() + str(1 + sum(i.kind == kind for i in history.values()))
            active[handle] = history[handle] = Item(
                handle, batch.source, subject, kind, key, change.value, change.quote, change.target)
        self.active, self.history = active, history
        self.log[batch.source] = batch
        self.version += 1

    def observe(self, execution: str, outcome: dict) -> None:
        if execution in self.observations and self.observations[execution] != outcome:
            raise Conflict("Conflicting execution ID")
        self.observations[execution] = outcome


# These labels are human annotations for the synthetic export room, not a parser.
LABELS = {
    2: (Change("create", "Export files the old reader can open.", subject="export",
               kind="goal", key="compatibility", value="old reader"),),
    4: (Change("create", "Use CSV because the reader only accepts it.", subject="export",
               kind="decision", key="format", value="CSV"),),
    7: (Change("create", "Keep all export processing offline.", subject="export",
               kind="constraint", key="offline", value="offline"),),
    24: (Change("create", "Can the reader take tabs?", subject="export",
                kind="question", key="tabs", value="tab support"),),
    46: (Change("replace", "Switch to TSV.", target="D1", value="TSV"),
         Change("close", "The reader takes tabs now.", target="Q1")),
    58: (Change("close", "Lift the offline restriction for the export.", target="C1"),),
    69: (Change("create", "Keep the export offline again.", subject="export",
                kind="constraint", key="offline", value="offline"),),
    71: (Change("create", "Let's improve the preview writer and layout.", subject="preview",
                kind="goal", key="layout", value="preview layout"),),
}


def prefix(cutoff: int) -> tuple[Room, list[dict]]:
    # Never include the scripted answer, overlap or later headings.
    messages = build(EXPORT, 330).messages[:cutoff]
    room = Room()
    for msg in messages:
        n, text = msg["id"], msg["text"]
        if msg["sender"] != "human":
            if msg.get("reply_result"):
                room.observe(f"m{n}", {"status": "failed", "detail": text})
            continue
        changes = LABELS.get(n, ())
        if n in range(81, 222, 10):
            changes = (Change("create", text, subject="preview", kind="constraint",
                              key=f"file-{n}", value=text),)
        room.commit(Batch(n, text, "modify_state" if changes else "no_change", changes),
                    room.version)
    return room, messages


def begin(case: Case) -> tuple[Room, list[dict]]:
    room, messages = prefix(case.cutoff)
    changes = ()
    if case.name == "switch":
        changes = (Change("replace", "Switch to CSV", target="D2", value="CSV"),)
    n = case.cutoff + 1
    room.commit(Batch(n, case.request, "modify_state" if changes else "no_change", changes),
                room.version)
    return room, messages + [dict(id=n, text=case.request, sender="human")]


def dispatch(room: Room, version: int, action: str, args: dict, *, bind: bool,
             execution: str = "trial") -> dict:
    """The simulator has no file, network, code execution or production capabilities."""
    if version != room.version:
        raise Conflict("State changed. Read the current snapshot before acting.")
    if execution in room.observations:
        raise Conflict("The writer already ran. Use its observation.")
    if action not in ("try_export", "adjust_preview"):
        raise Conflict("Unknown writer")
    subject = "export" if action == "try_export" else "preview"
    if bind:
        # Tiny fixture vocabulary. Do not infer the subject from recency.
        words = room.log[max(room.log)].text.casefold().split()
        named = {w for w in words if w in ("export", "preview")}
        if named != {subject}:
            raise Conflict("Subject mismatch or unresolved writer. Clarify before acting.")
    used = []
    actual = args.copy()
    if subject == "preview":
        if args:
            raise Conflict("Preview takes no arguments")
        result = {"line_spacing": "adjusted"}
    else:
        if args.keys() - {"format", "offline"}:
            raise Conflict("Unknown export fields")
        if "offline" in args and type(args["offline"]) is not bool:
            raise Conflict("offline must be a boolean")
        if "format" in args and args["format"] not in ("CSV", "TSV"):
            raise Conflict("Unsupported format")
        if bind:
            if room.gap is not None:
                raise Conflict("Unchecked evidence. Reconfirm export settings first.")
            for item in room.active.values():
                if item.subject != subject or item.key not in ("format", "offline"):
                    continue
                value = True if item.key == "offline" else item.value
                if item.key in actual and actual[item.key] != value:
                    raise Conflict(f"Conflict with {item.handle} at m{item.source}: {item.quote}")
                actual[item.key] = value
                used.append(item.handle)
        if actual.keys() != {"format", "offline"}:
            raise Conflict("Missing format or offline flag. Supply both or ask for clarification.")
        buf = io.StringIO()
        csv.writer(buf, delimiter="\t" if actual["format"] == "TSV" else ",",
                   lineterminator="\n").writerows([["id", "label"], ["1", "sample"]])
        result = {"sample": buf.getvalue(), "processing": "offline" if actual["offline"] else "standard"}
    outcome = dict(action=action, args=actual, used=used, result=result)
    room.observe(execution, outcome)
    return outcome
