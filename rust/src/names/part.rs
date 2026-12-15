//! Token values and annotations owned by a name.
use crate::names::tag::NamePartTag;
use crate::names::{Name, Symbol};
use crate::text::numbers::string_number;
use crate::text::phonetics::metaphone;
use crate::text::translit::{maybe_ascii, should_ascii};
use std::hash::{Hash, Hasher};

fn strip_nonalnum(text: &str) -> Option<String> {
    let out: String = text.chars().filter(|c| c.is_alphanumeric()).collect();
    if out.is_empty() { None } else { Some(out) }
}

fn compute_ascii(
    form: &str,
    numeric: bool,
    latinize: bool,
    integer: Option<i64>,
) -> Option<String> {
    if numeric {
        return integer.map(|v| v.to_string());
    }
    if !latinize {
        return None;
    }
    if form.is_ascii() {
        return strip_nonalnum(form);
    }
    let translit = maybe_ascii(form, false);
    strip_nonalnum(&translit)
}

fn compute_comparable(
    form: &str,
    numeric: bool,
    latinize: bool,
    integer: Option<i64>,
    ascii: Option<&str>,
) -> String {
    if numeric {
        if let Some(v) = integer {
            return v.to_string();
        }
        // Numbers too large for i64 (20+ digits) keep their digits,
        // normalised for leading zeros like the integer path — an
        // empty comparable would make distinct oversized registry
        // numbers compare equal and leave gaps in joined
        // comparable strings.
        let trimmed = form.trim_start_matches('0');
        return if trimmed.is_empty() {
            "0".to_string()
        } else {
            trimmed.to_string()
        };
    }
    if !latinize {
        return form.to_string();
    }
    match ascii {
        Some(a) => a.to_string(),
        None => form.to_string(),
    }
}

fn compute_metaphone(
    phonetics: bool,
    latinize: bool,
    numeric: bool,
    ascii: Option<&str>,
) -> Option<String> {
    if !phonetics || !latinize || numeric {
        return None;
    }
    let text = ascii?;
    if text.chars().count() <= 2 {
        return None;
    }
    // `maybe_ascii` can leave non-ASCII Latin (`ĸ`); metaphone would
    // return "" for it, and the field should be `None` instead.
    if !text.is_ascii() {
        return None;
    }
    Some(metaphone(text))
}

/// A token whose identity within a name is its position and form.
/// Tag changes do not affect equality or hashing.
#[derive(Clone, Debug)]
pub struct NamePart {
    pub form: String,
    pub index: u32,
    pub tag: NamePartTag,
    pub latinize: bool,
    pub numeric: bool,
    pub ascii: Option<String>,
    pub integer: Option<i64>,
    pub comparable: String,
    pub metaphone: Option<String>,
}

impl NamePart {
    /// Build a token from the casefolded form.
    pub fn new(form: impl Into<String>, index: u32, tag: NamePartTag, phonetics: bool) -> Self {
        let form = form.into();
        let numeric = !form.is_empty() && form.chars().all(|c| c.is_numeric());
        let latinize = should_ascii(&form);
        // Plain ASCII digit strings parse directly — exact up to 19
        // digits, where the string_number fallback (f64-based, used
        // for non-ASCII numerals) loses integer precision past 2^53
        // and would silently corrupt registry-number values.
        let integer = if numeric {
            form.parse::<i64>()
                .ok()
                .or_else(|| match string_number(&form) {
                    Some(v)
                        if v.is_finite()
                            && v.fract() == 0.0
                            && v >= i64::MIN as f64
                            && v <= i64::MAX as f64 =>
                    {
                        Some(v as i64)
                    }
                    _ => None,
                })
        } else {
            None
        };
        let ascii_s = compute_ascii(&form, numeric, latinize, integer);
        let comparable_str =
            compute_comparable(&form, numeric, latinize, integer, ascii_s.as_deref());
        let metaphone_s = compute_metaphone(phonetics, latinize, numeric, ascii_s.as_deref());

        Self {
            form,
            index,
            tag,
            latinize,
            numeric,
            ascii: ascii_s,
            integer,
            comparable: comparable_str,
            metaphone: metaphone_s,
        }
    }
}

impl PartialEq for NamePart {
    fn eq(&self, other: &Self) -> bool {
        self.index == other.index && self.form == other.form
    }
}
impl Eq for NamePart {}

impl Hash for NamePart {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.index.hash(state);
        self.form.hash(state);
    }
}

/// Positions in the owning name. Keep the order when resolving a span.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Span {
    pub parts: Vec<usize>,
    pub symbol: Symbol,
}

impl Span {
    /// Resolve against the name this span belongs to.
    ///
    /// # Panics
    /// Iteration panics if a position lies outside the supplied name.
    pub fn parts<'a>(&'a self, name: &'a Name) -> impl Iterator<Item = &'a NamePart> {
        self.parts.iter().map(|&i| &name.parts[i])
    }

    pub fn comparable(&self, name: &Name) -> String {
        self.parts(name)
            .map(|p| p.comparable.as_str())
            .collect::<Vec<_>>()
            .join(" ")
    }
}
