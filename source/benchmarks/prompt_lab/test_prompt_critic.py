"""Check exactly what the critic sees and where its criticism goes."""
import json
import unittest
from unittest.mock import patch

from benchmarks.prompt_lab import prompt_critic as run
from benchmarks.prompt_lab import prompt_interpret as study


class CriticTests(unittest.TestCase):
    def test_six_views_of_the_same_prompt(self):
        calls = {}

        def record(label, body):
            calls[label] = body
            return json.dumps(dict(criticism="The premise is unsupported."))

        source = run.trial.replay(study.FIXTURES / "hypothesis.json")
        expected = {
            "prompt": [],
            "input": ["input"],
            "output": ["input", "output"],
            "grades": ["input", "output", "grades"],
            "full": ["input", "output", "grades", "hypothesis"],
            "hypothesis": ["hypothesis"],
        }
        critiques = run.experiment(record, run.VIEWS)
        self.assertEqual(set(critiques), set(expected))
        for mode, keys in expected.items():
            body = calls[f"critic/{mode}"]
            self.assertEqual(body["format"], study.CRITICISM)
            self.assertEqual(body["messages"][0]["content"], study.CRITIC)
            data = json.loads(body["messages"][1]["content"])
            evidence = dict(system_prompt=source["prompt"])
            for key in keys:
                evidence[key] = source["hint"][key] if key == "hypothesis" else source[key]
            self.assertEqual(data, evidence)
            self.assertEqual(body["options"], calls["critic/prompt"]["options"])

    def test_missing_or_unexpected_evidence(self):
        for mode in ("unknown", "input", "output", "grades", "full", "hypothesis"):
            with self.subTest(mode=mode), self.assertRaises(ValueError):
                study.criticize(self.fail, "test", mode, "Read.")
        for grades in ([], [{}], [dict.fromkeys(study.RUBRIC, 6)]):
            with self.assertRaises(ValueError):
                study.criticize(self.fail, "test", "grades", "Read.", passage="Passage",
                                answer="Output", grades=grades)
        with self.assertRaises(ValueError):
            study.criticize(self.fail, "test", "hypothesis", "Read.", hypothesis={"analysis": "Hidden"})

    def test_criticism_contract(self):
        for obj in ({}, {"criticism": " "}, {"criticism": False}, {"criticism": "Weak", "prompt": "X"}):
            with self.subTest(obj=obj), self.assertRaises(ValueError):
                study.criticize(lambda *_: json.dumps(obj), "test", "prompt", "Read.")

    def test_only_writers_receive_the_selected_criticism(self):
        critiques = run.replay(study.FIXTURES / "critic_views.json")
        baseline = run.trial.replay(study.FIXTURES / "explanation.json")
        for mode, criticism in critiques.items():
            calls = {}

            def record(label, body):
                calls[label] = body
                if label.startswith("write/"):
                    return json.dumps(dict(reasoning="Brief", new_system_prompt="Read.", confidence=3))
                if "/worker/" in label:
                    return json.dumps(dict(quote="two words", reading="One", alternative="Two"))
                return json.dumps({side: dict.fromkeys(study.RUBRIC, 3) for side in "AB"})

            result = run.experiment(record, mode)
            self.assertEqual(len(calls), 20)
            self.assertEqual(set(result["proposals"]), {"revise", "diverge", "tweak", "hybrid", "deduplicate"})
            expected = {**baseline["hint"], **criticism}
            for writer in result["proposals"]:
                payload = json.loads(calls[f"write/{writer}"]["messages"][1]["content"])
                self.assertEqual(payload["hint"], expected)
                self.assertNotIn(result["test_input"], str(payload))
            for label, body in calls.items():
                if not label.startswith("write/"):
                    self.assertNotIn(criticism["criticism"], body["messages"][1]["content"])
                    self.assertNotIn("criticism", body["messages"][0]["content"])

    def test_recorded_comparison(self):
        with patch.object(run.ab, "ollama", side_effect=AssertionError("unexpected network")):
            trial = run.replay(study.FIXTURES / "critic_grades.json")
            views = run.replay(study.FIXTURES / "critic_views.json")
            baseline = run.trial.replay(study.FIXTURES / "explanation.json")
        self.assertEqual(trial["view"], "grades")
        self.assertEqual(trial["hint"], {**baseline["hint"], **views["grades"]})
        for writer, result in trial["results"].items():
            self.assertEqual(result["answers"]["explained"],
                             baseline["results"][writer]["answers"]["explained"])
            self.assertEqual(len(result["check"]["grades"]), 2)
