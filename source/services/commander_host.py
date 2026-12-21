"""Rainbox as the host of the Commander, the component in source/commander/.

One `commander serve` per web app process, on a Unix socket in a private
temporary directory, with `--base-path /commander` and `--exit-with-parent`.
The program is built with cargo when it is missing or older than its source.
All of it happens in a thread: `state()` never waits.

- A server that has ended is started again.
- While a server runs, its sources are looked at every few seconds. When one
  has changed, the program is built again while the running server keeps
  serving; then the new one starts and the old one is told to end.
- A build that fails stands until a source changes. A start that fails is
  tried again a few seconds later.

`forward` passes one request to the server as it came and gives back its
answer as it arrives. The server's standard input is a pipe that stays open
for the life of this process and is never written to; when this process ends,
the pipe closes and the server ends too, with every worker it started.
"""
import atexit
import http.client
import itertools
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
from collections.abc import Iterator
from dataclasses import dataclass
from pathlib import Path
from typing import IO

CRATE = Path(__file__).resolve().parent.parent / "commander"
BINARY = CRATE / "target" / "release" / "commander"
BASE_PATH = "/commander"

# How long the server may take to make its socket after it is started.
_START_WITHIN = 10.0
# How long after a failed start the next `state()` tries again.
_START_AGAIN_AFTER = 5.0
# How often a running server's sources are looked at for a change.
_LOOK_AT_SOURCES_EVERY = 2.0
# How long a connection to the server may stay silent. The server says
# something every quarter of a second while a worker is busy, and gives up on
# a silent worker well within this.
_SILENT_FOR = 60.0
# The most bytes of a request's body that are read and sent on in one piece.
_PIECE_OF_A_BODY = 256 * 1024
# The end of cargo's output that a failed build shows.
_BUILD_OUTPUT_TAIL = 2000
# Headers that belong to one connection, not to the request or the answer.
HOP_BY_HOP = frozenset({"connection", "keep-alive", "transfer-encoding"})
# Request headers that are not passed on: those of the connection to Rainbox,
# and the length, which is the body's as it is sent.
_NOT_PASSED_ON = HOP_BY_HOP | {"upgrade", "te", "trailer", "proxy-authorization", "expect",
                               "content-length"}
# Answer headers that are not passed back: Rainbox's own server writes its own.
NOT_PASSED_BACK = HOP_BY_HOP | {"server", "date"}


@dataclass(frozen=True)
class State:
    """Whether the Commander can take requests: "ready", "building" (also while
    the server starts) or "failed", with the reason in `detail`. `again` is
    true for a failure that is tried again by itself (a start that failed)."""
    kind: str
    detail: str = ""
    again: bool = False


_lock = threading.Lock()
_clock = time.monotonic
_preparing = False                        # a thread builds or starts a server
_build_failure: str | None = None         # why the last build failed
_failed_sources: float | None = None      # the sources' newest mtime at that failure
_start_failure: str | None = None         # why the last start failed
_start_failed_at = 0.0                    # when, by `_clock`
_quiet_failed_sources: float | None = None  # the same, for a rebuild while serving
_looked_at_sources = 0.0                  # when a running server's sources were last looked at
_server: subprocess.Popen | None = None
_socket: str | None = None                # where `_server` listens, once it does
_directory: str | None = None             # the private directory of the sockets
_socket_numbers = itertools.count(1)


def _sources() -> list[Path]:
    """Every file the program is built from."""
    files = [CRATE / "Cargo.toml", CRATE / "Cargo.lock"]
    for folder in (CRATE / "src", CRATE / "web"):
        files.extend(path for path in folder.rglob("*") if path.is_file())
    return files


def _newest_source() -> float:
    """The latest mtime among the sources; 0 when none can be read."""
    newest = 0.0
    for path in _sources():
        try:
            newest = max(newest, path.stat().st_mtime)
        except OSError:
            pass
    return newest


def _needs_build() -> bool:
    """Whether the program is missing or older than one of its sources."""
    try:
        built = BINARY.stat().st_mtime
    except OSError:
        return True
    return _newest_source() > built


def _build() -> None:
    """Builds the program with cargo; raises RuntimeError with the end of
    cargo's output when it cannot."""
    cargo = shutil.which("cargo") or os.path.expanduser("~/.cargo/bin/cargo")
    if not os.path.exists(cargo):
        raise RuntimeError("the Commander has to be built, and Rust's cargo is not installed")
    # SDKROOT can name another SDK than the linker in use understands.
    env = {name: value for name, value in os.environ.items() if name != "SDKROOT"}
    with tempfile.TemporaryFile() as log:
        result = subprocess.run([cargo, "build", "--release", "--locked"], cwd=CRATE, env=env,
                                stdin=subprocess.DEVNULL, stdout=log, stderr=log)
        if result.returncode:
            log.seek(0)
            tail = log.read().decode(errors="replace").strip()[-_BUILD_OUTPUT_TAIL:]
            raise RuntimeError(f"cargo could not build the Commander:\n{tail}")
    os.utime(BINARY)   # also when cargo found nothing to change


def _server_command(path: str) -> list[str]:
    """The command line of a server on the socket `path`. It goes through
    /bin/sh to raise the limit of open files first: a server holds a few for
    each request and each worker, and a process started by launchd may have
    only 256. The shell does it, not a `preexec_fn`, because the web app runs
    threads, and Python code between fork and exec is not safe then. `exec`
    replaces the shell, so the process is the server's own."""
    return ["/bin/sh", "-c", 'ulimit -n 4096 2>/dev/null; exec "$0" "$@"', str(BINARY),
            "serve", "--socket", path, "--base-path", BASE_PATH, "--exit-with-parent"]


def _start() -> tuple[subprocess.Popen, str]:
    """Starts a server and waits until its socket is there; raises
    RuntimeError when it ends or does not make its socket in time. Each server
    has a socket of its own: one that is told to end removes its socket file."""
    global _directory
    if _directory is None:
        _directory = tempfile.mkdtemp(prefix="commander-")   # only this user may enter it
        atexit.register(shutil.rmtree, _directory, ignore_errors=True)
    path = os.path.join(_directory, f"commander-{next(_socket_numbers)}.sock")
    server = subprocess.Popen(_server_command(path), stdin=subprocess.PIPE,
                              stdout=subprocess.DEVNULL)
    deadline = time.monotonic() + _START_WITHIN
    while not os.path.exists(path):
        if server.poll() is not None:
            server.stdin.close()
            raise RuntimeError(f"the Commander ended as it started, with exit status "
                               f"{server.returncode}")
        if time.monotonic() > deadline:
            server.kill()
            server.wait()
            server.stdin.close()
            raise RuntimeError("the Commander did not start listening within "
                               f"{_START_WITHIN:.0f} seconds")
        time.sleep(0.05)
    return server, path


def _prepare() -> None:
    """Builds the program if it needs it, and starts a server. Whatever goes
    wrong is kept as the failure that `state()` shows."""
    global _preparing, _build_failure, _failed_sources, _start_failure, _start_failed_at
    global _server, _socket, _looked_at_sources
    try:
        try:
            if _needs_build():
                _build()
        except Exception as exc:   # noqa: BLE001 (any failure is shown, none is lost)
            with _lock:
                _build_failure, _failed_sources = str(exc) or repr(exc), _newest_source()
            return
        try:
            server, path = _start()
        except Exception as exc:   # noqa: BLE001
            with _lock:
                _start_failure, _start_failed_at = str(exc) or repr(exc), _clock()
            return
        with _lock:
            _server, _socket, _looked_at_sources = server, path, _clock()
            _build_failure = _failed_sources = _start_failure = None
    finally:
        with _lock:
            _preparing = False


def _renew() -> None:
    """While a server runs: when a source has changed, builds the program
    again and puts a new server in the place of the old one, which is told to
    end. A failure is said on standard error, and the old server keeps
    serving; the next change of a source tries again."""
    global _preparing, _quiet_failed_sources, _server, _socket
    try:
        newest = _newest_source()
        if newest == _quiet_failed_sources or not _needs_build():
            return
        try:
            _build()
            server, path = _start()
        except Exception as exc:   # noqa: BLE001
            with _lock:
                _quiet_failed_sources = newest
            first_line = (str(exc) or repr(exc)).splitlines()[0]
            print(f"commander_host: the running Commander stays, its rebuild failed: "
                  f"{first_line}", file=sys.stderr)
            return
        with _lock:
            old, _server, _socket = _server, server, path
        if old is not None:
            old.stdin.close()   # it ends by itself, and takes its workers with it
            # Its exit is collected, so it does not stay behind as a zombie.
            threading.Thread(target=old.wait, name="commander-host-wait", daemon=True).start()
    finally:
        with _lock:
            _preparing = False


def _in_a_thread(work) -> None:
    """Starts `work` in a thread; the caller holds `_lock` and has set `_preparing`."""
    threading.Thread(target=work, name="commander-host", daemon=True).start()


def state() -> State:
    """Whether the Commander is ready. Never blocks: what has to be done (a
    build, a start, a look at the sources of a running server) is done in a
    thread, one at a time."""
    global _preparing, _server, _socket, _looked_at_sources
    with _lock:
        now = _clock()
        if _server is not None:
            if _server.poll() is None:
                if not _preparing and now - _looked_at_sources >= _LOOK_AT_SOURCES_EVERY:
                    _looked_at_sources = now
                    _preparing = True
                    _in_a_thread(_renew)
                return State("ready")
            _server.stdin.close()
            _server, _socket = None, None
        if _preparing:
            return State("building")
        if _build_failure is not None and _newest_source() == _failed_sources:
            return State("failed", _build_failure)
        if _start_failure is not None and now - _start_failed_at < _START_AGAIN_AFTER:
            return State("failed", _start_failure, again=True)
        _preparing = True
        _in_a_thread(_prepare)
        return State("building")


def socket_path() -> str | None:
    """Where a ready server listens; None when there is none."""
    with _lock:
        return _socket


class _UnixConnection(http.client.HTTPConnection):
    """An HTTP connection over a Unix socket."""

    def __init__(self, path: str):
        super().__init__("localhost", timeout=_SILENT_FOR)
        self._path = path

    def connect(self) -> None:
        sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        sock.settimeout(self.timeout)
        try:
            sock.connect(self._path)
        except OSError:
            sock.close()
            raise
        self.sock = sock


class _Body:
    """The answer's body in pieces as they arrive. Closing it, read to the
    end or not, closes the connection: that is how the server learns that the
    browser has left, and it ends the work done for the request."""

    def __init__(self, connection: _UnixConnection, answer: http.client.HTTPResponse):
        self._connection = connection
        self._answer = answer

    def __iter__(self) -> "_Body":
        return self

    def __next__(self) -> bytes:
        try:
            piece = self._answer.read1(65536)
        except (OSError, http.client.HTTPException):
            piece = b""
        if not piece:
            self.close()
            raise StopIteration
        return piece

    def close(self) -> None:
        self._answer.close()
        self._connection.close()


class BodyCutShort(ConnectionError):
    """The body of a request ended before its length: the browser stopped
    sending it."""


def forward(method: str, raw_path: str, headers: list[tuple[str, str]],
            body: bytes | IO[bytes], length: int | None = None,
            ) -> tuple[int, list[tuple[str, str]], Iterator[bytes]]:
    """Sends a request to the ready server: the method, the path and query as
    the browser sent them, the headers as they came (Host included) with
    `Connection: close`, and the body. The body is its bytes, or something to
    read it from together with its `length`: that one is sent on in pieces as
    it is read, so an uploaded file is never held whole in memory. Gives the
    status, the headers and the body of the answer, which is read as the
    caller reads it; closing the body closes the connection. Raises OSError
    when no server is ready, it cannot be reached, or a body that is read
    ends before its length; and ValueError for a path or header that cannot
    be sent. Whatever reading the body raises is raised on, with the
    connection closed, which tells the server that no more comes."""
    path = socket_path()
    if path is None:
        raise ConnectionRefusedError("the Commander is not running")
    read_in_pieces = not isinstance(body, bytes)
    if not read_in_pieces:
        length = len(body)
    connection = _UnixConnection(path)
    try:
        connection.putrequest(method, raw_path, skip_host=True, skip_accept_encoding=True)
        for name, value in headers:
            if name.lower() not in _NOT_PASSED_ON:
                connection.putheader(name, value)
        if length or method not in ("GET", "HEAD"):
            connection.putheader("Content-Length", str(length or 0))
        connection.putheader("Connection", "close")
        if read_in_pieces:
            connection.endheaders()
            _send_in_pieces(connection, body, length or 0)
        else:
            connection.endheaders(body or None)
        answer = connection.getresponse()
    except (ValueError, BodyCutShort):
        # A header or path that cannot be sent as it is, or a body that ended.
        connection.close()
        raise
    except (OSError, http.client.HTTPException) as exc:
        connection.close()
        raise ConnectionError(f"the Commander did not answer: {exc}") from exc
    except BaseException:
        connection.close()   # reading the body raised something of its own
        raise
    return answer.status, answer.getheaders(), _Body(connection, answer)


def _send_in_pieces(connection: _UnixConnection, body: IO[bytes], length: int) -> None:
    """Reads `length` bytes from `body` and sends each piece on as it is read."""
    left = length
    while left > 0:
        piece = body.read(min(_PIECE_OF_A_BODY, left))
        if not piece:
            raise BodyCutShort(f"the body of the request ended {left} bytes before its length")
        connection.send(piece)
        left -= len(piece)
