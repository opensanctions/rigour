"""Python-surface checks for `rigour.text.translit`."""

import pytest

from rigour.text.translit import ascii_text, maybe_ascii, should_ascii

# One sample per admitted script, plus a Latin diacritic.
ADMITTED = ["café", "Владимир", "Αθήνα", "Միթչել", "ნინო", "김민석"]


@pytest.mark.parametrize(
    "text,expected",
    [
        ("Hello", True),
        ("123-45-6789", True),
        *[(text, True) for text in ADMITTED],
        ("中国", False),
        ("بشار", False),
        ("สวัสดี", False),
        ("नमस्ते", False),
        ("שלום", False),
        # Mixed input: one rejected script rejects the whole string.
        ("Hello мир", True),
        ("Tokyo 東京", False),
        # No script-bearing chars: vacuously admitted.
        ("", True),
        ("   ", True),
        ("!@#$%", True),
        ("2024-12-31", True),
    ],
)
def test_should_ascii(text: str, expected: bool) -> None:
    assert should_ascii(text) is expected


@pytest.mark.parametrize(
    "text,expected",
    [
        ("Hello", "Hello"),
        ("", ""),
        ("2024-12-31", "2024-12-31"),
        ("café", "cafe"),
        ("naïve", "naive"),
        ("Zürich", "Zurich"),
        ("Шевченко", "Shevchenko"),
        ("ШЕВЧЕНКО", "SHEVCHENKO"),
        ("Милошевић", "Milosevic"),
        ("Βασίλης", "Vasilis"),
        ("Škoda", "Skoda"),
        ("weißbier", "weissbier"),
        ("Lars Løkke", "Lars Lokke"),
        # Non-admitted scripts pass through unchanged by default.
        ("中国", "中国"),
        ("بشار", "بشار"),
        ("สวัสดี", "สวัสดี"),
        ("Tokyo 東京", "Tokyo 東京"),
    ],
)
def test_maybe_ascii(text: str, expected: str) -> None:
    assert maybe_ascii(text) == expected


@pytest.mark.parametrize("text", ["中国", "بشار", "Tokyo 東京"])
def test_maybe_ascii_drop_empties_non_admitted(text: str) -> None:
    assert maybe_ascii(text, drop=True) == ""


def test_maybe_ascii_shapes() -> None:
    # U+0138 kra once panicked the pipeline; CLDR maps ĸ → q.
    out = maybe_ascii("ALAĸSANDRAVIC")
    assert out.isascii()
    assert out.lower() == "alaqsandravic"
    assert "vladimir" in maybe_ascii("Владимир").lower()
    # Admitted mixed scripts transliterate as a whole.
    out = maybe_ascii("Hello мир")
    assert out.isascii()
    assert out.startswith("Hello ")


@pytest.mark.parametrize(
    "text",
    ADMITTED
    + [
        "Hello",
        "Zürich",
        "Lars Løkke",
        "Владимир Путин",
        "ALAĸSANDRAVIC",
        "Hello мир",
        "",
        "   ",
        "2024-12-31",
    ],
)
def test_should_ascii_implies_ascii_output(text: str) -> None:
    if should_ascii(text):
        assert maybe_ascii(text).isascii(), maybe_ascii(text)


def test_ascii_text() -> None:
    assert ascii_text("Шевченко") == "Shevchenko"
    assert ascii_text("Škoda") == "Skoda"
    assert ascii_text("北京") == "bei jing"
    assert ascii_text("€100 Kč") == "100 Kc"
    # A non-admitted script sends the whole string through normality.
    assert ascii_text("Шевченко 李") == "Sevcenko li"
