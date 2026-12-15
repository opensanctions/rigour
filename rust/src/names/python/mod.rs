//! CPython representations of the native name types.
mod analyze;
mod name;
mod part;

pub use analyze::py_analyze_names;
pub use name::PyName;
pub use part::{PyNamePart, PySpan, tag_sort_parts};
