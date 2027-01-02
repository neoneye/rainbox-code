"""One follow-up per exploratory edit, then D3 for consequential score ties."""
from dataclasses import asdict
from itertools import combinations, groupby
import json
import random
from statistics import mean

from benchmarks.prompt_lab import prompt_pairwise as pairs
from benchmarks.prompt_lab import prompt_three as three
from llm.systemone import Bound, ask_model

D3 = "d3:4b"
D3_TARGET = Bound("http://127.0.0.1:11434", D3, provider="ollama")
FOLLOW = ("repair", "improve", "tiny", "hybrid")
MOVES = {
    "wild": ("Invent a wildly different psychological reading task. Change the analytical "
             "method and perspective. Retain the broad goal. Avoid copying the examples."),
    "improve": ("Use the diagnosis and criticism to improve how the prompt works on unfamiliar "
                "passages. Check those suggestions against the evidence before adopting them."),
}


def schedule(g, elite, nodes):
    """The caller appends and evaluates each node before advancing the generator."""
    rng = random.Random(2000 + g)
    if g == 1:
        yield "challenge", [0]
    for move, parent in (("generalize", elite[0]), ("wild", elite[1] if len(elite) > 1 else elite[0])):
        intermediate = len(nodes)
        yield move, [parent]
        follow = rng.choice(FOLLOW)
        parents = [intermediate]
        if follow == "hybrid":
            parents.append(rng.choice([p for p in elite if p != parent] or elite))
        yield follow, parents
    for j, pair in enumerate(combinations(elite, 2)):
        yield ("hybrid", "deduplicate")[(g + j) % 2], list(pair)
    yield "repair", [elite[-1]]
    yield "tiny", [elite[0]]


def invoke(body):
    if body["model"] != D3:
        return three.gen.ab.ollama("chat", body)
    answers, meta = ask_model(D3_TARGET.base_url, D3, body["state"], pairs.QUESTIONS,
                              deadline_s=120, max_state_chars=24000)
    # Journal failed ballots as well. Never spend an uncounted retry.
    response = dict(digest=meta["model_digest"], server=meta["server_version"],
                    probabilities={a.name: a.probabilities for a in answers if a.status == "ok"})
    reason = meta["reason"] or ("ok" if len(response["probabilities"]) == len(pairs.AXES) else "invalid")
    # The web runner also needs the original decision reply and whether a
    # request was sent. The journal keeps only the normalized ballot.
    decision = dict(sent=meta["sent"], reply=meta["reply"], reason=None if reason == "ok" else reason)
    return dict(message=dict(content=json.dumps(response)), done_reason=reason, decision=decision)


def share(first, second):
    """Mean probability of A winning with half credit for ties, balanced by order."""
    values = []
    for axis in pairs.AXES:
        if axis not in first or axis not in second:
            continue
        x, y = first[axis], second[axis]
        if any(v["garbage"] == max(v.values()) for v in (x, y)):
            continue
        def points(v, side):
            return (v[side] + 0.5 * v["tie"]) / (v["A"] + v["B"] + v["tie"])
        values.append((points(x, "A") + points(y, "B")) / 2)
    return mean(values) if len(values) > len(pairs.AXES) // 2 else None


def resolve(call, nodes, current, passages, progress):
    batch = current["batch"]
    ranked = sorted(current["evaluated"], key=lambda i: three.rank(nodes[i], batch), reverse=True)
    current["ranking"] = ranked
    current["tiebreaks"] = []
    start = 0
    for score, tied in groupby(ranked.copy(), key=lambda i: three.fitness(nodes[i], batch)):
        ids = sorted(tied)
        end = start + len(ids)
        if len(ids) > 1 and (start == 0 or start < 4 < end):
            progress(f"D3 tie at {score:g} for {ids}")
            games = []
            record = dict(ids=ids, score=score, games=games)
            current["tiebreaks"].append(record)
            for p in batch:
                for a, b in combinations(ids, 2):
                    ballots = []
                    for left, right in ((a, b), (b, a)):
                        state = dict(task=pairs.TASK, passage=passages[p],
                                     A=nodes[left]["tests"][str(p)]["answer"],
                                     B=nodes[right]["tests"][str(p)]["answer"])
                        body = dict(model=D3, state=state, questions=list(map(asdict, pairs.QUESTIONS)))
                        label = f"d3/g{current['generation']}/p{p}/A={left}/B={right}"
                        ballots.append(json.loads(call(label, body))["probabilities"])
                    games.append(dict(passage=p, pair=[a, b], actual=share(*ballots)))
            # Keep full precision in the journal. Fall back to brevity on numerical ties.
            ratings = pairs.elo(games)
            record["elo"] = {str(i): round(ratings[i], 6) for i in ids}
            ranked[start:end] = sorted(ranked[start:end], key=lambda i: -record["elo"][str(i)])
            progress(f"D3 Elo {record['elo']}")
        start = end
    return ranked[:4]
