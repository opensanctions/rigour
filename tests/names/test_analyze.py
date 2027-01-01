"""Tests for rigour.names.analyze.analyze_names."""

from concurrent.futures import ThreadPoolExecutor
from typing import Any

import pytest

from rigour.names import (
    Name,
    NamePartTag,
    NameTypeTag,
    Symbol,
    analyze_names,
)
from rigour.names.part import NamePart, Span

PER = NameTypeTag.PER
ORG = NameTypeTag.ORG
ENT = NameTypeTag.ENT
GIVEN = NamePartTag.GIVEN
FAMILY = NamePartTag.FAMILY
Cat = Symbol.Category


def _analyze(
    type_tag: NameTypeTag,
    text: str,
    part_tags: dict[NamePartTag, list[str]] | None = None,
    **kwargs: Any,
) -> Name:
    """Analyze one input string and return the single resulting Name."""
    names = analyze_names(type_tag, [text], part_tags, **kwargs)
    assert len(names) == 1, f"expected 1 Name, got {len(names)}: {names}"
    return next(iter(names))


def _tags(name: Name) -> dict[str, NamePartTag]:
    return {part.form: part.tag for part in name.parts}


def _has(name: Name, category: Symbol.Category) -> bool:
    return any(sym.category == category for sym in name.symbols)


# --- person names and part tags ---


def test_person_basic() -> None:
    name = _analyze(PER, "John Doe")
    assert name.tag == PER
    assert name.form == "john doe"
    assert [part.form for part in name.parts] == ["john", "doe"]


@pytest.mark.parametrize(
    "text, part_tags, expected",
    [
        (
            "John Doe",
            {GIVEN: ["John"], FAMILY: ["Doe"]},
            {"john": GIVEN, "doe": FAMILY},
        ),
        (
            "Vladimir Vladimirovitch Putin",
            {GIVEN: ["Vladimir"], NamePartTag.MIDDLE: ["Vladimirovitch"], FAMILY: ["Putin"]},
            {"vladimir": GIVEN, "vladimirovitch": NamePartTag.MIDDLE, "putin": FAMILY},
        ),
        # A multi-token value tags every token it spells out.
        (
            "Jean Claude Juncker",
            {GIVEN: ["Jean Claude"], FAMILY: ["Juncker"]},
            {"jean": GIVEN, "claude": GIVEN, "juncker": FAMILY},
        ),
    ],
)
def test_part_tags_applied(
    text: str,
    part_tags: dict[NamePartTag, list[str]],
    expected: dict[str, NamePartTag],
) -> None:
    assert _tags(_analyze(PER, text, part_tags)) == expected


def test_part_tags_first_writer_wins_in_dict_order() -> None:
    # The dict's insertion order decides which tag lands on a part
    # claimed twice. A later compatible tag no-ops; a later
    # incompatible one degrades the part to AMBIGUOUS.
    middle = NamePartTag.MIDDLE
    honorific = NamePartTag.HONORIFIC
    jean = "Jean Dupont"
    assert _tags(_analyze(PER, jean, {GIVEN: ["Jean"], middle: ["Jean"]}))["jean"] == GIVEN
    assert _tags(_analyze(PER, jean, {middle: ["Jean"], GIVEN: ["Jean"]}))["jean"] == middle
    don = "Don Camillo"
    assert _tags(_analyze(PER, don, {GIVEN: ["Don"], honorific: ["Don"]}))["don"] == GIVEN
    assert (
        _tags(_analyze(PER, don, {honorific: ["Don"], GIVEN: ["Don"]}))["don"]
        == NamePartTag.AMBIGUOUS
    )


@pytest.mark.parametrize(
    "text, part_tags, infer_initials, rewrite, expected",
    [
        # Single-char parts get INITIAL only on request (query side).
        ("J Smith", None, True, True, True),
        ("J Smith", None, False, True, False),
        ("J Doe", None, True, False, True),
        ("J Doe", None, False, False, False),
        # Multi-char parts get INITIAL only when tagged GIVEN/MIDDLE/….
        ("John Doe", None, False, False, False),
        ("John Doe", {GIVEN: ["John"], FAMILY: ["Doe"]}, False, False, True),
    ],
)
def test_initial_symbols(
    text: str,
    part_tags: dict[NamePartTag, list[str]] | None,
    infer_initials: bool,
    rewrite: bool,
    expected: bool,
) -> None:
    name = _analyze(
        PER, text, part_tags, infer_initials=infer_initials, rewrite=rewrite
    )
    assert (Symbol(Cat.INITIAL, "j") in name.symbols) is expected


# --- ENT routing ---


@pytest.mark.parametrize(
    "text, rewrite, tag, person_tagged, org_class",
    [
        pytest.param("Acme Limited Liability Partnership", True, ORG, None, None, id="llp-3char-upgrades"),
        pytest.param("Schmidt GmbH", True, ORG, False, None, id="gmbh-upgrades-skips-person-tagger"),
        pytest.param("Eli Lilly Limited Liability Partnership", True, ORG, False, None, id="known-person-in-org-skips-person-tagger"),
        pytest.param("Benevolent, LLC", False, ORG, None, None, id="raw-llc-upgrades"),
        pytest.param("Apollo Missions Archive", True, ENT, None, None, id="no-org-class-stays-ent"),
        pytest.param("Benevolent Foundation", False, ENT, None, None, id="raw-no-org-class-stays-ent"),
        pytest.param("Vladimir Putin", True, ENT, True, None, id="no-org-class-runs-person-tagger"),
        # "ii" carries a 2-char ORG_CLASS span: below the upgrade
        # threshold, so Roman-numeralled person names stay ENT.
        pytest.param("Smith II", False, ENT, True, True, id="short-org-class-stays-ent"),
    ],
)
def test_ent_upgrade_routing(
    text: str,
    rewrite: bool,
    tag: NameTypeTag,
    person_tagged: bool | None,
    org_class: bool | None,
) -> None:
    # An ORG_CLASS span of >= 3 chars upgrades ENT to ORG and skips the
    # person tagger; otherwise the person tagger runs and the tag stays.
    name = _analyze(ENT, text, rewrite=rewrite)
    assert name.tag == tag
    if person_tagged is not None:
        assert _has(name, Cat.NAME) is person_tagged, name.symbols
    if org_class is not None:
        assert _has(name, Cat.ORG_CLASS) is org_class, name.symbols


# --- rewrite stage ---


@pytest.mark.parametrize(
    "type_tag, text, rewrite, form, original",
    [
        (ORG, "Siemens Aktiengesellschaft", True, "siemens ag", "Siemens Aktiengesellschaft"),
        (ORG, "The Siemens Aktiengesellschaft", True, "siemens ag", "The Siemens Aktiengesellschaft"),
        (ORG, "The\x1dSiemens Aktiengesellschaft", True, "siemens ag", "The\x1dSiemens Aktiengesellschaft"),
        (PER, "Mr. John Smith", True, "john smith", "John Smith"),
        (PER, "Dr.\x1cAnne   Marie", True, "anne   marie", "Anne   Marie"),
        (NameTypeTag.OBJ, "M/V Oceanic", True, "oceanic", "M/V Oceanic"),
        (NameTypeTag.OBJ, "M/V\x1eOceanic", True, "oceanic", "M/V\x1eOceanic"),
        (NameTypeTag.OBJ, "M/V Oceanic", False, "m/v oceanic", "M/V Oceanic"),
    ],
)
def test_rewrite_prefixes_and_org_types(
    type_tag: NameTypeTag, text: str, rewrite: bool, form: str, original: str
) -> None:
    name = _analyze(type_tag, text, rewrite=rewrite)
    assert name.form == form
    assert name.original == original


def test_rewrite_org_type_emits_org_class() -> None:
    assert _has(_analyze(ORG, "Siemens Aktiengesellschaft"), Cat.ORG_CLASS)


@pytest.mark.parametrize(
    "type_tag, text",
    [
        (NameTypeTag.OBJ, "Hubble Space Telescope"),
        (NameTypeTag.UNK, "some mystery string"),
    ],
)
def test_untagged_types_get_no_symbols(type_tag: NameTypeTag, text: str) -> None:
    name = _analyze(type_tag, text)
    assert name.tag == type_tag
    assert name.symbols == set()


# --- input handling ---


def test_dedup_and_empty_input() -> None:
    names = analyze_names(ORG, ["IBM", "ibm", "Ibm"])
    assert [n.form for n in names] == ["ibm"]
    assert analyze_names(PER, []) == set()
    assert analyze_names(ORG, []) == set()


def test_consolidate_drops_contained_names() -> None:
    # PER containment ignores adjacency: "Vladimir Putin" is inside
    # "Vladimir Vladimirovitch Putin".
    adjacent = ["John Smith", "John R Smith"]
    slavic = ["Vladimir Putin", "Vladimir Vladimirovitch Putin"]
    assert [n.form for n in analyze_names(PER, adjacent)] == ["john r smith"]
    assert [n.form for n in analyze_names(PER, slavic)] == [
        "vladimir vladimirovitch putin"
    ]
    # consolidate=False is the indexer mode that keeps partial names.
    assert len(analyze_names(PER, adjacent, consolidate=False)) == 2
    assert len(analyze_names(PER, slavic, consolidate=False)) == 2


# --- numbers ---


@pytest.mark.parametrize(
    "type_tag, text, kwargs, num_form, present, absent",
    [
        (ORG, "123456789 Battalion", {"numerics": True}, "123456789", {"123456789"}, set()),
        pytest.param(
            ORG, "Acme 5077746887312", {"numerics": True}, "5077746887312",
            {"5077746887312"}, {"1095543440"}, id="regression-226-no-u32-truncation",
        ),
        # numerics=False keeps the NUM part tag but emits no symbol.
        (ORG, "123456789 Battalion", {"numerics": False}, "123456789", set(), {"123456789"}),
        (ENT, "123456789 Batallion", {"rewrite": False}, "123456789", {"123456789"}, set()),
        (ENT, "Rungra-888", {"rewrite": False}, "888", {"888"}, set()),
        (PER, "Jean-Claude, 2", {"rewrite": False}, "2", set(), set()),
        # Ordinal spellings all reach NUMERIC:5 via the ordinal corpus.
        (ENT, "5. Batallion", {"rewrite": False}, None, {"5"}, set()),
        (ENT, "5 Batallion", {"rewrite": False}, None, {"5"}, set()),
        (ENT, "Fifth Batallion", {"rewrite": False}, None, {"5"}, set()),
    ],
)
def test_numeric_parts(
    type_tag: NameTypeTag,
    text: str,
    kwargs: dict[str, bool],
    num_form: str | None,
    present: set[str],
    absent: set[str],
) -> None:
    name = _analyze(type_tag, text, **kwargs)
    if num_form is not None:
        assert _tags(name)[num_form] == NamePartTag.NUM
    numeric_ids = {s.id for s in name.symbols if s.category == Cat.NUMERIC}
    assert present <= numeric_ids, numeric_ids
    assert not (absent & numeric_ids), numeric_ids


def test_symbols_off() -> None:
    # symbols=False suppresses every symbol, including INITIAL from
    # infer_initials, but part-tag inference and part_tags still apply.
    assert _analyze(ORG, "Siemens 123456789 Aktiengesellschaft", symbols=False).symbols == set()
    assert _analyze(PER, "J Smith", infer_initials=True, symbols=False).symbols == set()
    name = _analyze(
        ORG,
        "Acme 123456789 Holdings",
        {NamePartTag.LEGAL: ["Holdings"]},
        symbols=False,
    )
    assert name.symbols == set()
    assert _tags(name)["123456789"] == NamePartTag.NUM
    assert _tags(name)["holdings"] == NamePartTag.LEGAL


# --- tagger output (rewrite=False: tagger on literal input) ---


@pytest.mark.parametrize(
    "text, comparable, symbols",
    [
        ("John Doe", "john doe", {Symbol(Cat.NAME, "Q4925477")}),
        ("أسامة", "أسامة", set()),
        # Overlapping AC matching: every recognised phrase lands.
        (
            "jeong jae ho",
            "jeong jae ho",
            {
                Symbol(Cat.NAME, "Q17151901"),
                Symbol(Cat.NAME, "Q37489860"),
                Symbol(Cat.NAME, "Q69509157"),
                Symbol(Cat.NAME, "Q104377081"),
                Symbol(Cat.NAME, "Q16255943"),
            },
        ),
    ],
)
def test_person_tagger_symbols(  # corpus-dependent
    text: str, comparable: str, symbols: set[Symbol]
) -> None:
    name = _analyze(PER, text, rewrite=False)
    assert name.comparable == comparable
    assert symbols <= name.symbols


def test_tagger_emits_overlapping_spans() -> None:
    spans = {s.comparable for s in _analyze(PER, "Jean-Claude", rewrite=False).spans}
    assert {"jean", "claude", "jean claude"} <= spans


def test_tagger_spans_cover_adjacent_parts() -> None:
    # The tagger matches phrases on contiguous tokens; the spans it
    # attaches must cover contiguous part indices too.
    name = _analyze(PER, "Maria de Garcia de la Cruz")
    for span in name.spans:
        idx = [p.index for p in span.parts]
        assert idx == list(range(idx[0], idx[0] + len(idx))), span


def test_tagger_no_duplicate_spans_on_repeated_tokens() -> None:
    # regression: #197. `bin` occurs twice and carries several symbols.
    name = _analyze(PER, "Isa Bin Tarif Al Bin Ali")
    keys = [
        (s.symbol.category, s.symbol.id, tuple(id(p) for p in s.parts))
        for s in name.spans
    ]
    assert len(keys) == len(set(keys))


@pytest.mark.parametrize(
    "text, symbols",
    [
        ("Doe Industries (New York) Inc.", {Symbol(Cat.LOCATION, "us-ny")}),
        ('ООО "АЯС 2000"', {Symbol(Cat.ORG_CLASS, "LLC"), Symbol(Cat.NUMERIC, 2000)}),
        # المحدودة is an alias of a compare="Ltd" spec: class evidence
        # must not depend on the compare rewrite having run.
        ("شركة أرامكو السعودية المحدودة", {Symbol(Cat.ORG_CLASS, "LLC")}),
        # Han generic components tag once a separator lets the word
        # boundary check reach them.
        ("河北建设 集团 股份有限公司", {Symbol(Cat.SYMBOL, "GRP"), Symbol(Cat.ORG_CLASS, "JSC")}),
        ("赣州集达 建筑 工程 有限公司", {Symbol(Cat.DOMAIN, "ENG"), Symbol(Cat.DOMAIN, "CONSTRUCTION")}),
        ("阿克苏 恒嘉 商贸 有限公司", {Symbol(Cat.SYMBOL, "TRADE")}),
        ("哈密 万佳 房地产 开发 有限责任公司", {Symbol(Cat.SYMBOL, "DEV"), Symbol(Cat.ORG_CLASS, "LLC")}),
        ("日立 有限責任会社", {Symbol(Cat.ORG_CLASS, "LLC")}),
        (
            "三井住友トラスト ホールディングス 株式会社",
            {Symbol(Cat.ORG_CLASS, "JSC"), Symbol(Cat.SYMBOL, "HOLDING")},
        ),
        ("삼성 유한공사", {Symbol(Cat.ORG_CLASS, "LLC")}),
        ("합장강 무역 회사", {Symbol(Cat.SYMBOL, "TRADE")}),
        # Common accented words are also listed unaccented.
        ("Societe de Minage", {Symbol(Cat.SYMBOL, "CO")}),
    ],
)
def test_org_tagger_symbols(text: str, symbols: set[Symbol]) -> None:  # corpus-dependent
    name = _analyze(ORG, text, rewrite=False)
    assert symbols <= name.symbols, name.symbols


@pytest.mark.parametrize(
    "text, symbol",
    [
        # Turkish "tıp" (medicine), Latvian "(jū)" (legal form).
        ("Silver Tip Energy", Symbol(Cat.DOMAIN, "MEDICAL")),
        ("Kim Yong Ju", Symbol(Cat.ORG_CLASS, "JSC")),
    ],
)
def test_ambiguous_unaccented_words_are_not_tagged(text: str, symbol: Symbol) -> None:
    assert symbol not in _analyze(ORG, text, rewrite=False).symbols


def test_org_class_needs_word_boundary() -> None:
    # Short legal-form tokens must not match inside longer words, and
    # CJK characters count as word characters.
    samsung = _analyze(ORG, "Samsung Electronics", rewrite=False)
    assert not any(s.symbol.category == Cat.ORG_CLASS for s in samsung.spans)
    cjk = _analyze(ORG, "招商银行有限公司", rewrite=False)
    assert Symbol(Cat.ORG_CLASS, "LLC") not in cjk.symbols


@pytest.mark.parametrize(
    "text, symbols, legal_forms",
    [
        ("ООО Газпром", {Symbol(Cat.ORG_CLASS, "LLC")}, ["ооо"]),
        # Periods are stripped, so the alias matches as three tokens.
        ("Faberlic Europe Sp. z o.o.", {Symbol(Cat.ORG_CLASS, "LLC")}, ["sp", "z", "oo"]),
        (
            "Siemens AG GmbH",
            {Symbol(Cat.ORG_CLASS, "JSC"), Symbol(Cat.ORG_CLASS, "LLC")},
            ["ag", "gmbh"],
        ),
    ],
)
def test_org_class_parts_tagged_legal(
    text: str, symbols: set[Symbol], legal_forms: list[str]
) -> None:
    name = _analyze(ORG, text, rewrite=False)
    assert symbols <= name.symbols
    assert [p.form for p in name.parts if p.tag == NamePartTag.LEGAL] == legal_forms


def test_org_spans_in_order() -> None:
    name = _analyze(ORG, "Doe Industries, Inc.", rewrite=False)
    assert name.comparable == "doe industries inc"
    assert Symbol(Cat.SYMBOL, "INDUSTRY") in name.symbols
    assert len(name.spans) == 2
    assert name.spans[0].symbol.category == Cat.SYMBOL
    llc_span = name.spans[1]
    assert llc_span.symbol.category == Cat.ORG_CLASS
    assert llc_span.symbol.id == "LLC"
    assert all(part.tag == NamePartTag.LEGAL for part in llc_span.parts)


def test_legal_parts_sort_last() -> None:
    name = _analyze(ORG, "OOO ORION", rewrite=False)
    assert NamePart.tag_sort(list(name.parts))[0].form == "orion"


def test_stopwords_tagged_stop() -> None:
    tags = _tags(_analyze(ENT, "The Bow and Arrow", rewrite=False))
    assert tags["the"] == NamePartTag.STOP
    assert tags["and"] == NamePartTag.STOP
    assert tags["bow"] == NamePartTag.UNSET


def test_analysis_preserves_shared_parts() -> None:
    name = _analyze(PER, "J Smith", infer_initials=True)
    initial = next(s for s in name.spans if s.symbol.category == Cat.INITIAL)
    part = initial.parts[0]
    assert part is name.parts[0]
    before = hash(name), hash(part), hash(initial)
    name.tag_text("J", GIVEN)
    assert part.tag == GIVEN
    part.tag = FAMILY
    assert name.parts[0].tag == FAMILY
    assert (hash(name), hash(part), hash(initial)) == before
    assert next(iter(Name.consolidate_names([name]))) is name

    standalone = NamePart("smith", 1)
    span = Span([standalone], Symbol(Cat.NAME, "test"))
    assert span.parts[0] is standalone
    name.spans.append(span)
    assert span.symbol in name.symbols


def test_parallel_analysis() -> None:
    inputs = ["J Smith", "Петро Іванов", "李小明", "Fund 123456"]

    def snapshot(text: str) -> tuple[Any, ...]:
        name = _analyze(PER, text, infer_initials=True)
        return (
            name.form,
            name.comparable,
            tuple((p.tag, p.comparable, p.metaphone) for p in name.parts),
            tuple((s.symbol, tuple(p.index for p in s.parts)) for s in name.spans),
        )

    expected = [snapshot(text) for text in inputs]
    with ThreadPoolExecutor(max_workers=4) as pool:
        assert list(pool.map(snapshot, inputs * 16)) == expected * 16
