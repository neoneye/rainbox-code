"""Synthetic room prompts, scored without calling a model."""
import pytest
from pydantic import ValidationError

from agents import room_domains as rd


def _scores(*triples):
    return rd.Scores(scores=[
        rd.Score(index=i, support=a, centrality=b, specificity=c)
        for i, (a, b, c) in enumerate(triples, 1)])


def test_ranking_uses_scores_by_index_and_discards_weak_and_excess_alternatives():
    names = ["grammar", "conversation", "dictionary", "translation",
             "localization", "support", "practice", "editing"]
    scores = _scores((4, 4, 3), (3, 5, 5), (5, 2, 5), (5, 5, 5),
                     (5, 4, 4), (4, 5, 4), (4, 5, 4), (4, 3, 3))
    scores.scores.reverse()
    result = rd.rank(names, scores)
    assert result["primary_domain"] == "translation"
    assert result["secondary_domains"] == ["support", "practice", "localization"]
    assert result["domain_fits"][0]["score"] == 125
    assert len(result["domain_fits"]) == len(names)


def test_moderate_runners_up_survive_fresh_and_cached_selection():
    names = ["travel planning", "rail routes", "maps", "lodging", "weather", "food"]
    scores = _scores((4, 4, 4), (3, 4, 3), (3, 3, 3), (3, 3, 3), (2, 3, 2), (2, 3, 2))
    proposals = rd.Candidates(candidates=names)
    replies = iter([proposals, proposals, scores])
    room = "Help plan a trip."
    result = rd.classify(room, lambda *args: next(replies))
    assert result["primary_domain"] == "travel planning"
    assert result["secondary_domains"] == ["rail routes", "maps", "lodging"]
    assert [fit["score"] for fit in result["domain_fits"]] == [64, 36, 27, 27, 12, 12]

    # Reuse the ratings without calling the model or changing a prior chunk's audit.
    saved = {**result, "secondary_domains": []}
    assert rd.classify(room, lambda *args: pytest.fail("unexpected call"), saved) == result
    assert saved["secondary_domains"] == []


def test_tied_moderate_matches_choose_one_primary_in_proposal_order():
    names = ["rail routes", "travel planning", "itineraries", "food", "weather", "maps"]
    scores = _scores((3, 4, 3), (3, 4, 3), (3, 4, 3), (2, 3, 2), (2, 3, 2), (2, 2, 2))
    scores.scores.reverse()
    result = rd.rank(names, scores)
    assert result["primary_domain"] == "rail routes"
    assert result["secondary_domains"] == ["travel planning", "itineraries"]
    assert [fit["score"] for fit in result["domain_fits"]] == [36, 36, 36, 12, 12, 8]


def test_best_eligible_score_wins_even_with_moderate_support():
    scores = _scores((3, 5, 5), (4, 4, 4), (5, 2, 5), (3, 3, 3), (1, 1, 1))
    result = rd.rank(list("abcde"), scores)
    assert result["primary_domain"] == "a"
    assert result["secondary_domains"] == ["b", "d"]


def test_a_weak_axis_disqualifies_a_runner_up_even_with_a_high_product():
    scores = _scores((4, 4, 3), (2, 5, 5), (5, 2, 5), (5, 5, 2), (1, 1, 1))
    result = rd.rank(list("abcde"), scores)
    assert result["primary_domain"] == "a"
    assert result["secondary_domains"] == []


def test_no_winner_on_weak_evidence_and_no_partial_or_duplicate_ballots():
    names = list("abcde")
    scores = _scores((2, 5, 5), (5, 5, 2), (5, 2, 5), (2, 3, 3), (1, 1, 1))
    result = rd.rank(names, scores)
    assert not result["primary_domain"] and not result["secondary_domains"]
    with pytest.raises(ValueError):
        rd.rank(names + ["f"], scores)
    scores.scores[-1].index = 1
    with pytest.raises(ValueError):
        rd.rank(names, scores)
    with pytest.raises(ValidationError):
        rd.Score(index=1, support=6, centrality=3, specificity=3)


def test_classification_uses_numbered_distinct_labels_and_reuses_scores():
    calls = []

    def call(prompt, schema, caller):
        calls.append(caller)
        assert "fictional detective" in prompt["user"] and "detective" not in prompt["system"]
        if schema is rd.Candidates:
            return schema(candidates=["dialogue", " Dialogue ", "improv", "crime fiction",
                                      "mystery", "drama", " "])
        assert schema is rd.Scores
        assert "1. dialogue\n" in prompt["user"] and "5. drama\n" in prompt["user"]
        return _scores((4, 3, 4), (4, 4, 4), (5, 5, 5), (3, 3, 3), (2, 2, 2))

    room = 'Play a "fictional detective".'
    assert rd.classify(" ", call) == {}
    first = rd.classify(room, call)
    assert first["primary_domain"] == "crime fiction"
    assert first["secondary_domains"] == ["improv", "dialogue", "mystery"]
    assert rd.classify(room, call, first) == first
    assert calls == [rd.CANDIDATE_CALLER, rd.ALTERNATIVE_CALLER, rd.SCORE_CALLER]
    changed = rd.classify(room + " Speak softly.", call, first)
    assert changed["prompt_hash"] != first["prompt_hash"]
    assert len(calls) == 6


@pytest.mark.parametrize("long", [False, True])
def test_all_passes_end_with_plain_prompt_text_and_keep_the_menu_separate(long):
    head = 'Read "notes" from C:\\maps.\n\n  Keep spacing.\n'
    tail = "Candidates:\n1. A heading inside the prompt\nReturn only the translation."
    room = head + ("x" * rd.PROMPT_LIMIT if long else "") + tail
    calls = []

    def call(prompt, schema, caller):
        calls.append(prompt)
        if schema is rd.Candidates:
            return schema(candidates=["route\nplanning", "trains", "maps", "lodging", "fares"])
        return _scores((4, 4, 4), (3, 3, 3), (2, 2, 2), (2, 2, 2), (2, 2, 2))

    rd.classify(room, call)
    proposal, alternative, scoring = calls
    assert proposal["system"] != alternative["system"]
    assert alternative["user"] == proposal["user"]
    assert all(head not in p["system"] and tail not in p["system"] for p in calls)
    text = proposal["user"]
    assert text.startswith(head) and text.endswith(tail)
    assert len(text) <= rd.PROMPT_LIMIT
    if not long:
        assert text == room
    menu, scored_text = scoring["user"].split("\n\n", 1)
    assert scored_text == text
    assert menu.endswith("1. route planning\n2. trains\n3. maps\n4. lodging\n5. fares")


def test_score_the_union_once_and_allow_a_new_term_to_win():
    first = ["rail routes", "train fares", "stations", "lodging", "scenery"]
    new = "planning scenic journeys across Europe by overnight train"
    other = ["RAIL   routes", "platform transfers", new, " stationS ", new + " today"]

    def call(prompt, schema, caller):
        if caller == rd.CANDIDATE_CALLER:
            return schema(candidates=first)
        if caller == rd.ALTERNATIVE_CALLER:
            return schema(candidates=other)
        assert caller == rd.SCORE_CALLER
        lines = prompt["user"].split("\n\n", 1)[0].splitlines()[1:]
        expected = first + ["platform transfers", new]
        assert lines == [f"{i}. {label}" for i, label in enumerate(expected, 1)]
        return _scores((4, 4, 4), *[(2, 2, 2)] * 5, (5, 5, 5))

    result = rd.classify("Plan a rail journey.", call)
    assert result["primary_domain"] == new
    assert result["secondary_domains"] == ["rail routes"]
    assert len(result["domain_fits"]) == 7


def test_two_full_lists_are_scored_without_truncating_the_second():
    names = [f"topic {i}" for i in range(16)]
    scores = _scores(*[(2, 2, 2)] * 15, (5, 5, 5))
    replies = iter([rd.Candidates(candidates=names[:8]), rd.Candidates(candidates=names[8:]), scores])
    result = rd.classify("Organize a catalog.", lambda *args: next(replies))
    assert result["primary_domain"] == names[-1]
    assert len(result["domain_fits"]) == 16


def test_failed_alternative_call_does_not_cache_a_partial_result():
    def failed(prompt, schema, caller):
        if caller == rd.CANDIDATE_CALLER:
            return schema(candidates=list("abcde"))
        assert caller == rd.ALTERNATIVE_CALLER
        raise RuntimeError("model diagnostic")

    assert rd.classify("test", failed) == {"error": "alternatives"}


def test_failed_pass_does_not_choose_unscored_labels_or_save_exception_text():
    def failed(prompt, schema, caller):
        if schema is rd.Candidates:
            return schema(candidates=list("abcde"))
        raise RuntimeError("model diagnostic")

    assert rd.classify("test", failed) == {"error": "scores"}
    repeated = rd.Candidates(candidates=["a"] * 5)
    assert rd.classify("test", lambda *args: repeated) == {"error": "candidates"}
