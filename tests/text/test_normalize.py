"""Tests for rigour.text.normalize, through the FFI boundary."""

import pytest

from rigour.text.normalize import Cleanup, Normalize, normalize

NOOP = Normalize(0)
SQUASH = Normalize.SQUASH_SPACES


@pytest.mark.parametrize(
    "text,flags,expected",
    [
        ("  hi  ", Normalize.STRIP, "hi"),
        ("hi", Normalize.STRIP, "hi"),
        ("   ", Normalize.STRIP, None),
        ("", Normalize.STRIP, None),
        ("HELLO", Normalize.CASEFOLD, "hello"),
        # Full casefold, not lowercase: ß → ss.
        ("Straße", Normalize.CASEFOLD, "strasse"),
        ("e\u0301", Normalize.NFC, "é"),
        ("é", Normalize.NFKD, "e\u0301"),
        # NAME: skip chars (dots, apostrophes) deleted, other punctuation
        # splits, tokens rejoined with one ASCII space.
        ("O'Brien, James", Normalize.NAME, "OBrien James"),
        ("U.S.A.", Normalize.NAME, "USA"),
        ("a\u00a0b\u3000c", Normalize.NAME, "a b c"),
        ("...", Normalize.NAME, None),
        ("   ", Normalize.NAME, None),
        ("", Normalize.NAME, None),
        # ー (U+30FC) is kept inside tokens; ・ (U+30FB) splits.
        ("ウラジーミル・プーチン", Normalize.NAME, "ウラジーミル プーチン"),
        # CASEFOLD | NAME is the `normalize_name` key shape.
        ("John DOE", Normalize.CASEFOLD | Normalize.NAME, "john doe"),
        ("Bashar al-Assad", Normalize.CASEFOLD | Normalize.NAME, "bashar al assad"),
        ("Straße", Normalize.CASEFOLD | Normalize.NAME, "strasse"),
    ],
)
def test_flags(text: str, flags: Normalize, expected: str | None) -> None:
    assert normalize(text, flags) == expected


@pytest.mark.parametrize(
    "text,expected",
    [
        ("a   b\t c", "a b c"),
        ("  hi  ", "hi"),
        # Unicode White_Space collapses to one ASCII space.
        ("a\tb", "a b"),
        ("a\n\r b", "a b"),
        ("\u00a0hi\u00a0", "hi"),
        ("中\u3000文", "中 文"),
        ("a\u202fb", "a b"),
        ("a\u2028b", "a b"),
        ("a\u2029b", "a b"),
        ("foo\u00a0\t\u2003\u3000bar", "foo bar"),
        ("\u00a0\u3000\u2028", None),
        # U+001C-001F are whitespace to Python's str.split().
        ("a\x1cb", "a b"),
        ("a \x1d\x1f b", "a b"),
        ("\x1c\x1f", None),
        # Invisible format chars are copy/paste residue and get deleted,
        # so "Gm\u00adbH" from a PDF keys like "GmbH".
        ("a\u200bb", "ab"),
        ("Gm\u00adbH", "GmbH"),
        ("\ufeffhello", "hello"),
        ("a\u2060b\u2064c", "abc"),
        ("a \u200b b", "a b"),
    ],
)
def test_squash_spaces(text: str, expected: str | None) -> None:
    assert normalize(text, SQUASH) == expected


@pytest.mark.parametrize(
    "text,flags,cleanup,expected",
    [
        ("hello, world!", NOOP, Cleanup.Noop, "hello, world!"),
        ("hello,world", SQUASH, Cleanup.Strong, "hello world"),
        ("e\u0301", NOOP, Cleanup.Strong, "e"),
        ("!!!", SQUASH, Cleanup.Strong, None),
        ("a\u200bb", SQUASH, Cleanup.Strong, "ab"),
        ("e\u0301", NOOP, Cleanup.Slug, "e\u0301"),
        # Cc: Slug deletes, Strong would turn it into whitespace.
        ("a\u0007b", NOOP, Cleanup.Slug, "ab"),
        # Mc vowel signs stay attached under both profiles; the virama
        # (Mn) is deleted by Strong only.
        ("हिन्दी", NOOP, Cleanup.Strong, "हिनदी"),
        ("हिन्दी", NOOP, Cleanup.Slug, "हिन्दी"),
    ],
)
def test_cleanup(
    text: str, flags: Normalize, cleanup: Cleanup, expected: str | None
) -> None:
    assert normalize(text, flags, cleanup) == expected


def test_none_input_returns_none() -> None:
    assert normalize(None, Normalize.STRIP) is None
    assert normalize(None, Normalize.CASEFOLD | Normalize.SQUASH_SPACES) is None


def test_flags_are_int_flag() -> None:
    combined = Normalize.CASEFOLD | Normalize.SQUASH_SPACES
    assert Normalize.CASEFOLD in combined
    assert Normalize.SQUASH_SPACES in combined
    assert Normalize.STRIP not in combined


# The flag composition callers use for stopword-style comparison keys:
# case-insensitive, diacritic-decomposing, punctuation and controls
# folded away under Slug, which keeps nonspacing marks.
_STOPWORD_KEY_FLAGS = Normalize.CASEFOLD | Normalize.NFKD | Normalize.SQUASH_SPACES


@pytest.mark.parametrize(
    "inp,expected",
    [
        ("", None),
        ("   ", None),
        ("hello", "hello"),
        ("  Hello World  ", "hello world"),
        ("Hello,\tWorld!", "hello world"),
        ("HELLO WORLD", "hello world"),
        ("Straße", "strasse"),
        # NFKD decomposes the diaeresis and Slug keeps the combining mark.
        ("na\u00efve", "nai\u0308ve"),
        ("Владимир", "владимир"),
        (
            "Kyri\u00e1kos M\u0113tsot\u00e1k\u0113s",
            "kyria\u0301kos me\u0304tsota\u0301ke\u0304s",
        ),
        ("FUAD ALIYEV", "fuad aliyev"),
        ("a\u0007b", "ab"),
        ("caf\u00e9-bar", "cafe\u0301 bar"),
    ],
)
def test_stopword_key_pipeline(inp: str, expected: str | None) -> None:
    assert normalize(inp, _STOPWORD_KEY_FLAGS, Cleanup.Slug) == expected
