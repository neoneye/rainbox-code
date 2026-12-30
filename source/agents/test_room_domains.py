"""Synthetic room prompts, scored without calling a model."""
import pytest
from pydantic import ValidationError

from agents import room_domains as rd


def _proposals(names):
    return rd.Candidates(observe1="The task concerns a subject.",
                         observe2="The task has a distinctive purpose.",
                         candidate_names=list(names))


def _scores(*ratings):
    return rd.Scores(scores=[
        rd.Score(index=i, supported=True, fitness=a, centrality=b, specificity=c,
                 distinctiveness=d, intent=e)
        for i, (a, b, c, d, e) in enumerate(ratings, 1)])


def test_ranking_uses_scores_by_index_and_discards_negative_and_excess_alternatives():
    names = ["grammar", "conversation", "dictionary", "translation",
             "localization", "support", "practice", "editing"]
    scores = _scores((4, 4, 3, 3, 3), (3, 5, 5, 1, 1), (5, 2, 5, 2, 1), (5, 5, 5, 5, 5),
                     (5, 4, 4, 4, 4), (4, 5, 4, 5, 5), (4, 5, 4, 4, 5), (1, 1, 1, 1, 1))
    scores.scores.reverse()
    result = rd.rank(names, scores)
    assert result["primary_domain"] == "translation"
    assert result["secondary_domains"] == ["support", "practice", "localization"]
    assert [f["score"] for f in result["domain_fits"]] == [10, 8, 7, 6, 2, 0, 0, -10]


@pytest.mark.parametrize("axis", range(5))
def test_each_rating_has_equal_weight_and_neutral_total_qualifies(axis):
    ratings = [[3] * 5 for _ in range(5)]
    for row, value in zip(ratings, range(1, 6)):
        row[axis] = value
    result = rd.rank(list("abcde"), _scores(*ratings))
    assert [f["score"] for f in result["domain_fits"]] == [2, 1, 0, -1, -2]
    assert result["primary_domain"] == "e"
    assert result["secondary_domains"] == ["d", "c"]


def test_neutral_ties_are_drawn_once_and_reused_until_reclassification(monkeypatch):
    names = ["travel planning", "rail routes", "maps", "lodging", "weather", "food"]
    proposals = _proposals(names)
    scores = _scores(*[(3,) * 5] * len(names))
    replies = iter([proposals, proposals, scores] * 2)
    draws = iter([list.reverse, lambda fits: None])
    monkeypatch.setattr(rd, "shuffle", lambda fits: next(draws)(fits))
    room = "Help plan a trip."
    result = rd.classify(room, lambda *args: next(replies))
    assert result["primary_domain"] == "food"
    assert result["secondary_domains"] == ["weather", "lodging", "maps"]
    assert rd.select_domains(result) == result
    assert rd.classify(room, lambda *args: pytest.fail("unexpected call"), result) == result
    fresh = rd.classify(room, lambda *args: next(replies))
    assert fresh["primary_domain"] == "travel planning"
    assert fresh["secondary_domains"] == ["rail routes", "maps", "lodging"]


def test_equal_totals_use_the_draw_even_when_individual_ratings_differ(monkeypatch):
    monkeypatch.setattr(rd, "shuffle", list.reverse)
    scores = _scores((3, 5, 5, 1, 2), (3, 3, 3, 4, 3), *[(1,) * 5] * 3)
    result = rd.rank(list("abcde"), scores)
    assert result["primary_domain"] == "b"
    assert result["secondary_domains"] == ["a"]


def test_no_winner_on_negative_totals_and_no_partial_or_duplicate_ballots():
    names = list("abcde")
    scores = _scores(*[(2,) * 5] * len(names))
    result = rd.rank(names, scores)
    assert not result["primary_domain"] and not result["secondary_domains"]
    with pytest.raises(ValueError):
        rd.rank(names + ["f"], scores)
    scores.scores[-1].index = 1
    with pytest.raises(ValueError):
        rd.rank(names, scores)
    with pytest.raises(ValidationError):
        _scores((3, 3, 3, 6, 3), *[(3,) * 5] * 4)


def test_classification_uses_numbered_distinct_labels_and_reuses_scores():
    calls = []

    def call(prompt, schema, caller):
        calls.append(caller)
        assert "fictional detective" in prompt["user"] and "detective" not in prompt["system"]
        if schema is rd.Candidates:
            return _proposals(["dialogue", " Dialogue ", "improv",
                               "crime fiction", "mystery", "drama", " "])
        assert schema is rd.Scores
        assert "1. dialogue\n" in prompt["user"] and "5. drama\n" in prompt["user"]
        return _scores((4, 3, 4, 3, 3), (4,) * 5, (5,) * 5, (3,) * 5, (2,) * 5)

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
            return _proposals(["route\nplanning", "trains", "maps", "lodging", "fares"])
        return _scores((4,) * 5, (3,) * 5, *[(2,) * 5] * 3)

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
            return _proposals(first)
        if caller == rd.ALTERNATIVE_CALLER:
            return _proposals(other)
        assert caller == rd.SCORE_CALLER
        lines = prompt["user"].split("\n\n", 1)[0].splitlines()[1:]
        expected = first + ["platform transfers", new]
        assert lines == [f"{i}. {label}" for i, label in enumerate(expected, 1)]
        return _scores((4,) * 5, *[(2,) * 5] * 5, (5,) * 5)

    result = rd.classify("Plan a rail journey.", call)
    assert result["primary_domain"] == new
    assert result["secondary_domains"] == ["rail routes"]
    assert len(result["domain_fits"]) == 7


def test_both_full_name_lists_fit_in_one_ballot():
    names = [f"topic {i}" for i in range(16)]
    scores = _scores(*[(2,) * 5] * 15, (5,) * 5)
    replies = iter([_proposals(names[:8]), _proposals(names[8:]), scores])
    result = rd.classify("Organize a catalog.", lambda *args: next(replies))
    assert result["primary_domain"] == names[-1]
    assert len(result["domain_fits"]) == 16


def test_both_observations_stay_out_of_scoring_and_saved_domains():
    first = rd.Candidates(observe1="A keeper investigates a disappearance.",
                          observe2="The foggy coast creates suspense.",
                          candidate_names=["Lighthouse mystery", "fog", "lost ship"])
    other = rd.Candidates(observe1="A ship vanishes near the lighthouse.",
                          observe2="The haunting adds a supernatural twist.",
                          candidate_names=["LIGHTHOUSE  mystery", "spooky keeper mystery",
                                           "coastal night watch"])
    proposals = iter([first, other])

    def call(prompt, schema, caller):
        if schema is rd.Candidates:
            return next(proposals)
        menu, source = prompt["user"].split("\n\n", 1)
        assert menu.splitlines()[1:] == [
            "1. Lighthouse mystery", "2. fog", "3. lost ship",
            "4. spooky keeper mystery", "5. coastal night watch"]
        assert source == room
        return _scores((4,) * 5, (2,) * 5, (2,) * 5, (5,) * 5, (3,) * 5)

    room = "Tell a spooky lighthouse mystery."
    result = rd.classify(room, call)
    assert result["primary_domain"] == "spooky keeper mystery"
    assert result["secondary_domains"] == ["Lighthouse mystery", "coastal night watch"]
    for key in ("observe1", "observe2"):
        assert key not in result
        assert all(key not in fit for fit in result["domain_fits"])
    assert rd.classify(room, lambda *args: pytest.fail("unexpected call"), result) == result


def test_saved_tags_stay_attached_to_the_original_domain():
    saved = {"primary_domain": "coastal mystery", "secondary_domains": [],
             "domain_tags": {"coastal mystery": ["spooky"]}, "domain_fits": [
                 {"domain": "coastal mystery", "tags": ["spooky"], "supported": True,
                  "fitness": 5, "centrality": 3, "specificity": 3,
                  "distinctiveness": 3, "intent": 3, "score": 2}]}
    assert rd.select_domains(saved) == saved


def test_support_only_gates_eligibility_and_never_changes_the_five_rating_score():
    votes = _scores((5,) * 5, (4,) * 5, (3,) * 5, (2,) * 5, (1,) * 5)
    votes.scores[0].supported = votes.scores[2].supported = False
    result = rd.rank(list("abcde"), votes)
    assert [f["score"] for f in result["domain_fits"]] == [10, 5, 0, -5, -10]
    assert result["primary_domain"] == "b"
    assert result["secondary_domains"] == []


def test_all_unsupported_candidates_are_visible_but_none_qualify():
    votes = _scores(*[(5,) * 5] * 5)
    for vote in votes.scores:
        vote.supported = False
    result = rd.rank(list("abcde"), votes)
    assert len(result["domain_fits"]) == 5
    assert not result["primary_domain"] and not result["secondary_domains"]
    assert rd.select_domains(result) == result


def test_old_five_rating_results_keep_numeric_support_and_primary_tone():
    saved = {"primary_domain": "coastal mystery", "secondary_domains": [],
             "primary_tone": "spooky", "domain_fits": [
                 {"domain": "coastal mystery", "support": 5, "centrality": 3,
                  "specificity": 3, "distinctiveness": 3, "intent": 3, "score": 2}]}
    assert rd.select_domains(saved) == saved


def test_proposal_schema_requires_two_observations_before_names():
    schema = rd.Candidates.model_json_schema()
    fields = ["observe1", "observe2", "candidate_names"]
    assert list(schema["properties"]) == fields
    assert schema["required"] == fields
    assert schema["properties"]["candidate_names"]["items"]["type"] == "string"
    for key in ("observe1", "observe2"):
        assert schema["properties"][key]["type"] == "string"
        proposal = _proposals(["rail journey"]).model_dump()
        with pytest.raises(ValidationError):
            rd.Candidates.model_validate({**proposal, key: ""})


def test_failed_alternative_call_does_not_cache_a_partial_result():
    def failed(prompt, schema, caller):
        if caller == rd.CANDIDATE_CALLER:
            return _proposals(list("abcde"))
        assert caller == rd.ALTERNATIVE_CALLER
        raise RuntimeError("model diagnostic")

    assert rd.classify("test", failed) == {"error": "alternatives"}


def test_failed_pass_does_not_choose_unscored_labels_or_save_exception_text():
    def failed(prompt, schema, caller):
        if schema is rd.Candidates:
            return _proposals(list("abcde"))
        raise RuntimeError("model diagnostic")

    assert rd.classify("test", failed) == {"error": "scores"}
    repeated = _proposals(["a"] * 5)
    assert rd.classify("test", lambda *args: repeated) == {"error": "candidates"}
