from collections import Counter
from typing import Any, TypedDict

import yaml
from normality import ascii_text, squash_spaces

from genscripts.util import (
    RESOURCES_PATH,
    RUST_DATA_PATH,
    norm_string,
    write_json,
)


class OrgTypeSpec(TypedDict, total=False):
    """One org-type record. Inlined here since `rigour.data.types`
    (the previous home of this TypedDict) was retired when the
    Python tagger moved to Rust."""

    display: str | None
    compare: str | None
    generic: str | None
    aliases: list[str]


def _sorted_unique_norm(values: list[str]) -> list[str]:
    """Normalise, dedupe, and sort a flat string list — stable JSON out."""
    return sorted({norm_string(v) for v in values if norm_string(v)})


def generate_name_stopwords_file() -> None:
    """Emit `rust/data/names/stopwords.json` — an object of sorted
    de-duplicated normalised string lists, except `name_split_phrases`,
    which maps each group (`alias`, `former`) to such a list. Rust uses
    the prefix lists directly and exposes split phrases and generic
    person names to Python."""
    stopwords_path = RESOURCES_PATH / "names" / "stopwords.yml"
    with open(stopwords_path, "r", encoding="utf-8") as ufh:
        name_data: dict[str, Any] = yaml.safe_load(ufh.read())

    out_data: dict[str, Any] = {}
    for key, value in name_data.items():
        # YAML section names arrive as SCREAMING_SNAKE_CASE; lower-case
        # them for serde-friendly snake_case field names on the Rust
        # side.
        if isinstance(value, dict):
            groups = {g: _sorted_unique_norm(v) for g, v in value.items()}
            seen: set[str] = set()
            for group, phrases in groups.items():
                lowered = {p.lower() for p in phrases}
                if lowered & seen:
                    raise ValueError(f"{key}: {group} overlaps: {lowered & seen}")
                seen |= lowered
            out_data[key.strip().lower()] = groups
        else:
            out_data[key.strip().lower()] = _sorted_unique_norm(value)

    out_path = RUST_DATA_PATH / "names" / "stopwords.json"
    out_path.parent.mkdir(parents=True, exist_ok=True)
    write_json(out_path, out_data, indent=True)


def generate_symbols_file() -> None:
    """Emit `rust/data/names/symbols.json` with the five nested-dict
    sections from `resources/names/symbols.yml` (`org_symbols`,
    `org_domains`, `person_symbols`, `person_nick`,
    `person_name_parts`). Consumed by the Rust tagger
    (`rust/src/names/symbols.rs`); no Python-side accessor — symbols
    are an internal detail of the tagger."""
    symbols_path = RESOURCES_PATH / "names" / "symbols.yml"
    with open(symbols_path, "r", encoding="utf-8") as ufh:
        symbols_mappings: dict[str, dict[str, str]] = yaml.safe_load(ufh.read())

    json_data: dict[str, dict[str, list[str]]] = {}

    for section, value in symbols_mappings.items():
        mapping: dict[str, list[str]] = {}
        for group, items in value.items():
            if group is None:
                continue
            group_type_is_int = isinstance(group, int)
            if not group_type_is_int:
                group = norm_string(group).upper()
                if len(group) == 0:
                    continue
            values = {norm_string(v) for v in items}
            sorted_values = sorted(v for v in values if len(v) > 0)
            mapping[str(group)] = sorted_values

        json_data[section.strip().lower()] = mapping

    rust_out = RUST_DATA_PATH / "names" / "symbols.json"
    rust_out.parent.mkdir(parents=True, exist_ok=True)
    write_json(rust_out, json_data, indent=True)


def _is_accented_latin(text: str) -> bool:
    letters = [c for c in text if c.isalpha()]
    return not text.isascii() and all(ord(c) < 0x250 for c in letters)


def _add_ascii_twins(groups: list[list[str]]) -> tuple[int, int]:
    """Add an unaccented copy of each accented multi-word Latin alias.

    Matching is casefold-only, so "SPOLKA AKCYJNA" would miss
    "spółka akcyjna". Single words are left out because they collide
    with unrelated words and names once unaccented ("jū" and the name
    "Ju"); list those by hand where they are safe. A twin that already
    exists in another group is skipped, so it can never retarget an
    alias. Returns the number of twins added and skipped.
    """
    owner = {a.casefold(): i for i, group in enumerate(groups) for a in group}
    added = clashes = 0
    for i, group in enumerate(groups):
        for alias in list(group):
            if " " not in alias or not _is_accented_latin(alias):
                continue
            twin = squash_spaces(ascii_text(alias))
            if not twin:
                continue
            key = twin.casefold()
            if key in owner:
                clashes += owner[key] != i
                continue
            group.append(twin)
            owner[key] = i
            added += 1
    return added, clashes


def generate_org_type_file() -> None:
    """Emit `rust/data/names/org_types.json` from `resources/names/org_types.yml`.

    Consumed by `rust/src/names/org_types.rs` (the Replacer + Rust
    tagger's ORG_CLASS symbol loop). No Python output — `rigour/data/
    names/org_types.py` was retired with the Python tagger in step 8.
    """
    types_path = RESOURCES_PATH / "names" / "org_types.yml"
    generic_types: Counter = Counter()
    with open(types_path, "r", encoding="utf-8") as ofh:
        data: dict[str, list[OrgTypeSpec]] = yaml.safe_load(ofh.read())
        clean_types: list[OrgTypeSpec] = []
        for spec in data.get("types", []):
            out: OrgTypeSpec = {
                "display": None,
                "compare": None,
                "generic": None,
                "aliases": [],
            }
            display = spec.get("display", "")
            if display is not None:
                display = squash_spaces(norm_string(display))
                if len(display) > 0:
                    out["display"] = display
            generic = spec.get("generic")
            if generic is not None:
                generic = squash_spaces(norm_string(generic))
                if len(generic) > 0:
                    out["generic"] = generic
            compare = spec.get("compare")
            if compare is not None:
                compare = squash_spaces(norm_string(compare))
                out["compare"] = compare
            aliases_ = spec.get("aliases", [])
            aliases_ = [squash_spaces(norm_string(a)) for a in aliases_]
            aliases = [a for a in aliases_ if a is not None and len(a) > 0]
            if not len(aliases):
                print("No aliases for:", display)
                continue
            out["aliases"] = aliases
            if out["display"] is None:
                out.pop("display")
            if out["compare"] is None:
                out.pop("compare")
            if out["generic"] is None:
                out.pop("generic")
            else:
                generic_types.update([out["generic"]])
            clean_types.append(out)

    added, clashes = _add_ascii_twins([t["aliases"] for t in clean_types])
    print(f"ASCII alias twins: {added} added, {clashes} skipped as clashes")
    print("Compare types:")
    for k, v in generic_types.most_common():
        print(f"  {k}: {v}")

    write_json(RUST_DATA_PATH / "names" / "org_types.json", clean_types, indent=True)


def generate_compare_file() -> None:
    """Emit `rust/data/names/compare.json` from `resources/names/compare.yml`.

    Holds the visual/phonetic confusable pair table read at startup
    by `rigour.names.compare_parts` (Rust). Each pair is emitted in
    both directions and deduped, so the loader builds a single
    `HashSet<(char, char)>` (via `LazyLock`) and the cost-folded DP
    pays one hash probe per non-equal char pair without expanding
    per call.
    """
    compare_path = RESOURCES_PATH / "names" / "compare.yml"
    with open(compare_path, "r", encoding="utf-8") as fh:
        data: dict[str, list[list[str]]] = yaml.safe_load(fh.read())

    similar_pairs = data.get("similar_pairs", [])
    expanded: set = set()
    for pair in similar_pairs:
        if len(pair) != 2:
            raise ValueError(f"similar_pairs entry must be a 2-element list, got {pair!r}")
        a, b = pair
        if len(a) != 1 or len(b) != 1:
            raise ValueError(f"similar_pairs entries must be single chars, got {pair!r}")
        expanded.add((a, b))
        expanded.add((b, a))

    out_data = {
        "similar_pairs": sorted([list(p) for p in expanded]),
    }

    out_path = RUST_DATA_PATH / "names" / "compare.json"
    out_path.parent.mkdir(parents=True, exist_ok=True)
    write_json(out_path, out_data, indent=True)


if __name__ == "__main__":
    generate_name_stopwords_file()
    generate_symbols_file()
    generate_org_type_file()
    generate_compare_file()
