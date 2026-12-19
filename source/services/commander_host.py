"""Rainbox as the host of the Commander, the component in source/commander/.

One `commander serve` per web app process, on a Unix socket in a private
temporary directory, with `--base-path /commander` and `--exit-with-parent`.
The program is built with cargo when it is missing or older than its source,
and the server is started again when it has ended. Both happen in a thread:
`state()` never waits for them.

`forward` passes one request to the server as it came and gives back its
answer as it arrives. The server's standard input is a pipe that stays open
for the life of this process and is never written to; when this process ends,
the pipe closes and the server ends too, with every worker it started.
"""
import atexit
import http.client
import os
import shutil
import socket
import subprocess
import tempfile
import threading
import time
from collections.abc import Iterator
from dataclasses import dataclass
from pathlib import Path

CRATE = Path(__file__).resolve().parent.parent / "commander"
BINARY = CRATE / "target" / "release" / "commander"
BASE_PATH = "/commander"

# How long the server may take to make its socket after it is started.
_START_WITHIN = 10.0
# How long a connection to the server may stay silent. The server says
# something every quarter of a second while a worker is busy, and gives up on
# a silent worker well within this.
_SILENT_FOR = 60.0
# The end of cargo's output that a failed build shows.
_BUILD_OUTPUT_TAIL = 2000
# Headers that belong to one connection, not to the request or the answer.
HOP_BY_HOP = frozenset({"connection", "keep-alive", "transfer-encoding"})


@dataclass(frozen=True)
class State:
    """Whether the Commander can take requests: "ready", "building" (also while
    the server starts) or "failed", with the reason in `detail`."""
    kind: str
    detail: str = ""


_lock = threading.Lock()
_preparing = False                       # a thread builds or starts the server
_failure: str | None = None              # why the last build or start failed
_failed_sources: float | None = None     # the sources' newest mtime at that failure
_server: subprocess.Popen | None = None
_socket: str | None = None               # where `_server` listens, once it does
_directory: str | None = None            # the private directory of the socket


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


def _start() -> tuple[subprocess.Popen, str]:
    """Starts the server and waits until its socket is there; raises
    RuntimeError when it ends or does not make its socket in time."""
    global _directory
    if _directory is None:
        _directory = tempfile.mkdtemp(prefix="commander-")   # only this user may enter it
        atexit.register(shutil.rmtree, _directory, ignore_errors=True)
    path = os.path.join(_directory, "commander.sock")
    try:
        os.unlink(path)   # left by a server that has ended; its socket is there once it listens
    except FileNotFoundError:
        pass
    server = subprocess.Popen(
        [str(BINARY), "serve", "--socket", path, "--base-path", BASE_PATH,
         "--exit-with-parent"],
        stdin=subprocess.PIPE, stdout=subprocess.DEVNULL)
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
    """Builds the program if it needs it, and starts the server."""
    global _preparing, _failure, _failed_sources, _server, _socket
    try:
        if _needs_build():
            _build()
        server, path = _start()
    except (OSError, RuntimeError) as exc:
        with _lock:
            _failure, _failed_sources = str(exc), _newest_source()
            _preparing = False
        return
    with _lock:
        _server, _socket = server, path
        _failure = _failed_sources = None
        _preparing = False


def state() -> State:
    """Whether the Commander is ready. Never blocks: when the server is not
    running, a thread builds the program if it needs it and starts it. A
    failure stands until a source changes."""
    global _preparing, _server, _socket
    with _lock:
        if _server is not None:
            if _server.poll() is None:
                return State("ready")
            _server.stdin.close()
            _server, _socket = None, None
        if _preparing:
            return State("building")
        if _failure is not None and _newest_source() == _failed_sources:
            return State("failed", _failure)
        _preparing = True
        threading.Thread(target=_prepare, name="commander-host", daemon=True).start()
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


def forward(method: str, raw_path: str, headers: list[tuple[str, str]], body: bytes
            ) -> tuple[int, list[tuple[str, str]], Iterator[bytes]]:
    """Sends a request to the ready server: the method, the path and query as
    the browser sent them, the headers as they came (Host included) with
    `Connection: close`, and the body. Gives the status, the headers and the
    body of the answer, which is read as the caller reads it; closing the
    body closes the connection. Raises OSError when no server is ready or it
    cannot be reached."""
    path = socket_path()
    if path is None:
        raise ConnectionRefusedError("the Commander is not running")
    connection = _UnixConnection(path)
    try:
        connection.putrequest(method, raw_path, skip_host=True, skip_accept_encoding=True)
        for name, value in headers:
            if name.lower() not in HOP_BY_HOP and name.lower() != "content-length":
                connection.putheader(name, value)
        if body or method not in ("GET", "HEAD"):
            connection.putheader("Content-Length", str(len(body)))
        connection.putheader("Connection", "close")
        connection.endheaders(body or None)
        answer = connection.getresponse()
    except (OSError, http.client.HTTPException) as exc:
        connection.close()
        raise ConnectionError(f"the Commander did not answer: {exc}") from exc
    return answer.status, answer.getheaders(), _Body(connection, answer)
