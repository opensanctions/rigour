"""Find frequent organisation-name tokens and phrases not explained by symbols.

Reads a statements CSV export, runs every Organization/Company name through
`analyze_names`, and reports the name parts that no symbol, org type,
stopword or number accounts for. Use the report to find candidates for
`resources/names/symbols.yml`.

    uv run python contrib/org_symbol_gaps.py statements.csv -o gaps.csv
"""

import argparse
import csv
import sys
from collections import Counter
from collections.abc import Iterator
from dataclasses import dataclass, field

from rigour.names import Name, NamePartTag, NameTypeTag, analyze_names
from rigour.text.scripts import text_scripts

DEFAULT_SCHEMATA = ["Organization", "Company", "LegalEntity", "PublicBody"]
EXPLAINED_TAGS = {NamePartTag.LEGAL, NamePartTag.STOP, NamePartTag.NUM}
MAX_EXAMPLES = 3
PRUNE_EVERY = 100_000
PRUNE_ABOVE = 3_000_000


@dataclass
class Stats:
    entities: int = 0
    datasets: Counter[str] = field(default_factory=Counter)
    examples: list[str] = field(default_factory=list)

    def add(self, datasets: set[str], example: str) -> None:
        self.entities += 1
        self.datasets.update(datasets)
        if len(self.examples) < MAX_EXAMPLES and example not in self.examples:
            self.examples.append(example)


@dataclass
class Totals:
    names: int = 0
    names_explained: int = 0
    parts: int = 0
    parts_explained: int = 0


def read_entities(
    path: str, schemata: set[str]
) -> Iterator[tuple[list[str], set[str]]]:
    """Yield (names, datasets) for runs of rows sharing a canonical_id."""
    csv.field_size_limit(sys.maxsize)
    current: str | None = None
    names: dict[str, None] = {}
    datasets: set[str] = set()
    with open(path, "r", encoding="utf-8") as fh:
        for row in csv.DictReader(fh):
            if row["prop_type"] != "name" or row["schema"] not in schemata:
                continue
            if row["canonical_id"] != current:
                if names:
                    yield list(names), datasets
                current = row["canonical_id"]
                names = {}
                datasets = set()
            names[row["value"]] = None
            datasets.add(sys.intern(row["dataset"]))
    if names:
        yield list(names), datasets


def name_grams(name: Name, totals: Totals) -> set[tuple[str, str]]:
    """Return the unexplained (kind, text) grams of one analysed name."""
    covered: set[int] = set()
    for span in name.spans:
        covered.update(p.index for p in span.parts)
    parts = sorted(name.parts, key=lambda p: p.index)
    loose: list[bool] = []
    for part in parts:
        explained = (
            part.index in covered
            or part.tag in EXPLAINED_TAGS
            or part.numeric
            or len(part.form) < 2
        )
        loose.append(not explained)
    totals.names += 1
    totals.parts += len(parts)
    totals.parts_explained += loose.count(False)
    if not any(loose):
        totals.names_explained += 1

    grams: set[tuple[str, str]] = set()
    for i, part in enumerate(parts):
        if not loose[i]:
            continue
        grams.add(("uni", part.form))
        if i + 1 < len(parts) and loose[i + 1]:
            grams.add(("bi", f"{part.form} {parts[i + 1].form}"))
        if (
            i + 2 < len(parts)
            and parts[i + 1].tag == NamePartTag.STOP
            and loose[i + 2]
        ):
            text = f"{part.form} {parts[i + 1].form} {parts[i + 2].form}"
            grams.add(("tri", text))
    return grams


def prune(stats: dict[tuple[str, str], Stats]) -> None:
    for key in [k for k, v in stats.items() if v.entities < 2]:
        del stats[key]


def script_of(text: str) -> str:
    return "+".join(sorted(text_scripts(text))) or "-"


def is_person_name(text: str) -> bool:
    """Flag grams that the person tagger fully explains, e.g. "michael"."""
    for name in analyze_names(NameTypeTag.PER, [text], phonetics=False):
        covered = {p.index for s in name.spans for p in s.parts}
        if covered and len(covered) == len(name.parts):
            return True
    return False


def run(args: argparse.Namespace) -> None:
    stats: dict[tuple[str, str], Stats] = {}
    totals = Totals()
    schemata = set(args.schema)
    for count, (names, datasets) in enumerate(
        read_entities(args.statements, schemata), 1
    ):
        grams: dict[tuple[str, str], str] = {}
        for name in analyze_names(NameTypeTag.ORG, names, consolidate=False):
            for gram in name_grams(name, totals):
                grams.setdefault(gram, name.original)
        for gram, example in grams.items():
            if gram not in stats:
                stats[gram] = Stats()
            stats[gram].add(datasets, example)
        if count % PRUNE_EVERY == 0:
            if len(stats) > PRUNE_ABOVE:
                prune(stats)
            print(f"{count} entities, {len(stats)} grams", file=sys.stderr)
        if args.limit is not None and count >= args.limit:
            break

    kind_order = {"bi": 0, "tri": 1, "uni": 2}
    rows = [
        (key, s)
        for key, s in stats.items()
        if s.entities >= args.min_entities and len(s.datasets) >= args.min_datasets
    ]
    rows.sort(key=lambda r: (kind_order[r[0][0]], -r[1].entities))
    with open(args.output, "w", encoding="utf-8", newline="") as fh:
        writer = csv.writer(fh)
        writer.writerow(
            [
                "kind",
                "token",
                "entities",
                "phrase_share",
                "datasets",
                "top_datasets",
                "script",
                "person_name",
                "examples",
            ]
        )
        for (kind, text), s in rows:
            share = ""
            if kind != "uni":
                first = stats.get(("uni", text.split(" ")[0]))
                if first is not None:
                    share = f"{s.entities / first.entities:.2f}"
            top = " ".join(d for d, _ in s.datasets.most_common(3))
            writer.writerow(
                [
                    kind,
                    text,
                    s.entities,
                    share,
                    len(s.datasets),
                    top,
                    script_of(text),
                    "y" if is_person_name(text) else "",
                    " | ".join(s.examples),
                ]
            )

    print(f"Names: {totals.names}", file=sys.stderr)
    if totals.names > 0:
        pct = 100.0 * totals.names_explained / totals.names
        print(f"Fully explained names: {pct:.1f}%", file=sys.stderr)
    if totals.parts > 0:
        pct = 100.0 * totals.parts_explained / totals.parts
        print(f"Explained parts: {pct:.1f}%", file=sys.stderr)
    print(f"Wrote {len(rows)} rows to {args.output}", file=sys.stderr)


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("statements", help="Statements CSV export")
    parser.add_argument("-o", "--output", default="org_symbol_gaps.csv")
    parser.add_argument("--limit", type=int, default=None, help="Stop after N entities")
    parser.add_argument("--min-datasets", type=int, default=2)
    parser.add_argument("--min-entities", type=int, default=5)
    parser.add_argument("--schema", action="append", default=None)
    args = parser.parse_args()
    if args.schema is None:
        args.schema = DEFAULT_SCHEMATA
    run(args)


if __name__ == "__main__":
    main()
