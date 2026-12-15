// Name parsing, tagging, symbol pairing and comparison.

#[cfg(feature = "python")]
pub mod alignment;
pub mod analyze;
#[cfg(feature = "python")]
pub mod compare;
pub mod constants;
pub mod name;
#[cfg(feature = "python")]
pub mod ordering;
pub mod org_types;
#[cfg(feature = "python")]
pub mod pairing;
pub mod part;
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

pub use analyze::{AnalyzeConfig, analyze_names};
pub use name::{Name, consolidate_names};
pub use part::{NamePart, Span};
pub use symbol::{Symbol, SymbolCategory};
pub use tag::{NamePartTag, NameTypeTag};
