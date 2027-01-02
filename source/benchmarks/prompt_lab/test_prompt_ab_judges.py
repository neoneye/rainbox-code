"""Offline checks for the System One crossover experiment."""
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from benchmarks.prompt_lab import prompt_ab_judges as judges

TAPE = judges.FIXTURES / "prompt_ab_judges.jsonl"


class DecisionJudgeTests(unittest.TestCase):
    def test_blind_and_keyed_pairs(self):
        trials = list(judges.trials())
        self.assertEqual(len(trials), 24)
        for i in range(0, len(trials), 4):
            (_, forward), (_, reverse), (_, keyed), (_, swapped) = trials[i:i+4]
            self.assertEqual(set(forward), {"task", "measurements", "A", "B"})
            self.assertEqual(reverse, dict(forward, A=forward["B"], B=forward["A"]))
            answer = judges.ab.reference(forward["measurements"])
            self.assertEqual(keyed, dict(forward, correct_heights=answer))
            self.assertEqual(swapped, dict(reverse, correct_heights=answer))

    def test_frozen_votes(self):
        with patch.object(judges, "ask_model", side_effect=AssertionError("unexpected network")):
            results = judges.summarize(TAPE)
        for model in judges.MODELS:
            for keyed in (False, True):
                pair = results["primary", model, keyed]
                self.assertEqual(pair["votes"], ["SP1", "SP2"])
                self.assertEqual(pair["direct"], "inconclusive")
                self.assertEqual(pair["gated_direct"], "abstain")
            blind = results["shifted", model, False]
            self.assertEqual(blind["direct"], "shifted")
            self.assertEqual(blind["likert"], "shifted")
            self.assertEqual(results["shifted", model, True]["likert"], "exact")
        self.assertEqual(results["primary", "d1:3b", False]["likert"], "SP2")
        self.assertEqual(results["primary", "d3:4b", False]["likert"], "inconclusive")

    def test_incomplete_or_reordered_recording(self):
        lines = TAPE.read_text().splitlines()
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "bad.jsonl"
            for rows in (lines[:-1], lines[::-1]):
                path.write_text("\n".join(rows))
                with self.assertRaises(ValueError):
                    judges.summarize(path)
            first = json.loads(lines[0])
            first["probabilities"]["prefer"]["A"] = 2
            path.write_text(json.dumps(first))
            with self.assertRaisesRegex(ValueError, "Bad probabilities"):
                judges.summarize(path)
