"""Offline regression tests for the language prompt experiment."""
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from benchmarks.prompt_lab import prompt_ab as ab
from benchmarks.prompt_lab import prompt_ab_judges as judges
from benchmarks.prompt_lab import prompt_language as lang
from benchmarks.prompt_lab import prompt_language_judges as review


class LanguageTests(unittest.TestCase):
    def test_formats(self):
        for text, expected in (("Did you call?\n\n- Missing question mark", "markdown"),
                               ('{"answer":"Did you call?","issues":["Missing question mark"]}', "json")):
            self.assertEqual(lang.parse(text), dict(format=expected, answer="Did you call?",
                                                   issues=["Missing question mark"]))
        self.assertEqual(lang.parse("No change.")["issues"], [])
        for raw in ("", "Answer\ntext", "```json\n{}\n```", "A\n- a\n- b\n- c\n- d",
                    '{"answer":"A","issues":[3]}', '{"answer":false,"issues":[]}', '{"answer":"hi"}'):
            with self.subTest(raw=raw):
                self.assertIn("error", lang.score("subject", "A", "A", raw))

    def test_answer_before_explanation(self):
        source, key = lang.CASES["punctuation"]["direct"]
        row = lang.score("punctuation", source, key, "Where is the station.\n- Direct question")
        self.assertFalse(row["correct"])
        self.assertTrue(row["preserved"])
        self.assertFalse(lang.score("punctuation", source, key, "Where is a station?")["preserved"])
        source, key = lang.CASES["subject"]["fronted"]
        self.assertFalse(lang.score("subject", source, key, "The dog")["correct"])
        self.assertFalse(lang.score("subject", source, key, "the gate")["correct"])
        self.assertTrue(lang.score("subject", source, key, "the dog")["correct"])

    def test_isolation(self):
        requests = {}

        def call(label, body):
            requests[label] = body
            return label if label.count("/") == 1 else "Example"

        lang.experiment(call, "language")
        self.assertEqual(len(requests), 40)
        for task, cases in lang.CASES.items():
            first, second = [requests[f"{task}/{arm}"] for arm in ("SP1", "SP2")]
            self.assertEqual(first["messages"], second["messages"])
            self.assertEqual(first["messages"][1]["content"], lang.TASKS[task] + "\n" + lang.FORMAT)
            self.assertLess(first["options"]["temperature"], second["options"]["temperature"])
            for case, (source, _) in cases.items():
                direct = requests[f"{task}/{case}/direct"]
                self.assertEqual(direct["messages"][0]["content"], first["messages"][1]["content"])
                for arm in ("SP1", "SP2"):
                    worker = requests[f"{task}/{case}/{arm}"]
                    self.assertEqual(worker["options"], direct["options"])
                    self.assertEqual(worker["messages"], [
                        dict(role="system", content=f"{task}/{arm}"), dict(role="user", content=source)])

    def test_batches(self):
        def fake(path, body=None):
            if path == "tags":
                return {"models": [{"name": ab.MODEL, "digest": "test"}]}
            if path == "version":
                return {"version": "test"}
            return {"message": {"content": "Answer"}}

        with tempfile.TemporaryDirectory() as tmp, patch.object(ab, "ollama", fake), \
                patch.object(ab.time, "sleep") as pause, patch("sys.stderr"):
            file = Path(tmp) / "trial.json"
            live = ab.run(file, "language", runner=lang.experiment, max_calls=40)
            self.assertEqual(pause.call_count, 3)
            pause.assert_called_with(60)
            self.assertEqual(live, lang.replay(file))
            with self.assertRaises(FileExistsError):
                ab.run(file, "language", runner=lang.experiment, max_calls=40)

    def test_blind_controls(self):
        results = lang.experiment(lambda *_: "A", "language")
        for task, case, pair in review.pairs(results):
            if "exact" in pair:
                self.assertEqual(pair["exact"]["answer"], lang.CASES[task][case][1])
                self.assertNotEqual(pair["wrong"]["answer"], pair["exact"]["answer"])
                self.assertEqual(pair["exact"]["issues"], pair["wrong"]["issues"])
            for entry in pair.values():
                self.assertEqual(set(entry), {"answer", "issues"})

    def test_strict_and_content_are_separate(self):
        fenced = '```json\n{"answer":"the dog","issues":["A phrase precedes it."]}\n```'
        row = lang.score("subject", "Near the gate, the dog slept.", "the dog", fenced)
        self.assertFalse(row["correct"])
        self.assertEqual(row["inside_fence"]["answer"], "the dog")
        clean = lang.score("punctuation", "All set.", "All set.", "All set.\n- No issues.")
        self.assertTrue(clean["correct"])
        self.assertFalse(clean["issue_count_ok"])

    def test_frozen_workers(self):
        with patch.object(ab, "ollama", side_effect=AssertionError("unexpected network")):
            result = lang.replay(judges.FIXTURES / "prompt_language.json")
            counts = lang.totals(result)
            self.assertEqual([r["correct"] for r in counts["punctuation"].values()], [5, 6, 6])
            self.assertEqual([r["correct"] for r in counts["subject"].values()], [6, 3, 3])
            self.assertEqual(counts["punctuation"]["SP1"]["answer_and_list"], 5)
            structured = ab.replay(judges.FIXTURES / "prompt_language_json.json", runner=lang.structured)
            self.assertEqual(len(structured), 6)
            self.assertTrue(all(r["correct"] and r["format"] == "json" for r in structured.values()))

    def test_schema_is_only_change(self):
        original = {}

        def capture(label, body):
            original[label] = body
            return "Prompt"

        lang.experiment(capture, "language")
        with patch.object(lang, "replay", return_value={"subject": {"prompts": {"SP2": "Prompt"}}}):
            def check(label, body):
                self.assertEqual(body.pop("format")["type"], "object")
                self.assertEqual(body, original[label])
                return '{"answer":"A","issues":[]}'

            lang.structured(check, "language-json")

    def test_frozen_grades(self):
        with patch.object(ab, "ollama", side_effect=AssertionError("unexpected network")), \
                patch.object(judges, "ask_model", side_effect=AssertionError("unexpected network")):
            gemma = ab.replay(judges.FIXTURES / "prompt_language_grades.json", runner=review.grade)
            decisions = judges.summarize(judges.FIXTURES / "prompt_language_decisions.jsonl",
                                         cases=review.trials, items=review.ITEMS)
        self.assertEqual(len(gemma), 4)
        self.assertEqual(len(decisions), 8)
        trials = list(review.trials())
        for (_, forward), (_, reverse) in zip(trials[::2], trials[1::2]):
            self.assertEqual(set(forward), {"task", "source", "A", "B"})
            self.assertEqual(reverse, dict(forward, A=forward["B"], B=forward["A"]))
            for side in "AB":
                self.assertEqual(set(forward[side]), {"answer", "issues"})
