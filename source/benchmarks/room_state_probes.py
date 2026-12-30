"""Paired, synthetic room-state reader benchmark. The default previews prompts offline."""
from __future__ import annotations

import argparse
import hashlib
import http.client
import json
import re
import time
import unicodedata
from collections import Counter
from pathlib import Path

from agents import room_chunks as rc
from benchmarks.room_state_fixtures import EXPORT, Probe, probes


MODEL = "gemma4:e4b-mlx"
GEMMA_31B = "gemma4:31b-mlx"
QWEN = "qwen3.8:27b-mlx"
PROFILES = {
    MODEL: (False, {"temperature": 0.3}),
    GEMMA_31B: (True, {"temperature": 0.25, "num_ctx": 102400}),
    QWEN: (True, {"temperature": 0.2, "num_ctx": 102400}),
}
STATE_LIMIT = 1400
RESOLUTION_RULE = (
    "When a numbered request refers back to a prior choice or constraint, "
    "name the specific choice or constraint in that part's summary if the "
    "earlier context uniquely identifies it. Preserve ambiguity. Do not "
    "introduce unrelated history or claim a result based on history. "
)


def words(text):
    return set(re.findall(r"[^\W_]+", unicodedata.normalize("NFKC", text).casefold()))


def state_block(probe):
    """Rank the supplied snapshot, without inferring any new events."""
    end = probe.cutoff
    current = [m["text"] for m in probe.messages[end - 2:end + 10] if m["sender"] == "human"]
    # Hold the exposure fixed when testing leakage on the two alternative endings.
    if probe.case.name in {"unrelated", "which-writer"}:
        current = [EXPORT.request if text == probe.case.request else text for text in current]
    query = words(" ".join(current))
    terms = {item: words(item.quote + " " + item.topics) for item in probe.items}
    count = Counter(w for entry in terms.values() for w in entry)

    def rank(item):
        score = sum(1 / count[w] for w in sorted(terms[item] & query))
        return (-score, item.kind not in ("decision", "constraint"), -item.source)

    lines = [f"room_state through chunk {end // 10} (quoted context only)"]
    if probe.case.warning:
        lines.append(probe.case.warning)
    selected, omitted = [], Counter()
    for item in sorted(probe.items, key=rank):
        source = probe.messages[item.source - 1]
        if item.source > end or source["sender"] != "human" or item.quote not in source["text"]:
            raise ValueError(f"Bad evidence at {item.source}")
        line = f"{item.handle} {item.kind} " + json.dumps(item.quote, ensure_ascii=False)
        if item.proposal:
            reply = probe.messages[item.proposal - 1]
            if item.proposal != item.source - 1 or reply["sender"] != "agent":
                raise ValueError("Bad proposal")
            line += " in reply to " + json.dumps(reply["text"], ensure_ascii=False)
        # Reserve a line for omitted counts. Never cut a qualification.
        if len("\n".join([*lines, line])) <= STATE_LIMIT - 90:
            lines.append(line)
            selected.append(item.handle)
        else:
            omitted[item.kind] += 1
    if omitted:
        lines.append("Omitted " + ", ".join(f"{n} {k}" for k, n in sorted(omitted.items())))
    return "\n".join(lines), selected, dict(omitted)


def prepare(probe, arm, *, resolve=False):
    """Use the production renderer on a complete suffix. Everything else stays fixed."""
    case, end, messages = probe.case, probe.cutoff, probe.messages
    context, selected, omitted = ("", [], {}) if arm == "A" else state_block(probe)
    summaries = probe.summaries
    if context:
        # Keep the largest complete suffix within the shared serialized cap.
        budget = rc.PREVIOUS_SUMMARIES_MAX_CHARS - len(context) - 2
        while summaries and len(rc._previous_summaries(summaries)) > budget:
            summaries = summaries[1:]
    history = rc._previous_summaries(summaries)
    direct = {}
    if case.direct:
        prompt, primary, secondary = case.direct
        direct = dict(room_prompt=prompt, domains=dict(primary_domain=primary, secondary_domains=[secondary]))
    p = rc.build_prompt(messages[end-2:end], messages[end:end+10], messages[end+10:],
                        previous_summaries=summaries, **direct)
    if resolve:
        # A separate matched experiment. Only the reader instruction changes.
        p["system"] = p["system"].replace(rc.HISTORY_RULE, rc.HISTORY_RULE + RESOLUTION_RULE)
    block = history
    if context:
        block = context + "\n\n" + history
        if not history or p["user"].count(history) != 1:
            raise ValueError("Missing or ambiguous history block")
        p["user"] = p["user"].replace(history, block, 1)
    return p, dict(earlier_chars=len(block), state_chars=len(context), selected=selected,
                   omitted=omitted, headings=history.count("\n"))


def evaluate(probe, arm, call, *, resolve=False):
    """Mirror Housekeeping's settle/check/one-rewrite loop without a DB or classifier."""
    prompt, context = prepare(probe, arm, resolve=resolve)
    schema = rc.DirectChunkSummary if probe.case.direct else rc.ChunkSummary
    end = probe.cutoff
    chunk, after = probe.messages[end:end+10], probe.messages[end+10:]
    current = prompt
    attempts = []
    for _ in range(2):
        reply = call(current, schema)
        if probe.case.direct:
            reply = reply.as_chunk()
        summary, topics, parts, problems = rc.settle(
            rc.room_numbers(reply, end), end, end+9, chunk, after)
        statements, issues = rc.settle_statements(reply.statements, chunk)
        audit = call(rc.build_audit_prompt(prompt, summary, parts, end), rc.ChunkCheck)
        failed, more = rc.settle_audit(audit, parts, end)
        attempts.append(dict(summary=summary, topics=topics, statements=statements,
                             parts=[{k: p.get(k) for k in ("first_message", "last_message",
                                                         "summary", "result", "topics")} for p in parts],
                             failed=len(failed), problems=problems + issues + more))
        if not failed or len(attempts) == 2:
            break
        current = rc.build_retry_prompt(prompt, summary, parts, failed, end)
    return dict(context=context, attempts=attempts)


class Local:
    """Only synthetic inputs, only loopback, no proxies, redirects or retries."""

    def __init__(self, model=MODEL):
        self.model = model
        self.burst = 0

    def request(self, prompt, schema, seed, calls):
        if self.burst == 10:
            print("Cooling down for 60 seconds", flush=True)
            time.sleep(60)
            self.burst = 0
        self.burst += 1
        think, options = PROFILES[self.model]
        body = json.dumps(dict(model=self.model, stream=False, think=think,
                               options=dict(seed=seed, **options),
                               format=schema.model_json_schema(),
                               messages=[dict(role=r, content=prompt[r]) for r in ("system", "user")]))
        timeout = 600 if think else 180
        conn = http.client.HTTPConnection("127.0.0.1", 11434, timeout=timeout)
        started = time.monotonic()
        try:
            conn.request("POST", "/api/chat", body, {"Content-Type": "application/json"})
            response = conn.getresponse()
            result = json.load(response)
            if response.status != 200:
                raise RuntimeError(result.get("error", response.status))
        finally:
            conn.close()
        calls.append(dict(schema=schema.__name__, seconds=round(time.monotonic()-started, 3),
                          input=result.get("prompt_eval_count"), output=result.get("eval_count")))
        return schema.model_validate_json(result["message"]["content"])


def run(cases, repeats, path, *, resolve=False, model=MODEL):
    local = Local(model)
    done = {}
    resume = path.exists()
    if path.exists():
        for line in path.read_text().splitlines():
            row = json.loads(line)
            if row["model"] != model or row.get("resolve", False) != resolve:
                raise ValueError("Model or instruction differs. Use a fresh result file.")
            done[row["case"], row["seed"], row["arm"]] = row["digest"]
    with path.open("a", encoding="utf-8") as out:
        for i, case in enumerate(cases):
            for sample in range(repeats):
                seed = 1999 + sample
                for arm in (("A", "A+") if (i + sample) % 2 == 0 else ("A+", "A")):
                    p, _ = prepare(case, arm, resolve=resolve)
                    digest = hashlib.sha256(json.dumps(p, sort_keys=True).encode()).hexdigest()
                    key = case.key, seed, arm
                    if key in done:
                        if done[key] != digest:
                            raise ValueError("Prompt changed. Use a fresh result file.")
                        continue
                    if resume:
                        # A previous invocation may have stopped in the middle of a burst.
                        time.sleep(max(0, 60 - (time.time() - path.stat().st_mtime)))
                        resume = False
                    calls = []

                    def call(prompt, schema):
                        return local.request(prompt, schema, seed, calls)

                    result = evaluate(case, arm, call, resolve=resolve)
                    row = dict(case=case.key, seed=seed, arm=arm, model=model,
                               digest=digest, calls=calls, resolve=resolve, **result)
                    print(json.dumps(row, ensure_ascii=False), file=out, flush=True)
                    print(*key, len(calls), result["attempts"][-1]["summary"], flush=True)


def review(path):
    """Show the settled index and costs. Automatic matching would miss negation."""
    from statistics import median

    cases = {probe.key: probe for probe in probes()}
    rows = [json.loads(line) for line in path.read_text().splitlines()]
    if len({r["model"] for r in rows}) > 1:
        raise ValueError("Compare one model per result file.")
    pairs = {}
    for row in rows:
        key = row["case"], row["seed"], row.get("resolve", False)
        pair = pairs.setdefault(key, {})
        if row["arm"] in pair:
            raise ValueError(f"Duplicate arm for {key}")
        pair[row["arm"]] = row

    for (name, seed, resolve), pair in sorted(pairs.items()):
        case = cases[name].case
        print(f"\n{name} seed={seed} resolve={resolve}")
        print("Expected", case.expected, "Avoid", case.forbidden)
        for arm in ("A", "A+"):
            if arm not in pair:
                print(arm, "missing")
                continue
            row = pair[arm]
            final = row["attempts"][-1]
            print(arm, final["summary"], f"({len(row['calls'])} calls, {final['failed']} failed parts)")
            for part in final["parts"]:
                print("  ", part["summary"], "→", part["result"])
            if final["statements"]:
                print("  Statements", final["statements"])

    for resolve in (False, True):
        for arm in ("A", "A+"):
            complete = [p[arm] for key, p in pairs.items() if key[2] == resolve and len(p) == 2]
            if not complete:
                continue
            calls = [c for row in complete for c in row["calls"]]
            elapsed = [sum(c["seconds"] for c in r["calls"]) for r in complete]
            print(f"resolve={resolve}", arm, len(complete), "paired indices,",
                  len(calls), "calls,", sum(len(r["attempts"]) > 1 for r in complete),
                  "rewrites, median seconds", round(median(elapsed), 2),
                  "tokens in/out", *(sum(c[k] or 0 for c in calls) for k in ("input", "output")))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--model", choices=PROFILES, default=MODEL,
                        help="Ollama profile for --run. Defaults to Gemma E4B with thinking off.")
    parser.add_argument("--case", action="append", help="Probe key. Repeat to select several.")
    parser.add_argument("--repeat", type=int, default=1)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--review", type=Path, help="Review the final indices and cost of paired runs offline.")
    mode.add_argument("--run", type=Path, help="Opt in to local inference. Append/resume JSONL.")
    parser.add_argument("--resolve", action="store_true",
                        help="Separately compare both arms with explicit reference resolution.")
    mode.add_argument("--list", action="store_true")
    args = parser.parse_args()
    cases = {p.key: p for p in probes()}
    if args.review:
        review(args.review)
        return
    if args.list:
        print("\n".join(cases))
        return
    if args.repeat < 1 or set(args.case or []) - cases.keys():
        parser.error("Use positive repeats and keys from --list.")
    chosen = [cases[k] for k in dict.fromkeys(args.case or (cases if args.run else ["export-330"]))]
    if args.run:
        run(chosen, args.repeat, args.run, resolve=args.resolve, model=args.model)
        return
    for case in chosen:
        print(case.key, case.case.expected, "Avoid", case.case.forbidden)
        for arm in ("A", "A+"):
            prompt, info = prepare(case, arm, resolve=args.resolve)
            print(arm, info)
            print(prompt["system"])
            print(prompt["user"])


if __name__ == "__main__":
    main()
