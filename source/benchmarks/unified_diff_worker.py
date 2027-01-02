"""Plain-text unified diff trials for the shared benchmark worker."""
from dataclasses import dataclass
import time
from uuid import UUID

from llama_index.core.instrumentation.dispatcher import instrument_tags
from llama_index.core.llms import ChatMessage

import db
import llm
from benchmarks import unified_diff as diff
from benchmarks.basic import BenchmarkResult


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


def target_label(cfg, override):
    label = override.effective_display_name
    level = reasoning(cfg.provider, {**cfg.arguments, **override.overrides})
    if not override.display_name:
        label = label.removesuffix("reasoning").rstrip()
    return " · ".join(filter(None, (label, f"reasoning {level}")))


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


class BenchmarkUnifiedDiff:
    def __init__(self, target_uuid: UUID, case_name: str, num_trials: int, budget: CallBudget):
        self.target_uuid = target_uuid
        self.case = next(c for c in diff.CASES if c.name == case_name)
        self.num_trials = num_trials
        self.budget = budget

    def run(self, on_trial):
        provider, model, args = db.resolved_model_kwargs(self.target_uuid)
        client = llm.prepare_llm(provider, model, args)
        result = BenchmarkResult("override", self.target_uuid, model, self.num_trials, 0, 0, 0)
        messages = diff.messages(self.case)
        # Keep credentials, endpoints and arbitrary provider arguments out of exports.
        request = dict(provider=provider, model=model, messages=messages,
                       reasoning=reasoning(provider, args), temperature=args.get("temperature"),
                       context_window=args.get("context_window"))
        for sample in range(self.num_trials):
            self.budget.before_call()
            started = time.monotonic()
            row = dict(case=self.case.name, difficulty=self.case.difficulty, sample=sample,
                       expected=self.case.expected, request=request, target_uuid=str(self.target_uuid))
            try:
                with instrument_tags({"caller": "benchmark.unified_diff"}):
                    response = client.chat([ChatMessage(**m) for m in messages])
                row["reply"] = response.message.content or ""
            except Exception as exc:
                row["error"] = f"{type(exc).__name__}: {exc}"
            row["seconds"] = round(time.monotonic() - started, 3)
            if "error" in row:
                result.failures += 1
            else:
                row.update(diff.score(self.case, row["reply"]))
                if row["correct"]:
                    result.correct += 1
                else:
                    result.mistakes += 1
            trial = Trial(row.get("correct", False), row["seconds"], row.get("error"), row)
            result.trials.append(trial)
            on_trial(trial)
        return result
