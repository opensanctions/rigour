import pytest

from rigour.names.name import Name
from rigour.names.symbol import Symbol
from rigour.names.tag import NamePartTag, NameTypeTag

PER = NameTypeTag.PER
ORG = NameTypeTag.ORG


def test_name_object():
    name = Name("John Spencer")
    assert name.original == "John Spencer"
    assert str(name) == "John Spencer"
    assert name.form == "john spencer"
    assert name.tag == NameTypeTag.UNK
    assert "Spencer" in repr(name)
    assert "UNK" in repr(name)

    other = Name("John Spencer")
    assert name == other
    assert hash(name) == hash(other)
    assert name != "john spencer"

    assert len(name.parts) == 2
    assert name.parts[0].form == "john"
    assert name.parts[0].ascii == "john"
    assert name.parts[0].tag == NamePartTag.UNSET
    assert name.comparable == "john spencer"

    putin = Name("Владимир Путин")
    assert putin.form == "владимир путин"
    assert putin.norm_form == "владимир путин"
    assert putin.comparable == "vladimir putin"
    assert len(putin.parts) == 2


def test_consolidate_names():
    # Shorter names contained in longer ones are dropped.
    john_smith = Name("John Smith", tag=NameTypeTag.PER)
    john_k_smith = Name("John K Smith", tag=NameTypeTag.PER)
    john_r_smith = Name("John R Smith", tag=NameTypeTag.PER)
    consolidated = Name.consolidate_names([john_smith, john_k_smith, john_r_smith])
    assert consolidated == {john_k_smith, john_r_smith}

    acme = Name("Acme Corporation", tag=NameTypeTag.ORG)
    acme_inc = Name("Acme Corporation Inc", tag=NameTypeTag.ORG)
    assert Name.consolidate_names([acme, acme_inc]) == {acme_inc}


def test_consolidate_dedups_equal_forms():
    # Case variants share one casefolded form, so they are equal Names
    # and collapse through set semantics; contains() is False between
    # equal forms.
    lower = Name("John Smith", tag=NameTypeTag.PER)
    upper = Name("John SMITH", tag=NameTypeTag.PER)
    mixed = Name("JOHN smith", tag=NameTypeTag.PER)
    assert lower == upper == mixed
    assert hash(lower) == hash(upper) == hash(mixed)
    assert lower.contains(upper) is False
    assert len(Name.consolidate_names([lower, upper, mixed])) == 1

    acme = Name("Acme Inc", tag=NameTypeTag.ORG)
    assert len(Name.consolidate_names([acme, acme])) == 1

    # The collapsed short form is then dropped by containment.
    long_name = Name("John K Smith", tag=NameTypeTag.PER)
    shorts = [lower, Name("JOHN SMITH", tag=NameTypeTag.PER)]
    assert Name.consolidate_names(shorts + [long_name]) == {long_name}


def test_cjk_name():
    name = Name("维克托·亚历山德罗维奇·卢卡申科")
    assert name.form == "维克托·亚历山德罗维奇·卢卡申科"
    assert name.norm_form == "维克托 亚历山德罗维奇 卢卡申科"
    assert name.comparable == "维克托 亚历山德罗维奇 卢卡申科"
    assert len(name.parts) == 3
    assert name.parts[0].tag == NamePartTag.UNSET
    assert name.parts[1].tag == NamePartTag.UNSET


def test_name_tag_text():
    name = Name("Hans-Peter Mueller")
    assert name.parts[0].tag == NamePartTag.UNSET

    name.tag_text(" ", NamePartTag.GIVEN)
    assert name.parts[0].tag == NamePartTag.UNSET

    name.tag_text("Jochen", NamePartTag.GIVEN)
    assert name.parts[0].tag == NamePartTag.UNSET

    name.tag_text("Hans-Peter", NamePartTag.GIVEN)
    assert name.parts[0].tag == NamePartTag.GIVEN
    assert name.parts[2].tag == NamePartTag.UNSET

    name.tag_text("Hans", NamePartTag.PATRONYMIC)
    assert name.parts[0].tag == NamePartTag.GIVEN

    # A conflicting tag degrades the part to AMBIGUOUS.
    name.tag_text("Hans", NamePartTag.FAMILY)
    assert name.parts[0].tag == NamePartTag.AMBIGUOUS

    name = Name("Butros Butros Ghali")
    name.tag_text("Butros", NamePartTag.GIVEN, max_matches=1)
    assert name.parts[1].tag == NamePartTag.UNSET

    # max_matches=1 stops at the first occurrence, also on repeat calls.
    name.tag_text("Butros", NamePartTag.GIVEN, max_matches=1)
    assert name.parts[1].tag == NamePartTag.UNSET

    name.tag_text("Butros", NamePartTag.GIVEN, max_matches=2)
    assert name.parts[1].tag == NamePartTag.GIVEN


def test_name_symbols():
    name = Name("John P Smith-Wesson")
    assert len(name.symbols) == 0
    assert len(name.spans) == 0

    symbol = Symbol(Symbol.Category.INITIAL, "p")
    assert "INITIAL" in repr(symbol)
    assert str(symbol).startswith("[INITIAL")
    name.apply_phrase("p", symbol)
    assert len(name.symbols) == 1
    assert name.symbols == {symbol}
    assert len(name.spans) == 1

    nsymbol = Symbol(Symbol.Category.NAME, "SW")
    assert nsymbol != symbol
    assert nsymbol != "SW"
    name.apply_phrase("smith wesson", nsymbol)
    assert nsymbol in name.symbols
    assert len(name.spans) == 2
    nspan = name.spans[1]
    assert nspan.symbol == nsymbol
    assert len(nspan.parts) == 2
    assert nspan == nspan
    assert "wesson" in repr(nspan)

    bsymbol = Symbol(Symbol.Category.NAME, "BANANA")
    name.apply_phrase("banana", bsymbol)
    assert bsymbol not in name.symbols

    name = Name("J R R Tolkien")
    rsymbol = Symbol(Symbol.Category.INITIAL, "r")
    name.apply_phrase("r", rsymbol)
    assert len(name.symbols) == 1


def test_apply_phrase_binds_adjacent_parts():
    # A multi-token phrase only binds where its tokens are adjacent:
    # the leading "de" must not pair with the later "la".
    sym = Symbol(Symbol.Category.NAME, "X")
    name = Name("de garcia de la cruz")
    name.apply_phrase("de la", sym)
    assert [tuple(p.index for p in s.parts) for s in name.spans] == [(2, 3)]

    name = Name("john peter smith")
    name.apply_phrase("john smith", sym)
    assert len(name.spans) == 0

    name = Name("de la cruz de la vega")
    name.apply_phrase("de la", sym)
    spans = [tuple(p.index for p in s.parts) for s in name.spans]
    assert spans == [(0, 1), (3, 4)]


def test_apply_phrase_idempotent():
    # A second tagger run with the same (phrase, symbol) adds no spans.
    name = Name("John Smith", tag=PER)
    sym = Symbol(Symbol.Category.NAME, "Q42")
    name.apply_phrase("smith", sym)
    spans_after_first = list(name.spans)
    name.apply_phrase("smith", sym)
    assert list(name.spans) == spans_after_first


def test_apply_part_keyed_on_part_identity():
    # The apply_part dedup keys on part identity, not surface form:
    # two same-form parts each get their own span, while a repeat
    # tagger run over the same part stays a no-op.
    name = Name("A A Milne")
    symbol = Symbol(Symbol.Category.INITIAL, "a")
    name.apply_part(name.parts[0], symbol)
    name.apply_part(name.parts[1], symbol)
    assert len(name.spans) == 2
    covered = {part.index for span in name.spans for part in span.parts}
    assert covered == {0, 1}

    name.apply_part(name.parts[0], symbol)
    name.apply_part(name.parts[1], symbol)
    assert len(name.spans) == 2


@pytest.mark.parametrize(
    "outer, inner, tag, expected",
    [
        ("John Smith", "John Smith", PER, False),
        ("John Smith Jr.", "John Smith", PER, True),
        ("John Smith", "John Smith Jr.", PER, False),
        ("John Smith Sr.", "John Smith", PER, True),
        ("John Smith", "John Smith Sr.", PER, False),
        ("John Smith", "Jane Smith", PER, False),
        ("Jane Smith", "John Smith", PER, False),
        ("John Randolph Smith", "John Smith", PER, True),
        ("John Smith", "John Randolph Smith", PER, False),
        # PER containment ignores token order.
        ("John Smith", "Smith, John", PER, True),
        ("Smith, John", "John Smith", PER, True),
        ("Smith, John Richard", "John Smith", PER, True),
        ("John Smith", "Smith, John Richard", PER, False),
        # ORG containment is substring containment of the norm form,
        # which also matches inside a longer token.
        ("Banana Republic Inc.", "Banana Republic", ORG, True),
        ("Banana Republic", "Banana Republic Inc.", ORG, False),
        ("Banana Republics Inc.", "Banana Republic", ORG, True),
        ("Banana Republic", "Banana Republics Inc.", ORG, False),
        ("Republic Banana Inc", "Banana Republic Inc", ORG, False),
        ("Banana Republic Inc", "Republic Banana Inc", ORG, False),
        # An unknown name type never contains anything.
        ("John Smith", "John Smith Jr.", NameTypeTag.UNK, False),
    ],
)
def test_name_contains(outer: str, inner: str, tag: NameTypeTag, expected: bool) -> None:
    assert Name(outer, tag=tag).contains(Name(inner, tag=tag)) is expected


def test_name_contains_matches_initials() -> None:
    # A shared INITIAL symbol lets "R." stand in for "Randolph".
    symbol = Symbol(Symbol.Category.INITIAL, "r")
    full = Name("John Randolph Smith", tag=PER)
    full.apply_phrase("randolph", symbol)
    initial = Name("John R. Smith", tag=PER)
    initial.apply_phrase("r", symbol)
    assert full.contains(initial) is True
    assert initial.contains(full) is False
