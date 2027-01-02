"""Offline population, crossover and replay checks."""
from itertools import combinations
import json
import unittest

from benchmarks.prompt_lab import prompt_generations as gen


def simulate():
    rows = []
    rating = dict.fromkeys(gen.study.RUBRIC, 3)

    def call(label, body):
        system, user = [m["content"] for m in body["messages"]]
        if system == gen.WRITE:
            response = json.dumps(dict(change="An edit", prompt=f"Try {label}"))
        elif system == gen.JUDGE:
            i = int(label.split("/")[0][1:])
            response = json.dumps(dict.fromkeys(rating, 1 + i % 5))
        elif system.endswith(gen.REVIEW):
            response = json.dumps(dict(feedback="Question the inference"))
        elif system == gen.study.JUDGE:
            response = json.dumps(dict(A=rating, B=rating))
        else:
            assert "format" not in body
            response = f"{system} · {user[:18]} </script>"
        rows.append(dict(label=label, body=body, response=response, seconds=0.1, reason="stop"))
        return response

    return gen.search(call, progress=lambda s: None), rows


class GenerationTests(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.result, cls.rows = simulate()
        cls.nodes = cls.result["nodes"]

    def test_goal_and_whole_prompt_edits(self):
        self.assertEqual(self.nodes[0]["prompt"], "Psychoanalyse the following text.")
        self.assertEqual(len({n["prompt"] for n in self.nodes}), 97)
        for node in self.nodes[1:]:
            self.assertNotIn(gen.GOAL, node["prompt"])
        body = self.rows[0]["body"]
        self.assertEqual(body["messages"][0]["content"], gen.GOAL)
        self.assertNotIn("format", body)

    def test_frozen_generations_and_all_six_pairs(self):
        previous = [0]
        for r in self.result["rounds"]:
            children = [n for n in self.nodes if n["generation"] == r["generation"]]
            self.assertEqual(len(children), 12)
            self.assertEqual(set(r["ranking"]), set(previous + [n["id"] for n in children]))
            self.assertEqual(r["elite"], r["ranking"][:4])
            for i in r["ranking"]:
                self.assertIn(str(r["passage"]), self.nodes[i]["tests"])
            for n in children:
                self.assertTrue(set(n["parents"]) <= set(previous))
            if r["generation"] > 1:
                pairs = [n["parents"] for n in children if len(n["parents"]) == 2]
                self.assertEqual(pairs, [list(t) for t in combinations(previous, 2)])
                self.assertEqual([n["parents"][0] for n in children if len(n["parents"]) == 1], previous)
                self.assertEqual(children[-1]["parents"], [])
            previous = r["elite"]

    def test_blind_diary_only_after_selection(self):
        rows = self.rows
        split = next(i for i, row in enumerate(rows) if row["label"].startswith("blind/"))
        self.assertTrue(all(r["label"].startswith("blind/") for r in rows[split:]))
        self.assertEqual(len(rows[split:]), 26)
        for index in gen.TEST:
            for row in rows[:split]:
                self.assertNotIn(self.result["passages"][index], row["body"]["messages"][1]["content"])
            for match in self.result["blind"][str(index)]["matches"].values():
                self.assertEqual(match["winner"], "tie")
                self.assertEqual(len(match["grades"]), 2)

    def test_truncated_output_retried(self):
        requests = []

        def call(label, body):
            requests.append(body)
            if len(requests) == 1:
                raise gen.tree.TruncatedResponse(label)
            return "Complete"

        self.assertEqual(gen.Worker(call)("worker", gen.GOAL, "input"), "Complete")
        self.assertGreater(requests[1]["options"]["num_predict"], requests[0]["options"]["num_predict"])
        self.assertEqual(requests[1]["messages"], requests[0]["messages"])

    def test_self_contained_report(self):
        from benchmarks.prompt_lab.prompt_generations_view import render
        html = render(self.result, self.rows, dict(model="offline", started="1999"))
        self.assertNotIn("/*BUNDLE*/", html)
        self.assertEqual(html.count("</script>"), 2)
        self.assertIn("Psychoanalyse the following text.", html)
        self.assertIn('"spread":[', html)
