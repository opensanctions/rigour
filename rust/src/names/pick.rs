// `pick_name` and `pick_case` — hot paths of OpenSanctions data
// export (`pick_name` runs per entity; `pick_case` is called from
// `reduce_names` per casefold-group).
//
// ## Division of labour
//
// - `pick_name(names)`: from a bag of multi-script aliases, pick the
//   one most useful to a Latin-literate analyst. Form ranking via
//   weighted Levenshtein centroid (case-insensitive via casefolded
//   forms + ASCII-norm cross-script reinforcement); surface pick
//   within the winning form via the three-level rule
//   `(latin_share DESC, case_error_score ASC, alphabetical ASC)`,
//   which makes the result independent of input order.
//
// - `pick_case(names)`: from a bag of near-identical names differing
//   only in case, pick the one with the best case quality. Uses the
//   same `case_error_score` as `pick_name`'s surface tiebreak.

use std::collections::{HashMap, HashSet};

use rapidfuzz::distance::levenshtein;

use crate::names::constants::MAX_NAME_LENGTH;
use crate::text::normalize::casefold;
use crate::text::scripts::{codepoint_script, text_scripts};
use crate::text::translit::{maybe_ascii, should_ascii};

/// Pick the best display name from a bag of multi-script aliases.
/// Returns `None` iff no usable name survives filtering.
pub fn pick_name(names: &[&str]) -> Option<String> {
    // Count input occurrences, including duplicates. A Latin-dominant
    // name necessarily contains letters, so it survives trimming and folding.
    let mut scored: Vec<_> = names
        .iter()
        .map(|&name| (name, latin_share(name)))
        .collect();
    let mut latin_names = scored.iter().filter(|(_, share)| *share > 0.85);
    if let (Some(&(name, _)), None) = (latin_names.next(), latin_names.next()) {
        return Some(name.to_string());
    }

    // Keep ranking independent of input order and reuse the scores as weights.
    scored.sort_by_key(|&(name, _)| name);

    // Cross-script reinforcement is only useful when the input bag
    // spans multiple scripts — it's what lets a Latin "Putin" and a
    // Cyrillic "Путин" vote for the same ASCII form. When every input
    // is in the same script, transliterating each form to ASCII just
    // produces a phantom parallel form table that preserves ranking
    // proportionally and doesn't change any output.
    //
    // Per-form we gate on `should_ascii(form)` — the transliteration
    // surface is limited to the 6 `LATINIZE_SCRIPTS` (Latin, Cyrillic,
    // Greek, Armenian, Georgian, Hangul). Forms in other scripts
    // (Han, Arabic, Hebrew, Devanagari, etc.) stay as their own form
    // cluster.
    let mut all_scripts: HashSet<&'static str> = HashSet::new();
    for &(name, _) in &scored {
        for script in text_scripts(name) {
            all_scripts.insert(script);
        }
    }
    let cross_script = all_scripts.len() > 1;

    // Per-form weight table, in insertion order.
    let mut weight_keys: Vec<String> = Vec::new();
    let mut weight_idx: HashMap<String, usize> = HashMap::new();
    let mut weights: Vec<f64> = Vec::new();

    // Per-form input-name bucket. Each input name is recorded once
    // per form it contributes to (its direct casefolded form, and
    // optionally its ASCII-norm form if distinct). No synthetic
    // title-cased variants — the final surface pick uses
    // case-quality scoring directly on the real inputs.
    let mut form_candidates: HashMap<String, Vec<String>> = HashMap::new();

    // Memoise `maybe_ascii` per form. Cache scope is per-call —
    // inside one `pick_name` the same form appears many times when
    // inputs repeat (OpenSanctions entities typically have 2–20
    // alias variants with case / script duplicates). The process-wide
    // cache inside `text::translit::maybe_ascii` handles cross-call
    // repetition.
    let mut norm_cache: HashMap<String, Option<String>> = HashMap::new();

    for (name, latin_shr) in scored {
        let form = casefold(name.trim());
        if form.is_empty() {
            continue;
        }

        let weight = 1.0 + latin_shr;

        add_weight(
            &mut weight_keys,
            &mut weight_idx,
            &mut weights,
            &form,
            weight,
        );
        push_unique(
            form_candidates.entry(form.clone()).or_default(),
            name.to_string(),
        );

        if cross_script && should_ascii(&form) {
            let norm_entry = norm_cache.entry(form.clone()).or_insert_with(|| {
                let candidate = maybe_ascii(&form, false);
                if candidate.chars().count() > 2 {
                    Some(candidate)
                } else {
                    None
                }
            });
            if let Some(norm) = norm_entry.clone() {
                add_weight(
                    &mut weight_keys,
                    &mut weight_idx,
                    &mut weights,
                    &norm,
                    weight,
                );
                // Only push to the norm bucket if it's a *different*
                // key from the direct form — otherwise we'd
                // double-record the same input in the same bucket.
                if norm != form {
                    push_unique(form_candidates.entry(norm).or_default(), name.to_string());
                }
            }
        }
    }

    // Rank forms by weighted Levenshtein centroid.
    let ranked_forms = levenshtein_pick(&weight_keys, &weights);

    for form in ranked_forms {
        let Some(candidates) = form_candidates.get(&form) else {
            continue;
        };
        if let Some(best) = best_case_candidate(candidates) {
            return Some(best.clone());
        }
    }

    None
}

/// Pick the best case variant from a bag of names expected to be
/// identical apart from case. Returns `None` for empty input.
///
/// Score per candidate:
/// - `errors = len`
/// - `+2` for each word-start character that isn't uppercase
/// - `+1` for each mid-word character that is uppercase
///
/// Final score = errors / len. Lower is better. Ties break by length
/// (shorter wins), then by lexicographic order.
pub fn pick_case(names: &[&str]) -> Option<String> {
    match names.len() {
        0 => None,
        1 => Some(names[0].to_string()),
        _ => best_case_string(names).map(str::to_string),
    }
}

/// Deduplicate a name list down to one representative per
/// casefolded form, picking the best case variant in each group.
///
/// Used by zavod's data export pipeline to collapse case-only
/// variants (`"Vladimir Putin"`, `"VLADIMIR PUTIN"`, `"vladimir
/// putin"` → one `"Vladimir Putin"`). Group order follows
/// first-appearance of each casefolded key, so the output is
/// deterministic.
pub fn reduce_names(names: &[&str]) -> Vec<String> {
    if names.len() < 2 {
        return names.iter().map(|s| (*s).to_string()).collect();
    }

    // Preserve first-appearance order via parallel keys + groups
    // vectors keyed through a HashMap index.
    let mut group_idx: HashMap<String, usize> = HashMap::new();
    let mut groups: Vec<Vec<&str>> = Vec::new();
    for name in names {
        let key = casefold(name);
        if let Some(&i) = group_idx.get(&key) {
            groups[i].push(*name);
        } else {
            group_idx.insert(key, groups.len());
            groups.push(vec![*name]);
        }
    }

    let mut out = Vec::with_capacity(groups.len());
    for group in groups {
        // pick_case only returns None on empty input; each group
        // here has ≥1 entry by construction, so the `unwrap_or`
        // branch is unreachable. Kept as a defensive no-op.
        if let Some(picked) = pick_case(&group) {
            out.push(picked);
        } else {
            out.extend(group.iter().map(|s| (*s).to_string()));
        }
    }
    out
}

/// Among `names`, return the one with the best case profile per
/// `case_error_score`. Used by both `pick_case` (full API) and
/// `pick_name` (surface tiebreak within a winning form).
///
/// Ties break by length (shorter wins — biases toward `ß` over
/// `ss`, `Ö` over `Oe`), then by lexicographic order for stability.
fn best_case_string<'a>(names: &'a [&'a str]) -> Option<&'a str> {
    names.iter().copied().min_by(|a, b| {
        let sa = case_error_score(a);
        let sb = case_error_score(b);
        sa.partial_cmp(&sb)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.chars().count().cmp(&b.chars().count()))
            .then_with(|| a.cmp(b))
    })
}

/// Rank `candidates` by the three-level rule and return the top.
/// This is `pick_name`'s surface-within-winning-form selector:
/// prefer Latin readability first, then case quality, then
/// alphabetical stability.
///
/// Unlike `best_case_string`, this accepts cross-script candidates
/// (the winning form may have been populated via both direct
/// casefold and ASCII-norm paths). `latin_share` does the
/// script-preference work before case quality.
fn best_case_candidate(candidates: &[String]) -> Option<&String> {
    candidates.iter().min_by(|a, b| {
        let la = latin_share(a);
        let lb = latin_share(b);
        // Higher latin_share first → reverse compare.
        lb.partial_cmp(&la)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| {
                let sa = case_error_score(a);
                let sb = case_error_score(b);
                sa.partial_cmp(&sb).unwrap_or(std::cmp::Ordering::Equal)
            })
            .then_with(|| a.chars().count().cmp(&b.chars().count()))
            .then_with(|| a.cmp(b))
    })
}

/// Per-character case-quality penalty, normalised by length. Lower
/// is better: every char costs 1, a word-start char that isn't
/// uppercase adds 2, a mid-word uppercase char adds 1. Non-alphabetic
/// characters reset the word-start flag.
fn case_error_score(s: &str) -> f64 {
    let mut errors: f64 = 0.0;
    let mut total: f64 = 0.0;
    let mut new_word = true;
    for ch in s.chars() {
        total += 1.0;
        errors += 1.0;
        if !ch.is_alphabetic() {
            new_word = true;
            continue;
        }
        if new_word {
            if !ch.is_uppercase() {
                errors += 2.0;
            }
            new_word = false;
            continue;
        }
        if ch.is_uppercase() {
            errors += 1.0;
        }
    }
    if total == 0.0 {
        return 0.0;
    }
    errors / total
}

fn push_unique(bucket: &mut Vec<String>, s: String) {
    if !bucket.iter().any(|existing| existing == &s) {
        bucket.push(s);
    }
}

// Cyrillic and Greek count as 0.3 Latin: partly readable to an
// analyst used to the Latin alphabet.
fn partial_latin_score(script: &str) -> f64 {
    match script {
        "Latin" => 1.0,
        "Cyrillic" | "Greek" => 0.3,
        _ => 0.0,
    }
}

fn latin_share(text: &str) -> f64 {
    let mut latin = 0.0f64;
    let mut alpha = 0usize;
    for c in text.chars() {
        if !c.is_alphabetic() {
            continue;
        }
        alpha += 1;
        if let Some(script) = codepoint_script(c as u32) {
            latin += partial_latin_score(script);
        }
    }
    if alpha == 0 {
        0.0
    } else {
        latin / alpha as f64
    }
}

fn add_weight(
    keys: &mut Vec<String>,
    idx: &mut HashMap<String, usize>,
    weights: &mut Vec<f64>,
    key: &str,
    weight: f64,
) {
    if let Some(&i) = idx.get(key) {
        weights[i] += weight;
    } else {
        let i = keys.len();
        keys.push(key.to_string());
        weights.push(weight);
        idx.insert(key.to_string(), i);
    }
}

/// Rank entries by weighted Levenshtein centroid. Used only for
/// form ranking; `pick_name`'s surface selection uses
/// `best_case_candidate` instead.
///
/// `entries` and `weights` are the parallel arrays built by
/// `add_weight`, so entries are unique and `weights[i]` is the
/// accumulated weight of `entries[i]`. Ties keep first-appearance
/// order (stable sort on the insertion-ordered key array).
fn levenshtein_pick(entries: &[String], weights: &[f64]) -> Vec<String> {
    if entries.len() < 2 {
        return entries.to_vec();
    }

    struct Prepped {
        chars: Vec<char>,
        len: usize,
        weight: f64,
    }
    let prepped: Vec<Prepped> = entries
        .iter()
        .zip(weights.iter().copied())
        .map(|(s, weight)| {
            // Cap at MAX_NAME_LENGTH: the pairwise Levenshtein is
            // O(len²) per pair, so an untruncated long entry blows up
            // the whole O(M²) matrix.
            let mut chars: Vec<char> = s.chars().collect();
            chars.truncate(MAX_NAME_LENGTH);
            let len = chars.len();
            Prepped { chars, len, weight }
        })
        .collect();

    // Each pair (X, Y) contributes sim·w_X to X's score and sim·w_Y
    // to Y's — O(M²) Levenshtein calls.
    let n = prepped.len();
    let mut scores: Vec<f64> = vec![0.0; n];
    for i in 0..n {
        let left = &prepped[i];
        let scorer = levenshtein::BatchComparator::new(left.chars.iter().copied());
        for j in (i + 1)..n {
            let right = &prepped[j];
            let distance = scorer.distance(right.chars.iter().copied());
            let base = left.len.max(right.len).max(1);
            let sim = 1.0 - (distance as f64 / base as f64);
            scores[i] += sim * left.weight;
            scores[j] += sim * right.weight;
        }
    }

    let mut indexed: Vec<(usize, f64)> = (0..n).map(|i| (i, scores[i])).collect();
    indexed.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    indexed
        .into_iter()
        .map(|(i, _)| entries[i].clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pick_name_cases() {
        let cases: [(&[&str], Option<&str>); 7] = [
            (&[], None),
            (&[""], None),
            (&["", "   ", ""], None),
            (&["Putin"], Some("Putin")),
            (&["", "PETER", "Peter"], Some("Peter")),
            // A single Latin-dominant name short-circuits the ranking.
            (
                &["Vladimir Putin", "Владимир Путин", "Владимир Путин"],
                Some("Vladimir Putin"),
            ),
            (
                &[
                    "Mitch McConnell",
                    "Mičs Makonels",
                    "Митч Макконнелл",
                    "ميتش ماكونيل",
                    "ミッチ・マコーネル",
                    "미치 매코널",
                ],
                Some("Mitch McConnell"),
            ),
        ];
        for (names, expected) in cases {
            assert_eq!(pick_name(names).as_deref(), expected, "{names:?}");
        }
        let got = pick_name(&[
            "Vladimir Vladimirovich Putin",
            "Vladimir Vladimirovich PUTIN",
            "Vladimir Vladimirovich PUTIN",
        ])
        .unwrap();
        assert!(got.contains("Putin"), "got {got:?}");
    }

    #[test]
    fn pick_name_single_latin_occurrence() {
        // The last letter is Cyrillic. The original spelling and spaces survive.
        let mixed = "  Andrе  ";
        assert_eq!(
            pick_name(&["Иван", "", mixed, "Иванов"]).as_deref(),
            Some(mixed)
        );
        // Exactly 85% Latin falls through to ranking, as do repeated inputs.
        assert_eq!(
            pick_name(&["abcdefghijklmnopq漢漢漢", "Иван", "Иванов"]).as_deref(),
            Some("Иванов")
        );
        assert_eq!(
            pick_name(&["X", "Иван", "Иванов", "X"]).as_deref(),
            Some("Иван")
        );
    }

    #[test]
    fn pick_name_is_order_independent() {
        let a = [
            "OCEAN SHIP MANAGEMENT AND OPERATION LLC",
            "OCEAN SHIP MANAGEMENT and OPERATION LLC",
        ];
        let b = [a[1], a[0]];
        assert_eq!(pick_name(&a), pick_name(&b));
        // Balanced case variants resolve by case quality in either order.
        let upper_first: Vec<&str> = std::iter::repeat_n("GAZPROM", 9)
            .chain(std::iter::repeat_n("Gazprom", 3))
            .collect();
        let title_first: Vec<&str> = std::iter::repeat_n("Gazprom", 3)
            .chain(std::iter::repeat_n("GAZPROM", 9))
            .collect();
        assert_eq!(pick_name(&upper_first).as_deref(), Some("Gazprom"));
        assert_eq!(pick_name(&title_first).as_deref(), Some("Gazprom"));
    }

    #[test]
    fn pick_case_cases() {
        assert_eq!(pick_case(&[]), None);
        let exact: [(&[&str], &str); 3] = [
            (&["VLADIMIR PUTIN"], "VLADIMIR PUTIN"),
            (
                &["Vladimir Putin", "Vladimir PUTIN", "VLADIMIR PUTIN"],
                "Vladimir Putin",
            ),
            (
                &[
                    "Vladimir PuTin",
                    "VlaDimir PuTin",
                    "Vladimir PUTIN",
                    "VLADIMIR PUTIN",
                ],
                "Vladimir PuTin",
            ),
        ];
        for (names, expected) in exact {
            assert_eq!(pick_case(names).as_deref(), Some(expected), "{names:?}");
        }
        // Equal case quality: the shorter form (ß, composed և) wins.
        let shorter: [(&[&str], &str); 3] = [
            (
                &[
                    "Stefan Stösslein",
                    "Stefan Stößlein",
                    "Stefan Stößlein",
                    "STEFAN STÖSSLEIN",
                ],
                "Stößlein",
            ),
            (&["Max Strauß", "Max Strauss"], "Strauß"),
            (
                &["Գեւորգ Սամվելի Գորգիսյան", "Գևորգ Սամվելի Գորգիսյան"],
                "Գևորգ",
            ),
        ];
        for (names, part) in shorter {
            let out = pick_case(names).unwrap();
            assert!(out.contains(part), "got {out:?}");
        }
    }

    #[test]
    fn reduce_names_cases() {
        let reduced = reduce_names(&[
            "Vladimir Vladimirovich Putin",
            "Vladimir Vladimirovich PUTIN",
            "Vladimir Vladimirovich PUTINY",
            "Vladimir Vladimirovich PUTIN",
        ]);
        assert_eq!(reduced.len(), 2);
        assert!(reduced.contains(&"Vladimir Vladimirovich Putin".to_string()));
        assert!(reduced.contains(&"Vladimir Vladimirovich PUTINY".to_string()));
        assert_eq!(
            reduce_names(&["Vladimir Putin", "Vladimir PUTIN", "VLADIMIR PUTIN"]),
            vec!["Vladimir Putin".to_string()]
        );
        assert!(reduce_names(&[]).is_empty());
        assert_eq!(reduce_names(&["."]), vec![".".to_string()]);
        assert_eq!(reduce_names(&["764"]), vec!["764".to_string()]);
        // Non-name inputs each form their own group.
        assert_eq!(reduce_names(&[".", "6161", " / "]).len(), 3);
        // `ΚΟΣΜΟΣ` casefolds to non-final sigmas and no accent, so it
        // groups with the unaccented forms only.
        assert_eq!(
            reduce_names(&["Κόσμος", "κόσμος", "κόσμος", "ΚΟΣΜΟΣ"]).len(),
            2
        );
        assert_eq!(
            reduce_names(&["Κοσμοσ", "κοσμοσ", "κοσμοσ", "ΚΟΣΜΟΣ"]).len(),
            1
        );
    }

    #[test]
    fn case_error_score_orders_variants() {
        // Lower is better: Title Case beats ALL-CAPS and all-lower.
        let title = case_error_score("Gazprom");
        assert!(title < case_error_score("GAZPROM"));
        assert!(title < case_error_score("gazprom"));
        assert!(case_error_score("Robert Smith") < case_error_score("Robert SMITH"));
    }
}
