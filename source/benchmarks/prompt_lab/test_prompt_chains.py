"""Offline checks for same-generation descendants and budgeted D3 decisions."""
import json
import unittest

from benchmarks.prompt_lab import prompt_chains as chain
from benchmarks.prompt_lab import prompt_three as three


def probs(a, b, tie=0.1, garbage=0.1):
    return {k: dict(A=a, B=b, tie=tie, garbage=garbage) for k in chain.pairs.AXES}


def simulate(limit, *, five_starts=True):
    labels = []

    def call(label, body):
        labels.append(label)
        if label.startswith("d3/"):
            return json.dumps(dict(probabilities=probs(.6, .2)))
        if "/writer" in label:
            return json.dumps(dict(change="edit", prompt=f"Explore {label}"))
        if label.endswith("/grade"):
            score = 1 if label.startswith(("n2/", "n4/")) else 4
            return json.dumps(dict.fromkeys(three.gen.study.RUBRIC, score))
        if "/worker" in label:
            return "answer"
        return json.dumps(dict(feedback="hint"))

    result = three._search(call, progress=lambda s: None, max_calls=limit, max_nodes=100,
                           policy=chain, five_starts=five_starts)
    return result, labels


class ChainTests(unittest.TestCase):
    def test_follow_even_low_scores(self):
        r, _ = simulate(150, five_starts=False)
        for i, move in ((2, "generalize"), (4, "wild")):
            middle, child = r["nodes"][i:i+2]
            self.assertEqual(middle["move"], move)
            self.assertEqual(child["follow_up"], i)
            self.assertEqual(child["parents"][0], i)
            self.assertIn(child["move"], chain.FOLLOW)
            self.assertEqual(child["tests"].keys(), middle["tests"].keys())
            self.assertEqual(child["generation"], middle["generation"])
            self.assertTrue({i, i+1} <= set(r["rounds"][0]["evaluated"]))

    def test_boundary_includes_d3_and_replay(self):
        first, prefix = simulate(150)
        second, full = simulate(300)
        self.assertEqual(len(prefix), first["calls"])
        self.assertEqual(len(full), second["calls"])
        self.assertEqual((len(prefix), len(full)), (150, 300))
        self.assertEqual(prefix, full[:150])
        self.assertTrue(any(label.startswith("d3/") for label in prefix))
        self.assertTrue(first["rounds"][0]["complete"])
        self.assertFalse(first["rounds"][-1]["complete"])
        self.assertEqual(first["rounds"][0]["evaluated"], [1, 2, 3, 4, 5])
        self.assertEqual(len(first["rounds"][0]["elite"]), 4)
        self.assertEqual(first["rounds"][1]["parents"], first["rounds"][0]["elite"])
        self.assertEqual(first["nodes"][7]["follow_up"], 6)
        self.assertEqual(first["nodes"][9]["follow_up"], 8)

    def test_order_and_garbage(self):
        self.assertAlmostEqual(chain.share(probs(.6, .2), probs(.6, .2)), .5)
        self.assertGreater(chain.share(probs(.45, .35), probs(.35, .45)), .5)
        self.assertIsNone(chain.share(probs(.1, .1, .1, .7), probs(.2, .6)))
        self.assertIsNone(chain.share({}, {}))

    def test_only_first_and_cutoff(self):
        def resolve(scores):
            nodes = [dict(id=i, prompt=f"word {i}", tests={
                str(t): dict(total=s, answer=str(i)) for t in range(3)}) for i, s in enumerate(scores)]
            current = dict(evaluated=list(range(len(scores))), batch=[0, 1, 2], generation=1)
            calls = []

            def call(label, body):
                calls.append(label)
                state = body["state"]
                ballot = probs(.6, .2) if state["A"] > state["B"] else probs(.2, .6)
                return json.dumps(dict(probabilities=ballot))

            selected = chain.resolve(call, nodes, current, ["x"]*3, lambda s: None)
            return selected, len(calls)
        self.assertEqual(resolve([25, 24, 24, 23, 22, 22]), ([0, 1, 2, 3], 0))
        self.assertEqual(resolve([25, 25, 24, 23, 23]), ([1, 0, 2, 4], 12))
