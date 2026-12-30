"""Offline B4 tests with recorded proposals and simulated gate calls."""
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

from benchmarks import state_scope_probes as b4
from benchmarks import state_writer_probes as writer
from benchmarks.state_candidate_probes import supported
from benchmarks.state_decision_probes import compare as b3_compare
from benchmarks.state_scope import CASES, EXAMPLES, FRESH, OPTIONS, SCOPE, Verdict, ask_scope, read_scope
from benchmarks.test_state_writer import example


def gate(scope):
    return dict(response=dict(scope=scope), arm="gemma", error=None, ms=50, input=100, output=5)


def native(model, evidence, questions):
    response = {}
    for q in questions:
        label = "lasting" if q.name == "scope" else "keep"
        probabilities = dict.fromkeys(q.options, 0.0)
        probabilities[label] = 1.0
        response[q.name] = dict(probabilities=probabilities, label=label)
    return dict(response=response, error=None, input=100, output=0, ms=25)


class ScopeTests(unittest.TestCase):
    def test_blind_gate_and_fixed_controls(self):
        self.assertEqual(len({x.name for x in CASES}), len(CASES))
        self.assertEqual(set(OPTIONS), set(Verdict.model_json_schema()["properties"]["scope"]["enum"]))
        tape = Mock()
        for case in CASES:
            ask_scope(tape, case, "gemma")
            chat, _ = tape.request.call_args.kwargs["chat"]
            self.assertEqual(json.loads(chat[-1]["content"]), case.evidence())
            ask_scope(tape, case, "d3:4b")
            evidence, questions = tape.request.call_args.kwargs["ballot"]
            self.assertEqual(evidence, case.evidence())
            self.assertEqual(questions, [SCOPE])
            self.assertEqual(set(evidence), {"room_context", "previous_assistant", "active", "latest_user"})
        for case in FRESH:
            self.assertEqual(supported(case, b4.control_pool(case)), set(case.expected))
        a, b = [x for x in FRESH if x.name.startswith("order_")]
        self.assertEqual(a.evidence(), b.evidence())
        self.assertEqual(list(b4.control_pool(a).options), list(reversed(b4.control_pool(b).options)))

    def test_tied_or_invalid_decisions_never_pass(self):
        row = dict(native("d3:4b", {}, [SCOPE]), arm="d3:4b")
        self.assertEqual(read_scope(row), "lasting")
        probs = row["response"]["scope"]["probabilities"]
        probs.update(lasting=0.5, content=0.5)
        self.assertEqual(read_scope(row), "ambiguous")
        probs.update(lasting=0.4, content=0.6)
        for bad in (row, gate("unknown"), dict(gate("lasting"), error="timeout"),
                    dict(gate("lasting"), input=6001), dict(gate("lasting"), response=None)):
            self.assertEqual(read_scope(bad), "unchecked")

    def test_only_lasting_runs_the_stored_decision(self):
        case = example("m7")
        batch = dict(disposition="modify_state", changes=["export.processing|offline|offline"])
        for scope in OPTIONS:
            result = b4.gated_result(case, "gemma", gate(scope), [gate("lasting")], batch, "")
            self.assertEqual(result["matched"], int(scope == "lasting"))
            self.assertEqual(result["calls"], 2 if scope == "lasting" else 1)
            if scope == "ambiguous":
                self.assertEqual(result["status"], "uncertain")
        with self.assertRaises(ValueError):
            b4.gated_result(case, "gemma", None, [], batch, "")
        result = b4.gated_result(case, "gemma", gate("unknown"), [], batch, "")
        self.assertEqual(result["status"], "unchecked")
        self.assertEqual(result["accepted"], 0)

    def test_original_selector_is_identical_and_gate_errors_are_separate(self):
        tape = Mock()
        tape.request.return_value = gate("temporary")
        baseline = [r for r in b3_compare(b4.Recording(b4.B3)) if r["arm"] == b4.SELECTOR]
        rows = list(b4.compare(tape, EXAMPLES))
        original = [r for r in rows if r["arm"] == b4.BASE]
        self.assertEqual(len(original), len(baseline))
        for before, after in zip(baseline, original):
            for key in ("case", "batch", "calls", "ms", "exact", "matched", "accepted", "state_match"):
                self.assertEqual(before[key], after[key])
        gemma = [r for r in rows if r["arm"] == "gemma"]
        self.assertEqual(sum(r["hidden"] for r in gemma), 26)
        self.assertEqual(sum(r["prevented"] for r in gemma), 6)

    def test_controls_share_selector_and_replay_offline(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "scope.jsonl"
            chat = gate("content")
            del chat["arm"]
            with patch.object(writer, "decision", side_effect=native) as model, patch.object(
                    writer, "run_chat", return_value=chat):
                rows = list(b4.compare(b4.Recording(path, live=True), FRESH[:2]))
            self.assertEqual(model.call_count, 6)
            self.assertEqual(len(rows), 8)
            self.assertEqual(rows, list(b4.compare(b4.Recording(path), FRESH[:2])))
            self.assertEqual(len(b4.Recording(path).rows), 8)
