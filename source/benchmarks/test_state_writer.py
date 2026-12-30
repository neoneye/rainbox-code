"""Deterministic tests. No models or database needed."""
import tempfile
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

from benchmarks import state_writer_probes as probes
from benchmarks.state_writer import assess, skip
from benchmarks.state_writer_cases import EXAMPLES, FIELDS


def example(name):
    return next(x for x in EXAMPLES if x.name == name)


def gold(case):
    return dict(disposition=case.disposition, changes=[
        "|".join([field, value or "CLOSE", case.message])
        + ("|" + case.proposal if case.proposal else "")
        for op, field, target, value in case.expected])


class WriterTests(unittest.TestCase):
    def test_gold_and_evidence(self):
        self.assertEqual(len(set(x.name for x in EXAMPLES)), len(EXAMPLES))
        for x in EXAMPLES:
            with self.subTest(case=x.name):
                self.assertTrue(assess(x, gold(x))["exact"])
                self.assertEqual(set(x.evidence()), {"previous_assistant", "room_context",
                                                     "latest_user", "active"})
                for handle, field, value in x.prior:
                    kind, values = FIELDS[field]
                    self.assertEqual(handle[0], kind[0].upper())
                    self.assertTrue(not values or value in values)

    def test_no_partial_mutation(self):
        case = example("m46")
        for bad in ("export.format|CLOSE|Switch to TSV.", "export.tab_support|CLOSE|made up",
                    "garden.plant|CLOSE|Switch to TSV.", "export.tab_support|TSV|TSV", "oops"):
            raw = gold(case)
            raw["changes"][1] = bad
            result = assess(case, raw)
            self.assertEqual(result["status"], "unchecked")
            self.assertEqual(result["accepted"], 0)

    def test_confirmation_evidence(self):
        case = example("choose")
        for option in ("", "invented", "A. Buffer the entire inventory."):
            raw = gold(case)
            raw["changes"][0] = raw["changes"][0].replace(case.proposal, option)
            self.assertFalse(assess(case, raw)["exact"])

    def test_unavailable_never_skips(self):
        for label in (None, "change", "unclear"):
            self.assertFalse(skip({"label": label}))
        self.assertFalse(skip(None))
        self.assertTrue(skip({"label": "unchanged"}))
        for raw in (None, {}, {"changes": []}):
            self.assertEqual(assess(example("once"), raw)["status"], "unchecked")

    def test_cooldown_and_replay(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "run.jsonl"
            tape = probes.Recording(path, live=True)
            with patch.object(probes.time, "sleep") as sleep, patch.object(
                    probes, "run_chat", return_value={"ms": 5, "error": None}) as chat:
                for x in EXAMPLES[:11]:
                    tape.request(x, "writer", chat=probes.writer_request(x))
                sleep.assert_called_once_with(60)
                replay = probes.Recording(path)
                replay.request(x, "writer", chat=probes.writer_request(x))
                self.assertEqual(chat.call_count, 11)
                with self.assertRaises(ValueError):
                    replay.request(x, "writer", chat=probes.writer_request(EXAMPLES[0]))
                with self.assertRaises(ValueError):
                    replay.request(EXAMPLES[11], "writer", chat=probes.writer_request(EXAMPLES[11]))

    def test_optional_retry_and_reply(self):
        from benchmarks.state_writer_react import optional

        case = example("m46")
        first = {"action": "modify_state", "args": {"changes": []}}
        second = {"action": "modify_state", "args": {"changes": gold(case)["changes"]}}
        tape = Mock(spec=probes.Recording)
        tape.request.side_effect = [{"response": first}, {"response": second}]
        calls, raw, action = optional(case, tape)
        self.assertEqual(len(calls), 2)
        self.assertEqual(action, "modify_state")
        self.assertTrue(assess(case, raw)["exact"])
        said = {"action": "reply", "args": {"message": "I switched it."}}
        tape.request.side_effect = [{"response": said}]
        _, raw, action = optional(case, tape)
        self.assertEqual(action, "reply")
        self.assertFalse(assess(case, raw)["exact"])

    def test_paired_trial_skip_and_fallback(self):
        from benchmarks.state_writer_score import totals, trials
        case = example("m7")
        tape = Mock(spec=probes.Recording)
        tape.rows = {}
        for arm, response in [("d1:3b", {"label": "unchanged"}), ("d3:4b", {"label": None}),
                              ("writer", gold(case))]:
            tape.rows[arm, case.name, 0] = dict(ms=10, input=10, output=0, response=response)
        with patch("benchmarks.state_writer_score.optional", return_value=(
                [tape.rows["writer", case.name, 0]], gold(case), "modify_state")):
            full, fast, fallback, optional, retry, combined = trials(tape, [case])
        self.assertEqual(combined["calls"], 1)
        self.assertEqual(retry["matched"], full["matched"])
        self.assertEqual(full["matched"], 1)
        self.assertEqual(fast["matched"], 0)
        self.assertEqual(fallback["matched"], 1)
        self.assertEqual(fallback["ms"], 20)
        counts = totals([full, fast, fallback, optional])
        self.assertEqual(counts["skip_positive"], 1)
        self.assertEqual(counts["matched"], 3)
        self.assertEqual(counts["calls"], 5)

    def test_retry_uses_only_runtime_validation(self):
        from benchmarks.state_writer import retry_request
        x = example("m58")
        messages, _ = probes.writer_request(x)
        raw = gold(x)
        self.assertIsNone(retry_request(messages, x.evidence(), raw))
        raw["changes"][0] = raw["changes"][0].replace("CLOSE", "online")
        retry, _ = retry_request(messages, x.evidence(), raw)
        self.assertEqual(retry[:2], messages)
        # A silent omission is invisible to the validator.
        self.assertIsNone(retry_request(messages, x.evidence(),
                                        dict(disposition="no_change", changes=[])))

    def test_targets_do_not_use_answer_key(self):
        from benchmarks.state_writer import target_questions
        x = example("m46")
        questions = target_questions(x.evidence())
        self.assertEqual([q.name for q in questions], ["G1", "D1", "C1", "Q1"])
        self.assertTrue(all(q.kind == "noul" for q in questions))

    def test_decision_diagnostics_have_distinct_inputs(self):
        x = example("m7")
        with tempfile.TemporaryDirectory() as tmp:
            tape = probes.Recording(Path(tmp) / "tape", live=True)
            tape.rows["writer", x.name, 0] = dict(response=gold(x))
            with patch.object(probes, "decision", return_value={"ms": 10, "error": None}) as ask:
                for step in (0, 1, 2):
                    tape.request(x, "d1:3b", step)
            gate, targets, review = ask.call_args_list
            self.assertEqual(gate.args[1], targets.args[1])
            self.assertNotIn("proposed", gate.args[1])
            self.assertEqual(review.args[1]["proposed"], gold(x)["changes"])

    def test_fallback_only_for_rejected_response(self):
        from benchmarks.state_writer_score import trials
        case = example("m7")
        tape = Mock(spec=probes.Recording)
        call = dict(ms=10, input=10, output=0, response=None)
        tape.rows = {(arm, case.name, 0): call for arm in ("d1:3b", "d3:4b", "writer")}
        with patch("benchmarks.state_writer_score.optional", return_value=(
                [call], gold(case), "modify_state")):
            combined = list(trials(tape, [case]))[-1]
            self.assertTrue(combined["exact"])
            self.assertEqual(combined["calls"], 2)
            # Even a wrong no_change does not trigger a retry.
            call["response"] = dict(disposition="no_change", changes=[])
            combined = list(trials(tape, [case]))[-1]
            self.assertFalse(combined["exact"])
            self.assertEqual(combined["calls"], 1)
