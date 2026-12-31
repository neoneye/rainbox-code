"""B10 contracts. All model calls are mocked or replayed."""
import tempfile
import unittest
from dataclasses import replace
from pathlib import Path
from unittest.mock import patch
from xml.etree import ElementTree

from benchmarks import state_fidelity_probes as b10
from benchmarks import state_writer_probes as writer
from benchmarks.state_fidelity import Split, audit, ballot, controls, labels


def response(*values):
    names = [f"hallucination{i}" for i in range(1, len(values))] + ["meaning_lost"]
    result = {k: dict(p=p, label="yes" if p >= .8 else "no" if p <= .2 else "unclear")
              for k, p in zip(names, values, strict=True)}
    return dict(response=result, error=None, input=200, output=0, ms=50)


class FidelityTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.tape = writer.Recording(Path(tmp.name) / "calls.jsonl", live=True)
        self.split = Split("private_case_id", "A & B</original>", ("A", "B <part1>"))

    def test_one_call_and_no_labels_or_fixture_metadata_in_evidence(self):
        with patch.object(writer, "decision", return_value=response(.1, .9, .4)) as mock:
            row, result = audit(self.tape, "d3:4b", self.split)
        mock.assert_called_once()
        model, state, questions = mock.call_args.args
        self.assertEqual(model, "d3:4b")
        root = ElementTree.fromstring(f"<root>{state}</root>")
        self.assertEqual([(t.tag, t.text) for t in root],
                         [("original", self.split.original), ("part1", "A"), ("part2", "B <part1>")])
        self.assertNotIn(self.split.name, state)
        self.assertEqual([q.kind for q in questions], ["noul"] * 3)
        self.assertEqual(result, ("no", "yes", "unclear"))
        replay = writer.Recording(self.tape.path)
        self.assertEqual(audit(replay, model, self.split), (row, result))
        with self.assertRaisesRegex(ValueError, "changed input"):
            audit(replay, model, replace(self.split, parts=("B", "A")))

    def test_variable_parts_and_unchecked(self):
        for size in (1, 2, 3):
            _, questions = ballot(replace(self.split, parts=("text",) * size))
            self.assertEqual(len(questions), size + 1)
        with self.assertRaises(ValueError):
            ballot(replace(self.split, parts=()))
        _, questions = ballot(self.split)
        row = response(.1, .9, .5)
        for bad in (response(.1, .9), response(.1, .9, .1, .1), dict(row, error="timeout"),
                    dict(row, input=6001), response(True, .1, .2), response(.1, float("nan"), .1)):
            self.assertIsNone(labels(bad, questions))
        self.assertEqual(labels(row, questions, midpoint=True), ("no", "yes", "unclear"))
        row["response"]["meaning_lost"]["label"] = "no"
        self.assertIsNone(labels(row, questions))

    def test_recovery_only_flips_last_answer(self):
        row = response(.95, .4, .9)
        answers = row["response"]
        answers["recoverable"] = answers.pop("meaning_lost")
        with patch.object(writer, "decision", return_value=row):
            self.assertEqual(audit(self.tape, "d3:4b", self.split, recovery=True)[1],
                             ("yes", "unclear", "no"))

    def test_added_detail_changes_position_without_changing_original(self):
        examples = list(controls())
        self.assertEqual(len({s.name for s, _, _ in examples}), 40)
        for (first, _, a), (last, _, b) in zip(examples[1::5], examples[2::5], strict=True):
            self.assertEqual(first.original, last.original)
            self.assertEqual(first.parts[::-1], last.parts)
            self.assertEqual(a, ("yes", "no", "no"))
            self.assertEqual(b, ("no", "yes", "no"))

    def test_local_rejection_preserves_valid_sibling_even_if_coverage_fails(self):
        case = next(c for c in b10.b8.b6.CASES if c.name == "mixed")
        prior, _ = b10.b8.compare(writer.Recording(b10.b8.FIXTURE), (case,))
        base = next(r for r in prior if r["arm"] == "direct")
        with patch.object(writer, "decision", return_value=response(.1, .95, .9)) as mock:
            row = b10.reviewed(case, base, self.tape, "d3:4b", False)
        mock.assert_called_once()
        self.assertTrue(row["state_match"])
        self.assertEqual(row["accepted"], 1)
        self.assertEqual(row["matched"], 1)
        with patch.object(writer, "decision", return_value=response(.4, .9, .1)):
            deferred = b10.reviewed(case, base, self.tape, "d1:3b", False)
            veto = b10.reviewed(case, base, self.tape, "d1:3b", False, veto_only=True)
        self.assertEqual(deferred["accepted"], 0)
        self.assertTrue(veto["state_match"])
        with patch.object(writer, "decision", return_value=response(.1, .1)):
            row = b10.reviewed(case, base, self.tape, "mock", False, veto_only=True)
        self.assertEqual(row["status"], "unchecked")
        self.assertEqual(row["accepted"], 0)

    def test_recorded_calls_match_inputs_without_inference(self):
        tape = writer.Recording(b10.FIXTURE)
        for model in b10.MODELS:
            for recovery, fresh, count in ((False, False, 40), (True, False, 40), (True, True, 16)):
                checks, rows = b10.compare(tape, model, recovery=recovery, fresh=fresh)
                self.assertEqual(len(checks), count)
                self.assertTrue(all(c["answers"] and len(c["answers"]) == len(c["gold"])
                                    for c in checks))
                self.assertEqual(sum(r["calls"] for r in rows), 0 if recovery else 39)
                self.assertTrue(all(r["answers"] for r in rows if r["calls"]))
        self.assertEqual(len(tape.rows), 270)
