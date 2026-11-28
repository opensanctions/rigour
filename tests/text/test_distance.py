import pytest

from rigour.text.distance import (
    is_levenshtein_plausible,
    jaro,
    jaro_winkler,
    levenshtein,
    levenshtein_similarity,
)


@pytest.mark.parametrize(
    "a,b,expected",
    [
        ("foo", "foo", 0),
        ("foo", "bar", 3),
        ("bar", "bra", 2),
        ("foo", "foobar", 3),
        ("foo", "Foo", 1),
    ],
)
def test_levenshtein(a: str, b: str, expected: int):
    assert levenshtein(a, b) == expected


def test_jaro_winkler():
    assert jaro_winkler("foo", "foo") == 1.0
    assert jaro_winkler("foo", "foox") > 0.9
    assert jaro_winkler("foo", "foox") < 1.0
    assert jaro_winkler("abc", "xyz") == 0.0
    low = jaro_winkler("bush", "haswani", cutoff=0.0)
    assert 0.0 < low <= 0.6
    assert jaro_winkler("bush", "haswani") == 0.0


def test_jaro():
    assert jaro("foo", "foo") == 1.0
    assert jaro("martha", "marhta") < jaro_winkler("martha", "marhta")
    assert jaro("abc", "xyz") == 0.0
    low = jaro("bush", "haswani", cutoff=0.0)
    assert 0.0 < low <= 0.6
    assert jaro("bush", "haswani") == 0.0


def test_levenshtein_similarity():
    assert levenshtein_similarity("foo", "foo") == 1.0
    assert levenshtein_similarity("foo", "xxx") == 0.0
    assert levenshtein_similarity("", "") == 0.0
    assert levenshtein_similarity("banana", "banao", max_percent=0.5) > 0.5
    assert levenshtein_similarity("banana", "banao", max_percent=0.5) < 1.0
    assert levenshtein_similarity("banana", "banao", max_percent=0.2) == 0.0

    assert levenshtein_similarity("banana bread", "banana bone") == 0.0
    assert levenshtein_similarity("banana bread", "banana browd") > 0.7
    assert levenshtein_similarity("banana bread", "banana browd") < 1.0


def test_compare_levenshtein():
    assert levenshtein_similarity("John Smith", "John Smith") == 1.0
    johnny = levenshtein_similarity("John Smith", "Johnny Smith", max_percent=0.5)
    assert johnny < 1.0
    assert johnny > 0.5
    johnathan = levenshtein_similarity("John Smith", "Johnathan Smith", max_percent=0.2)
    assert johnathan == 0.0
    johnathan = levenshtein_similarity(
        "John Smith", "Johnathan Smith", max_percent=0.5, max_edits=6
    )
    assert johnathan < 1.0
    assert johnathan > 0.0
    assert levenshtein_similarity("John Smith", "Fredrick Smith") < 0.5


@pytest.mark.parametrize(
    "a,b,expected",
    [
        ("John Smith", "John Smith", True),
        ("Rotenberg", "Rothenberg", True),
        ("Rotenberg", "Rothenburg", True),
        ("Rotenberg", "Rothenburgy", False),
        ("Oleg", "Olga", False),
        ("John", "Johnny", False),
        # TODO: flip this via lists?
        ("Alexandra", "Alexander", True),
    ],
)
def test_is_levenshtein_plausible(a: str, b: str, expected: bool):
    assert is_levenshtein_plausible(a, b) is expected
