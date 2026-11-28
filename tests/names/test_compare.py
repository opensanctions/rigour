import pytest

from rigour.names.compare import Alignment, CompareConfig, compare_parts
from rigour.names.part import NamePart


def parts(*forms: str) -> list[NamePart]:
    return [NamePart(form, i) for i, form in enumerate(forms)]


def test_every_part_in_exactly_one_cluster() -> None:
    assert compare_parts([], []) == []

    out = compare_parts(parts("vladimir", "putin"), [])
    assert sum(len(c.qps) + len(c.rps) for c in out) == 2
    # Unmatched parts come back as solo clusters scoring zero.
    assert all((not c.qps or not c.rps) for c in out)
    assert all(c.score == 0.0 for c in out)

    out = compare_parts(parts("vladimir", "vladimirovich", "putin"), parts("vladimir", "putin"))
    assert sorted(p.form for c in out for p in c.qps) == ["putin", "vladimir", "vladimirovich"]
    assert sorted(p.form for c in out for p in c.rps) == ["putin", "vladimir"]


def test_identical_parts() -> None:
    for forms in [("vladimir", "putin"), ("john", "smith")]:
        out = compare_parts(parts(*forms), parts(*forms))
        assert len(out) == 2
        for comp in out:
            assert len(comp.qps) == 1
            assert len(comp.rps) == 1
            assert comp.score == 1.0
            # Residue alignments are non-symbolic.
            assert comp.symbol is None
    assert any(a.qstr == "john" and a.rstr == "john" for a in out)
    assert any(a.qstr == "smith" and a.rstr == "smith" for a in out)


def test_alignment_keeps_part_identity() -> None:
    # Callers use identity to look back into their own metadata.
    p_qry = NamePart("vladimir", 0)
    p_res = NamePart("vladimir", 0)
    out = compare_parts([p_qry], [p_res])
    assert len(out) == 1
    assert out[0].qps[0] is p_qry
    assert out[0].rps[0] is p_res
    r = repr(out[0])
    assert r.startswith("<Alignment(")
    assert "score=" in r


def test_single_fuzzy_edit_keeps_high_score() -> None:
    out = compare_parts(parts("vladimir"), parts("vladimer"))
    assert len(out) == 1
    assert len(out[0].qps) == 1 and len(out[0].rps) == 1
    assert 0.6 < out[0].score < 1.0


@pytest.mark.parametrize(
    "qry, res",
    [
        # More edits than the length-dependent budget allows.
        ("abcdefgh", "zzzzzzzz"),
        # Tokens under the length floor tolerate no edit at all:
        # initials, 2-char given names, hull suffixes.
        ("ab", "ac"),
    ],
)
def test_budget_cliff_zeroes_score(qry: str, res: str) -> None:
    assert all(c.score == 0.0 for c in compare_parts(parts(qry), parts(res)))


@pytest.mark.parametrize(
    "better, worse",
    [
        # A confusable substitute ("0"/"o") is cheaper than a default one.
        (("contr0l", "control"), ("contrxl", "control")),
        # A digit edit is costlier than a letter edit, in any script.
        (("fundabcd", "fundabce"), ("fund2024", "fund2025")),
        (("abcdefx", "abcdefy"), ("abcdef٣", "abcdef٤")),
    ],
)
def test_edit_cost_tiers(better: tuple[str, str], worse: tuple[str, str]) -> None:
    high = compare_parts(parts(better[0]), parts(better[1]))
    low = compare_parts(parts(worse[0]), parts(worse[1]))
    assert high[0].score > low[0].score


def test_token_merge_is_cheap() -> None:
    merged = compare_parts(parts("vanderbilt"), parts("van", "der", "bilt"))
    paired = [c for c in merged if c.qps and c.rps]
    assert len(paired) >= 1
    assert all(c.score > 0.5 for c in paired)


def test_score_is_in_unit_interval() -> None:
    fixtures = [
        (parts("john", "smith"), parts("jon", "smyth")),
        (parts("vladimir"), parts("vladimer")),
        (parts("a"), parts("z")),
        (parts("apple", "banana"), parts("cherry", "date")),
    ]
    for qry, res in fixtures:
        for comp in compare_parts(qry, res):
            assert 0.0 <= comp.score <= 1.0


def test_compare_config_fields() -> None:
    cfg = CompareConfig()
    assert cfg.cost_sep_drop == 0.2
    assert cfg.cost_confusable == 0.7
    assert cfg.cost_digit == 1.5
    assert cfg.budget_log_base == 2.35
    assert cfg.budget_short_floor == 2.0
    assert cfg.budget_tolerance == 1.0
    assert cfg.cluster_overlap_min == 0.51

    cfg = CompareConfig(cost_digit=0.3, budget_tolerance=2.5)
    assert cfg.cost_digit == 0.3
    assert cfg.budget_tolerance == 2.5
    assert cfg.cost_sep_drop == 0.2

    with pytest.raises(AttributeError):
        cfg.cost_digit = 0.99  # type: ignore[misc]


def test_compare_config_drives_scoring() -> None:
    # An all-defaults config reproduces config=None bit-for-bit.
    qry = parts("vladimer", "putin")
    res = parts("vladimir", "putin")
    default = compare_parts(qry, res, config=CompareConfig())
    assert [c.score for c in compare_parts(qry, res)] == [c.score for c in default]

    # At letter cost, a digit edit scores like a letter edit.
    cfg = CompareConfig(cost_digit=1.0)
    digit = compare_parts(parts("fund2024"), parts("fund2025"), config=cfg)
    letter = compare_parts(parts("fundabcd"), parts("fundabce"))
    assert digit[0].score == letter[0].score

    # The same pair fails the cap when strict and passes when permissive.
    qry, res = parts("abcdefghij"), parts("zzcdefghzz")
    strict = compare_parts(qry, res, config=CompareConfig(budget_tolerance=0.5))
    permissive = compare_parts(qry, res, config=CompareConfig(budget_tolerance=3.0))
    assert strict[0].score <= permissive[0].score
    assert strict[0].score == 0.0
    assert permissive[0].score > 0.0


def test_score_weight_setters_accept_ints() -> None:
    # PEP 484's numeric tower: an int is assignable to a float field
    # and reads back as float; non-numeric values raise.
    a = Alignment(parts("john"), parts("john"))
    a.score = 1
    assert isinstance(a.score, float)
    assert a.score == 1.0
    a.weight = 2
    assert isinstance(a.weight, float)
    assert a.weight == 2.0
    a.score = 0.5
    assert a.score == 0.5
    with pytest.raises(TypeError):
        a.score = "high"  # type: ignore[assignment]
    with pytest.raises(TypeError):
        a.weight = None  # type: ignore[assignment]


def test_public_exports() -> None:
    from rigour.names import Alignment as Top
    from rigour.names import compare_parts as top_fn

    assert Top is Alignment
    assert top_fn is compare_parts
