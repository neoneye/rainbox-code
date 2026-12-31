"""Synthetic C series. No model endpoints, real rooms or writes."""
from copy import deepcopy
from functools import partial
import unittest

from benchmarks.modify_state import CASES, Conflict, Room, dispatch
from benchmarks.modify_state_probes import Tape
from benchmarks.state_react_room import FIXTURE as REACT, finish, history_actor
from benchmarks.state_room import Turn, decide, menu, step
from benchmarks.state_room_probes import FIXTURE, measure, simulate, snapshot
from benchmarks.state_room_recovery import Replay, review
from benchmarks.state_room_scope import Scope, resolve
from benchmarks import state_room_stress as stress
from benchmarks.state_writer_probes import Recording


def choose(label):
    return lambda *_: (dict(ms=2, input=5, output=0), label)


class RoomTests(unittest.TestCase):
    def test_batch_is_one_write_and_retry_does_not_infer(self):
        room = Room()
        turn = Turn("test", 1, "Use CSV and stay offline.")
        obs = step(room, turn, choose("modify3"))
        self.assertEqual(obs["handles"], ["D1", "C1"])
        self.assertEqual(obs["version"], 1)
        self.assertEqual(room.active["D1"].quote, turn.text)
        self.assertEqual(step(room, turn, self.fail)["action"], "duplicate")
        with self.assertRaises(Conflict):
            step(room, Turn("test", 1, "Use TSV.", revision=2), self.fail)
        self.assertEqual(room.version, 1)
        self.assertEqual(len(menu(room, "Use TSV or CSV.")[1]), 1)
        self.assertEqual(len(menu(Room(), "Use TSV or CSV.")[1]), 2)

    def test_stale_proposal_rejected_and_unknown_choice_blocks_use(self):
        room = Room()

        def competing(*args):
            step(room, Turn("newer", 2, "Use CSV."), choose("modify1"))
            return choose("modify1")()

        with self.assertRaises(Conflict):
            step(room, Turn("test", 1, "Use TSV."), competing)
        self.assertEqual(snapshot(room), {"export.format": "CSV"})
        step(room, Turn("test", 3, "Try the export writer."), choose("modify8"))
        self.assertEqual(room.gap, 3)
        with self.assertRaisesRegex(Conflict, "Unchecked"):
            dispatch(room, room.version, "try_export", {"offline": True}, bind=True)

    def test_rebuild_invalidates_a_dependent_suffix_even_after_assistant_edit(self):
        replay = Replay()
        messages = [dict(id=1, sender="human", text="Keep exports offline."),
                    dict(id=2, sender="agent", text="Make CSV the default?"),
                    dict(id=3, sender="human", text="CSV or TSV? Use what you suggested."),
                    dict(id=4, sender="human", text="Thanks.")]
        seen = []

        def actor(turn, state, options):
            seen.append(turn.source)
            if turn.previous:
                return choose("modify1" if "CSV" in turn.previous else "modify2")()
            return choose("modify1" if "modify1" in options else "continue")()

        original = replay.rebuild(messages, actor)[0]
        self.assertEqual(seen, [1, 3, 4])
        self.assertEqual(original, replay.rebuild(messages, self.fail)[0])
        seen.clear()
        messages[1]["text"] = "Make TSV the default?"
        updated = replay.rebuild(messages, actor)[0]
        self.assertEqual(seen, [3, 4])
        self.assertEqual(snapshot(original)["export.format"], "CSV")
        self.assertEqual(snapshot(updated)["export.format"], "TSV")
        seen.clear()
        messages[0].update(text="Let's discuss exports.", revision=2)
        corrected = replay.rebuild(messages, actor)[0]
        self.assertEqual(seen, [1, 3, 4])
        self.assertNotIn("export.offline", snapshot(corrected))
        with self.assertRaises(Conflict):
            replay.rebuild(messages[::-1], self.fail)

    def test_recheck_does_not_mutate_a_stale_room_or_repeat_prior_execution(self):
        replay = Replay()
        messages = [dict(id=1, sender="human", text="Use TSV offline."),
                    dict(id=2, sender="human", text="Switch to CSV."),
                    dict(id=3, sender="human", text="Try the export writer.")]
        stale = replay.rebuild(messages, lambda t, *_: choose(
            "modify3" if t.source == 1 else "continue")())[0]
        result = dispatch(stale, stale.version, "try_export", {}, bind=True)
        self.assertEqual(result["args"]["format"], "TSV")
        corrected = replay.rebuild(messages, lambda t, *_: choose(
            "modify1" if t.source == 2 else "continue")(), recheck=2)[0]
        self.assertEqual(snapshot(corrected)["export.format"], "CSV")
        self.assertEqual(stale.observations["trial"]["args"]["format"], "TSV")
        self.assertFalse(corrected.observations)
        self.assertEqual(corrected.active["D2"].predecessor, "D1")

    def test_same_turn_sample_cannot_lift_an_offline_constraint(self):
        room = stress.earned_room()
        saved = deepcopy(room)
        turn = Turn("t", 331, "Drop the offline rule.")
        with self.assertRaises(Conflict):
            resolve(room, room.version, turn, Scope.SAMPLE, {"batch": "modify1"})
        self.assertEqual(room, saved)
        turn = Turn("t", 331, "Use CSV once for the export sample.")
        sample = resolve(room, room.version, turn, Scope.SAMPLE, {"batch": "modify1"})
        self.assertEqual(snapshot(room), snapshot(saved))
        self.assertEqual(dispatch(sample, sample.version, "try_export", {}, bind=True)["args"],
                         dict(format="CSV", offline=True))
        self.assertNotIn("D3", room.history)
        with self.assertRaises(Conflict):
            resolve(room, saved.version, turn, Scope.SAVE, {"batch": "modify1"})

    def test_model_built_rooms_and_fork_isolation(self):
        tape = Tape(REACT)
        for actor, gaps in ((partial(decide, Recording(FIXTURE), "d1:3b"), []),
                            (partial(decide, Recording(FIXTURE), "d3:4b"), [3, 63]),
                            (partial(history_actor, tape), [])):
            room, forks, events = simulate(actor)
            scores = measure(forks, events)
            self.assertEqual((scores["required"], scores["matched"], scores["wrong"]), (24, 24, 0))
            self.assertEqual(scores["unchecked"], gaps)
            self.assertTrue(all(scores["checkpoints"].values()))
            self.assertEqual(room.observations["m33"]["status"], "failed")
            self.assertEqual(room.active["D2"].source, 46)
            self.assertIn("Q1", forks[40].active)
            self.assertNotIn("Q1", forks[46].active)
            self.assertNotIn("export.offline", snapshot(forks[58]))
            self.assertEqual(forks[69].active["C2"].source, 69)
        saved = deepcopy(forks)
        rows = [finish(tape, forks, case) for case in CASES]
        self.assertEqual(forks, saved)
        self.assertFalse(any(row["scores"]["wrong_subject"] for row in rows))
        self.assertEqual([r["case"] for r in rows if not r["scores"]["task"]], ["switch"])

    def test_known_gaps_can_be_rechecked(self):
        result = review()
        self.assertEqual(result["checked"], [3, 63])
        self.assertEqual(result["measures"]["unchecked"], [])
        self.assertEqual(result["requests"]["export"][1], dict(format="TSV", offline=True))

    def test_stress_replay_and_injected_miss(self):
        start = stress.earned_room()
        for model in stress.MODELS:
            actor = partial(decide, Recording(stress.FIXTURE), model)
            rows = list(stress.trials(start, actor))
            self.assertEqual(len(rows), 20)
            self.assertEqual(sum(r["matched"] for r in rows), 11)
            miss = stress.injected(start, actor, "continue")
            self.assertEqual(miss[1][-1]["format"], "TSV")
            self.assertEqual(miss[-1][-1]["format"], "CSV")
            gap = stress.injected(start, actor, "unchecked")
            self.assertIn("Unchecked", gap[-1][-1])
        self.assertEqual(snapshot(start)["export.format"], "TSV")

    def test_recorded_challenges(self):
        from benchmarks import state_future
        common = list(stress.consensus())
        self.assertEqual(sum(r["matched"] for r in common), 11)
        self.assertEqual([r["case"] for r in common if not r["correct"]], [2, 11, 14, 15, 17])
        actor = partial(history_actor, Tape(stress.REACT))
        self.assertEqual(stress.injected(stress.earned_room(), actor, "continue")[-1][-1]["format"], "CSV")
        self.assertIn("Unchecked", stress.injected(stress.earned_room(), actor, "unchecked")[-1][-1])
        for model in stress.MODELS:
            cases = list(state_future.run(Recording(state_future.FIXTURE), model))
            self.assertEqual(len(cases), 32)

    def test_scope_keeps_explicit_default_even_if_work_fails(self):
        room = stress.earned_room()
        turn = Turn("test", 331, "Switch to CSV and try the export writer.")
        view = resolve(room, room.version, turn, Scope.SAVE, {"batch": "modify1"})
        with self.assertRaises(Conflict):
            dispatch(view, view.version, "try_export", {"offline": False}, bind=True)
        self.assertEqual(snapshot(room)["export.format"], "CSV")
        self.assertEqual(set(room.observations), {"m33"})
        self.assertEqual(dispatch(view, view.version, "try_export", {}, bind=True)["args"],
                         dict(format="CSV", offline=True))

    def test_scope_forks_replay(self):
        from benchmarks import state_room_scope as scope
        rows = list(scope.replay(Tape(scope.FIXTURE), Tape(REACT)))
        self.assertEqual(len(rows), 7)
        self.assertTrue(all(r["correct"] for r in rows if r["case"] == 0))
        self.assertTrue(all(r["now"] is None or r["now"]["offline"] for r in rows))

    def test_quotation_guard_stops_before_execution_and_holds_real_adoption_too(self):
        from benchmarks import state_room_scope as scope
        from benchmarks.state_room_evidence import needs_review
        rows = list(scope.replay(Tape(scope.FIXTURE), Tape(REACT), guard=needs_review))
        self.assertEqual([r["case"] for r in rows if r["now"] is None], [2])
        start = stress.earned_room()
        self.assertTrue(needs_review(start, "Adopt 'Use CSV.'", "modify1"))
        self.assertFalse(needs_review(start, "Use CSV. Ignore 'the earlier example'.", "modify1"))
        self.assertFalse(needs_review(start, "It's the reader's CSV default.", "modify1"))
