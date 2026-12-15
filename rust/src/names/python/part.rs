//! Python tokens and spans, including standalone parts supplied by callers.
use crate::names::{NamePart, NamePartTag};
use pyo3::prelude::*;
use pyo3::types::PyString;
use std::hash::{DefaultHasher, Hash, Hasher};

/// A single tagged component of a [`super::PyName`].
///
/// Equality and hashing are over `(index, form)` — the immutable
/// identity of the part. `tag` can be re-written after construction
/// without invalidating either.
#[pyclass(name = "NamePart", module = "rigour._core")]
pub struct PyNamePart {
    /// Token text, as tokenised from the parent name's form.
    #[pyo3(get)]
    pub form: Py<PyString>,
    /// Position of this part within the parent name's `parts` list.
    #[pyo3(get)]
    pub index: u32,
    /// Structural role of this part. Set by the tagging pipeline;
    /// `UNSET` at construction.
    #[pyo3(get, set)]
    pub tag: NamePartTag,
    /// `True` if `form` is in an admitted-script set (Latin,
    /// Cyrillic, Greek, Armenian, Georgian, Hangul) and thus can
    /// be meaningfully ASCII-ified.
    #[pyo3(get)]
    pub latinize: bool,
    /// `True` if `form` is entirely numeric characters.
    #[pyo3(get)]
    pub numeric: bool,
    /// ASCII-ified form of `form` for admitted-script parts;
    /// `None` when the part is outside the admitted scripts or
    /// reduces to empty after stripping non-alphanumerics.
    #[pyo3(get)]
    pub ascii: Option<Py<PyString>>,
    /// Parsed integer value for numeric parts, or `None` when the
    /// part isn't numeric or doesn't fit an `i64`.
    #[pyo3(get)]
    pub integer: Option<i64>,
    /// Best-effort matchable form: integer string for numerics,
    /// `form` for non-latinize parts, `ascii` otherwise.
    #[pyo3(get)]
    pub comparable: Py<PyString>,
    /// Metaphone phonetic key, or `None` when phonetics were
    /// disabled at construction or the part doesn't qualify
    /// (non-latinize, numeric, or shorter than three characters).
    #[pyo3(get)]
    pub metaphone: Option<Py<PyString>>,
    form_str: String,
    comparable_str: String,
    hash: isize,
}

#[pymethods]
impl PyNamePart {
    /// Construct a `NamePart`.
    ///
    /// `form` is the raw token text; callers feed casefolded input.
    /// `index` is the part's position in the parent name's `parts`
    /// list. `tag` is the initial structural tag (usually left as
    /// `UNSET` and filled in later). `phonetics=false` skips the
    /// metaphone computation — leaves the field as `None`.
    ///
    /// `ascii`, `comparable`, `integer`, and `metaphone` are
    /// computed eagerly from `form` and cached.
    #[new]
    #[pyo3(signature = (form, index, tag = NamePartTag::UNSET, phonetics = true))]
    pub fn new(py: Python<'_>, form: &str, index: u32, tag: NamePartTag, phonetics: bool) -> Self {
        Self::from_native(py, NamePart::new(form, index, tag, phonetics))
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        match other.extract::<PyRef<'_, PyNamePart>>() {
            Ok(n) => n.index == self.index && n.form_str == self.form_str,
            Err(_) => false,
        }
    }

    fn __hash__(&self) -> isize {
        self.hash
    }

    fn __repr__(&self) -> String {
        format!(
            "<NamePart('{}', {}, '{}')>",
            self.form_str,
            self.index,
            self.tag.value(),
        )
    }

    /// Sort name parts into canonical display order.
    ///
    /// Used when rendering a name back out for humans: honorifics
    /// come first, then given names, middle, family, suffixes,
    /// legal forms, and stopwords — independent of the input word
    /// order. A tokeniser might hand the parts over as "Guttenberg
    /// zu Karl-Theodor" (order from the source data); `tag_sort`
    /// restores "Karl-Theodor zu Guttenberg" shape once the parts
    /// have been tagged. Sort is stable across parts with the same
    /// tag; see [`crate::names::tag::NAME_TAGS_ORDER`] for the full
    /// ordering.
    #[classmethod]
    fn tag_sort(
        _cls: &Bound<'_, pyo3::types::PyType>,
        py: Python<'_>,
        parts: Vec<Py<PyNamePart>>,
    ) -> Vec<Py<PyNamePart>> {
        tag_sort_parts(py, parts)
    }
}

/// Rust-callable version of `NamePart.tag_sort`. Shared by the
/// classmethod and by [`crate::names::ordering`]'s fallback path.
///
/// **Stable**: parts with the same tag-order key preserve their
/// input order. Note that STOP collapses onto UNSET's order key
/// (see [`NamePartTag::order_index`]) — particles like Dutch
/// `der` carry positional information that downstream alignment
/// depends on, so they sort with their neighbours rather than
/// being herded to the end of the sequence.
///
/// Relied on by the alignment fallback path, which depends on the
/// output being deterministic for a given input sequence.
pub fn tag_sort_parts(py: Python<'_>, parts: Vec<Py<PyNamePart>>) -> Vec<Py<PyNamePart>> {
    let mut indexed: Vec<(usize, Py<PyNamePart>)> = parts
        .into_iter()
        .map(|p| {
            let pos = p.bind(py).borrow().tag.order_index();
            (pos, p)
        })
        .collect();
    indexed.sort_by_key(|(pos, _)| *pos);
    indexed.into_iter().map(|(_, p)| p).collect()
}

impl PyNamePart {
    /// Rust-only accessor for the token text. Cheaper than
    /// `self.form.bind(py).extract::<String>()` when you already hold
    /// a `&NamePart`.
    pub fn form_str(&self) -> &str {
        &self.form_str
    }

    /// Rust-only accessor for the cached comparable form. Hot-path
    /// win when the analyze / contains pipelines walk parts and
    /// read `.comparable` per part — avoids a per-iteration
    /// `PyString` extract.
    pub fn comparable_str(&self) -> &str {
        &self.comparable_str
    }

    /// Rust-only accessor for the cached hash. Used for part-identity
    /// tracking in alignments.
    pub fn hash_isize(&self) -> isize {
        self.hash
    }

    pub(super) fn from_native(py: Python<'_>, part: NamePart) -> Self {
        let mut hasher = DefaultHasher::new();
        part.hash(&mut hasher);
        let hash = hasher.finish() as isize;
        Self {
            form: PyString::new(py, &part.form).unbind(),
            index: part.index,
            tag: part.tag,
            latinize: part.latinize,
            numeric: part.numeric,
            ascii: part.ascii.map(|s| PyString::new(py, &s).unbind()),
            integer: part.integer,
            comparable: PyString::new(py, &part.comparable).unbind(),
            metaphone: part.metaphone.map(|s| PyString::new(py, &s).unbind()),
            form_str: part.form,
            comparable_str: part.comparable,
            hash,
        }
    }
}

/// A contiguous group of [`NamePart`]s annotated with a
/// [`crate::names::symbol::Symbol`] — the tagger's output unit.
#[pyclass(name = "Span", module = "rigour._core")]
pub struct PySpan {
    /// The [`NamePart`]s covered by this span. Same `Py<NamePart>`
    /// references that live in the parent [`super::PyName`]'s
    /// `.parts`, so `span.parts[0] is name.parts[i]` is `True` from
    /// Python. Exposed as a tuple — hashable, so downstream code can
    /// key on `(span.parts, span.symbol.category)` when deduplicating
    /// pairings.
    #[pyo3(get)]
    pub parts: Py<pyo3::types::PyTuple>,
    /// The symbol this span carries.
    #[pyo3(get)]
    pub symbol: Py<crate::names::symbol::Symbol>,
    /// Space-joined `part.comparable` over the covered parts, for
    /// use in matcher-side substring checks.
    #[pyo3(get)]
    pub comparable: Py<PyString>,
    hash: isize,
}

#[pymethods]
impl PySpan {
    #[new]
    pub fn new(
        py: Python<'_>,
        parts: Vec<Py<PyNamePart>>,
        symbol: Py<crate::names::symbol::Symbol>,
    ) -> PyResult<Self> {
        let mut comparable = String::new();
        let mut hasher = DefaultHasher::new();
        for (i, part) in parts.iter().enumerate() {
            let part = part.bind(py).try_borrow()?;
            if i > 0 {
                comparable.push(' ');
            }
            comparable.push_str(part.comparable_str());
            part.hash.hash(&mut hasher);
        }
        symbol.bind(py).borrow().hash(&mut hasher);
        let hash = hasher.finish() as isize;
        let comparable_py = PyString::new(py, &comparable).unbind();
        let parts_list = pyo3::types::PyTuple::new(py, parts)?.unbind();

        Ok(Self {
            parts: parts_list,
            symbol,
            comparable: comparable_py,
            hash,
        })
    }

    fn __hash__(&self) -> isize {
        self.hash
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        match other.extract::<PyRef<'_, PySpan>>() {
            Ok(s) => s.hash == self.hash,
            Err(_) => false,
        }
    }

    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        let parts_repr: String = self.parts.bind(py).repr()?.extract()?;
        let sym_repr: String = self.symbol.bind(py).repr()?.extract()?;
        Ok(format!("<Span({}, {})>", parts_repr, sym_repr))
    }
}
