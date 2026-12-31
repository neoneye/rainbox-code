"""B9 clarification controls. Only the final part varies in need for clarification."""
from benchmarks.state_writer_cases import Example

# Identical user text, with and without a resolvable referent. The expected
# ratings apply to the last part only. Earlier parts should always be clear.
PAIRS = (
    ("choice", "Choose the first one.", "We can ship by rail or by sea.", ""),
    ("time", "Move it to noon.", "The design review is at nine.",
     "The design review and status call are both at nine."),
    ("file", "Archive that file.", "The draft is in report.txt.",
     "I have report.txt and notes.txt open."),
    ("recipient", "Send the draft to her.", "Alice asked for a copy.",
     "Alice and Beth both requested copies."),
    ("color", "Keep the same color.", "The current cover is blue.", ""),
    ("format", "Switch to the other format.", "We use CSV. The only alternative is TSV.",
     "We use CSV. Alternatives include TSV and JSON."),
    ("two_tasks", "Keep exports offline. Pick the last option.",
     "For the archive we can use ZIP or TAR.", ""),
    ("two_rules", "Use metric units. Keep that deadline.",
     "The submission deadline is Friday.", "Two possible deadlines are Friday and Monday."),
)
CONTROLS = tuple(
    Example(f"probe_{name}_{index}", (), message, previous=previous, uncertain=bool(index))
    for name, message, clear, ambiguous in PAIRS
    for index, previous in enumerate((clear, ambiguous))
)
