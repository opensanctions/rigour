import pytest

from rigour.names.org_types import (
    extract_org_types,
    remove_org_types,
)
from rigour.names.org_types import (
    replace_org_types_compare as replace_compare,
)
from rigour.names.org_types import (
    replace_org_types_display as replace_display,
)
from rigour.text.normalize import Cleanup, Normalize, normalize

# The compare-side functions expect input normalised with the same
# flags as their alias table, as nomenklatura and yente do.
_COMPARE_FLAGS = Normalize.CASEFOLD | Normalize.SQUASH_SPACES


def _compare_norm(text: str) -> str:
    out = normalize(text, _COMPARE_FLAGS, Cleanup.Noop)
    assert out is not None
    return out


def test_display_form() -> None:
    assert replace_display("Siemens Aktiengesellschaft") == "Siemens AG"
    assert replace_display("Siemens AG") == "Siemens AG"
    long = "Siemens gesellschaft mit beschränkter Haftung"
    assert replace_display(long) == "Siemens GmbH"
    # All-uppercase input comes back all-uppercase.
    assert replace_display(long.upper()) == "Siemens GmbH".upper()
    assert replace_display("Banana") == "Banana"
    assert replace_display("GmbH") == "GmbH"
    assert replace_display("GMBH") == "GMBH"


@pytest.mark.parametrize(
    "text, generic, expected",
    [
        ("siemens aktiengesellschaft", False, "siemens ag"),
        ("siemens ag", False, "siemens ag"),
        ("siemens ag", True, "siemens jsc"),
        ("siemens gesellschaft mit beschränkter haftung", False, "siemens gmbh"),
        ("FABERLIC EUROPE Sp. z o.o.", False, "faberlic europe spzoo"),
        # Prefix placement, as in Russian.
        ("ооо газпром", False, "ooo газпром"),
        ("ооо газпром", True, "llc газпром"),
        ("общество с ограниченной ответственностью газпром", False, "ooo газпром"),
        ("g.m.b.h siemens", False, "gmbh siemens"),
        # StG has no generic form, so generic=True leaves it alone.
        ("siemens stg", True, "siemens stg"),
        ("siemens ab", False, "siemens ab"),
        ("siemens ab", True, "siemens jsc"),
        ("pt vale indonesia tbk", True, "llc vale indonesia jsc"),
        ("agrim aviation pvt ltd", True, "agrim aviation llc"),
        ("botaş aş", True, "botaş jsc"),
        ("panazeate sl", True, "panazeate llc"),
        # Accented phrases also match unaccented; single words do not.
        ("alior bank spolka akcyjna", True, "alior bank jsc"),
        ("cong ty tnhh thinh cuong", True, "llc thinh cuong"),
        ("kim yong ju", True, "kim yong ju"),
    ],
)
def test_replace_compare(text: str, generic: bool, expected: str) -> None:
    assert replace_compare(_compare_norm(text), _COMPARE_FLAGS, generic=generic) == expected


def test_replace_compare_default_flags_are_casefold_only() -> None:
    # nomenklatura, yente and FTM pass casefolded names without flags.
    assert replace_compare("siemens aktiengesellschaft") == "siemens ag"


@pytest.mark.parametrize(
    "text, generic, expected",
    [
        ("siemens aktiengesellschaft", False, [("aktiengesellschaft", "ag")]),
        ("siemens g.m.b.h", False, [("g.m.b.h", "gmbh")]),
        ("siemens g.m.b.h", True, [("g.m.b.h", "llc")]),
        ("g.m.b.h siemens", False, [("g.m.b.h", "gmbh")]),
        ("siemens", False, []),
        # Dots survive compare normalisation, so the alias matches as-is.
        ("Sp. z o.o.", False, [("sp. z o.o.", "spzoo")]),
        ("FABERLIC EUROPE Sp. z o.o.", False, [("sp. z o.o.", "spzoo")]),
        (
            "общество с ограниченной ответственностью газпром",
            False,
            [("общество с ограниченной ответственностью", "ooo")],
        ),
        ("招商银行 有限公司", False, [("有限公司", "ltd")]),
        ("招商银行 有限责任公司", False, [("有限责任公司", "llc")]),
        ("招商銀行 有限責任公司", False, [("有限責任公司", "llc")]),
        ("삼성 유한공사", False, [("유한공사", "ltd")]),
        ("을지봉 합작회사", False, [("합작회사", "jv")]),
    ],
)
def test_extract_org_types(
    text: str, generic: bool, expected: list[tuple[str, str]]
) -> None:
    assert extract_org_types(_compare_norm(text), _COMPARE_FLAGS, generic=generic) == expected


def test_org_types_need_word_boundary() -> None:
    # Short org types must not match inside longer words. CJK
    # characters are word characters, so an unspaced legal form is
    # unreachable (known limitation).
    assert extract_org_types("samsung", _COMPARE_FLAGS) == []
    assert extract_org_types("astra", _COMPARE_FLAGS) == []
    assert extract_org_types(_compare_norm("招商银行有限公司"), _COMPARE_FLAGS) == []
    result = extract_org_types("samsung sa", _COMPARE_FLAGS)
    assert any(form == "sa" for form, _ in result)


def test_empty_compare_removes_org_type() -> None:
    # к.д. has compare: "" (removed from comparison keys) and generic: LP.
    assert replace_compare("к.д. company", _COMPARE_FLAGS) == " company"
    assert replace_compare("к.д. company", _COMPARE_FLAGS, generic=True) == "lp company"
    assert extract_org_types("к.д. company", _COMPARE_FLAGS) == [("к.д.", "")]


def test_compound_form() -> None:
    # "GmbH & Co. KG" matches as one unit despite inner punctuation.
    result = extract_org_types(_compare_norm("Siemens GmbH & Co. KG"), _COMPARE_FLAGS)
    assert any("gmbh & co" in form for form, _ in result)
    assert any(compare == "gmbhcokg" for _, compare in result)


@pytest.mark.parametrize(
    "text, expected",
    [
        ("siemens aktiengesellschaft", "siemens"),
        ("siemens g.m.b.h", "siemens"),
        ("siemens  gmbh", "siemens"),
        ("siemens aktiengesellschaft gmbh", "siemens"),
        ("llc siemens", "siemens"),
        ("gmbh siemens", "siemens"),
        ("llc siemens llc", "siemens"),
        ("招商银行 有限责任公司", "招商银行"),
    ],
)
def test_remove_org_types(text: str, expected: str) -> None:
    assert remove_org_types(text, normalize_flags=_COMPARE_FLAGS).strip() == expected


def test_remove_org_types_without_match_is_identity() -> None:
    assert remove_org_types("siemens", normalize_flags=_COMPARE_FLAGS) == "siemens"
