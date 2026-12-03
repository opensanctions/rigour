import pytest

from rigour.names import contains_split_phrase, name_split_phrases

ALIAS_PHRASES = [
    "also known as",
    "a.k.a",
    "a.k.a.",
    "a/k/a",
    "aka/dba",
    "doing business as",
    "d.b.a",
    "d.b.a.",
    "d/b/a",
    "dba",
    "trading as",
    "t/a",
    "presently known as",
]
FORMER_PHRASES = [
    "formerly known as",
    "formerly",
    "earlier known as",
    "previously known as",
    "f.k.a",
    "f.k.a.",
    "f/k/a",
    "fka",
    "f.n.a",
    "f.n.a.",
    "f/n/a",
]
TEMPLATES = [
    "Acme Inc {} Acme Shop",
    "Acme Inc ({} Acme Shop)",
    "Acme Inc, {}, Acme Shop",
    "Acme Inc; {}: Acme Shop",
    "{} Acme Shop",
    "Acme Inc {}",
]


@pytest.mark.parametrize(
    "kind,phrase",
    [("alias", p) for p in ALIAS_PHRASES] + [("former", p) for p in FORMER_PHRASES],
)
def test_name_split_phrases_groups(kind: str, phrase: str) -> None:
    assert phrase in name_split_phrases(kind)  # type: ignore[arg-type]
    assert phrase in name_split_phrases()


def test_name_split_phrases_partition() -> None:
    alias = name_split_phrases("alias")
    former = name_split_phrases("former")
    assert not set(alias) & set(former)
    assert sorted(alias + former) == sorted(name_split_phrases())
    for phrase in name_split_phrases():
        assert phrase == phrase.lower(), phrase


@pytest.mark.parametrize("phrase", ALIAS_PHRASES + FORMER_PHRASES)
@pytest.mark.parametrize("template", TEMPLATES)
def test_contains_split_phrase_positions(template: str, phrase: str) -> None:
    assert contains_split_phrase(template.format(phrase))
    assert contains_split_phrase(template.format(phrase.upper()))
    assert contains_split_phrase(template.format(phrase.title()))


@pytest.mark.parametrize("phrase", name_split_phrases())
def test_contains_split_phrase_every_listed(phrase: str) -> None:
    assert contains_split_phrase(f"Foo {phrase} Bar")


@pytest.mark.parametrize(
    "text,expected",
    [
        ("International Business Machines dba IBM", True),
        ("International Business Machines DBA IBM", True),
        ("International Business Machines A.K.A. IBM", True),
        ("Augustine Capital Management LLC (f/k/a Augustine Capital Inc.)", True),
        ("Huakang Zhou (a/k/a David Zhou)", True),
        ("Momentum LLC (doing business as Avatar Investment Management)", True),
        ("John Smith d.b.a. John's Plumbing", True),
        ("John Smith t/a Smith Plumbing", True),
        ("Acme Corp. (formerly Old Acme Corp.)", True),
        ("Acme Corp. fka: Old Acme Corp.", True),
        ("International Business Machines", False),
        ("Former Holdings Inc.", False),
        ("Acme Former Employees Fund", False),
        ("Formerton Ltd", False),
        ("dudbam", False),
        ("Dbase Systems", False),
        ("Akashi Trading", False),
        ("Aka Corp", False),
        ("Fkaa Ltd", False),
        ("T/Air Logistics", False),
        ("Data Systems GmbH", False),
    ],
)
def test_contains_split_phrase(text: str, expected: bool) -> None:
    assert contains_split_phrase(text) is expected
