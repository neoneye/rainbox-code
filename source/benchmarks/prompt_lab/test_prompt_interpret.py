"""Offline checks for the interpretation, revision and selection experiments."""
import json
import unittest
from unittest.mock import patch

from benchmarks.prompt_lab import prompt_interpret as study
from benchmarks.prompt_lab import prompt_interpret_judges as other


def simulate(prefer, invalid=(), *, mode=study.MODE, prompt_prefix="Prompt"):
    """Synthetic worker embeds its prompt ID so the test judge can rank it."""
    requests = {}

    def call(label, body):
        assert label not in requests
        requests[label] = body
        user = body["messages"][1]["content"]
        _, role, name = label.split("/", 2)
        if role == "write":
            return f"Prompt {name}"
        if role == "critic":
            return json.dumps(dict(criticism=f"Blunt objection for {name}."))
        if role == "explain":
            return json.dumps(dict(what_is_going_on=f"Observed behavior of {name}."))
        if role == "diagnose":
            return json.dumps(dict(analysis=f"Inspect evidence for {name}.",
                                   hypothesis="Request one supporting phrase."))
        if role == "revise":
            return json.dumps(dict(reasoning="Clarify the evidence rule.",
                                   new_system_prompt=f"{prompt_prefix} {name}", confidence=1))
        if role == "worker":
            quote = " ".join(user.split()[:3])
            if name in invalid:
                quote = "untraceable excerpt"
            return json.dumps(dict(quote=quote, reading=name, alternative="An alternative."))
        pair = json.loads(user)
        scores = prefer(pair["A"]["reading"], pair["B"]["reading"])
        return json.dumps({side: dict.fromkeys(study.RUBRIC, score)
                           for side, score in zip("AB", scores)})

    return study.experiment(call, mode), requests


def newer(a, b):
    return (5, 2) if a > b else (2, 5)


class InterpretationTests(unittest.TestCase):
    def test_promoted_chain_and_holdout(self):
        result, calls = simulate(newer)
        self.assertEqual(len(calls), 42)
        for label in ("0/write/cold", "0/write/warm"):
            self.assertEqual(calls[label]["messages"][0]["content"], study.WRITE)
        self.assertEqual(result["initial"]["start"], "warm")
        self.assertEqual(result["survivor"], "SP5")
        self.assertEqual(set(result["holdout"]["checks"]), {"brief", "SP1"})
        passages = [calls[f"{i}/worker/{'SP1' if i else 'warm'}"]["messages"][1]["content"]
                    for i in range(6)]
        self.assertEqual(len(set(passages)), 6)
        for i, row in enumerate(result["rounds"], 1):
            self.assertEqual(row["parent"], f"SP{i}")
            self.assertEqual(set(row["checks"]), {"SP1", f"SP{i}"})
            revision = calls[f"{i}/revise/SP{i+1}"]
            payload = json.loads(revision["messages"][1]["content"])
            self.assertEqual(payload["prompt"], result["prompts"][row["parent"]])
            self.assertEqual(payload["passage"], passages[i-1])
            previous = result["rounds"][i-2]["answers"][row["parent"]] if i > 1 else (
                result["initial"]["answers"]["warm"])
            self.assertEqual(payload["answer"], previous)
            for hidden in passages[i:]:
                self.assertNotIn(hidden, revision["messages"][1]["content"])
        for label, body in calls.items():
            if not label.startswith("5/"):
                self.assertNotIn(passages[5], body["messages"][1]["content"])

    def test_order_bias_keeps_original(self):
        result, calls = simulate(lambda a, b: (5, 1))
        self.assertEqual(len(calls), 30)
        self.assertEqual(result["initial"]["vote"]["winner"], "inconclusive")
        self.assertEqual(result["survivor"], "SP1")
        self.assertTrue(all(r["parent"] == "SP1" for r in result["rounds"]))
        self.assertEqual(set(result["prompts"]), {"cold", "warm", "brief", "SP1", "SP2",
                                                  "SP3", "SP4", "SP5"})

    def test_invalid_claim_never_promoted(self):
        result, calls = simulate(newer, invalid={"SP2"})
        first, second = result["rounds"][:2]
        check = first["checks"]["SP1"]
        self.assertEqual(check["winner"], "SP2")
        self.assertEqual(check["violations"]["SP2"], ["quote absent"])
        self.assertEqual(second["parent"], "SP1")
        revision = json.loads(calls["2/revise/SP3"]["messages"][1]["content"])
        self.assertEqual(revision["answer"], first["answers"]["SP1"])

    def test_winning_over_parent_alone_is_insufficient(self):
        def prefer(a, b):
            if {a, b} == {"SP1", "SP3"}:
                return 3, 3
            return newer(a, b)

        result, _ = simulate(prefer)
        row = result["rounds"][1]
        self.assertEqual(row["checks"]["SP2"]["winner"], "SP3")
        self.assertEqual(row["selected"], "SP2")

    def test_diagnose_the_prompt_that_advances(self):
        for prefer in (newer, lambda a, b: (5, 1)):
            for mode in (study.MODE, study.TWEAK_MODE):
                result, calls = simulate(prefer, mode=study.GUIDED[mode])
                start = result["initial"]["start"]
                expected = [g[start] for g in result["initial"]["vote"]["grades"]]
                for i, row in enumerate(result["rounds"], 1):
                    parent, child = row["parent"], row["child"]
                    diag = calls[f"{i}/diagnose/{parent}"]
                    self.assertEqual(diag["format"], study.DIAGNOSIS)
                    data = json.loads(diag["messages"][1]["content"])
                    self.assertEqual(data["system_prompt"], result["prompts"][parent])
                    self.assertEqual(data["input"], study.passages()[i-1])
                    self.assertEqual(data["output"]["reading"], parent if i > 1 else start)
                    self.assertEqual(data["grades"], expected)
                    self.assertEqual(row["grades"], expected)
                    revise = calls[f"{i}/revise/{child}"]
                    payload = json.loads(revise["messages"][1]["content"])
                    self.assertEqual(payload["hint"], row["hint"])
                    self.assertNotIn("grades", payload)
                    self.assertNotIn(study.passages()[i], json.dumps([data, payload], ensure_ascii=False))
                    selected = row["next_parent"]
                    expected = [g[selected] for check in row["checks"].values()
                                for g in check["grades"] if selected in g]
                self.assertLessEqual(len(calls), 46)
                for label, body in calls.items():
                    if "/worker/" in label or "/A=" in label:
                        self.assertNotIn("Request one supporting phrase.", json.dumps(body))

    def test_guided_chain_diagnoses_a_rejected_child(self):
        result, calls = simulate(lambda a, b: (3, 3), mode=study.GUIDED[study.CHAIN])
        first = result["rounds"][0]
        self.assertEqual(first["selected"], "SP1")
        self.assertEqual(first["next_parent"], "SP2")
        body = calls["2/diagnose/SP2"]
        data = json.loads(body["messages"][1]["content"])
        self.assertEqual(data["output"], first["answers"]["SP2"])
        self.assertEqual(data["grades"], [g["SP2"] for g in first["checks"]["SP1"]["grades"]])

    def test_explanation_tracks_the_current_parent_without_grades(self):
        for mode in (study.MODE, study.TWEAK_MODE, study.CHAIN):
            for prefer in (newer, lambda a, b: (3, 3)):
                result, calls = simulate(prefer, mode=study.EXPLAINED[mode])
                self.assertLessEqual(len(calls), 50)
                for i, row in enumerate(result["rounds"], 1):
                    parent = row["parent"]
                    explain = calls[f"{i}/explain/{parent}"]
                    self.assertEqual(explain["format"], study.EXPLANATION)
                    data = json.loads(explain["messages"][1]["content"])
                    diagnosis = calls[f"{i}/diagnose/{parent}"]
                    rated = json.loads(diagnosis["messages"][1]["content"])
                    self.assertEqual(data, {k: rated[k] for k in ("system_prompt", "input", "output")})
                    writer = calls[f"{i}/revise/{row['child']}"]
                    self.assertEqual(json.loads(writer["messages"][1]["content"])["hint"], row["hint"])
                    self.assertEqual(row["hint"]["what_is_going_on"], f"Observed behavior of {parent}.")
                for label, body in calls.items():
                    if "/revise/" not in label:
                        self.assertNotIn("Observed behavior of", json.dumps(body))

    def test_critic_tracks_the_prompt_that_advances(self):
        for base in (study.MODE, study.TWEAK_MODE, study.CHAIN):
            for view in study.CRITIC_FIELDS:
                variant = f"{study.EXPLAINED[base]}:critic:{view}"
                result, calls = simulate(newer, mode=variant)
                self.assertLessEqual(len(calls), 54)
                for i, row in enumerate(result["rounds"], 1):
                    parent = row["parent"]
                    body = calls[f"{i}/critic/{parent}"]
                    data = json.loads(body["messages"][1]["content"])
                    self.assertEqual(data["system_prompt"], result["prompts"][parent])
                    self.assertEqual(row["critic_mode"], view)
                    writer = calls[f"{i}/revise/{row['child']}"]
                    payload = json.loads(writer["messages"][1]["content"])
                    self.assertEqual(payload["hint"], row["hint"])
                    self.assertEqual(row["hint"]["criticism"], f"Blunt objection for {parent}.")
                    if "input" in data:
                        self.assertEqual(data["input"], payload["passage"])
                    if "output" in data:
                        self.assertEqual(data["output"], payload["answer"])
                    if "hypothesis" in data:
                        self.assertEqual(data["hypothesis"], row["hint"]["hypothesis"])
                    if "grades" in data:
                        self.assertEqual(data["grades"], row["grades"])
                for label, body in calls.items():
                    if "/revise/" not in label:
                        self.assertNotIn("Blunt objection for", json.dumps(body))

    def test_revision_contract(self):
        review = dict(reasoning="Clarify the evidence rule.", new_system_prompt="Use evidence.")
        for rating in range(1, 6):
            valid = dict(review, confidence=rating)
            self.assertEqual(study.decode(json.dumps(valid), study.REVISION), valid)
        invalid = [review, dict(valid, extra=True), dict(valid, reasoning=" "),
                   dict(valid, new_system_prompt=1), dict(valid, new_system_prompt="")]
        for value in (True, False, "4", 2.0, None, 0, 6):
            invalid.append(dict(review, confidence=value))
        for obj in invalid:
            with self.subTest(obj=obj), self.assertRaises(ValueError):
                study.decode(json.dumps(obj), study.REVISION)

    def test_confidence_is_private_to_revision(self):
        result, calls = simulate(newer)
        for i, row in enumerate(result["rounds"], 1):
            child = row["child"]
            self.assertEqual(row["revision"]["confidence"], 1)
            self.assertEqual(row["selected"], child)
            request = calls[f"{i}/revise/{child}"]
            self.assertEqual(request["format"], study.REVISION)
            self.assertEqual(request["messages"][0]["content"], study.REVISE)
            worker = calls[f"{i}/worker/{child}"]
            self.assertEqual(worker["messages"][0]["content"], row["revision"]["new_system_prompt"])
        for label, body in calls.items():
            if "/revise/" not in label:
                self.assertNotIn("Clarify the evidence rule.", json.dumps(body))

    def test_tiny_edit(self):
        original = "one two three four five"
        for candidate in ("one two four five", "one two new three four five", "one x y z five"):
            self.assertTrue(study.tiny_edit(original, candidate))
        for candidate in (original, original + " ", "one a b c d", "x two three four z"):
            self.assertFalse(study.tiny_edit(original, candidate))

    def test_tweak_requires_a_small_change_even_when_it_wins(self):
        small, calls = simulate(newer, mode=study.TWEAK_MODE)
        self.assertEqual(calls["1/revise/SP2"]["messages"][0]["content"], study.TWEAK)
        self.assertEqual(small["survivor"], "SP5")
        large, _ = simulate(newer, mode=study.TWEAK_MODE, prompt_prefix="An entirely different prompt")
        self.assertEqual(large["survivor"], "SP1")

    def test_limits_and_types(self):
        answer = dict(quote="two words", reading="word " * 117, alternative="Other")
        self.assertEqual(study.violations("two words", answer), ["answer length"])
        with self.assertRaises(ValueError):
            study.decode('{"quote":false}', study.ANALYSIS)
        with self.assertRaises(ValueError):
            study.decode('{"quote":"a b","reading":"x","alternative":" "}', study.ANALYSIS)

    def test_blind_swap(self):
        _, calls = simulate(newer)
        for label, body in calls.items():
            if "/A=" not in label:
                continue
            pair = json.loads(body["messages"][1]["content"])
            self.assertEqual(set(pair), {"passage", "A", "B"})
            for side in "AB":
                self.assertEqual(set(pair[side]), {"reading", "quote", "alternative"})
            prefix = label.split("/A=")[0]
            reverse = calls[f"{prefix}/A={pair['B']['reading']}"]
            self.assertEqual(json.loads(reverse["messages"][1]["content"]),
                             dict(pair, A=pair["B"], B=pair["A"]))

    def test_frozen_chain(self):
        with patch.object(study.ab, "ollama", side_effect=AssertionError("unexpected network")):
            pilot = study.replay(study.FIXTURES / "interpret_pilot.json")
            chain = study.replay(study.FIXTURES / "interpret_chain.json", chain=True)
        self.assertEqual(pilot["survivor"], "SP1")
        self.assertIsNone(chain["survivor"])
        self.assertEqual(chain["finalist"], "SP5")
        self.assertEqual(chain["initial"], pilot["initial"])
        self.assertEqual(chain["rounds"][0]["revision"], pilot["rounds"][0]["revision"])
        for i, row in enumerate(chain["rounds"], 1):
            self.assertEqual(row["parent"], f"SP{i}")
            self.assertEqual(row["answers"]["SP1"], pilot["rounds"][i-1]["answers"]["SP1"])
        self.assertNotEqual(pilot["prompts"]["SP3"], chain["prompts"]["SP3"])

    def test_cache_uses_request_and_label(self):
        path = study.FIXTURES / "interpret_pilot.json"
        lookup, prompts = study.with_frozen_calls(lambda *_: "fresh", path)
        body = study.ab.request(study.WRITE, study.TASK, 0.1, 1999)
        self.assertEqual(lookup("0/write/cold", body), "fresh")
        body = study.ab.request(prompts["cold"], study.passages()[0], 0.0, 2000, study.ANALYSIS)
        self.assertNotEqual(lookup("0/worker/cold", body), "fresh")
        self.assertEqual(lookup("another-label", body), "fresh")
        body["options"]["seed"] += 1
        self.assertEqual(lookup("0/worker/cold", body), "fresh")

    def test_changed_frozen_prompt_invalidates_replay(self):
        tape = json.loads((study.FIXTURES / "interpret_pilot.json").read_text())
        tape["calls"][0]["response"] += " changed"
        with self.assertRaisesRegex(ValueError, "changed request"):
            study.replay_pilot(tape)

    def test_independent_judges(self):
        with patch.object(other.judges, "ask_model", side_effect=AssertionError("unexpected network")):
            votes = other.replay(study.FIXTURES / "interpret_decisions.jsonl")
        self.assertEqual(len(votes), 4)
        for (case, model, keyed), result in votes.items():
            self.assertFalse(keyed)
            self.assertIn(case, ("revision", "holdout"))
            self.assertIn(model, other.judges.MODELS)
            self.assertEqual(len(result["grades"]), 2)

    def test_followup_and_inspection_page(self):
        from benchmarks.prompt_lab import prompt_interpret_followup as followup
        from benchmarks.prompt_lab import prompt_interpret_view as view

        with patch.object(study.ab, "ollama", side_effect=AssertionError("unexpected network")), \
                patch.object(other.judges, "ask_model", side_effect=AssertionError("unexpected network")):
            probe = followup.replay(study.FIXTURES / "interpret_followup.json")
            html = view.render()
        self.assertEqual(probe["name"], "SP4")
        self.assertEqual(set(probe["answers"]), {"SP1", "SP4"})
        self.assertEqual(html.count("<section "), 6)
        self.assertNotIn("<script", html)
        self.assertIn("Exploratory follow-up", html)
        self.assertIn("Diagnostic chain", html)
