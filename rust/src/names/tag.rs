//! Tag enums for classifying names and name parts.
//!
//! - [`NameTypeTag`] — what kind of thing a name describes
//!   (person / organisation / object / unknown).
//! - [`NamePartTag`] — the structural role of a part within a name
//!   (given / family / middle / honorific / stopword / …).
//!
//! Both are exposed to Python as `#[pyclass]` enums. Hashing and
//! equality are structural.

#[cfg(feature = "python")]
use pyo3::prelude::*;

/// What kind of thing a name describes. Drives which pipeline passes
/// apply when a [`crate::names::name::Name`] is analysed.
#[allow(non_camel_case_types)]
#[cfg_attr(
    feature = "python",
    pyclass(eq, hash, frozen, from_py_object, module = "rigour._core")
)]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum NameTypeTag {
    /// Unknown — default for names without a schema hint. No
    /// tagger pass runs.
    UNK,
    /// Legal entity, possibly a person or organisation — used when
    /// the schema can't disambiguate. Triggers org-type replacement
    /// + org tagger; may upgrade to `ORG` during `infer_part_tags`.
    ENT,
    /// Person. Triggers person-prefix strip + person tagger.
    PER,
    /// Organisation / company. Triggers org-type replacement +
    /// org-prefix strip + org tagger.
    ORG,
    /// Object (vessel, security, aircraft, …). Name is constructed
    /// but no tagger pass runs.
    OBJ,
}

impl NameTypeTag {
    /// Short stable string key used for downstream serialisation
    /// (index fields, logs, JSON output). Matches the variant name.
    pub fn value(&self) -> &'static str {
        match self {
            NameTypeTag::UNK => "UNK",
            NameTypeTag::ENT => "ENT",
            NameTypeTag::PER => "PER",
            NameTypeTag::ORG => "ORG",
            NameTypeTag::OBJ => "OBJ",
        }
    }
}

#[cfg(feature = "python")]
#[pymethods]
impl NameTypeTag {
    #[getter(value)]
    fn py_value(&self) -> &'static str {
        self.value()
    }
}

/// The structural role of a part within a name. A newly-constructed
/// [`crate::names::part::NamePart`] starts as `UNSET`; the tagging
/// pipeline promotes it based on external hints (firstName,
/// lastName, …) or pattern matches (numeric, stopword, legal form).
#[allow(non_camel_case_types)]
#[cfg_attr(
    feature = "python",
    pyclass(eq, hash, frozen, from_py_object, module = "rigour._core")
)]
#[derive(Copy, Clone, Debug, PartialEq, Eq, Hash)]
pub enum NamePartTag {
    /// Untagged — default at construction, pending inference.
    UNSET,
    /// The part matched an external hint but conflicts with its
    /// existing tag; no single role fits.
    AMBIGUOUS,

    /// Professional or courtesy title (Prof., Dr., …).
    TITLE,
    /// Given name (firstName / forename).
    GIVEN,
    /// Middle name.
    MIDDLE,
    /// Family name (surname / lastName).
    FAMILY,
    /// Tribal name or clan designation.
    TRIBAL,
    /// Patronymic — name derived from the father's name. Legacy; the
    /// current tagging pipeline never produces this tag (ambiguous
    /// father-name values are tagged `MIDDLE` + `FAMILY` to cover
    /// both Slavic patronymic and Hispanic additional-family-name
    /// conventions). Kept for callers that hand-tag names from
    /// sources with explicit patronymic structure.
    PATRONYMIC,
    /// Matronymic — name derived from the mother's name. Legacy; see
    /// the note on `PATRONYMIC`.
    MATRONYMIC,
    /// Honorific particle (Sir, Dame, …). Semantically adjacent to
    /// `TITLE`; kept distinct for locale-specific handling.
    HONORIFIC,
    /// Generational suffix (Jr., Sr., III, …).
    SUFFIX,
    /// Nickname / weak alias attached to a name.
    NICK,

    /// Stopword (low-information token like "the", "of", "and").
    STOP,
    /// Purely numeric part (ordinal, year, identifier number).
    NUM,
    /// Legal-form component of an organisation name (LLC, Inc, …).
    LEGAL,
}

/// Tags that match anything under [`NamePartTag::can_match`] —
/// neutral placeholders (`UNSET`, `AMBIGUOUS`) and stopwords
/// (semantically carry no name-side information).
pub const WILDCARDS: &[NamePartTag] = &[
    NamePartTag::UNSET,
    NamePartTag::AMBIGUOUS,
    NamePartTag::STOP,
];

/// Tags whose parts can receive an `INITIAL` symbol when they
/// consist of a single character.
pub const INITIAL_TAGS: &[NamePartTag] = &[
    NamePartTag::GIVEN,
    NamePartTag::MIDDLE,
    NamePartTag::PATRONYMIC,
    NamePartTag::MATRONYMIC,
];

/// Tags that sit on the given-name side of a name.
pub const GIVEN_NAME_TAGS: &[NamePartTag] = &[
    NamePartTag::GIVEN,
    NamePartTag::MIDDLE,
    NamePartTag::PATRONYMIC,
    NamePartTag::MATRONYMIC,
    NamePartTag::HONORIFIC,
    NamePartTag::STOP,
    NamePartTag::NICK,
];

/// Tags that sit on the family-name side of a name.
pub const FAMILY_NAME_TAGS: &[NamePartTag] = &[
    NamePartTag::PATRONYMIC,
    NamePartTag::MATRONYMIC,
    NamePartTag::FAMILY,
    NamePartTag::SUFFIX,
    NamePartTag::TRIBAL,
    NamePartTag::HONORIFIC,
    NamePartTag::NUM,
    NamePartTag::STOP,
];

/// Canonical display order for name parts by tag.
///
/// Every [`NamePartTag`] variant appears exactly once — consumers can
/// rely on [`NamePartTag::order_index`] never panicking.
pub const NAME_TAGS_ORDER: &[NamePartTag] = &[
    NamePartTag::HONORIFIC,
    NamePartTag::TITLE,
    NamePartTag::GIVEN,
    NamePartTag::MIDDLE,
    NamePartTag::NICK,
    NamePartTag::PATRONYMIC,
    NamePartTag::MATRONYMIC,
    NamePartTag::UNSET,
    NamePartTag::AMBIGUOUS,
    NamePartTag::FAMILY,
    NamePartTag::TRIBAL,
    NamePartTag::NUM,
    NamePartTag::SUFFIX,
    NamePartTag::LEGAL,
    NamePartTag::STOP,
];

impl NamePartTag {
    /// Short stable string key used for downstream serialisation
    /// (logs, index fields). Matches the variant name.
    pub fn value(&self) -> &'static str {
        match self {
            NamePartTag::UNSET => "UNSET",
            NamePartTag::AMBIGUOUS => "AMBIGUOUS",
            NamePartTag::TITLE => "TITLE",
            NamePartTag::GIVEN => "GIVEN",
            NamePartTag::MIDDLE => "MIDDLE",
            NamePartTag::FAMILY => "FAMILY",
            NamePartTag::TRIBAL => "TRIBAL",
            NamePartTag::PATRONYMIC => "PATRONYMIC",
            NamePartTag::MATRONYMIC => "MATRONYMIC",
            NamePartTag::HONORIFIC => "HONORIFIC",
            NamePartTag::SUFFIX => "SUFFIX",
            NamePartTag::NICK => "NICK",
            NamePartTag::STOP => "STOP",
            NamePartTag::NUM => "NUM",
            NamePartTag::LEGAL => "LEGAL",
        }
    }

    /// Position in [`NAME_TAGS_ORDER`] — used as the sort key in
    /// [`crate::names::part::NamePart::tag_sort`]. Infallible; every
    /// variant is in the order array.
    ///
    /// STOP collapses onto UNSET's index. Stopword-tagged particles
    /// (Dutch `der`, English `of`, …) carry positional information
    /// for downstream alignment — sorting them to the end would
    /// break token-merge cases like `van der bilt` ↔ `vanderbilt`.
    /// Treating them as positionally neutral keeps them in their
    /// input position relative to surrounding UNSET tokens.
    pub fn order_index(&self) -> usize {
        let key = match self {
            NamePartTag::STOP => &NamePartTag::UNSET,
            other => other,
        };
        NAME_TAGS_ORDER
            .iter()
            .position(|t| t == key)
            .expect("every NamePartTag variant is in NAME_TAGS_ORDER")
    }

    /// Whether two tags are compatible when aligning name parts
    /// across two names.
    ///
    /// Used by the matcher to decide if the part labelled `self` on
    /// one name can plausibly pair with the part labelled `other`
    /// on another. A `GIVEN` part shouldn't pair with a `FAMILY`
    /// part — they carry different structural information. A
    /// tagger-added `GIVEN` *should* pair with an unlabelled
    /// `UNSET` part, though, because the latter hasn't committed to
    /// a role yet.
    ///
    /// Rule:
    /// * A [wildcard][WILDCARDS] on either side matches anything.
    /// * Equal tags always match.
    /// * Tags restricted to one name-side (given vs. family) only
    ///   match other tags on the same side.
    pub fn can_match(&self, other: NamePartTag) -> bool {
        if WILDCARDS.contains(self) || WILDCARDS.contains(&other) {
            return true;
        }
        if *self == other {
            return true;
        }
        if GIVEN_NAME_TAGS.contains(self) && !GIVEN_NAME_TAGS.contains(&other) {
            return false;
        }
        if FAMILY_NAME_TAGS.contains(self) && !FAMILY_NAME_TAGS.contains(&other) {
            return false;
        }
        true
    }
}

#[cfg(feature = "python")]
#[pymethods]
impl NamePartTag {
    #[getter(value)]
    fn py_value(&self) -> &'static str {
        self.value()
    }

    #[pyo3(name = "can_match")]
    fn py_can_match(&self, other: NamePartTag) -> bool {
        self.can_match(other)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn can_match_cases() {
        use NamePartTag::*;
        let cases = [
            // UNSET, AMBIGUOUS and STOP are wildcards.
            (UNSET, GIVEN, true),
            (GIVEN, UNSET, true),
            (AMBIGUOUS, FAMILY, true),
            (STOP, NICK, true),
            (GIVEN, GIVEN, true),
            (FAMILY, FAMILY, true),
            (GIVEN, FAMILY, false),
            (FAMILY, GIVEN, false),
            // PATRONYMIC is in both side sets, so it rejects any tag
            // that sits in only one side.
            (PATRONYMIC, GIVEN, false),
            (PATRONYMIC, MIDDLE, false),
            (PATRONYMIC, FAMILY, false),
            (PATRONYMIC, MATRONYMIC, true),
        ];
        for (a, b, expected) in cases {
            assert_eq!(a.can_match(b), expected, "{a:?} {b:?}");
        }
    }

    #[test]
    fn order_index_ranks_tags() {
        use NamePartTag::*;
        // GIVEN before UNSET before FAMILY, LEGAL last. STOP shares
        // UNSET's rank so particles keep their position in tag_sort
        // (stability itself is covered on the Python side).
        assert!(GIVEN.order_index() < UNSET.order_index());
        assert!(UNSET.order_index() < FAMILY.order_index());
        assert!(FAMILY.order_index() < LEGAL.order_index());
        assert_eq!(STOP.order_index(), UNSET.order_index());
    }
}
