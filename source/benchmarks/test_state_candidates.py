"""Offline checks for Experiment B2. No calls to local inference."""
import json
import tempfile
import unittest
from dataclasses import replace
from pathlib import Path
from unittest.mock import patch

from benchmarks import state_candidate_probes as probes
from benchmarks.state_candidate_scores import (
    CHECKS, Score, questions, rating_request, read_scores, select, verdict, verify,
)
from benchmarks.state_candidates import FOCUS, Pool, brainstorm, recover
from benchmarks.state_writer import assess
from benchmarks.test_state_writer import example, gold


def score(i=1, **values):
    yes = {k: "yes" for k in CHECKS}
    yes["temporary"] = "no"
    return Score(id=i, **(yes | values))


def build(case, *lines, unresolved=False):
    pool = Pool()
    pool.collect(case.evidence(), dict(unresolved=unresolved, candidates=list(lines)))
    return pool


def row(payload):
    return dict(response=payload, error=None, input=100, output=50, ms=50)


class CandidateTests(unittest.TestCase):
    def test_only_visible_evidence(self):
        for case in probes.EXAMPLES:
            other = replace(case, expected=(), uncertain=True, proposal="secret", group="secret")
            for focus in FOCUS:
                messages, _ = brainstorm(case, focus)
                self.assertEqual(json.loads(messages[-1]["content"]), case.evidence())
                self.assertEqual(brainstorm(case, focus), brainstorm(other, focus))
        case = example("m46")
        pool = build(case, *gold(case)["changes"])
        ballot = pool.ballot(case.evidence())
        messages, _ = rating_request(ballot)
        self.assertEqual(json.loads(messages[-1]["content"]), ballot)
        self.assertEqual(set(ballot), set(case.evidence()) | {"candidates"})
        self.assertEqual(len(questions(ballot)), 2 * len(CHECKS))

    def test_merge_and_reject_individually(self):
        x = example("m46")
        first, second = gold(x)["changes"]
        pool = build(x, first, "bad", "export.format|TSV|TSV")
        pool.collect(x.evidence(), dict(unresolved=False, candidates=[
            first, second, "export.format|CSV|TSV", "export.tab_support|CLOSE|invented"]))
        self.assertEqual(list(pool.options), list(x.expected))
        self.assertEqual(pool.options[x.expected[0]], [first, "export.format|TSV|TSV"])
        self.assertEqual(len(pool.rejected), 3)
        batch, _ = select(x.evidence(), pool, {2: score(2), 1: score()})
        self.assertTrue(assess(x, batch)["exact"])
        self.assertTrue(probes.snapshot(x, batch))
        self.assertFalse(probes.snapshot(x, None))

    def test_gate_and_verifier(self):
        self.assertEqual(verdict(score()), "accept")
        for key in CHECKS:
            bad = score(**{key: "yes" if key == "temporary" else "no"})
            self.assertNotEqual(verdict(bad), "accept")
            self.assertNotEqual(verify(score(), bad), "accept")
            self.assertNotEqual(verify(bad, score()), "accept")
            self.assertEqual(verdict(score(**{key: "unclear"})), "uncertain")
        self.assertEqual(verify(score(), score(evidence="unclear")), "uncertain")
        self.assertEqual(verify(score(), score(authority="unclear")), "uncertain")
        self.assertEqual(verify(score(), score(relevance="unclear")), "accept")

    def test_temporary_does_not_change_schedule(self):
        x = example("once")
        pool = build(x, "briefing.time|09:15|09:15")
        raw, trace = select(x.evidence(), pool, {1: score(temporary="yes")})
        self.assertTrue(assess(x, raw)["exact"])
        self.assertEqual(trace, {1: "temporary"})

    def test_conflict_leaves_independent_edit(self):
        x = example("m2")
        a, b = ("export.format|" + v + "|" + x.message for v in ("CSV", "TSV"))
        for order in ((a, b), (b, a)):
            pool = build(x, *order, *gold(x)["changes"])
            raw, labels = select(x.evidence(), pool, {i: score(i) for i in (1, 2, 3)})
            self.assertEqual(labels, {1: "conflict", 2: "conflict", 3: "accept"})
            self.assertTrue(assess(x, raw)["exact"])

    def test_failures_and_empty_results(self):
        x = example("missing_options")
        self.assertTrue(assess(x, select(x.evidence(), build(x, unresolved=True), {})[0])["exact"])
        self.assertEqual(select(x.evidence(), Pool(), {})[0]["disposition"], "no_change")
        self.assertIsNone(select(x.evidence(), build(x, "bad"), {})[0])
        pool = build(x, "export.format|CSV|Use B.")
        for scores in (None, {}, {2: score(2)}):
            self.assertIsNone(select(x.evidence(), pool, scores)[0])
        pool.collect(x.evidence(), None)
        self.assertIsNone(select(x.evidence(), pool, {1: score()})[0])

    def test_complete_ballot_required(self):
        for ids in ((1, 1), (1,), (2, 3), (2, 1, 3)):
            votes = row({"scores": [score(i).model_dump() for i in ids]})
            self.assertIsNone(read_scores(votes, 2))
        decisions = {f"c1_{k}": {"label": v} for k, v in vars(score()).items() if k != "id"}
        self.assertEqual(read_scores(row(decisions), 1, system_one=True), {1: score()})
        for failure in (dict(row(decisions), error="timeout"), dict(row(decisions), input=6001),
                        row({}), row(dict(decisions, c1_authority={"label": None}))):
            self.assertIsNone(read_scores(failure, 1, system_one=True))

    def test_raw_vs_supported(self):
        x = example("choose")
        bad = dict(unresolved=False, candidates=["inventory.writer|stream|Use B."])
        good = dict(unresolved=False, candidates=gold(x)["changes"])
        pool = Pool()
        pool.collect(x.evidence(), bad)
        counts = probes.coverage(x, pool, [row(bad), row(bad)])
        self.assertEqual((counts["raw"], counts["matched"]), (1, 0))
        pool.collect(x.evidence(), good)
        counts = probes.coverage(x, pool, [row(bad), row(good)])
        self.assertEqual((counts["direct"], counts["effects"], counts["matched"]), (0, 1, 1))

    def test_recovery_proposes_but_cannot_apply(self):
        for name, bad in (("choose", "inventory.writer|stream|B."),
                          ("m58", "export.processing|online|Lift"),
                          ("project", "project.name|Juniper|")):
            x = example(name)
            base = build(x, bad)
            recovered = recover(x.evidence(), base)
            self.assertFalse(base.options)
            self.assertEqual(list(recovered.options), list(x.expected))
            batch, _ = select(x.evidence(), recovered, {1: score(evidence="no")})
            self.assertFalse(batch["changes"])
        x = example("missing_options")
        base = build(x, "inventory.writer|stream|B.")
        self.assertFalse(recover(x.evidence(), base).options)

    def test_misplaced_value_and_repeat(self):
        x = example("m46")
        base = build(x, "export.tab_support|TSV|Switch to TSV.",
                     "export.goal|old_reader|invented")
        self.assertEqual(set(recover(x.evidence(), base).options), set(x.expected))
        self.assertFalse(recover(x.evidence(), build(x, "export.goal|old_reader|TSV")).options)

    def test_replay_and_shared_ballots(self):
        x = example("m2")
        lines = [*gold(x)["changes"]] + [
            s + "|" + x.message for s in ("export.format|CSV", "export.format|TSV",
                                         "export.processing|offline")]
        ideas = row(dict(unresolved=False, candidates=lines))
        chats = [ideas, ideas, row({"scores": [score(i).model_dump() for i in (1, 2, 3)]}),
                 row({"scores": [score().model_dump()]})]

        def decisions(model, evidence, qs):
            return row({q.name: dict(p=0.1 if q.name.endswith("temporary") else 0.9,
                                     label="no" if q.name.endswith("temporary") else "yes")
                        for q in qs})

        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "record.jsonl"
            with patch("benchmarks.state_writer_probes.run_chat", side_effect=chats), patch(
                    "benchmarks.state_writer_probes.decision", side_effect=decisions):
                results = list(probes.compare(probes.Recording(path, live=True), [x]))
            replay = probes.Recording(path)
            self.assertEqual(results, list(probes.compare(replay, [x])))
            self.assertEqual(len(replay.rows), 8)
            with patch.object(probes, "EXAMPLES", (x,)), patch(
                    "builtins.print") as report:
                probes.sensitivity(replay)
                self.assertEqual(report.call_count, 9)
            self.assertEqual(results, list(probes.compare(replay, [x])))
            self.assertEqual([r["calls"] for r in results[1:]], [4, 4, 4, 6, 4])
            for result in results[1:]:
                self.assertEqual(result["ballot"][4], "accept")
                self.assertEqual(result["ballot"][2], "conflict")
            with self.assertRaises(ValueError):
                list(probes.compare(replay, [replace(x, message="Changed source")]))
