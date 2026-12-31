"""Answer strategies chosen once when creating an assistant room."""

STATE_MODES = ("state", "state_guard", "state_review")
ANSWER_MODES = ("loop", "plan", "both", *STATE_MODES)
LABELS = {
    "loop": "Loop",
    "plan": "Plan",
    "both": "Both (A/B)",
    "state": "Loop + State",
    "state_guard": "Loop + Guarded State",
    "state_review": "Loop + Reviewed State",
}
HELP = {
    "loop": "Decide one step at a time.",
    "plan": "Plan the reads first, then answer.",
    "both": "Compare two replies and vote before seeing which is which.",
    "state": "Keep selected user statements across turns in this room.",
    "state_guard": "Check what to remove or replace. Hold questions and quotes.",
    "state_review": "Ask the model to review every proposed change.",
}
