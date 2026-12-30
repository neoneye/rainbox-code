"""Offline checks for B6 ownership and extraction."""
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

from benchmarks import state_ownership_probes as b6
from benchmarks import state_writer_probes as writer
from benchmarks.state_ownership import SUPPLIED, ask, passages, read


def case(name):
    return next(x for x in b6.CASES if x.name == name)


def ownership(*labels):
    answers = {}
    for i, label in enumerate(labels, 1):
        p = {"material": 0.1, "user": 0.1}
        p[label] = 0.9
        answers[f"part{i}"] = dict(label=label, probabilities=p)
    return dict(response=answers, error=None, input=100, output=0, ms=50)


class OwnershipTests(unittest.TestCase):
    def test_replay_cli_passes_separate_floors(self):
        with patch("sys.argv", ["b6", "--threshold", "0.8", "--d3-material-floor", "0.6"]), \
                patch.object(b6, "Recording") as recording, patch.object(b6, "compare") as run, \
                patch.object(b6, "report"):
            b6.main()
        recording.assert_called_once_with(b6.FIXTURE, live=False)
        run.assert_called_once_with(recording.return_value, floor=0.8, d3_material_floor=0.6)

    def test_blind_inputs_and_passage_boundaries(self):
        tape = Mock()
        self.assertEqual(len({x.name for x in b6.CASES}), len(b6.CASES))
        for x in b6.CASES:
            ask(tape, x, "d3:4b")
            evidence, questions = tape.request.call_args.kwargs["ballot"]
            self.assertEqual(set(evidence), {"room_task", "previous_assistant", "passages"})
            self.assertEqual(evidence["room_task"], x.context)
            self.assertEqual(" ".join(evidence["passages"].values()), x.message)
            self.assertEqual(len(questions), len(evidence["passages"]))
            self.assertTrue(SUPPLIED.get(x.name, set()) <= set(range(1, len(questions) + 1)))
        self.assertEqual(len(passages(case("own_last").message)), 3)
        self.assertEqual(case("translate_color").message, case("plan_color").message)

    def test_partial_and_full_filter(self):
        x = case("own_last")
        part = b6.project(x, ["user", "material", "user"])
        self.assertEqual(part.message, "Translate this line.\nUse amber for the museum guide.")
        self.assertEqual(part.prior, x.prior)
        self.assertIs(b6.project(x, ["user"] * 3), x)
        self.assertIsNone(b6.project(x, ["material"] * 3))
        with self.assertRaises(ValueError):
            b6.project(x, ["user"])

    def test_material_floor_keeps_weak_signals_and_ties_still_abstain(self):
        row = ownership("material", "user", "material")
        row["response"]["part1"]["probabilities"].update(user=0.45, material=0.55)
        row["response"]["part2"]["probabilities"].update(user=0.5, material=0.5)
        self.assertEqual(read(row, 3), ["material", "uncertain", "material"])
        self.assertEqual(read(row, 3, 0.6), ["user", "uncertain", "material"])

    def test_invalid_or_tied_ownership_cannot_authorize(self):
        row = ownership("user")
        p = row["response"]["part1"]["probabilities"]
        p.update(user=0.5, material=0.5)
        self.assertEqual(read(row, 1), ["uncertain"])
        p.update(user=0.4, material=0.6)
        for bad in (row, dict(row, error="timeout"), dict(row, input=6001), dict(row, response={})):
            with self.assertRaises(ValueError):
                read(bad, 1)
        tape = Mock()
        tape.request.return_value = row
        _, d1, d3 = b6.compare(tape, [case("m7")])
        for result in (d1, d3):
            self.assertEqual(result["status"], "unchecked")
            self.assertEqual(result["accepted"], 0)

    def test_frozen_baseline_without_removals(self):
        tape = Mock()
        tape.request.side_effect = lambda x, *args, **kwargs: ownership(*(["user"] * len(passages(x.message))))
        rows = list(b6.compare(tape, b6.ENGLISH))
        self.assertEqual(tape.request.call_count, 96)
        for arm in b6.ARMS:
            part = [r for r in rows if r["arm"] == arm]
            self.assertEqual(sum(r["matched"] for r in part), 29)
            self.assertEqual(sum(r["accepted"] for r in part), 38)
            self.assertEqual(sum(r["state_match"] for r in part), 39)

    def test_filter_precedes_generation_and_shared_variants_replay(self):
        with tempfile.TemporaryDirectory() as tmp:
            x = case("memo")
            path = Path(tmp) / "run.jsonl"
            response = dict(response=dict(unresolved=False, candidates=[]),
                            error=None, input=100, output=20, ms=100)
            with patch.object(writer, "decision", return_value=ownership("user", "material")), \
                    patch.object(writer, "run_chat", return_value=response) as gemma:
                rows = list(b6.compare(writer.Recording(path, live=True), [x]))
            self.assertEqual(gemma.call_count, 2)
            for call in gemma.call_args_list:
                data = json.loads(call.args[0]["messages"][-1]["content"])
                self.assertEqual(data["latest_user"], "Summarize this memo.")
            self.assertEqual([r["accepted"] for r in rows], [1, 0, 0])
            self.assertEqual(rows, list(b6.compare(writer.Recording(path), [x])))
            with self.assertRaisesRegex(ValueError, "missing"):
                list(b6.compare(writer.Recording(path), [case("m7")]))
