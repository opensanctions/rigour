//! Analyse raw names into tagged native values.
// Pipeline per input string:
//   1. For PER, if `rewrite`: remove_person_prefixes
//   2. casefold → form
//   3. For ORG/ENT, if `rewrite`: replace_org_types_compare +
//      remove_org_prefixes; for OBJ, if `rewrite`: remove_obj_prefixes
//   4. Dedup by form
//   5. Construct Name + NamePart objects (all eager on construction)
//   6. Apply part_tags via Name.tag_text for each (tag, values) entry
//   7. For PER: INITIAL-symbol preamble (if `symbols`)
//   8. Tagger dispatch (if `symbols`):
//        - PER: person tagger.
//        - ORG: org tagger.
//        - ENT: org tagger, then ENT→ORG upgrade if its ORG_CLASS
//               evidence meets the ORG_CLASS_UPGRADE_MIN_CHARS
//               threshold; otherwise also run the person tagger
//               and leave the tag at ENT.
//   9. infer_part_tags post-pass (NUMERIC / STOP / LEGAL promotion)
// Optionally:
//   10. consolidate_names to drop substring-dominated names
//
// The `rewrite` flag gates the two pre-tagger canonicalisation
// stages. Callers that want to index or display a name in its
// literal form — no honorific strip, no "Inc. → LLC" substitution —
// pass `rewrite=False`. The tagger still fires on the raw tokens
// (its alias set covers both the original and canonical forms).

use std::collections::HashSet;
use std::sync::LazyLock;

use super::name::retained;
use crate::names::name::Name;
use crate::names::org_types;
use crate::names::prefix::{remove_obj_prefixes, remove_org_prefixes, remove_person_prefixes};
use crate::names::symbol::{Symbol, SymbolCategory};
use crate::names::tag::{INITIAL_TAGS, NamePartTag, NameTypeTag};
use crate::names::tagger::{TaggerKind, get_tagger};
use crate::text::normalize::{Cleanup, Normalize, casefold, normalize};
use crate::text::stopwords::stopwords_list;
use crate::text::tokenize::tokenize_name;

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

/// Minimum total `form` char count of an `ORG_CLASS` span before
/// it can promote an `ENT` Name to `ORG`.
///
/// Two-character legal-form codes (Swedish "AB", Italian "SS",
/// Romanian "II") collide too easily with non-legal text — a Roman
/// numeral suffix, a regional abbreviation, an initial pair — and
/// would mis-classify person names as orgs. Three-character codes
/// (`LLC`, `SRL`, `GmbH` after compare-form rewrite to `gmbh`) carry
/// enough distinctiveness that an ORG_CLASS hit is reliable evidence
/// the input is an organisation.
///
/// Used by [`upgrade_ent_to_org`] as the routing gate that decides
/// whether the person tagger runs on an ENT input. The same
/// threshold also implicitly tunes how aggressively ENT collapses
/// to ORG — too low produces false orgs on Roman-numeralled person
/// names, too high leaves obviously-corporate inputs at ENT.
///
/// TODO: 2-char legal forms — German `AG`, Swedish `AB`, Italian
/// `SS` — slip below this threshold and stay at ENT, so a name like
/// "Schmidt AG" (form "schmidt ag") falls through to the person
/// tagger. Consider a position-aware rule (head/tail-only) or a
/// per-code allowlist if real data shows these getting mis-classified.
const ORG_CLASS_UPGRADE_MIN_CHARS: usize = 3;

/// Stopword set, keyed on `normalize_name`-shaped strings. Used by
/// the STOP-tag promotion in `infer_part_tags`. The set is built once
/// per process — stopwords are a small fixed list (~few hundred).
static STOPWORD_SET: LazyLock<HashSet<String>> = LazyLock::new(|| {
    let flags = Normalize::CASEFOLD | Normalize::NAME;
    stopwords_list()
        .into_iter()
        .filter_map(|w| normalize(&w, flags, Cleanup::Noop))
        .collect()
});

fn is_stopword(form: &str) -> bool {
    STOPWORD_SET.contains(form)
}

/// Options shared with Python's analyze_names.
#[derive(Clone, Copy, Debug)]
pub struct AnalyzeConfig {
    /// Attach initials to unlabelled single-letter person tokens.
    pub infer_initials: bool,
    /// Run symbol taggers and emit spans.
    pub symbols: bool,
    /// Compute metaphone keys for eligible parts.
    pub phonetics: bool,
    /// Emit numeric symbols for digits left uncovered by the tagger.
    pub numerics: bool,
    /// Drop names contained in other names after analysis.
    pub consolidate: bool,
    /// Strip recognised prefixes and canonicalise organisation types.
    pub rewrite: bool,
}

impl Default for AnalyzeConfig {
    fn default() -> Self {
        Self {
            infer_initials: false,
            symbols: true,
            phonetics: true,
            numerics: true,
            consolidate: true,
            rewrite: true,
        }
    }
}

/// Analyse names in input order, keeping the first occurrence of each
/// nonempty form. Part tags apply in order, so preserve the caller's
/// field order when constructing the slice.
pub fn analyze_names(
    type_tag: NameTypeTag,
    names: &[String],
    part_tags: &[(NamePartTag, Vec<String>)],
    config: &AnalyzeConfig,
) -> Vec<Name> {
    let tags: Vec<_> = part_tags
        .iter()
        .flat_map(|(tag, values)| {
            values
                .iter()
                .map(|value| (*tag, tokenize_name(&casefold(value), 1)))
        })
        .collect();
    let mut seen = HashSet::new();
    let mut built = Vec::with_capacity(names.len());
    for raw in names {
        let working = if config.rewrite && type_tag == NameTypeTag::PER {
            remove_person_prefixes(raw)
        } else {
            raw.clone()
        };
        let mut form = casefold(&working);
        if config.rewrite && matches!(type_tag, NameTypeTag::ORG | NameTypeTag::ENT) {
            form = org_types::replace_compare(&form, Normalize::CASEFOLD, Cleanup::Noop, false);
            form = remove_org_prefixes(&form);
        } else if config.rewrite && type_tag == NameTypeTag::OBJ {
            form = remove_obj_prefixes(&form);
        }
        if form.is_empty() || !seen.insert(form.clone()) {
            continue;
        }
        let mut name = Name::from_forms(working, form, type_tag, config.phonetics);
        for (tag, tokens) in &tags {
            name.tag_tokens(tokens, *tag, 1);
        }
        if config.symbols {
            match type_tag {
                NameTypeTag::PER => {
                    apply_initials(&mut name, config.infer_initials);
                    apply_tagger(&mut name, TaggerKind::Person);
                }
                NameTypeTag::ORG => apply_tagger(&mut name, TaggerKind::Org),
                NameTypeTag::ENT => {
                    apply_tagger(&mut name, TaggerKind::Org);
                    if upgrade_ent_to_org(&name) {
                        name.tag = NameTypeTag::ORG;
                    } else {
                        apply_tagger(&mut name, TaggerKind::Person);
                    }
                }
                NameTypeTag::OBJ | NameTypeTag::UNK => {}
            }
        }
        infer_part_tags(&mut name, config.symbols && config.numerics);
        built.push(name);
    }
    if config.consolidate && built.len() > 1 {
        let keep = retained(&built);
        return built
            .into_iter()
            .zip(keep)
            .filter_map(|(n, keep)| keep.then_some(n))
            .collect();
    }
    built
}

fn apply_initials(name: &mut Name, infer_initials: bool) {
    for i in 0..name.parts.len() {
        let part = &name.parts[i];
        if part.latinize
            && (INITIAL_TAGS.contains(&part.tag)
                || (infer_initials && part.form.chars().count() == 1))
        {
            if let Some(first) = part.comparable.chars().next() {
                name.apply_part(
                    i,
                    Symbol::from_str(SymbolCategory::INITIAL, &first.to_string()),
                );
            }
        }
    }
}

fn apply_tagger(name: &mut Name, kind: TaggerKind) {
    for (phrase, symbol) in get_tagger(kind, TAGGER_FLAGS).tag(&name.norm_form) {
        name.apply_phrase(&phrase, symbol);
    }
}

fn upgrade_ent_to_org(name: &Name) -> bool {
    name.spans.iter().any(|span| {
        span.symbol.category == SymbolCategory::ORG_CLASS
            && span
                .parts(name)
                .map(|p| p.form.chars().count())
                .sum::<usize>()
                >= ORG_CLASS_UPGRADE_MIN_CHARS
    })
}

fn infer_part_tags(name: &mut Name, emit_numeric: bool) {
    // Respect explicit roles and avoid adding a second NUMERIC symbol
    // where the ordinal tagger already supplied one.
    let mut covered = HashSet::new();
    for span in &name.spans {
        match span.symbol.category {
            SymbolCategory::ORG_CLASS => {
                for &i in &span.parts {
                    if name.parts[i].tag == NamePartTag::UNSET {
                        name.parts[i].tag = NamePartTag::LEGAL;
                    }
                }
            }
            SymbolCategory::NUMERIC => covered.extend(span.parts.iter().copied()),
            _ => {}
        }
    }
    for i in 0..name.parts.len() {
        let part = &mut name.parts[i];
        if part.tag != NamePartTag::UNSET {
            continue;
        }
        if part.numeric {
            part.tag = NamePartTag::NUM;
            if emit_numeric && !covered.contains(&i) {
                if let Some(n) = part.integer {
                    name.apply_part(i, Symbol::from_i64(SymbolCategory::NUMERIC, n));
                }
            }
        } else if is_stopword(&part.form) {
            part.tag = NamePartTag::STOP;
        }
    }
}
