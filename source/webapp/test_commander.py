"""Tests for the hosting of the Commander: the page in Rainbox's navigation, and
every request under /commander (and to a run host) passed on to the component.

They run against a stand-in HTTP server on a Unix socket, so they need neither
cargo nor the component's program. The component has its own tests, in
source/commander/tests/."""
import http.client
import io
import http.server
import shutil
import socketserver
import sys
import tempfile
import threading
import time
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


def test_an_uploaded_file_is_passed_on_in_pieces(stand_in, monkeypatch):
    sent = []
    send = commander_host._UnixConnection.send
    monkeypatch.setattr(commander_host._UnixConnection, "send",
                        lambda self, data: (sent.append(len(data)), send(self, data))[1])
    content = bytes(range(256)) * 3000   # 768,000 bytes: three pieces
    resp = app.test_client().post(
        "/commander/api/upload?directory=/Users/you&name=photo.jpg",
        data=content, content_type="application/octet-stream")
    assert resp.status_code == 206
    [seen] = stand_in.seen
    assert seen["path"] == "/commander/api/upload?directory=/Users/you&name=photo.jpg"
    assert seen["headers"]["Content-Type"] == "application/octet-stream"
    assert seen["headers"]["Content-Length"] == str(len(content))
    assert seen["body"] == content
    # The head, and then the body in pieces of at most 256 KiB.
    assert sent[1:] == [262144, 262144, 243712]


def test_a_body_that_ends_before_its_length_closes_the_connection(stand_in):
    import io
    with pytest.raises(commander_host.BodyCutShort):
        commander_host.forward("POST", "/commander/api/upload?directory=/Users/you&name=a.bin",
                               [("Content-Type", "application/octet-stream")],
                               io.BytesIO(b"only this much"), 1000)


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


def test_the_answer_has_one_server_and_one_date_header(stand_in):
    # Rainbox's own server writes both; the component's are not copied.
    from werkzeug.serving import make_server
    server = make_server("127.0.0.1", 0, app, threaded=True)
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    try:
        connection = http.client.HTTPConnection("127.0.0.1", server.port, timeout=10)
        connection.request("GET", "/commander/api/list?path=/")
        answer = connection.getresponse()
        assert answer.read() == b"from the stand-in"
        assert len(answer.headers.get_all("Server")) == 1
        assert len(answer.headers.get_all("Date")) == 1
        assert "stand-in" not in answer.headers["Server"].lower()
        connection.close()
    finally:
        server.shutdown()
        server.server_close()


def test_a_header_that_cannot_be_sent_is_a_400(stand_in):
    # Werkzeug's own client refuses such a header, so it goes into the environ.
    resp = app.test_client().get("/commander/api/list", environ_base={"HTTP_X_ODD": "a\nb"})
    assert resp.status_code == 400 and resp.get_data(as_text=True).strip()
    assert stand_in.seen == []


# --- building and starting, with the build, the start and the clock patched ---


class _FakeServer:
    """Stands in for a running `commander serve`: alive until its standard input closes."""

    def __init__(self, name):
        self.name = name
        self.stdin = self
        self.ended = False
        self.waited = threading.Event()

    def poll(self):
        return 0 if self.ended else None

    def close(self):
        self.ended = True

    def wait(self):
        self.waited.set()
        return 0


class _Host:
    """Drives commander_host with a patched build, start, clock and sources."""

    def __init__(self, monkeypatch):
        self.now = 1000.0
        self.sources = 1.0           # the newest mtime of the sources
        self.built = 0.0             # the program's mtime; older than the sources
        self.builds = 0
        self.starts = 0
        self.build_error = None
        self.start_error = None
        self.build_may_end = threading.Event()
        self.build_may_end.set()
        for name, value in (("_preparing", False), ("_build_failure", None),
                            ("_failed_sources", None), ("_start_failure", None),
                            ("_start_failed_at", 0.0), ("_quiet_failed_sources", None),
                            ("_looked_at_sources", 0.0), ("_server", None), ("_socket", None)):
            monkeypatch.setattr(commander_host, name, value)
        monkeypatch.setattr(commander_host, "_clock", lambda: self.now)
        monkeypatch.setattr(commander_host, "_newest_source", lambda: self.sources)
        monkeypatch.setattr(commander_host, "_needs_build", lambda: self.sources > self.built)
        monkeypatch.setattr(commander_host, "_build", self._build)
        monkeypatch.setattr(commander_host, "_start", self._start)

    def _build(self):
        self.builds += 1
        self.build_may_end.wait(5)
        if self.build_error is not None:
            raise self.build_error
        self.built = self.sources

    def _start(self):
        self.starts += 1
        if self.start_error is not None:
            raise self.start_error
        return _FakeServer(f"server {self.starts}"), f"/nowhere/{self.starts}.sock"

    @staticmethod
    def _idle():
        for _ in range(500):
            with commander_host._lock:
                if not commander_host._preparing:
                    return
            time.sleep(0.01)
        raise AssertionError("commander_host is still at work")

    def settled(self):
        """The state once no thread of commander_host is at work; a look at
        the sources that this asking starts is waited for too."""
        self._idle()
        current = commander_host.state()
        self._idle()
        return current


@pytest.fixture
def host(monkeypatch):
    return _Host(monkeypatch)


def test_an_unexpected_failure_of_the_build_is_shown_and_a_change_builds_again(host):
    host.build_error = KeyError("a key nobody expected")
    assert commander_host.state().kind == "building"
    failed = host.settled()
    assert failed.kind == "failed" and "a key nobody expected" in failed.detail
    assert not failed.again
    assert commander_host.state() == failed and host.builds == 1   # it stands
    host.build_error = None
    host.sources = 2.0
    assert commander_host.state().kind == "building"
    assert host.settled().kind == "ready" and host.builds == 2


def test_a_failed_start_is_tried_again_after_a_while(host):
    host.start_error = RuntimeError("the Commander did not start listening within 10 seconds")
    commander_host.state()
    failed = host.settled()
    assert failed.kind == "failed" and failed.again and "did not start" in failed.detail
    host.now += 4
    assert commander_host.state().kind == "failed" and host.starts == 1
    host.start_error = None
    host.now += 1
    assert commander_host.state().kind == "building"
    assert host.settled().kind == "ready" and host.starts == 2 and host.builds == 1
    assert commander_host.socket_path() == "/nowhere/2.sock"


def test_a_failed_start_page_refreshes_and_a_failed_build_page_does_not(monkeypatch):
    for again, refreshes in ((True, True), (False, False)):
        monkeypatch.setattr(commander_host, "state",
                            lambda: commander_host.State("failed", "a reason", again=again))
        body = app.test_client().get("/commander").get_data(as_text=True)
        assert "a reason" in body and ('http-equiv="refresh"' in body) == refreshes


def test_many_requests_at_once_start_one_build(host):
    host.build_may_end.clear()
    go = threading.Barrier(20)
    kinds = []

    def ask():
        go.wait()
        kinds.append(commander_host.state().kind)
    threads = [threading.Thread(target=ask) for _ in range(20)]
    for thread in threads:
        thread.start()
    for thread in threads:
        thread.join(5)
    assert kinds == ["building"] * 20
    host.build_may_end.set()
    assert host.settled().kind == "ready"
    assert (host.builds, host.starts) == (1, 1)


def test_a_change_of_source_while_ready_builds_once_and_swaps_the_server(host):
    commander_host.state()
    assert host.settled().kind == "ready"
    first = commander_host._server
    host.sources = 2.0
    # Sources are looked at no more than every two seconds.
    host.now += 1
    assert commander_host.state().kind == "ready"
    assert host.settled().kind == "ready" and host.builds == 1
    host.now += 2
    host.build_may_end.clear()
    assert commander_host.state().kind == "ready"
    assert commander_host.state().kind == "ready"   # the old one serves during the build
    assert commander_host.socket_path() == "/nowhere/1.sock"
    host.build_may_end.set()
    assert host.settled().kind == "ready"
    assert (host.builds, host.starts) == (2, 2)
    assert commander_host.socket_path() == "/nowhere/2.sock" and first.ended
    assert first.waited.wait(5), "the old server's exit is collected"
    host.now += 2
    host.settled()
    assert host.settled().kind == "ready" and host.builds == 2


def test_a_failed_rebuild_keeps_the_running_server(host, monkeypatch):
    said = io.StringIO()
    monkeypatch.setattr(sys, "stderr", said)
    commander_host.state()
    host.settled()
    host.sources = 2.0
    host.build_error = RuntimeError("cargo could not build the Commander:\nerror[E0308]")
    host.now += 2
    commander_host.state()
    assert host.settled().kind == "ready" and host.builds == 2
    assert commander_host.socket_path() == "/nowhere/1.sock"
    assert said.getvalue().count("\n") == 1 and "cargo could not build" in said.getvalue()
    host.now += 2
    commander_host.state()
    assert host.settled().kind == "ready" and host.builds == 2   # not again for the same sources
    host.build_error = None
    host.sources = 3.0
    host.now += 2
    commander_host.state()
    assert host.settled().kind == "ready" and host.builds == 3
    assert commander_host.socket_path() == "/nowhere/2.sock"


def test_the_server_starts_with_room_for_many_open_files():
    command = commander_host._server_command("/tmp/commander-1999/commander-1.sock")
    assert command == [
        "/bin/sh", "-c", 'ulimit -n 4096 2>/dev/null; exec "$0" "$@"',
        str(commander_host.BINARY), "serve", "--socket", "/tmp/commander-1999/commander-1.sock",
        "--base-path", "/commander", "--exit-with-parent"]
