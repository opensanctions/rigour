// AC-based name tagger. Called from `analyze_names` via
// [`apply_tagger`][crate::names::analyze] to attach symbol spans
// to a Name's tokens.
//
// Consumes every Rust-owned tagger data source at build time:
//
//   - `text/ordinals.json`      → NUMERIC symbols (both taggers)
//   - `names/symbols.json`      → SYMBOL / DOMAIN / NAME / NICK symbols
//   - `territories/data.jsonl`  → LOCATION symbols (org only)
//   - `names/org_types.json`    → ORG_CLASS symbols (org only, from generic field)
//   - `names/person_names.txt`  → NAME symbols with Wikidata/X-prefixed ids
//                                 (person only, via names::person_names)
//
// Each source contributes to a `HashMap<String, Vec<Symbol>>` that
// seeds `Needles<Vec<Symbol>>`. Each kind of tagger is built once,
// on first use. Overlapping matches emit every recognised phrase
// as an independent `(matched_phrase, Symbol)` pair.

use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

use crate::names::org_types;
use crate::names::person_names;
use crate::names::symbol::{Symbol, SymbolCategory};
use crate::names::symbols as name_symbols;
use crate::territories;
use crate::text::matcher::Needles;
use crate::text::normalize::{Cleanup, Normalize, normalize};
use crate::text::ordinals;

/// Normalise-flag combination for the tagger's alias set.
///
/// Must match the shape of `Name.norm_form` on the haystack side
/// so the AC automaton's needles line up with the text it's
/// searching. `NAME` runs `tokenize_name + ' '.join` as the final
/// pipeline step, which subsumes `SQUASH_SPACES`, Unicode-category
/// handling and skip-char deletion.
///
/// No `Cleanup` accepted: `tokenize_name` already handles Unicode
/// categories, and `Cleanup::Strong` would drop Lm/Mc characters
/// (CJK / combining marks) the haystack keeps, breaking matches
/// on non-Latin scripts.
const TAGGER_FLAGS: Normalize = Normalize::CASEFOLD.union(Normalize::NAME);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TaggerKind {
    Org,
    Person,
}

pub struct Tagger {
    needles: Needles<Vec<Symbol>>,
}

impl Tagger {
    /// Match pre-normalised `text` against the tagger's alias set,
    /// returning one `(phrase, symbol)` pair per distinct phrase and
    /// symbol.
    pub fn tag(&self, text: &str) -> Vec<(String, Symbol)> {
        // Overlapping iteration: every recognised phrase is an
        // independent match, not a non-overlapping greedy selection.
        //
        // Dedupe `(phrase, symbol)`: a token repeated N times fires N
        // AC hits with the same K-symbol payload, and `apply_phrase`
        // already spans every occurrence in one call.
        let mut seen: HashSet<(String, Symbol)> = HashSet::new();
        let mut out: Vec<(String, Symbol)> = Vec::new();
        for m in self.needles.find_overlapping(text) {
            for sym in m.payload {
                let key = (m.matched.to_string(), sym.clone());
                if seen.insert(key.clone()) {
                    out.push(key);
                }
            }
        }
        out
    }
}

/// Builder state — accumulate phrase → symbols entries as we walk
/// every data source, dedup-friendly via Vec append.
#[derive(Default)]
struct Builder {
    mapping: HashMap<String, Vec<Symbol>>,
}

impl Builder {
    fn norm(s: &str) -> Option<String> {
        normalize(s, TAGGER_FLAGS, Cleanup::Noop)
    }

    fn add(&mut self, alias: &str, symbol: &Symbol) {
        let Some(key) = Self::norm(alias) else {
            return;
        };
        if key.is_empty() {
            return;
        }
        let entry = self.mapping.entry(key).or_default();
        // Linear dedupe within the per-phrase Vec — at our sizes
        // (usually 1–3 Symbols per phrase) this beats a HashSet.
        if !entry.iter().any(|s| s == symbol) {
            entry.push(symbol.clone());
        }
    }

    fn finish(self) -> Tagger {
        Tagger {
            needles: Needles::build(self.mapping),
        }
    }
}

fn add_common_symbols(b: &mut Builder) {
    // Ordinals: NUMERIC id is the integer directly (stringified via
    // Symbol::from_u32).
    for spec in ordinals::ordinals() {
        let sym = Symbol::from_u32(SymbolCategory::NUMERIC, spec.number);
        for form in &spec.forms {
            b.add(form, &sym);
        }
    }
}

fn build_org_tagger() -> Tagger {
    let mut b = Builder::default();
    add_common_symbols(&mut b);

    let syms = name_symbols::data();

    for (key, aliases) in &syms.org_symbols {
        let sym = Symbol::from_str(SymbolCategory::SYMBOL, &key.to_uppercase());
        for alias in aliases {
            b.add(alias, &sym);
        }
    }

    for (key, aliases) in &syms.org_domains {
        let sym = Symbol::from_str(SymbolCategory::DOMAIN, &key.to_uppercase());
        for alias in aliases {
            b.add(alias, &sym);
        }
    }

    // Territories → LOCATION symbols, strong names only.
    for record in territories::records() {
        let sym = Symbol::from_str(SymbolCategory::LOCATION, &record.code);
        b.add(&record.name, &sym);
        if let Some(full) = &record.full_name {
            b.add(full, &sym);
        }
        for name in &record.names_strong {
            b.add(name, &sym);
        }
    }

    // Org types → ORG_CLASS symbols keyed on the `generic` field.
    let mut class_syms: HashMap<String, Symbol> = HashMap::new();
    for spec in org_types::org_type_specs() {
        let Some(generic) = spec.generic.as_deref() else {
            continue;
        };
        let sym = class_syms
            .entry(generic.to_string())
            .or_insert_with(|| Symbol::from_str(SymbolCategory::ORG_CLASS, generic))
            .clone();

        if let Some(display) = spec.display.as_deref() {
            b.add(display, &sym);
        }
        // `compare: ""` is the Replacer's removal marker, not a
        // surface form — skip it as a needle.
        match spec.compare.as_deref() {
            Some("") | None => {}
            Some(compare) => b.add(compare, &sym),
        }
        // Tag every surface form the data associates with the class,
        // aliases included. The tagger answers "does this text
        // contain a marker of org-class X?" — the answer must not
        // depend on whether the compare-rewrite ran first. On the
        // default analyze_names path (rewrite=true) these alias
        // needles never fire, because the rewrite has already
        // canonicalised the alias to its display/compare form; on
        // un-rewritten text (rewrite=false, direct tagger use) they
        // supply the ORG_CLASS evidence that would otherwise be
        // silently lost.
        for alias in &spec.aliases {
            b.add(alias, &sym);
        }
    }

    b.finish()
}

fn build_person_tagger() -> Tagger {
    let mut b = Builder::default();
    add_common_symbols(&mut b);

    let syms = name_symbols::data();

    for (key, aliases) in &syms.person_symbols {
        let sym = Symbol::from_str(SymbolCategory::SYMBOL, &key.to_uppercase());
        for alias in aliases {
            b.add(alias, &sym);
        }
    }

    for (key, aliases) in &syms.person_name_parts {
        let sym = Symbol::from_str(SymbolCategory::NAME, &key.to_uppercase());
        for alias in aliases {
            b.add(alias, &sym);
        }
    }

    for (key, aliases) in &syms.person_nick {
        let sym = Symbol::from_str(SymbolCategory::NICK, &key.to_uppercase());
        for alias in aliases {
            b.add(alias, &sym);
        }
    }

    // Person-names corpus: one record per line, "alias1, alias2, ... => gid".
    // gid is a Wikidata QID ("Qxxxx") or an X-prefixed manual override.
    // Stored verbatim as the Symbol id (Symbol uses Arc<str>, so
    // distinct ids stay distinct even when prefixes collide with
    // integer values of other categories).
    //
    // Skip records with <2 distinct normalised aliases — a mapping
    // of one form to itself adds no matching power.
    //
    // `corpus` is scoped to this loop — the ~8.5 MB decompressed buffer
    // drops as soon as the AC automaton below is assembled.
    let corpus = person_names::decompressed();
    for line in corpus.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let Some((forms_raw, gid)) = line.rsplit_once(" => ") else {
            continue;
        };
        let sym = Symbol::from_str(SymbolCategory::NAME, gid);

        let mut normed: std::collections::HashSet<String> = std::collections::HashSet::new();
        for alias in forms_raw.split(", ") {
            if let Some(k) = Builder::norm(alias) {
                if !k.is_empty() {
                    normed.insert(k);
                }
            }
        }
        if normed.len() < 2 {
            continue;
        }
        for form in normed {
            let entry = b.mapping.entry(form).or_default();
            if !entry.iter().any(|s| s == &sym) {
                entry.push(sym.clone());
            }
        }
    }

    b.finish()
}

static ORG_TAGGER: LazyLock<Tagger> = LazyLock::new(build_org_tagger);
static PERSON_TAGGER: LazyLock<Tagger> = LazyLock::new(build_person_tagger);

pub fn get_tagger(kind: TaggerKind) -> &'static Tagger {
    match kind {
        TaggerKind::Org => &ORG_TAGGER,
        TaggerKind::Person => &PERSON_TAGGER,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aliases_are_tokenised_like_names() {
        let mut builder = Builder::default();
        let symbol = Symbol::from_str(SymbolCategory::SYMBOL, "ACME");
        builder.add("Acme-Group", &symbol);
        let tagger = builder.finish();
        assert_eq!(
            tagger.tag("acme group"),
            vec![("acme group".into(), symbol)]
        );
    }

    #[test]
    fn org_tagger_matches_ordinals() {
        let tagger = get_tagger(TaggerKind::Org);
        let matches = tagger.tag("acme number one limited");
        assert!(
            matches
                .iter()
                .any(|(_, s)| s.category == SymbolCategory::NUMERIC),
            "expected a NUMERIC match, got {:?}",
            matches
        );
    }

    #[test]
    fn org_tagger_matches_org_class() {
        let tagger = get_tagger(TaggerKind::Org);
        // "aktiengesellschaft" should map to ORG_CLASS (via generic=JSC).
        let matches = tagger.tag("siemens aktiengesellschaft");
        assert!(
            matches
                .iter()
                .any(|(_, s)| s.category == SymbolCategory::ORG_CLASS),
            "expected ORG_CLASS match in: {:?}",
            matches
        );
    }

    #[test]
    fn org_tagger_tags_aliases_on_unrewritten_text() {
        // "free zone establishment" is an alias of display "FZE"
        // (generic LLC): class evidence must not depend on whether the
        // compare-rewrite ran first.
        let tagger = get_tagger(TaggerKind::Org);
        let matches = tagger.tag("acme free zone establishment");
        assert!(
            matches
                .iter()
                .any(|(_, s)| s.category == SymbolCategory::ORG_CLASS && s.id.as_ref() == "LLC"),
            "expected ORG_CLASS:LLC via the spelt-out alias, got {:?}",
            matches
        );
        // The post-rewrite form must yield the same class evidence.
        let rewritten = tagger.tag("acme fze");
        assert!(
            rewritten
                .iter()
                .any(|(_, s)| s.category == SymbolCategory::ORG_CLASS && s.id.as_ref() == "LLC"),
            "expected ORG_CLASS:LLC via the display form, got {:?}",
            rewritten
        );
    }

    #[test]
    fn org_tagger_tags_aliases_of_removal_specs() {
        // This spec has `compare: ""` (removed from comparison keys) but
        // `generic: SOE`; removal and class evidence are independent.
        let tagger = get_tagger(TaggerKind::Org);
        let matches = tagger.tag("federal state budgetary institution rosgeolfond");
        assert!(
            matches
                .iter()
                .any(|(_, s)| s.category == SymbolCategory::ORG_CLASS && s.id.as_ref() == "SOE"),
            "expected ORG_CLASS:SOE via the removal-spec alias, got {:?}",
            matches
        );
    }

    #[test]
    fn person_tagger_matches_corpus_name() {
        let tagger = get_tagger(TaggerKind::Person);
        let matches = tagger.tag("john smith");
        assert!(
            matches
                .iter()
                .any(|(_, s)| s.category == SymbolCategory::NAME),
            "expected a NAME symbol for 'john smith', got {:?}",
            matches
        );
    }

    #[test]
    fn reuses_tagger_for_same_kind() {
        let a = get_tagger(TaggerKind::Org);
        let b = get_tagger(TaggerKind::Org);
        assert!(std::ptr::eq(a, b));
    }

    #[test]
    fn different_kinds_have_distinct_taggers() {
        let org = get_tagger(TaggerKind::Org);
        let person = get_tagger(TaggerKind::Person);
        assert!(!std::ptr::eq(org, person));
    }

    #[test]
    fn tagger_dedupes_repeated_tokens() {
        // `bin` occurs twice and carries multiple symbols (SYMBOL:BIN
        // plus several NAME:Qxxx entries from the person-names corpus).
        // Without the dedupe in `tag`, the AC iteration would emit
        // 2 × K identical `(phrase, symbol)` pairs for it.
        let tagger = get_tagger(TaggerKind::Person);
        let matches = tagger.tag("isa bin tarif al bin ali");
        let distinct: HashSet<_> = matches.iter().cloned().collect();
        assert_eq!(
            matches.len(),
            distinct.len(),
            "tag() must not return duplicate (phrase, symbol) pairs, got {:?}",
            matches
        );
    }
}
