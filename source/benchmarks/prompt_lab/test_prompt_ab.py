"""No database, model or network required."""
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from benchmarks.prompt_lab import prompt_ab as ab


class PromptABTests(unittest.TestCase):
    def test_numeric_only(self):
        for text in ('{"heights": [0,1,2,3,4,5,6,true]}', '{"heights": [1]}',
                     '{"heights": [0,1,2,3,4,5,6,8]}',
                     '{"heights": [0,1,2,3,4,5,6,"7"]}',
                     '{"heights": [0,1,2,3,4,5,6,7], "extra": "text"}'):
            with self.subTest(text=text), self.assertRaises(ValueError):
                ab.heights(text)

    def test_reference(self):
        self.assertEqual(ab.reference(ab.CASES["primary"]), [2, 4, 1, 7, 3, 5, 0, 2])
        self.assertEqual(ab.reference(ab.CASES["repeat_values"]), [7, 2, 2, 5, 0, 6, 4, 7])
        self.assertEqual(ab.reference([-7, -6, 0, 7]), [0, 1, 4, 7])

    def test_no_cross_talk(self):
        requests = {}

        def call(label, body):
            requests[label] = body
            if label in ab.TEMPERATURES:
                return f"Fresh instructions for {label}"
            if "/O" in label:
                height = 1 if label.endswith("1") else 2
                return json.dumps({"heights": [height] * 8})
            pair = json.loads(body["messages"][1]["content"])
            return json.dumps({side: dict.fromkeys(ab.AXES, pair[side][0]) for side in "AB"})

        result = ab.experiment(call)
        self.assertEqual(len(requests), 10)
        self.assertEqual(requests["SP1"]["messages"], requests["SP2"]["messages"])
        self.assertLess(requests["SP1"]["options"]["temperature"],
                        requests["SP2"]["options"]["temperature"])
        for case, values in ab.CASES.items():
            first, second = [requests[f"{case}/O{i}"] for i in (1, 2)]
            self.assertEqual(first["options"], second["options"])
            for i, body in enumerate((first, second), 1):
                self.assertEqual(body["messages"], [
                    {"role": "system", "content": f"Fresh instructions for SP{i}"},
                    {"role": "user", "content": json.dumps(values)},
                ])
            for name in ab.TEMPERATURES:
                self.assertNotIn("SP", json.dumps(requests[f"{case}/A={name}"]))
            self.assertEqual(result["cases"][case]["verdict"], "SP2")

    def test_position_bias_and_invalid_grade(self):
        scores = dict(A=dict.fromkeys(ab.AXES, 5), B=dict.fromkeys(ab.AXES, 2))
        outputs = dict(SP1=[1] * 8, SP2=[2] * 8)
        pair = ab.compare(lambda *_: json.dumps(scores), "case", ab.CASES["primary"], outputs)
        self.assertEqual(pair["verdict"], "inconclusive")
        self.assertEqual(ab.verdict(dict(SP1=[1] * 8, SP2=[1] * 8), pair["grades"]), "tie")
        for bad in (False, 0, 6, 3.5, "1"):
            scores["A"]["scale"] = bad
            with self.assertRaises(ValueError):
                ab.ratings(json.dumps(scores), tuple(outputs))

    def test_recordings_replay_offline(self):
        fixtures = Path(__file__).with_name("fixtures")
        with patch.object(ab, "ollama", side_effect=AssertionError("unexpected network")):
            pilot = ab.replay(fixtures / "prompt_ab_pilot.json")
            self.assertEqual(pilot["cases"]["primary"]["verdict"], "tie")
            baseline = ab.replay(fixtures / "prompt_ab_baseline.json")
            for case, row in baseline["cases"].items():
                self.assertEqual(row["absolute_error"], pilot["cases"][case]["absolute_error"]["SP1"])
            method = ab.replay(fixtures / "prompt_ab_method.json")
            self.assertEqual(method["cases"]["primary"]["least_error"], "SP1")
            self.assertEqual(method["cases"]["primary"]["absolute_error"], {"SP1": 7, "SP2": 10})
            keyed = ab.replay(fixtures / "prompt_ab_regrade.json")
            for group in ("cases", "controls"):
                for case, row in method[group].items():
                    self.assertEqual(row["outputs"], keyed[group][case]["outputs"])
        with tempfile.TemporaryDirectory() as tmp:
            bad = Path(tmp) / "changed.json"
            tape = json.loads((fixtures / "prompt_ab_pilot.json").read_text())
            tape["calls"][0]["response"] += " changed"
            bad.write_text(json.dumps(tape))
            with self.assertRaisesRegex(ValueError, "changed request"):
                ab.replay(bad)

    def test_judge_requires_agreement(self):
        pair = dict(SP1=[0] * 8, SP2=[1] * 8)
        better_first = {"SP1": dict.fromkeys(ab.AXES, 5), "SP2": dict.fromkeys(ab.AXES, 2)}
        tied = {name: dict.fromkeys(ab.AXES, 3) for name in pair}
        self.assertEqual(ab.verdict(pair, [better_first, better_first]), "SP1")
        self.assertEqual(ab.verdict(pair, [better_first, tied]), "inconclusive")
        self.assertEqual(ab.verdict(pair, [tied, tied]), "tie")
