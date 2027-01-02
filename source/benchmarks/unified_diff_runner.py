"""One live unified diff run, with the same requests and JSONL rows as the CLI."""
from datetime import UTC, datetime
import logging
import threading
import time
from uuid import uuid4

from benchmarks import unified_diff as diff
from benchmarks.exclusion import SLOT
from benchmarks.subproc import stream_target_subprocess
from llm import activity

LABEL = "Unified diff benchmark"
MAX_REPEATS = 10
logger = logging.getLogger(__name__)


def targets():
    models = {}
    for name, digest in diff.local_models().items():
        try:
            info = diff.ollama("show", {"model": name})
        except (RuntimeError, ValueError):
            continue
        if "completion" in (info.get("capabilities") or ()):
            models[name] = digest
    return models


class Stopped(Exception):
    pass


class Runner:
    def __init__(self, app):
        self.app = app
        self.lock = threading.Lock()
        self.cancel = threading.Event()
        self.state = dict(run=None, running=False, status="Ready", total=0)
        self.rows = []
        self.streak = 0
        self.last_call = 0

    def snapshot(self, run=None, after=0):
        with self.lock:
            holder = SLOT.holder()
            offset = after if run == self.state["run"] and 0 <= after <= len(self.rows) else 0
            return dict(self.state, blocked_by=holder if holder != LABEL else None,
                        offset=offset, rows=self.rows[offset:])

    def start(self, models, cases, repeats):
        with self.lock:
            if not SLOT.acquire(LABEL):
                raise ValueError(f"Already running: {SLOT.holder() or LABEL}")
            try:
                self.cancel.clear()
                self.rows = []
                self.state = dict(run=uuid4().hex, running=True, status="Starting",
                                  total=len(models) * len(cases) * repeats,
                                  models=list(models), cases=[c.name for c in cases], repeats=repeats)
                self.thread = threading.Thread(target=self._run, args=(models, cases, repeats),
                                               name="unified-diff", daemon=True)
                self.thread.start()
            except Exception:
                SLOT.release(LABEL)
                self.state.update(running=False, status="Failed to start")
                raise
            return self.state["run"]

    def stop(self, run):
        with self.lock:
            if not run or run != self.state["run"]:
                raise ValueError("This run is no longer active.")
            if self.state["running"]:
                self.cancel.set()
                self.state.update(status="Stopping")

    def _invoke(self, body, digest):
        events = []
        started = datetime.now(UTC)
        if stream_target_subprocess("benchmarks.unified_diff_worker", dict(body=body, digest=digest),
                                    events.append, self.cancel):
            raise Stopped
        raw = events[0] if len(events) == 1 else {"error": "Worker exited without a reply"}
        try:
            with self.app.app_context():
                activity.record_direct_call(started_at=started, provider="ollama", model=body["model"],
                                            caller="benchmark.unified_diff", messages=body["messages"],
                                            raw=raw, response=raw.get("message", {}).get("content"),
                                            error=raw.get("error"))
        except Exception:
            logger.exception("Could not record unified diff call")
        if "error" in raw:
            raise RuntimeError(raw["error"])
        return raw

    def _run(self, models, cases, repeats):
        status, error = "Complete", None
        try:
            for model, digest in models.items():
                for case in cases:
                    for sample in range(repeats):
                        remaining = 60 - (time.monotonic() - self.last_call)
                        if self.streak >= 10 and remaining > 0:
                            with self.lock:
                                self.state.update(status="Cooling down", until=time.time() + remaining)
                            if self.cancel.wait(remaining):
                                raise Stopped
                        if self.streak >= 10 or remaining <= 0:
                            self.streak = 0
                        if self.cancel.is_set():
                            raise Stopped
                        with self.lock:
                            self.state.update(status=f"{model} · {case.name} · {sample + 1}/{repeats}",
                                              until=None)
                        row = diff.record(model, digest, case, sample,
                                          invoke=lambda body: self._invoke(body, digest))
                        self.streak += 1
                        self.last_call = time.monotonic()
                        with self.lock:
                            self.rows.append(row)
        except Stopped:
            status = "Stopped"
        except Exception as exc:
            status, error = "Failed", str(exc) or type(exc).__name__
        finally:
            with self.lock:
                self.state.update(running=False, status=status, error=error, until=None)
                SLOT.release(LABEL)
