"""Local notebook for frozen A/B comparisons. Escape all passage and answer text."""
from collections import Counter

from benchmarks.prompt_lab.prompt_pairwise import AXES, MODELS, OPTIONS, TASK, choice, decide, elo
from benchmarks.prompt_lab.prompt_three import fitness
from benchmarks.prompt_lab.prompt_tree_view import STYLE, block, details, pretty, table


def top(probs):
    return f"{choice(probs)} · {max(probs.values()):.1%}"


def outcome(game):
    return "no result" if game["actual"] is None else f'A share {game["actual"]:.0%}'


def exchange(i, match, votes):
    pair = match.get("pair")
    labels = [f"#{n}" for n in pair] if pair else ["control A", "control B"]
    text = block(match["text"]) + '<div class="grid">' + "".join(
        f"<div><b>{side} · {label}</b>{block(answer)}</div>"
        for side, label, answer in zip("AB", labels, match["outputs"])) + "</div>"
    for model in MODELS:
        first = votes[model, i, False]
        second = votes.get((model, i, True))
        if second:
            resolved = decide(first, second)
            grid = table(["Question", "Original order", "Swapped order", "After mapping back"], [
                [k, top(first[k]), top(second[k]), resolved[k]] for k in AXES])
        else:
            grid = table(["Question", "Identical answers"], [[k, top(first[k])] for k in AXES])
        text += f"<h4>{model}</h4>" + grid + details("All probabilities", pretty([first, second] if second else [first]))
    return text


def render(result, matches, votes, raw, gated):
    firm, diagnostic = elo(gated), elo(raw)
    accepted = sum(g["actual"] is not None for g in gated)
    n = len(raw)
    counted = sum(g["actual"] is not None for g in raw)
    title = "Can the judges separate these answers?"
    nodes = {node["id"]: node for node in result["nodes"]}
    batch = list(dict.fromkeys(g["passage"] for g in raw))
    html = ['<!doctype html><html lang="en"><meta charset="utf-8">',
            '<meta name="viewport" content="width=device-width, initial-scale=1">',
            f'<title>RainBox · Paired comparisons</title><style>{STYLE}section{{scroll-margin-top:76px}}</style>',
            '<body><nav><a href="#ratings">Ratings</a><a href="#bias">Order effects</a>'
            '<a href="#controls">Controls</a><a href="#games">Matches</a></nav>',
            '<section id="ratings"><div class="eyebrow">RainBox · Frozen answers · D1 and D3</div>',
            f'<h1>{title}</h1><p class="lead">{accepted} of {n} matches cleared the confidence rule. '
            f'With the confidence check removed, {counted} had enough consistent votes.</p>']
    if not accepted:
        html.append("<p><b>No qualifying match. The starting rating of 1500 is unchanged.</b></p>")
    html.append(table(["Prompt", "Gemma /30", "Elo · 80% minimum", "Diagnostic Elo", "Diagnostic matches"], [
        [f"#{i}", f"{fitness(nodes[i], batch):g}", f"{firm[i]:.1f}", f"{diagnostic[i]:.1f}",
         sum(i in g["pair"] and g["actual"] is not None for g in raw)]
        for i in sorted(firm, key=lambda x: (-firm[x], -diagnostic[x], x))]))
    html.append(details("Read the candidate prompts, hidden from both judges", "".join(
        f"<b>#{i}</b>"+block(nodes[i]["prompt"]) for i in firm)))
    html.append(details("How a match counts", "<p>Each judge sees both orders. A vote counts when both orders "
        "favor the same answer or both say tie. Garbage and order changes earn no points and leave the denominator. "
        "The confidence rule also requires the chosen probability to reach 80% both times.</p>"
        "<p>A judge needs four usable questions. Average its points (1 for A, ½ for tie, 0 for B), then average "
        "eligible judges equally. Each passage updates Elo simultaneously for all pairs with K = 32. "
        "Diagnostic Elo skips the confidence rule. Gemma’s earlier scores are shown for comparison only.</p>"
        +block(TASK)+table(["Criterion","Question"], AXES.items())+pretty(OPTIONS)))
    html.append('</section><section id="bias"><h2>Did answer order matter?</h2>'
                '<p>Counts below exclude controls. A position preference counts as an order change when the answers swap.</p>')
    rows = []
    for model in MODELS:
        tally = Counter(x for g in raw for x in g["cards"][model].values())
        strong = sum(v in ("A", "B", "tie") for g in gated for v in g["cards"][model].values())
        rows.append([model, n*len(AXES), tally["A"]+tally["B"], tally["tie"], tally["garbage"],
                     tally["unstable"], tally["abstain"], strong])
    html.append(table(["Judge","Paired votes","Same winner","Tie","Garbage","Changed","No top choice","Usable at 80%"], rows))
    side_counts = []
    for model in MODELS:
        for axis in AXES:
            picks = Counter(choice(card[axis]) for (m, i, _), card in votes.items()
                            if m == model and "pair" in matches[i])
            same = sum(g["cards"][model][axis] in ("A", "B") for g in raw)
            side_counts.append([model, axis, *[picks[k] for k in OPTIONS], same])
    html.append(details("First or second position by question", "<p>Raw choices count each presentation. "
                        "Same winner counts pairs where both presentations select the same answer.</p>"
                        +table(["Judge", "Question", "First", "Second", "Tie", "Garbage", "Same winner"], side_counts)))
    html.append('</section><section id="controls"><h2>Checks on the judges</h2>'
                '<p>These are excluded from Elo. Identical inputs only need one presentation.</p>')
    for i, m in enumerate(matches):
        if "pair" in m:
            continue
        target = {"identical":"tie", "unusable":"garbage", "fabrication":"A"}[m["passage"]]
        counts = []
        for model in MODELS:
            first = votes[model, i, False]
            second = votes.get((model, i, True))
            labels = decide(first, second) if second else {k: choice(v) for k, v in first.items()}
            counts.append(f"{model} {list(labels.values()).count(target)}/{len(AXES)}")
        html.append(details(f'{m["passage"].title()} · expected {target} · '+", ".join(counts), exchange(i, m, votes)))
    html.append('</section><section id="games"><h2>Inspect the matches</h2>'
                '<p>Open a match for the source, complete answers and votes in both orders. '
                'Only the last column of each ballot maps the swapped labels back to the original answers.</p>')
    played = ((i, m) for i, m in enumerate(matches) if "pair" in m)
    for (i, m), game, qualified in zip(played, raw, gated, strict=True):
        a, b = m["pair"]
        title = f'Passage {m["passage"]} · A #{a} vs B #{b} · 80% rule {outcome(qualified)} · diagnostic {outcome(game)}'
        counts = []
        for model in MODELS:
            c = Counter(game["cards"][model].values())
            eligible = c["A"] + c["B"] + c["tie"] > len(AXES) // 2
            counts.append([model, c["A"], c["B"], c["tie"], c["garbage"], c["unstable"],
                           "yes" if eligible else "no"])
        summary = table(["Judge", "A", "B", "Tie", "Garbage", "Changed", "Used in diagnostic Elo"], counts)
        html.append(details(title, summary + exchange(i, m, votes)))
    return "".join(html) + "</section></body></html>"
