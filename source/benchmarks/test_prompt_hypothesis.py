"""Offline checks for a shared diagnosis and blinded tests of the resulting edits."""
import json
import unittest
from unittest.mock import patch

from benchmarks import prompt_hypothesis as run
from benchmarks import prompt_interpret as study


class HypothesisTests(unittest.TestCase):
    def test_bad_evidence_or_invalid_reply(self):
        grade = dict.fromkeys(study.RUBRIC, 3)
        example = ("Read.", "One passage.", dict(quote="One passage.", reading="A", alternative="B"))
        for grades in ([], [{}], [dict(grade, depth=0)], [dict(grade, nuance=True)]):
            with self.subTest(grades=grades), self.assertRaises(ValueError):
                study.diagnose(self.fail, "test", *example, grades)
        for reply in (dict(analysis="Weak"), dict(analysis=" ", hypothesis="Fix"),
                      dict(analysis="Weak", hypothesis=4), dict(analysis="Weak", hypothesis="Fix", extra=0)):
            with self.subTest(reply=reply), self.assertRaises(ValueError):
                study.diagnose(lambda *_: json.dumps(reply), "test", *example, [grade])

    def test_same_hint_for_every_writer(self):
        hint = dict(analysis="KPI observation", hypothesis="Proposed intervention")
        source = run.hybrid.replay(study.FIXTURES / "hybrid.json")
        for mode in (run.MODE, run.HYBRIDS):
            calls = {}

            def record(label, body):
                self.assertNotIn(label, calls)
                calls[label] = body
                if label.startswith("diagnose/"):
                    return json.dumps(hint)
                if "/write/" in label:
                    return json.dumps(dict(reasoning="Brief", new_system_prompt="Read.", confidence=4))
                if "/worker/" in label:
                    return json.dumps(dict(quote="two words", reading="One", alternative="Two"))
                return json.dumps({side: dict.fromkeys(study.RUBRIC, 3) for side in "AB"})

            result = run.experiment(record, mode)
            if mode == run.MODE:
                self.assertEqual(result["hint"], hint)
                diagnosis = calls["diagnose/hybrid"]
                self.assertEqual(diagnosis["format"], study.DIAGNOSIS)
                evidence = json.loads(diagnosis["messages"][1]["content"])
                self.assertEqual(evidence["system_prompt"], source["proposal"]["new_system_prompt"])
                row = source["cases"]["replay"]
                self.assertEqual(evidence["output"], row["answers"]["hybrid"])
                expected = [g["hybrid"] for check in row["checks"].values() for g in check["grades"]]
                self.assertEqual(evidence["grades"], expected)
                self.assertEqual(evidence["rubric"], study.RUBRIC)
                self.assertEqual(evidence["input"], result["input"])
            else:
                self.assertNotIn("diagnose/hybrid", calls)
                original = run.replay(study.FIXTURES / "hypothesis.json")
                self.assertEqual(result["hint"], original["hint"])
            self.assertNotEqual(result["input"], result["test_input"])
            writers = {"hybrid", "deduplicate"} if mode == run.HYBRIDS else {"revise", "diverge", "tweak"}
            self.assertEqual(set(result["results"]), writers)
            for name in writers:
                plain, guided = [calls[f"{arm}/write/{name}"] for arm in ("plain", "guided")]
                self.assertEqual(plain["options"], guided["options"])
                payload = json.loads(guided["messages"][1]["content"])
                self.assertEqual(payload.pop("hint"), result["hint"])
                self.assertNotIn("grades", payload)
                self.assertNotIn(result["test_input"], str(payload))
                raw = plain["messages"][1]["content"]
                if name == "deduplicate":
                    self.assertEqual(payload["concatenated_prompts"], raw)
                else:
                    self.assertEqual(payload, json.loads(raw))
            for label, body in calls.items():
                if not label.startswith("guided/"):
                    for value in result["hint"].values():
                        self.assertNotIn(value, str(body))

    def test_recorded_comparison(self):
        with patch.object(run.ab, "ollama", side_effect=AssertionError("unexpected network")):
            trial = run.replay(study.FIXTURES / "hypothesis.json")
            hybrids = run.replay(study.FIXTURES / "hypothesis_hybrids.json")
        self.assertEqual(set(trial["hint"]), {"analysis", "hypothesis"})
        self.assertEqual(hybrids["hint"], trial["hint"])
        for comparison in (trial, hybrids):
            for result in comparison["results"].values():
                self.assertEqual(set(result["answers"]), {"plain", "guided"})
                self.assertEqual(len(result["check"]["grades"]), 2)
