"""Offline checks for the unified diff benchmark."""
from difflib import unified_diff
import json

import pytest

from benchmarks import unified_diff as bench


HEADER = "--- a/checklist.txt\n+++ b/checklist.txt\n"
EDIT = "@@ -4 +4 @@\n-TODO Wash the jars\n+DONE Wash the jars\n"


def patch(expected, context=3):
    return "".join(unified_diff(bench.SOURCE.splitlines(True), expected.splitlines(True),
                                "a/checklist.txt", "b/checklist.txt", n=context))


def test_fixture():
    prefix, append, one, two, three = bench.CASES
    assert prefix.expected.splitlines()[1:] == bench.SOURCE.splitlines()
    assert append.expected.splitlines()[:-1] == bench.SOURCE.splitlines()
    for case, targets in [(one, [12]), (two, [4, 20]), (three, [4, 12, 20])]:
        rows = bench.SOURCE.splitlines()
        for line in targets:
            assert rows[line - 1].startswith("TODO ")
            rows[line - 1] = "DONE " + rows[line - 1][5:]
        assert case.expected == "\n".join(rows) + "\n"


@pytest.mark.parametrize("case", bench.CASES, ids=lambda c: c.name)
@pytest.mark.parametrize("context", [0, 1, 2, 3, 4, 8, 30])
def test_correct_variants(case, context):
    diff = patch(case.expected, context)
    assert bench.apply_diff(diff) == case.expected
    result = bench.score(case, diff.removesuffix("\n"))
    assert result["valid"] and result["correct"]
    if context:
        assert result["git_check"]


def test_different_context_per_hunk_and_an_optional_section_heading():
    case = bench.CASES[-1]
    # The same three edits can also be expressed as a single whole-file hunk.
    reply = (HEADER + EDIT +
             "@@ -11,2 +11,2 @@ section two\n Collect the scraps\n"
             "-TODO Label the boxes\n+DONE Label the boxes\n"
             "@@ -20,3 +20,3 @@\n-TODO Lock the cabinet\n+DONE Lock the cabinet\n"
             " Turn off the lights\n Close the door\n")
    assert reply != patch(case.expected)
    assert bench.apply_diff(reply) == bench.apply_diff(patch(case.expected, 30)) == case.expected
    assert bench.score(case, reply)["correct"]


@pytest.mark.parametrize("headers", [
    "--- checklist.txt\n+++ checklist.txt\n",
    "--- checklist.txt\t1999-01-01 11:00:00\n+++ checklist.txt\t1999-01-01 11:01:00\n",
    "diff --git a/checklist.txt b/checklist.txt\nindex abc1234..def5678 100644\n" + HEADER,
])
def test_unified_header_variants(headers):
    case = bench.CASES[2]
    reply = patch(case.expected, 1).replace(HEADER, headers).replace("\n", "\r\n")
    assert bench.apply_diff(reply) == case.expected


def test_partial_and_extra_edits_are_valid_but_wrong():
    one, two, three = bench.CASES[2:]
    for wrong in (one, three):
        result = bench.score(two, patch(wrong.expected))
        assert result["valid"] and result["git_check"]
        assert not result["correct"]
        assert result["actual"] == wrong.expected and "Line " in result["reason"]


def test_git_can_relocate_a_hunk_with_wrong_line_numbers():
    append = bench.CASES[1]
    diff = patch(append.expected).replace("-21,3 +21,4", "-23,3 +23,4")
    result = bench.score(append, diff)
    assert result["git_check"]
    assert not result["valid"] and not result["correct"]


def test_new_coordinates_account_for_previous_insertions():
    expected = "Extra line\n" + bench.CASES[1].expected
    diff = patch(expected)
    assert bench.apply_diff(diff) == expected
    with pytest.raises(ValueError):
        bench.apply_diff(diff.replace("+22,4", "+21,4"))


@pytest.mark.parametrize("reply", [
    "", HEADER, bench.SOURCE, "Here is the diff\n" + HEADER + EDIT,
    HEADER + EDIT + "```", HEADER.replace("b/checklist", "b/else") + EDIT,
    HEADER + EDIT + HEADER + EDIT, HEADER + EDIT + EDIT,
    "diff --git a/other.txt b/other.txt\n" + HEADER + EDIT,
    "diff --git a/checklist.txt b/checklist.txt\nindex incomplete\n" + HEADER + EDIT,
    "--- ../checklist.txt\n+++ ../checklist.txt\n" + EDIT,
    HEADER + EDIT.replace("-4 ", "-4,2 "), HEADER + EDIT.replace("+4 ", "+4,2 "),
    HEADER + EDIT.replace("TODO", "typo"), HEADER + EDIT.replace("-4 +4", "-44 +44"),
    HEADER + "@@ -4 +4 @@\n TODO Wash the jars\n",
])
def test_rejects_malformed_or_inapplicable_output(reply):
    with pytest.raises(ValueError):
        bench.apply_diff(reply)


def test_run_records_errors_separately_and_compares_models_on_same_inputs(monkeypatch, tmp_path):
    models = ["model-a", "model-b"]
    replies = iter([TimeoutError("timeout"), "bad patch", patch(bench.CASES[0].expected),
                    patch(bench.CASES[1].expected)])

    def fake(path, body=None):
        if path == "tags":
            return {"models": [{"name": m, "digest": m} for m in models]}
        reply = next(replies)
        if isinstance(reply, Exception):
            raise reply
        return {"message": {"content": reply}}

    monkeypatch.setattr(bench, "ollama", fake)
    out = tmp_path / "run.jsonl"
    bench.run(models, bench.CASES[:2], 1, out)
    a, b, c, d = map(json.loads, out.read_text().splitlines())
    assert a["error"] and "valid" not in a
    assert not b["valid"] and "error" not in b
    assert c["correct"] and d["correct"]
    assert a["request"]["messages"] == c["request"]["messages"]
    assert b["request"]["messages"] == d["request"]["messages"]
    assert c["reply"] == patch(c["expected"])


def test_refuse_remote_model_before_any_calls(monkeypatch, tmp_path):
    def tags(path):
        assert path == "tags"
        return {"models": [{"name": "alias", "digest": "abc", "remote_model": "remote"}]}

    monkeypatch.setattr(bench, "ollama", tags)
    with pytest.raises(ValueError):
        bench.run(["alias"], bench.CASES, 1, tmp_path / "run.jsonl")
