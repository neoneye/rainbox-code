"""The languages that the Commander's inspector colors, as JSON: what
/settings/commander switches on and off, and what the Commander's page is told
when it is served.

Which languages there are is said by the component, in
source/commander/web/languages.json: each has an `id`, a `name`, the `endings`
and whole `names` of its files, and `on`, whether it is colored when nobody has
said anything. The setting `commander.languages` holds only the choices that
differ from that, {"swift": true, "less": false}, so a language that is added
to the list later is on or off as the list says.

    GET /settings/commander/api/languages        every language, with `on` as chosen
    PUT /settings/commander/api/languages/<id>   {"on": true} or {"on": false}
"""
import json
from pathlib import Path

from flask import Response, jsonify

import db

from .commander_favorites_api import Refused, _body
from .core import app

KEY = "commander.languages"
_LIST = Path(__file__).resolve().parent.parent / "commander" / "web" / "languages.json"


def _shipped() -> list[dict]:
    """The languages as the component has them."""
    return json.loads(_LIST.read_text(encoding="utf-8"))


def language_choices() -> dict[str, bool]:
    """The choices that differ from the component's list."""
    stored = db.get_setting(KEY)
    return dict(stored) if isinstance(stored, dict) else {}


def languages() -> list[dict]:
    """Every language in the order of the list, each `on` or not as chosen."""
    choices = language_choices()
    return [{"id": one["id"], "name": one["name"],
             "files": ["." + ending for ending in one["endings"]] + one["names"],
             "on": choices.get(one["id"], one["on"])} for one in _shipped()]


def _answer() -> tuple[Response, int]:
    resp = jsonify({"languages": languages()})
    resp.headers["Cache-Control"] = "no-store"
    return resp, 200


@app.route("/settings/commander/api/languages")
def commander_languages() -> tuple[Response, int]:
    return _answer()


@app.route("/settings/commander/api/languages/<language_id>", methods=["PUT"])
def commander_language(language_id: str) -> tuple[Response, int]:
    on = _body().get("on")
    if not isinstance(on, bool):
        raise Refused("A language is switched on with true and off with false.")
    shipped = next((one["on"] for one in _shipped() if one["id"] == language_id), None)
    if shipped is None:
        raise Refused("The Commander has no such language.", 404)
    try:
        # The lock keeps two changes at once from losing one of them.
        db.lock_setting_row(KEY)
        choices = language_choices()
        choices.pop(language_id, None)
        if on != shipped:
            choices[language_id] = on
        db.stage_setting(KEY, choices)
        db.session.commit()
    except Exception:
        db.session.rollback()
        raise
    return _answer()
