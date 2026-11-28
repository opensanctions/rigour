// Flag-based text normalization.
//
// `normalize(text, flags, cleanup)` runs the requested steps in a fixed
// pipeline order independent of bit order:
//
//   1. STRIP               — trim leading/trailing whitespace
//   2. NFKD / NFKC / NFC   — at most one is meaningful; later-declared wins
//   3. CASEFOLD            — Unicode full casefold (ß → ss, not lowercase)
//   4. category_replace    — runs when `cleanup != Cleanup::Noop`
//   5. SQUASH_SPACES       — delete invisible format chars, collapse
//                            runs of whitespace, trim ends
//   6. NAME / ADDRESS      — tokenize_name / tokenize_address then join
//                            with a single space (NAME wins if both set)
//
// Transliteration is NOT part of this pipeline — rigour's public
// surface is `text::translit::maybe_ascii` (narrow, opportunistic).
//
// Empty output → None, matching the `Optional[str]` contract of the
// Python `Normalizer` type.

use bitflags::bitflags;
use icu::casemap::CaseMapper;
use icu::normalizer::{ComposingNormalizerBorrowed, DecomposingNormalizerBorrowed};
use icu::properties::{CodePointMapData, props::GeneralCategory};

use crate::text::tokenize::{tokenize_address, tokenize_name};

bitflags! {
    // Hash lets `Normalize` be used as part of a HashMap key — see
    // the per-flag Replacer cache in names::org_types.
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub struct Normalize: u16 {
        const STRIP         = 1 << 0;
        const SQUASH_SPACES = 1 << 1;
        const CASEFOLD      = 1 << 2;
        const NFC           = 1 << 3;
        const NFKC          = 1 << 4;
        const NFKD          = 1 << 5;
        // Runs tokenize_name on the intermediate string and rejoins the
        // tokens with a single ASCII space.
        const NAME          = 1 << 6;
        // Like NAME, but tokenizes with tokenize_address — the
        // address-specific category table. Mutually exclusive with
        // NAME in practice; NAME wins when both are set.
        const ADDRESS       = 1 << 7;
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Cleanup {
    #[default]
    Noop,
    Strong,
    Slug,
}

/// Per-codepoint verdict used by the category-driven loops in this
/// module (`category_replace`) and in `text::tokenize`. Shared here
/// because both consumers classify a `GeneralCategory` into the same
/// three-way action.
pub enum CharAction {
    Keep,
    Delete,
    Whitespace,
}

// Strong — aggressive cleanup, matches normality.constants.UNICODE_CATEGORIES
// except that Mc (spacing marks) is kept: Brahmic vowel signs belong to
// their syllable, and turning them into whitespace splits words.
fn action_strong(cat: GeneralCategory) -> CharAction {
    use GeneralCategory::*;
    match cat {
        Control => CharAction::Whitespace, // Cc
        Format | Surrogate | PrivateUse | Unassigned => CharAction::Delete, // Cf/Cs/Co/Cn
        ModifierLetter | NonspacingMark | EnclosingMark => CharAction::Delete, // Lm/Mn/Me
        OtherNumber => CharAction::Delete, // No
        SpaceSeparator | LineSeparator | ParagraphSeparator => CharAction::Whitespace, // Zs/Zl/Zp
        ConnectorPunctuation | DashPunctuation | OpenPunctuation | ClosePunctuation
        | InitialPunctuation | FinalPunctuation | OtherPunctuation => CharAction::Whitespace, // Pc/Pd/Ps/Pe/Pi/Pf/Po
        MathSymbol => CharAction::Whitespace, // Sm
        CurrencySymbol | ModifierSymbol => CharAction::Delete, // Sc/Sk
        OtherSymbol => CharAction::Whitespace, // So
        _ => CharAction::Keep,                // Letters (except Lm) and numbers (Nd/Nl) kept
    }
}

// Slug — matches normality.constants.SLUG_CATEGORIES, with Mc kept as
// in Strong. Differences from Strong: Lm & Mn are kept (not deleted);
// Cc is deleted (not replaced with WS).
fn action_slug(cat: GeneralCategory) -> CharAction {
    use GeneralCategory::*;
    match cat {
        Control | Format | Surrogate | PrivateUse | Unassigned => CharAction::Delete, // Cc/Cf/Cs/Co/Cn
        // Lm (ModifierLetter) and Mn (NonspacingMark) fall through to Keep.
        EnclosingMark => CharAction::Delete, // Me
        OtherNumber => CharAction::Delete,   // No
        SpaceSeparator | LineSeparator | ParagraphSeparator => CharAction::Whitespace,
        ConnectorPunctuation | DashPunctuation | OpenPunctuation | ClosePunctuation
        | InitialPunctuation | FinalPunctuation | OtherPunctuation => CharAction::Whitespace,
        MathSymbol => CharAction::Whitespace,
        CurrencySymbol | ModifierSymbol => CharAction::Delete,
        OtherSymbol => CharAction::Whitespace,
        _ => CharAction::Keep,
    }
}

fn category_replace(text: &str, cleanup: Cleanup) -> String {
    let gc = CodePointMapData::<GeneralCategory>::new();
    let mut out = String::with_capacity(text.len());
    for ch in text.chars() {
        let cat = gc.get(ch);
        let action = match cleanup {
            Cleanup::Noop => CharAction::Keep,
            Cleanup::Strong => action_strong(cat),
            Cleanup::Slug => action_slug(cat),
        };
        match action {
            CharAction::Keep => out.push(ch),
            CharAction::Delete => {}
            CharAction::Whitespace => out.push(' '),
        }
    }
    out
}

/// Per-codepoint verdict of the SQUASH_SPACES step. Shared with the
/// offset-mapped haystack in `names::org_types` so the display
/// replacer classifies input exactly like the needle normalisation.
pub(crate) enum SquashAction {
    /// Invisible format characters — copy/paste residue that would
    /// otherwise block matching ("Gm\u{00AD}bH" must compare equal to
    /// "GmbH"): zero-width space/joiners, BOM, soft hyphen, word
    /// joiner and the invisible math operators. These are Cf, not
    /// White_Space, so the whitespace arm never sees them.
    Delete,
    /// Whitespace, collapsed to a single ASCII space per run. Includes
    /// U+001C..=U+001F (information separators): Python's
    /// `str.split()` / `\s` treat them as whitespace, the Unicode
    /// White_Space property behind `char::is_whitespace` does not.
    Space,
    Keep,
}

pub(crate) fn squash_action(ch: char) -> SquashAction {
    match ch {
        '\u{200B}'..='\u{200D}' | '\u{FEFF}' | '\u{00AD}' | '\u{2060}'..='\u{2064}' => {
            SquashAction::Delete
        }
        c if c.is_whitespace() || ('\u{1C}'..='\u{1F}').contains(&c) => SquashAction::Space,
        _ => SquashAction::Keep,
    }
}

fn squash_spaces(text: &str) -> String {
    // Delete invisible format characters, collapse runs of whitespace
    // into single ASCII spaces, trim ends. Called inside the hot
    // matching loop, which is why this is a hand-written single-pass
    // loop rather than a regex replace: no per-call LazyLock deref, no
    // intermediate allocation, no regex automaton overhead.
    let mut out = String::with_capacity(text.len());
    let mut last_was_space = true; // suppresses leading whitespace
    for ch in text.chars() {
        match squash_action(ch) {
            SquashAction::Delete => {}
            SquashAction::Space => {
                if !last_was_space {
                    out.push(' ');
                    last_was_space = true;
                }
            }
            SquashAction::Keep => {
                out.push(ch);
                last_was_space = false;
            }
        }
    }
    if out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Unicode full casefold (ICU4X `CaseMapper::fold_string`).
/// Matches Python's `str.casefold()` for our corpus (ß → ss, Greek
/// sigma forms normalised, etc.). Preserves the composition form of
/// the input: no implicit NFC / NFKD.
///
/// Callers that also want the bigger normalisation pipeline should
/// use [`normalize`] with `Normalize::CASEFOLD` set; callers that
/// just want casefolding alone go through this primitive directly.
pub fn casefold(text: &str) -> String {
    CaseMapper::new().fold_string(text).into_owned()
}

pub fn normalize(text: &str, flags: Normalize, cleanup: Cleanup) -> Option<String> {
    let mut s = if flags.contains(Normalize::STRIP) {
        text.trim().to_string()
    } else {
        text.to_string()
    };

    // Unicode normal form — at most one is meaningful; later-set wins
    // (NFKD ⊃ NFKC ⊃ NFC in "aggression").
    if flags.contains(Normalize::NFKD) {
        s = DecomposingNormalizerBorrowed::new_nfkd()
            .normalize(&s)
            .into_owned();
    } else if flags.contains(Normalize::NFKC) {
        s = ComposingNormalizerBorrowed::new_nfkc()
            .normalize(&s)
            .into_owned();
    } else if flags.contains(Normalize::NFC) {
        s = ComposingNormalizerBorrowed::new_nfc()
            .normalize(&s)
            .into_owned();
    }

    if flags.contains(Normalize::CASEFOLD) {
        s = casefold(&s);
    }

    if cleanup != Cleanup::Noop {
        s = category_replace(&s, cleanup);
    }

    if flags.contains(Normalize::SQUASH_SPACES) {
        s = squash_spaces(&s);
    }

    if flags.contains(Normalize::NAME) {
        // token_min_length = 1 matches `normalize_name`'s call to
        // `tokenize_name(name)` with its default. `split_whitespace`
        // inside the tokenizer already collapses runs and trims edges,
        // so SQUASH_SPACES plus NAME is harmless overlap, not a bug.
        s = tokenize_name(&s, 1).join(" ");
    } else if flags.contains(Normalize::ADDRESS) {
        s = tokenize_address(&s, 1).join(" ");
    }

    if s.is_empty() { None } else { Some(s) }
}

#[cfg(test)]
mod tests {
    use super::*;

    type Case = (&'static str, Normalize, Cleanup, Option<&'static str>);

    fn check(cases: &[Case]) {
        for (input, flags, cleanup, expected) in cases {
            assert_eq!(
                normalize(input, *flags, *cleanup).as_deref(),
                *expected,
                "{input:?} {flags:?} {cleanup:?}"
            );
        }
    }

    const NOOP: Cleanup = Cleanup::Noop;
    const SQUASH: Normalize = Normalize::SQUASH_SPACES;

    #[test]
    fn strip_and_casefold() {
        let fold = Normalize::CASEFOLD;
        check(&[
            ("  hi  ", Normalize::STRIP, NOOP, Some("hi")),
            ("hi", Normalize::STRIP, NOOP, Some("hi")),
            ("   ", Normalize::STRIP, NOOP, None),
            ("", Normalize::STRIP, NOOP, None),
            ("HELLO", fold, NOOP, Some("hello")),
            ("Straße", fold, NOOP, Some("strasse")),
            // Full casefold, not lowercase: "ß".lower() would stay "ß".
            ("ß", fold, NOOP, Some("ss")),
        ]);
    }

    #[test]
    fn squash_collapses_all_whitespace() {
        check(&[
            ("a   b\t c", SQUASH, NOOP, Some("a b c")),
            ("  hi  ", SQUASH, NOOP, Some("hi")),
            ("a\tb", SQUASH, NOOP, Some("a b")),
            ("a\nb", SQUASH, NOOP, Some("a b")),
            ("a\rb", SQUASH, NOOP, Some("a b")),
            ("a\u{000B}b", SQUASH, NOOP, Some("a b")),
            ("a\u{000C}b", SQUASH, NOOP, Some("a b")),
            ("a \t\r\n b", SQUASH, NOOP, Some("a b")),
            ("a\u{00A0}b", SQUASH, NOOP, Some("a b")),
            ("\u{00A0}hello\u{00A0}", SQUASH, NOOP, Some("hello")),
            ("a\u{202F}b", SQUASH, NOOP, Some("a b")),
            ("中\u{3000}文", SQUASH, NOOP, Some("中 文")),
            ("a\u{2028}b", SQUASH, NOOP, Some("a b")),
            ("a\u{2029}b", SQUASH, NOOP, Some("a b")),
            (
                "foo\u{00A0}\t\u{2003}\u{3000}bar",
                SQUASH,
                NOOP,
                Some("foo bar"),
            ),
            // U+001C..=U+001F are whitespace to Python `str.split()`,
            // though not to Unicode White_Space; we side with Python.
            ("a\u{1C}b", SQUASH, NOOP, Some("a b")),
            ("a \u{1D}\u{1E}\u{1F} b", SQUASH, NOOP, Some("a b")),
            ("\u{1C}\u{1F}", SQUASH, NOOP, None),
            ("   ", SQUASH, NOOP, None),
            ("\t\n\r", SQUASH, NOOP, None),
            ("\u{00A0}\u{3000}\u{2028}", SQUASH, NOOP, None),
            ("", Normalize::CASEFOLD | SQUASH, NOOP, None),
        ]);
    }

    #[test]
    fn squash_deletes_invisible_format_chars() {
        // Copy/paste residue: "Gm\u{00AD}bH" from a PDF must match "GmbH".
        check(&[
            ("a\u{200B}b", SQUASH, NOOP, Some("ab")),
            ("a\u{200C}b", SQUASH, NOOP, Some("ab")),
            ("a\u{200D}b", SQUASH, NOOP, Some("ab")),
            ("\u{FEFF}hello", SQUASH, NOOP, Some("hello")),
            ("Gm\u{00AD}bH", SQUASH, NOOP, Some("GmbH")),
            ("a\u{2060}b\u{2064}c", SQUASH, NOOP, Some("abc")),
            // Inside a whitespace run they neither add a space nor block
            // the collapse.
            ("a \u{200B} b", SQUASH, NOOP, Some("a b")),
            ("ab\u{00AD}", SQUASH, NOOP, Some("ab")),
            ("\u{200B}\u{FEFF}", SQUASH, NOOP, None),
        ]);
    }

    #[test]
    fn squash_output_whitespace_is_ascii_space() {
        let out = normalize("a\u{00A0}b\u{3000}c", SQUASH, NOOP).unwrap();
        assert_eq!(out, "a b c");
        assert!(out.chars().filter(|c| c.is_whitespace()).all(|c| c == ' '));
    }

    #[test]
    fn unicode_normal_forms() {
        check(&[
            ("e\u{0301}", Normalize::NFC, NOOP, Some("é")),
            ("é", Normalize::NFKD, NOOP, Some("e\u{0301}")),
        ]);
    }

    #[test]
    fn cleanup_profiles() {
        let none = Normalize::empty();
        check(&[
            ("hello, world!", none, NOOP, Some("hello, world!")),
            ("hello,world", SQUASH, Cleanup::Strong, Some("hello world")),
            // Strong deletes combining marks; Slug keeps them.
            ("e\u{0301}", none, Cleanup::Strong, Some("e")),
            ("e\u{0301}", none, Cleanup::Slug, Some("e\u{0301}")),
            ("!!!", SQUASH, Cleanup::Strong, None),
            // Slug deletes Cc where Strong would turn it into a space.
            ("a\u{0007}b", none, Cleanup::Slug, Some("ab")),
            // The Mc vowel sign U+0940 stays under both profiles; the Mn
            // virama U+094D is deleted by Strong only.
            ("हिन्दी", none, Cleanup::Strong, Some("हिनदी")),
            ("हिन्दी", none, Cleanup::Slug, Some("हिन्दी")),
        ]);
    }

    #[test]
    fn composed_pipelines() {
        check(&[
            (
                "  Foo  Bar  ",
                Normalize::STRIP | SQUASH,
                NOOP,
                Some("Foo Bar"),
            ),
            (
                "  FOO   Bar  ",
                Normalize::STRIP | Normalize::CASEFOLD | SQUASH,
                NOOP,
                Some("foo bar"),
            ),
            // `rigour.text.stopwords.normalize_text`.
            (
                "Hello, World!",
                Normalize::CASEFOLD | SQUASH,
                Cleanup::Slug,
                Some("hello world"),
            ),
        ]);
    }

    #[test]
    fn name_flag_tokenizes_and_rejoins() {
        let name = Normalize::NAME;
        // `rigour.names.tokenize.normalize_name` is CASEFOLD | NAME.
        let folded = Normalize::CASEFOLD | Normalize::NAME;
        check(&[
            // Skip chars are deleted, other punctuation separates.
            ("O'Brien, James", name, NOOP, Some("OBrien James")),
            ("U.S.A.", name, NOOP, Some("USA")),
            ("a\u{00A0}b\u{3000}c", name, NOOP, Some("a b c")),
            // ー (Lm) is kept inside tokens; ・ (Po) splits.
            (
                "ウラジーミル・プーチン",
                name,
                NOOP,
                Some("ウラジーミル プーチン"),
            ),
            ("...", name, NOOP, None),
            ("   ", name, NOOP, None),
            ("", name, NOOP, None),
            ("John DOE", folded, NOOP, Some("john doe")),
            ("Bashar al-Assad", folded, NOOP, Some("bashar al assad")),
            ("Straße", folded, NOOP, Some("strasse")),
            ("  Hello   World  ", name, NOOP, Some("Hello World")),
            (
                "  Hello   World  ",
                name | SQUASH,
                NOOP,
                Some("Hello World"),
            ),
        ]);
    }

    #[test]
    fn address_flag_uses_address_tokenizer() {
        check(&[
            (
                "Пр. № 17, 5th & Main",
                Normalize::ADDRESS,
                NOOP,
                Some("Пр № 17 5th & Main"),
            ),
            // NAME wins when both are set: "№" and "&" separate.
            (
                "№ 17 & A",
                Normalize::NAME | Normalize::ADDRESS,
                NOOP,
                Some("17 A"),
            ),
        ]);
    }
}
