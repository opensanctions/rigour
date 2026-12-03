import re
from functools import cache
from typing import Literal

from rigour._core import name_split_phrases_dict

SplitPhraseKind = Literal["alias", "former"]


def name_split_phrases(kind: SplitPhraseKind | None = None) -> list[str]:
    """List the alias-marker phrases that separate names in one string.

    Reach for this when a caller needs the raw markers, e.g. to split a
    multi-name string itself or to decide which property a split-off
    name belongs to; use
    [contains_split_phrase][rigour.names.contains_split_phrase] for a
    plain yes/no check. Phrases come in two groups:

    * `alias` marks a name the entity also uses now (`"a.k.a."`,
      `"dba"`, `"trading as"`, ...).
    * `former` marks a name the entity used before (`"f/k/a"`,
      `"formerly"`, `"previously known as"`, ...).

    Every punctuation variant is listed explicitly, in lower case.
    Phrases come from `resources/names/stopwords.yml::NAME_SPLIT_PHRASES`.

    Args:
        kind: The group to list, or `None` for both.

    Returns:
        A fresh list of phrases.
    """
    groups = name_split_phrases_dict()
    if kind is None:
        return [phrase for phrases in groups.values() for phrase in phrases]
    return groups[kind]


@cache
def _split_phrase_regex() -> re.Pattern[str]:
    """Compile the split-phrase regex from the Rust-owned wordlist."""
    # Longest first, so "d.b.a." wins over "d.b.a". Lookarounds instead of
    # `\b`, which can't match after a phrase-final "." followed by a space.
    phrases = sorted(name_split_phrases(), key=len, reverse=True)
    patterns = [re.escape(phrase) for phrase in phrases]
    pattern = rf"(?<!\w)({'|'.join(patterns)})(?!\w)"
    return re.compile(pattern, re.IGNORECASE | re.UNICODE)


def contains_split_phrase(string: str) -> bool:
    """Check whether `string` contains an alias-marker phrase.

    Detects markers like `"a.k.a."`, `"d/b/a"` or `"f.k.a."` that
    signal a single string actually carries multiple distinct names.
    Useful for triaging input — a string with a split phrase shouldn't
    be treated as one atomic name. The phrases are listed by
    [name_split_phrases][rigour.names.name_split_phrases].

    Args:
        string: An input that may contain one or more names.

    Returns:
        `True` iff at least one split-phrase marker appears in
        `string` as a whole word.
    """
    return _split_phrase_regex().search(string) is not None
