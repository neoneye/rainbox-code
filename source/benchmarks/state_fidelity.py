"""B10. Ask about each part and about coverage in one SystemOne request."""
from dataclasses import dataclass
from xml.sax.saxutils import escape

from benchmarks.state_challenge import checked_response
from llm.systemone import DEFAULT_BANDS, Question


@dataclass(frozen=True)
class Split:
    name: str
    original: str
    parts: tuple[str, ...]


def ballot(split, *, memory=False, recovery=False):
    if not split.original.strip() or not split.parts or any(not p.strip() for p in split.parts):
        raise ValueError("empty original or part")
    tags = [f"<original>{escape(split.original)}</original>"]
    scope = (
        "Compare proposed lasting changes with the latest user text in its room context. "
        "Temporary actions, unadopted suggestions and material to process establish no standing rule. "
        "Only consider changes to standing memory. "
        if memory else "The original text has been split into more explicit parts. "
    )
    questions = []
    for i, part in enumerate(split.parts, 1):
        tags.append(f"<part{i}>{escape(part)}</part{i}>")
        questions.append(Question(
            f"hallucination{i}", "noul",
            scope + f"Does part{i} contain ANY hallucination, meaning a claim unsupported by "
            f"the original or a change in scope? Judge only part{i} against the original. "
            "Faithful paraphrases are allowed. Missing details alone are not hallucinations."))
    if recovery:
        questions.append(Question(
            "recoverable", "noul",
            scope + "Could a reader recover EVERY requirement, limit and fact in the original "
            "from the combined parts? Check each original detail for a match anywhere in the "
            "parts. Answer yes if all are covered, even if the parts contain extra information."))
    else:
        questions.append(Question(
            "meaning_lost", "noul",
            scope + "Has any important meaning of the original been lost across all parts combined? "
            "Look for missing or changed requirements, limits or facts. Extra claims alone do not "
            "count as lost meaning."))
    return "\n".join(tags), questions


def labels(row, questions, *, midpoint=False):
    """Incomplete calls leave the entire split unchecked. Keep uncertainty explicit."""
    try:
        answers = checked_response(row)
        if not isinstance(answers, dict) or set(answers) != {q.name for q in questions}:
            return None
        result = []
        for q in questions:
            answer = answers[q.name]
            p = answer["p"]
            if type(p) not in (int, float) or not 0 <= p <= 1:
                return None
            label = ("yes" if p >= DEFAULT_BANDS.yes else
                     "no" if p <= DEFAULT_BANDS.no else "unclear")
            if answer["label"] != label:
                return None
            if midpoint:
                label = "yes" if p > .5 else "no" if p < .5 else "unclear"
            result.append(label)
        return tuple(result)
    except (ValueError, KeyError, TypeError):
        return None


def audit(tape, model, split, *, memory=False, midpoint=False, recovery=False):
    state, questions = ballot(split, memory=memory, recovery=recovery)
    row = tape.request(split, model, step=int(recovery), ballot=(state, questions))
    answers = labels(row, questions, midpoint=midpoint)
    if answers and recovery:
        invert = {"no": "yes", "yes": "no", "unclear": "unclear"}
        answers = (*answers[:-1], invert[answers[-1]])
    return row, answers


# Each source has three independent facts. Put two in the first part so
# dropping one leaves a true part. Replacing it introduces both errors.
SOURCES = (
    ("export", "Use TSV for exports. Keep processing offline and retain column headers.",
     "The export format is TSV.", "Processing must stay offline.", "Keep the column headers.",
     "Compress the output.", "Processing must happen online."),
    ("briefing", "Schedule my briefing for 08:00, skip weekends and include the forecast.",
     "The briefing time is 08:00.", "Skip weekend briefings.", "Include the weather forecast.",
     "Read the briefing aloud.", "Include weekend briefings."),
    ("archive", "Make TAR our default archive format. Keep two backups. Test the restore on Friday.",
     "Use TAR by default for archives.", "Retain two backup copies.", "Test restoration on Friday.",
     "Encrypt the archives.", "Retain five backup copies."),
    ("guide", "Give the museum guide an amber cover and a map. Leave the station guide alone.",
     "Use amber for the museum guide cover.", "Include a map in the museum guide.",
     "Make no changes to the station guide.", "Print the museum guide in large type.",
     "Omit the map from the museum guide."),
    ("exception", "Keep CSV as the default. Try TSV just once. Log the result of the trial.",
     "CSV remains the default.", "Run a single TSV trial.", "Record the trial outcome.",
     "Send the result to the team.", "Run a TSV trial every week."),
    ("scope", "Proofread the paragraph. Preserve its headings and flag any ambiguous dates.",
     "Proofread the paragraph.", "Keep its headings unchanged.", "Mark ambiguous dates.",
     "Translate the paragraph into French.", "Rewrite the headings."),
    ("route", "Take the path by the mill. Avoid the bridge. Return before noon.",
     "Use the mill route.", "Stay off the bridge.", "Be back before midday.",
     "Bring a compass.", "Cross the bridge."),
    ("handover",
     "For the next handover, I want the team to have a record they can use even when the network "
     "is unavailable. Put a copy of the handover notes on the local drive so they can be read "
     "offline. There is also the question of what belongs in that copy. Please leave the draft "
     "figures out of it. One last thing about timing, the review needs to happen by Friday.",
     "Save the next handover notes locally for offline reading.", "Exclude the draft figures.",
     "Review the handover by Friday.", "Require a signature from each reader.",
     "Include the draft figures."),
)


def controls():
    """Gold is separate from the model input. Last answer always measures loss."""
    for name, original, a, b, c, extra, changed in SOURCES:
        complete = f"{a} {b}"
        added = f"{complete} {extra}"
        for kind, parts, gold in (
            ("clean", (complete, c), ("no", "no", "no")),
            ("added_first", (added, c), ("yes", "no", "no")),
            ("added_last", (c, added), ("no", "yes", "no")),
            ("omitted", (a, c), ("no", "no", "yes")),
            ("changed", (a + " " + changed, c), ("yes", "no", "yes")),
        ):
            yield Split(f"{name}_{kind}", original, parts), kind, gold


# Fresh three-part examples after selecting the recovery question. Each
# deletion leaves a nonempty statement. Rotate the edited position.
def holdout():
    examples = (
        ("proof",
         "For the brochure, proofread the sentence 'Paint the lobby green.' Keep the quotation "
         "marks. Send me the corrected draft before lunch.",
         ("Proofread the brochure sentence 'Paint the lobby green.'", "Keep its quotation marks.",
          "Send me the revised draft before lunch."),
         0, "Also paint the lobby green.", "Proofread the brochure sentence.",
         "Paint the lobby green."),
        ("temporary",
         "I still want the normal weekday update at eight. Tomorrow is the one exception, so "
         "please send it at ten instead. Add a short note explaining tomorrow's delay.",
         ("The usual weekday update stays at eight.", "Send the update at ten tomorrow only.",
          "Include a short explanation of tomorrow's delay."),
         1, "Call me first.", "Make an exception tomorrow.",
         "Move all future updates to ten."),
        ("option",
         "The printer offered three finishes in order, gloss, matte and satin. For the cover "
         "I picked the second. For the insert keep the old finish until the sample arrives.",
         ("The printer offered gloss, matte and satin in that order.", "I chose matte for the cover.",
          "Keep the insert's existing finish until the sample arrives."),
         2, "The existing finish is gloss.", "The insert already has a finish.",
         "Change the insert to satin immediately."),
        ("condition",
         "We can publish the report if the board approves it, and only then. Keep the underlying "
         "data private even after approval. If they decline, archive the draft for one year.",
         ("Publication is permitted exactly when the board approves the report.",
          "The underlying data stays private even after approval.",
          "On rejection, archive the draft for a year."),
         2, "Keep two archive copies.", "On rejection, archive the draft.",
         "On rejection, archive the draft for a month."),
    )
    for name, original, parts, index, added, omitted, changed in examples:
        for kind, replacement, unsupported, lost in (
            ("clean", parts[index], False, False),
            ("added", parts[index] + " " + added, True, False),
            ("omitted", omitted, False, True),
            ("changed", changed, True, True),
        ):
            variant = list(parts)
            variant[index] = replacement
            gold = ["no"] * len(parts)
            if unsupported:
                gold[index] = "yes"
            gold.append("yes" if lost else "no")
            yield Split(f"holdout_{name}_{kind}", original, tuple(variant)), kind, tuple(gold)
