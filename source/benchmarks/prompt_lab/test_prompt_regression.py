"""Offline checks for criticism of one step in a prompt's ancestry."""
import json
import random
import unittest

from benchmarks.prompt_lab import prompt_regression as critic, prompt_three as three


def reply(**changes):
    fields = dict(verdict="regression", earlier_quote="describe", current_quote="assume",
                  criticism="The new wording presupposes a cause.")
    return json.dumps({**fields, **changes})


class RegressionTests(unittest.TestCase):
    def test_only_a_verifiable_change_can_be_forwarded(self):
        for raw, status in (
            (reply(), "forwarded"),
            (reply(verdict="none"), "none"),
            (reply(earlier_quote="invented"), "unverified"),
            (reply(current_quote="invented"), "unverified"),
            (reply(earlier_quote="a cause", current_quote="a cause"), "unverified"),
            (reply(criticism=" "), "invalid"),
            (reply(earlier_quote=3), "invalid"),
            ("{", "invalid"),
            ("[]", "invalid"),
        ):
            with self.subTest(raw=raw):
                result = critic.compare(lambda *_: raw, "check", "describe a cause", "assume a cause")
                self.assertEqual(result["status"], status)
                self.assertEqual("feedback" in result, status == "forwarded")

    def test_root_skips_call_and_truncation_or_abstention_leaves_writer_unchanged(self):
        root = dict(prompt="describe a cause", parents=[])
        self.assertIsNone(critic.review(self.fail, 1, [root], [0]))
        nodes = [root, dict(parents=[0], prompt="assume a cause", tests={"0": dict(answer="text", ratings={})})]

        def call(label, body):
            if label.endswith("/regression"):
                if truncated:
                    raise three.gen.tree.TruncatedResponse(label)
                return reply(verdict="none")
            if "/writer" in label:
                self.assertEqual(body["messages"][0]["content"], three.gen.WRITE)
                self.assertNotIn("regression_feedback", json.loads(body["messages"][1]["content"]))
                return json.dumps(dict(change="edit", prompt="other prompt"))
            return json.dumps(dict(feedback="hint"))

        for truncated in (True, False):
            n = three.propose(call, nodes, [0], ["text"], 1, "tiny", [1], random.Random(1), regression_from=1)
            self.assertEqual(n["regression"]["status"], "invalid" if truncated else "none")

    def test_real_parent_edge_and_numbered_feedback_on_every_writer_attempt(self):
        nodes = [dict(prompt="describe a cause", parents=[]),
                 dict(prompt="describe an effect", parents=[0]),
                 dict(prompt="assume a cause", parents=[0, 1])]
        for n in nodes:
            n["tests"] = {"0": dict(answer="text", ratings={})}
        for move, parents in (("repair", [2]), ("hybrid", [0, 2])):
            comparisons, writers = [], []

            def call(label, body):
                data = json.loads(body["messages"][1]["content"])
                if label.endswith("/regression"):
                    comparisons.append(data)
                    return reply()
                if "/writer" in label:
                    writers.append(data["regression_feedback"])
                    prompt = nodes[2]["prompt"] if len(writers) == 1 else "consider alternatives"
                    return json.dumps(dict(prompt=prompt, change="edit"))
                return json.dumps(dict(feedback="other review"))

            node = three.propose(call, nodes, [0], ["text"], 1, move, parents,
                                 random.Random(1), regression_from=3)
            trace = node["regression"]
            self.assertEqual(trace["current"], 2)
            self.assertIn(trace["earlier"], nodes[2]["parents"])
            self.assertEqual(comparisons, [dict(goal=three.gen.GOAL, current=nodes[2]["prompt"],
                                                predecessor=nodes[trace["earlier"]]["prompt"])])
            expected = dict(prompt_number=parents.index(2)+1, **trace["feedback"])
            self.assertEqual(writers, [expected, expected])
