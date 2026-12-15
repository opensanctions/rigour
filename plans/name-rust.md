---
description: Expose rigour's name types and algorithms to Rust callers and allow Python bindings to release the GIL during computation.
date: 2026-12-15
tags: [rigour, names, rust, pyo3, threading]
status: implemented
---

# Native Rust names and Python bindings

A Rust caller can use name analysis and consolidation without a
Python runtime. Add `rigour-core = { path = "../rigour/rust" }` to a
sibling crate's dependencies and leave the `python` feature disabled.

```rust
use rigour_core::names::{analyze_names, consolidate_names, AnalyzeConfig,
                         NamePartTag, NameTypeTag};

let names = analyze_names(
    NameTypeTag::PER,
    &["John Smith".into(), "John K Smith".into()],
    &[(NamePartTag::FAMILY, vec!["Smith".into()])],
    &AnalyzeConfig { consolidate: false, ..Default::default() },
);
let kept = consolidate_names(&names);
assert_eq!(kept[0].original, "John K Smith");
```

## Ownership and threading

The [native analysis](../rust/src/names/analyze.rs) returns owned
values in input order, keeping the first occurrence of each form.
Pass part tags in application order. The first compatible tag wins
and conflicting tags can mark a part ambiguous.

A `Name` owns its parts. A `Span` refers to positions in that name.
Keep token order intact and use `span.parts(&name)` to resolve the
covered tokens. Tagging uses exclusive mutable access. The resulting
types are `Send + Sync`, so callers can share completed values across
threads. The library starts no worker pool.

The [Python adapter](../rust/src/names/python/analyze.rs) converts
arguments before detaching, runs the native pipeline, and materialises
only the surviving names after reattaching. Creating Python objects
still holds the GIL on standard CPython. Prefer batches for threaded
throughput. Short single-name calls can lose time to thread handoffs.

## Do callers need Python object identity?

No production use of `part is other_part` or `id(part)` turned up in
the inspected Logic v2, FollowTheMoney or Yente paths. Logic v2 uses
sets of covered parts and dictionaries keyed by tuples of parts.
Equality and hashing by `(index, form)` suffice within each name and
distinguish repeated tokens such as the two initials in “A A Milne”.
Yente reads comparable strings and symbols.

We checked this against Nomenklatura's `contrib/name_bench/cases.csv`
using `logic_v2.names.match.name_match` on single-property entity
pairs. After a baseline run, we cleared both entity-name caches and
rebuilt the parts in analysed spans and in the outputs of
`pair_symbols` and `compare_parts`. Each replacement was a distinct
object with the same form, index, tag and hash. Across 1,123 cases
and 23,403 replacements, **zero scores, winning names or explanation
strings changed**. This checks read-only use in that corpus. It
doesn't cover external callers or mutations after analysis.

Keep identity out of the Rust API. Preserve Python reference reuse
where it already exists. [The comparison test](../tests/names/test_compare.py)
explicitly checks `is`, and the [distance design](arch-name-distance.md)
documents it. A caller holding a part through a span can also observe
later `name.tag_text()` changes. The duplicate-span regression in
[test_analyze.py](../tests/names/test_analyze.py) could use part
indices to express the actual invariant independently of allocation.

## Verification and remaining scope

[Integration tests](../rust/tests/names.rs) exercise the public API
from another crate with and without the Python feature. The Python
suite checks reference reuse, mutation visibility and independent
concurrent calls. Shared Python mutations are not atomic.

After a release build, run `python -m benchmarks.bench_name_analysis`
on standard CPython. It measures the same number of calls with one,
two and four workers. Compare short names, multilingual batches and
long alias lists to see when thread handoffs pay off.

Pairing, ordering, comparison and `Alignment` still require Python.
A future native comparison API should resolve positions relative to
the input sequences. For a residue of `[name.parts[3], name.parts[1]]`,
the first input position refers to part 3. Logic v2 and Yente remain
Python consumers.
