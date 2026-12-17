//! Leading-prefix removers for person, organisation, and object
//! names — strip honorifics, articles, and vessel-class markers from
//! the head of a name before matching or indexing.

use std::sync::LazyLock;

use regex::Regex;

use crate::names::stopwords::{
    obj_name_prefixes_list, org_name_prefixes_list, person_name_prefixes_list,
};

fn build_prefix_regex(prefixes: &[String]) -> Regex {
    // Strip leading punctuation, then any prefixes followed by an
    // optional dot and required whitespace. Python's \s also includes
    // U+001C–U+001F, like squash_action. Match these separators here
    // so the remainder of the name keeps its original spacing.
    let joined = prefixes
        .iter()
        .map(|p| regex::escape(p))
        .collect::<Vec<_>>()
        .join("|");
    let pattern = format!(r"(?i)^\W*(({})\.?[\s\x1C-\x1F]+)*", joined);
    Regex::new(&pattern).expect("prefix regex compiles")
}

static PERSON_PREFIX_RE: LazyLock<Regex> =
    LazyLock::new(|| build_prefix_regex(&person_name_prefixes_list()));

static ORG_PREFIX_RE: LazyLock<Regex> =
    LazyLock::new(|| build_prefix_regex(&org_name_prefixes_list()));

static OBJ_PREFIX_RE: LazyLock<Regex> =
    LazyLock::new(|| build_prefix_regex(&obj_name_prefixes_list()));

/// Strip honorific prefixes ("Mr.", "Mrs.", "Dr.", "Lady", …) from
/// the head of a person name. Called before analysing or matching to
/// stop honorifics from contaminating part alignment.
pub fn remove_person_prefixes(name: &str) -> String {
    PERSON_PREFIX_RE.replace(name, "").into_owned()
}

/// Strip article-like prefixes ("The", …) from the head of an
/// organisation name. Drops "The Charitable Trust" → "Charitable
/// Trust" so matching doesn't penalise the shorter variant.
pub fn remove_org_prefixes(name: &str) -> String {
    ORG_PREFIX_RE.replace(name, "").into_owned()
}

/// Strip vessel-class markers ("M/V", "SS", …) and generic articles
/// from the head of an object name. `"M/V Oceanic"` → `"Oceanic"`.
pub fn remove_obj_prefixes(name: &str) -> String {
    OBJ_PREFIX_RE.replace(name, "").into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    type Case = (fn(&str) -> String, &'static str, &'static str);

    #[test]
    fn prefix_removal_cases() {
        let cases: [Case; 15] = [
            (remove_person_prefixes, "Mr. John Smith", "John Smith"),
            (remove_person_prefixes, "Mrs Mary Doe", "Mary Doe"),
            (remove_person_prefixes, "MR. John Smith", "John Smith"),
            (remove_person_prefixes, "dr John Smith", "John Smith"),
            (remove_person_prefixes, "John Smith", "John Smith"),
            (remove_org_prefixes, "The Acme Corp", "Acme Corp"),
            (remove_org_prefixes, "Acme Corp", "Acme Corp"),
            (remove_obj_prefixes, "M/V Oceanic", "Oceanic"),
            (remove_obj_prefixes, "M.V. Oceanic", "Oceanic"),
            (remove_obj_prefixes, "m v oceanic", "oceanic"),
            (remove_obj_prefixes, "M/T Oceanic", "Oceanic"),
            (remove_obj_prefixes, "mt oceanic", "oceanic"),
            (remove_obj_prefixes, "SS Oceanic", "Oceanic"),
            // A prefix must be followed by whitespace.
            (remove_obj_prefixes, "Mtwara Dawn", "Mtwara Dawn"),
            (remove_obj_prefixes, "Ssangyong Star", "Ssangyong Star"),
        ];
        for (remove, input, expected) in cases {
            assert_eq!(remove(input), expected, "{input:?}");
        }
    }

    #[test]
    fn information_separators_count_as_whitespace() {
        for separator in '\x1c'..='\x1f' {
            let name = format!("Dr.{separator}Anne   Marie");
            assert_eq!(remove_person_prefixes(&name), "Anne   Marie");
        }
    }
}
