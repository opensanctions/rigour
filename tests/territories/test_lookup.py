import pytest

from rigour.territories import lookup_by_identifier, lookup_territory


def test_lookup_by_identifier():
    """Test the lookup_by_identifier function."""
    territory = lookup_by_identifier("US")
    assert territory is not None
    assert territory.code == "us"

    # Test with a QID
    territory = lookup_territory("Q30")  # QID for the United States
    assert territory is not None
    assert territory.code == "us"

    territory = lookup_by_identifier("XYZ")
    assert territory is None


def test_lookup_territory():
    """Test the lookup_territory function."""
    territory = lookup_territory("United States")
    assert territory is not None
    assert territory.code == "us"

    territory = lookup_territory("United States of America")
    assert territory is not None
    assert territory.code == "us"

    territory = lookup_territory("USA")
    assert territory is not None
    assert territory.code == "us"

    territory = lookup_territory("Nonexistent Territory")
    assert territory is None


def test_to_code():
    terr = lookup_territory("Germany")
    assert terr and terr.code == "de"

    terr = lookup_territory("UK")
    assert terr and terr.code == "gb"

    terr = lookup_territory("North Macedonia")
    assert terr and terr.code == "mk"

    assert lookup_territory("Nothing") is None

    terr = lookup_territory("Российская Федерация")
    assert terr and terr.code == "ru"


def test_weird_places():
    terr = lookup_territory("European Union")
    assert terr and terr.code == "eu"

    terr = lookup_territory("Kosovo")
    assert terr and terr.code == "xk"

    terr = lookup_territory("Palestine")
    assert terr and terr.code == "ps"

    terr = lookup_territory("Narnia")
    assert terr is None


def test_non_standard_codes():
    terr = lookup_territory("Taiwan")
    assert terr and terr.code == "tw"

    terr = lookup_territory("Abkhazia")
    assert terr and terr.code == "ge-ab"

    terr = lookup_territory("South Ossetia")
    assert terr and terr.code == "x-so"


def test_fuzzy_matching():
    terr = lookup_territory("Rossiyskaya Federacia", fuzzy=True)
    assert terr and terr.code == "ru"
    terr = lookup_territory("Falklands Islands", fuzzy=True)
    assert terr and terr.code == "fk"
    terr = lookup_territory("TGermany", fuzzy=True)
    assert terr and terr.code == "de"
    terr = lookup_territory("Palestinä", fuzzy=True)
    assert terr and terr.code == "ps"
    terr = lookup_territory("Narnia", fuzzy=True)
    assert terr is None


def test_britain():
    terr = lookup_territory("Scotland")
    assert terr and terr.code == "gb-sct"
    terr = lookup_territory("Wales")
    assert terr and terr.code == "gb-wls"
    terr = lookup_territory("Northern Ireland")
    assert terr and terr.code == "gb-nir"
    terr = lookup_territory("Wales")
    assert terr and terr.code == "gb-wls"
    terr = lookup_territory("United Kingdom of Great Britain and Northern Ireland")
    assert terr and terr.code == "gb"
    misspelled = "United Kigdom fo Great Britain and Northern Ireland"
    terr = lookup_territory(misspelled, fuzzy=True)
    assert terr and terr.code == "gb"
    terr = lookup_territory(misspelled, fuzzy=False)
    assert terr is None


def test_lookup_accent_folding():
    terr = lookup_territory("Aland")
    assert terr and terr.code == "ax"

    terr = lookup_territory("Sao Tome and Principe")
    assert terr and terr.code == "st"


def test_places_lookup():
    terr = lookup_territory("Teheran")
    assert terr and terr.code == "ir"

    terr = lookup_territory("London, United Kingdom")
    assert terr and terr.code == "gb-eng"

    # A place never shadows a territory's own name.
    terr = lookup_territory("Iran")
    assert terr and terr.code == "ir"


@pytest.mark.parametrize(
    ("text", "code"),
    [
        ("Kano State", "ng-kn"),
        ("Lagos", "ng-la"),
        ("Abuja", "ng-fc"),
        ("Niger State", "ng-ni"),
        ("Niger", "ne"),
        ("Gauteng", "za-gp"),
        ("ZA-NL", "za-kzn"),
        ("North West", "za-nw"),
        ("Q503936", "ng-ba"),
    ],
)
def test_subdivision_lookup(text: str, code: str):
    """Subdivisions resolve by name, place, code and QID without shadowing countries."""
    terr = lookup_territory(text)
    assert terr is not None
    assert terr.code == code
