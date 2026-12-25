"""Settings: one gear at the bottom of the sidebar, and a column that lists
every area of Settings on each of their pages, served at /settings/<slug>."""

import re

import webapp  # noqa: F401 — registers all views on the app
from webapp.core import app
from webapp.settings_shell import SETTINGS_AREAS


def _client():
    app.config.update(TESTING=True)
    return app.test_client()


def test_every_area_is_served_under_settings():
    assert [a.slug for a in SETTINGS_AREAS][0] == "general"
    with app.test_request_context():
        from flask import url_for
        for area in SETTINGS_AREAS:
            assert url_for(area.endpoint) == f"/settings/{area.slug}"


def test_settings_opens_general():
    resp = _client().get("/settings")
    assert resp.status_code == 302 and resp.headers["Location"].endswith("/settings/general")


def test_an_area_page_has_the_column_and_the_bar():
    body = _client().get("/settings/general").get_data(as_text=True)
    col = body[body.index('<nav class="pp-set-col"'):]
    col = col[:col.index("</nav>")]
    assert re.findall(r'>([^<>]+)</a>', col) == [a.title for a in SETTINGS_AREAS]
    assert col.count("pp-active") == 1 and 'href="/settings/general" class="pp-active"' in col
    head = body[body.index('<header class="pp-set-head"'):body.index("</header>")]
    assert 'href="/settings/general">Settings</a>' in head and "<span>General</span>" in head
    # General lists the other areas, each with its line.
    main = body[body.index('<main class="pp-set-general"'):]
    for area in SETTINGS_AREAS[1:]:
        assert f'href="/settings/{area.slug}"' in main and area.hint.replace("'", "&#39;") in main


def test_the_gear_is_one_item_at_the_bottom_and_lit_on_every_area():
    client = _client()
    for path in ("/settings/general", "/settings/bridges", "/settings/models/configs",
                 "/settings/benchmark/vision"):
        body = client.get(path).get_data(as_text=True)
        nav = body[body.index('<nav class="pp-nav"'):body.index("</nav>")]
        gear = re.search(r'<a [^>]*class="pp-item pp-bottom ([^"]*)"[^>]*>.*?</a>', nav).group(0)
        assert "pp-active" in gear and '<span class="pp-label">Settings</span>' in gear
        assert nav.rstrip().endswith(gear)   # last in the sidebar
        assert "pp-dd-menu" not in gear


def test_models_and_benchmark_are_groups_in_the_column():
    body = _client().get("/settings/models/groups").get_data(as_text=True)
    col = body[body.index('<nav class="pp-set-col"'):]
    col = col[:col.index("</nav>")]
    assert re.findall(r'class="pp-set-group">([^<]+)<', col)[:2] == ["Models", "Benchmark"]
    models = col[col.index(">Models<"):col.index(">Benchmark<")]
    assert re.findall(r'>([^<>]+)</a>', models) == ["Configs", "Groups", "Agent models"]
    assert 'href="/settings/models/groups" class="pp-active"' in models
    head = body[body.index('<header class="pp-set-head"'):body.index("</header>")]
    assert re.sub(r"<[^>]+>|\s+", " ", head).split() == ["Settings", "›", "Models", "›", "Groups"]
    # The sidebar has no group of its own for them any more.
    nav = body[body.index('<nav class="pp-nav"'):body.index("</nav>")]
    assert ">Models<" not in nav and ">Benchmark<" not in nav
    # General lists them under their headings.
    general = _client().get("/settings/general").get_data(as_text=True)
    assert re.findall(r"<h2>([^<]+)</h2>", general) == ["Models", "Benchmark", "Developer"]
    assert "Voice › Echo" in general


def test_developer_is_a_group_with_voice_as_a_fold():
    client = _client()
    body = client.get("/settings/developer/voice/echo").get_data(as_text=True)
    col = body[body.index('<nav class="pp-set-col"'):]
    col = col[:col.index("</nav>")]
    assert re.findall(r'class="pp-set-group">([^<]+)<', col) == ["Models", "Benchmark", "Developer"]
    dev = col[col.index(">Developer<"):]
    # The fold is open on one of its pages, with every page of it.
    fold = dev[dev.index('<details class="pp-set-fold"'):dev.index("</details>")]
    assert '<details class="pp-set-fold" open>' in fold and "<summary>Voice<svg" in fold
    assert re.findall(r'>([^<>]+)</a>', fold) == [
        "TTS kokoro", "TTS lfm3", "STT whisper", "STT gemma4", "STT lfm3", "Echo", "Clone"]
    assert 'href="/settings/developer/voice/echo" class="pp-active"' in fold
    # Multimodal follows the fold, in the group itself.
    after = dev[dev.index("</details>"):]
    assert re.findall(r'>([^<>]+)</a>', after) == ["Multimodal"]
    head = body[body.index('<header class="pp-set-head"'):body.index("</header>")]
    assert re.sub(r"<[^>]+>|\s+", " ", head).split() == [
        "Settings", "›", "Developer", "›", "Voice", "›", "Echo"]
    # Closed on a page outside it.
    other = client.get("/settings/developer/multimodal").get_data(as_text=True)
    assert '<details class="pp-set-fold" >' in other
    assert 'href="/settings/developer/multimodal" class="pp-active"' in other
    # The sidebar has no Voice or Multimodal of its own any more.
    nav = body[body.index('<nav class="pp-nav"'):body.index("</nav>")]
    assert ">Voice<" not in nav and ">Multimodal<" not in nav


def test_a_page_outside_settings_has_no_column():
    body = _client().get("/memory").get_data(as_text=True)
    assert "pp-set-col" not in body and "pp-set-head" not in body


def test_a_former_path_still_reaches_its_page_with_its_query():
    client = _client()
    for old, new in (("/profile", "/settings/profile"), ("/prompt", "/settings/prompt"),
                     ("/bridges", "/settings/bridges"), ("/config", "/settings/configuration"),
                     ("/doctor", "/settings/doctor"), ("/model", "/settings/models/configs"),
                     ("/models", "/settings/models/configs"),
                     ("/modelgroup", "/settings/models/groups"),
                     ("/agentmodel", "/settings/models/agent-models"),
                     ("/benchmark_basic", "/settings/benchmark/basic"),
                     ("/benchmark_editdocument", "/settings/benchmark/edit-document"),
                     ("/demo_voice_echo", "/settings/developer/voice/echo"),
                     ("/demo_tts_dotstts", "/settings/developer/voice/clone"),
                     ("/demo/multimodal", "/settings/developer/multimodal")):
        resp = client.get(old + "?id=abc")
        assert resp.status_code == 302 and resp.headers["Location"].endswith(new + "?id=abc")


def test_appearance_is_listed_and_offers_the_browser_preferences():
    client = _client()
    assert 'href="/settings/appearance"' in client.get("/settings/general").get_data(as_text=True)
    body = client.get("/settings/appearance").get_data(as_text=True)
    assert 'href="/settings/appearance" class="pp-active"' in body
    for name, choices in (
        ("theme", {"day", "night", "workbench", "system"}),
        ("accent", {"blue", "violet", "rose", "orange", "teal"}),
        ("size", {"small", "default", "large", "larger"}),
    ):
        assert set(re.findall(fr'type="radio" name="{name}" value="([^"]+)"', body)) == choices


def test_appearance_loads_before_navigation_and_on_the_standalone_picker():
    client = _client()
    for path in ("/settings/appearance", "/chat", "/memory", "/modelgrouppriorities"):
        body = client.get(path).get_data(as_text=True)
        for asset in ("/static/appearance.css", "rainbox.appearance"):
            assert body.count(asset) == 1
            if 'id="pp-nav"' in body:
                assert body.index(asset) < body.index('id="pp-nav"')
