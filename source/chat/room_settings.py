"""Room Settings changes shared by the chat notice and assistant prompts."""

# How the room Settings panel names and orders each family. A family missing
# here still shows, after these, under its own name. `conversation` is left out:
# answering and asking back are part of every turn, not a configured tool.
TOOL_FAMILY_LABELS: dict[str, str] = {
    "memory": "Memory",
    "diary": "Diary",
    "kanban": "Kanban",
    "workspace": "Workspace files",
    "python": "Python",
    "lookup": "Lookup",
    "cron": "Reminders",
    "skill": "Skills",
}


def settings_notice(changes: dict) -> str:
    parts = ["Room settings changed."]
    for key in ("on", "off"):
        names = [TOOL_FAMILY_LABELS.get(family, family) for family in changes.get(key, [])]
        if names:
            parts.append(f"{', '.join(names)} switched {key} in this room.")
    if changes.get("persona_changed"):
        parts.append("The assistant's persona changed.")
    if changes.get("version_changed"):
        parts.append("The persona version setting changed.")
    return " ".join(parts)
