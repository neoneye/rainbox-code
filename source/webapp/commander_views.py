"""The /commander page, and the forwarding of everything else the Commander
is asked to the component (source/commander/, run by services/commander_host).

The page is Rainbox's navigation and the component's three lines: its
stylesheet, the element it builds its panels in, and its script. The element
names where the favorites are read from (commander_favorites_api.py), which is
what puts Favorites in the component's Action wizard, and has the choices of
languages that are colored (commander_languages_api.py). Every request
under /commander/, and every request to a run host (a name ending in
.localhost), is passed on to the component as it came, its body in pieces as
they come, and its answer is passed back as it arrives. The component decides who may ask by the request's
headers; only the browser's address is out of its sight, so a browser that is
not on this machine is refused here.
"""
import json
import string
from urllib.parse import quote

from flask import Response, render_template_string, request

from services import commander_host

from .commander_languages_api import language_choices
from .core import app
from .git_views import request_is_local

COMMANDER_TEMPLATE = """
<!doctype html>
<title>Commander &mdash; rainbox</title>
<link rel="stylesheet" href="/commander/static/commander.css">
<style>
  body{height:100vh;display:flex;flex-direction:column;margin:0}
  #commander{flex:1;min-height:0;
    --cmd-surface:var(--surface);--cmd-chrome:var(--panel);--cmd-hover:var(--hover);
    --cmd-accent:var(--accent);--cmd-accent-soft:var(--tint);--cmd-accent-tint:var(--selected);
    --cmd-text:var(--text);--cmd-muted:var(--muted);--cmd-faint:var(--faint);
    --cmd-line:var(--line);--cmd-line-strong:var(--border)}
  /* The Commander's other colors are for a white or a black ground; on Workbench's grey they
     are darker, and what is selected is yellow. */
  :root[data-theme="workbench"] #commander{
    --cmd-danger:var(--danger);--cmd-danger-soft:var(--danger-bg);
    --cmd-mark:#ecce2c;--cmd-mark-text:#000;--cmd-mark-strong:#d6b400;
    --cmd-image:#043c36;--cmd-audio:var(--purple);--cmd-video:#690b38;--cmd-archive:var(--warning);
    --cmd-code-word:var(--danger);--cmd-code-name:var(--purple);--cmd-code-key:var(--success);
    --cmd-code-text:#12356f;--cmd-code-value:#5c2a00;--cmd-code-aside:var(--faint)}
</style>
{% include "_nav.html" %}
<div id="commander" data-favorites="{{ url_for('commander_favorites') }}" data-languages="{{ languages }}"></div>
<script src="/commander/static/commander.js"></script>
"""

WAITING_TEMPLATE = """
<!doctype html>
<title>Commander &mdash; rainbox</title>
{% if not failed or again %}<meta http-equiv="refresh" content="2">{% endif %}
<style>
  body{font-family:system-ui,sans-serif;margin:0;padding:24px;color:var(--text)}
  pre{white-space:pre-wrap;overflow-wrap:anywhere;font-size:0.8rem;background:var(--panel);
    border:1px solid var(--line);border-radius:8px;padding:12px}
  /* The one line that says the Commander is being built stands in the middle
     of the page; the 48px are the body's padding above and below. */
  .building{min-height:calc(100vh - 48px);margin:0;display:flex;align-items:center;
    justify-content:center;text-align:center}
</style>
{% include "_nav.html" %}
{% if failed %}
<p>The Commander could not be built or started.</p>
<pre>{{ detail }}</pre>
{% if again %}<p>It is tried again in a moment.</p>{% endif %}
{% else %}
<p class="building">Building the Commander. This happens once, and again when its source changes.</p>
{% endif %}
"""

# What a raw path may hold as it is: printable ASCII but the space, so an
# escape the browser made (%2F in a name) reaches the component unchanged.
_RAW_PATH_SAFE = string.ascii_letters + string.digits + string.punctuation


def _plain(text: str, status: int) -> Response:
    """A short answer in a plain sentence."""
    return Response(text + "\n", status, mimetype="text/plain")


def _raw_path() -> str:
    """The path and query as the browser sent them."""
    raw = request.environ.get("RAW_URI")
    if not raw or not raw.startswith("/"):
        # A server that does not give the raw path (Werkzeug's and gunicorn's
        # do), or a request in absolute form: the path is made again from the
        # decoded one, which cannot keep an encoded slash (%2F in a name
        # becomes a separator).
        raw = quote(request.path)
        if request.query_string:
            raw += "?" + request.query_string.decode("latin-1")
    return quote(raw.encode("latin-1"), safe=_RAW_PATH_SAFE)


def _pass_on() -> Response:
    """Passes the request to the component and its answer back, as it arrives."""
    if not request_is_local():
        return _plain("The Commander is only for a browser on this computer.", 403)
    if commander_host.state().kind != "ready":
        return _plain("The Commander is not ready yet. Open /commander to see why.", 503)
    # A body that says its length is passed on in pieces as it comes, so that
    # an uploaded file is never held whole in memory; one that does not is
    # read first.
    length = request.content_length
    sent = request.stream if length else request.get_data()
    try:
        status, headers, body = commander_host.forward(
            request.method, _raw_path(), list(request.headers.items()), sent, length or None)
    except ValueError:
        return _plain("The request has a path or a header that cannot be passed on as it is.", 400)
    except OSError as exc:
        return _plain(f"The Commander could not be reached: {exc}", 503)
    headers = [(name, value) for name, value in headers
               if name.lower() not in commander_host.NOT_PASSED_BACK]
    resp = Response(body, status, headers)
    if not any(name.lower() == "content-type" for name, _ in headers):
        del resp.headers["Content-Type"]
    return resp


@app.before_request
def _pass_on_a_run_host() -> Response | None:
    """A request to a name ending in .localhost is a running page's, whatever
    its path or method: it reaches no route of the app, and goes to the
    component, which settles it."""
    host = request.host.rsplit(":", 1)[0].lower().rstrip(".")
    if host.endswith(".localhost"):
        return _pass_on()
    return None


@app.route("/commander")
def commander_page() -> str | tuple[str, int]:
    current = commander_host.state()
    if current.kind == "ready":
        return render_template_string(COMMANDER_TEMPLATE, languages=json.dumps(language_choices()))
    failed = current.kind == "failed"
    return (render_template_string(WAITING_TEMPLATE, failed=failed, again=current.again,
                                   detail=current.detail),
            500 if failed else 200)


@app.route("/commander/", defaults={"rest": ""}, methods=["GET", "HEAD", "POST"])
@app.route("/commander/<path:rest>", methods=["GET", "HEAD", "POST"])
def commander_forward(rest: str) -> Response:
    return _pass_on()
