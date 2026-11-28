import pytest

from rigour.names import normalize_name, tokenize_name


@pytest.mark.parametrize(
    "text, expected",
    [
        ("John Doe", ["John", "Doe"]),
        ("Bond, James Bond", ["Bond", "James", "Bond"]),
        ("Bashar al-Assad", ["Bashar", "al", "Assad"]),
        ("بشار الأسد", ["بشار", "الأسد"]),
        ("", []),
        ("---", []),
        ("foo  bar", ["foo", "bar"]),
        (" foo ", ["foo"]),
        # Dots and apostrophe-like marks are deleted, not split on.
        ("C.I.A.", ["CIA"]),
        ("U.S.A.", ["USA"]),
        ("...", []),
        ("O'Brien", ["OBrien"]),  # ASCII apostrophe
        ("O\u2019Brien", ["OBrien"]),  # right single quote
        ("O\u2018Brien", ["OBrien"]),  # left single quote
        ("O\u02bcBrien", ["OBrien"]),  # modifier apostrophe
        # Unicode categories: Cc/Sm/Po split; Cf/Sc/Mn are deleted.
        ("foo\x00bar", ["foo", "bar"]),
        ("a+b", ["a", "b"]),
        ("foo\u200bbar", ["foobar"]),  # ZWSP
        ("foo\u200cbar", ["foobar"]),  # ZWNJ
        ("foo\u200dbar", ["foobar"]),  # ZWJ
        ("foo\u200fbar", ["foobar"]),  # RTL mark
        ("foo\u200ebar", ["foobar"]),  # LTR mark
        ("$100", ["100"]),
        ("n\u0308", ["n"]),
        ("re\u0301sume\u0301", ["resume"]),
        ("田中！太郎", ["田中", "太郎"]),
        ("東京，日本", ["東京", "日本"]),
        # Middle dots (U+00B7, U+30FB) separate transliterated names.
        ("维克托·卢卡申科", ["维克托", "卢卡申科"]),
        ("维克托·亚历山德罗维奇·卢卡申科", ["维克托", "亚历山德罗维奇", "卢卡申科"]),
        ("ウラジーミル・プーチン", ["ウラジーミル", "プーチン"]),
        # Lm marks that carry meaning in CJK names are kept: ー, 々, ｰ.
        ("ウラジーミル", ["ウラジーミル"]),
        ("佐々木", ["佐々木"]),
        ("野々村", ["野々村"]),
        ("ｱｰﾄ", ["ｱｰﾄ"]),
        ("习近平", ["习近平"]),
        ("김민석", ["김민석"]),
        # Diacritics and particles survive as tokens.
        ("maría garcía lópez", ["maría", "garcía", "lópez"]),
        ("luiz inácio lula da silva", ["luiz", "inácio", "lula", "da", "silva"]),
        ("göran persson", ["göran", "persson"]),
        ("lars løkke rasmussen", ["lars", "løkke", "rasmussen"]),
        ("orbán viktor", ["orbán", "viktor"]),
        ("jan peter van der berg", ["jan", "peter", "van", "der", "berg"]),
        ("dalia grybauskeitė", ["dalia", "grybauskeitė"]),
        # Known limitation: Mc vowel signs are kept but Mn marks such as
        # the asat are deleted, which mangles Burmese words.
        ("အောင်ဆန်းစုကြည်", ["အောငဆနးစကြည"]),
    ],
)
def test_tokenize_name(text: str, expected: list[str]) -> None:
    assert tokenize_name(text) == expected


def test_tokenize_min_length() -> None:
    assert tokenize_name("Bashar al-Assad", token_min_length=3) == ["Bashar", "Assad"]
    assert tokenize_name("foo", token_min_length=4) == []


def test_normalize_name() -> None:
    assert normalize_name(None) is None
    assert normalize_name("") is None
    assert normalize_name("---") is None
    assert normalize_name("John Doe") == "john doe"
