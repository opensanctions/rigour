"""Tests for rigour.names.symbol.pair_symbols.

Inputs go through `analyze_names`, so the real name corpora drive the
tagger. Cases marked `# corpus-dependent` rely on specific corpus
entries and may need retuning if the data shifts.
"""

from typing import Any

import pytest

from rigour.names import (
    Alignment,
    Name,
    NamePartTag,
    NameTypeTag,
    analyze_names,
)
from rigour.names.symbol import pair_symbols

PER = NameTypeTag.PER
ORG = NameTypeTag.ORG
GIVEN = NamePartTag.GIVEN
FAMILY = NamePartTag.FAMILY

Edge = tuple[str, str, str]


def _analyze(type_tag: NameTypeTag, text: str, **kwargs: Any) -> Name:
    names = analyze_names(type_tag, [text], **kwargs)
    assert len(names) == 1, f"expected 1 Name, got {len(names)}: {names}"
    return next(iter(names))


def pair_shape(pairings: list[tuple[Alignment, ...]]) -> list[list[Edge]]:
    """Render each pairing as a sorted list of `(query, result, category)`.

    Sorting makes the comparison order-free while keeping multiplicity:
    one pairing can carry two identical edges.
    """
    return [
        sorted(
            (
                " ".join(p.form for p in e.qps),
                " ".join(p.form for p in e.rps),
                e.symbol.category.value,
            )
            for e in edges
        )
        for edges in pairings
    ]


def _pairs(
    query: str,
    result: str,
    type_tag: NameTypeTag = PER,
    q_kw: dict[str, Any] | None = None,
    r_kw: dict[str, Any] | None = None,
) -> list[list[Edge]]:
    q = _analyze(type_tag, query, **(q_kw or {}))
    r = _analyze(type_tag, result, **(r_kw or {}))
    return pair_shape(pair_symbols(q, r))


# --- empty fallback ---


def test_empty_pairing_fallback() -> None:
    # With no candidate edges, exactly one empty pairing comes back so
    # the caller still scores the full remainder.
    assert _pairs("John", "Mary") == [[]]
    q = _analyze(PER, "zzfoo zzbar")
    r = _analyze(PER, "zzbaz zzqux")
    assert not q.symbols and not r.symbols
    assert pair_shape(pair_symbols(q, r)) == [[]]
    empty = Name("", tag=PER)
    assert pair_shape(pair_symbols(empty, _analyze(PER, "John Smith"))) == [[]]


def test_no_empty_pairing_when_edges_exist() -> None:
    # An empty alternative would let full-string distance outscore the
    # symbol-matched coverage on literal-equal inputs.
    shape = _pairs("John Smith", "John Smith")
    assert len(shape) >= 1
    assert [] not in shape


def test_too_many_parts_refuses_pairing() -> None:
    # Coverage lives in u64 bitmasks; longer names get the fallback.
    long_name = " ".join(f"zz{i:02d}" for i in range(70))
    q = _analyze(PER, long_name)
    assert len(q.parts) == 70
    assert pair_shape(pair_symbols(q, _analyze(PER, long_name))) == [[]]


# --- expected pairings ---


@pytest.mark.parametrize(
    "query, result, q_kw, r_kw, expected",
    [
        pytest.param(
            "John Smith", "John Smith", None, None,
            [("john", "john", "NAME"), ("smith", "smith", "NAME")],
            id="identical",
        ),
        pytest.param(
            "John Smith", "Smith John", None, None,
            [("john", "john", "NAME"), ("smith", "smith", "NAME")],
            id="reordered",
        ),
        pytest.param(
            "John Michael Smith", "John Smith", None, None,
            [("john", "john", "NAME"), ("smith", "smith", "NAME")],
            id="unsymbolled-middle-left-to-remainder",
        ),
        pytest.param(
            "J Smith", "John Smith",
            {"infer_initials": True},
            {"part_tags": {GIVEN: ["John"], FAMILY: ["Smith"]}},
            [("j", "john", "INITIAL"), ("smith", "smith", "NAME")],
            id="initial-pairs-with-given",
        ),
        pytest.param(  # corpus-dependent
            "abd al-kadir husseini", "abdelkader husseini", None, None,
            [("abd al kadir", "abdelkader", "NAME"), ("husseini", "husseini", "NAME")],
            id="spans-of-different-length",
        ),
        # N=2 vs M=1: one edge, bound to the first query span.
        pytest.param(  # corpus-dependent
            "abd al-kadir abdel-kader husseini", "abdelkader husseini", None, None,
            [("abd al kadir", "abdelkader", "NAME"), ("husseini", "husseini", "NAME")],
            id="symbol-twice-on-one-side",
        ),
        # N=M=2: both edges in one pairing, not two alternatives.
        pytest.param(  # corpus-dependent
            "John John Smith", "John John Smith", None, None,
            [("john", "john", "NAME"), ("john", "john", "NAME"), ("smith", "smith", "NAME")],
            id="symbol-twice-on-both-sides",
        ),
        # N=1 vs M=2: the first result span ("john", not "johnny") binds.
        pytest.param(  # corpus-dependent
            "John", "John Johnny", None, None,
            [("john", "john", "NAME")],
            id="ambiguous-result-side",
        ),
        pytest.param(  # corpus-dependent
            "Vladimir Vladimirovich Putin", "Владимир Путин", None, None,
            [("putin", "путин", "NAME"), ("vladimir", "владимир", "NAME")],
            id="cross-script",
        ),
    ],
)
def test_expected_pairing(
    query: str,
    result: str,
    q_kw: dict[str, Any] | None,
    r_kw: dict[str, Any] | None,
    expected: list[Edge],
) -> None:
    # Other pairings may surface (e.g. a token tagged both NAME and
    # NICK); the expected one must be among them.
    assert expected in _pairs(query, result, q_kw=q_kw, r_kw=r_kw)


# --- edge compatibility ---


def test_initial_edges_need_a_single_char_part() -> None:
    for pairing in _pairs("John Smith", "John Smith"):
        assert not any(cat == "INITIAL" for _, _, cat in pairing)


def test_name_edges_respect_part_tags() -> None:
    shape = _pairs(
        "John Smith",
        "John Smith",
        q_kw={"part_tags": {GIVEN: ["John"], FAMILY: ["Smith"]}},
        r_kw={"part_tags": {FAMILY: ["John"], GIVEN: ["Smith"]}},
    )
    for pairing in shape:
        assert ("john", "john", "NAME") not in pairing
        assert ("smith", "smith", "NAME") not in pairing


def test_repeated_initials_both_align() -> None:
    # The apply_part dedup keys on part identity, so the second "a" is
    # not starved, and pairing binds min(N, M) = 2 INITIAL edges.
    q = _analyze(PER, "A A Milne", infer_initials=True)
    covered = {
        part.index
        for span in q.spans
        if span.symbol.category.value == "INITIAL"
        for part in span.parts
    }
    assert {0, 1} <= covered
    r = _analyze(
        PER,
        "Alan Alexander Milne",
        part_tags={GIVEN: ["Alan", "Alexander"], FAMILY: ["Milne"]},
    )
    shape = pair_shape(pair_symbols(q, r))
    assert max(sum(cat == "INITIAL" for _, _, cat in p) for p in shape) == 2


# --- categories and subsumption ---


def test_same_part_multiple_categories() -> None:  # corpus-dependent
    # "van" is both a NAME and a SYMBOL. The two edges share parts and
    # conflict, so each category surfaces in its own pairing. "van
    # Putin" is not a stored compound, which would subsume the edge.
    van = {
        cat
        for pairing in _pairs("van Putin", "van Putin")
        for q_text, r_text, cat in pairing
        if q_text == "van" and r_text == "van"
    }
    assert {"NAME", "SYMBOL"} <= van


def test_same_category_subsumption() -> None:  # corpus-dependent
    # The compound NAME "van dijk" prunes the single-token NAME edges
    # it covers; the cross-category SYMBOL:van edge survives.
    shape = _pairs("Jan van Dijk", "Jan van Dijk")
    assert any(("van dijk", "van dijk", "NAME") in p for p in shape)
    for pairing in shape:
        assert ("van", "van", "NAME") not in pairing
        assert ("dijk", "dijk", "NAME") not in pairing
    assert any(("van", "van", "SYMBOL") in p for p in shape)


# --- organisations ---


@pytest.mark.parametrize(
    "query, result",
    [
        ("Acme Ltd", "Acme Limited"),
        ("OOO Garant", "Garant LLC"),  # corpus-dependent: prefix vs suffix
    ],
)
def test_org_class_pairs(query: str, result: str) -> None:
    shape = _pairs(query, result, ORG)
    assert any(any(cat == "ORGCLS" for _, _, cat in p) for p in shape)


def test_unmatched_qualifiers_stay_out_of_edges() -> None:  # corpus-dependent
    for pairing in _pairs("Stripe Company", "Stripe Limited Liability Company", ORG):
        r_tokens = {tok for _, r_text, _ in pairing for tok in r_text.split()}
        assert "limited" not in r_tokens
        assert "liability" not in r_tokens


# --- enumeration bounds and order ---


def test_many_disjoint_symbols_fast() -> None:  # corpus-dependent
    # One disjoint edge per token: enumeration must stay linear here.
    tokens = (
        "john mary peter paul anna maria david sarah michael laura "
        "thomas emma daniel sophia martin julia robert alice henry "
        "clara oscar nina victor elena felix diana simon greta ivan olga"
    )
    shape = _pairs(tokens, tokens)
    assert 1 <= len(shape) <= 32
    assert len({q_text for q_text, _, _ in shape[0]}) >= 20


def test_output_order_deterministic() -> None:  # corpus-dependent
    # The matcher keeps the first max-scoring pairing for its explain
    # detail, so order is semantics. Internal HashMaps iterate in a
    # fresh random order per instance; output must not change.
    query, result = "Isa Bin Tarif Al Bin Ali", "Shaikh Isa Bin Tarif Al Bin Ali"
    first = _pairs(query, result)
    assert len(first) > 1
    for _ in range(20):
        assert _pairs(query, result) == first


def test_repeated_token_pairings_collapsed() -> None:  # corpus-dependent
    # regression: #198. The pairings differ only in the NAME/SYMBOL
    # choice on the two `bin` tokens, and each covers every
    # corpus-known query token (`tarif` has no symbol).
    shape = sorted(_pairs("Isa Bin Tarif Al Bin Ali", "Shaikh Isa Bin Tarif Al Bin Ali"))
    assert len(shape) == 3
    bin_categories = [
        sorted(cat for q_text, _, cat in pairing if q_text == "bin")
        for pairing in shape
    ]
    assert bin_categories == [
        ["NAME", "NAME"],
        ["NAME", "SYMBOL"],
        ["SYMBOL", "SYMBOL"],
    ]
    for pairing in shape:
        assert {q_text for q_text, _, _ in pairing} == {"isa", "bin", "al", "ali"}
