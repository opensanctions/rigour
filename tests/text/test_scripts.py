import pytest

from rigour.text.scripts import (
    can_latinize,
    codepoint_script,
    common_scripts,
    is_dense_script,
    is_latin,
    is_modern_alphabet,
    text_scripts,
)


def test_codepoint_script():
    for char, script in [
        ("A", "Latin"),
        ("а", "Cyrillic"),
        ("中", "Han"),
        ("가", "Hangul"),
        ("Α", "Greek"),
        ("Ա", "Armenian"),
        ("ა", "Georgian"),
    ]:
        assert codepoint_script(ord(char)) == script, char
    # A faithful Unicode lookup: Common and Inherited come back as-is.
    assert codepoint_script(ord(" ")) == "Common"
    assert codepoint_script(ord("0")) == "Common"
    assert codepoint_script(0x0301) == "Inherited"  # combining acute
    assert codepoint_script(0xD800) is None  # lone surrogate


@pytest.mark.parametrize(
    "text,expected",
    [
        ("Hello, мир! 中文 123", {"Latin", "Cyrillic", "Han"}),
        ("Hello", {"Latin"}),
        ("你好", {"Han"}),
        ("François Müller", {"Latin"}),
        ("שלום سلام 안녕 Hello", {"Hebrew", "Arabic", "Hangul", "Latin"}),
        # Scripts colliding without whitespace still split.
        ("Москва北京", {"Cyrillic", "Han"}),
        ("Tokyo東京", {"Latin", "Han"}),
        ("Smith-Петров", {"Latin", "Cyrillic"}),
        # Common-script characters never appear as "Common".
        ("", set()),
        ("123 !@#", set()),
        ("2024-12-31 09:42:07", set()),
    ],
)
def test_text_scripts(text: str, expected: set[str]):
    assert text_scripts(text) == expected


# Columns: is_latin, can_latinize, is_modern_alphabet, is_dense_script.
# `None` leaves a predicate unpinned for that input.
@pytest.mark.parametrize(
    "text,latin,latinize,modern,dense",
    [
        ("banana", True, True, True, False),
        ("банан", False, True, True, False),
        # Emoji sit in blocks the predicates skip.
        ("😋", True, True, True, False),
        ("中國哲學書電子化計劃", None, False, False, None),
        ("ᚠ", None, False, False, None),
        ("习近平", None, None, None, True),
        ("習近平", None, None, None, True),
        ("高市早苗", None, None, None, True),
        ("ひらがな", None, None, None, True),
        ("カタカナ", None, None, None, True),
        ("東京Tokyo", None, None, None, True),
        ("김민석", None, None, None, True),
        # Latin-script languages with diacritics.
        ("María García López", True, True, True, False),
        ("Luiz Inácio Lula da Silva", True, None, None, None),
        ("António Guterres", True, None, None, None),
        ("Göran Persson", True, None, None, None),
        ("Lars Løkke Rasmussen", True, None, None, None),
        ("Sauli Niinistö", True, None, None, None),
        ("Dalia Grybauskeitė", True, None, None, None),
        ("Kersti Kaljulaid", True, None, None, None),
        ("Orbán Viktor", True, None, None, None),
        ("Szijjártó Péter", True, None, None, None),
        ("Jan Peter van der Berg", True, None, None, None),
        ("Małgorzata Gersdorf", True, None, None, None),
        ("Recep Tayyip Erdoğan", True, None, None, None),
        ("Süleyman Şahin", True, None, None, None),
        # Georgian and Armenian are latinizable modern alphabets.
        ("ნინო ბურჯანაძე", False, True, True, False),
        ("Միթչել Մակքոնել", False, True, True, False),
        # Codepoints at script boundaries.
        ("z", True, None, None, None),
        ("Ā", True, None, None, None),
        ("Ѐ", False, True, True, None),
        ("ა", False, True, None, None),
        ("가", False, True, None, True),
        ("一", None, False, None, True),
        # Mixed scripts. Hangul is both latinizable and dense.
        ("Hello мир", False, True, True, False),
        ("Tokyo東京", False, False, False, True),
        ("Kim 김민석", False, True, None, True),
        # No script-bearing chars: subset-style checks hold vacuously.
        ("2024-12-31 !@#$", True, True, True, False),
    ],
)
def test_script_predicates(
    text: str,
    latin: bool | None,
    latinize: bool | None,
    modern: bool | None,
    dense: bool | None,
):
    if latin is not None:
        assert is_latin(text) is latin
    if latinize is not None:
        assert can_latinize(text) is latinize
    if modern is not None:
        assert is_modern_alphabet(text) is modern
    if dense is not None:
        assert is_dense_script(text) is dense


@pytest.mark.parametrize(
    "a,b,expected",
    [
        ("Hello", "World", {"Latin"}),
        ("Hello", "你好", set()),
        ("Hello 你好", "Tokyo 東京", {"Latin", "Han"}),
        ("Hello мир", "Владимир", {"Cyrillic"}),
        ("007", "123", set()),
        ("!@#", "...", set()),
        ("007", "Hello", set()),
        ("", "", set()),
        ("", "Hello", set()),
    ],
)
def test_common_scripts(a: str, b: str, expected: set[str]):
    assert common_scripts(a, b) == expected
    assert common_scripts(b, a) == expected


def test_common_scripts_never_returns_pseudo_scripts():
    out = common_scripts("2024 !@# 1-2", "!!! ... ???")
    assert "Common" not in out
    assert "Inherited" not in out
    assert out == set()
