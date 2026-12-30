"""Action experiment. Default prints a prompt. Only --run contacts local Ollama."""
from __future__ import annotations

import argparse
import hashlib
import http.client
import json
import time
from pathlib import Path
from statistics import median

from benchmarks.modify_state import CASES
from benchmarks.modify_state_turn import Decision, score, setup, trial

MODEL = "gemma4:e4b-mlx"
CONTEXT = 12288
ARMS = ("ordinary", "prompt", "bound")
ROUTES = ("fixed", "auto")
SEEDS = range(1999, 2003)


def generate(body):
    conn = http.client.HTTPConnection("127.0.0.1", 11434, timeout=60)
    try:
        conn.request("POST", "/api/chat", body, {"Content-Type": "application/json"})
        response = conn.getresponse()
        data = json.load(response)
        if response.status != 200:
            raise RuntimeError(data.get("error", response.status))
        return data
    finally:
        conn.close()


class Tape:
    """Checkpoint each distinct call. An identical seeded fork shares the response."""

    def __init__(self, path, live=False):
        self.path, self.live = path, live
        self.cache = {}
        if not live or path.exists():
            for line in path.read_text(encoding="utf-8").splitlines():
                row = json.loads(line)
                if row["hash"] in self.cache:
                    raise ValueError("Duplicate call")
                self.cache[row["hash"]] = row
        self.resume = bool(self.cache)
        self.burst = 0

    def request(self, messages, schema, seed):
        body = json.dumps(dict(model=MODEL, stream=False, think=False, messages=messages,
                               options=dict(seed=seed, temperature=0.3, num_ctx=CONTEXT, num_predict=768),
                               format=schema.model_json_schema()), ensure_ascii=False).encode()
        key = hashlib.sha256(body).hexdigest()
        if key not in self.cache:
            if not self.live:
                raise ValueError(f"Call {key} missing. Check the code revision and run selection.")
            if self.resume:
                time.sleep(max(0, 60 - (time.time() - self.path.stat().st_mtime)))
                self.resume = False
            if self.burst == 10:
                time.sleep(60)
                self.burst = 0
            self.burst += 1
            start = time.monotonic()
            data = None
            try:
                data = generate(body)
            except TimeoutError:
                pass
            elapsed = round(time.monotonic() - start, 3)
            row = dict(hash=key, seed=seed, schema=schema.__name__, seconds=elapsed,
                       input=(data or {}).get("prompt_eval_count"), output=(data or {}).get("eval_count"))
            if data is None:
                row["error"] = "timeout"
            elif row["input"] >= CONTEXT:
                row["error"] = "context limit"
            else:
                try:
                    reply = schema.model_validate_json(data["message"]["content"])
                except ValueError:
                    row["error"] = "invalid structured output"
                else:
                    # Only fields used by the replay, without model rationales.
                    fields = ({"action", "args"} if issubclass(schema, Decision)
                              else {"verdict", "problems"})
                    row["response"] = reply.model_dump(mode="json", include=fields)
            with self.path.open("a", encoding="utf-8") as out:
                print(json.dumps(row, ensure_ascii=False), file=out)
            self.cache[key] = row
        row = self.cache[key]
        if "error" in row:
            return None, key
        fields = dict(row["response"], reason="omitted")
        if not issubclass(schema, Decision):
            fields["request_asks_for"] = "omitted"
        return schema.model_validate(fields), key


def replay(tape, cases=CASES, routes=ROUTES, seeds=SEEDS):
    for routing in routes:
        for case in cases:
            for seed in seeds:
                for reverse in (False, True):
                    for arm in ARMS:
                        if reverse and arm == "ordinary":
                            continue  # no items to reorder
                        calls = []

                        def ask(messages, schema):
                            response, key = tape.request(messages, schema, seed)
                            calls.append(key)
                            return response

                        trace = trial(case, arm, routing, reverse, ask)
                        yield dict(case=case.name, routing=routing, arm=arm, seed=seed,
                                   reverse=reverse, calls=calls, **trace, scores=score(case, trace))


def report(rows, tape):
    for routing in ROUTES:
        for arm in ARMS:
            for reverse in (False, True):
                group = [r for r in rows if (r["routing"], r["arm"], r["reverse"])
                         == (routing, arm, reverse)]
                if not group:
                    continue
                total = {k: sum(r["scores"][k] for r in group) for k in group[0]["scores"]}
                total["joint"] = sum(r["scores"]["task"] and r["scores"]["reply"] for r in group)
                total["unchecked"] = sum(r["terminal"] == "unchecked" for r in group)
                elapsed = sorted(sum(tape.cache[k]["seconds"] for k in r["calls"]) for r in group)
                print(routing, arm, "reverse" if reverse else "forward", len(group), total,
                      "median", round(median(elapsed), 2), "p95", elapsed[-(len(group)//20 + 1)])
    calls = {k for r in rows for k in r["calls"]}
    errors = sum("error" in tape.cache[k] for k in calls)
    print(len(calls), "unique calls,", errors, "failed, tokens in/out",
          *(sum(tape.cache[k][field] or 0 for k in calls) for field in ("input", "output")))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--run", type=Path, help="Append or resume a single local run.")
    mode.add_argument("--replay", type=Path, help="Reconstruct all actions offline.")
    parser.add_argument("--case", choices=[c.name for c in CASES], action="append")
    parser.add_argument("--routing", choices=ROUTES)
    parser.add_argument("--seed", type=int, choices=SEEDS)
    parser.add_argument("--trace", action="store_true", help="Write full trial JSONL to stdout.")
    args = parser.parse_args()
    cases = [c for c in CASES if not args.case or c.name in args.case]
    routes = (args.routing,) if args.routing else ROUTES
    if not (args.run or args.replay):
        for arm in ARMS:
            _, messages, agent, meta = setup(cases[0], arm, routes[0], False)
            print(arm, meta)
            for turn in agent.prompt(messages, []):
                print(turn["role"], turn["content"])
        return
    tape = Tape(args.run or args.replay, live=bool(args.run))
    rows = []
    for r in replay(tape, cases, routes, [args.seed] if args.seed else SEEDS):
        rows.append(r)
        if args.trace:
            print(json.dumps(r, ensure_ascii=False), flush=True)
        elif args.run:
            print(r["routing"], r["case"], r["seed"], r["reverse"], r["arm"],
                  r["events"][0]["action"], r["terminal"], r["scores"]["task"],
                  len(tape.cache), flush=True)
    if not args.trace:
        report(rows, tape)


if __name__ == "__main__":
    main()
