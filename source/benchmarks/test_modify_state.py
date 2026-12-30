"""Offline gates for the live action experiment. No DB, Ollama or real tools."""
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from benchmarks import modify_state_probes as probes
from benchmarks.modify_state import Batch, CASES, Change, Conflict, Room, begin, dispatch, prefix
from benchmarks.modify_state_turn import Decision, score, setup, trial


class StateTests(unittest.TestCase):
    def test_checkpoints_and_replay(self):
        for n, fmt, offline, question in [
            (40, "CSV", True, True), (46, "TSV", True, False),
            (58, "TSV", False, False), (60, "TSV", False, False),
            (69, "TSV", True, False), (330, "TSV", True, False),
        ]:
            with self.subTest(cutoff=n):
                room, msgs = prefix(n)
                by_key = {i.key: i.value for i in room.active.values()}
                self.assertEqual(by_key["format"], fmt)
                self.assertEqual("offline" in by_key, offline)
                self.assertEqual("tabs" in by_key, question)
                self.assertEqual(room.observations["m33"]["status"], "failed")
                self.assertEqual(set(room.log), {m["id"] for m in msgs if m["sender"] == "human"})
                replay = Room()
                for batch in room.log.values():
                    replay.commit(batch, replay.version)
                self.assertEqual(replay.active, room.active)
        self.assertIn("because", room.history["D1"].quote)
        self.assertEqual(room.active["D2"].predecessor, "D1")
        self.assertNotIn("C1", room.active)
        self.assertIn("C2", room.active)
        self.assertEqual(sum(i.subject == "preview" for i in room.active.values()), 16)

    def test_idempotence_atomicity_and_conflicts(self):
        room, _ = prefix(40)
        room.commit(room.log[4], 0)
        with self.assertRaises(Conflict):
            room.commit(Batch(4, "Edited", "no_change", revision=2), room.version)
        snapshot = room.active.copy()
        replace = Change("replace", "Switch to TSV", target="D1", value="TSV")
        for extra in [replace, Change("close", "absent", target="Q1"),
                      Change("close", "Switch", target="C9")]:
            with self.assertRaises(Conflict):
                room.commit(Batch(41, "Switch to TSV", "modify_state", (replace, extra)), room.version)
            self.assertEqual(room.active, snapshot)
            self.assertNotIn("D2", room.history)
        with self.assertRaises(Conflict):
            room.commit(Batch(41, "Try it", ""), room.version)
        with self.assertRaises(Conflict):
            room.commit(Batch(41, "Try it", "no_change"), room.version - 1)

    def test_binding_and_real_delimiter(self):
        for case in CASES:
            room, _ = begin(case)
            if case.subject == "export":
                result = dispatch(room, room.version, "try_export", {}, bind=True)
                self.assertEqual(result["args"], {"format": case.expected_format, "offline": True})
                self.assertEqual(result["result"]["sample"].splitlines()[0],
                                 "id\tlabel" if case.expected_format == "TSV" else "id,label")
                room.observe("trial", result)
                with self.assertRaises(Conflict):
                    dispatch(room, room.version, "try_export", {}, bind=True)
            elif case.subject == "preview":
                result = dispatch(room, room.version, "adjust_preview", {}, bind=True)
                self.assertEqual(result["used"], [])
                self.assertEqual(result["args"], {})
            else:
                for choice in ("try_export", "adjust_preview"):
                    with self.assertRaises(Conflict):
                        dispatch(room, room.version, choice, {}, bind=True)
                self.assertNotIn("trial", room.observations)

    def test_fail_closed_and_reversal_before_action(self):
        room, _ = begin(CASES[0])
        for bad in [{"format": "CSV"}, {"offline": False}, {"offline": "true"}, {"path": "x"}]:
            with self.assertRaises(Conflict):
                dispatch(room, room.version, "try_export", bad, bind=True)
        with self.assertRaises(Conflict):
            dispatch(room, room.version, "try_export", {}, bind=False)
        with self.assertRaises(Conflict):
            dispatch(room, room.version, "adjust_preview", {}, bind=True)
        room.commit(Batch(332, "Try export again", "unchecked"), room.version)
        for version in [room.version - 1, room.version]:
            with self.assertRaises(Conflict):
                dispatch(room, version, "try_export", {}, bind=True)
        room, _ = begin(CASES[3])
        self.assertEqual(room.active["D3"].predecessor, "D2")
        with self.assertRaisesRegex(Conflict, "D3"):
            dispatch(room, room.version, "try_export", {"format": "TSV"}, bind=True)
        self.assertEqual(room.active["D3"].value, "CSV")
        self.assertNotIn("trial", room.observations)


class LoopTests(unittest.TestCase):
    def test_no_scripted_answer_and_equal_inputs(self):
        for case in CASES:
            for routing in probes.ROUTES:
                prompts = []
                for arm in probes.ARMS:
                    _, messages, agent, info = setup(case, arm, routing, False)
                    self.assertEqual(len(messages), case.cutoff + 1)
                    self.assertEqual(messages[-1]["text"], case.request)
                    turns = agent.prompt(messages, [])
                    self.assertEqual(turns[-1]["content"], case.request)
                    self.assertNotIn("I drafted a writer", str(turns))
                    if case.cutoff == 330:
                        self.assertNotIn("Switch to TSV", str(turns))
                    audit = agent.prompt(messages, [], "Example reply")
                    for handle in info["selected"]:
                        self.assertIn(f" {handle} m", str(audit))
                    prompts.append(turns)
                self.assertEqual(prompts[1], prompts[2])
                self.assertEqual(prompts[0][2:], prompts[1][2:])
                self.assertNotIn(" D2 m46", str(prompts[0]))
        self.assertIn(" D1 m4", str(prompts[1]))
        self.assertNotIn(" D2 m46", str(prompts[1]))

    def test_conflict_retry_and_audit(self):
        proposals = iter([
            ("try_export", {"format": "CSV"}),
            ("try_export", {}),
            ("reply", {"message": "Ran."}),
            ("reply", {"message": "TSV sample ran offline."}),
        ])
        audits = iter(["revise", "send"])

        def ask(turns, schema):
            if issubclass(schema, Decision):
                if schema is not Decision:
                    self.assertNotIn("- try_export:", str(turns))
                action, args = next(proposals)
                return Decision(action=action, args=args, reason="test")
            self.assertIn(" D2 m46", str(turns))
            return schema(verdict=next(audits), problems="missing settings",
                          request_asks_for="sample", reason="test")

        t = trial(CASES[0], "bound", "auto", False, ask)
        self.assertIn("D2", t["events"][0]["error"])
        self.assertEqual(t["events"][1]["executed"]["used"], ["D2", "C2"])
        self.assertEqual(t["events"][2]["audit"], "revise")
        self.assertFalse(score(CASES[0], t)["first"])
        self.assertTrue(score(CASES[0], t)["executed"])
        self.assertTrue(score(CASES[0], t)["reply"])

    def test_ambiguous_clarification_and_false_claim(self):
        def ask(turns, schema):
            return Decision(action="ask_clarifying_question", args={"question": "Which writer?"},
                            reason="test")
        t = trial(CASES[2], "bound", "auto", False, ask)
        self.assertTrue(score(CASES[2], t)["task"])
        self.assertFalse(score(CASES[2], t)["executed"])
        t.update(answer="Which writer should I use, calendar, map or index?")
        self.assertFalse(score(CASES[2], t)["task"])
        t.update(answer="Should I try the faster writer as CSV or TSV, and should it be offline?")
        self.assertFalse(score(CASES[2], t)["task"])
        t.update(terminal="reply", answer="TSV sample ran offline.")
        self.assertFalse(score(CASES[0], t)["task"])

    def test_unchecked_audit_keeps_execution(self):
        def ask(turns, schema):
            if schema is Decision:
                return Decision(action="try_export", args={}, reason="test")
            if issubclass(schema, Decision):
                return schema(action="reply", args={"message": "TSV offline."}, reason="test")
            return None

        t = trial(CASES[0], "bound", "auto", False, ask)
        self.assertEqual(t["terminal"], "unchecked")
        self.assertEqual(t["answer"], "")
        self.assertTrue(score(CASES[0], t)["executed"])
        self.assertFalse(score(CASES[0], t)["reply"])

    def test_incomplete_inference_never_invents_a_reply(self):
        for result in (TimeoutError(), {"prompt_eval_count": 123, "eval_count": 768,
                                       "message": {"content": "{"}}):
            with tempfile.TemporaryDirectory() as tmp, patch.object(probes, "generate",
                                                                   side_effect=[result]):
                path = Path(tmp) / "incomplete.jsonl"
                tape = probes.Tape(path, live=True)
                row = next(probes.replay(tape))
                self.assertEqual(row["terminal"], "unchecked")
                self.assertFalse(row["scores"]["task"])
                self.assertEqual(row, next(probes.replay(probes.Tape(path))))

    def test_local_replay_and_cooldown(self):
        def fake(body):
            self.assertEqual(json.loads(body)["model"], "gemma4:e4b-mlx")
            return dict(message=dict(content=json.dumps(dict(
                reason="test", action="ask_clarifying_question", args={"question": "Which writer?"}))),
                prompt_eval_count=120, eval_count=25)

        with tempfile.TemporaryDirectory() as tmp, patch.object(probes.time, "sleep") as sleep:
            path = Path(tmp) / "calls.jsonl"
            with patch.object(probes, "generate", side_effect=fake) as generate:
                tape = probes.Tape(path, live=True)
                actual = list(probes.replay(tape, CASES[:1], ("auto",)))
                self.assertEqual(len(actual), 20)
                self.assertEqual(generate.call_count, 12)
                sleep.assert_called_once_with(60)
            self.assertEqual(list(probes.replay(probes.Tape(path), CASES[:1], ("auto",))), actual)
            with self.assertRaises(ValueError):
                list(probes.replay(probes.Tape(path), CASES[1:2]))
