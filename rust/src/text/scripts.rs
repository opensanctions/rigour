// Unicode script detection via ICU4X. Two exports:
//
// - `codepoint_script` — faithful Unicode Script property lookup for a single
//   codepoint. Returns "Common", "Inherited", real script long names, or None
//   for unassigned/invalid codepoints. (Takes u32 not char so callers can pass
//   ord() of any value including surrogates without triggering a TypeError at
//   the FFI boundary.)
//
// - `text_scripts` — set of distinct "real" scripts present in a string.
//   Iterates chars, keeps only those with General_Category in L* (letter) or
//   N* (number) groups, excludes Common/Inherited/Unknown from the result.
//   Foundational for the script-predicate family in rigour.text.scripts
//   (is_latin, is_modern_alphabet, is_dense_script).

use icu::properties::{
    CodePointMapData,
    props::{GeneralCategory, GeneralCategoryGroup, NamedEnumeratedProperty, Script},
};

pub fn codepoint_script(cp: u32) -> Option<&'static str> {
    let script = CodePointMapData::<Script>::new().get32(cp);
    if script == Script::Unknown {
        return None;
    }
    Some(script.long_name())
}

pub fn text_scripts(text: &str) -> Vec<&'static str> {
    let script_map = CodePointMapData::<Script>::new();
    let gc_map = CodePointMapData::<GeneralCategory>::new();
    let mut scripts: Vec<&'static str> = Vec::new();
    for ch in text.chars() {
        let gc = gc_map.get(ch);
        if !GeneralCategoryGroup::Letter.contains(gc) && !GeneralCategoryGroup::Number.contains(gc)
        {
            continue;
        }
        let script = script_map.get(ch);
        if matches!(script, Script::Common | Script::Inherited | Script::Unknown) {
            continue;
        }
        let name = script.long_name();
        if !scripts.contains(&name) {
            scripts.push(name);
        }
    }
    scripts
}

/// Return the scripts both strings have in common. Equivalent to
/// `text_scripts(a) ∩ text_scripts(b)` — only real scripts from
/// Letter/Number codepoints; Common/Inherited/Unknown are never
/// returned. Order: first-appearance in `a`.
///
/// An empty result is ambiguous — it can mean "scripts are
/// disjoint" *or* "one side has no real scripts" (numeric-only,
/// punctuation-only, empty). Pruning callers that care about the
/// distinction should treat empty-script inputs as wildcards.
pub fn common_scripts(a: &str, b: &str) -> Vec<&'static str> {
    let b_scripts: std::collections::HashSet<&'static str> = text_scripts(b).into_iter().collect();
    text_scripts(a)
        .into_iter()
        .filter(|s| b_scripts.contains(s))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn codepoint_script_cases() {
        let cases = [
            (0x0041, Some("Latin")),
            (0x0061, Some("Latin")),
            (0x0020, Some("Common")),
            (0x0030, Some("Common")),
            (0x0301, Some("Inherited")),
            (0x0410, Some("Cyrillic")),
            (0x4E2D, Some("Han")),
            (0xAC00, Some("Hangul")),
            (0x0391, Some("Greek")),
            (0x0627, Some("Arabic")),
            (0x0531, Some("Armenian")),
            (0x10A0, Some("Georgian")),
            // Lone surrogate and unassigned noncharacter.
            (0xD800, None),
            (0x10FFFE, None),
        ];
        for (cp, expected) in cases {
            assert_eq!(codepoint_script(cp), expected, "U+{cp:04X}");
        }
    }

    #[test]
    fn text_scripts_cases() {
        let scripts = text_scripts("Hello, мир! 中文 123");
        assert_eq!(scripts.len(), 3);
        for s in ["Latin", "Cyrillic", "Han"] {
            assert!(scripts.contains(&s), "{s}");
        }
        // Digits, punctuation and space are Common and excluded.
        assert!(text_scripts("123 !@#").is_empty());
        assert!(text_scripts("").is_empty());
        assert_eq!(text_scripts("Hello"), vec!["Latin"]);
        assert_eq!(text_scripts("Привет"), vec!["Cyrillic"]);
        assert_eq!(text_scripts("你好"), vec!["Han"]);
        assert_eq!(text_scripts("abcabc"), vec!["Latin"]);
    }

    #[test]
    fn common_scripts_cases() {
        let cases: [(&str, &str, &[&str]); 13] = [
            ("Hello", "World", &["Latin"]),
            ("Hello", "你好", &[]),
            ("你好", "Hello", &[]),
            ("Hello мир", "Владимир", &["Cyrillic"]),
            // A side without real scripts intersects to nothing.
            ("007", "123", &[]),
            ("!@#", "...", &[]),
            ("007", "Hello", &[]),
            ("Hello", "007", &[]),
            ("", "", &[]),
            ("", "Hello", &[]),
            ("Hello", "", &[]),
            ("2024 !@# 1-2", "!!! ... ???", &[]),
            ("Hello 你好", "Tokyo 東京", &["Latin", "Han"]),
        ];
        for (a, b, expected) in cases {
            assert_eq!(common_scripts(a, b), expected, "{a:?} {b:?}");
        }
    }
}
