"""Shared streaming trials for the two checklist editing benchmarks."""
from contextlib import contextmanager
from dataclasses import dataclass
import signal
import time
from uuid import UUID

from llama_index.core.instrumentation.dispatcher import instrument_tags
from llama_index.core.llms import ChatMessage

import db
import llm
from benchmarks import python_substitution, unified_diff as diff
from benchmarks.basic import BenchmarkResult
from chat.streaming import extract_stream_deltas
from llm.activity import close_stream

FIRST_TOKEN_SECONDS = 30


class _FirstTokenTimeout(BaseException):
    """Bypass provider SDKs that catch Exception and retry a failed read."""


@contextmanager
def _first_token_deadline(started):
    """Interrupt even a blocked socket read in the dedicated row worker's main thread."""
    def expired(signum, frame):
        raise _FirstTokenTimeout(f"No first token within {FIRST_TOKEN_SECONDS:g}s")

    def received(now):
        signal.setitimer(signal.ITIMER_REAL, 0)
        # Native code can delay delivery of a Python signal.
        if now - started > FIRST_TOKEN_SECONDS:
            expired(None, None)

    previous = signal.signal(signal.SIGALRM, expired)
    try:
        remaining = FIRST_TOKEN_SECONDS - (time.monotonic() - started)
        if remaining <= 0:
            expired(None, None)
        signal.setitimer(signal.ITIMER_REAL, remaining)
        yield received
    finally:
        signal.setitimer(signal.ITIMER_REAL, 0)
        signal.signal(signal.SIGALRM, previous)


def reasoning(provider, args):
    """Report only the reasoning setting understood by this provider."""
    if provider == "ollama":
        value = args.get("thinking")
        if isinstance(value, bool):
            return "on" if value else "off"
    else:
        extra = (args.get("additional_kwargs") or {}).get("extra_body") or {}
        value = (extra.get("reasoning") or {}).get("effort")
        if value == "none":
            return "off"
    return value if value in ("low", "medium", "high") else "default"


class CallBudget:
    """Keep the CLI's ten-call limit across cells, workers and consecutive runs."""
    def __init__(self, streak, emit):
        self.streak = streak
        self.emit = emit

    def before_call(self):
        if self.streak >= 10:
            self.emit(dict(t="cooling", until=time.time() + 60))
            time.sleep(60)  # Stop kills this worker, including during the wait.
            self.streak = 0
        self.streak += 1
        self.emit(dict(t="call", streak=self.streak))


@dataclass
class Trial:
    correct: bool
    elapsed: float
    error: str | None
    diff_row: dict


class _BenchmarkEdit:
    task = diff
    caller = "benchmark.unified_diff"
    metric = "valid"

    def __init__(self, target_uuid: UUID, case_name: str, num_trials: int, budget: CallBudget):
        self.target_uuid = target_uuid
        self.bi, self.case = next((i, case) for i, case in enumerate(self.task.CASES)
                                  if case.name == case_name)
        self.num_trials = num_trials
        self.budget = budget
        self.client = None

    def _stream(self, row, args):
        # Measure each sample separately, after the optional warmup and cooldown.
        request = row["request"]
        started = time.monotonic()
        progress = dict(t="diff_progress", bi=self.bi, sample=row["sample"],
                        started=started, limit=FIRST_TOKEN_SECONDS, ttft=None,
                        chunks=0, reasoning_chunks=0, content_chunks=0,
                        reasoning_chars=0, content_chars=0, last_output=None)
        self.budget.emit(progress.copy())
        last_report = started
        answer = []
        stream = None
        try:
            with _first_token_deadline(started) as received:
                if self.client is None:
                    self.client = llm.prepare_llm(request["provider"], request["model"], args)
                messages = [ChatMessage(**m) for m in request["messages"]]
                with instrument_tags({"caller": self.caller}):
                    stream = self.client.stream_chat(messages)
                    for chunk in stream:
                        thinking, content = extract_stream_deltas(chunk)
                        if not (thinking or content):
                            continue  # role, usage and keepalive frames
                        now = time.monotonic()
                        first = progress["ttft"] is None
                        if first:
                            received(now)
                            progress["ttft"] = round(now - started, 3)
                        # One chunk can carry both kinds of text.
                        progress["chunks"] += 1
                        progress["reasoning_chunks"] += int(bool(thinking))
                        progress["content_chunks"] += int(bool(content))
                        progress["reasoning_chars"] += len(thinking)
                        progress["content_chars"] += len(content)
                        progress["last_output"] = now
                        first_content = content and not answer
                        if content:
                            answer.append(content)
                        if first or first_content or now - last_report >= 0.1:
                            self.budget.emit(progress.copy())
                            last_report = now
            if progress["ttft"] is None:
                row["error"] = "Stream ended without a token"
        except (_FirstTokenTimeout, Exception) as exc:
            close_stream(stream, exc)
            self.client = None
            if isinstance(exc, _FirstTokenTimeout):
                row.update(first_token_timeout=True, error=str(exc))
            else:
                row["error"] = f"{type(exc).__name__}: {exc}"
        row.update(seconds=round(time.monotonic() - started, 3), reply="".join(answer),
                   ttft=progress["ttft"], chunks=progress["chunks"],
                   reasoning_chunks=progress["reasoning_chunks"], content_chunks=progress["content_chunks"],
                   reasoning_chars=progress["reasoning_chars"], content_chars=progress["content_chars"])

    def run(self, on_trial):
        provider, model, args = db.resolved_model_kwargs(self.target_uuid)
        result = BenchmarkResult("override", self.target_uuid, model, self.num_trials, 0, 0, 0)
        messages = self.task.messages(self.case)
        # Keep credentials, endpoints and arbitrary provider arguments out of exports.
        request = dict(provider=provider, model=model, messages=messages,
                       reasoning=reasoning(provider, args), temperature=args.get("temperature"),
                       context_window=args.get("context_window"))
        for sample in range(self.num_trials):
            self.budget.before_call()
            row = dict(case=self.case.name, difficulty=self.case.difficulty, sample=sample,
                       expected=self.case.expected, request=request, target_uuid=str(self.target_uuid))
            if self.task is python_substitution:
                row["benchmark"] = python_substitution.SPEC_SET
            self._stream(row, args)
            if "error" not in row:
                self._score(row)
            passed = row.get(self.metric, False)
            if "error" in row:
                result.failures += 1
            elif passed:
                result.correct += 1
            else:
                result.mistakes += 1
            trial = Trial(passed, row["seconds"], row.get("error"), row)
            result.trials.append(trial)
            on_trial(trial)
        return result

    def _score(self, row):
        row.update(self.task.score(self.case, row["reply"]))


class BenchmarkUnifiedDiff(_BenchmarkEdit):
    """The grid ranks validity. JSONL correct describes the applied edit."""


class BenchmarkPythonSubstitution(_BenchmarkEdit):
    task = python_substitution
    caller = "benchmark.python_substitution"
    metric = "correct"

    def _score(self, row):
        self.budget.emit(dict(t="diff_progress", bi=self.bi,
                              sample=row["sample"], sandbox_started=time.monotonic()))
        super()._score(row)
        row["total_seconds"] = round(row["seconds"] + row.get("sandbox_seconds", 0), 3)
