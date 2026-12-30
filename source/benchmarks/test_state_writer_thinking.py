"""Offline checks for the matched Gemma writer comparison."""
import json
import unittest
from unittest.mock import patch

from benchmarks import state_writer_probes as probes
from benchmarks.state_writer_thinking import edits, explained_request


class ThinkingTests(unittest.TestCase):
    def test_matched_input_and_field_order(self):
        for case in probes.EXAMPLES:
            base = probes.body(*probes.writer_request(case))
            thinking = probes.body(*probes.writer_request(case), think=True)
            explained = probes.body(*explained_request(case))
            self.assertTrue(thinking["think"])
            self.assertEqual(thinking["options"].pop("num_predict"), 2048)
            thinking["options"]["num_predict"] = 512
            thinking["think"] = False
            self.assertEqual(base, thinking)
            self.assertFalse(explained["think"])
            self.assertEqual(base["options"], explained["options"])
            self.assertEqual(base["messages"][1:], explained["messages"][1:])
            fields = ["reasoning_scope", "reasoning_effect", "disposition", "changes"]
            self.assertEqual(list(explained["format"]["properties"]), fields)
            self.assertEqual(explained["format"]["required"], fields)

    def test_observations_are_never_edits(self):
        raw = dict(reasoning_scope="Only for this test.", reasoning_effect="Keep ZIP.",
                   disposition="no_change", changes=[])
        self.assertEqual(edits(raw), {"disposition": "no_change", "changes": []})
        for field in ("reasoning_scope", "reasoning_effect"):
            self.assertIsNone(edits(dict(raw, **{field: " "})))
            self.assertIsNone(edits({k: v for k, v in raw.items() if k != field}))
        self.assertIsNone(edits(dict(raw, unexpected=True)))

    def test_only_final_content_is_recorded(self):
        response = dict(disposition="no_change", changes=[])
        data = dict(prompt_eval_count=199, eval_count=160, done_reason="stop",
                    message=dict(thinking="private marker", content=json.dumps(response)))
        request = probes.body(*probes.writer_request(probes.EXAMPLES[0]), think=True)
        with patch.object(probes, "generate", return_value=data):
            row = probes.run_chat(request)
        self.assertTrue(row["thinking_detected"])
        self.assertNotIn("private marker", json.dumps(row))
        self.assertEqual(row["response"], response)
