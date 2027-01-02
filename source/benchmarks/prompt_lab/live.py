"""One local, operator-controlled search. Only the current run lives in memory."""
from copy import deepcopy
from datetime import UTC, datetime
import logging
import threading
import time
from uuid import uuid4

from llm import activity, systemone
from benchmarks.exclusion import SLOT
from benchmarks.subproc import stream_target_subprocess
from . import generosity, prompt_chains as chains, prompt_three as three
from .prompt_generations import GOAL, tree

DEMOS = {"psychology": GOAL, "generosity": generosity.GOAL}
HOLDER = "Prompt lab"
CALLER = "benchmark.prompt_lab"
logger = logging.getLogger(__name__)


def invoke(cancel, body=None):
    events = []
    killed = stream_target_subprocess("benchmarks.prompt_lab.worker", {"body": body},
                                      events.append, cancel)
    if killed:
        raise three.LimitReached("stopped")
    if len(events) != 1:
        raise RuntimeError("Prompt worker exited without a result")
    if "error" in events[0]:
        raise RuntimeError(events[0]["error"])
    return events[0]["value"]


def graph(nodes, rounds, *, binary=False):
    """Detach small rendering data from the search's mutable lists."""
    cards = [dict(id=n["id"], generation=n["generation"], move=n["move"], parents=n["parents"],
                  prompt=n["prompt"], follow=n.get("follow_up")) for n in nodes]
    layers = []
    for r in rounds:
        batch = r["batch"]
        ranking = r.get("ranking") or sorted(
            r["evaluated"], key=lambda i: three.rank(nodes[i], batch), reverse=True)
        ids = r["parents"] + [n["id"] for n in cards if n["generation"] == r["generation"]]
        scores = {i: (sum(nodes[i]["tests"][str(p)]["total"] for p in batch)
                      if binary else three.fitness(nodes[i], batch)) for i in ranking}
        layers.append(dict(generation=r["generation"], ids=ids, batch=batch, complete=r["complete"],
                           top=ranking[:4], scores=scores,
                           counts={i: sum(str(p) in nodes[i]["tests"] for p in batch) for i in ids}))
    return dict(cards=cards, layers=layers)


class Runner:
    def __init__(self, app=None):
        self.app = app
        self.lock = threading.Lock()
        self.cancel = threading.Event()
        self.state = dict(status="idle", revision=0, run=None, calls=0, cards=[], layers=[])
        self.records = []
        self.nodes = []
        self.rounds = []
        self.streak = 0
        self.last_call = 0

    def _publish(self, **fields):
        # Caller holds the lock. Replace snapshots so responses can serialize outside it.
        self.state = dict(self.state, **fields, revision=self.state["revision"] + 1)

    def snapshot(self):
        with self.lock:
            holder = SLOT.holder()
            blocked = holder if holder != HOLDER else None
            if blocked != self.state.get("blocked_by"):
                self._publish(blocked_by=blocked)
            return self.state

    def start(self, demo, limit, resume=None):
        with self.lock:
            if resume is not None and (
                    resume != self.state["run"] or demo != self.state.get("demo")
                    or not self.records or self.state.get("end") == "nodes"):
                raise ValueError("This checkpoint is no longer available.")
            if not SLOT.acquire(HOLDER):
                raise ValueError(f"Benchmark already running: {SLOT.holder() or HOLDER}")
            try:
                if resume is None:
                    self.records, self.nodes, self.rounds = [], [], []
                    self._publish(run=uuid4().hex, demo=demo, cards=[], layers=[], calls=0, digest=None)
                self.cancel.clear()
                self._publish(status="running", blocked_by=None, activity="Checking local model", end=None,
                              limit=len(self.records) + limit, error=None, cooling_until=None)
                self.thread = threading.Thread(target=self._run, name="prompt-lab", daemon=True)
                self.thread.start()
            except Exception:
                SLOT.release(HOLDER)
                self._publish(status="error", error="Could not start worker")
                raise
            return self.state

    def stop(self, run):
        with self.lock:
            if run != self.state["run"]:
                raise ValueError("A different search is active.")
            if self.state["status"] == "running":
                self.cancel.set()
                self._publish(status="stopping")
            return self.state

    def inspect(self, run, candidate=None):
        with self.lock:
            if not run or run != self.state["run"]:
                return None
            if candidate is None:
                return dict(state=self.state, nodes=self.nodes, rounds=self.rounds, calls=list(self.records))
            if not 0 <= candidate < len(self.nodes):
                return None
            prefix = f"n{candidate}/"
            calls = [r for r in self.records if r["label"].startswith(prefix)
                     or (r["label"].startswith("d3/") and
                         any(part in (f"A={candidate}", f"B={candidate}") for part in r["label"].split("/")))]
            return dict(node=self.nodes[candidate], calls=calls)

    def _snapshot(self, nodes, rounds, **fields):
        self.nodes, self.rounds = deepcopy(nodes), deepcopy(rounds)
        self._publish(**graph(nodes, rounds, binary=self.state["demo"] == "generosity"),
                      calls=len(self.records), **fields)

    def _observe(self, label, nodes, rounds, used):
        if used < len(self.records):
            return  # Verify the journal before displaying any new work.
        remaining = self.last_call + 60 - time.monotonic()
        if remaining <= 0:
            self.streak = 0
        cooling = self.streak >= 10
        with self.lock:
            self._snapshot(nodes, rounds, activity=label,
                           cooling_until=time.time() + remaining if cooling else None)
        if cooling:
            if not self.cancel.wait(remaining):
                self.streak = 0
            with self.lock:
                self._publish(cooling_until=None)
        if self.cancel.is_set():
            raise three.LimitReached("stopped")

    def _record_activity(self, started, body, result, exc=None):
        # The child has no Flask context. Open one here only for the write,
        # so the background thread holds no database session during inference.
        if self.app is None:
            return
        try:
            with self.app.app_context():
                if body["model"] == chains.D3:
                    meta = result["decision"] if exc is None else dict(sent=True, reply=None, reason=str(exc))
                    if meta["sent"]:
                        systemone._record_activity(chains.D3_TARGET, CALLER, started, body["state"],
                                                   chains.pairs.QUESTIONS, meta)
                else:
                    activity.record_direct_call(
                        started_at=started, provider="ollama", model=body["model"], caller=CALLER,
                        messages=body["messages"], raw=result,
                        response=result.get("message", {}).get("content"), exc=exc)
        except Exception:
            logger.exception("Could not record Prompt lab call on /activity")

    def _invoke(self, body):
        started = datetime.now(UTC)
        try:
            result = invoke(self.cancel, body)
        except three.LimitReached:
            raise  # Stop can kill the child before it sends anything.
        except Exception as exc:
            self._record_activity(started, body, {}, exc)
            raise
        self._record_activity(started, body, result)
        return result

    def _run(self):
        cursor = 0

        def call(label, body):
            nonlocal cursor
            if cursor == len(self.records):
                try:
                    record = tree.record_call(label, body, self._invoke)
                finally:
                    self.last_call = time.monotonic()
                    self.streak += 1
                with self.lock:
                    self.records.append(record)
            row = self.records[cursor]
            if (row["label"], row["body"]) != (label, body):
                raise ValueError(f"Saved request changed at {label}")
            cursor += 1
            if row["reason"] == "length":
                raise tree.TruncatedResponse(label)
            return row["response"]

        try:
            digest = invoke(self.cancel)
            with self.lock:
                if self.state["digest"] not in (None, digest):
                    raise ValueError("Gemma changed. Start a new search.")
                self._publish(digest=digest)
            task = generosity if self.state["demo"] == "generosity" else None
            result = three._search(call, progress=lambda _: None, max_calls=self.state["limit"],
                                   max_nodes=three.MAX_NODES, policy=chains, task=task,
                                   use_d3=task is None, observe=self._observe,
                                   kpi_action_from=6, regression_from=6)
            if cursor != len(self.records):
                raise ValueError("Incomplete checkpoint replay")
            end = result["stop"]
            with self.lock:
                self._snapshot(result["nodes"], result["rounds"])
            finish = dict(status="stopped" if end == "stopped" else "finished", end=end)
        except three.LimitReached:
            finish = dict(status="stopped", end="stopped")
        except Exception as exc:
            finish = dict(status="error", error=str(exc) or type(exc).__name__)
        with self.lock:
            self._publish(**finish, calls=len(self.records), activity="", cooling_until=None)
            SLOT.release(HOLDER)
