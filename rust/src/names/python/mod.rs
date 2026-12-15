//! CPython representations of the native name types.
mod analyze;
mod name;
mod part;

pub use analyze::py_analyze_names;
pub use name::Name as PyName;
pub use part::{NamePart as PyNamePart, Span as PySpan, tag_sort_parts};
