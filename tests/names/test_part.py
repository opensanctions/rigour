import pytest

from rigour.names.part import NamePart
from rigour.names.tag import NamePartTag

UNSET = NamePartTag.UNSET
GIVEN = NamePartTag.GIVEN
FAMILY = NamePartTag.FAMILY
LEGAL = NamePartTag.LEGAL
STOP = NamePartTag.STOP


def test_name_part():
    john = NamePart("john", 0)
    assert john.ascii == "john"
    assert john.comparable == "john"
    assert john.form == "john"
    assert john.metaphone == "JN"
    assert john.latinize is True
    assert john.numeric is False
    assert len(john.form) == 4
    # Hash is consistent across equivalent constructions; the exact
    # numeric value is an implementation detail (Rust-side SipHash).
    assert hash(john) == hash(NamePart("john", 0))
    assert hash(john) != hash(NamePart("john", 1))
    assert john == NamePart("john", 0)
    assert john != NamePart("john", 1)
    assert repr(john) == "<NamePart('john', 0, 'UNSET')>"

    petro = NamePart("Петро́", 0)
    assert petro.ascii == "Petro"
    assert petro.comparable == "Petro"
    assert petro.metaphone == "PTR"
    assert petro != john
    assert petro != 3

    osama = NamePart("أسامة", 0)
    # Non-latinize scripts identity-pass via maybe_ascii and the
    # `if not latinize: return None` gate in `NamePart.ascii`
    # (rigour's transliteration surface is deliberately narrow —
    # Arabic is out of scope, not lossily romanised to "asamt").
    assert osama.ascii is None
    assert osama.comparable == "أسامة"
    assert osama.latinize is False
    assert osama.metaphone is None

    numeric = NamePart("1234", 0)
    assert numeric.ascii == "1234"
    assert numeric.comparable == "1234"
    assert numeric.integer == 1234
    assert numeric.metaphone is None
    assert numeric.latinize is True
    assert numeric.numeric is True


def test_name_part_empty():
    # Tokenisation never produces an empty part; the fields still hold.
    empty = NamePart("", 0)
    assert empty.ascii is None
    assert empty.comparable == ""
    assert empty.metaphone is None
    assert empty.latinize is True
    assert empty.numeric is False


def test_name_part_tags():
    john = NamePart("john", 0)
    steven = NamePart("steven", 0, NamePartTag.GIVEN)
    assert steven.tag.can_match(john.tag)
    stevens = NamePart("stevens", 0, NamePartTag.FAMILY)
    assert not steven.tag.can_match(stevens.tag)
    assert not stevens.tag.can_match(steven.tag)

    anyst = NamePart("steven", 0, NamePartTag.UNSET)
    assert anyst.tag.can_match(steven.tag)
    assert anyst.tag.can_match(stevens.tag)


def test_name_part_numeric_wide():
    # Registry-number-sized values: a 13-digit OGRN must keep its
    # exact integer, and 16+ digit values must not round through
    # f64 on the way in.
    ogrn = NamePart("5077746887312", 0)
    assert ogrn.integer == 5077746887312
    assert ogrn.comparable == "5077746887312"
    wide = NamePart("12345678901234567", 0)
    assert wide.integer == 12345678901234567
    assert wide.comparable == "12345678901234567"

    # Beyond i64 the integer stays unset, but the comparable keeps
    # the digits (leading-zero-normalised, like the integer path)
    # instead of degrading to "" — distinct oversized numbers must
    # not compare equal through empty strings.
    huge = NamePart("99999999999999999999", 0)
    assert huge.numeric is True
    assert huge.integer is None
    assert huge.comparable == "99999999999999999999"
    padded = NamePart("099999999999999999999", 0)
    assert padded.comparable == "99999999999999999999"


def test_name_part_numeric():
    name = NamePart("Ⅻ", 1)
    assert name.numeric is True
    assert name.ascii == "12"
    assert name.comparable == "12"
    assert name.integer == 12
    assert name.metaphone is None


@pytest.mark.parametrize(
    "parts, expected",
    [
        # GIVEN sorts before UNSET, which sorts before FAMILY.
        ([("stevens", 0, FAMILY), ("steven", 0, GIVEN), ("john", 0, UNSET)], [1, 2, 0]),
        # LEGAL sorts last.
        ([("llc", 0, LEGAL), ("orion", 1, UNSET)], [1, 0]),
        ([("orion", 0, UNSET), ("llc", 1, LEGAL)], [0, 1]),
        # The sort is stable within a tag.
        ([("smith", 0, UNSET), ("john", 0, UNSET)], [0, 1]),
        ([("john", 0, UNSET), ("smith", 0, UNSET)], [0, 1]),
        ([("a", 0, UNSET), ("c", 1, UNSET), ("x", 1, UNSET)], [0, 1, 2]),
        ([("x", 0, UNSET), ("c", 1, UNSET), ("a", 1, UNSET)], [0, 1, 2]),
        # STOP particles keep their slot: downstream alignment relies on
        # their position (`vanderbilt` vs `[van, der, bilt]`), and the
        # other parts are sorted around them.
        ([("van", 0, UNSET), ("der", 1, STOP), ("bilt", 2, UNSET)], [0, 1, 2]),
        ([("family", 0, FAMILY), ("der", 1, STOP), ("given", 2, GIVEN)], [2, 1, 0]),
        ([("of", 0, STOP), ("the", 1, STOP)], [0, 1]),
        ([("the", 1, STOP), ("of", 0, STOP)], [0, 1]),
    ],
)
def test_name_part_tag_sort(
    parts: list[tuple[str, int, NamePartTag]], expected: list[int]
) -> None:
    objs = [NamePart(form, index, tag) for form, index, tag in parts]
    assert NamePart.tag_sort(objs) == [objs[i] for i in expected]
