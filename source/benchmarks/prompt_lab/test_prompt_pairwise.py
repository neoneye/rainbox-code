import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from benchmarks.prompt_lab import prompt_pairwise as ab


def ballot(top, p=0.9):
    values = {k: p if k == top else (1 - p) / 3 for k in ab.OPTIONS}
    return {k: values for k in ab.AXES}


def frozen():
    return dict(passages=["source"], rounds=[dict(generation=1, batch=[0])],
                nodes=[dict(id=i, tests={"0": dict(answer=f"reading {i}")}) for i in [3, 5]])


class PairTests(unittest.TestCase):
    def test_blind_and_swapped(self):
        matches = ab.cases(frozen(), [5, 3], 1)
        trials = list(ab.trials(matches))
        self.assertEqual(len(trials), 12)
        first, second = [state for (m, i, _), state in trials if m == ab.MODELS[0] and i == 3]
        self.assertEqual(set(first), {"task", "passage", "A", "B"})
        self.assertEqual([first["A"], first["B"]], [second["B"], second["A"]])
        self.assertEqual(first["A"], "reading 3")
        with self.assertRaises(ValueError):
            ab.cases(frozen(), [3, 7], 1)

    def test_order_and_abstention(self):
        for a, b, expected in [("A", "B", "A"), ("B", "A", "B"), ("A", "A", "unstable"),
                               ("tie", "A", "unstable"), ("tie", "tie", "tie"),
                               ("garbage", "garbage", "garbage")]:
            self.assertEqual(set(ab.decide(ballot(a), ballot(b)).values()), {expected})
        self.assertEqual(ab.decide(ballot("A", .6), ballot("B"), .8)["detail"], "abstain")
        self.assertEqual(ab.choice(dict.fromkeys(ab.OPTIONS, .25)), "abstain")

    def test_voting_and_controls(self):
        matches = ab.cases(frozen(), [3, 5], 1)
        votes = {(m, 3, rev): ballot("B" if rev else "A") for m in ab.MODELS for rev in (False, True)}
        games = ab.score(matches, votes)
        self.assertEqual(len(games), 1)
        self.assertEqual(ab.elo(games), {3: 1516, 5: 1484})
        for v in votes.values():
            v.update({k: ballot("garbage")[k] for k in list(ab.AXES)[:4]})
        games = ab.score(matches, votes)
        self.assertIsNone(games[0]["actual"])
        self.assertEqual(ab.elo(games), {3: 1500, 5: 1500})
        votes = {key: ballot("tie") for key in votes}
        self.assertEqual(ab.score(matches, votes)[0]["actual"], .5)

    def test_elo_batch_is_simultaneous(self):
        games = [dict(passage=0, pair=pair, actual=1) for pair in [(3, 5), (3, 7), (5, 7)]]
        self.assertEqual(ab.elo(games), ab.elo(games[::-1]))
        self.assertEqual(sum(ab.elo(games).values()), 4500)

    def test_strict_replay(self):
        matches = ab.cases(frozen(), [3, 5], 1)
        with TemporaryDirectory() as tmp, patch.object(ab, "ask_model") as ask:
            path = Path(tmp) / "votes.jsonl"
            lines = [json.dumps(dict(key=k, digest="local", probabilities=ballot("tie"),
                     request=ab.fingerprint([state, list(map(ab.asdict, ab.QUESTIONS))])))
                     for k, state in ab.trials(matches)]
            path.write_text("\n".join(lines))
            self.assertEqual(len(ab.collect(path, matches)), len(lines))
            matches[3]["text"] = "changed"
            with self.assertRaisesRegex(ValueError, "Changed comparison"):
                ab.collect(path, matches)
            ask.assert_not_called()

    def test_local_report_escapes_worker_answers(self):
        from benchmarks.prompt_lab.prompt_pairwise_view import render
        result = frozen()
        result["nodes"] = [dict(id=i, prompt="Read", tests={"0": dict(total=20, answer="<script>")})
                           for i in range(2)]
        matches = ab.cases(result, [0, 1], 1)
        votes = {key: ballot("A") for key, _ in ab.trials(matches)}
        games = ab.score(matches, votes)
        html = render(result, matches, votes, games, games)
        self.assertIn("No qualifying match", html)
        self.assertIn("&lt;script&gt;", html)
        self.assertNotIn("<script>", html)
