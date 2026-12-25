"""/settings: the General page of Settings, and the way in from older paths.

The areas of Settings and the frame they share are in settings_shell.py.
/settings itself opens General, the first area.
"""

from flask import redirect, render_template_string, request, url_for

from .core import app
from .settings_shell import SETTINGS_AREAS

GENERAL_TEMPLATE = """
<!doctype html>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>General &mdash; rainbox</title>
<style>
  body{font-family:system-ui,sans-serif;margin:0}
  .pp-set-general{max-width:760px;margin:2.25rem auto;padding:0 clamp(14px,4vw,48px)}
  .pp-set-general h1{margin:0 0 1.5rem;font-size:1.85rem;letter-spacing:-.03em}
  .pp-set-cards{display:flex;flex-direction:column;border:1px solid var(--line);border-radius:12px;overflow:hidden}
  .pp-set-cards a{display:flex;align-items:center;gap:12px;padding:15px 18px;color:inherit;text-decoration:none;
                  border-top:1px solid var(--line)}
  .pp-set-cards a:first-child{border-top:none}
  .pp-set-cards a:is(:hover,:focus-visible){background:var(--tint);color:var(--accent-strong);outline-offset:-2px}
  .pp-set-cards a svg{flex:none;fill:none;stroke:var(--accent);stroke-width:1.7;stroke-linecap:round;stroke-linejoin:round}
  @media (max-width:950px){
    .pp-set-cards a{display:grid;grid-template-columns:1fr auto;gap:5px}
    .pp-set-cards a svg{display:none}
    .pp-set-cards .h{grid-column:1}
    .pp-set-cards .c{grid-column:2;grid-row:1/3}
  }
  .pp-set-cards .t{font-weight:600;min-width:9rem}
  .pp-set-cards .h{flex:1;color:var(--muted);font-size:0.92rem}
  .pp-set-cards .c{color:var(--faint)}
  .pp-set-general h2{margin:1.6rem 0 0.6rem;font-size:0.8rem;font-weight:600;color:var(--muted);
                     text-transform:uppercase;letter-spacing:0.04em}
</style>
{% include "_nav.html" %}
<main class="pp-set-general">
  <h1>General</h1>
  {% for group in groups %}
  {% if group %}<h2>{{ group }}</h2>{% endif %}
  <div class="pp-set-cards">
    {% for area in areas if area.group == group %}
    <a href="{{ url_for(area.endpoint) }}">
      {% if area.slug in settings_icons %}<svg viewBox="0 0 24 24" width="20" height="20" aria-hidden="true"><path d="{{ settings_icons[area.slug] }}"/></svg>{% endif %}
      <span class="t">{{ area.fold ~ ' › ' if area.fold }}{{ area.title }}</span><span class="h">{{ area.hint }}</span><span class="c" aria-hidden="true">›</span></a>
    {% endfor %}
  </div>
  {% endfor %}
</main>
"""


@app.route("/settings")
def settings_page():
    return redirect(url_for(SETTINGS_AREAS[0].endpoint))


@app.route("/settings/general")
def settings_general_page() -> str:
    areas = SETTINGS_AREAS[1:]
    groups = list(dict.fromkeys(a.group for a in areas))   # in the order listed
    return render_template_string(GENERAL_TEMPLATE, areas=areas, groups=groups)


APPEARANCE_TEMPLATE = """
<!doctype html>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Appearance &mdash; rainbox</title>
<link rel="stylesheet" href="{{ url_for('static', filename='settings-appearance.css') }}">
{% include "_nav.html" %}
<main class="appearance">
  <h1>Appearance</h1>
  <p>Customize how RainBox looks in this browser.</p>
  <form id="appearance-form" autocomplete="off">
    <fieldset>
      <legend>Color mode</legend>
      <div class="modes">
        {% for theme in ('day', 'night', 'workbench', 'system') %}
        <label>
          <input type="radio" name="theme" value="{{ theme }}" {% if theme == 'system' %}checked{% endif %}>
          <span class="mode">
            <svg viewBox="0 0 240 136" aria-hidden="true"><use href="{{ url_for('static', filename='landscape.svg') }}#{{ theme }}"/></svg>
            <span>{{ theme | title }}</span>
          </span>
        </label>
        {% endfor %}
      </div>
      <p>Workbench is grey, with yellow for what is marked. System follows your device’s light or dark mode.</p>
    </fieldset>
    <div class="preferences">
      <fieldset>
        <legend>Accent color</legend>
        <div class="choices">
          {% for color in ('blue', 'violet', 'rose', 'orange', 'teal') %}
          <label title="{{ color | title }}">
            <input type="radio" name="accent" value="{{ color }}" aria-label="{{ color | title }}" {% if color == 'blue' %}checked{% endif %}>
            <span class="swatch" style="background:var(--{{ color }})"></span>
          </label>
          {% endfor %}
        </div>
      </fieldset>
      <fieldset>
        <legend>Font size</legend>
        <div class="sizes">
          {% for size, name in [('small', 'Small'), ('default', 'Default'), ('large', 'Large'), ('larger', 'Larger')] %}
          <label>
            <input type="radio" name="size" value="{{ size }}" {% if size == 'default' %}checked{% endif %}>
            <span>{{ name }}</span>
          </label>
          {% endfor %}
        </div>
      </fieldset>
    </div>
    <div class="actions">
      <span id="appearance-status" role="status">Changes save automatically</span>
      <button type="button" id="appearance-restore">Restore defaults</button>
    </div>
  </form>
</main>
"""


@app.route("/settings/appearance")
def settings_appearance_page() -> str:
    return render_template_string(APPEARANCE_TEMPLATE)


# The areas were once served at the top level. A bookmark or a link stored
# elsewhere (a chat message, a note) still reaches its page, ?id= and all.
_FORMER_PATHS = {
    "/profile": "profile_page",
    "/prompt": "prompt_page",
    "/bridges": "bridges_page",
    "/config": "config_page",
    "/doctor": "doctor_page",
    "/model": "models_page",
    "/models": "models_page",
    "/modelgroup": "modelgroups_page",
    "/modelgroups": "modelgroups_page",
    "/agentmodel": "agent_models_page",
    "/agent_models": "agent_models_page",
    "/benchmark_basic": "benchmark_basic_page",
    "/benchmark_kanban": "benchmark_kanban_page",
    "/benchmark_mcp": "benchmark_mcp_page",
    "/benchmark_story": "benchmark_story_page",
    "/benchmark_editdocument": "benchmark_editdocument_page",
    "/benchmark_vision": "benchmark_vision_page",
    "/demo_tts_kokoro": "demo_tts_kokoro",
    "/demo_tts_lfm3": "demo_tts_lfm3",
    "/demo_stt_whisper": "demo_stt_whisper",
    "/demo_stt_gemma4": "demo_stt_gemma4",
    "/demo_stt_lfm3": "demo_stt_lfm3",
    "/demo_voice_echo": "demo_voice_echo",
    "/demo_tts_dotstts": "demo_tts_dotstts",
    "/demo/multimodal": "demo_multimodal",
}


def _former_path_view(endpoint: str):
    def view():
        target = url_for(endpoint)
        if request.query_string:
            target += "?" + request.query_string.decode("latin-1")
        return redirect(target)
    return view


for _path, _endpoint in _FORMER_PATHS.items():
    app.add_url_rule(_path, "former" + _path.replace("/", "_"), _former_path_view(_endpoint))
