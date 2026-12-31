"""B8 contract tests. All new calls are simulated or replayed."""
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from benchmarks import state_adherence_probes as b8
from benchmarks import state_writer_probes as writer
from benchmarks.state_adherence import (
    Assessment, Checklist, FreeCategory, OPTIONS, checked_choices, gemma_verdict,
)
from llm.systemone import Question


def case(name):
    return next(x for x in b8.b6.CASES if x.name == name)


def result(**response):
    return dict(response=response, error=None, ms=50, input=200, output=24)


def native(model, data, questions):
    answers = {}
    for q in questions:
        if q.name == "verdict":
            label = "reject" if data["proposed_edit"]["field"] == "archive.format" else "accept"
        else:
            label = "covered" if any(e["field"] == "export.format" for e in data["edits"]) else "missing"
        p = dict.fromkeys(q.options, 0.0)
        p[label] = 1.0
        answers[q.name] = dict(label=label, probabilities=p)
    return result(**answers)


def chat(request):
    if "directives" in request["format"]["properties"]:
        return result(directives=[dict(owner="user", scope="standing", effect="set",
                                       text="Use TSV by default.")])
    return result(evidence="User decision.", category="supported")


class AdherenceTests(unittest.TestCase):
    def setUp(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.path = Path(tmp.name) / "run.jsonl"

    def test_blind_extraction_and_paired_checks(self):
        x = case("mixed")
        with patch.object(writer, "run_chat", side_effect=chat) as generate, \
                patch.object(writer, "decision", side_effect=native) as judge:
            rows, probes = b8.compare(writer.Recording(self.path, live=True), [x])
        self.assertEqual(generate.call_count, 3)
        requests = [json.loads(c.args[0]["messages"][-1]["content"])
                    for c in generate.call_args_list]
        self.assertEqual(requests[0], dict(room_context=x.context, latest_user=x.message,
                                           previous_assistant=x.previous))
        self.assertEqual(judge.call_count, 9)  # 2 edits × 3 reviews, 3 distinct coverage checks.
        for i in range(2):
            direct, assisted, text = [judge.call_args_list[i + offset].args[1]
                                      for offset in (0, 2, 4)]
            self.assertEqual(set(direct), set(x.evidence()) | {"proposed_edit"})
            self.assertEqual(direct["latest_user"], x.message)
            self.assertEqual(assisted, requests[i + 1])
            self.assertEqual(assisted, dict(direct, directives=rows[0]["directives"]))
            self.assertEqual(text, dict(direct, directives=["Use TSV by default."]))
        self.assertEqual([r["accepted"] for r in rows], [2, 1, 1, 1, 2])
        self.assertEqual([r["matched"] for r in rows], [1] * 5)
        self.assertEqual(rows[1]["batch"]["changes"], rows[0]["batch"]["changes"][:1])
        self.assertEqual([(d["required"], d["new_alarm"]) for d in probes],
                         [(True, True), (False, False)])
        self.assertEqual((rows, probes), b8.compare(writer.Recording(self.path), [x]))
        with self.assertRaisesRegex(ValueError, "missing"):
            b8.compare(writer.Recording(self.path), [case("m7")])

    def test_unchecked_extraction_does_not_change_direct_control(self):
        with patch.object(writer, "run_chat", return_value=result(directives=[{}])), \
                patch.object(writer, "decision", side_effect=native):
            rows, probes = b8.compare(writer.Recording(self.path, live=True), [case("m46")])
        self.assertEqual([r["matched"] for r in rows], [2, 2, 0, 0, 0])
        self.assertTrue(all(r["status"] == "unchecked" for r in rows[2:]))
        self.assertTrue(all(r["coverage"] == ["unchecked"] for r in rows))
        self.assertFalse(any(d["new_alarm"] for d in probes))

    def test_empty_checklist_and_invalid_assessment(self):
        calls = [result(directives=[]), result(category="supported", evidence="User choice."),
                 result(category="supported", evidence=" ")]
        with patch.object(writer, "run_chat", side_effect=calls), \
                patch.object(writer, "decision", side_effect=native):
            rows, probes = b8.compare(writer.Recording(self.path, live=True), [case("m46")])
        self.assertTrue(all(r["coverage"] == [] for r in rows))
        self.assertFalse(any(d["flagged"] for d in probes))
        self.assertEqual(rows[-1]["status"], "unchecked")
        self.assertEqual(rows[-1]["accepted"], 0)

    def test_verdict_and_checklist_contracts(self):
        for label in ("temporary", "material", "invented", "contradicted", "unclear", "supported"):
            expected = {"supported": "accept", "unclear": "defer"}.get(label, "reject")
            self.assertEqual(gemma_verdict(result(evidence="User choice.", category=label)), expected)
        with self.assertRaises(ValueError):
            Checklist.model_validate({"directives": [], "extra": True})
        with self.assertRaises(ValueError):
            gemma_verdict(dict(result(category="supported", evidence="OK"), error="timeout"))

    def test_category_control_changes_only_decoding(self):
        schema = Assessment.model_json_schema()
        del schema["properties"]["category"]["enum"]
        self.assertEqual(schema, FreeCategory.model_json_schema())
        with self.assertRaises(ValueError):
            gemma_verdict(result(evidence="A claim.", category="something else"))
        with patch.object(writer, "run_chat", side_effect=chat), patch.object(writer.time, "sleep"):
            checks = list(b8.category_control(writer.Recording(self.path, live=True)))
        self.assertEqual(len(checks), 4)
        self.assertEqual(checks, list(b8.category_control(writer.Recording(self.path))))

    def test_every_directive_requires_a_valid_choice(self):
        questions = [Question(k, "choice", "Check", options=OPTIONS) for k in ("item0", "item1")]
        raw = native(None, {"edits": []}, questions)["response"]
        raw["item0"]["probabilities"].update(missing=0.5, covered=0.5)
        self.assertEqual(checked_choices(questions, raw), ["uncertain", "missing"])
        for bad in ({}, dict(raw, extra={}), dict(raw, item1=None), dict(raw, item0=raw["item0"],
                    item1=dict(raw["item1"], label="covered"))):
            with self.assertRaises(ValueError):
                checked_choices(questions, bad)

    def test_full_baseline_and_negative_controls(self):
        with patch.object(writer, "run_chat", side_effect=chat), \
                patch.object(writer, "decision", side_effect=native), \
                patch.object(writer.time, "sleep") as pause, patch.object(writer.sys, "stderr"):
            rows, probes = b8.compare(writer.Recording(self.path, live=True))
        self.assertEqual(len(rows), 60 * len(b8.ARMS))
        self.assertEqual(len(probes), 46)
        self.assertEqual(sum(p["required"] for p in probes), 36)
        self.assertEqual(pause.call_count, 10)
        baseline = [r for r in rows if r["arm"] == "b6"]
        self.assertEqual(sum(r["state_match"] for r in baseline), 50)
        self.assertEqual(sum(r["status"] == "unchecked" for r in baseline), 3)
        self.assertTrue(all(not r["accepted"] for r in rows if r["case"] == "translation"))
        # Omissions are diagnostic only. An existing alarm cannot count as new.
        self.assertFalse(any(p["new_alarm"] for p in probes if "missing" in p["intact"]))
