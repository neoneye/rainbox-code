"""Render a replayed local search as one self-contained HTML notebook."""
import argparse
from collections import Counter, defaultdict
from html import escape
import json
from pathlib import Path
from statistics import median

from benchmarks.prompt_lab import prompt_interpret as study
from benchmarks.prompt_lab import prompt_tree as tree


def block(text):
    return f"<pre>{escape(text)}</pre>"


def pretty(obj):
    return block(json.dumps(obj, indent=2, ensure_ascii=False))


def details(title, html):
    return f"<details><summary>{escape(title)}</summary>{html}</details>"


def point(i):
    return f'<a href="#n{i}">#{i}</a>'


def table(head, rows):
    labels = "".join(f"<th>{col}</th>" for col in head)
    cells = "".join("<tr>" + "".join(f"<td>{col}</td>" for col in row) + "</tr>" for row in rows)
    return f'<div class="scroll"><table><thead><tr>{labels}</tr></thead><tbody>{cells}</tbody></table></div>'


def trace(row):
    sys, user = row["body"]["messages"]
    return (f'<h4>{escape(row["label"])} · {row["seconds"]}s</h4>'
            + "<b>System prompt</b>" + block(sys["content"])
            + "<b>Input</b>" + block(user["content"])
            + "<b>Output</b>" + block(row["response"])
            + details("Full request, schema and recorded response", pretty(row)))


def grades(items):
    return table(["Answer", *study.RUBRIC, "Sum"],
                 [[label, *[r[k] for k in study.RUBRIC], sum(r.values())] for label, r in items])


def test(node, key, passage, calls):
    result = node[key]
    prefix = ("n" if key == "search" else "v") + str(node["id"])
    warning = ", ".join(result["errors"]) or "Quote and length checks passed"
    return (f'<h4>{key.title()} · {result["total"]}/30</h4>'
            + details("Input passage", block(passage)) + pretty(result["answer"])
            + grades([("Worker", result["rating"])]) + f"<small>{escape(warning)}</small>"
            + details("Worker request and output", trace(calls[prefix + "/worker"]))
            + details("Grader system prompt, input and output", trace(calls[prefix + "/grade"])))


def holdout(node, root, index, passage, calls):
    key, label = str(node["id"]), f"h{index}"
    result = node[label]
    html = details("Input passage", block(passage))
    if node is root:
        return html + trace(calls[f"{label}/0"])
    html += ('<div class="grid"><div><b>Original</b>' + pretty(root[label]["answer"])
             + f'</div><div><b>#{key}</b>' + pretty(result["answer"]) + "</div></div>")
    items = []
    for order, rating in zip(("0", key), result["grades"]):
        for slot, name in zip("AB", (order, key if order == "0" else "0")):
            items.append((f'{slot} · #{name}', rating[name]))
    html += grades(items)
    for name, errors in result["violations"].items():
        if errors:
            html += f'<b>#{name} · {escape(", ".join(errors))}</b>'
    html += details("Both workers", trace(calls[f"{label}/0"]) + trace(calls[f"{label}/{key}"]))
    for order in ("0", key):
        html += details(f"Blind grader with #{order} first",
                        trace(calls[f"{label}/{key}/A={order}"]))
    return html


def verdict(n, index):
    if not n["id"]:
        return "Reference"
    result = n[f"h{index}"]
    word = {"0": "Loss", str(n["id"]): "Win"}.get(result["winner"], result["winner"].title())
    if any(result["violations"].values()):
        word += " *"
    return word


def path(nodes, node):
    chain = [node]
    while chain[-1]["parent"] is not None:
        chain.append(nodes[chain[-1]["parent"]])
    return chain[::-1]


def mutation(node, result, calls):
    batch_id = node["batch"]
    batch = result["batches"][batch_id]
    move = node["move"]
    parent = result["nodes"][node["parent"]]
    change = tree.distance(parent["method"], node["method"])
    html = (f'<p>From {point(node["parent"])} · {batch["policy"]} · batch {batch_id}'
            f' · {change:.0%} change in method words</p><b>{escape(tree.MOVES[move])}</b>')
    if batch["donor"] is not None:
        html += f'<p>Writer also saw {point(batch["donor"])} for the hybrid option.</p>'
    for kind in ("diagnosis", "explanation", "critic", "writer"):
        row = calls.get(f"b{batch_id}/{kind}")
        if row:
            html += f"<h4>{kind.title()} output</h4>" + pretty(json.loads(row["response"]))
            html += details(f"{kind.title()} system prompt and exact exchange", trace(row))
    if batch["rejected"]:
        html += "<b>Discarded alternatives</b>" + pretty(batch["rejected"])
    return html


def step(node, result, calls, *, validation=False):
    html = f'<h3>#{node["id"]} · {node["move"].title()} · depth {node["depth"]}</h3>'
    if node["parent"] is not None:
        html += mutation(node, result, calls)
    html += "<h4>Worker system prompt</h4>" + block(node["prompt"])
    html += test(node, "search", result["passages"][0], calls)
    if validation and "validation" in node:
        html += test(node, "validation", result["passages"][1], calls)
    return '<section class="step">' + html + "</section>"


def walkthrough(rank, node, result, calls):
    chain = path(result["nodes"], node)
    html = (f'<article class="walk" id="rank{rank}"><h2>Rank {rank} · #{node["id"]}</h2>'
            + " → ".join(point(n["id"]) for n in chain)
            + "<h4>Shared search input</h4>" + block(result["passages"][0])
            + "<h4>Search and validation grader</h4>" + block(tree.JUDGE))
    for n in chain:
        html += step(n, result, calls, validation=True)
    html += "<h3>Blind comparison against the original</h3>" + block(study.JUDGE)
    for k in range(2):
        html += f'<h3>Test {k + 1} · {verdict(node, k)}</h3>'
        html += holdout(node, result["nodes"][0], k, result["passages"][k + 2], calls)
    return html + '<p><a href="#top">Back to overview ↑</a></p></article>'


def diagram(result):
    nodes = result["nodes"]
    children = defaultdict(list)
    for n in nodes[1:]:
        children[n["parent"]].append(n["id"])
    highlighted = {n["id"] for i in result["best"] for n in path(nodes, nodes[i])}
    xy, leaves = {}, 0

    def layout(i):
        nonlocal leaves
        if children[i]:
            ys = [layout(j) for j in children[i]]
            y = (ys[0] + ys[-1]) / 2
        else:
            y = 24 + leaves * 34
            leaves += 1
        xy[i] = (34 + nodes[i]["depth"] * 103, y)
        return y

    layout(0)
    width = max(x for x, y in xy.values()) + 40
    html = (f'<div class="scroll map"><svg width="{width}" height="{34 * leaves + 18}" '
            'aria-label="Prompt tree by depth">')
    for n in nodes[1:]:
        x, y = xy[n["parent"]]
        a, b = xy[n["id"]]
        color = "#097763" if n["id"] in highlighted else "#c7cecb"
        html += f'<path d="M{x} {y} C{x+60} {y} {a-60} {b} {a} {b}" fill="none" stroke="{color}" stroke-width="2"/>'
    for i, (x, y) in xy.items():
        n = nodes[i]
        color = "#19384a" if i in result["best"] else "#097763" if i in highlighted else "#e1e9e7"
        text = "white" if i in highlighted else "#19384a"
        html += (f'<a href="#n{i}"><title>{n["move"]} · {n["search"]["total"]}/30</title>'
                 f'<rect x="{x-26}" y="{y-13}" width="52" height="26" rx="8" fill="{color}"/>'
                 f'<text x="{x}" y="{y+5}" text-anchor="middle" fill="{text}">#{i}</text></a>')
    return html + "</svg></div>"


def overview(result, calls, meta):
    nodes, best = result["nodes"], result["best"]
    root = nodes[0]
    totals = [n["search"]["total"] for n in nodes]
    unique = len({json.dumps(n["search"]["answer"], sort_keys=True) for n in nodes})
    rejected = Counter(reason for b in result["batches"] for reason in b["rejected"].values())
    html = (f'<p class="eyebrow">{escape(meta["model"])} · {escape(meta["started"][:10])} UTC</p>'
            '<h1>How far did the prompt move?</h1>'
            f'<p class="lead">{result["budget"]} prompts → four survivors → eight descendants. '
            f'{len(calls)} local calls. Two unseen tests after ranking.</p>'
            '<h2>Final four</h2>')
    rows = []
    for rank, i in enumerate(best, 1):
        n = nodes[i]
        rows.append([f'<a href="#rank{rank}">Walk {rank} · #{i}</a>', n["move"], n["search"]["total"],
                     n["validation"]["total"], verdict(n, 0), verdict(n, 1)])
    rows.append([point(0), "Original", totals[0], root["validation"]["total"], "—", "—"])
    html += table(["Prompt", "Last move", "Rooms /30", "PlanExe /30", "Review", "Simulator"], rows)
    html += ('<p>Win or loss requires agreement in both A/B orders. An asterisk flags a quote '
             'or length violation in either answer. Open a walk for the exact calls.</p>')
    html += '<h2>What changed</h2>'
    for i in best:
        html += f'<p>{point(i)} · {escape(nodes[i]["method"] or "Original goal alone")}</p>'
    html += details("Fixed goal appended to each method", block(study.TASK))
    html += (f'<p>{unique} distinct answers across {len(nodes)} prompts on the same passage. '
             f'Scores ranged from {min(totals)} to {max(totals)} with median {median(totals):g}. '
             f'{sum(bool(n["search"]["errors"]) for n in nodes)} failed mechanical checks. '
             f'{sum(rejected.values())} mutations were filtered out before execution.</p>')
    quotes = Counter(n["search"]["answer"]["quote"] for n in nodes)
    html += details(f"{len(quotes)} distinct quotations on the search passage",
                    table(["Uses", "Exact quote"], [[count, escape(q)] for q, count in quotes.most_common()]))
    html += details("Screening and model provenance", pretty(dict(rejected=rejected, **meta)))
    html += ('<h2>After the first 100</h2><p>The search cycles through the best available prompt, '
             'a random alternative and a four-way tournament. The root has six slots. '
             'Branching narrows from three to two to one with depth. Each answer gets six ratings. '
             'Twelve leaders move to a second passage. Each of the top four gets two more children.</p>')
    ids = result["survivors"] + list(range(result["budget"], len(nodes)))
    html += table(["Prompt", "Parent", "Move", "Rooms", "PlanExe", "Sum /60", "Checks"],
                  [[point(i), point(nodes[i]["parent"]) if i else "—", nodes[i]["move"],
                    nodes[i]["search"]["total"], nodes[i]["validation"]["total"],
                    tree.rank(nodes[i])[1], "Pass" if not tree.rank(nodes[i])[0] else "Failed"]
                   for i in ids])
    html += ('<p>Walkthroughs measure word changes as one minus the SequenceMatcher ratio '
             'on lowercased method words, excluding the fixed goal. This measures wording only.</p>')
    html += ('<p>Fewer failed passages wins, then higher total, higher minimum, shorter prompt '
             'and earlier ID. The blind tests never affect rank. The same model writes, answers '
             'and grades. Its ratings are exploratory, and the task rules remain fixed.</p>'
             '<h2>Search tree</h2><p>Green paths lead to the dark finalists. Select a node to inspect it. '
             'The tree follows the primary parent. Hybrid donors appear in the writer records.</p>')
    return html + diagram(result)


STYLE = """
*{box-sizing:border-box}
body{margin:0 auto;padding:0 20px 60px;max-width:1080px;background:#f8f8f4;color:#19384a;
font:16px/1.55 system-ui,sans-serif}
nav{position:sticky;top:0;background:#19384a;padding:14px 18px;display:flex;gap:22px;
overflow:auto;white-space:nowrap;z-index:2;border-radius:0 0 12px 12px}
a,summary{color:#006753;font-weight:650;cursor:pointer;text-underline-offset:3px}
nav a{color:white;text-decoration:none}
h1,h2{font-family:Georgia,serif;letter-spacing:-.03em;line-height:1.12;margin:32px 0 16px}
h1{font-size:clamp(34px,6vw,64px)}h2{font-size:32px}
h3{font-size:22px}h4,.eyebrow{font-size:13px;color:#0b705c;letter-spacing:.08em;text-transform:uppercase}
.eyebrow{margin-top:42px;font-weight:700}.lead{font-size:19px}
.scroll{overflow:auto}table{width:100%;border-spacing:0;font:14px/1.4 system-ui;
font-variant-numeric:tabular-nums;white-space:nowrap}
th,td{text-align:left;padding:11px 9px;border-bottom:1px solid #d6dfdd}
th{background:#e2ece9}tr:hover{background:#edf4ef}
.map{max-height:580px;background:white;border-radius:12px}
article{display:none;scroll-margin-top:70px}article:target{display:block}
body:has(article:target) main{display:none}
.step{padding:10px clamp(12px,3vw,30px) 25px;background:white;margin:22px 0;
border-radius:14px;border:1px solid #d6dfdd;border-top:4px solid #097763}
details{padding:12px 0;border-bottom:1px solid #d6dfdd}
pre{white-space:pre-wrap;overflow-wrap:anywhere;line-height:1.55;background:#eef2f1;padding:16px;
border-radius:8px;font-size:14px}
.grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(320px,100%),1fr));gap:16px}
.grid>div{min-width:0}
@media print{nav,.map{display:none}body main,article.walk{display:block!important}article.walk{break-before:page}}
"""


def render(result, rows, meta):
    calls = {r["label"]: r for r in rows}
    nodes = result["nodes"]
    html = ['<!doctype html><html lang="en"><meta charset="utf-8">',
            '<meta name="viewport" content="width=device-width, initial-scale=1">',
            f'<title>RainBox · Prompt search</title><style>{STYLE}</style>',
            '<body id="top"><nav><a href="#top">RainBox / Overview</a>']
    for rank, i in enumerate(result["best"], 1):
        html.append(f'<a href="#rank{rank}">Walk {rank} · #{i}</a>')
    html.append('<a href="#all">All calls</a></nav><main>')
    html.append(overview(result, calls, meta))
    html.append("</main>")
    for rank, i in enumerate(result["best"], 1):
        html.append(walkthrough(rank, nodes[i], result, calls))
    for n in nodes:
        html.append(f'<article id="n{n["id"]}"><h2>Prompt #{n["id"]}</h2>')
        html.append(" → ".join(point(a["id"]) for a in path(nodes, n)))
        html.append(step(n, result, calls, validation=True))
        html.append("</article>")
    html.append('<article id="all"><h2>Every model call in execution order</h2>')
    for i, row in enumerate(rows, 1):
        html.append(details(f'{i} · {row["label"]}', pretty(row)))
    return "".join(html) + "</article></body></html>"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("directory", type=Path)
    folder = parser.parse_args().directory
    result = tree.run(folder)
    rows = [json.loads(s) for s in (folder / "calls.jsonl").read_text().splitlines()]
    meta = json.loads((folder / "model.json").read_text())
    (folder / "report.html").write_text(render(result, rows, meta), encoding="utf-8")
