"""Keep inspected patches off the shared grid's polling response."""
import time

from benchmarks.runner import DIFF_SPEC_SET, BenchmarkRunner

MAX_REPEATS = 10


class Runner(BenchmarkRunner):
    def __init__(self, spec_set=DIFF_SPEC_SET):
        super().__init__(spec_set)
        self.records = {}
        self.streak = 0
        self.last_call = 0

    def get_state(self):
        # Same monotonic clock as the row worker, independent of browser clock skew.
        return dict(super().get_state(), clock=time.monotonic())

    def _worker_request(self, target_uuid, skip_warmup, bench_indices):
        req = super()._worker_request(target_uuid, skip_warmup, bench_indices)
        if time.monotonic() - self.last_call >= 60:
            self.streak = 0
        req.update(streak=self.streak, repeats=self.specs[0][2]["num_trials"])
        return req

    def _apply_event(self, ti, ev):
        if ev["t"] == "diff_progress":
            with self._lock:
                self._state["targets"][ti]["benchmarks"][ev["bi"]]["stream"] = ev
            return
        if ev["t"] == "cooling":
            with self._lock:
                self._state["cooling_until"] = ev["until"]
            return
        if ev["t"] == "call":
            with self._lock:
                self._state.pop("cooling_until", None)
                self.streak = ev["streak"]
                self.last_call = time.monotonic()
            return
        if ev["t"] in ("warmup_elapsed", "trial"):
            self.last_call = time.monotonic()
        if "diff_row" in ev:
            with self._lock:
                target = self._state["targets"][ti]
                cell = target["benchmarks"][ev["bi"]]
                key = (target["uuid"], cell["name"])
                if not cell["trials_done"]:
                    self.records[key] = []
                row = dict(ev["diff_row"], target_label=target["display_name"],
                           model_display_name=target["model_display_name"])
                self.records[key].append(row)
                cell.pop("stream", None)
                timings = [r["ttft"] for r in self.records[key] if r.get("ttft") is not None]
                cell["ttft"] = sum(timings) / len(timings) if timings else None
                cell["edits"] = cell.get("edits", 0) + int(row.get("correct", False))
                if "sandbox_seconds" in row:
                    cell["sandbox_seconds"] = cell.get("sandbox_seconds", 0) + row["sandbox_seconds"]
                    cell["sandbox_runs"] = cell.get("sandbox_runs", 0) + 1
                for flag in ("valid", "git_check", "first_token_timeout"):
                    cell[flag] = cell.get(flag, 0) + int(row.get(flag, False))
                for field in ("reasoning_chars", "content_chars"):
                    cell[field] = (cell.get(field) or 0) + row.get(field, 0)
        if ev["t"] == "bench_status" and ev["status"] in ("done", "error"):
            # Some providers' final usage frames carry no text. Keep the stream totals.
            with self._lock:
                cell = self._state["targets"][ti]["benchmarks"][ev["bi"]]
                if cell["trials_done"]:
                    ev = dict(ev, reasoning_chars=cell["reasoning_chars"],
                              content_chars=cell["content_chars"])
        super()._apply_event(ti, ev)

    def results(self, target_uuid=None, case=None):
        """A re-run replaces only its selected cells. Rows follow override UUIDs."""
        with self._lock:
            return [row for t in self._state["targets"]
                    if target_uuid is None or t["uuid"] == target_uuid
                    for cell in t["benchmarks"]
                    if cell["trials_done"] and (case is None or cell["name"] == case)
                    for row in self.records.get((t["uuid"], cell["name"]), ())]
