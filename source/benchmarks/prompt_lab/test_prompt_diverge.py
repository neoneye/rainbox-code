"""Offline checks for controlled prompt diversification."""
import json
import unittest
from unittest.mock import patch

from benchmarks.prompt_lab import prompt_diverge as run


class DivergenceTests(unittest.TestCase):
    def test_controlled_history(self):
        for count in (1, 2, 3):
            calls = {}

            def record(label, body):
                calls[label] = body
                return json.dumps(dict(reasoning="One issue", new_system_prompt=label, confidence=4))

            prompts = ["oldest", "middle", "current"][-count:]
            run.propose(record, prompts, "passage", {"reading": "observation"})
            left, right = calls.values()
            self.assertNotEqual(left["messages"][0], right["messages"][0])
            self.assertEqual(left["messages"][1], right["messages"][1])
            self.assertEqual(left["options"], right["options"])
            self.assertEqual(left["format"], right["format"])
            self.assertEqual(left["format"], run.study.REVISION)
            data = json.loads(right["messages"][1]["content"])
            self.assertEqual(data["earlier_prompts"] + [data["prompt"]], prompts)

    def test_reject_invalid_history_before_inference(self):
        for history in (None, [], ["a"] * 4, "abc", ["  "], ["ok", None]):
            with self.subTest(history=history), self.assertRaises(ValueError):
                run.propose(self.fail, history, "test", {})

    def test_recorded_experiment(self):
        with patch.object(run.ab, "ollama", side_effect=AssertionError("unexpected network")):
            result = run.replay(run.study.FIXTURES / "diverge_three.json")
        self.assertEqual(result["history"], ["SP1", "SP2", "SP3"])
        self.assertEqual(set(result["cases"]), {"restart", "replay"})
        for case in result["cases"].values():
            self.assertEqual(set(case["answers"]), set(run.WRITERS))
            self.assertEqual(len(case["check"]["grades"]), 2)

    def test_fresh_comparison_uses_only_revised_text(self):
        requests = {}

        def respond(label, body):
            requests[label] = body
            if label.startswith("write/"):
                return json.dumps(dict(reasoning="One issue", new_system_prompt=label, confidence=5))
            if "/worker/" in label:
                return json.dumps(dict(quote="two words", reading="one", alternative="two"))
            return json.dumps({side: dict.fromkeys(run.study.RUBRIC, 3) for side in "AB"})

        result = run.experiment(respond, "diverge-v2-3")
        for writer, review in result["proposals"].items():
            self.assertEqual(set(review), {"reasoning", "new_system_prompt", "confidence"})
            body = requests[f"restart/worker/{writer}"]
            self.assertEqual(body["messages"][0]["content"], review["new_system_prompt"])

    def test_tweak_recording(self):
        with patch.object(run.ab, "ollama", side_effect=AssertionError("unexpected network")):
            trial = run.replay(run.study.FIXTURES / "tweak.json")
        self.assertTrue(trial["tiny_edit"])
        self.assertEqual(trial["prompts"]["parent"], run.prior_prompts()[-1])
        self.assertEqual(trial["prompts"]["tweak"], trial["proposals"]["tweak"]["new_system_prompt"])
        for case in trial["cases"].values():
            self.assertEqual(set(case["answers"]), {"parent", "tweak"})
            self.assertEqual(len(case["check"]["grades"]), 2)

    def test_prompts_only(self):
        for count in (1, 2, 3):
            prompts = ["oldest", "middle", "current"][-count:]

            def call(label, body):
                self.assertEqual(label, f"method/{count}")
                request = json.loads(body["messages"][1]["content"])
                self.assertEqual(request, dict(task=run.study.TASK, previous_prompts=prompts))
                return "Try deleting the key sentence."

            result = run.divergent_prompt(call, prompts)
            self.assertEqual(result, "Try deleting the key sentence.\n\n" + run.study.TASK)

    def test_followup(self):
        with patch.object(run.ab, "ollama", side_effect=AssertionError("unexpected network")):
            original = run.replay(run.study.FIXTURES / "diverge_three.json")
            followup = run.replay(run.study.FIXTURES / "diverge_methods.json")
        self.assertEqual(set(followup["prompts"]), {1, 2, 3})
        self.assertTrue(all(p.endswith(run.study.TASK) for p in followup["prompts"].values()))
        for name, result in followup["cases"].items():
            self.assertEqual(result["answers"]["revise"], original["cases"][name]["answers"]["revise"])

    def test_question_prompt(self):
        for count in (1, 2, 3):
            prompts = ["oldest", "middle", "current"][-count:]

            def call(label, body):
                self.assertEqual(label, f"question/{count}")
                self.assertEqual(json.loads(body["messages"][1]["content"]),
                                 dict(task=run.study.TASK, previous_prompts=prompts))
                return json.dumps({"question": "Which constraint gets relaxed first?"})

            text = run.question_prompt(call, prompts)
            self.assertIn("Which constraint gets relaxed first?", text)
            self.assertTrue(text.endswith(run.study.TASK))

    def test_question_recording(self):
        with patch.object(run.ab, "ollama", side_effect=AssertionError("unexpected network")):
            result = run.replay(run.study.FIXTURES / "diverge_question.json")
        self.assertEqual(result["prompts"]["brief"], run.study.TASK)
        self.assertTrue(result["prompts"]["question"].endswith(run.study.TASK))
        for case in result["cases"].values():
            self.assertEqual(set(case["answers"]), {"brief", "question"})
