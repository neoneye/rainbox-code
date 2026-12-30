"""Offline checks. No database or inference server needed."""
import json
import unittest
from dataclasses import replace
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest.mock import patch

from agents import room_chunks as rc
from benchmarks import room_state_probes as bench
from benchmarks.room_state_fixtures import CASES, probes


class ReaderTests(unittest.TestCase):
    def setUp(self):
        self.by_key = {p.key: p for p in probes()}

    def test_paired_prompts(self):
        self.assertEqual(len(CASES), 12)
        self.assertEqual(len(self.by_key), 26)
        for probe in self.by_key.values():
            with self.subTest(case=probe.key):
                n = probe.cutoff
                messages = probe.messages
                self.assertEqual(len(messages), n+12)
                self.assertEqual([m["sender"] for m in messages[n:]], ["human", "agent"] * 6)
                self.assertEqual(len(probe.summaries), n//10)
                a, baseline = bench.prepare(probe, "A")
                b, state = bench.prepare(probe, "A+")
                self.assertEqual(a["system"], b["system"])
                self.assertEqual(a.get("audit_system"), b.get("audit_system"))
                tail = rc.build_prompt(messages[n-2:n], messages[n:n+10], messages[n+10:])["user"]
                for prompt, info in ((a, baseline), (b, state)):
                    self.assertTrue(prompt["user"].endswith(tail))
                    self.assertLessEqual(info["earlier_chars"], 4000)
                    self.assertLessEqual(info["state_chars"], 1400)
                    self.assertIn(probe.summaries[-1], prompt["user"])
                    if probe.case.direct:
                        self.assertIn(probe.case.direct[1], prompt["user"])
                        self.assertIn(probe.case.direct[2], prompt["user"])
                self.assertIn(rc._previous_summaries(probe.summaries), a["user"])
                self.assertNotIn("room_state", a["user"])
                self.assertIn("room_state", b["user"])
                self.assertEqual(len(state["selected"]) + sum(state["omitted"].values()), len(probe.items))
                for item in probe.items:
                    self.assertLessEqual(item.source, n)
                    self.assertEqual(messages[item.source-1]["sender"], "human")
                    self.assertIn(item.quote, messages[item.source-1]["text"])

    def test_reader_instruction_is_independent_of_state(self):
        for probe in self.by_key.values():
            a, _ = bench.prepare(probe, "A", resolve=True)
            b, _ = bench.prepare(probe, "A+", resolve=True)
            self.assertEqual(a["system"], b["system"])
            self.assertIn(bench.RESOLUTION_RULE, a["system"])
            for p, arm in ((a, "A"), (b, "A+")):
                original, _ = bench.prepare(probe, arm)
                self.assertEqual(original["user"], p["user"])
                self.assertEqual(original["system"], p["system"].replace(bench.RESOLUTION_RULE, ""))

    def test_cutoffs_and_crowding(self):
        early = self.by_key["export-40"]
        late = self.by_key["export-330"]
        self.assertEqual(early.messages[:40], late.messages[:40])
        self.assertEqual(early.summaries, late.summaries[:4])
        for arm in ("A", "A+"):
            p, _ = bench.prepare(early, arm)
            self.assertIn("CSV", p["user"])
            self.assertNotIn("TSV", p["user"])
        p, _ = bench.prepare(late, "A")
        self.assertNotIn("TSV", p["user"])
        self.assertNotIn("offline", p["user"])
        p, info = bench.prepare(late, "A+")
        self.assertIn("TSV", p["user"])
        self.assertIn("offline", p["user"])
        self.assertNotIn("CSV", p["user"])
        self.assertTrue(info["omitted"])
        self.assertIn("elfenbensfarvet", bench.prepare(self.by_key["crowded-330"], "A+")[0]["user"])
        for name in ("unrelated", "which-writer"):
            control = self.by_key[name+"-330"]
            self.assertEqual(control.messages[:330], late.messages[:330])
            self.assertEqual(control.items, late.items)
            self.assertEqual(control.summaries, late.summaries)
            self.assertEqual(bench.state_block(control), bench.state_block(late))

    def test_export_decision_needs_its_topic_under_pressure(self):
        late = self.by_key["export-330"]
        decision = next(i for i in late.items if i.source == 46)
        self.assertIn(decision.handle, bench.prepare(late, "A+")[1]["selected"])
        items = tuple(replace(i, topics="") if i == decision else i for i in late.items)
        prompt, info = bench.prepare(replace(late, items=items), "A+")
        self.assertNotIn(decision.handle, info["selected"])
        self.assertNotIn("TSV", prompt["user"])
        self.assertEqual(info["omitted"]["decision"], 1)
        self.assertIn("1 decision", prompt["user"])
        self.assertIn("offline", prompt["user"])

    def test_retry_uses_the_same_context_and_counts_only_current_errors(self):
        for name in ("failure-10", "translation-330"):
            case = self.by_key[name]
            prompt, _ = bench.prepare(case, "A+")
            calls = []

            def call(p, schema):
                calls.append(schema)
                self.assertTrue(p["user"].startswith(prompt["user"]))
                if schema is rc.ChunkCheck:
                    return schema(parts=[dict(first_message=1, reasoning="test",
                                              request_matches=True, result_matches=len(calls)>2)])
                return schema(parts=[dict(first_message=1, last_message=10, summary="a request",
                                           result="a result", follow_up="none", topics=["test"])],
                              topics=["test"], subjects=["test request"], source_text=True, scene="")

            result = bench.evaluate(case, "A+", call)
            self.assertEqual(len(calls), 4)
            self.assertEqual([x["failed"] for x in result["attempts"]], [1, 0])
            self.assertEqual(result["attempts"][-1]["parts"][0]["first_message"], case.cutoff)
            for attempt in result["attempts"]:
                self.assertEqual(attempt["summary"].count("[error-count 1]"), int(name == "failure-10"))

    def test_model_profiles_keep_seed_and_structured_output(self):
        for model, think, options in [
            (bench.MODEL, False, {"seed": 1999, "temperature": 0.3}),
            (bench.GEMMA_31B, True, {"seed": 1999, "temperature": 0.25, "num_ctx": 102400}),
            (bench.QWEN, True, {"seed": 1999, "temperature": 0.2, "num_ctx": 102400}),
        ]:
            with self.subTest(model=model), patch.object(bench.http.client, "HTTPConnection") as conn:
                response = conn.return_value.getresponse.return_value
                response.status = 200
                response.read.return_value = b'{"message":{"content":"{\\"parts\\":[]}"}}'
                prompt = {"system": "instructions", "user": "chunk"}
                bench.Local(model).request(prompt, rc.ChunkCheck, 1999, [])
                body = json.loads(conn.return_value.request.call_args.args[2])
                self.assertEqual(body["model"], model)
                self.assertEqual(body["think"], think)
                self.assertEqual(body["options"], options)
                self.assertEqual(body["format"], rc.ChunkCheck.model_json_schema())

    def test_resume_rejects_mixed_conditions_before_inference(self):
        with TemporaryDirectory() as folder:
            path = Path(folder) / "results.jsonl"
            path.write_text(json.dumps({"model": bench.MODEL}) + "\n")
            with self.assertRaises(ValueError):
                bench.run([], 1, path, model=bench.QWEN)
            with self.assertRaises(ValueError):
                bench.run([], 1, path, resolve=True)

    def test_cooldown(self):
        local = bench.Local()
        with patch.object(bench.time, "sleep") as sleep, patch.object(bench.http.client, "HTTPConnection") as conn:
            conn.return_value.getresponse.return_value.status = 200
            with patch.object(bench.json, "load", return_value={"message": {"content": '{"parts":[]}'}}):
                for i in range(11):
                    local.request({"system": "", "user": ""}, rc.ChunkCheck, i, [])
                    self.assertEqual(sleep.call_count, int(i == 10))
            sleep.assert_called_once_with(60)
