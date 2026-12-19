"""Tests for the hosting of the Commander: the page in Rainbox's navigation, and
every request under /commander (and to a run host) passed on to the component.

They run against a stand-in HTTP server on a Unix socket, so they need neither
cargo nor the component's program. The component has its own tests, in
source/commander/tests/."""
import http.server
import shutil
import socketserver
import tempfile
import threading
from pathlib import Path

import pytest

from services import commander_host
from webapp.core import app


class _StandInHandler(http.server.BaseHTTPRequestHandler):
    """Answers like the component would, and records each request it gets."""

    def log_message(self, format, *args):   # noqa: A002 (the base class's name)
        pass

    def _record(self):
        length = int(self.headers.get("Content-Length") or 0)
        body = self.rfile.read(length) if length else b""
        self.server.seen.append({"method": self.command, "path": self.path,
                                 "headers": self.headers, "body": body})

    def _lines(self):
        """One line, then the next once the test allows it; then lines until
        the connection is closed, which the stand-in notes."""
        self.send_response(200)
        self.send_header("Content-Type", "application/x-ndjson")
        self.end_headers()
        self.wfile.write(b'{"type":"first"}\n')
        self.wfile.flush()
        self.server.go_on.wait(5)
        self.server.went_on.set()
        try:
            for _ in range(200):
                self.wfile.write(b'{"type":"waiting"}\n')
                self.wfile.flush()
                self.server.go_on.wait(0.02)
        except OSError:
            self.server.closed.set()

    def _answer(self):
        self._record()
        if self.path == "/commander/api/lines":
            return self._lines()
        body = b"from the stand-in"
        self.send_response(206)
        self.send_header("Content-Type", "text/plain; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self.send_header("X-Stand-In", "1")
        self.end_headers()
        self.wfile.write(body)

    do_GET = do_POST = do_PUT = _answer


class _StandInServer(socketserver.ThreadingMixIn, socketserver.UnixStreamServer):
    daemon_threads = True

    def get_request(self):
        request, _ = super().get_request()
        return request, ("stand-in", 0)   # BaseHTTPRequestHandler wants an address pair


@pytest.fixture
def stand_in(monkeypatch):
    """An HTTP server on a Unix socket in a short directory, in a thread; records what it is asked.
    Patches commander_host.state to return State("ready") and commander_host.socket_path to its path."""
    directory = tempfile.mkdtemp(prefix="cmd-")
    path = str(Path(directory) / "s.sock")
    server = _StandInServer(path, _StandInHandler)
    server.seen = []
    server.go_on = threading.Event()
    server.went_on = threading.Event()
    server.closed = threading.Event()
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    monkeypatch.setattr(commander_host, "state", lambda: commander_host.State("ready"))
    monkeypatch.setattr(commander_host, "socket_path", lambda: path)
    yield server
    server.go_on.set()
    server.shutdown()
    server.server_close()
    shutil.rmtree(directory, ignore_errors=True)


def test_page_is_in_the_navigation_and_names_the_component(stand_in):
    body = app.test_client().get("/commander").get_data(as_text=True)
    assert ">Commander<" in body and "pp-active" in body
    assert 'id="commander"' in body
    assert "/commander/static/commander.js" in body
    assert "/commander/static/commander.css" in body
    assert "cdn." not in body
    assert stand_in.seen == []


def test_a_repository_links_to_commander():
    js = app.test_client().get("/static/git.js").get_data(as_text=True)
    assert "gitCommanderHref(r.path)" in js and "Open in Commander" in js


def test_a_request_is_passed_on_as_it_came(stand_in):
    resp = app.test_client().get(
        "/commander/files/a%20b/c%2Fd?page=1",
        headers={"Host": "127.0.0.1:5000", "Range": "bytes=4-6",
                 "Sec-Fetch-Site": "same-origin"})
    assert resp.status_code == 206
    assert resp.headers["Content-Type"] == "text/plain; charset=utf-8"
    assert resp.headers["X-Stand-In"] == "1"
    assert resp.data == b"from the stand-in"
    [seen] = stand_in.seen
    assert seen["method"] == "GET"
    assert seen["path"] == "/commander/files/a%20b/c%2Fd?page=1"
    assert seen["headers"]["Host"] == "127.0.0.1:5000"
    assert seen["headers"]["Range"] == "bytes=4-6"
    assert seen["headers"]["Sec-Fetch-Site"] == "same-origin"
    assert seen["headers"]["Connection"] == "close"


def test_a_post_is_passed_on_with_its_body(stand_in):
    resp = app.test_client().post("/commander/api/run", json={"path": "/Users/you/p.html"})
    assert resp.status_code == 206
    [seen] = stand_in.seen
    assert seen["method"] == "POST" and seen["path"] == "/commander/api/run"
    assert seen["headers"]["Content-Type"] == "application/json"
    assert seen["body"] == b'{"path": "/Users/you/p.html"}'


def test_an_answer_in_lines_arrives_line_by_line(stand_in):
    resp = app.test_client().get("/commander/api/lines", buffered=False)
    assert resp.status_code == 200
    assert resp.headers["Content-Type"] == "application/x-ndjson"
    assert "Transfer-Encoding" not in resp.headers
    pieces = iter(resp.response)
    first = next(pieces)
    assert first == b'{"type":"first"}\n' and not stand_in.went_on.is_set()
    stand_in.go_on.set()
    assert next(pieces).startswith(b'{"type":"waiting"}')
    # The page's Stop: the browser closes the request, and the stand-in sees it closed.
    resp.close()
    assert stand_in.closed.wait(5)


def test_only_a_browser_on_this_machine_is_passed_on(stand_in):
    remote = {"REMOTE_ADDR": "192.168.1.20"}
    client = app.test_client()
    assert client.get("/commander/api/list?path=/", environ_base=remote).status_code == 403
    assert client.get("/p.html", headers={"Host": "run-abc.localhost:5000"},
                      environ_base=remote).status_code == 403
    assert stand_in.seen == []


def test_a_run_host_reaches_no_route_of_the_app(stand_in):
    client = app.test_client()
    host = {"Host": "run-abc.localhost:5000"}
    for path in ("/git", "/commander", "/static/git.js"):
        resp = client.get(path, headers=host)
        assert resp.data == b"from the stand-in", path
    resp = client.open("/git/api/folders", method="PUT", headers=host)
    assert resp.data == b"from the stand-in"
    assert [(seen["method"], seen["path"]) for seen in stand_in.seen] == [
        ("GET", "/git"), ("GET", "/commander"), ("GET", "/static/git.js"),
        ("PUT", "/git/api/folders")]
    assert all(seen["headers"]["Host"] == "run-abc.localhost:5000" for seen in stand_in.seen)


def test_while_it_builds_the_page_says_so(monkeypatch):
    monkeypatch.setattr(commander_host, "state", lambda: commander_host.State("building"))
    client = app.test_client()
    body = client.get("/commander").get_data(as_text=True)
    assert "Building the Commander" in body and 'http-equiv="refresh"' in body
    resp = client.get("/commander/api/list")
    assert resp.status_code == 503 and resp.get_data(as_text=True).strip()


def test_a_failed_build_shows_why(monkeypatch):
    detail = "error[E0308]: mismatched types\n --> src/main.rs:1:1"
    monkeypatch.setattr(commander_host, "state",
                        lambda: commander_host.State("failed", detail))
    body = app.test_client().get("/commander").get_data(as_text=True)
    assert "error[E0308]: mismatched types" in body and "src/main.rs:1:1" in body
    assert 'http-equiv="refresh"' not in body
