"""The favorites of the Commander, as JSON: what /settings/commander edits, and
what the Commander's page reads when its Action wizard lists them.

The favorites are one value, the setting `commander.favorites`: a list in the
order the wizard shows it, each favorite an `id`, a `name` and an absolute
`path`. Every change reads the list, changes it and writes it back while it
holds the lock on that setting's row, so two changes at once cannot lose one.

    GET    /settings/commander/api/favorites          the list
    POST   /settings/commander/api/favorites          adds one, at the end
    PUT    /settings/commander/api/favorites/<id>     its name and its path
    DELETE /settings/commander/api/favorites/<id>     takes it off the list
    PUT    /settings/commander/api/favorites/order    the same favorites in another order
    GET    /settings/commander/api/system-favorites   those of the desktop's file manager
    POST   /settings/commander/api/favorites/import   adds those of them that are chosen

A path is not looked up on the disk: a favorite may be on a disk that is not
connected now, and the Commander says what is wrong with a path when it goes
there. No two favorites have the same path. Removing a favorite changes
nothing on the disk.

An answer that carries the list carries all of it, so the page shows what is
stored after every change. A refusal is `{"error": ...}` in a sentence.
"""
import os
from collections.abc import Callable
from uuid import uuid4

from flask import Response, jsonify, request, url_for

import db
import system_favorites

from .core import app
from .git_views import request_is_local

KEY = "commander.favorites"
# The longest path the Commander takes, in bytes.
_MAX_PATH_BYTES = 4096
_MAX_NAME_CHARS = 200


class Refused(Exception):
    """A request that is not done, with the sentence that says why."""

    def __init__(self, message: str, status: int = 400) -> None:
        super().__init__(message)
        self.status = status


def stored_favorites() -> list[dict]:
    """The favorites as they are stored, in their order."""
    stored = db.get_setting(KEY)
    return list(stored) if isinstance(stored, list) else []


def _change(change: Callable[[list[dict]], None]) -> list[dict]:
    """Applies `change` to the list while the setting's row is locked, stores
    the list and returns it. A change that refuses leaves it as it was."""
    try:
        db.lock_setting_row(KEY)
        favorites = stored_favorites()
        change(favorites)
        db.stage_setting(KEY, favorites)
        db.session.commit()
    except Exception:
        db.session.rollback()
        raise
    return favorites


def _path_of(raw: object) -> str:
    """The path a request gives, as it is stored: absolute, with `~` as the
    home directory of the user the app runs as, and without `.`, `..`, doubled
    or trailing slashes."""
    if not isinstance(raw, str) or raw.strip() == "":
        raise Refused("A favorite needs a path.")
    path = os.path.expanduser(raw.strip())
    if not path.startswith("/"):
        raise Refused("The path of a favorite starts at the root, with /, or at home, with ~.")
    if "\0" in path or len(path.encode("utf-8")) > _MAX_PATH_BYTES:
        raise Refused("The path is not one the Commander can go to.")
    path = os.path.normpath(path)
    return "/" + path.lstrip("/")   # normpath keeps two slashes at the start


def _name_of(raw: object, path: str) -> str:
    """The name a request gives, or the last name of the path when it gives none."""
    if raw is None or (isinstance(raw, str) and raw.strip() == ""):
        return system_favorites.name_of(path)
    if not isinstance(raw, str):
        raise Refused("The name of a favorite is a text.")
    name = " ".join(raw.split())
    if len(name) > _MAX_NAME_CHARS:
        raise Refused(f"The name of a favorite is at most {_MAX_NAME_CHARS} characters.")
    return name


def _refuse_a_path_twice(favorites: list[dict], path: str, but: str | None = None) -> None:
    for favorite in favorites:
        if favorite["path"] == path and favorite["id"] != but:
            raise Refused(f"{path} is already a favorite, as {favorite['name']}.", 409)


def _at(favorites: list[dict], favorite_id: str) -> int:
    for index, favorite in enumerate(favorites):
        if favorite["id"] == favorite_id:
            return index
    raise Refused("There is no such favorite. It may have been removed in another tab.", 404)


def _body() -> dict:
    data = request.get_json(silent=True)
    if not isinstance(data, dict):
        raise Refused("The request needs a JSON object as its body.")
    return data


def _answer(favorites: list[dict], status: int = 200, **more: object) -> tuple[Response, int]:
    resp = jsonify({"favorites": favorites, "settings": url_for("commander_settings_page"), **more})
    # The Commander reads the list each time its wizard shows it.
    resp.headers["Cache-Control"] = "no-store"
    return resp, status


@app.errorhandler(Refused)
def _refused(exc: Refused) -> tuple[Response, int]:
    return jsonify({"error": str(exc)}), exc.status


@app.route("/settings/commander/api/favorites", methods=["GET", "POST"])
def commander_favorites() -> tuple[Response, int]:
    if request.method == "GET":
        return _answer(stored_favorites())
    data = _body()
    path = _path_of(data.get("path"))
    name = _name_of(data.get("name"), path)

    def add(favorites: list[dict]) -> None:
        _refuse_a_path_twice(favorites, path)
        favorites.append({"id": uuid4().hex, "name": name, "path": path})
    return _answer(_change(add), 201)


@app.route("/settings/commander/api/favorites/order", methods=["PUT"])
def commander_favorites_order() -> tuple[Response, int]:
    ids = _body().get("ids")
    if not isinstance(ids, list) or not all(isinstance(one, str) for one in ids):
        raise Refused("The order is a list of the ids of the favorites.")

    def reorder(favorites: list[dict]) -> None:
        by_id = {favorite["id"]: favorite for favorite in favorites}
        # The order names every favorite once and nothing else: it can neither
        # add one nor take one off the list.
        if len(ids) != len(by_id) or set(ids) != set(by_id):
            raise Refused("The favorites have changed since this page read them. Reload the page.", 409)
        favorites[:] = [by_id[one] for one in ids]
    return _answer(_change(reorder))


@app.route("/settings/commander/api/favorites/<favorite_id>", methods=["PUT", "DELETE"])
def commander_favorite(favorite_id: str) -> tuple[Response, int]:
    if request.method == "DELETE":
        def remove(favorites: list[dict]) -> None:
            del favorites[_at(favorites, favorite_id)]
        return _answer(_change(remove))
    data = _body()
    path = _path_of(data.get("path"))
    name = _name_of(data.get("name"), path)

    def update(favorites: list[dict]) -> None:
        index = _at(favorites, favorite_id)
        _refuse_a_path_twice(favorites, path, but=favorite_id)
        favorites[index] = {"id": favorite_id, "name": name, "path": path}
    return _answer(_change(update))


@app.route("/settings/commander/api/system-favorites")
def commander_system_favorites() -> tuple[Response, int]:
    """The favorites of the desktop's file manager, each with whether it is a
    favorite of the Commander already (`kept`). They are those of the machine
    the app runs on, so only a browser on that machine is told them."""
    if not request_is_local():
        raise Refused("The favorites of the file manager are only told to a browser on this computer.", 403)
    found = system_favorites.read()
    kept = {favorite["path"] for favorite in stored_favorites()}
    items = [{"name": one.name, "path": one.path, "kept": one.path in kept} for one in found.favorites]
    resp = jsonify({"source": found.source, "items": items, "error": found.error})
    resp.headers["Cache-Control"] = "no-store"
    return resp, 200


@app.route("/settings/commander/api/favorites/import", methods=["POST"])
def commander_favorites_import() -> tuple[Response, int]:
    """Adds the given favorites at the end of the list, in their order. One
    whose path is a favorite already is passed over; `added` counts the rest."""
    items = _body().get("items")
    if not isinstance(items, list) or not all(isinstance(item, dict) for item in items):
        raise Refused("The favorites to import are a list of objects with a name and a path.")
    wanted = []
    for item in items:
        path = _path_of(item.get("path"))
        wanted.append({"name": _name_of(item.get("name"), path), "path": path})
    added = 0

    def add_all(favorites: list[dict]) -> None:
        nonlocal added
        kept = {favorite["path"] for favorite in favorites}
        for one in wanted:
            if one["path"] in kept:
                continue
            kept.add(one["path"])
            favorites.append({"id": uuid4().hex, **one})
            added += 1
    return _answer(_change(add_all), added=added)
