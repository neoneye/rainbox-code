"""Can local models write unified diffs? Preview offline or pass --run FILE.jsonl."""
from __future__ import annotations

import argparse
from dataclasses import dataclass
import http.client
import json
from pathlib import Path
import re
import subprocess
from tempfile import TemporaryDirectory
import time

from benchmarks.prompt_lab.prompt_ab import MODEL, ollama


# Hold the file fixed. Seven untouched lines between targets keep even
# three-line context windows separate, while a single large hunk also works.
SOURCE = """Workshop checklist
Open the shutters
Count the brushes
TODO Wash the jars
Sort the pencils
Refill the ink
Stack the paper
Check the lamps
Sweep the floor
Fold the towels
Collect the scraps
TODO Label the boxes
Close the windows
Unplug the fan
Cover the easels
Check the sink
Pack the aprons
Clean the desk
Store the tools
TODO Lock the cabinet
Turn off the lights
Close the door
Return the key
"""

SYSTEM = """Return only a unified diff for checklist.txt, without Markdown or explanation.
Start with these two lines:
--- a/checklist.txt
+++ b/checklist.txt
Use @@ hunk headers with exact line ranges. Prefix each unchanged context line
with one space, removed lines with - and added lines with +. Keep the final newline.
Change only what the user asks for."""


@dataclass(frozen=True)
class Case:
    name: str
    difficulty: str
    instruction: str
    expected: str
    source: str = SOURCE


CASES = (
    Case("prefix", "easy", 'Insert "Morning shift" as a new first line.',
         "Morning shift\n" + SOURCE),
    Case("append", "easy", 'Append "Shift complete" as a new last line.',
         SOURCE + "Shift complete\n"),
    Case("replace_one", "easy", 'Replace TODO with DONE only on the "Label the boxes" line.',
         SOURCE.replace("TODO Label", "DONE Label")),
    Case("replace_two", "medium", 'Replace TODO with DONE on the "Wash the jars" and '
         '"Lock the cabinet" lines only.',
         SOURCE.replace("TODO Wash", "DONE Wash").replace("TODO Lock", "DONE Lock")),
    Case("replace_three", "hard", "Replace all three occurrences of TODO with DONE.",
         SOURCE.replace("TODO", "DONE")),
)

HUNK = re.compile(r"@@ -([0-9]+)(?:,([0-9]+))? \+([0-9]+)(?:,([0-9]+))? @@(?: .*)?")


def _first_hunk(lines: list[str]) -> int:
    """Accept ordinary unified headers or a Git preamble for this file only."""
    i = 0
    if lines[0] == "diff --git a/checklist.txt b/checklist.txt":
        i += 1
        if i < len(lines) and re.fullmatch(r"index [0-9a-fA-F]+\.\.[0-9a-fA-F]+(?: 100[0-7]{3})?", lines[i]):
            i += 1
    # Traditional diff appends timestamps after a tab.
    headers = [line.partition("\t")[0] for line in lines[i:i+2]]
    if headers not in (["--- a/checklist.txt", "+++ b/checklist.txt"],
                       ["--- checklist.txt", "+++ checklist.txt"]):
        raise ValueError("expected the two checklist.txt headers")
    if len(lines) == i + 2:
        raise ValueError("missing hunk")
    return i + 2


def apply_diff(reply: str) -> str:
    """Apply any number of hunks with any amount of matching context, including zero."""
    # Chat responses can omit the line terminator of the last diff record.
    lines = reply.replace("\r\n", "\n").removesuffix("\n").split("\n")
    i = _first_hunk(lines)
    source = SOURCE.splitlines()
    result = []
    cursor = 0
    while i < len(lines):
        match = HUNK.fullmatch(lines[i])
        if not match:
            raise ValueError(f"expected a hunk header at diff line {i + 1}")
        old, old_count, new, new_count = (int(s) if s is not None else 1 for s in match.groups())
        # A zero-length range names the line before the insertion/deletion.
        start = old - int(old_count > 0)
        if not cursor <= start <= len(source):
            raise ValueError("old range overlaps or lies outside the file")
        result.extend(source[cursor:start])
        if new - int(new_count > 0) != len(result):
            raise ValueError("inconsistent new line number")

        i += 1
        before, after = [], []
        changed = False
        while i < len(lines) and not lines[i].startswith("@@"):
            line = lines[i]
            if not line.startswith((" ", "-", "+")):
                raise ValueError(f"invalid line prefix at diff line {i + 1}")
            if line[0] != "+":
                before.append(line[1:])
            if line[0] != "-":
                after.append(line[1:])
            changed |= line[0] != " "
            i += 1
        if not changed:
            raise ValueError("hunk contains no changes")
        if (len(before), len(after)) != (old_count, new_count):
            raise ValueError(f"hunk at line {old} claims {old_count}/{new_count} lines, "
                             f"contains {len(before)}/{len(after)}")
        cursor = start + old_count
        if before != source[start:cursor]:
            raise ValueError(f"source mismatch in hunk starting at line {old}")
        result.extend(after)
    result.extend(source[cursor:])
    return "".join(line + "\n" for line in result)


def git_check(reply: str) -> bool:
    """Independent applicability check. Git can relocate a hunk by its context."""
    with TemporaryDirectory() as directory:
        (Path(directory) / "checklist.txt").write_bytes(SOURCE.encode())
        patch = reply.removesuffix("\n") + "\n"
        check = subprocess.run(["git", "apply", "--check", "-"], cwd=directory,
                               input=patch.encode(), capture_output=True, timeout=5)
        return check.returncode == 0


def score(case: Case, reply: str) -> dict:
    applies = git_check(reply)
    try:
        actual = apply_diff(reply)
    except ValueError as exc:
        return dict(git_check=applies, valid=False, correct=False, reason=str(exc))
    return dict(git_check=applies, **check_edit(case, actual))


def check_edit(case: Case, actual: str) -> dict:
    """Compare the resulting file identically for patches and sandbox programs."""
    result = dict(valid=True, correct=actual == case.expected, actual=actual)
    if not result["correct"]:
        for line, (got, wanted) in enumerate(zip(actual.splitlines(), case.expected.splitlines()), 1):
            if got != wanted:
                result["reason"] = f'Line {line} should be "{wanted}", got "{got}"'
                break
        else:
            result["reason"] = "The resulting file has extra or missing lines"
    return result


def messages(case: Case) -> list[dict]:
    user = f"{case.instruction}\n\nContents of checklist.txt follow verbatim.\n{case.source}"
    return [dict(role="system", content=SYSTEM), dict(role="user", content=user)]


def request(model: str, case: Case, seed: int) -> dict:
    return dict(model=model, stream=False, think=False,
                options=dict(temperature=0.2, seed=seed, num_predict=512),
                messages=messages(case))


def trial(body: dict, case: Case, *, invoke=None) -> dict:
    start = time.monotonic()
    try:
        response = invoke(body) if invoke else ollama("chat", body)
        reply = response["message"]["content"]
        if not isinstance(reply, str):
            raise ValueError("missing text response")
    except (OSError, http.client.HTTPException, RuntimeError, KeyError, TypeError, ValueError) as exc:
        return dict(seconds=round(time.monotonic() - start, 3), error=str(exc))
    return dict(seconds=round(time.monotonic() - start, 3), reply=reply,
                finish=response.get("done_reason"), **score(case, reply))


def local_models() -> dict[str, str]:
    """Installed names and digests, excluding remote aliases."""
    return {m["name"]: m["digest"] for m in ollama("tags")["models"]
            if m.get("digest") and not m.get("remote_host") and not m.get("remote_model")
            and not m["name"].lower().endswith((":cloud", "-cloud"))}


def record(model, digest, case, sample, *, invoke=None):
    body = request(model, case, 1999 + sample)
    return dict(case=case.name, difficulty=case.difficulty, request=body,
                digest=digest, expected=case.expected, **trial(body, case, invoke=invoke))


def run(models, cases, repeats, path):
    installed = local_models()
    for name in models:
        if name not in installed:
            raise ValueError(f"Expected a local Ollama model installed as {name}")

    calls = 0
    with path.open("x", encoding="utf-8") as out:
        for model in models:
            print(model, flush=True)
            valid = correct = applies = errors = 0
            for case in cases:
                for sample in range(repeats):
                    if calls and calls % 10 == 0:
                        print("Cooling down for 60 seconds", flush=True)
                        time.sleep(60)
                    result = record(model, installed[model], case, sample)
                    calls += 1
                    print(json.dumps(result, ensure_ascii=False), file=out, flush=True)
                    if "error" in result:
                        errors += 1
                        verdict = "call error: " + result["error"]
                    elif not result["valid"]:
                        verdict = "invalid: " + result["reason"]
                    else:
                        valid += 1
                        correct += result["correct"]
                        verdict = "correct" if result["correct"] else "valid, wrong edit"
                    if "git_check" in result:
                        applies += result["git_check"]
                        verdict += " | Git " + ("accepted" if result["git_check"] else "rejected")
                    print(f"  {case.difficulty:6} {case.name:13} {result['seconds']:.3f}s  {verdict}",
                          flush=True)
            total = len(cases) * repeats
            print(f"{model}: {valid}/{total} valid diffs, {correct}/{total} requested edits, "
                  f"{applies}/{total} Git accepted, {errors} call errors")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("models", nargs="*", default=[MODEL], help="Installed Ollama names")
    parser.add_argument("--case", choices=[c.name for c in CASES], help="Run just one case")
    parser.add_argument("--repeats", type=int, default=1, help="Samples per case and model")
    parser.add_argument("--run", type=Path, metavar="FILE.jsonl",
                        help="Call local Ollama and record trials in a new file")
    args = parser.parse_args()
    if args.repeats < 1:
        parser.error("--repeats must be positive")
    cases = [c for c in CASES if args.case is None or c.name == args.case]
    if not args.run:
        print(SYSTEM, "\n\n", SOURCE, sep="")
        for case in cases:
            print(case.difficulty, case.name, case.instruction)
        return
    try:
        run(args.models, cases, args.repeats, args.run)
    except (ValueError, OSError, RuntimeError, http.client.HTTPException) as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    main()
