"""Small deterministic substitute for model calls. No local inference."""
from contextlib import redirect_stdout
import io
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch

from benchmarks.prompt_lab import prompt_ab as ab
from benchmarks.prompt_lab import prompt_interpret as study
from benchmarks.prompt_lab import prompt_tree as tree


def reply(label, body):
    system, user = [m["content"] for m in body["messages"]]
    if system == tree.WRITE:
        data = json.loads(user)
        assert "passage" not in data and "answer" not in data
        return {key: f"Explore {label} {key}" for key in data["mutations"]}
    if system == study.DIAGNOSE:
        return dict(analysis="Weak", hypothesis="Check the link")
    if system == study.EXPLAIN:
        return dict(what_is_going_on="Evidence")
    if system == study.CRITIC:
        return dict(criticism="Look again")
    rating = dict.fromkeys(study.RUBRIC, 3)
    if system == tree.JUDGE:
        return rating
    if system == study.JUDGE:
        return dict(A=rating, B=rating)
    assert system.endswith(study.TASK)
    return dict(quote=" ".join(user.split()[:3]), reading=system[:20], alternative="Maybe")


def simulated(label, body):
    return json.dumps(reply(label, body))


class SearchTest(unittest.TestCase):
    def test_tree(self):
        result = tree.search(simulated, progress=lambda s: None)
        nodes = result["nodes"]
        self.assertEqual(len(nodes), 108)
        self.assertEqual(len({n["prompt"] for n in nodes}), 108)
        self.assertEqual(nodes[0]["prompt"], study.TASK)
        self.assertEqual([n["move"] for n in nodes[1:4]], ["repair", "vague", "reword"])
        for n in nodes[1:]:
            self.assertLess(n["parent"], n["id"])
            self.assertEqual(n["depth"], nodes[n["parent"]]["depth"] + 1)
        self.assertEqual([n["parent"] for n in nodes[100:]],
                         [i for i in result["survivors"] for _ in range(2)])
        self.assertEqual(len(set(result["best"])), 4)
        for i in result["best"]:
            self.assertIn("validation", nodes[i])
            self.assertIn("h1", nodes[i])

    def test_guardrails(self):
        self.assertTrue(tree.reject("Try it!", "", {("try", "it")}))
        self.assertTrue(tree.reject("Look at rooms", "", set()))
        self.assertTrue(tree.reject("abc " * 71, "", set()))
        self.assertTrue(tree.reject("Read the text now", "Read the text now!", set()))
        self.assertIsNone(tree.reject("Read it", "", set()))

    def test_validity_first(self):
        def node(score, errors):
            return dict(id=0, prompt="p", search=dict(total=score, errors=errors))
        self.assertGreater(tree.rank(node(7, [])), tree.rank(node(30, ["quote absent"])))

    def test_journal(self):
        def fake(path, body=None):
            if path == "tags":
                return dict(models=[dict(name=ab.MODEL, digest="local")])
            if path == "version":
                return dict(version="test")
            return dict(message=dict(content=simulated(str(mock.call_count), body)))

        with tempfile.TemporaryDirectory() as tmp, redirect_stdout(io.StringIO()), \
                patch.object(ab, "ollama", side_effect=fake) as mock, patch.object(tree.time, "sleep") as sleep:
            folder = Path(tmp)
            result = tree.run(folder, live=True)
            path = folder / "calls.jsonl"
            lines = path.read_text().splitlines(keepends=True)
            self.assertEqual(sleep.call_count, (len(lines) - 1) // 10)
            sleep.assert_called_with(60)
            mock.reset_mock()
            self.assertEqual(tree.run(folder), result)
            mock.assert_not_called()
            path.write_text("".join(lines[:-1]))
            with self.assertRaisesRegex(ValueError, "Incomplete"):
                tree.run(folder)
            self.assertEqual(tree.run(folder, live=True), result)
            self.assertEqual(mock.call_count, 2)  # tags and one missing comparison
            path.write_text(lines[0].replace("n0/worker", "stale"))
            with self.assertRaisesRegex(ValueError, "Request changed"):
                tree.run(folder)

    def test_self_contained_report(self):
        from benchmarks.prompt_lab.prompt_tree_view import render
        import re

        records = []

        def capture(label, body):
            response = simulated(label, body)
            records.append(dict(label=label, body=body, response=response, seconds=0))
            return response

        result = tree.search(capture, progress=lambda s: None)
        html = render(result, records, dict(model="<script>", started="1999"))
        self.assertNotIn("<script>", html)
        self.assertIn("&lt;script&gt;", html)
        self.assertEqual(html.count('<article class="walk"'), 4)
        ids = re.findall(r' id="([^"]+)"', html)
        self.assertEqual(len(ids), len(set(ids)))
        self.assertFalse(set(re.findall(r'href="#([^"]+)"', html)) - set(ids))
        self.assertIn(study.JUDGE.splitlines()[0], html)
        self.assertIn(tree.JUDGE.splitlines()[0], html)
