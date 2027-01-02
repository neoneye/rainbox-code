"""Generate no model calls. Exercise the real sandbox when it is installed."""
import shutil
import signal
import threading

import pytest

from benchmarks import python_substitution as task
from benchmarks.python_substitution import CASES
from benchmarks.unified_diff import CASES as CHECKLIST_CASES, SOURCE
from tools.python_sandbox import sandbox

requires_sandbox = pytest.mark.skipif(
    not shutil.which("node") or not sandbox.PYODIDE_DIR.is_dir(), reason="needs Node and Pyodide")


def test_prompt_numbers_every_line_and_exposes_only_the_edit_request():
    for case in CASES:
        system, user = task.messages(case)
        assert [system["role"], user["role"]] == ["system", "user"]
        for helper in ("replace_line", "replace_range", "line(n).replace", "delete_line",
                       "swap_line", "insert", "append"):
            assert helper + "(" in system["content"]
        assert "prepend(" not in system["content"]
        assert case.instruction in user["content"]
        assert user["content"].endswith(task.numbered(case))
        assert case.expected not in user["content"]
        assert task.numbered(case).splitlines() == [
            f"{n}:{line}" for n, line in enumerate(case.source.splitlines(), 1)]


def test_case_order_and_exact_edits():
    assert [c.name for c in CASES] == [
        "prepend_text", "prepend_newline", "append_text", "append_newline",
        "replace_one", "replace_two", "replace_three", "append_task", "remove_task", "check_task"]
    assert CASES[0].source == CHECKLIST_CASES[0].source
    assert CASES[0].expected == CHECKLIST_CASES[0].expected
    assert CASES[1].source == CASES[3].source
    assert CASES[1].expected == "\ncomment\n\n\n\n"
    assert CASES[4:7] == CHECKLIST_CASES[2:]
    assert CASES[2].source == CASES[3].source
    assert CASES[2].expected == "comment\n\n\n\nbottom\n"
    assert CASES[3].expected == "comment\n\n\n\n\n"
    assert CASES[7].source == CASES[8].source == CASES[9].source
    assert CASES[7].expected.endswith("- [ ] move furniture\n\n## status\nok\n")
    assert "buy shoelaces" not in CASES[8].expected
    assert "- [x] buy shoelaces\n" in CASES[9].expected
    assert task.numbered(CASES[3]) == "1:comment\n2:\n3:\n4:\n"


@requires_sandbox
@pytest.mark.parametrize("case,program", [
    (CASES[0], 'insert(1, "Morning shift")'),
    (CASES[1], '```python\ninsert(1, "")\n```'),
    (CASES[2], 'append("bottom")'),
    (CASES[3], r'append("\n")'),
    (CASES[4], 'replace_line(12, "DONE Label the boxes")'),
    (CASES[5], 'line(4).replace("TODO", "DONE")\nline(20).replace("TODO", "DONE")'),
    (CASES[6], 'for n in [4, 12, 20]:\n    line(n).replace("TODO", "DONE")'),
    (CASES[7], 'insert(7, "- [ ] move furniture")'),
    (CASES[8], 'delete_line(4)'),
    (CASES[9], 'line(4).replace("[ ]", "[x]")'),
], ids=[c.name for c in CASES])
def test_correct_edit_in_pyodide(case, program):
    result = task.score(case, program)
    assert result["valid"] and result["correct"], result
    assert result["actual"] == case.expected
    assert result["sandbox_seconds"] > 0


@requires_sandbox
def test_current_numbers_inclusive_ranges_multiline_swap_and_delete():
    result = task.score(CASES[0], r'''
replace_range(2, 5, "second\nthird")
swap_line(1, 3)
delete_line(2)
insert(1, "first\n")
append("last")
''')
    assert result["valid"] and not result["correct"]
    assert "Line 1" in result["reason"]
    assert result["actual"].splitlines() == [
        "first", "third", "Workshop checklist", *SOURCE.splitlines()[5:], "last"]


@requires_sandbox
def test_insert_shifts_lines_and_accepts_the_position_after_the_last_line():
    result = task.score(CASES[2], r'''
insert(2, "one\n  two")
replace_line(4, "three")
insert(7, "last")
''')
    assert result["actual"] == "comment\none\n  two\nthree\n\n\nlast\n"


@requires_sandbox
def test_printing_the_expected_answer_does_not_edit_the_file():
    result = task.score(CASES[0], f"print({CASES[0].expected!r})")
    assert result["valid"] and not result["correct"] and result["actual"] == SOURCE


@requires_sandbox
@pytest.mark.parametrize("program,reason", [
    ("delete_line(0)", "IndexError"),
    ("swap_line(1, 24)", "IndexError"),
    ('replace_range(8, 3, "bad")', "ValueError"),
    ("insert(", "SyntaxError"),
    ('insert(0, "x")', "IndexError"),
    ('insert(25, "x")', "IndexError"),
    ('prepend("x")', "NameError"),
])
def test_runtime_and_program_errors(program, reason):
    result = task.score(CASES[0], program)
    assert not result["valid"] and not result["correct"]
    assert reason in result["reason"] and "Line 1" in result["reason"]


def test_unavailable_sandbox_is_an_infrastructure_error(monkeypatch):
    def missing(*args, **kwargs):
        raise sandbox.SandboxUnavailable("missing runtime")

    monkeypatch.setattr(sandbox, "run_python", missing)
    assert task.score(CASES[1], 'append("x")') == {"error": "missing runtime"}


@requires_sandbox
def test_cancellation_reaps_the_sandbox():
    cancel = threading.Event()
    cancel.set()
    result = sandbox.run_python("while True: pass", cancel=cancel, wall_seconds=5)
    assert not result.ok and result.error == "killed: cancelled"


def test_worker_cancel_restores_signal_handler(monkeypatch):
    previous = signal.getsignal(signal.SIGTERM)

    def stop(job, *, cancel):
        signal.raise_signal(signal.SIGTERM)
        assert cancel.is_set()
        return sandbox.SandboxResult(False, error="cancelled")

    monkeypatch.setattr(sandbox, "run_python", stop)
    with pytest.raises(SystemExit):
        task.score(CASES[0], 'insert(1, "x")')
    assert signal.getsignal(signal.SIGTERM) == previous


@requires_sandbox
@pytest.mark.parametrize("case,program", [
    (CASES[1], 'append("")'),
    (CASES[1], 'replace_line(1, "")'),
    (CASES[3], "pass"),
    (CASES[2], 'replace_line(4, "bottom")'),
    (CASES[7], 'append("- [ ] move furniture")'),
    (CASES[7], 'replace_line(7, "- [ ] move furniture")'),
])
def test_blank_lines_and_section_boundaries_matter(case, program):
    result = task.score(case, program)
    assert result["valid"] and not result["correct"]
