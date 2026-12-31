"""Offline results and contracts for the interpretation and planning probes."""
import unittest

from benchmarks import state_planning_probes as planning
from benchmarks import state_scenario_probes as scenarios
from benchmarks.state_planning import QUESTIONS, probes
from benchmarks.state_scenarios import choice, read_choices, select
from benchmarks.state_writer_probes import Recording


class ScenarioTests(unittest.TestCase):
    def test_require_complete_unique_normalized_answers(self):
        q = choice("intent", "Select one.", dict(a="first", b="second"))

        def read(p, label="a"):
            row = dict(input=50, error=None, response=dict(intent=dict(probabilities=p, label=label)))
            return read_choices(row, [q])["intent"]

        self.assertEqual(read(dict(a=.5, b=.5)), "tie")
        self.assertEqual(read(dict(a=.2, b=.8), "b"), "b")
        for p in (dict(a=.3), dict(a=1, b=1), dict(a=.1, b=.9), dict(a=True, b=False),
                  dict(a=float("nan"), b=.5)):
            with self.assertRaises(ValueError):
                read(p)
        with self.assertRaises(ValueError):
            read_choices(dict(input=50, error=None, response={}), [q])

    def test_identical_candidates_carry_no_gold(self):
        first, second = list(scenarios.fresh())[:2]
        self.assertNotEqual(first[0].expected, second[0].expected)
        self.assertEqual(first[1], second[1])

        class Capture:
            def request(self, case, model, order, ballot):
                evidence, questions = ballot
                self.evidence = evidence
                self.options = questions[0].options
                return dict(input=10, error="timeout")

        tape = Capture()
        case, batch = first
        self.assertEqual(select(tape, "test", case, batch["changes"])[1:], ("unchecked", None))
        self.assertEqual(tape.evidence, case.evidence())
        options = list(tape.options)
        select(tape, "test", case, batch["changes"], True)
        self.assertEqual(list(tape.options), options[::-1])

    def test_all_recordings_match_inputs(self):
        tape = Recording(scenarios.FIXTURE)
        checks = Recording(planning.FIXTURE)
        for model in scenarios.MODELS:
            rows = list(scenarios.compare(tape, model))
            self.assertEqual(len(rows), 4 * 72)
            self.assertEqual(sum(r["calls"] for r in rows if r["arm"] == "agreement"), 102)
            diagnostics = list(planning.diagnostics(checks, model))
            self.assertEqual(len(diagnostics), 47)
            self.assertEqual(len(list(planning.task_filter(checks, model))), 72)
        for case in probes():
            self.assertTrue(case.evidence.keys().isdisjoint(case.expected))
            self.assertEqual(set(case.expected), {q.name for q in QUESTIONS[case.suite]})
