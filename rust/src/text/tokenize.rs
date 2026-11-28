// `tokenize_name` and `tokenize_address` — split a string into
// tokens using Unicode General Category as the separator rule.
// `tokenize_name` is exposed to Python as
// `rigour.names.tokenize.tokenize_name`; `tokenize_address` backs
// the address analysis pass (via `Normalize::ADDRESS`). Each char's
// category is consulted directly via ICU's `CodePointMapData` —
// compiled_data is in-memory, look-ups are O(1), and a single pass
// over the string is fast enough that a per-codepoint cache would
// only add overhead.
//
// The two tokenizers carry deliberately separate category tables —
// they are expected to diverge as address matching tunes against
// its corpus, so no shared-config machinery.
//
// Name category mapping:
//
//   Whitespace (token separator): Cc, Zs, Zl, Zp, Pc, Pd, Ps, Pe,
//                                 Pi, Pf, Po, Sm, So
//   Delete:                       Cf, Co, Cn, Lm*, Mn, Me, No, Sc, Sk
//   Keep:                         everything else (L*, Nd, Nl, Mc)
//
//   * Lm is deleted EXCEPT for a small set of CJK marks listed in
//     KEEP_CHARS (prolonged-sound marks, ideographic iteration mark).
//   * SKIP_CHARS (dot + apostrophe/prime/accent variants) are always
//     deleted, even though some of those codepoints have a category
//     that would otherwise map to whitespace.

use icu::properties::{CodePointMapData, props::GeneralCategory};

use crate::text::normalize::CharAction;

// Characters deleted outright — punctuation inside abbreviations
// ("U.S.A." → "USA") and apostrophe-like marks inside names
// ("O'Brien" → "OBrien").
const SKIP_CHARS: &[char] = &[
    '.',        // U+002E FULL STOP
    '\u{0027}', // APOSTROPHE
    '\u{2018}', // LEFT SINGLE QUOTATION MARK
    '\u{2019}', // RIGHT SINGLE QUOTATION MARK
    '\u{02BC}', // MODIFIER LETTER APOSTROPHE
    '\u{02B9}', // MODIFIER LETTER PRIME
    '\u{0060}', // GRAVE ACCENT
    '\u{00B4}', // ACUTE ACCENT
];

// Lm (Modifier Letter) characters that carry meaning in real CJK
// names and must not be deleted.
const KEEP_CHARS: &[char] = &[
    '\u{30FC}', // KATAKANA-HIRAGANA PROLONGED SOUND MARK (ー)
    '\u{FF70}', // HALFWIDTH KATAKANA-HIRAGANA PROLONGED SOUND MARK (ｰ)
    '\u{3005}', // IDEOGRAPHIC ITERATION MARK (々)
];

fn category_action(cat: GeneralCategory) -> CharAction {
    use GeneralCategory::*;
    match cat {
        // Whitespace / token separator
        Control => CharAction::Whitespace, // Cc
        SpaceSeparator | LineSeparator | ParagraphSeparator => CharAction::Whitespace, // Zs/Zl/Zp
        ConnectorPunctuation | DashPunctuation | OpenPunctuation | ClosePunctuation
        | InitialPunctuation | FinalPunctuation | OtherPunctuation => CharAction::Whitespace, // Pc/Pd/Ps/Pe/Pi/Pf/Po
        MathSymbol | OtherSymbol => CharAction::Whitespace, // Sm/So

        // Delete — invisible/format chars, combining marks, modifier
        // letters (KEEP_CHARS override applied in the caller before
        // this lookup), other numbers, currency and modifier symbols.
        Format | PrivateUse | Unassigned => CharAction::Delete, // Cf/Co/Cn
        ModifierLetter => CharAction::Delete,                   // Lm
        NonspacingMark | EnclosingMark => CharAction::Delete,   // Mn/Me
        OtherNumber => CharAction::Delete,                      // No
        CurrencySymbol | ModifierSymbol => CharAction::Delete,  // Sc/Sk

        // Keep: L* (Ll/Lu/Lt/Lo), Nd, Nl, Mc (Brahmic/Indic vowel
        // signs), and anything else ICU might classify outside the
        // explicit buckets above. Mc is kept because Brahmic vowel
        // signs belong to their syllable; splitting on them would
        // break words into consonant runs.
        _ => CharAction::Keep,
    }
}

/// Split `text` into tokens using Unicode category-based separation.
/// `token_min_length` counts codepoints (matching Python `len()`),
/// not bytes.
///
/// Single pass: classify each char into Keep/Delete/Whitespace, append
/// to a scratch buffer, then split on ASCII whitespace and filter by
/// length. The classification lookup (`CodePointMapData::get`) is
/// cheap enough that re-doing it on every call is faster than
/// maintaining a per-process memo table.
pub fn tokenize_name(text: &str, token_min_length: usize) -> Vec<String> {
    let gc = CodePointMapData::<GeneralCategory>::new();
    let mut buf = String::with_capacity(text.len());

    for ch in text.chars() {
        // SKIP_CHARS and KEEP_CHARS override the category lookup.
        // Both sets are tiny so linear scan beats a HashSet.
        if SKIP_CHARS.contains(&ch) {
            continue;
        }
        if KEEP_CHARS.contains(&ch) {
            buf.push(ch);
            continue;
        }
        match category_action(gc.get(ch)) {
            CharAction::Keep => buf.push(ch),
            CharAction::Delete => {}
            CharAction::Whitespace => buf.push(' '),
        }
    }

    buf.split_whitespace()
        .filter(|t| t.chars().count() >= token_min_length)
        .map(|s| s.to_string())
        .collect()
}

// Symbols the address tokenizer keeps as token content — they act
// as signifiers in addresses ("№" marks a house/unit number, "&"
// joins building or street names) and are needles in the keyword
// forms table. Mirrors `CHARS_ALLOWED` in rigour/addresses/normalize.py.
const ADDRESS_KEEP_CHARS: &[char] = &[
    '&',        // U+0026 AMPERSAND (Po)
    '\u{2116}', // NUMERO SIGN № (So)
];

// Address category mapping. Differs from the name table only in
// ADDRESS_KEEP_CHARS, which overrides two symbol codepoints in the
// caller before this lookup. Mc (spacing marks) is kept here as in the
// name table: Brahmic vowel signs are part of their syllable, and
// splitting on them fragments Indic addresses into consonant runs.
fn category_action_address(cat: GeneralCategory) -> CharAction {
    use GeneralCategory::*;
    match cat {
        // Whitespace / token separator
        Control => CharAction::Whitespace, // Cc
        SpaceSeparator | LineSeparator | ParagraphSeparator => CharAction::Whitespace, // Zs/Zl/Zp
        ConnectorPunctuation | DashPunctuation | OpenPunctuation | ClosePunctuation
        | InitialPunctuation | FinalPunctuation | OtherPunctuation => CharAction::Whitespace, // Pc/Pd/Ps/Pe/Pi/Pf/Po
        MathSymbol | OtherSymbol => CharAction::Whitespace, // Sm/So

        // Delete — invisible/format chars, combining marks, modifier
        // letters (KEEP_CHARS override applied in the caller), other
        // numbers, currency and modifier symbols.
        Format | PrivateUse | Unassigned => CharAction::Delete, // Cf/Co/Cn
        ModifierLetter => CharAction::Delete,                   // Lm
        NonspacingMark | EnclosingMark => CharAction::Delete,   // Mn/Me
        OtherNumber => CharAction::Delete,                      // No
        CurrencySymbol | ModifierSymbol => CharAction::Delete,  // Sc/Sk

        // Keep: L* (Ll/Lu/Lt/Lo), Nd, Nl.
        _ => CharAction::Keep,
    }
}

/// Split `text` into address tokens using Unicode category-based
/// separation. `token_min_length` counts codepoints, not bytes.
///
/// Same single-pass shape as [`tokenize_name`] over a separate
/// category table, with two deltas: the address signifier symbols
/// `&` and `№` are kept as token content instead of splitting on
/// them, and the full stop separates instead of being deleted, so
/// abbreviated signifiers release their glued number ("д.39" →
/// "д 39", "стр.3" → "стр 3"). Letter/digit transitions inside a
/// token never split: alphanumeric postcodes ("SW1A", "M5H"), unit
/// letters ("3A") and ordinals ("30th") stay whole, and the address
/// tagger recognises whole ordinal tokens from its forms table.
pub fn tokenize_address(text: &str, token_min_length: usize) -> Vec<String> {
    let gc = CodePointMapData::<GeneralCategory>::new();
    let mut buf = String::with_capacity(text.len());

    for ch in text.chars() {
        if ch == '.' {
            buf.push(' ');
            continue;
        }
        if SKIP_CHARS.contains(&ch) {
            continue;
        }
        let action = if KEEP_CHARS.contains(&ch) || ADDRESS_KEEP_CHARS.contains(&ch) {
            CharAction::Keep
        } else {
            category_action_address(gc.get(ch))
        };
        match action {
            CharAction::Keep => buf.push(ch),
            CharAction::Delete => {}
            CharAction::Whitespace => buf.push(' '),
        }
    }

    buf.split_whitespace()
        .filter(|t| t.chars().count() >= token_min_length)
        .map(|s| s.to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn check(tokenize: fn(&str, usize) -> Vec<String>, cases: &[(&str, &[&str])]) {
        for (input, expected) in cases {
            assert_eq!(tokenize(input, 1), *expected, "{input:?}");
        }
    }

    #[test]
    fn tokenize_name_cases() {
        check(
            tokenize_name,
            &[
                ("John Doe", &["John", "Doe"]),
                ("Bond, James Bond", &["Bond", "James", "Bond"]),
                ("Bashar al-Assad", &["Bashar", "al", "Assad"]),
                ("", &[]),
                ("---", &[]),
                ("foo  bar", &["foo", "bar"]),
                (" foo ", &["foo"]),
                // Skip chars are deleted, not split on.
                ("O\u{0027}Brien", &["OBrien"]),
                ("O\u{2019}Brien", &["OBrien"]),
                ("O\u{2018}Brien", &["OBrien"]),
                ("O\u{02BC}Brien", &["OBrien"]),
                ("C.I.A.", &["CIA"]),
                ("U.S.A.", &["USA"]),
                ("...", &[]),
                // Cc and Sm separate; Cf, Sc and Mn are deleted.
                ("foo\x00bar", &["foo", "bar"]),
                ("a+b", &["a", "b"]),
                ("$100", &["100"]),
                ("n\u{0308}", &["n"]),
                ("re\u{0301}sume\u{0301}", &["resume"]),
                ("foo\u{200B}bar", &["foobar"]),
                ("foo\u{200C}bar", &["foobar"]),
                ("foo\u{200D}bar", &["foobar"]),
                ("foo\u{200F}bar", &["foobar"]),
                ("foo\u{200E}bar", &["foobar"]),
                ("بشار الأسد", &["بشار", "الأسد"]),
                (
                    "维克托·亚历山德罗维奇·卢卡申科",
                    &["维克托", "亚历山德罗维奇", "卢卡申科"],
                ),
                ("习近平", &["习近平"]),
                ("김민석", &["김민석"]),
                ("田中！太郎", &["田中", "太郎"]),
                ("東京，日本", &["東京", "日本"]),
                // ・ (Po) splits; the Lm marks in KEEP_CHARS stay.
                ("ウラジーミル・プーチン", &["ウラジーミル", "プーチン"]),
                ("ウラジーミル", &["ウラジーミル"]),
                ("佐々木", &["佐々木"]),
                ("野々村", &["野々村"]),
                ("ｱｰﾄ", &["ｱｰﾄ"]),
                // Mc vowel signs are token content.
                ("की", &["की"]),
                // Known limitation: Mn (asat etc.) is deleted, which mangles Burmese.
                ("အောင်ဆန်းစုကြည်", &["အောငဆနးစကြည"]),
            ],
        );
    }

    #[test]
    fn tokenize_name_min_length_counts_chars() {
        assert_eq!(tokenize_name("Bashar al-Assad", 3), vec!["Bashar", "Assad"]);
        assert_eq!(tokenize_name("foo", 4), Vec::<String>::new());
    }

    #[test]
    fn tokenize_address_cases() {
        check(
            tokenize_address,
            &[
                (
                    "2221 30th Ave S, Fargo",
                    &["2221", "30th", "Ave", "S", "Fargo"],
                ),
                ("17/1", &["17", "1"]),
                ("58103-5872", &["58103", "5872"]),
                ("P.O. Box 7155", &["P", "O", "Box", "7155"]),
                // The full stop separates, releasing glued numbers.
                ("д.39 К.1", &["д", "39", "К", "1"]),
                ("стр.3", &["стр", "3"]),
                ("Bahnhofstr. 12", &["Bahnhofstr", "12"]),
                // Letter/digit transitions never split.
                ("SW1A 2AA", &["SW1A", "2AA"]),
                ("Flat 3A", &["Flat", "3A"]),
                ("16V", &["16V"]),
                ("No10", &["No10"]),
                ("1号楼", &["1号楼"]),
                // № and & are token content.
                ("д. № 17", &["д", "№", "17"]),
                ("№17", &["№17"]),
                ("5th & Main", &["5th", "&", "Main"]),
                ("की", &["की"]),
                ("हिन्दुस्तान", &["हिनदसतान"]),
                ("", &[]),
                (" ,,, --- ", &[]),
            ],
        );
    }
}
