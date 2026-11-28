
import pytest

from rigour.names.name import Name
from rigour.names.ordering import align_person_name_order
from rigour.names.part import NamePart
from rigour.names.tag import NamePartTag


def make(name: str) -> list[NamePart]:
    obj = Name(name, form=name.lower())
    return list(obj.parts)


@pytest.mark.parametrize(
    "query, result, q_len, r_len, q_forms, r_forms",
    [
        ("John Doe", "Doe, John", 2, 2, ["john", "doe"], ["john", "doe"]),
        ("John Dow", "Doe, John", 2, 2, ["john", "dow"], ["john", "doe"]),
        ("John Richard Smith", "Smith, John", 3, 2, ["smith", "john", "richard"], None),
        ("John Richard Smyth", "Smith, John", 3, 2, ["john", "smyth", "richard"], ["john", "smith"]),
        ("Vladimir Vladimirovitch Putin", "Vladimir Putin", 3, 2, ["vladimir", "putin", "vladimirovitch"], None),
        ("Vladimir Vladimirovitch Putin", "Vladimir Pudin", 3, 2, ["vladimir", "putin", "vladimirovitch"], None),
        ("Vladimir Putin", "Vladimir Vladimirovitch Putin", 2, 3, None, ["vladimir", "putin", "vladimirovitch"]),
        # Packing: short parts on one side pair with one long token.
        ("Ali Al-Sabah", "Alsabah, Ali", 3, 2, ["ali", "al", "sabah"], ["ali", "alsabah"]),
        ("Mohammed Abd Al-Rahman", "Abdalrahman, Mohammed", 4, 2, None, None),
        ("RamiMakhlouf", "Maklouf, Ramy", 1, 2, None, ["ramy", "maklouf"]),
        ("AlisherUsmanov", "Alisher Usmanov", 1, 2, None, None),
        ("Alisher Usmanov", "AlisherUsmanov", 2, 1, ["alisher", "usmanov"], None),
        ("Usmanov Alisher", "AlisherUsmanov", 2, 1, ["alisher", "usmanov"], None),
        # Unmatched and uneven inputs keep every part.
        ("John", "Doe", 1, 1, None, None),
        ("", "", 0, 0, None, None),
        ("Sergei Ivanovich", "Sergei", 2, 1, None, None),
        ("Sergei", "Sergei Ivanovich", 1, 2, None, None),
    ],
)
def test_align_person_name_order(
    query: str,
    result: str,
    q_len: int,
    r_len: int,
    q_forms: list[str] | None,
    r_forms: list[str] | None,
) -> None:
    q, r = align_person_name_order(make(query), make(result))
    assert len(q) == q_len
    assert len(r) == r_len
    if q_forms is not None:
        assert [p.form for p in q] == q_forms
    if r_forms is not None:
        assert [p.form for p in r] == r_forms


def test_align_tagged_person_name_parts():
    query = [
        NamePart("john", 0, NamePartTag.GIVEN),
        NamePart("smith", 1, NamePartTag.FAMILY),
    ]
    result = [
        NamePart("john", 0, NamePartTag.GIVEN),
        NamePart("smith", 1, NamePartTag.FAMILY),
    ]
    query_sorted, result_sorted = align_person_name_order(query, result)
    assert len(query_sorted) == 2
    assert len(result_sorted) == 2
    assert query_sorted[1].form == "john"
    assert result_sorted[1].form == "john"
    assert query_sorted[0].form == "smith"
    assert result_sorted[0].form == "smith"
    query = [
        NamePart("smith", 0, NamePartTag.FAMILY),
        NamePart("john", 1, NamePartTag.GIVEN),
    ]
    query_sorted, result_sorted = align_person_name_order(query, result)
    assert query_sorted[0].form == result_sorted[0].form

    query = [
        NamePart("smith", 0, NamePartTag.UNSET),
        NamePart("john", 1, NamePartTag.UNSET),
    ]
    query_sorted, result_sorted = align_person_name_order(query, result)
    assert query_sorted[1].form == result_sorted[1].form
    assert query_sorted[0].form == result_sorted[0].form

    query = [
        NamePart("henry", 1, NamePartTag.GIVEN),
        NamePart("smith", 0, NamePartTag.UNSET),
        NamePart("john", 1, NamePartTag.GIVEN),
    ]
    query_sorted, result_sorted = align_person_name_order(query, result)
    assert len(query_sorted) == 3
    assert query_sorted[2].form == "henry"

    query = [
        NamePart("smith", 0, NamePartTag.GIVEN),
        NamePart("john", 1, NamePartTag.FAMILY),
    ]
    query_sorted, result_sorted = align_person_name_order(query, result)
    assert len(query_sorted) == 2
    assert len(result_sorted) == 2
    assert query_sorted[0].form != result_sorted[0].form
    assert query_sorted[1].form != result_sorted[1].form

    query = [
        NamePart("hans", 0, NamePartTag.GIVEN),
        NamePart("friedrich", 1, NamePartTag.FAMILY),
    ]
    result = [
        NamePart("hans", 0, NamePartTag.FAMILY),
        NamePart("friedrich", 1, NamePartTag.GIVEN),
    ]
    query_sorted, result_sorted = align_person_name_order(query, result)
    assert query_sorted[0].form == "hans"
    assert query_sorted[1].form == "friedrich"
    assert result_sorted[0].form == "friedrich"
    assert result_sorted[1].form == "hans"


def test_align_deterministic():
    """Running align twice on the same input must produce identical
    output — guards against any hash-map iteration order or other
    non-determinism in the implementation."""
    query = make("Maria Conchita Alonso")
    result = make("Alonso, Maria C.")
    a_left, a_right = align_person_name_order(query, result)
    b_left, b_right = align_person_name_order(
        make("Maria Conchita Alonso"), make("Alonso, Maria C.")
    )
    assert [p.form for p in a_left] == [p.form for p in b_left]
    assert [p.form for p in a_right] == [p.form for p in b_right]


def test_align_stable_under_ties():
    """With all-UNSET parts and multiple pairs scoring 1.0 (exact
    comparable matches), tie-breaking follows input order:
    longest-first from the length-descending sort, then left-to-right
    across the Cartesian product. Same-length parts tied on score
    must end up in the same output position deterministically."""
    # Two equal-length parts on each side, each matching one-to-one
    # exactly. Any tie-break drift would surface as a swapped order.
    query = make("abcd wxyz")
    result = make("wxyz abcd")
    q1, r1 = align_person_name_order(query, result)
    # Inputs are same length per side; length-descending sort is
    # stable on equal-length elements, so the first-seen-exact-match
    # in the product walk wins. Both sides end up in the same order
    # — whichever one "abcd" landed in first.
    assert [p.form for p in q1] == [p.form for p in r1]
    # And that order is reproducible across runs.
    q2, r2 = align_person_name_order(make("abcd wxyz"), make("wxyz abcd"))
    assert [p.form for p in q1] == [p.form for p in q2]
    assert [p.form for p in r1] == [p.form for p in r2]


def test_align_empty_side() -> None:
    # Empty left short-circuits to ([], tag_sort(right)); empty right
    # falls back to tag_sort on both sides.
    left, right = align_person_name_order([], make("John Doe"))
    assert len(left) == 0
    assert len(right) == 2
    assert {p.form for p in right} == {"john", "doe"}
    left, right = align_person_name_order(make("John Doe"), [])
    assert len(left) == 2
    assert len(right) == 0
    assert {p.form for p in left} == {"john", "doe"}


def test_align_similarity_floor():
    """Pairs below the 0.3 similarity floor never align; with no pair
    at all, both sides fall back to tag_sort."""
    query = make("John Smith")
    result = make("Xyz Qpr")
    q, r = align_person_name_order(query, result)
    # No pairing → both sides come back tag-sorted rather than
    # interleaved. All parts are UNSET so tag_sort is stable on
    # input order.
    assert len(q) == 2
    assert len(r) == 2
    assert {p.form for p in q} == {"john", "smith"}
    assert {p.form for p in r} == {"xyz", "qpr"}


def test_align_packing_respects_tags():
    """Packing only takes candidates whose tag can match the anchor's."""
    # Anchor "alsabah" tagged FAMILY. Candidates are "al" (GIVEN)
    # and "sabah" (FAMILY). Without tags, al+sabah would pack into
    # alsabah; here "al" is skipped because GIVEN doesn't match
    # FAMILY, so alsabah pairs with just sabah, and al stays
    # unmatched at the tail of result_sorted.
    query = [NamePart("alsabah", 0, NamePartTag.FAMILY)]
    result = [
        NamePart("al", 0, NamePartTag.GIVEN),
        NamePart("sabah", 1, NamePartTag.FAMILY),
    ]
    q, r = align_person_name_order(query, result)
    assert len(q) == 1
    assert len(r) == 2
    assert q[0].form == "alsabah"
    # `sabah` pairs with alsabah (aligned index 0); `al` is the
    # unmatched tail.
    assert r[0].form == "sabah"
    assert r[1].form == "al"

    # Control: same surface tokens but all UNSET — packing fires
    # and both `al` and `sabah` get absorbed into the alsabah pair
    # in the order that best matches the anchor ("al" + "sabah" =
    # "alsabah").
    query2 = [NamePart("alsabah", 0)]
    result2 = [NamePart("al", 0), NamePart("sabah", 1)]
    q2, r2 = align_person_name_order(query2, result2)
    assert len(q2) == 1
    assert len(r2) == 2
    assert [p.form for p in r2] == ["al", "sabah"]
