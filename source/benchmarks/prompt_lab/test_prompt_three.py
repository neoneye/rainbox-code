from contextlib import redirect_stdout
from io import StringIO
from itertools import combinations, islice
import json
import random
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

from benchmarks.prompt_lab import prompt_chains, prompt_three as run


class ThreeTests(unittest.TestCase):
    def simulate(self, truncate=False, fail_worker=None, **limits):
        labels = []

        def call(label, body):
            labels.append(label)
            if (truncate and len(labels) == 1) or (fail_worker and label.startswith(fail_worker)):
                raise run.gen.tree.TruncatedResponse(label)
            if label.endswith("/actions"):
                return json.dumps(dict(actions=["one", "two"]))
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

    def test_exhausted_worker_leaves_candidate_unranked(self):
        r = self.simulate(fail_worker="n1/p3/worker")
        self.assertEqual(r["calls"], 150)
        self.assertEqual(len(r["nodes"][1]["tests"]), 2)
        self.assertNotIn(1, r["rounds"][0]["evaluated"])
        self.assertNotIn(1, r["rounds"][0]["elite"])
        self.assertIn(2, r["rounds"][0]["evaluated"])

    def test_node_ceiling(self):
        self.assertEqual(self.simulate(max_nodes=1)["best"], [])
        r = self.simulate(max_nodes=3)
        self.assertEqual(len(r["nodes"]), 3)
        self.assertEqual(r["nodes"][-1]["tests"], {})
        self.assertEqual(r["stop"], "nodes")
        self.assertNotIn(2, r["best"])

    def test_five_independent_writers_precede_all_evaluations(self):
        requests = []

        def write(label, body):
            requests.append(body)
            return json.dumps(dict(change="edit", prompt=f"Explore {label}"))

        r = run.search(write, max_calls=5, progress=lambda s: None)
        self.assertEqual(r["best"], [])
        self.assertEqual(len(requests), 5)
        self.assertEqual(len({b["messages"][0]["content"] for b in requests}), 5)
        for body in requests:
            self.assertEqual(json.loads(body["messages"][1]["content"]), {"goal": run.gen.GOAL})
            self.assertEqual(body["options"], requests[0]["options"])
        self.assertEqual([n["move"] for n in r["nodes"][1:]], list(run.prompt_starts.DIRECTIONS))
        self.assertTrue(all(not n["tests"] for n in r["nodes"]))
        full = self.simulate(max_calls=35)
        first = full["rounds"][0]
        self.assertTrue(first["complete"])
        self.assertEqual(first["evaluated"], [1, 2, 3, 4, 5])
        self.assertEqual(len(first["elite"]), 4)
        self.assertFalse(full["nodes"][0]["tests"])
        for n in full["nodes"][1:]:
            self.assertEqual(set(map(int, n["tests"])), set(first["batch"]))

    def test_duplicate_start_retries_within_budget(self):
        replies = iter(["same words", "Same words!", "new angle"])

        def write(label, body):
            return json.dumps(dict(change="edit", prompt=next(replies)))

        r = run.search(write, max_calls=3, progress=lambda s: None)
        self.assertEqual(r["calls"], 3)
        self.assertEqual(len(r["nodes"]), 3)
        self.assertEqual(r["nodes"][2]["rejected"], 1)
        self.assertEqual(r["nodes"][2]["prompt"], "new angle")

    def test_legacy_recording_still_starts_from_the_scored_goal(self):
        def fake(path, body=None):
            if path == "tags":
                return dict(models=[dict(name=run.gen.ab.MODEL, digest="local")])
            if path == "version":
                return dict(version="test")
            return dict(message=dict(content="answer"))

        with TemporaryDirectory() as folder, redirect_stdout(StringIO()), \
                patch.object(run.gen.ab, "ollama", side_effect=fake):
            directory = Path(folder)
            old = run.gen.tree.run(directory, live=True, runner=lambda call, progress:
                                   run.search(call, progress=progress, max_calls=1, five_starts=False))
            self.assertEqual(old["rounds"][0]["parents"], [0])
            self.assertEqual(run.run(directory), old)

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
            if n["generation"] == 1:
                self.assertNotIn("exposure", n)
                continue
            for sample in n["exposure"].values():
                self.assertIn(len(sample["texts"]), (1, 2))
                self.assertTrue(set(sample["texts"]) <= set(batch))

    def test_vague_edit_and_weighting(self):
        r = self.simulate()
        edits = [n for n in r["nodes"] if n["move"] == "generalize"]
        self.assertEqual(edits[0]["parents"], r["rounds"][0]["elite"][:1])
        self.assertTrue(all(len(n["prompt"].split()) <= 18 for n in edits))
        node = dict(tests={str(i): dict(total=t) for i, t in enumerate((16, 24, 28))})
        self.assertEqual(run.fitness(node, [0, 1, 2]), 21)

    def test_report_omits_incomplete_scores(self):
        from benchmarks.prompt_lab.prompt_generations_view import render
        r = self.simulate(max_calls=18)
        html = render(r, [], dict(model="offline", started="1999"))
        data = json.loads(html.split('id="data">', 1)[1].split('</script>', 1)[0])
        row = data["result"]["rounds"][0]
        self.assertEqual(row["scores"], {"1": 24, "2": 24})
        self.assertEqual(row["ranking"], r["best"] + [3, 4, 5])

    def test_kpi_review_uses_one_ungraded_example_and_only_advises_the_writer(self):
        for move, parents in (("repair", [0]), ("hybrid", [0, 1])):
            calls = {}
            nodes = [dict(prompt=f"parent {i}", tests={
                str(t): dict(answer=f"answer {i} {t}", ratings={"fixed": 5}) for t in range(3)
            }) for i in range(2)]

            def call(label, body):
                calls[label] = json.loads(body["messages"][1]["content"])
                if label.endswith("/kpi"):
                    self.assertNotIn("format", body)
                    return "one observation"
                if "/writer" in label:
                    return json.dumps(dict(change="edit", prompt="new approach"))
                return json.dumps(dict(feedback="other review"))

            node = run.propose(call, nodes, [0, 1, 2], ["a", "b", "c"], 2, move, parents,
                               random.Random(12), kpi_from=2)
            example = calls["n2/writer0"]["examples"][0]
            self.assertEqual(calls["n2/kpi"], dict(task=run.gen.GOAL, input=example["input"],
                                                  result=example["output"]))
            self.assertEqual(example["kpi_feedback"], "one observation")
            source = parents[example["prompt_number"] - 1]
            self.assertEqual(node["exposure"]["kpi"],
                             dict(sources=[source], texts=["abc".index(example["input"])], scores=False))

    def test_truncated_review_consumes_budget_but_is_not_forwarded(self):
        def call(label, body):
            if label.endswith("/kpi"):
                raise run.gen.tree.TruncatedResponse(label)
            if "/writer" in label:
                self.assertNotIn("kpi_feedback", body["messages"][1]["content"])
                return json.dumps(dict(change="edited", prompt="new approach"))
            return json.dumps(dict(feedback="other review"))

        parent = dict(prompt="original", tests={"0": dict(answer="output", ratings={})})
        node = run.propose(call, [parent], [0], ["text"], 1, "tiny", [0], random.Random(8), kpi_from=1)
        self.assertNotIn("kpi", node["exposure"])
        self.assertEqual(self.simulate(kpi_from=1)["calls"], 150)

    def test_writer_gets_only_one_action_and_reuses_it_on_retry(self):
        actions = ["Ask for evidence", "State the assumptions"]
        parents = [dict(prompt=f"parent {i}", tests={"0": dict(answer="output", ratings={})})
                   for i in range(2)]
        for move, ids in (("improve", [0]), ("hybrid", [0, 1])):
            writers = []
            reviews = []

            def call(label, body):
                if label.endswith("/kpi"):
                    return "private review"
                if label.endswith("/actions"):
                    reviews.append(json.loads(body["messages"][1]["content"]))
                    return json.dumps(dict(actions=[" ", *actions, actions[0] + " "]))
                if "/writer" in label:
                    writers.append(json.loads(body["messages"][1]["content"]))
                    prompt = "parent 0" if len(writers) == 1 else "new prompt"
                    return json.dumps(dict(change="edit", prompt=prompt))
                return json.dumps(dict(feedback="other feedback"))

            node = run.propose(call, parents, [0], ["text"], 1, move, ids, random.Random(12),
                               policy=prompt_chains, kpi_action_from=2)
            self.assertEqual(reviews, [dict(review="private review")])
            self.assertEqual(node["kpi_actions"]["actions"], actions)
            choice = node["kpi_actions"]["selected"]
            self.assertIn(choice, actions)
            self.assertEqual([w["kpi_action"] for w in writers], [choice, choice])
            self.assertNotIn("private review", json.dumps(writers))
            self.assertNotIn(next(a for a in actions if a != choice), json.dumps(writers))

    def test_empty_invalid_or_truncated_actions_give_no_hint(self):
        def call(label, body):
            if label.endswith("/kpi"):
                return "review"
            if label.endswith("/actions"):
                if response is None:
                    raise run.gen.tree.TruncatedResponse(label)
                return response
            if "/writer" in label:
                self.assertEqual(body["messages"][0]["content"], run.gen.WRITE)
                self.assertNotIn("kpi_", body["messages"][1]["content"])
                return json.dumps(dict(change="edit", prompt="new approach"))
            return json.dumps(dict(feedback="hint"))

        parent = dict(prompt="original", tests={"0": dict(answer="output", ratings={})})
        for response in (None, "{", "[]", '{"actions":[]}', '{"actions":[" "]}',
                         '{"actions":"bad"}', '{"actions":[3]}', json.dumps(dict(actions=["x"]*6))):
            with self.subTest(response=response):
                node = run.propose(call, [parent], [0], ["text"], 1, "tiny", [0], random.Random(8),
                                   kpi_action_from=1)
                self.assertEqual(node["kpi_actions"], dict(actions=[], selected=None))

    def test_action_mode_uses_the_same_examples_and_counts_calls(self):
        baseline = self.simulate(kpi_from=1)
        result = self.simulate(kpi_action_from=1)
        self.assertEqual(result["calls"], 150)
        self.assertLess(len(result["nodes"]), len(baseline["nodes"]))
        self.assertEqual(baseline["nodes"][:6], result["nodes"][:6])
        for old, new in zip(baseline["nodes"][6:], result["nodes"][6:]):
            self.assertEqual(new["exposure"], old["exposure"])
            self.assertIn(new["kpi_actions"]["selected"], ["one", "two"])
        with self.assertRaises(ValueError):
            self.simulate(kpi_action_from=0)

    def test_continuation_is_pinned_to_original_boundary(self):
        chats = []

        def fake(path, body=None):
            if path == "tags":
                return dict(models=[dict(name=run.gen.ab.MODEL, digest="local")])
            if path == "version":
                return dict(version="test")
            self.assertEqual(path, "chat")
            chats.append(body)
            system = body["messages"][0]["content"]
            if system == run.prompt_regression.CRITIC:
                response = json.dumps(dict(verdict="none", earlier_quote="", current_quote="", criticism=""))
            elif body.get("format") == run.gen.SCHEMA:
                response = json.dumps(dict(change="edit", prompt=f"Explore {len(chats)}"))
            elif system == run.EXTRACT_ACTIONS:
                response = json.dumps(dict(actions=["one", "two"]))
            elif system == run.gen.JUDGE:
                response = json.dumps(dict.fromkeys(run.gen.study.RUBRIC, 4))
            elif system.endswith(run.REVIEW):
                response = json.dumps(dict(feedback="hint"))
            else:
                response = "answer"
            return dict(message=dict(content=response))

        with TemporaryDirectory() as folder, redirect_stdout(StringIO()), \
                patch.object(run.gen.ab, "ollama", side_effect=fake), patch.object(run.gen.tree.time, "sleep"):
            directory = Path(folder)
            first = run.run(directory, live=True)
            self.assertEqual(len(chats), 150)
            with self.assertRaises(ValueError):
                run.run(directory, live=True, resume_at=151)
            start = len(first["nodes"]) + 1  # The last proposal may still be in progress.
            result = run.run(directory, live=True, resume_at=150, kpi_from=start,
                             kpi_action_from=start + 2, regression_from=start + 1)
            self.assertNotIn("regression", result["nodes"][start])
            self.assertEqual(result["nodes"][start + 1]["regression"]["status"], "none")
            with self.assertRaises(ValueError):
                run.run(directory, regression_from=start)
            self.assertNotIn("kpi_actions", result["nodes"][start])
            self.assertIn("kpi_actions", result["nodes"][start + 2])
            with self.assertRaises(ValueError):
                run.run(directory, kpi_action_from=start + 1)
            self.assertTrue(any("kpi" in n.get("exposure", {}) for n in result["nodes"][start:]))
            self.assertFalse(any("kpi" in n.get("exposure", {}) for n in result["nodes"][:start]))
            with self.assertRaises(ValueError):
                run.run(directory, kpi_from=1)
            self.assertEqual(len(chats), 300)
            self.assertEqual(result["limits"], dict(calls=300, nodes=100))
            self.assertEqual(run.run(directory, live=True, resume_at=150), result)
            self.assertEqual(run.run(directory), result)
            self.assertEqual(len(chats), 300)
