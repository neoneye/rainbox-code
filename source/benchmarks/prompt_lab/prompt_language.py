"""Generate two prompts per language task, compare fresh workers with the direct brief."""
import argparse
import json
from pathlib import Path
import re

from benchmarks.prompt_lab import prompt_ab as ab

TASKS = {
    "punctuation": """Fix the punctuation and capitalization of the English text.
Preserve every word in order. Use standard sentence punctuation. Keep correct text unchanged.
List the specific punctuation or capitalization issues found. Use an empty list for clean text.""",
    "subject": """Copy the complete grammatical subject of the main clause of the English sentence.
Include its determiner and modifiers. Preserve the exact words and case as written.
List the relevant grammatical clues or potential pitfalls in identifying the subject.""",
}
FORMAT = """Give just the answer and up to three short observations about issues considered.
Use either Markdown (answer alone on the first line, then a dash bullet per observation)
or a JSON object with a string "answer" and a list of strings "issues".
For zero observations use the answer line alone or an empty JSON list. No headings or fences."""
WRITER = """Write a concise system prompt from scratch for another model to perform the supplied task.
The worker will see your prompt and a single English input. Choose one of the two allowed output
formats and specify it precisely. Preserve the task requirements. Return only your system prompt,
without examples, commentary or code fences."""

# Freeze the answer keys before collecting any outputs. The two versions of a pair
# differ in a punctuation cue, clause position or grammatical construction.
CASES = {
    "punctuation": {
        "marked": ("did you call?", "Did you call?"),
        "missing": ("did you call", "Did you call?"),
        "clean": ("When the bell rang, we left.", "When the bell rang, we left."),
        "comma": ("when the bell rang we left", "When the bell rang, we left."),
        "direct": ("where is the station", "Where is the station?"),
        "indirect": ("she asked where the station was", "She asked where the station was."),
    },
    "subject": {
        "simple": ("The dog slept near the gate.", "The dog"),
        "fronted": ("Near the gate, the dog slept.", "the dog"),
        "active": ("The young artist painted the blue door.", "The young artist"),
        "passive": ("The blue door was painted by the young artist.", "The blue door"),
        "last": ("The train stopped when the signal changed.", "The train"),
        "first": ("When the signal changed, the train stopped.", "the train"),
    },
}


def parse(text):
    """Normalize only the presentation. Keep the answer's case, punctuation and words."""
    text = text.strip()
    if not text:
        raise ValueError("empty response")
    if text.startswith("{"):
        data = json.loads(text)
        if not isinstance(data, dict) or set(data) != {"answer", "issues"}:
            raise ValueError("expected answer and issues")
        answer, issues = data["answer"], data["issues"]
        fmt = "json"
    else:
        answer, *lines = text.splitlines()
        if answer.startswith(("```", "#", "[", "- ")):
            raise ValueError("unexpected markup")
        issues = []
        for line in lines:
            if not line.strip():
                continue
            if not line.startswith("- "):
                raise ValueError("expected a dash bullet")
            issues.append(line[2:].strip())
        fmt = "markdown"
    if not isinstance(answer, str) or not answer.strip() or len(answer.splitlines()) != 1:
        raise ValueError("expected a single answer line")
    if (not isinstance(issues, list) or len(issues) > 3
            or not all(isinstance(item, str) and item.strip() for item in issues)):
        raise ValueError("expected up to three observations")
    return dict(format=fmt, answer=answer, issues=issues)


def score(task, source, expected, raw):
    try:
        result = parse(raw)
    except ValueError as exc:
        failure = dict(error=str(exc), correct=False)
        # Keep the strict failure. Expose a separately labeled view for content review.
        fenced = re.fullmatch(r"```json\s*(\{.*\})\s*```", raw.strip(), re.DOTALL)
        if fenced:
            try:
                failure["inside_fence"] = parse(fenced.group(1))
            except ValueError:
                pass
        return failure
    answer = result["answer"]
    result["correct"] = answer == expected
    # Structural check only. Accuracy of each observation requires separate review.
    needs_issues = task != "punctuation" or source != expected
    result["issue_count_ok"] = bool(result["issues"]) == needs_issues
    if task == "punctuation":
        def words(text):
            return re.findall(r"\w+", text.casefold())
        result["preserved"] = words(source) == words(answer)
    else:
        result["verbatim"] = answer in source
    return result


def experiment(call, mode):
    if mode != "language":
        raise ValueError("Expected language recording")
    results = {}
    for task, brief in TASKS.items():
        direct = brief + "\n" + FORMAT
        prompts = {"direct": direct}
        for name, temperature in ab.TEMPERATURES.items():
            prompt = call(f"{task}/{name}", ab.request(WRITER, direct, temperature, 1999))
            if not prompt.strip() or len(prompt) > 4000:
                raise ValueError("invalid prompt")
            prompts[name] = prompt
        cases = {}
        for case, (source, expected) in CASES[task].items():
            rows = {}
            for name, system in prompts.items():
                raw = call(f"{task}/{case}/{name}", ab.request(system, source, 0.0, 2000))
                rows[name] = score(task, source, expected, raw)
            cases[case] = rows
        results[task] = dict(prompts=prompts, cases=cases)
    return results


def structured(call, mode):
    """Freeze the JSON prompt from the first run. Change only the worker's decoding."""
    if mode != "language-json":
        raise ValueError("Expected language-json recording")
    frozen = replay(Path(__file__).with_name("fixtures") / "prompt_language.json")
    system = frozen["subject"]["prompts"]["SP2"]
    schema = ab.fields({"answer": dict(type="string"),
                        "issues": dict(type="array", maxItems=3, items=dict(type="string"))})
    results = {}
    for case, (source, expected) in CASES["subject"].items():
        raw = call(f"subject/{case}/SP2", ab.request(system, source, 0.0, 2000, schema))
        results[case] = score("subject", source, expected, raw)
    return results


def totals(results):
    """Use every attempted case as the denominator, even when parsing failed."""
    summary = {}
    for task, result in results.items():
        summary[task] = {}
        for arm in result["prompts"]:
            rows = [case[arm] for case in result["cases"].values()]
            summary[task][arm] = dict(
                attempts=len(rows), correct=sum(row["correct"] for row in rows),
                invalid=sum("error" in row for row in rows),
                markdown=sum(row.get("format") == "markdown" for row in rows),
                json=sum(row.get("format") == "json" for row in rows),
                answer_and_list=sum(row["correct"] and row["issue_count_ok"] for row in rows))
    return summary


def replay(path):
    return ab.replay(path, require_mode="language", runner=experiment)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--run", type=Path)
    mode.add_argument("--replay", type=Path)
    parser.add_argument("--structured", action="store_true", help="Repeat frozen subject SP2 with JSON schema")
    args = parser.parse_args()
    if args.structured:
        result = (ab.run(args.run, "language-json", runner=structured) if args.run
                  else ab.replay(args.replay, require_mode="language-json", runner=structured))
        print(json.dumps(result, indent=2))
    else:
        result = (ab.run(args.run, "language", runner=experiment, max_calls=40)
                  if args.run else replay(args.replay))
        print(json.dumps(dict(totals=totals(result), results=result), indent=2))
