"""Offline checks for two-parent prompt synthesis and comparison."""
import json
import unittest
from unittest.mock import patch

from benchmarks.prompt_lab import prompt_hybrid as run


def simulate(*, lose=None, invalid=False, copy=False):
    requests = {}

    def call(label, body):
        requests[label] = body
        case, role, *rest = label.split("/")
        user = body["messages"][1]["content"]
        if case == "write":
            candidate = json.loads(user)["parent_a"] if copy else "Combined instructions."
            return json.dumps(dict(reasoning="A adds evidence. B challenges it.",
                                   new_system_prompt=candidate, confidence=5 if lose else 1))
        if role == "worker":
            name = rest[0]
            quote = " ".join(user.split()[:3])
            if invalid and name == "hybrid":
                quote = "absent phrase"
            return json.dumps(dict(quote=quote, reading=name, alternative="Other reading."))
        pair = json.loads(user)
        winner = rest[0] if lose == (case, rest[0]) else "hybrid"
        return json.dumps({side: dict.fromkeys(run.study.RUBRIC,
                                              4 if pair[side]["reading"] == winner else 3)
                           for side in "AB"})

    return run.experiment(call, run.MODE), requests


class HybridTests(unittest.TestCase):
    def test_require_distinct_parents(self):
        for first, second in (("", "b"), ("a", " "), (None, "b"), ("a b", " a  b ")):
            with self.subTest(first=first, second=second), self.assertRaises(ValueError):
                run.hybrid(self.fail, first, second)

    def test_custom_task(self):
        review = dict(reasoning="Complementary checks.", new_system_prompt="Check both.", confidence=3)

        def call(label, body):
            self.assertEqual(body["format"], run.study.REVISION)
            self.assertEqual(json.loads(body["messages"][1]["content"]),
                             dict(parent_a="First", parent_b="Second"))
            return json.dumps(review)

        self.assertEqual(run.hybrid(call, "First", "Second"), review)

    def test_deduplicate_receives_just_concatenated_text(self):
        first = "Use evidence.\nKeep the quote."
        second = "Keep the quote. Include the attribution."
        review = dict(reasoning="The quote rule repeats.",
                      new_system_prompt="Use evidence. Keep the quote. Include the attribution.",
                      confidence=4)

        def call(label, body):
            self.assertEqual(label, "write/deduplicate")
            self.assertEqual(body["format"], run.study.REVISION)
            self.assertEqual(body["messages"][0]["content"], run.DEDUPLICATE)
            self.assertEqual(body["messages"][1]["content"], first + "\n\n" + second)
            return json.dumps(review)

        result = run.hybrid(call, first, second, task="Hidden task", deduplicate=True)
        self.assertEqual(result, review)

    def test_deduplication_reuses_all_three_controls(self):
        with patch.object(run.ab, "ollama", side_effect=AssertionError("unexpected network")):
            original = run.replay(run.study.FIXTURES / "hybrid.json")
            trial = run.replay(run.study.FIXTURES / "hybrid_deduplicate.json")
        self.assertEqual(trial["parents"], original["parents"])
        self.assertEqual(set(trial["proposal"]), {"reasoning", "new_system_prompt", "confidence"})
        for case, row in trial["cases"].items():
            controls = original["cases"][case]["answers"]
            self.assertEqual(set(row["checks"]), set(controls))
            for name, response in controls.items():
                self.assertEqual(row["answers"][name], response)
                check = row["checks"][name]
                self.assertEqual([list(grade) for grade in check["grades"]],
                                 [[name, "deduplicated"], ["deduplicated", name]])

    def test_separate_writer_worker_and_judge(self):
        result, calls = simulate()
        self.assertEqual(len(calls), 15)
        self.assertTrue(result["accepted"])
        writer = calls["write/hybrid"]
        self.assertEqual(json.loads(writer["messages"][1]["content"]),
                         dict(task=run.study.TASK, parent_a=result["parents"]["SP1"],
                              parent_b=result["parents"]["SP4"]))
        for case, row in result["cases"].items():
            worker = calls[f"{case}/worker/hybrid"]
            self.assertEqual(worker["messages"][0]["content"], result["proposal"]["new_system_prompt"])
            self.assertEqual(set(row["checks"]), {"SP1", "SP4"})
            for parent in result["parents"]:
                for left, right in ((parent, "hybrid"), ("hybrid", parent)):
                    judge = calls[f"{case}/vs/{parent}/A={left}"]
                    self.assertEqual(json.loads(judge["messages"][1]["content"]),
                                     dict(passage=worker["messages"][1]["content"],
                                          A=row["answers"][left], B=row["answers"][right]))

    def test_must_outperform_both_parents_on_every_passage(self):
        for parent in ("SP1", "SP4"):
            for case in ("restart", "replay"):
                result, _ = simulate(lose=(case, parent))
                self.assertFalse(result["accepted"])
        self.assertFalse(simulate(invalid=True)[0]["accepted"])
        self.assertFalse(simulate(copy=True)[0]["accepted"])

    def test_replay(self):
        with patch.object(run.ab, "ollama", side_effect=AssertionError("unexpected network")):
            result = run.replay(run.study.FIXTURES / "hybrid.json")
        self.assertEqual(set(result["proposal"]), {"reasoning", "new_system_prompt", "confidence"})
        self.assertEqual(set(result["cases"]), {"restart", "replay"})
