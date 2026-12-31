"""B9 offline contracts and frozen B8 comparisons."""
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from benchmarks import state_clarity_probes as b9
from benchmarks import state_writer_probes as writer
from benchmarks.state_clarity import CLARIFICATION, MODEL, locate, ordinal_label, rate, split
from benchmarks.state_clarity_cases import CONTROLS


def case(name):
    return next(x for x in b9.b8.b6.CASES if x.name == name)


def native(model, data, questions):
    answers = {}
    for q in questions:
        if q.name.startswith("role"):
            label = "standing"
        elif q.name.startswith("edit"):
            label = "p1" if q.name == "edit0" else "p2"
        elif q.name == "partition":
            label = "left" if len(data["left"]) > 1 else "right"
        elif q.name == "clarify2":
            label = "r4"
        else:
            label = "r2"
        probabilities = dict.fromkeys(q.options, 0.0)
        probabilities[label] = 1.0
        answers[q.name] = dict(probabilities=probabilities, label=label)
    return dict(response=answers, error=None, input=200, output=0, ms=50)


class ClarityTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.path = Path(tmp.name) / "calls.jsonl"
        self.tape = writer.Recording(self.path, live=True)

    def test_partition_keeps_qualifiers(self):
        for x in (*b9.b8.b6.CASES, *CONTROLS):
            self.assertEqual(" ".join(split(x.message)), x.message)
        self.assertEqual(len(split(case("wake").message)), 2)
        self.assertEqual(len(split(case("m71").message)), 1)
        self.assertIn("only", split(case("once").message)[0])
        self.assertEqual(len(split(case("own_first").message)), 3)

    def test_controls_differ_only_in_reference_context(self):
        for left, right in zip(CONTROLS[::2], CONTROLS[1::2], strict=True):
            self.assertEqual(left.message, right.message)
            self.assertNotEqual(left.previous, right.previous)
            self.assertFalse(left.uncertain)
            self.assertTrue(right.uncertain)

    def test_original_evidence_and_no_proposals_in_clarification(self):
        x = case("mixed")
        with patch.object(writer, "decision", side_effect=native) as mock:
            rows, traces = b9.compare(self.tape, [x], [])
        self.assertEqual(mock.call_count, 6)
        model, data, questions = mock.call_args_list[0].args
        self.assertEqual(model, MODEL)
        self.assertEqual(data, dict(x.evidence(), parts={"1": "Use TSV by default.",
                                                        "2": "Try TAR just for this test."}))
        self.assertEqual(len(questions), 5)
        self.assertEqual(questions[1].options, CLARIFICATION)
        self.assertEqual(mock.call_args_list[2].args[1]["latest_user"], x.message)
        self.assertEqual(len(mock.call_args_list[2].args[1]["parts"]), 1)
        self.assertEqual(traces[0]["links"], [1, 2])
        self.assertEqual(traces[0]["preference"], ["split", "split"])
        views = {r["arm"]: r for r in rows}
        self.assertEqual(views["b8"]["accepted"], 2)
        self.assertEqual(views["whole"]["accepted"], 2)
        self.assertEqual(views["clarify"]["decisions"], ["accept", "defer"])
        self.assertTrue(views["both"]["state_match"])
        self.assertEqual(views["both"]["batch"]["changes"], views["b8"]["batch"]["changes"][:1])
        self.assertEqual(b9.compare(writer.Recording(self.path), [x], []), (rows, traces))
        with self.assertRaisesRegex(ValueError, "changed input"):
            rate(writer.Recording(self.path), x, ["altered"], 0)

    def test_direct_and_unresolved_source_links(self):
        x = case("own_last")
        self.assertEqual(locate(self.tape, x, split(x.message),
                                ["museum.color|amber|Use amber for the museum guide."]), ([], [3]))
        self.assertEqual(b9.decision("both", {}, None, 4), "defer")

    def test_fail_closed_and_ordinal_scoring(self):
        x = case("m7")
        with patch.object(writer, "decision", return_value=dict(response={}, error=None,
                                                                input=100, output=0, ms=40)):
            rows, _ = b9.compare(self.tape, [x], [])
        self.assertTrue(rows[0]["exact"])
        self.assertTrue(all(r["status"] == "unchecked" for r in rows[1:] if r["arm"] != "implicit"))
        self.assertTrue(next(r for r in rows if r["arm"] == "implicit")["exact"])
        answer = dict(probabilities=dict(r1=.25, r2=.2, r3=.1, r4=.1, r5=.35))
        self.assertEqual(ordinal_label(answer, "r5", False), 5)
        self.assertEqual(ordinal_label(answer, "r5", True), 3)
        self.assertEqual(ordinal_label(answer, "uncertain", True), "uncertain")
        self.assertTrue(b9.high("uncertain", 5))
        self.assertEqual(b9.decision("quality", {"quality": 4}, 1, 4), "defer")
        self.assertEqual(b9.decision("role", {"role1": "material"}, 1, 4), "reject")

    def test_implicit_decision_requires_a_missing_value(self):
        self.assertTrue(b9.implicit(case("choose"), "inventory.writer|stream|Use B.|Stream"))
        self.assertFalse(b9.implicit(case("m46"), "export.format|TSV|Switch to TSV."))
        self.assertFalse(b9.implicit(case("m58"), "export.processing|CLOSE|Lift"))
        self.assertFalse(b9.implicit(case("m2"), "export.goal|old_reader|old reader"))

    def test_frozen_writes_and_complete_audit(self):
        with patch.object(writer, "decision", side_effect=native), patch.object(writer.sys, "stderr"):
            rows, traces = b9.compare(self.tape)
        self.assertEqual(len(traces), 76)
        self.assertEqual(len(rows), len(b9.ARMS) * 60)
        base = [r for r in rows if r["arm"] == "b8"]
        self.assertEqual(sum(r["matched"] for r in base), 36)
        self.assertEqual(sum(r["accepted"] for r in base), 44)
        self.assertEqual(sum(r["state_match"] for r in base), 52)
        self.assertEqual(sum(len(d["parts"]) > 1 for d in traces), 17)
        self.assertEqual(sum(d["needs_clarification"] for d in traces), 11)
        self.assertEqual(sum("fragmented" in d for d in traces), 12)
        for start in range(0, len(rows), len(b9.ARMS)):
            group = rows[start:start + len(b9.ARMS)]
            for r in group[1:]:
                self.assertTrue(set(b9.b8.proposed(r)) <= set(b9.b8.proposed(group[0])))
