//! String edit-distance and similarity primitives.
//!
//! Exposes plain Levenshtein (with an early-exit cutoff variant),
//! cutoff Damerau-Levenshtein, and Jaro / Jaro-Winkler similarity.
//! These back the `raw_*` PyO3 bindings consumed by
//! `rigour.text.distance`, plus the in-Rust caller in
//! `names::ordering`.
//!
//! Backed by the `rapidfuzz` crate's bit-parallel implementations
//! (Myers/Hyyrö for short strings, block-wise with Ukkonen band
//! for longer inputs). All functions operate on Unicode code
//! points, so `"café"` vs `"cafe"` is 1 edit (not the UTF-8
//! byte-delta).

use rapidfuzz::distance::{damerau_levenshtein, jaro, jaro_winkler, levenshtein};

/// Unbounded Levenshtein distance: insertions, deletions, and
/// substitutions each cost 1. Transpositions cost 2 (one insert +
/// one delete) — use [`damerau_levenshtein_cutoff`] if
/// transpositions should count as 1.
pub fn levenshtein(a: &str, b: &str) -> usize {
    levenshtein::distance(a.chars(), b.chars())
}

/// Levenshtein distance with an early-exit cutoff. Returns
/// `cutoff + 1` when the true distance exceeds `cutoff`, matching
/// the `score_cutoff` convention of Python rapidfuzz. Callers
/// migrating from `Levenshtein.distance(a, b, score_cutoff=N)` get
/// the same semantics.
pub fn levenshtein_cutoff(a: &str, b: &str, cutoff: usize) -> usize {
    let args = levenshtein::Args::default().score_cutoff(cutoff);
    levenshtein::distance_with_args(a.chars(), b.chars(), &args).unwrap_or(cutoff + 1)
}

/// Damerau-Levenshtein distance with an early-exit cutoff — like
/// [`levenshtein_cutoff`] but transposing two adjacent characters
/// counts as 1 edit instead of 2. Use when near-duplicate typos
/// with swapped letters ("Barak Obama" vs "Barack Obama") should
/// score as closer matches than plain Levenshtein reports.
pub fn damerau_levenshtein_cutoff(a: &str, b: &str, cutoff: usize) -> usize {
    let args = damerau_levenshtein::Args::default().score_cutoff(cutoff);
    damerau_levenshtein::distance_with_args(a.chars(), b.chars(), &args).unwrap_or(cutoff + 1)
}

/// Jaro similarity in `[0.0, 1.0]`: 1.0 means identical, 0.0 means
/// no shared characters within the matching window. Use this when
/// shared prefixes shouldn't be weighted any more heavily than
/// shared characters elsewhere — e.g. matching against names where
/// a common prefix is just a frequent term ("Saint", "Banco")
/// rather than evidence of identity. Otherwise prefer
/// [`jaro_winkler_similarity`].
pub fn jaro_similarity(a: &str, b: &str) -> f64 {
    jaro::normalized_similarity(a.chars(), b.chars())
}

/// Jaro-Winkler similarity in `[0.0, 1.0]`: 1.0 means identical,
/// 0.0 means no shared characters within the matching window.
/// Includes the standard 0.1 prefix bonus weighting up to 4 leading
/// characters, which makes it the default choice for matching short
/// names where shared prefixes are strong evidence ("Vladimir" vs
/// "Vladmir" scores higher than plain Jaro would give).
pub fn jaro_winkler_similarity(a: &str, b: &str) -> f64 {
    jaro_winkler::normalized_similarity(a.chars(), b.chars())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levenshtein_cases() {
        let cases = [
            ("foo", "foo", 0),
            ("foo", "bar", 3),
            // A transposition is two edits without Damerau.
            ("bar", "bra", 2),
            ("foo", "foobar", 3),
            ("foo", "Foo", 1),
            // Code points, not UTF-8 bytes.
            ("café", "cafe", 1),
            ("naïve", "naive", 1),
            ("Straße", "Strasse", 2),
            ("Путин", "Путин", 0),
            ("Путин", "Путен", 1),
            ("", "", 0),
            ("abc", "", 3),
            ("", "abc", 3),
        ];
        for (a, b, expected) in cases {
            assert_eq!(levenshtein(a, b), expected, "{a:?} {b:?}");
        }
    }

    #[test]
    fn cutoff_variants_return_cutoff_plus_one_when_exceeded() {
        let lev = [
            ("foo", "foo", 5, 0),
            ("foo", "bar", 5, 3),
            ("foo", "bar", 3, 3),
            ("foo", "xxxxxxx", 2, 3),
            ("hello", "xxxxx", 1, 2),
        ];
        for (a, b, cutoff, expected) in lev {
            assert_eq!(levenshtein_cutoff(a, b, cutoff), expected, "{a:?} {b:?}");
        }
        let damerau = [
            // Adjacent swaps cost 1, non-adjacent ones 2.
            ("bar", "bra", 5, 1),
            ("abcd", "abdc", 5, 1),
            ("abcd", "dbca", 5, 2),
            ("foo", "foo", 5, 0),
            ("foo", "bar", 5, 3),
            ("café", "cafe", 5, 1),
            ("Путин", "Путен", 5, 1),
            ("", "", 5, 0),
            ("abc", "", 5, 3),
            ("foo", "xxxxxxx", 2, 3),
        ];
        for (a, b, cutoff, expected) in damerau {
            assert_eq!(
                damerau_levenshtein_cutoff(a, b, cutoff),
                expected,
                "{a:?} {b:?}"
            );
        }
    }

    #[test]
    fn jaro_family_bounds() {
        for f in [jaro_similarity, jaro_winkler_similarity] {
            assert_eq!(f("foo", "foo"), 1.0);
            assert_eq!(f("abc", "xyz"), 0.0);
            assert_eq!(f("café", "café"), 1.0);
            assert_eq!(f("", ""), 1.0);
            assert_eq!(f("abc", ""), 0.0);
            assert_eq!(f("", "abc"), 0.0);
        }
    }

    #[test]
    fn jaro_winkler_prefix_bonus() {
        let j = jaro_similarity("Vladimir", "Vladmir");
        let jw = jaro_winkler_similarity("Vladimir", "Vladmir");
        assert!(jw > j, "jw={jw} j={j}");
        assert!(jw > 0.9, "{jw}");
        let s = jaro_winkler_similarity("foo", "foox");
        assert!(s > 0.9 && s < 1.0, "{s}");
        // é ≠ e at the code-point level.
        let s = jaro_winkler_similarity("café", "cafe");
        assert!(s > 0.8 && s < 1.0, "{s}");
    }
}
