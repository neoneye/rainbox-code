"""Exercise the real search loop without touching a model or the operator's data."""
import json
from threading import Event
import unittest
from unittest.mock import patch

from benchmarks.exclusion import SLOT
from benchmarks.prompt_lab import generosity, live, prompt_three as three


def fake(body):
    messages = body["messages"]
    payload = json.loads(messages[-1]["content"])
    if "goal" in payload:
        response = dict(change="revise", prompt=f"Try method {body['options']['seed']} {messages[0]['content'][:12]}")
    elif "evidence" in payload:
        response = dict(overly_generous=True, reason="Compare the evidence.")
    else:
        response = dict(feedback="hint")
    return dict(message=dict(content=json.dumps(response)), done_reason="stop")


class LiveTests(unittest.TestCase):
    def setUp(self):
        self.runner = live.Runner()
        self.invoke = unittest.mock.Mock(side_effect=fake)
        self.digest = "digest"
        self.enterContext(patch.object(live, "invoke", side_effect=lambda cancel, body=None:
                                      self.digest if body is None else self.invoke(body)))
        self.addCleanup(self.cleanup)

    def cleanup(self):
        self.runner.cancel.set()
        if hasattr(self.runner, "thread"):
            self.runner.thread.join(3)
        self.assertNotEqual(SLOT.holder(), live.HOLDER)

    def finish(self, expected):
        self.runner.thread.join(3)
        state = self.runner.snapshot()
        self.assertEqual(state["status"], expected, state.get("error"))
        return state

    def test_stop_during_call_and_continue_exact_prefix(self):
        entered, release = Event(), Event()

        def wait(body):
            entered.set()
            release.wait(2)
            return fake(body)

        self.invoke.side_effect = wait
        run = self.runner.start("generosity", 10)["run"]
        self.assertTrue(entered.wait(2))
        with self.assertRaises(ValueError):
            self.runner.start("psychology", 1)
        with self.assertRaises(ValueError):
            self.runner.stop("another-run")
        self.assertEqual(self.runner.stop(run)["status"], "stopping")
        release.set()
        self.assertEqual(self.finish("stopped")["calls"], 1)
        self.runner.start("generosity", 7, run)
        state = self.finish("finished")
        self.assertEqual(state["calls"], 8)
        self.assertEqual(state["layers"][0]["top"], [1])
        self.assertEqual(self.invoke.call_count, 8)
        self.assertEqual(len(self.runner.inspect(run, 1)["calls"]), 4)
        self.assertIsNone(self.runner.inspect("other"))
        self.assertIsNone(self.runner.inspect(run, 10))
        self.digest = "changed"
        self.runner.start("generosity", 1, run)
        self.finish("error")
        self.assertEqual(self.invoke.call_count, 8)

    def test_cooling_is_interruptible_and_survives_restart(self):
        waiting = Event()
        real_wait = self.runner.cancel.wait

        def signal(timeout):
            waiting.set()
            return real_wait(timeout)

        with patch.object(self.runner.cancel, "wait", side_effect=signal):
            for _ in range(2):
                waiting.clear()
                run = self.runner.start("generosity", 15)["run"]
                self.assertTrue(waiting.wait(2))
                self.assertTrue(self.runner.snapshot()["cooling_until"])
                self.runner.stop(run)
                self.finish("stopped")
        self.assertEqual(self.invoke.call_count, 10)

    def test_blocked_by_another_suite(self):
        self.assertTrue(SLOT.acquire("Story"))
        try:
            self.assertEqual(self.runner.snapshot()["blocked_by"], "Story")
            with self.assertRaises(ValueError):
                self.runner.start("psychology", 10)
        finally:
            SLOT.release("Story")
        self.assertIsNone(self.runner.snapshot()["blocked_by"])

    def test_error_releases_slot(self):
        self.invoke.side_effect = RuntimeError("offline")
        self.runner.start("psychology", 10)
        self.assertEqual(self.finish("error")["error"], "offline")
        self.assertIsNone(SLOT.holder())

    def test_fixed_labels_never_go_to_worker(self):
        for i, (_, _, expected) in enumerate(generosity.CASES):
            for value in (True, False, "true", None):
                def predict(label, body):
                    self.assertEqual(set(json.loads(body["messages"][1]["content"])), {"evidence", "response"})
                    return json.dumps(dict(overly_generous=value, reason="Check"))

                n = dict(id=1, prompt="judge", tests={})
                generosity.evaluate(predict, None, n, i, generosity.passages()[i])
                self.assertEqual(n["tests"][str(i)]["total"], int(value is expected))

    def test_generosity_reaches_crossovers_without_psychology_judge(self):
        def call(label, body):
            self.assertNotIn("psycholog", json.dumps(body).lower())
            if "/writer" in label:
                return json.dumps(dict(change="edit", prompt=f"Explore {label}"))
            if "/worker" in label:
                return json.dumps(dict(overly_generous=False, reason="check"))
            return json.dumps(dict(feedback="hint"))

        result = three._search(call, progress=lambda _: None, max_calls=150, max_nodes=100,
                               policy=live.chains, task=generosity, use_d3=False,
                               kpi_action_from=6, regression_from=6)
        self.assertTrue(any(len(n["parents"]) == 2 for n in result["nodes"]))
        self.assertTrue(any("follow_up" in n for n in result["nodes"]))
        self.assertEqual(len(result["rounds"][0]["elite"]), 4)
        self.assertEqual(len(live.graph(result["nodes"], result["rounds"])["layers"]), len(result["rounds"]))


class InterruptTests(unittest.TestCase):
    def test_cancel_during_inference_retries_only_the_unfinished_call(self):
        runner = live.Runner()
        waiting = Event()
        completed = []

        def child(module, data, emit, stop):
            body = data["body"]
            if body is None:
                emit(dict(value="digest"))
            elif completed and not waiting.is_set():
                waiting.set()
                return stop.wait(3)
            else:
                completed.append(body)
                emit(dict(value=fake(body)))
            return False

        with patch.object(live, "stream_target_subprocess", side_effect=child):
            run = runner.start("generosity", 10)["run"]
            self.assertTrue(waiting.wait(2))
            runner.stop(run)
            runner.thread.join(3)
            self.assertEqual(runner.snapshot()["calls"], 1)
            self.assertEqual(runner.snapshot()["status"], "stopped")
            runner.start("generosity", 1, run)
            runner.thread.join(3)
            self.assertEqual(runner.snapshot()["calls"], 2)
            self.assertNotEqual(completed[0], completed[1])
