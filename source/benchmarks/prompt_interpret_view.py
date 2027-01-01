"""Render a self-contained side-by-side inspection page from the recorded experiments."""
import argparse
from html import escape
from pathlib import Path

from benchmarks import prompt_interpret as study
from benchmarks import prompt_interpret_judges as other
from benchmarks import prompt_interpret_followup as followup

TITLES = ["Memory across rooms", "Why PlanExe exists", "Review records",
          "Simulated conversations", "Chat compaction", "Evidence across turns"]
STYLE = """
*{box-sizing:border-box}
body{margin:0;background:#f6f5f0;color:#142927;font:16px/1.53 system-ui,sans-serif}
main{max-width:1120px;padding:24px;margin:auto}
header{background:#123a38;color:#fcfaf1;padding:30px;border-radius:12px}
h1,h2{font:normal clamp(28px,4vw,47px)/1.1 Georgia,serif;margin:12px 0}
h2{font-size:30px}h3{margin:0 0 8px}p{margin:8px 0 14px}
small,summary{font:600 13px/1.5 system-ui;color:#006554}header small{color:#a7e8d2}
a{color:inherit}nav{display:flex;flex-wrap:wrap;gap:12px;margin:18px 0}
nav a{background:#e2ebe5;padding:7px 12px;border-radius:7px;font-size:14px}
section{margin:26px 0;padding-top:22px;border-top:1px solid #becdc6}
.grid{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,310px),1fr));gap:14px}
article{background:white;border:1px solid #d5dad3;border-radius:10px;padding:18px}
details{margin:12px 0;background:#e8eee8;padding:12px;border-radius:8px}
summary{cursor:pointer}blockquote{margin:12px 0;color:#854409;font:21px/1.3 Georgia,serif}
pre{white-space:pre-wrap;overflow-wrap:anywhere;font:15px/1.55 system-ui}
table{width:100%;margin:12px 0;border-collapse:collapse;font-variant-numeric:tabular-nums}
th,td{text-align:left;padding:6px;border-bottom:1px solid #d5dad3}
@media(max-width:640px){main{padding:10px}table{font-size:12px}th,td{padding:3px}}
"""


def details(label, text):
    return f"<details><summary>{escape(label)}</summary><pre>{escape(text)}</pre></details>"


def comparison(title, prompts, answers, check):
    names = list(check["violations"])
    cards = []
    for name in names:
        answer = answers[name]
        errors = ", ".join(check["violations"][name])
        cards.append(f"""<article><small>{escape(name)} · {len(prompts[name].split())} prompt words</small>
        <blockquote>“{escape(answer['quote'])}”</blockquote><p>{escape(answer['reading'])}</p>
        <small>Alternative</small><p>{escape(answer['alternative'])}</p>
        {details("System prompt", prompts[name])}<small>{escape(errors or 'Quote and length checks passed')}</small>
        </article>""")
    rows = []
    for axis in [*study.RUBRIC, "Total"]:
        cells = []
        for order in check["grades"]:
            for name in names:
                scores = order[name]
                cells.append(str(sum(scores.values()) if axis == "Total" else scores[axis]))
        rows.append(f"<tr><td>{axis.title()}</td><td>" + "</td><td>".join(cells) + "</td></tr>")
    headers = "".join(f"<th>{escape(name)}</th>" for name in names * 2)
    return f"""<h3>{escape(title)} · {escape(check['winner'])}</h3>
    <div class="grid">{''.join(cards)}</div>
    <details><summary>Gemma ratings in both orders</summary><table>
    <tr><th></th><th colspan="2">Left first</th><th colspan="2">Right first</th></tr>
    <tr><th>Criterion</th>{headers}</tr>{''.join(rows)}</table></details>"""


def render():
    pilot = study.replay(study.FIXTURES / "interpret_pilot.json")
    chain = study.ab.replay(study.FIXTURES / "interpret_chain.json", require_mode=study.CHAIN,
                            runner=study.experiment)
    votes = other.replay(study.FIXTURES / "interpret_decisions.jsonl")
    nav = "".join(f'<a href="#p{i}">{i+1} · {title}</a>' for i, title in enumerate(TITLES))
    blocks = [f"""<!doctype html><html lang="en"><meta charset="utf-8">
    <meta name="viewport" content="width=device-width, initial-scale=1">
    <title>RainBox · Prompt revisions</title><style>{STYLE}</style><main id="top">
    <header><small>RAINBOX &nbsp; / &nbsp; EXPERIMENTS 3–5 &nbsp; / &nbsp; GEMMA 4 E4B</small>
    <h1>What changed after each rewrite?</h1>
    <p>The selection run kept {escape(pilot['survivor'])}. The diagnostic chain carried every rewrite
    forward to SP5, even after losses. Both runs share the first two comparisons.</p>
    <p>Each heading gives Gemma’s verdict across both orders. Open a card for its prompt.
    Interpretations are model hypotheses about the prose.</p></header><nav>{nav}</nav>"""]
    for i, passage in enumerate(study.passages()):
        blocks.append(f'<section id="p{i}"><small>PASSAGE {i+1} / 6 · <a href="#top">Back to top</a></small>'
                      f'<h2>{TITLES[i]}</h2>' + details("Source passage", passage))
        for label, result in (("Selection", pilot), ("Diagnostic chain", chain)):
            if result is chain and i < 2:
                continue
            if i == 0:
                row = result["initial"]
                checks = [row["vote"]]
                label = f"From scratch · {row['start']} became SP1"
            elif i == 5:
                row = result["holdout"]
                checks = row["checks"].values()
            else:
                row = result["rounds"][i-1]
                checks = row["checks"].values()
                label += f" · {row['parent']} → {row['child']}"
                review = "\n\n".join(f"{k.title()} — {v}" for k, v in row["revision"].items() if k != "prompt")
                blocks.append(details(f"{label} · What the improver predicted", review))
            for check in checks:
                blocks.append(comparison(label, result["prompts"], row["answers"], check))
        if i == 5:
            probe = followup.replay(study.FIXTURES / "interpret_followup.json")
            blocks.append(comparison("Exploratory follow-up", chain["prompts"],
                                     probe["answers"], probe["check"]))
        for (case, model, _), v in votes.items():
            if i == {"revision": 1, "holdout": 5}[case]:
                text = f"{model} · Selection run · Likert {v['likert']} · Direct vote at 0.8 {v['gated_direct']}"
                blocks.append(f"<p>{escape(text)}</p>")
        blocks.append("</section>")
    return "".join(blocks) + "</main></html>"


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    html = render()
    with args.output.open("x", encoding="utf-8") as file:
        file.write(html)
