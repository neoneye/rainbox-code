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
</style>
{% include "_nav.html" %}
<main class="pp-set-general">
  <h1>General</h1>
  <div class="pp-set-cards">
    {% for area in areas %}
    <a href="{{ url_for(area.endpoint) }}"><span class="t">{{ area.title }}</span><span class="h">{{ area.hint }}</span><span class="c" aria-hidden="true">›</span></a>
    {% endfor %}
  </div>
</main>
"""


@app.route("/settings")
def settings_page():
    return redirect(url_for(SETTINGS_AREAS[0].endpoint))


@app.route("/settings/general")
def settings_general_page() -> str:
    return render_template_string(GENERAL_TEMPLATE, areas=SETTINGS_AREAS[1:])


# The areas were once served at the top level. A bookmark or a link stored
# elsewhere (a chat message, a note) still reaches its page, ?id= and all.
_FORMER_PATHS = {
    "/profile": "profile_page",
    "/prompt": "prompt_page",
    "/bridges": "bridges_page",
    "/config": "config_page",
    "/doctor": "doctor_page",
}


def _former_path_view(endpoint: str):
    def view():
        target = url_for(endpoint)
        if request.query_string:
            target += "?" + request.query_string.decode("latin-1")
        return redirect(target)
    return view


for _path, _endpoint in _FORMER_PATHS.items():
    app.add_url_rule(_path, f"former_{_endpoint}", _former_path_view(_endpoint))
