"""Local and offline inference for the single-turn state writer experiment."""
from __future__ import annotations

import argparse
import hashlib
import json
import sys
import time
from dataclasses import asdict
from pathlib import Path

from benchmarks.modify_state_probes import generate, MODEL
from benchmarks.state_writer import (GATE, MODELS, REVIEW, WRITER, Batch, retry_request,
                                     target_questions, validate)
from benchmarks.state_writer_cases import EXAMPLES
from llm.activity import extract_usage
from llm.systemone import ask_model

LOCAL = "http://127.0.0.1:11434"
SEED = 1999


def decision(model, evidence, questions):
    answers, meta = ask_model(LOCAL, model, evidence, questions, deadline_s=20, max_state_chars=5000)
    raw = meta["reply"] or {}
    if questions == [GATE]:
        response = dict(probabilities=answers[0].probabilities, label=answers[0].label)
    elif all(q.kind == "choice" for q in questions):
        response = {a.name: dict(probabilities=a.probabilities, label=a.label) for a in answers}
    else:
        response = {a.name: dict(p=a.p, label=a.label) for a in answers}
    return dict(ms=meta["elapsed_ms"], model_digest=meta["model_digest"],
                server=meta["server_version"], error=next((a.reason for a in answers if a.reason), None),
                input=extract_usage(raw)["prompt_tokens"],
                output=0, response=response)


def writer_request(case):
    return ([{"role": "system", "content": WRITER},
             {"role": "user", "content": json.dumps(case.evidence(), ensure_ascii=False)}], Batch)


def body(messages, schema, *, think=False):
    return dict(model=MODEL, stream=False, think=think, messages=messages,
                options=dict(seed=SEED, temperature=0.3, num_ctx=8192,
                             num_predict=2048 if think else 512),
                format=schema.model_json_schema())


def run_chat(request):
    start = time.monotonic()
    try:
        data = generate(json.dumps(request, ensure_ascii=False).encode())
    except TimeoutError:
        return dict(ms=round(1000 * (time.monotonic() - start)), error="timeout",
                    input=None, output=None, response=None)
    ms = round(1000 * (time.monotonic() - start))
    row = dict(ms=ms, input=data["prompt_eval_count"], output=data["eval_count"],
               response=None, error=None)
    row["thinking_detected"] = bool(data["message"].get("thinking"))
    row["finish"] = data.get("done_reason")
    if row["input"] > 6000:
        row["error"] = "over budget"
    else:
        try:
            obj = json.loads(data["message"]["content"])
            if not isinstance(obj, dict):
                raise ValueError()
            obj.pop("reason", None)
            if set(obj) - request["format"]["properties"].keys():
                row["error"] = "unexpected fields"
            else:
                row["response"] = obj
        except ValueError:
            row["error"] = "invalid JSON"
    return row


class Recording:
    """Match exact inputs, refuse accidental mixing of prompt revisions."""
    def __init__(self, path: Path, live=False):
        self.path = path
        self.live = live
        self.rows = {}
        if path.exists() or not live:
            for line in path.read_text().splitlines():
                row = json.loads(line)
                key = (row["arm"], row["case"], row["step"])
                if key in self.rows:
                    raise ValueError(f"duplicate {key}")
                self.rows[key] = row
        self.burst = 0

    def request(self, case, arm, step=0, chat=None, *, think=False, ballot=None):
        key = (arm, case.name, step)
        if chat:
            payload = body(*chat, think=think)
        elif ballot is not None:
            evidence, questions = ballot
            payload = dict(model=arm, evidence=evidence, checks=[asdict(q) for q in questions])
        else:
            evidence = case.evidence()
            if step == 2:
                evidence["proposed"] = self.rows["writer", case.name, 0]["response"]["changes"]
                questions = [REVIEW]
                payload = dict(model=arm, evidence=evidence, review=vars(REVIEW))
            elif step == 1:
                questions = target_questions(evidence)
                payload = dict(model=arm, evidence=evidence, targets=[vars(q) for q in questions])
            else:
                questions = [GATE]
                payload = dict(model=arm, evidence=evidence, gate=vars(GATE))
        digest = hashlib.sha256(json.dumps(payload, ensure_ascii=False).encode()).hexdigest()
        if key in self.rows:
            row = self.rows[key]
            if digest != row["hash"]:
                raise ValueError(f"changed input {key}")
            return row
        if not self.live:
            raise ValueError(f"missing {key}")
        if chat:
            if not self.burst and self.path.exists():
                last = self.path.stat().st_mtime
                if any(r["arm"] not in MODELS for r in self.rows.values()):
                    time.sleep(max(0, 60 - (time.time() - last)))
            if self.burst == 10:
                time.sleep(60)
                self.burst = 0
            self.burst += 1
            result = run_chat(payload)
        else:
            result = decision(arm, evidence, questions)
            if result["ms"] is None:  # Refused before sending.
                result["ms"] = 0
        row = dict(arm=arm, case=case.name, step=step, hash=digest, **result)
        with self.path.open("a") as out:
            print(json.dumps(row, ensure_ascii=False), file=out)
        self.rows[key] = row
        print(len(self.rows), *key, row["ms"], row["error"], file=sys.stderr, flush=True)
        return row


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--run", type=Path)
    mode.add_argument("--replay", type=Path)
    parser.add_argument("--trace", action="store_true", help="Report one JSON object per trial.")
    parser.add_argument("--stage", choices=("gates", "writer", "react", "retry", "targets"))
    parser.add_argument("--pilot", action="store_true", help="First ten development cases only")
    args = parser.parse_args()
    cases = EXAMPLES[:10] if args.pilot else EXAMPLES
    tape = Recording(args.run or args.replay, live=bool(args.run))
    if args.stage in (None, "gates"):
        for model in MODELS:
            for case in cases:
                tape.request(case, model)
    if args.stage in (None, "writer", "retry"):
        for case in cases:
            chat = writer_request(case)
            row = tape.request(case, "writer", chat=chat)
            if args.stage != "writer":
                retry = retry_request(chat[0], case.evidence(), row["response"])
                if retry:
                    tape.request(case, "writer", 1, retry)
    if args.stage == "targets" and any(("writer", x.name, 0) not in tape.rows for x in cases):
        parser.error("--stage targets requires previously recorded writer calls")
    if args.stage in (None, "targets"):
        for model in MODELS:
            for case in cases:
                if case.prior:
                    tape.request(case, model, 1)
                row = tape.rows["writer", case.name, 0]
                try:
                    batch = Batch.model_validate(row["response"])
                except ValueError:
                    continue
                if validate(case.evidence(), batch).mutations:
                    tape.request(case, model, 2)
        if not args.trace:
            from benchmarks.state_writer_score import target_counts
            for model in MODELS:
                print(model, "target selection", target_counts(tape, cases, model))
    if args.stage == "react":
        from benchmarks.state_writer_react import optional
        for case in cases:
            optional(case, tape)
    if args.stage is None:
        from benchmarks.state_writer_score import ARMS, totals, trials
        results = list(trials(tape, cases))
        if args.trace:
            for row in results:
                print(json.dumps(row))
        else:
            for arm in ARMS:
                group = [r for r in results if r["arm"] == arm]
                print(arm, totals(group))
                print("Misses", [r["case"] for r in group if not r["exact"]])


if __name__ == "__main__":
    main()
