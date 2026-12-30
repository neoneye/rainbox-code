"""Offline checks for the B5-D verification stage."""
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

from benchmarks import state_challenge_probes as b5
from benchmarks import state_writer_probes as writer
from benchmarks.state_challenge import REVIEW, revised_batch, verdict


def native(model, evidence, questions):
    p = dict(accept=0.8, defer=0.1, reject=0.1)
    return dict(response=dict(verdict=dict(label="accept", probabilities=p)),
                ms=20, error=None, input=100, output=0)


def notes():
    response = dict(supporting_observation="User request.", opposing_observation="No limitation.",
                    scope_observation="Project decision.")
    return dict(response=response, ms=50, error=None, input=200, output=40)


def case(name):
    return next(x for x in b5.CASES if x.name == name)


class ChallengeTests(unittest.TestCase):
    def test_native_choice_and_tie(self):
        row = native(None, {}, [])
        self.assertEqual(verdict(row), "accept")
        p = row["response"]["verdict"]["probabilities"]
        p.update(accept=0.5, defer=0, reject=0.5)
        self.assertEqual(verdict(row), "defer")
        p.update(accept=0.1, reject=0.9)
        for bad in (row, dict(row, error="timeout"), dict(row, response={}), dict(row, input=6001)):
            with self.assertRaises(ValueError):
                verdict(bad)

    def test_only_accepted_sources_survive(self):
        x = case("mixed")
        lines = ["export.format|TSV|Use TSV by default.", "archive.format|TAR|Try TAR just for this test."]
        for other in ("defer", "reject"):
            self.assertEqual(revised_batch(x, lines, ["accept", other])["changes"], lines[:1])
        self.assertEqual(revised_batch(x, lines, ["reject", "defer"])["disposition"], "uncertain")
        self.assertEqual(revised_batch(x, lines, ["reject", "reject"])["disposition"], "no_change")
        with self.assertRaises(ValueError):
            revised_batch(x, lines, ["accept"])
        with self.assertRaises(ValueError):
            revised_batch(x, ["export.format|TSV|invented"], ["accept"])

    def test_same_evidence_no_answer_key_and_offline_replay(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "run.jsonl"
            x = case("mixed")
            with patch.object(writer, "run_chat", return_value=notes()) as chat, patch.object(
                    writer, "decision", side_effect=native) as model:
                rows = list(b5.compare(writer.Recording(path, live=True), [x]))
            self.assertEqual(chat.call_count, 2)
            self.assertEqual(model.call_count, 4)
            self.assertEqual([r["calls"] for r in rows], [0, 2, 4])
            for i, call in enumerate(chat.call_args_list):
                data = json.loads(call.args[0]["messages"][-1]["content"])
                self.assertEqual(set(data), set(x.evidence()) | {"proposed_edit"})
                self.assertEqual(model.call_args_list[i].args, ("d3:4b", data, [REVIEW]))
                assisted = dict(data, observations=notes()["response"])
                self.assertEqual(model.call_args_list[i+2].args, ("d3:4b", assisted, [REVIEW]))
            self.assertEqual(rows, list(b5.compare(writer.Recording(path), [x])))
            with self.assertRaisesRegex(ValueError, "missing"):
                list(b5.compare(writer.Recording(path), [case("m7")]))

    def test_failed_observation_invalidates_entire_assisted_batch(self):
        with tempfile.TemporaryDirectory() as tmp:
            tape = writer.Recording(Path(tmp) / "run.jsonl", live=True)
            with patch.object(writer, "run_chat", side_effect=[notes(), dict(notes(), response={})]), \
                    patch.object(writer, "decision", side_effect=native):
                base, control, assisted = b5.compare(tape, [case("both")])
            self.assertEqual(base["matched"], 2)
            self.assertEqual(control["matched"], 2)
            self.assertEqual(assisted["status"], "unchecked")
            self.assertEqual(assisted["accepted"], 0)
            self.assertEqual(assisted["decisions"], ["accept", "unchecked"])

    @patch.object(writer.time, "sleep")
    @patch.object(writer.sys, "stderr")
    def test_frozen_english_baseline_and_no_op_turns(self, stderr, sleep):
        with tempfile.TemporaryDirectory() as tmp:
            tape = writer.Recording(Path(tmp) / "run.jsonl", live=True)
            with patch.object(writer, "run_chat", return_value=notes()), \
                    patch.object(writer, "decision", side_effect=native):
                rows = list(b5.compare(tape))
            self.assertEqual(len(rows), 48 * 3)
            for arm in b5.ARMS:
                part = [r for r in rows if r["arm"] == arm]
                self.assertEqual(sum(r["matched"] for r in part), 29)
                self.assertEqual(sum(r["accepted"] for r in part), 38)
                self.assertEqual(sum(r["state_match"] for r in part), 39)
                self.assertTrue(all(not r["calls"] for r in part if not r["proposed"]))
            self.assertEqual(len(tape.rows), 38 * 3)
            self.assertEqual(sleep.call_count, 3)
