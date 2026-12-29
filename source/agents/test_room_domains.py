"""Synthetic room prompts, scored without calling a model."""
import pytest
from pydantic import ValidationError

from agents import room_domains as rd


def _scores(*ratings):
    return rd.Scores(scores=[
        rd.Score(index=i, support=a, centrality=b, specificity=c, distinctiveness=d, intent=e)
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
    proposals = rd.Candidates(tone="-", candidates=names)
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
            return schema(tone="-", candidates=["dialogue", " Dialogue ", "improv",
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
            return schema(tone="-", candidates=["route\nplanning", "trains", "maps", "lodging", "fares"])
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
            return schema(tone="-", candidates=first)
        if caller == rd.ALTERNATIVE_CALLER:
            return schema(tone="-", candidates=other)
        assert caller == rd.SCORE_CALLER
        lines = prompt["user"].split("\n\n", 1)[0].splitlines()[1:]
        expected = first + ["platform transfers", new]
        assert lines == [f"{i}. {label}" for i, label in enumerate(expected, 1)]
        return _scores((4,) * 5, *[(2,) * 5] * 5, (5,) * 5)

    result = rd.classify("Plan a rail journey.", call)
    assert result["primary_domain"] == new
    assert result["secondary_domains"] == ["rail routes"]
    assert len(result["domain_fits"]) == 7


def test_two_full_lists_are_scored_without_truncating_the_second():
    names = [f"topic {i}" for i in range(16)]
    scores = _scores(*[(2,) * 5] * 15, (5,) * 5)
    replies = iter([rd.Candidates(tone="-", candidates=names[:8]),
                    rd.Candidates(tone="-", candidates=names[8:]), scores])
    result = rd.classify("Organize a catalog.", lambda *args: next(replies))
    assert result["primary_domain"] == names[-1]
    assert len(result["domain_fits"]) == 16


@pytest.mark.parametrize("first,second,label,expected", [
    ("Spooky", "spooky", "lighthouse mystery", "Spooky"),
    ("spooky", "spooky", "SPOOKY lighthouse mystery", None),
    ("spooky", "eerie", "lighthouse mystery", None),
    ("-", "-", "lighthouse mystery", None),
    ("grim", "grim", "lighthouse mystery", None),
    ("spook", "spook", "lighthouse mystery", None),
])
def test_shared_tone_qualifies_the_winner_without_changing_scores(first, second, label, expected):
    room = "Tell a story about a lighthouse. Make it spooky!"
    replies = iter([rd.Candidates(tone=first, candidates=[label, "coastal ghosts", "ships"]),
                    rd.Candidates(tone=second, candidates=["ships", "fog", "isolation"]),
                    _scores((5,) * 5, *[(3,) * 5] * 4)])
    result = rd.classify(room, lambda *args: next(replies))
    assert result.get("primary_tone") == expected
    assert result["primary_domain"] == label
    assert result["domain_fits"][0]["score"] == 10
    assert rd.classify(room, lambda *args: pytest.fail("unexpected call"), result) == result


def test_no_tone_when_all_scores_are_negative():
    proposals = rd.Candidates(tone="eerie", candidates=list("abcde"))
    replies = iter([proposals, proposals, _scores(*[(2,) * 5] * 5)])
    result = rd.classify("Tell an eerie story.", lambda *args: next(replies))
    assert not result["primary_domain"]
    assert "primary_tone" not in result


def test_failed_alternative_call_does_not_cache_a_partial_result():
    def failed(prompt, schema, caller):
        if caller == rd.CANDIDATE_CALLER:
            return schema(tone="-", candidates=list("abcde"))
        assert caller == rd.ALTERNATIVE_CALLER
        raise RuntimeError("model diagnostic")

    assert rd.classify("test", failed) == {"error": "alternatives"}


def test_failed_pass_does_not_choose_unscored_labels_or_save_exception_text():
    def failed(prompt, schema, caller):
        if schema is rd.Candidates:
            return schema(tone="-", candidates=list("abcde"))
        raise RuntimeError("model diagnostic")

    assert rd.classify("test", failed) == {"error": "scores"}
    repeated = rd.Candidates(tone="-", candidates=["a"] * 5)
    assert rd.classify("test", lambda *args: repeated) == {"error": "candidates"}
