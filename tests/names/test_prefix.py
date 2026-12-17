from rigour.names.prefix import (
    remove_obj_prefixes,
    remove_org_prefixes,
    remove_person_prefixes,
)


def test_remove_person_prefixes() -> None:
    assert remove_person_prefixes("Mr. John Doe") == "John Doe"
    assert remove_person_prefixes("Pvty Doe") == "Pvty Doe"
    assert remove_person_prefixes("Mr John Doe") == "John Doe"
    assert remove_person_prefixes("Lady Buckethead") == "Buckethead"
    assert remove_person_prefixes("LadyBucket") == "LadyBucket"


def test_remove_org_prefixes() -> None:
    assert remove_org_prefixes("The Charitable Trust") == "Charitable Trust"
    assert (
        remove_org_prefixes("The\x1dSiemens Aktiengesellschaft")
        == "Siemens Aktiengesellschaft"
    )


def test_remove_obj_prefixes() -> None:
    assert remove_obj_prefixes("M/V Oceanic") == "Oceanic"
    assert remove_obj_prefixes("M/V\x1eOceanic") == "Oceanic"
    assert remove_obj_prefixes("M.V. Oceanic") == "Oceanic"
    assert remove_obj_prefixes("m v oceanic") == "oceanic"
    assert remove_obj_prefixes("M/T Oceanic") == "Oceanic"
    assert remove_obj_prefixes("mt oceanic") == "oceanic"
    assert remove_obj_prefixes("SS Oceanic") == "Oceanic"
    assert remove_obj_prefixes("Mtwara Dawn") == "Mtwara Dawn"


def test_prefix_boundaries() -> None:
    assert remove_person_prefixes("") == ""
    assert remove_person_prefixes("Dr.") == "Dr."
    assert remove_person_prefixes("Dr. ") == ""
    assert remove_person_prefixes("Dr.Smith") == "Dr.Smith"
    assert remove_person_prefixes("… Dr. Dr.\x1cAnne   Marie") == "Anne   Marie"
    assert remove_person_prefixes("Dr.\x1fAli\u200cReza  ") == "Ali\u200cReza  "


def test_unicode_prefixes() -> None:
    # Rust's Unicode case folding keeps dotted and dotless I distinct
    # from ASCII i. Combining marks and joiners count as word characters.
    for name in ("SİR Ali", "Sır Ali", "\u0301Dr. Alice", "\u200dDr. Alice"):
        assert remove_person_prefixes(name) == name
