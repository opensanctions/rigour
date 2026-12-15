//! Native name construction, annotation and containment.
use std::borrow::Cow;
use std::collections::HashSet;
use std::hash::{Hash, Hasher};
use std::ops::Range;

use super::{NamePart, NamePartTag, NameTypeTag, Span, Symbol, SymbolCategory};
use crate::text::normalize::casefold;
use crate::text::tokenize::tokenize_name;

/// A name owns its parts. Keep their order and derived forms intact
/// when changing tags or attaching spans.
#[derive(Clone, Debug)]
pub struct Name {
    pub original: String,
    pub form: String,
    pub tag: NameTypeTag,
    pub parts: Vec<NamePart>,
    pub spans: Vec<Span>,
    pub comparable: String,
    pub norm_form: String,
}

impl PartialEq for Name {
    fn eq(&self, other: &Self) -> bool {
        self.form == other.form
    }
}
impl Eq for Name {}

impl Hash for Name {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.form.hash(state);
    }
}

impl Name {
    /// Tokenise an explicit form or the casefolded original.
    pub fn new(original: &str, form: Option<&str>, tag: NameTypeTag, phonetics: bool) -> Self {
        let form = form
            .map(str::to_owned)
            .unwrap_or_else(|| casefold(original));
        Self::from_forms(original.to_owned(), form, tag, phonetics)
    }

    pub(super) fn from_forms(
        original: String,
        form: String,
        tag: NameTypeTag,
        phonetics: bool,
    ) -> Self {
        let parts: Vec<_> = tokenize_name(&form, 1)
            .into_iter()
            .enumerate()
            .map(|(i, token)| NamePart::new(token, i as u32, NamePartTag::UNSET, phonetics))
            .collect();
        let comparable = parts
            .iter()
            .map(|p| p.comparable.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        let norm_form = parts
            .iter()
            .map(|p| p.form.as_str())
            .collect::<Vec<_>>()
            .join(" ");
        Self {
            original,
            form,
            tag,
            parts,
            spans: Vec::new(),
            comparable,
            norm_form,
        }
    }

    /// Tag ordered, possibly non-adjacent matches of a structured field.
    pub fn tag_text(&mut self, text: &str, tag: NamePartTag, max_matches: u32) {
        self.tag_tokens(&tokenize_name(&casefold(text), 1), tag, max_matches);
    }

    pub(super) fn tag_tokens(&mut self, tokens: &[String], tag: NamePartTag, max_matches: u32) {
        let indices = matching_indices(&self.parts, tokens, max_matches, |part, token| {
            part.form == token
        });
        for i in indices {
            self.parts[i].tag = merge_tag(self.parts[i].tag, tag);
        }
    }

    /// Attach one span per non-overlapping occurrence, once per phrase and symbol.
    pub fn apply_phrase(&mut self, phrase: &str, symbol: Symbol) {
        if self.spans.iter().any(|span| {
            span.symbol == symbol
                && span
                    .parts(self)
                    .map(|p| p.form.as_str())
                    .eq(phrase.split(' '))
        }) {
            return;
        }
        for range in phrase_ranges(&self.parts, phrase, |p, token| p.form == token) {
            self.spans.push(Span {
                parts: range.collect(),
                symbol: symbol.clone(),
            });
        }
    }

    /// Return false for a missing position or an already annotated part.
    pub fn apply_part(&mut self, index: usize, symbol: Symbol) -> bool {
        if index >= self.parts.len()
            || self
                .spans
                .iter()
                .any(|s| s.parts == [index] && s.symbol == symbol)
        {
            return false;
        }
        self.spans.push(Span {
            parts: vec![index],
            symbol,
        });
        true
    }

    /// Distinct annotations, regardless of which parts carry them.
    pub fn symbols(&self) -> HashSet<&Symbol> {
        self.spans.iter().map(|s| &s.symbol).collect()
    }

    /// Use multiset and initial evidence for people, then try substring containment.
    pub fn contains(&self, other: &Name) -> bool {
        self.view().contains(&other.view())
    }

    fn view(&self) -> NameView<'_> {
        NameView {
            form: &self.form,
            norm_form: &self.norm_form,
            tag: self.tag,
            parts: self
                .parts
                .iter()
                .map(|p| Cow::Borrowed(p.comparable.as_str()))
                .collect(),
            initials: self
                .spans
                .iter()
                .filter(|s| s.symbol.category == SymbolCategory::INITIAL)
                .map(|s| {
                    (
                        s.symbol.clone(),
                        s.parts(self)
                            .next()
                            .is_some_and(|p| p.form.chars().count() <= 1),
                    )
                })
                .collect(),
        }
    }
}

pub(super) fn merge_tag(current: NamePartTag, new: NamePartTag) -> NamePartTag {
    if current == NamePartTag::UNSET {
        new
    } else if current.can_match(new) {
        current
    } else {
        NamePartTag::AMBIGUOUS
    }
}

// Structured fields may skip tokens. Only commit complete sequences.
pub(super) fn matching_indices<T>(
    parts: &[T],
    tokens: &[String],
    max_matches: u32,
    matches: impl Fn(&T, &str) -> bool,
) -> Vec<usize> {
    let mut found = Vec::new();
    if tokens.is_empty() {
        return found;
    }
    let mut complete = 0;
    let mut count = 0;
    for (i, part) in parts.iter().enumerate() {
        if matches(part, &tokens[found.len() - complete]) {
            found.push(i);
            if found.len() - complete == tokens.len() {
                complete = found.len();
                count += 1;
                if count >= max_matches {
                    break;
                }
            }
        }
    }
    found.truncate(complete);
    found
}

// Tagger phrases require adjacent tokens, unlike structured fields.
pub(super) fn phrase_ranges<'a, T>(
    parts: &'a [T],
    phrase: &'a str,
    matches: impl Fn(&T, &str) -> bool + 'a,
) -> impl Iterator<Item = Range<usize>> + 'a {
    let tokens: Vec<_> = phrase.split(' ').collect();
    let mut next = 0;
    parts
        .windows(tokens.len())
        .enumerate()
        .filter_map(move |(start, window)| {
            if start < next || !window.iter().zip(&tokens).all(|(p, t)| matches(p, t)) {
                return None;
            }
            next = start + tokens.len();
            Some(start..next)
        })
}

/// Containment reads only these fields. Borrow native strings, or take
/// a snapshot of Python parts once per name before the quadratic pass.
pub(super) struct NameView<'a> {
    pub form: &'a str,
    pub norm_form: &'a str,
    pub tag: NameTypeTag,
    pub parts: Vec<Cow<'a, str>>,
    pub initials: Vec<(Symbol, bool)>,
}

impl NameView<'_> {
    /// Use multiset and initial evidence for people, then try substring containment.
    pub fn contains(&self, other: &Self) -> bool {
        if self.form == other.form
            || self.tag == NameTypeTag::UNK
            || self.parts.len() < other.parts.len()
        {
            return false;
        }
        if self.tag == NameTypeTag::PER {
            // Each token consumes at most one equal token on the other side.
            let mut remaining: Vec<_> = other.parts.iter().collect();
            for part in &self.parts {
                if let Some(i) = remaining.iter().position(|p| *p == part) {
                    remaining.swap_remove(i);
                }
            }
            let initials = other
                .initials
                .iter()
                .filter(|(symbol, short)| *short && self.initials.iter().any(|(s, _)| s == symbol))
                .count();
            if remaining.len() == initials {
                return true;
            }
        }
        self.norm_form.contains(other.norm_form)
    }
}

pub(super) fn survivors(names: &[NameView<'_>]) -> Vec<bool> {
    let mut kept = vec![true; names.len()];
    for (i, name) in names.iter().enumerate() {
        if !kept[i] {
            continue;
        }
        for (j, other) in names.iter().enumerate() {
            if i != j && kept[j] && name.contains(other) {
                kept[j] = false;
            }
        }
    }
    kept
}

pub(super) fn retained(names: &[Name]) -> Vec<bool> {
    survivors(&names.iter().map(Name::view).collect::<Vec<_>>())
}

/// Keep names that aren't contained in another name, in input order.
pub fn consolidate_names(names: &[Name]) -> Vec<&Name> {
    names
        .iter()
        .zip(retained(names))
        .filter_map(|(n, keep)| keep.then_some(n))
        .collect()
}
