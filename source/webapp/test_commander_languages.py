"""The languages the Commander colors: the JSON that /settings/commander
switches them with, and what the Commander's page is told.

Every test starts with no choice made, and leaves the setting as it found it."""
import json

import pytest

import db
import webapp  # noqa: F401 — registers all views on the app
from services import commander_host
from webapp.core import app

API = "/settings/commander/api/languages"
KEY = "commander.languages"


@pytest.fixture
def client():
    app.config.update(TESTING=True)
    with app.app_context():
        before = db.get_setting(KEY)
        db.set_setting(KEY, {})
    with app.test_client() as test_client:
        yield test_client
    with app.app_context():
        db.session.rollback()
        db.set_setting(KEY, before)


def _on(client):
    return {one["id"]: one["on"] for one in client.get(API).get_json()["languages"]}


def _stored():
    with app.app_context():
        return db.get_setting(KEY)


def test_the_languages_are_those_of_the_component_as_it_has_them(client):
    listed = client.get(API).get_json()["languages"]
    by_id = {one["id"]: one for one in listed}
    assert by_id["rust"] == {"id": "rust", "name": "Rust", "files": [".rs", ".ron"], "on": True}
    assert "Cargo.lock" in by_id["toml"]["files"]
    assert by_id["swift"]["on"] is False


def test_a_choice_is_stored_only_while_it_differs_from_the_list(client):
    assert client.put(f"{API}/swift", json={"on": True}).status_code == 200
    answer = client.put(f"{API}/less", json={"on": False}).get_json()
    on = {one["id"]: one["on"] for one in answer["languages"]}
    assert on["swift"] is True and on["less"] is False and on["rust"] is True
    assert _stored() == {"swift": True, "less": False}
    client.put(f"{API}/swift", json={"on": False})
    assert _stored() == {"less": False}
    assert _on(client)["swift"] is False


def test_what_is_no_choice_is_refused_and_changes_nothing(client):
    assert client.put(f"{API}/swift", json={"on": "yes"}).status_code == 400
    assert client.put(f"{API}/swift", json={}).status_code == 400
    missing = client.put(f"{API}/klingon", json={"on": True})
    assert missing.status_code == 404
    assert missing.get_json() == {"error": "The Commander has no such language."}
    assert _stored() == {}


def test_the_setting_takes_only_ids_with_true_or_false(client):
    with app.app_context():
        for wrong in ([], {"swift": 1}, {"swift": None}):
            with pytest.raises(ValueError):
                db.set_setting(KEY, wrong)
            db.session.rollback()


def test_the_commander_page_is_told_the_choices(client, monkeypatch):
    monkeypatch.setattr(commander_host, "state", lambda: commander_host.State("ready"))
    assert 'data-languages="{}"></div>' in client.get("/commander").get_data(as_text=True)
    client.put(f"{API}/swift", json={"on": True})
    told = json.dumps({"swift": True}).replace('"', "&#34;")
    assert f'data-languages="{told}"></div>' in client.get("/commander").get_data(as_text=True)


def test_the_settings_page_has_a_place_for_the_languages(client):
    assert 'id="cs-languages"' in client.get("/settings/commander").get_data(as_text=True)
