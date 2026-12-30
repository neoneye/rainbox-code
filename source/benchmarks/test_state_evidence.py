"""B7 offline contracts. No live model or production database access."""
import json
import tempfile
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

from benchmarks import state_evidence_probes as b7
from benchmarks import state_writer_probes as writer
from benchmarks.state_evidence import Evidence, candidates, extract, map_quotes, read_evidence
from benchmarks.state_writer import assess
from benchmarks.state_writer_cases import FIELDS


def case(name):
    return next(x for x in b7.b6.CASES if x.name == name)


def result(**response):
    return dict(response=response, error=None, ms=50, input=200, output=24)


def native(model, data, questions):
    answers = {}
    for q in questions:
        choice = next(k for k in q.options if k.startswith("apply"))
        probabilities = dict.fromkeys(q.options, 0.0)
        probabilities[choice] = 1.0
        answers[q.name] = dict(label=choice, probabilities=probabilities)
    return result(**answers)


class EvidenceTests(unittest.TestCase):
    def test_extract_is_blind_and_mapping_gets_only_selected_text(self):
        x = case("mixed")
        tape = Mock()
        extract(tape, x)
        messages, _ = tape.request.call_args.kwargs["chat"]
        data = json.loads(messages[-1]["content"])
        self.assertEqual(data, dict(room_context=x.context, latest_user=x.message,
                                    previous_assistant=x.previous))
        for field in FIELDS:
            self.assertNotIn(field, messages[0]["content"])
        map_quotes(tape, x, ["Use TSV by default."])
        messages, _ = tape.request.call_args.kwargs["chat"]
        mapped = json.loads(messages[-1]["content"])
        self.assertEqual(mapped["statements"], {"1": "Use TSV by default."})
        self.assertNotIn("latest_user", mapped)
        self.assertNotIn("Try TAR", messages[-1]["content"])
        self.assertEqual(mapped["active"], x.evidence()["active"])

    def test_both_original_and_filtered_input_must_contain_quote(self):
        x = case("own_last")
        part = b7.b6.project(x, ["user", "material", "user"])
        for quote in ("invented", " ", "Use lime for the station guide.", part.message):
            with self.assertRaises(ValueError):
                read_evidence(part, x, result(unresolved=False, quotes=[quote]))
        row = result(unresolved=False, quotes=["Use amber for the museum guide."])
        self.assertEqual(read_evidence(part, x, row).quotes, row["response"]["quotes"])
        for bad in (dict(row, error="timeout"), dict(row, input=6001), dict(row, response=None)):
            with self.assertRaises(ValueError):
                read_evidence(part, x, bad)

    def test_mapping_cannot_supply_a_new_user_quote(self):
        x = case("m46")
        evidence = Evidence(unresolved=False, quotes=["The reader takes tabs now.", "Switch to TSV."])
        row = result(unresolved=False, changes=["2|export.format|TSV", "1|export.tab_support|CLOSE"])
        pool = candidates(x, evidence, row)
        self.assertEqual(set(pool.options), set(x.expected))
        self.assertEqual([v[0].split("|")[2] for v in pool.options.values()], evidence.quotes[::-1])
        for bad in ("0|export.format|TSV", "3|export.format|TSV", "1|bad", "one|a|b"):
            with self.assertRaises(ValueError):
                candidates(x, evidence, result(unresolved=False, changes=[bad]))
        bad = result(unresolved=False, changes=["2|export.format|X", "2|absent|value"])
        self.assertEqual(len(candidates(x, evidence, bad).rejected), 2)

    def test_previous_option_must_exist(self):
        x = case("choose")
        evidence = Evidence(unresolved=False, quotes=[x.message])
        for option, valid in (("Stream", True), ("Missing option", False)):
            pool = candidates(x, evidence, result(unresolved=False,
                              changes=["1|inventory.writer|stream|" + option]))
            self.assertEqual(bool(pool.options), valid)
            if valid:
                line = next(iter(pool.options.values()))[0]
                batch = dict(disposition="modify_state", changes=[line])
                self.assertEqual(assess(x, batch)["matched"], 1)

    def test_empty_and_malformed_evidence_have_distinct_outcomes(self):
        x = case("m7")
        for raw, status in ((result(unresolved=False, quotes=[]), "no_change"),
                            (result(unresolved=True, quotes=[]), "uncertain"),
                            (result(unresolved=False, quotes=["invented"]), "unchecked")):
            with tempfile.TemporaryDirectory() as tmp:
                tape = writer.Recording(Path(tmp) / "run.jsonl", live=True)
                mapping = result(unresolved=False, changes=["1|export.processing|offline"])
                with patch.object(writer, "run_chat", side_effect=[raw, mapping]), \
                        patch.object(writer, "decision", side_effect=native):
                    base, projected, whole, filtered = b7.compare(tape, [x])
                self.assertEqual(base["matched"], 1)
                self.assertEqual(whole["matched"], 1)
                self.assertEqual(projected["accepted"], 0)
                self.assertEqual(filtered["status"], status)
                self.assertEqual(filtered["accepted"], 0)

    def test_full_quotes_share_both_calls_and_replay(self):
        x = case("m7")
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "run.jsonl"
            chat = [result(unresolved=False, quotes=[x.message]),
                    result(unresolved=False, changes=["1|export.processing|offline"])]
            with patch.object(writer, "run_chat", side_effect=chat), \
                    patch.object(writer, "decision", side_effect=native) as model:
                rows = list(b7.compare(writer.Recording(path, live=True), [x]))
            self.assertEqual(model.call_count, 1)
            self.assertEqual(len(writer.Recording(path).rows), 3)
            self.assertEqual([r["matched"] for r in rows], [1, 1, 1, 1])
            self.assertEqual(rows, list(b7.compare(writer.Recording(path), [x])))
            with self.assertRaisesRegex(ValueError, "missing"):
                list(b7.compare(writer.Recording(path), [case("m4")]))

    def test_disjoint_control_passages_have_valid_original_sources(self):
        x = case("own_last")
        part = b7.b6.project(x, ["user", "material", "user"])
        tape = Mock()
        tape.request.side_effect = [
            result(unresolved=False, quotes=["Use amber for the museum guide."]),
            result(unresolved=False, changes=["2|museum.color|amber"]),
            result(unresolved=False, changes=["1|museum.color|amber"]),
        ]
        jobs = list(b7.prepare(tape, [(x, {}, [], part)]))
        self.assertNotEqual(jobs[0][3].name, jobs[1][3].name)
        for _, _, _, _, evidence, pool, error in jobs:
            self.assertFalse(error)
            self.assertTrue(all(q in x.message for q in evidence.quotes))
            self.assertEqual(len(b7.supported(x, pool)), 1)

    def test_projected_control_runs_b6_on_the_selected_text_only(self):
        x = case("paraphrase")
        tape = Mock()
        tape.request.return_value = result(unresolved=False, quotes=["Tabs work in the old reader."])
        plans = b7.retained([x])
        baseline = {x.name: dict(suite="english")}
        with patch.object(b7.b6, "downstream", return_value=[
                ("paraphrase_selected", ([], dict(disposition="no_change", changes=[]), ""))]) as run:
            row, = b7.with_b6_mapper(tape, plans, baseline, 0)
        selected = run.call_args.args[1][0][-1]
        self.assertEqual(selected.message, "Tabs work in the old reader.")
        self.assertEqual(selected.prior, x.prior)
        self.assertEqual(row["source"], selected.name)

    def test_ownership_skips_material_and_replays_b6(self):
        tape = Mock()
        base, projected, whole, filtered = b7.compare(tape, [case("translation")])
        tape.request.assert_not_called()
        for row in (base, projected, whole, filtered):
            self.assertEqual(row["status"], "no_change")
            self.assertEqual(row["calls"], 1)
