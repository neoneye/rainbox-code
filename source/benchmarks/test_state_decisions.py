"""B3 contract tests. Live inference is never needed here."""
import json
import tempfile
import unittest
from dataclasses import replace
from pathlib import Path
from unittest.mock import Mock, patch

from benchmarks import state_decision_probes as probes
from benchmarks import state_writer_probes as writer
from benchmarks.state_decisions import (
    checked_batch, choice_labels, choices, gemma_labels, gemma_request,
)
from benchmarks.state_writer import assess
from benchmarks.test_state_writer import example


def pool_for(case):
    base, _ = probes.propose(probes.Recording(probes.B2), case)
    return probes.recover(case.evidence(), base)


def gemma(*accepted, **overrides):
    output = dict(observation="The user has selected an option.",
                  accept=list(accepted), temporary=[], uncertain=[], reject=[])
    return dict(output, **overrides)


def answer(question, winner, p=1.0):
    probs = dict.fromkeys(question.options, 0.0)
    probs.update({winner: p, "keep": 1 - p})
    return dict(label=winner, probabilities=probs)


class DecisionTests(unittest.TestCase):
    def test_matched_inputs(self):
        cases = probes.EXAMPLES
        pools = [pool_for(x) for x in cases]
        self.assertEqual(len(cases), 44)
        self.assertEqual(sum(bool(p.options) for p in pools), 30)
        self.assertEqual(sum(len(p.options) for p in pools), 47)
        self.assertEqual(sum(len(probes.supported(x, p)) for x, p in zip(cases, pools)), 26)
        for x, p in zip(cases, pools):
            ballot = p.ballot(x.evidence())
            self.assertEqual(set(ballot), set(x.evidence()) | {"candidates"})
            other = replace(x, expected=(), proposal="different", uncertain=True)
            self.assertEqual(other.evidence(), x.evidence())
            chat = gemma_request(ballot)
            self.assertEqual(json.loads(chat[0][1]["content"]), ballot)
            off, on = writer.body(*chat), writer.body(*chat, think=True)
            self.assertTrue(on["think"])
            on["think"] = False
            on["options"]["num_predict"] = off["options"]["num_predict"]
            self.assertEqual(on, off)

    def test_multiple_changes_and_exact_references(self):
        x = example("m46")
        pool = pool_for(x)
        questions = list(choices(pool.ballot(x.evidence())))
        self.assertEqual(len(questions), 2)
        raw = {q.name: answer(q, f"apply{i}") for i, q in enumerate(questions, 1)}
        for labels in (gemma_labels(gemma(2, 1), 2), choice_labels(questions, raw)):
            batch = checked_batch(x.evidence(), pool, labels)
            self.assertTrue(assess(x, batch)["exact"])
            self.assertEqual(batch["changes"], [s[0] for s in pool.options.values()])
        for bad in (gemma(1), gemma(1, 3), gemma(1, 2, reject=[2]), gemma(True, 2)):
            with self.assertRaises(ValueError):
                gemma_labels(bad, 2)

    def test_competing_values_share_one_choice(self):
        x = example("two_options")
        pool = pool_for(x)
        q, = choices(pool.ballot(x.evidence()))
        self.assertEqual(set(q.options), {"keep", "apply1", "apply2", "uncertain", "temporary"})
        labels = choice_labels([q], {q.name: answer(q, "apply2")})
        self.assertEqual(labels, {1: "reject", 2: "accept"})
        with self.assertRaises(ValueError):
            checked_batch(x.evidence(), pool, gemma_labels(gemma(1, 2), 2))

    def test_ties_floor_and_invalid_choices(self):
        x = example("once")
        pool = pool_for(x)
        q, = choices(pool.ballot(x.evidence()))
        self.assertEqual(q.bands.choice, 0)
        tied = {q.name: answer(q, "apply1", 0.5)}
        self.assertEqual(choice_labels([q], tied), {1: "uncertain"})
        tied[q.name]["label"] = "keep"
        self.assertEqual(choice_labels([q], tied), {1: "uncertain"})
        low = {q.name: answer(q, "apply1", 0.6)}
        self.assertEqual(choice_labels([q], low), {1: "accept"})
        self.assertEqual(choice_labels([q], low, 0.8), {1: "uncertain"})
        for bad in ({}, {q.name: None}, {q.name: {}}, {q.name: answer(q, "apply1", 0.4)}):
            with self.assertRaises(ValueError):
                choice_labels([q], bad)
        for labels in (gemma_labels(gemma(temporary=[1]), 1),
                       choice_labels([q], {q.name: answer(q, "temporary")})):
            self.assertTrue(assess(x, checked_batch(x.evidence(), pool, labels))["exact"])

    def test_failed_or_over_budget_never_writes(self):
        x = example("m46")
        pool = pool_for(x)
        for err, tokens in (("timeout", None), (None, 6001)):
            tape = Mock()
            tape.request.return_value = dict(error=err, input=tokens, response=gemma(1, 2))
            _, _, batch, reason = probes.decide(tape, x, "gemma", pool)
            self.assertIsNone(batch)
            self.assertTrue(reason)
        x = example("da_weekends")
        tape = Mock()
        _, _, batch, _ = probes.decide(tape, x, "thinking", pool_for(x))
        self.assertIsNone(batch)
        tape.request.assert_not_called()

    def test_replay_preserves_probabilities_and_does_not_regenerate(self):
        x = example("m46")
        pool = pool_for(x)
        questions = list(choices(pool.ballot(x.evidence())))
        answers = [Mock(name=q.name, reason=None) for q in questions]
        for i, (q, item) in enumerate(zip(questions, answers), 1):
            item.name = q.name
            item.label = f"apply{i}"
            item.probabilities = answer(q, item.label, 0.6)["probabilities"]
        meta = dict(reply={}, elapsed_ms=12, model_digest="local", server_version="test")
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "decisions.jsonl"
            with patch.object(writer, "ask_model", return_value=(answers, meta)) as native, patch.object(
                    writer, "run_chat", return_value=dict(response=gemma(1, 2), error=None,
                                                         ms=15, input=100, output=40)) as chat:
                rows = list(probes.compare(probes.Recording(path, live=True), [x]))
            self.assertEqual(chat.call_count, 2)
            self.assertEqual(native.call_count, 2)
            self.assertTrue(all(r["exact"] and r["calls"] == 3 for r in rows))
            replay = probes.Recording(path)
            self.assertEqual(rows, list(probes.compare(replay, [x])))
            strict = list(probes.compare(replay, [x], threshold=0.8))
            self.assertEqual([r["matched"] for r in strict], [2, 2, 0, 0])
            with self.assertRaises(ValueError):
                probes.decide(replay, replace(x, message="Changed message"), "gemma", pool)
