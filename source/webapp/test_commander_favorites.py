"""The favorites of the Commander: the JSON that /settings/commander edits, the
page itself, and the address the Commander's page is given to read them from.

The list is one app setting; every test starts from an empty list and leaves
the setting as it found it."""
import pytest

import db
import system_favorites
import webapp  # noqa: F401 — registers all views on the app
from services import commander_host
from webapp.core import app

API = "/settings/commander/api"
KEY = "commander.favorites"


@pytest.fixture
def client():
    app.config.update(TESTING=True)
    with app.app_context():
        before = db.get_setting(KEY)
        db.set_setting(KEY, [])
    with app.test_client() as test_client:
        yield test_client
    with app.app_context():
        db.session.rollback()
        db.set_setting(KEY, before)


def _add(client, path, name=None):
    body = {"path": path} if name is None else {"path": path, "name": name}
    return client.post(f"{API}/favorites", json=body)


def _listed(client):
    return [(one["name"], one["path"]) for one in client.get(f"{API}/favorites").get_json()["favorites"]]


def _ids(client):
    return [one["id"] for one in client.get(f"{API}/favorites").get_json()["favorites"]]


def test_a_favorite_is_added_at_the_end_and_named_after_its_directory(client):
    assert _listed(client) == []
    first = _add(client, "/srv/projects/1999")
    assert first.status_code == 201
    assert _add(client, "/srv/music", "Tunes").status_code == 201
    assert _listed(client) == [("1999", "/srv/projects/1999"), ("Tunes", "/srv/music")]
    # Every answer carries the whole list, and where the favorites are edited.
    answer = first.get_json()
    assert [one["path"] for one in answer["favorites"]] == ["/srv/projects/1999"]
    assert answer["settings"] == "/settings/commander"
    assert len(set(_ids(client))) == 2


def test_a_path_is_stored_absolute_and_tidy(client, monkeypatch):
    monkeypatch.setenv("HOME", "/home/alice")
    assert _add(client, "  ~/Documents/  ").status_code == 201
    assert _add(client, "/srv//a/./b/../c/").status_code == 201
    assert _add(client, "/").status_code == 201
    assert _listed(client) == [("Documents", "/home/alice/Documents"), ("c", "/srv/a/c"), ("/", "/")]


def test_what_cannot_be_a_favorite_is_refused_in_a_sentence(client):
    for body in ({}, {"path": ""}, {"path": "   "}, {"path": 7}, {"path": "relative/dir"},
                 {"path": "/a\0b"}, {"path": "/" + "x" * 5000}, {"path": "/srv/a", "name": 7},
                 {"path": "/srv/a", "name": "n" * 201}):
        refused = client.post(f"{API}/favorites", json=body)
        assert refused.status_code == 400 and refused.get_json()["error"]
    assert client.post(f"{API}/favorites", data="not json").status_code == 400
    assert _listed(client) == []


def test_no_two_favorites_have_the_same_path(client):
    assert _add(client, "/srv/music", "Tunes").status_code == 201
    again = _add(client, "/srv/music/", "Music")
    assert again.status_code == 409 and "Tunes" in again.get_json()["error"]
    assert _add(client, "/srv/films").status_code == 201
    films = _ids(client)[1]
    moved = client.put(f"{API}/favorites/{films}", json={"name": "films", "path": "/srv/music"})
    assert moved.status_code == 409
    assert _listed(client) == [("Tunes", "/srv/music"), ("films", "/srv/films")]


def test_a_favorite_gets_another_name_or_another_path(client):
    _add(client, "/srv/music")
    _add(client, "/srv/films")
    music = _ids(client)[0]
    renamed = client.put(f"{API}/favorites/{music}", json={"name": "  Tunes   of 1999 ", "path": "/srv/music"})
    assert renamed.status_code == 200
    assert _listed(client)[0] == ("Tunes of 1999", "/srv/music")
    pointed = client.put(f"{API}/favorites/{music}", json={"name": "Tunes of 1999", "path": "/mnt/disk/music"})
    assert pointed.status_code == 200
    assert _listed(client) == [("Tunes of 1999", "/mnt/disk/music"), ("films", "/srv/films")]
    assert _ids(client)[0] == music   # the same favorite, in the same place
    # A name that is left empty is the directory's own.
    client.put(f"{API}/favorites/{music}", json={"name": "", "path": "/mnt/disk/music"})
    assert _listed(client)[0] == ("music", "/mnt/disk/music")
    missing = client.put(f"{API}/favorites/nobody", json={"name": "x", "path": "/x"})
    assert missing.status_code == 404 and missing.get_json()["error"]


def test_a_favorite_is_removed_and_the_others_stay(client):
    for path in ("/srv/a", "/srv/b", "/srv/c"):
        _add(client, path)
    second = _ids(client)[1]
    removed = client.delete(f"{API}/favorites/{second}")
    assert removed.status_code == 200
    assert [one["path"] for one in removed.get_json()["favorites"]] == ["/srv/a", "/srv/c"]
    assert client.delete(f"{API}/favorites/{second}").status_code == 404
    assert _listed(client) == [("a", "/srv/a"), ("c", "/srv/c")]


def test_an_order_is_the_same_favorites_in_another_order(client):
    for path in ("/srv/a", "/srv/b", "/srv/c"):
        _add(client, path)
    a, b, c = _ids(client)
    assert client.put(f"{API}/favorites/order", json={"ids": [c, a, b]}).status_code == 200
    assert [path for _, path in _listed(client)] == ["/srv/c", "/srv/a", "/srv/b"]
    # An order can neither take a favorite off the list nor add one, nor name one twice.
    for ids in ([c, a], [c, a, b, "another"], [c, a, a], "cab", [1, 2, 3]):
        refused = client.put(f"{API}/favorites/order", json={"ids": ids})
        assert refused.status_code in (400, 409) and refused.get_json()["error"]
    assert [path for _, path in _listed(client)] == ["/srv/c", "/srv/a", "/srv/b"]


def test_the_favorites_of_the_file_manager_say_which_are_kept_already(client, monkeypatch):
    _add(client, "/home/alice/Documents")
    monkeypatch.setattr(system_favorites, "read", lambda: system_favorites.Result("Finder", (
        system_favorites.SystemFavorite("Documents", "/home/alice/Documents"),
        system_favorites.SystemFavorite("Work of 1999", "/home/alice/work/1999"))))
    answer = client.get(f"{API}/system-favorites").get_json()
    assert answer == {"source": "Finder", "error": None, "items": [
        {"name": "Documents", "path": "/home/alice/Documents", "kept": True},
        {"name": "Work of 1999", "path": "/home/alice/work/1999", "kept": False}]}
    # They are those of the machine the app runs on: a browser elsewhere is not told them.
    remote = client.get(f"{API}/system-favorites", environ_base={"REMOTE_ADDR": "10.0.0.7"})
    assert remote.status_code == 403 and remote.get_json()["error"]
    # A reading that failed is passed on in its sentence.
    monkeypatch.setattr(system_favorites, "read",
                        lambda: system_favorites.Result("Finder", (), "It could not be read."))
    assert client.get(f"{API}/system-favorites").get_json() == {
        "source": "Finder", "items": [], "error": "It could not be read."}


def test_an_import_adds_what_is_new_at_the_end_and_counts_it(client):
    _add(client, "/home/alice/Documents", "Papers")
    imported = client.post(f"{API}/favorites/import", json={"items": [
        {"name": "Documents", "path": "/home/alice/Documents"},     # a favorite already: passed over
        {"name": "Work of 1999", "path": "/home/alice/work/1999"},
        {"name": "", "path": "/home/alice/music"},
        {"name": "Work again", "path": "/home/alice/work/1999/"}]})  # the same path twice
    assert imported.status_code == 200 and imported.get_json()["added"] == 2
    assert _listed(client) == [("Papers", "/home/alice/Documents"),
                               ("Work of 1999", "/home/alice/work/1999"),
                               ("music", "/home/alice/music")]
    # One that cannot be a favorite refuses the whole import.
    refused = client.post(f"{API}/favorites/import", json={"items": [
        {"name": "Fine", "path": "/srv/fine"}, {"name": "Not", "path": "relative"}]})
    assert refused.status_code == 400
    assert client.post(f"{API}/favorites/import", json={"items": "all"}).status_code == 400
    assert len(_listed(client)) == 3


def test_the_stored_list_is_checked_whoever_writes_it(client):
    with app.app_context():
        for wrong in ("no list", [{"id": "a", "name": "A"}], [{"id": "a", "name": "A", "path": "relative"}],
                      [{"id": "a", "name": "", "path": "/a"}],
                      [{"id": "a", "name": "A", "path": "/a"}, {"id": "a", "name": "B", "path": "/b"}],
                      [{"id": "a", "name": "A", "path": "/a", "more": 1}]):
            with pytest.raises(ValueError):
                db.set_setting(KEY, wrong)
            db.session.rollback()
        # It has a page of its own, so the Configuration page does not list it.
        assert KEY not in [one["key"] for one in db.all_settings()]


def test_the_settings_page_is_an_area_of_settings(client):
    body = client.get("/settings/commander").get_data(as_text=True)
    assert "<h1>Commander</h1>" in body and 'id="cs-list"' in body
    assert "/static/commander-settings.js?v=" in body
    assert 'href="/settings/commander" class="pp-active"' in body   # in the column of Settings
    script = client.get("/static/commander-settings.js")
    assert script.status_code == 200 and b"/settings/commander/api" in script.data


def test_the_import_button_is_there_where_the_file_manager_can_be_read(client, monkeypatch):
    monkeypatch.setattr(system_favorites, "source", lambda: "Finder")
    assert '<button type="button" class="cs-btn" id="cs-import">Import from Finder</button>' in (
        client.get("/settings/commander").get_data(as_text=True))
    monkeypatch.setattr(system_favorites, "source", lambda: None)
    assert 'id="cs-import"' not in client.get("/settings/commander").get_data(as_text=True)


def test_the_commander_page_is_told_where_the_favorites_are(client, monkeypatch):
    monkeypatch.setattr(commander_host, "state", lambda: commander_host.State("ready"))
    body = client.get("/commander").get_data(as_text=True)
    assert '<div id="commander" data-favorites="/settings/commander/api/favorites"></div>' in body
    # What it reads there is not kept by the browser: the wizard asks each time it lists them.
    assert client.get(f"{API}/favorites").headers["Cache-Control"] == "no-store"
