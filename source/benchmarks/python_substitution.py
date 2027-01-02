"""Score generated editing programs inside the ReAct Python sandbox."""
from dataclasses import replace
import json
import re
import signal
import threading

from benchmarks.unified_diff import CASES as CHECKLIST_CASES, Case, check_edit
from tools.python_sandbox import sandbox

SPEC_SET = "python_substitution"
_checklist = {case.name: case for case in CHECKLIST_CASES}

COMMENT_FOLLOWED_BY_EMPTY_LINES = "comment\n\n\n\n"
TODO_LIST = """## todo list

- [ ] fix water pipe
- [ ] buy shoelaces
- [ ] close support ticket
- [ ] check insurance rules

## status
ok
"""

CASES = (
    replace(_checklist["prefix"], name="prepend_text"),
    Case("prepend_newline", "easy", "Insert one blank line at the beginning of the file.",
         "\n" + COMMENT_FOLLOWED_BY_EMPTY_LINES, source=COMMENT_FOLLOWED_BY_EMPTY_LINES),
    Case("append_text", "easy", "Append row that says 'bottom'",
         COMMENT_FOLLOWED_BY_EMPTY_LINES + "bottom\n", source=COMMENT_FOLLOWED_BY_EMPTY_LINES),
    Case("append_newline", "easy", "Append a newline to the file",
         COMMENT_FOLLOWED_BY_EMPTY_LINES + "\n", source=COMMENT_FOLLOWED_BY_EMPTY_LINES),
    _checklist["replace_one"],
    _checklist["replace_two"],
    _checklist["replace_three"],
    Case("append_task", "medium", "The 'todo list' section has a list of tasks. "
         "At the bottom of that list, append this task: '- [ ] move furniture'",
         TODO_LIST.replace("\n\n## status", "\n- [ ] move furniture\n\n## status"), source=TODO_LIST),
    Case("remove_task", "easy", "Remove 'buy shoelaces'",
         TODO_LIST.replace("- [ ] buy shoelaces\n", ""), source=TODO_LIST),
    Case("check_task", "easy", "Place an 'x' in the 'buy shoelaces' task",
         TODO_LIST.replace("[ ] buy shoelaces", "[x] buy shoelaces"), source=TODO_LIST),
)

SYSTEM = r"""Return only a short Python program that edits checklist.txt using these built-in helpers.
The number and colon before each line are labels. Do not copy them into the text.
Calls run in order. Line numbers start at 1 and refer to the current file.
- replace_line(n, text) replaces one whole line.
- replace_range(first, last, text) replaces both endpoints and all lines between.
- line(n).replace(old, new) changes all literal matches on that line in place. Use quoted strings.
- delete_line(n) removes one line.
- swap_line(a, b) exchanges two lines.
- insert(n, text) inserts lines before line n, shifting it down. Use insert(1, text) to prepend to the file.
- append(text) adds lines after the last line.
Use Python strings for text. Separate multiple lines with \n. Newlines at the ends of lines are automatic.
Change only what was requested. Do not define the helpers, print the file, use Markdown or explain."""


def numbered(case: Case) -> str:
    return "".join(f"{n}:{line}" for n, line in enumerate(case.source.splitlines(True), 1))


def messages(case: Case) -> list[dict]:
    return [dict(role="system", content=SYSTEM),
            dict(role="user", content=f"{case.instruction}\n\nNumbered checklist.txt\n{numbered(case)}")]


# This whole harness, including compilation of the model's reply, runs in Pyodide.
# Keep the expected answer outside the job and ignore anything the model prints.
_HARNESS = r'''
import contextlib
import json

def edit(source, program):
    rows = source.splitlines()

    def index(n, *, inserting=False):
        limit = len(rows) + 1 if inserting else len(rows)
        if type(n) is not int or not 1 <= n <= limit:
            raise IndexError(f"line {n!r} outside 1..{limit}")
        return n - 1

    def lines(text):
        if not isinstance(text, str):
            raise TypeError("expected a string")
        return text.removesuffix("\n").split("\n")

    def replace_range(first, last, text):
        start, end = index(first), index(last)
        if end < start:
            raise ValueError("range ends before it starts")
        rows[start:end + 1] = lines(text)

    def replace_line(n, text):
        replace_range(n, n, text)

    def delete_line(n):
        del rows[index(n)]

    def swap_line(a, b):
        i, j = index(a), index(b)
        rows[i], rows[j] = rows[j], rows[i]

    def insert(n, text):
        pos = index(n, inserting=True)
        rows[pos:pos] = lines(text)

    def append(text):
        rows.extend(lines(text))

    class line:
        def __init__(self, n):
            self.n = n
            index(n)

        def replace(self, old, new):
            updated = rows[index(self.n)].replace(old, new)
            replace_line(self.n, updated)
            return updated

    helpers = dict(replace_line=replace_line, replace_range=replace_range, line=line,
                   delete_line=delete_line, swap_line=swap_line, insert=insert, append=append)
    with contextlib.redirect_stdout(None):
        exec(compile(program, "<model>", "exec"), helpers)
    return "".join(row + "\n" for row in rows)
'''


def score(case: Case, reply: str) -> dict:
    # Accept a single code fence as well as bare Python, without extracting fragments.
    block = re.fullmatch(r"```(?:python3?|py)?[ \t]*\r?\n(.*?)\r?\n```", reply.strip(), re.I | re.S)
    code = block.group(1) if block else reply
    if not code.strip():
        return dict(valid=False, correct=False, reason="Empty program")
    job = _HARNESS + f"\nprint(json.dumps(edit({case.source!r}, {code!r})))\n"
    cancel = threading.Event()
    previous = signal.signal(signal.SIGTERM, lambda *_: cancel.set())
    try:
        result = sandbox.run_python(job, cancel=cancel)
    except (sandbox.SandboxUnavailable, OSError) as exc:
        return dict(error=str(exc))
    finally:
        signal.signal(signal.SIGTERM, previous)
        if cancel.is_set():
            raise SystemExit
    timing = dict(sandbox_seconds=round(result.duration_seconds, 3))
    if not result.ok:
        error = result.error or "Sandbox returned no result"
        if error.startswith(("sandbox crashed", "sandbox harness failed")):
            return dict(error=error, **timing)
        # Keep the error and the model's line number, omitting harness frames.
        location = re.search(r'File "<model>", line (\d+)', error)
        reason = error.splitlines()[-1]
        if location:
            reason = f"Line {location[1]} · {reason}"
        return dict(valid=False, correct=False, reason=reason, **timing)
    try:
        actual = json.loads(result.stdout)
    except (ValueError, RecursionError):
        actual = None
    if not isinstance(actual, str):
        return dict(valid=False, correct=False, reason="Missing or oversized edited file", **timing)
    return dict(**check_edit(case, actual), **timing)
