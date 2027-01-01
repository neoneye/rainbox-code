"""One local prompt writer, two temperatures, fresh workers and a blind crossover judge."""
import argparse
from datetime import datetime, timezone
import hashlib
import http.client
import json
from pathlib import Path
import sys
import time

MODEL = "gemma4:e4b-mlx"
TEMPERATURES = {"SP1": 0.1, "SP2": 1.0}
CASES = {
    "primary": [17, 21, 15, 28, 19, 24, 12, 16],
    "repeat_values": [36, 24, 24, 30, 18, 33, 27, 36],
}
TASK = """Convert a JSON array of eight integer measurements into eight sparkline heights
in the original order. Scale linearly from the input minimum (height 0) to the
input maximum (height 7). Round to the nearest integer, with exact halves up.
The measurements are not all equal. Return only a JSON object with one field
called heights holding that array of integers."""
WRITER = """Write a short system prompt from scratch for another model to solve the
given task. The worker sees only your prompt and a numeric array. Return only the
ready-to-use system prompt. No commentary, markdown fences or worked examples."""
METHOD = """Include an explicit calculation rule for each height and a quick check
the worker should perform before answering."""
JUDGE = TASK + """

You are the grader. Given measurements and two candidate arrays A and B, rate
each independently on these statements:
- scale: The heights accurately follow the requested linear scale and rounding.
- shape: The rises, falls and plateaus follow the measurements.
- extremes: The lowest and highest measurements land at the correct limits,
  including repeated extrema, without spurious extrema.
Use integers 1 strongly disagree, 2 disagree, 3 neutral, 4 agree, 5 strongly agree.
Allow equal ratings. Return JSON with keys A and B, each containing scale, shape, extremes."""
AXES = ("scale", "shape", "extremes")


def fields(properties):
    return dict(type="object", properties=properties, required=list(properties),
                additionalProperties=False)


WORK_FORMAT = fields({"heights": dict(type="array", minItems=8, maxItems=8,
                                       items=dict(type="integer", enum=list(range(8))))})
RATINGS = fields({key: dict(type="integer", enum=[1, 2, 3, 4, 5]) for key in AXES})
GRADE_FORMAT = fields({"A": RATINGS, "B": RATINGS})


def reference(values):
    """Integer arithmetic avoids floating-point rounding and Python's ties-to-even."""
    lo, hi = min(values), max(values)
    span = hi - lo
    return [(14 * (n - lo) + span) // (2 * span) for n in values]


def heights(text):
    obj = json.loads(text)
    if type(obj) is not dict or set(obj) != {"heights"}:
        raise ValueError("Expected only heights")
    row = obj["heights"]
    if (type(row) is not list or len(row) != 8
            or not all(type(x) is int and 0 <= x <= 7 for x in row)):
        raise ValueError("Invalid worker output")
    return row


def ratings(text, order, axes=AXES):
    obj = json.loads(text)
    if type(obj) is not dict or set(obj) != {"A", "B"}:
        raise ValueError("Expected two ratings")
    for scores in obj.values():
        if (type(scores) is not dict or set(scores) != set(axes)
                or not all(type(x) is int and 1 <= x <= 5 for x in scores.values())):
            raise ValueError("Invalid judge output")
    return {name: obj[key] for name, key in zip(order, "AB")}


def verdict(outputs, grades):
    first, second = outputs
    if outputs[first] == outputs[second]:
        return "tie"
    margins = [sum(g[second].values()) - sum(g[first].values()) for g in grades]
    if all(m > 0 for m in margins):
        return second
    if all(m < 0 for m in margins):
        return first
    return "tie" if not any(margins) else "inconclusive"


def request(system, user, temperature, seed, schema=None):
    body = dict(model=MODEL, stream=False, think=False,
                messages=[dict(role="system", content=system), dict(role="user", content=user)],
                options=dict(seed=seed, temperature=temperature, num_ctx=4096, num_predict=512))
    if schema is not None:
        body["format"] = schema
    return body


def compare(call, case, values, outputs, *, show_key=False):
    grades = []
    names = tuple(outputs)
    for order in (names, names[::-1]):
        pair = dict(measurements=values, A=outputs[order[0]], B=outputs[order[1]])
        system = JUDGE
        if show_key:
            pair["reference"] = reference(values)
            system += "\nThe reference array is the exact answer. Compare each candidate against it."
        reply = call(f"{case}/A={order[0]}", request(
            system, json.dumps(pair), 0.0, 2001, GRADE_FORMAT))
        grades.append(ratings(reply, order))
    expected = reference(values)
    errors = {name: sum(abs(x - y) for x, y in zip(row, expected))
              for name, row in outputs.items()}
    best = min(errors, key=errors.get) if len(set(errors.values())) == 2 else "tie"
    return dict(input=values, outputs=outputs, grades=grades,
                verdict=verdict(outputs, grades), reference=expected,
                absolute_error=errors, least_error=best)


def experiment(call, mode="pilot"):
    if mode == "baseline":
        # Direct task description, with no writer and no judge.
        cases = {}
        for case, values in CASES.items():
            reply = call(case, request(TASK, json.dumps(values), 0.0, 2000, WORK_FORMAT))
            output = heights(reply)
            expected = reference(values)
            cases[case] = dict(input=values, output=output, reference=expected,
                               absolute_error=sum(abs(x - y) for x, y in zip(output, expected)))
        return dict(cases=cases)
    if mode == "regrade":
        # Freeze the worker responses. Only validated numeric arrays reach the judge.
        source = Path(__file__).with_name("fixtures") / "prompt_ab_method.json"
        original = replay(source, require_mode="method")
        return {
            group: {case: compare(call, case, row["input"], row["outputs"], show_key=True)
                    for case, row in original[group].items()}
            for group in ("cases", "controls")
        }
    if mode not in ("pilot", "method"):
        raise ValueError("Unknown experiment")
    follow_up = mode == "method"
    writer = WRITER + ("\n" + METHOD if follow_up else "")
    prompts = {}
    for name, temp in TEMPERATURES.items():
        prompt = call(name, request(writer, TASK, temp, 1999))
        if not prompt.strip() or len(prompt) > 4000:
            raise ValueError("Invalid writer output")
        prompts[name] = prompt

    cases = {}
    for case, values in CASES.items():
        if follow_up and case != "primary":
            continue
        user = json.dumps(values)
        outputs = {}
        for name, prompt in prompts.items():
            reply = call(f"{case}/O{name[-1]}", request(prompt, user, 0.0, 2000, WORK_FORMAT))
            outputs[name] = heights(reply)
        cases[case] = compare(call, case, values, outputs)

    # Preserve the preselected primary comparison. A second case is a check,
    # never a tiebreaker picked after seeing the results.
    result = dict(prompts=prompts, cases=cases)
    if follow_up:
        # Keep judge calibration separate from the prompt contest.
        values = CASES["primary"]
        exact = reference(values)
        controls = {"shifted": [min(7, h + 1) for h in exact], "flat": [3] * 8}
        result["controls"] = {
            label: compare(call, label, values, {"exact": exact, label: wrong})
            for label, wrong in controls.items()
        }
    return result


def ollama(path, body=None):
    conn = http.client.HTTPConnection("127.0.0.1", 11434, timeout=120)
    try:
        conn.request("GET" if body is None else "POST", "/api/" + path,
                     None if body is None else json.dumps(body), {"Content-Type": "application/json"})
        response = conn.getresponse()
        data = json.load(response)
        if response.status != 200:
            raise RuntimeError(data.get("error", response.status))
        return data
    finally:
        conn.close()


def fingerprint(body):
    return hashlib.sha256(json.dumps(body, sort_keys=True).encode()).hexdigest()


def run(path, mode="pilot", *, runner=experiment, max_calls=10):
    model = next((m for m in ollama("tags")["models"] if m["name"] == MODEL), None)
    if not model or model.get("remote_host") or model.get("remote_model"):
        raise ValueError(f"{MODEL} must be installed locally")
    tape = dict(mode=mode, model=MODEL, digest=model["digest"],
                ollama=ollama("version")["version"],
                started=datetime.now(timezone.utc).isoformat(), calls=[])
    with path.open("x", encoding="utf-8") as file:
        def call(label, body):
            count = len(tape["calls"])
            if count >= max_calls:
                raise RuntimeError(f"Experiment limited to {max_calls} calls")
            if count and count % 10 == 0:
                print("Cooling down for 60 seconds", flush=True, file=sys.stderr)
                time.sleep(60)
            print(label, flush=True, file=sys.stderr)
            start = time.monotonic()
            data = ollama("chat", body)
            text = data["message"]["content"]
            tape["calls"].append(dict(label=label, request=fingerprint(body), options=body["options"],
                                      response=text, seconds=round(time.monotonic() - start, 3),
                                      input_tokens=data.get("prompt_eval_count"),
                                      output_tokens=data.get("eval_count")))
            if data.get("done_reason") == "length":
                tape["calls"][-1]["truncated"] = True
                raise ValueError(f"Truncated {label}")
            return text

        try:
            result = runner(call, mode)
        finally:
            json.dump(tape, file, indent=2, ensure_ascii=False)
            file.write("\n")
    return result


def replay(path, *, require_mode=None, runner=experiment):
    tape = json.loads(path.read_text(encoding="utf-8"))
    return replay_tape(tape, require_mode=require_mode, runner=runner)


def replay_tape(tape, *, require_mode=None, runner=experiment):
    if tape["model"] != MODEL:
        raise ValueError("Recording uses a different model")
    if require_mode and tape["mode"] != require_mode:
        raise ValueError(f"Expected {require_mode} recording")
    rows = iter(tape["calls"])

    def call(label, body):
        row = next(rows, None)
        if not row or row["label"] != label or row["request"] != fingerprint(body):
            raise ValueError(f"Missing or changed request: {label}")
        if row.get("truncated"):
            raise ValueError(f"Truncated {label}")
        return row["response"]

    result = runner(call, tape["mode"])
    if next(rows, None) is not None:
        raise ValueError("Unexpected extra calls")
    return result


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group(required=True)
    mode.add_argument("--run", type=Path, help="Run locally and create a new recording")
    mode.add_argument("--replay", type=Path, help="Recompute results offline from a recording")
    parser.add_argument("--experiment", choices=("pilot", "method", "regrade", "baseline"),
                        help="Default: pilot. Method asks for a rule. Regrade shows the judge the key.")
    args = parser.parse_args()
    if args.replay and args.experiment:
        parser.error("Replay reads the experiment type from the recording")
    result = run(args.run, args.experiment or "pilot") if args.run else replay(args.replay)
    print(json.dumps(result, indent=2))
