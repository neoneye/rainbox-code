"""Package an offline generation report and its replayed call journal."""
import argparse
from itertools import combinations
import json
from statistics import median
from pathlib import Path

from benchmarks import prompt_generations as gen


def diversity(result):
    prompts = [n["prompt"] for n in result["nodes"]]
    return [median(gen.tree.distance(prompts[a], prompts[b]) for a, b in combinations(r["elite"], 2))
            for r in result["rounds"]]


def render(result, rows, model):
    template = Path(__file__).with_name("prompt_generations.html").read_text(encoding="utf-8")
    bundle = dict(result=result, rows=rows, model=model, moves=gen.OPERATORS, spread=diversity(result))
    data = json.dumps(bundle, ensure_ascii=False, separators=(",", ":")).replace("<", "\\u003c")
    return template.replace("/*BUNDLE*/", data)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    folder = parser.parse_args().directory
    result = gen.tree.run(folder, runner=gen.search)
    rows = [json.loads(s) for s in (folder / "calls.jsonl").read_text().splitlines()]
    meta = json.loads((folder / "model.json").read_text())
    (folder / "report.html").write_text(render(result, rows, meta), encoding="utf-8")
