// Name parsing, tagging, symbol pairing and comparison.

#[cfg(feature = "python")]
pub mod alignment;

#[cfg(feature = "python")]
pub mod compare;
pub mod constants;

#[cfg(feature = "python")]
pub mod ordering;
pub mod org_types;
#[cfg(feature = "python")]
pub mod pairing;

pub mod person_names;
pub mod pick;
pub mod prefix;
pub mod stopwords;
pub mod symbol;
pub mod symbols;
pub mod tag;
pub mod tagger;

#[cfg(feature = "python")]
pub mod python;
