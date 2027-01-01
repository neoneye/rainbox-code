import json
import random
import unittest
from itertools import combinations, islice

from benchmarks import prompt_three as run


class ThreeTests(unittest.TestCase):
    def simulate(self, truncate=False, **limits):
        labels = []

        def call(label, body):
            labels.append(label)
            if truncate and len(labels) == 1:
                raise run.gen.tree.TruncatedResponse(label)
            if "/writer" in label:
                return json.dumps(dict(change="edit", prompt=f"Explore {label}"))
            if label.endswith("/grade"):
                return json.dumps(dict.fromkeys(run.gen.study.RUBRIC, 4))
            if "/worker" in label:
                self.assertNotIn("format", body)
                return "answer"
            return json.dumps(dict(feedback="hint"))

        result = run.search(call, progress=lambda s: None, **limits)
        self.assertEqual(len(labels), result["calls"])
        return result

    def test_ceiling_including_retries(self):
        r = self.simulate(truncate=True)
        self.assertEqual(r["calls"], 150)
        self.assertEqual(r["stop"], "calls")
        self.assertEqual(self.simulate(max_calls=1, truncate=True)["calls"], 1)
        with self.assertRaises(ValueError):
            self.simulate(max_calls=151)

    def test_node_ceiling(self):
        self.assertEqual(self.simulate(max_nodes=1)["best"], [])
        r = self.simulate(max_nodes=3)
        self.assertEqual(len(r["nodes"]), 3)
        self.assertEqual(r["nodes"][-1]["tests"], {})
        self.assertEqual(r["stop"], "nodes")
        self.assertNotIn(2, r["best"])

    def test_schedule(self):
        for size in (3, 5, 12, 17):
            counts = [0] * size
            for batch in islice(run.batches(range(size), random.Random(12)), 50):
                self.assertEqual(len(set(batch)), 3)
                for i in batch:
                    counts[i] += 1
                self.assertLessEqual(max(counts) - min(counts), 1)

    def test_coverage_and_crosses(self):
        r = self.simulate()
        for row in r["rounds"]:
            self.assertFalse(set(run.gen.TEST).intersection(row["batch"]))
            for i in row["evaluated"]:
                self.assertEqual(run.fitness(r["nodes"][i], row["batch"]), 24)
        self.assertTrue(any(n["move"] == "generalize" and n["generation"] == 2 for n in r["nodes"]))
        pairs = [tuple(n["parents"]) for n in r["nodes"] if len(n["parents"]) == 2]
        self.assertEqual(pairs, list(combinations(r["rounds"][0]["elite"], 2)))
        for n in r["nodes"][1:]:
            batch = r["rounds"][n["generation"] - 1]["batch"]
            for sample in n["exposure"].values():
                self.assertIn(len(sample["texts"]), (1, 2))
                self.assertTrue(set(sample["texts"]) <= set(batch))

    def test_vague_edit_and_weighting(self):
        r = self.simulate()
        edits = [n for n in r["nodes"] if n["move"] == "generalize"]
        self.assertEqual(edits[0]["parents"], [0])
        self.assertEqual(edits[1]["parents"], r["rounds"][0]["elite"][:1])
        self.assertTrue(all(len(n["prompt"].split()) <= 18 for n in edits))
        node = dict(tests={str(i): dict(total=t) for i, t in enumerate((16, 24, 28))})
        self.assertEqual(run.fitness(node, [0, 1, 2]), 21)

    def test_report_omits_incomplete_scores(self):
        from benchmarks.prompt_generations_view import render
        r = self.simulate(max_nodes=3)
        html = render(r, [], dict(model="offline", started="1999"))
        data = json.loads(html.split('id="data">', 1)[1].split('</script>', 1)[0])
        row = data["result"]["rounds"][0]
        self.assertEqual(row["scores"], {"0": 24, "1": 24})
        self.assertEqual(row["ranking"], r["best"] + [2])
