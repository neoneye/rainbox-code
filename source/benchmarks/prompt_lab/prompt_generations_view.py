"""Package an offline generation report and its replayed call journal."""
import argparse
from itertools import combinations
import json
from statistics import median
from pathlib import Path

from benchmarks.prompt_lab import prompt_generations as gen
from benchmarks.prompt_lab import prompt_starts, prompt_three as three
from benchmarks.prompt_lab.prompt_chains import MOVES


def diversity(result):
    prompts = [n["prompt"] for n in result["nodes"]]
    return [median(gen.tree.distance(prompts[a], prompts[b]) for a, b in combinations(r["elite"], 2))
            for r in result["rounds"]]


def render(result, rows, model):
    template = Path(__file__).with_name("prompt_generations.html").read_text(encoding="utf-8")
    if "limits" in result:
        rounds = []
        nodes = result["nodes"]
        for r in result["rounds"]:
            scores = {i: three.fitness(nodes[i], r["batch"]) for i in r["evaluated"]}
            children = [n["id"] for n in nodes if n["generation"] == r["generation"]]
            ranking = list(r["ranking"]) if "ranking" in r else sorted(
                scores, key=lambda i: three.rank(nodes[i], r["batch"]), reverse=True)
            ranking.extend(i for i in r["parents"] + children if i not in scores)
            rounds.append(dict(r, ranking=ranking, scores=scores))
        result = dict(result, rounds=rounds)
    bundle = dict(result=result, rows=rows, model=model,
                  moves=dict(gen.OPERATORS, generalize=three.GENERALIZE, **MOVES, **prompt_starts.DIRECTIONS),
                  spread=diversity(result) if "blind" in result else [])
    data = json.dumps(bundle, ensure_ascii=False, separators=(",", ":")).replace("<", "\\u003c")
    return template.replace("/*BUNDLE*/", data)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    parser.add_argument("--three", action="store_true", help="Replay a bounded three-passage search")
    args = parser.parse_args()
    folder = args.directory
    result = three.run(folder) if args.three else gen.tree.run(folder, runner=gen.search)
    rows = [json.loads(s) for s in (folder / "calls.jsonl").read_text().splitlines()]
    meta = json.loads((folder / "model.json").read_text())
    (folder / "report.html").write_text(render(result, rows, meta), encoding="utf-8")
