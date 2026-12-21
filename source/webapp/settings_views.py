"""/settings: the General page of Settings, and the way in from older paths.

The areas of Settings and the frame they share are in settings_shell.py.
/settings itself opens General, the first area.
"""

from flask import redirect, render_template_string, request, url_for

from .core import app
from .settings_shell import SETTINGS_AREAS

GENERAL_TEMPLATE = """
<!doctype html>
<title>General &mdash; rainbox</title>
<style>
  body{font-family:system-ui,sans-serif;margin:0}
  .pp-set-general{max-width:720px;margin:1.5rem auto;padding:0 1.5rem}
  .pp-set-general h1{margin:0 0 1rem}
  .pp-set-cards{display:flex;flex-direction:column;border:1px solid #e5e7eb;border-radius:12px;overflow:hidden}
  .pp-set-cards a{display:flex;align-items:center;gap:12px;padding:12px 16px;color:inherit;text-decoration:none;
                  border-top:1px solid #e5e7eb}
  .pp-set-cards a:first-child{border-top:none}
  .pp-set-cards a:hover{background:#f8fafc}
  .pp-set-cards .t{font-weight:600;min-width:9rem}
  .pp-set-cards .h{flex:1;color:#6b7280;font-size:0.92rem}
  .pp-set-cards .c{color:#9ca3af}
  .pp-set-general h2{margin:1.6rem 0 0.6rem;font-size:0.8rem;font-weight:600;color:#6b7280;
                     text-transform:uppercase;letter-spacing:0.04em}
</style>
{% include "_nav.html" %}
<main class="pp-set-general">
  <h1>General</h1>
  {% for group in groups %}
  {% if group %}<h2>{{ group }}</h2>{% endif %}
  <div class="pp-set-cards">
    {% for area in areas if area.group == group %}
    <a href="{{ url_for(area.endpoint) }}"><span class="t">{{ area.fold ~ ' › ' if area.fold }}{{ area.title }}</span><span class="h">{{ area.hint }}</span><span class="c" aria-hidden="true">›</span></a>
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
