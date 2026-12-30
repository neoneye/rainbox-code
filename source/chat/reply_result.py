"""The operational result of a chat reply, independent of its text and quality."""
from typing import Literal, TypedDict


class Ok(TypedDict):
    type: Literal["Ok"]


class Err(TypedDict):
    type: Literal["Err"]
    code: str


def reply_result(error_code: str | None = None) -> Ok | Err:
    """Value of ChatMessage.meta["reply_result"]. The reply text stays in text."""
    if error_code is None:
        return {"type": "Ok"}
    return {"type": "Err", "code": error_code}


def legacy_reply_error(status: str, final_summary: str | None) -> str | None:
    """Recognize terminal failures from run records when the reply has no result.
    A manual stop shares the stopped status. Only known failure reasons count.
    """
    if status in ("failed", "killed"):
        return status
    if status == "stopped":
        return {"step limit reached": "step_limit",
                "repeated a failed action": "repeated_action"}.get(final_summary or "")
    return None
