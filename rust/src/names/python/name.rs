//! The [`Name`] pyclass — the entry point to the rigour names
//! object graph. A `Name` wraps the original input string alongside
//! a tokenised list of `NamePart`s and any `Span`s the tagger
//! has attached.

use crate::names::Name;
use crate::names::name::{NameView, matching_indices, merge_tag, phrase_ranges, survivors};
use std::hash::{DefaultHasher, Hash, Hasher};

use pyo3::prelude::*;
use pyo3::types::{PyList, PyString, PyTuple};

use super::part::{PyNamePart, PySpan};
use crate::names::symbol::{Symbol, SymbolCategory};
use crate::names::tag::{NamePartTag, NameTypeTag};
use crate::text::normalize::casefold;
use crate::text::tokenize::tokenize_name;

/// A personal, organisational, or object name.
///
/// Equality and hashing are over `form`. A `Name`'s `tag` can change
/// and `spans` grows without affecting either.
#[pyclass(name = "Name", module = "rigour._core")]
pub struct PyName {
    /// Input string, verbatim.
    #[pyo3(get)]
    pub original: Py<PyString>,
    /// Normalised form. Defaults to `casefold(original)` if not
    /// supplied at construction.
    #[pyo3(get)]
    pub form: Py<PyString>,
    /// What kind of thing the name describes. Mutable —
    /// analysis may upgrade `ENT` → `ORG` after tagging.
    #[pyo3(get, set)]
    pub tag: NameTypeTag,
    /// Tokens of `form`, one `NamePart` per token. Exposed as a
    /// tuple so it's hashable — downstream code keys on
    /// `(span.parts, span.symbol.category)` etc.
    #[pyo3(get)]
    pub parts: Py<PyTuple>,
    /// Tagger output — grows over the name's lifetime via
    /// `apply_phrase` / `apply_part`.
    #[pyo3(get)]
    pub spans: Py<PyList>,
    /// Space-joined `part.comparable` across the parts. Precomputed.
    #[pyo3(get)]
    pub comparable: Py<PyString>,
    /// Space-joined `part.form` across the parts. Precomputed.
    #[pyo3(get)]
    pub norm_form: Py<PyString>,
    form_str: String,
    norm_form_str: String,
    hash: isize,
}

#[pymethods]
impl PyName {
    /// Construct a `Name`.
    ///
    /// `original` is the raw input string; `form` is an optional
    /// pre-normalised variant (defaults to `casefold(original)`).
    /// `tag` sets the name-type classification. `phonetics=false`
    /// skips metaphone computation on each tokenised part.
    ///
    /// `form` is tokenised into one `NamePart` per token;
    /// `comparable` and `norm_form` are computed eagerly from those
    /// parts and cached. `spans` starts empty and grows via
    /// `apply_phrase` / `apply_part`.
    #[new]
    #[pyo3(signature = (original, form = None, tag = NameTypeTag::UNK, phonetics = true))]
    pub fn new(
        py: Python<'_>,
        original: &str,
        form: Option<&str>,
        tag: NameTypeTag,
        phonetics: bool,
    ) -> PyResult<Self> {
        Self::from_native(py, Name::new(original, form, tag, phonetics))
    }

    /// Tag the parts that spell out `text` with the given tag.
    ///
    /// Used when external metadata tells the caller the structural
    /// role of a subset of the name's tokens. For example, an FTM
    /// `firstName` property of "Jean Claude" on a name "Jean Claude
    /// Juncker" marks both the `jean` and `claude` parts as
    /// `GIVEN`; a `lastName` of "Juncker" then marks the remaining
    /// part as `FAMILY`.
    ///
    /// Matches the tokens of `text` in order but may skip parts in
    /// between: on "Karl-Theodor Maria Nikolaus zu Guttenberg", the
    /// text "Karl-Theodor Nikolaus" tags both parts and leaves
    /// "Maria" alone. On a hit, each matched part's tag is set to
    /// `tag`; parts that
    /// already carry a tag that conflicts under
    /// [`NamePartTag::can_match`] demote to `AMBIGUOUS` instead.
    /// Stops after `max_matches` successful matches.
    #[pyo3(signature = (text, tag, max_matches = 1))]
    pub fn tag_text(
        &self,
        py: Python<'_>,
        text: &str,
        tag: NamePartTag,
        max_matches: u32,
    ) -> PyResult<()> {
        let tokens = tokenize_name(&casefold(text), 1);
        let parts = self.bound_parts(py)?;
        for i in matching_indices(&parts, &tokens, max_matches, |p, token| {
            p.borrow().form_str() == token
        }) {
            let mut part = parts[i].try_borrow_mut()?;
            part.tag = merge_tag(part.tag, tag);
        }
        Ok(())
    }

    /// Record that `phrase` in this name carries `symbol`.
    ///
    /// The tagger's output path: when the AC automaton reports a
    /// recognised phrase (e.g. "limited liability company" →
    /// `ORG_CLASS:LLP`), the match is attached as a `Span` so
    /// downstream matching and inference can see which tokens the
    /// symbol covers. Every non-overlapping occurrence of `phrase`
    /// as a run of adjacent parts gets its own `Span`.
    ///
    /// Idempotent on `(phrase, symbol)`: if any existing `Span` on
    /// this name already carries the same symbol over the same
    /// joined-form sequence, the call is a no-op. This keeps the
    /// invariant "no duplicate `(phrase, symbol)` Spans" intact even
    /// when more than one tagger fires on the same Name (e.g. the
    /// org and person taggers both running on an `ENT` input).
    pub fn apply_phrase(&self, py: Python<'_>, phrase: &str, symbol: Py<Symbol>) -> PyResult<()> {
        if span_already_applied(py, &self.spans, &symbol, phrase)? {
            return Ok(());
        }
        let parts = self.bound_parts(py)?;
        for range in phrase_ranges(&parts, phrase, |p, token| p.borrow().form_str() == token) {
            let covered = parts[range].iter().map(|p| p.clone().unbind()).collect();
            let span = PySpan::new(py, covered, symbol.clone_ref(py))?;
            self.spans.bind(py).append(Py::new(py, span)?)?;
        }
        Ok(())
    }

    /// Record that a single `NamePart` carries `symbol`.
    ///
    /// The single-part variant of `Name.apply_phrase`. Used for
    /// symbols that inherently apply to one token: `INITIAL` on a
    /// single-character latin part, `NUMERIC` inferred from a part
    /// like "123456789" that the ordinal tagger didn't cover.
    ///
    /// Idempotent on `(part, symbol)`, keyed on part identity — a
    /// repeat tagger run over the same part is a no-op, but two
    /// same-form parts ("A A Milne") each get their own span.
    pub fn apply_part(
        &self,
        py: Python<'_>,
        part: Py<PyNamePart>,
        symbol: Py<Symbol>,
    ) -> PyResult<()> {
        if part_span_already_applied(py, &self.spans, &symbol, &part)? {
            return Ok(());
        }
        let span = PySpan::new(py, vec![part], symbol)?;
        let span_py = Py::new(py, span)?;
        self.spans.bind(py).append(span_py)?;
        Ok(())
    }

    /// Aggregate view of every symbol the tagger has attached to
    /// this name. Useful when you want the symbol set regardless of
    /// which parts carry them (e.g. indexing the name's semantic
    /// annotations into a flat field).
    #[getter]
    fn symbols(&self, py: Python<'_>) -> PyResult<Py<pyo3::types::PySet>> {
        let out = pyo3::types::PySet::empty(py)?;
        let spans_bound = self.spans.bind(py);
        for item in spans_bound.iter() {
            let span = item.cast::<PySpan>()?.borrow();
            out.add(span.symbol.clone_ref(py))?;
        }
        Ok(out.unbind())
    }

    /// `True` iff this name structurally contains `other`.
    ///
    /// Used by matcher pipelines to detect when one name's evidence
    /// is a subset of another's — e.g. "John Smith" is contained in
    /// "John K Smith", and the longer form supersedes the shorter
    /// when consolidating candidate names before scoring
    /// (see `Name.consolidate_names`). Also backs middle-initial
    /// matching: "John Smith" contains "J. Smith" when the `J`
    /// carries an `INITIAL` symbol that `self` also has.
    ///
    /// Rule: for PER names, every part of `other` must have a
    /// (not-necessarily-adjacent) comparable-equal counterpart in
    /// `self`. For non-PER names, or when the PER rule doesn't find
    /// a full subset, falls back to substring containment of
    /// `norm_form`. Returns `False` when `self.tag == UNK` or when
    /// the two names are equal.
    pub fn contains(&self, py: Python<'_>, other: PyRef<'_, PyName>) -> PyResult<bool> {
        Ok(self.view(py)?.contains(&other.view(py)?))
    }

    fn __eq__(&self, other: &Bound<'_, PyAny>) -> bool {
        match other.extract::<PyRef<'_, PyName>>() {
            Ok(n) => n.form_str == self.form_str,
            Err(_) => false,
        }
    }

    fn __hash__(&self) -> isize {
        self.hash
    }

    fn __str__(&self, py: Python<'_>) -> PyResult<String> {
        self.original.bind(py).extract()
    }

    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        let original: String = self.original.bind(py).extract()?;
        Ok(format!(
            "<Name('{}', '{}', '{}')>",
            original,
            self.form_str,
            self.tag.value(),
        ))
    }

    /// Drop short names that are contained in longer names.
    ///
    /// Useful when building a matcher to prevent a scenario where a
    /// short version of a name ("John Smith") is matched against a
    /// query "John K Smith" — where the longer candidate version
    /// would have correctly disqualified the match
    /// ("John K Smith" != "John R Smith"). Keeping only the longer
    /// form forces the matcher to reckon with the full evidence.
    ///
    /// Containment uses `Name.contains`; see there for the
    /// PER-aware subset rule. Accepts any Python iterable of `Name`;
    /// returns a new set.
    #[classmethod]
    fn consolidate_names(
        _cls: &Bound<'_, pyo3::types::PyType>,
        py: Python<'_>,
        names: &Bound<'_, PyAny>,
    ) -> PyResult<Py<pyo3::types::PySet>> {
        let iter = names.try_iter()?;
        let mut collected: Vec<Py<PyName>> = Vec::new();
        for item in iter {
            let n: Py<PyName> = item?.extract()?;
            collected.push(n);
        }
        let refs = collected
            .iter()
            .map(|n| n.bind(py).try_borrow())
            .collect::<Result<Vec<_>, _>>()?;
        let views = refs
            .iter()
            .map(|n| n.view(py))
            .collect::<PyResult<Vec<_>>>()?;
        let out = pyo3::types::PySet::empty(py)?;
        for (name, keep) in collected.iter().zip(survivors(&views)) {
            if keep {
                out.add(name.bind(py))?;
            }
        }
        Ok(out.unbind())
    }
}

impl PyName {
    pub(super) fn from_native(py: Python<'_>, name: Name) -> PyResult<Self> {
        let mut hasher = DefaultHasher::new();
        name.hash(&mut hasher);
        let parts = name
            .parts
            .into_iter()
            .map(|part| Py::new(py, PyNamePart::from_native(py, part)))
            .collect::<PyResult<Vec<_>>>()?;
        let spans = PyList::empty(py);
        for span in name.spans {
            let covered = span.parts.iter().map(|&i| parts[i].clone_ref(py)).collect();
            let span = PySpan::new(py, covered, Py::new(py, span.symbol)?)?;
            spans.append(Py::new(py, span)?)?;
        }
        Ok(Self {
            original: PyString::new(py, &name.original).unbind(),
            form: PyString::new(py, &name.form).unbind(),
            tag: name.tag,
            parts: PyTuple::new(py, parts)?.unbind(),
            spans: spans.unbind(),
            comparable: PyString::new(py, &name.comparable).unbind(),
            norm_form: PyString::new(py, &name.norm_form).unbind(),
            form_str: name.form,
            norm_form_str: name.norm_form,
            hash: hasher.finish() as isize,
        })
    }

    fn bound_parts<'py>(&self, py: Python<'py>) -> PyResult<Vec<Bound<'py, PyNamePart>>> {
        self.parts
            .bind(py)
            .iter()
            .map(|item| Ok(item.cast_into::<PyNamePart>()?))
            .collect()
    }

    fn view(&self, py: Python<'_>) -> PyResult<NameView<'_>> {
        let mut parts = Vec::with_capacity(self.parts.bind(py).len());
        for item in self.parts.bind(py).iter() {
            let part = item.cast::<PyNamePart>()?.try_borrow()?;
            parts.push(part.comparable_str().to_owned().into());
        }
        let mut initials = Vec::new();
        for item in self.spans.bind(py).iter() {
            let span = item.cast::<PySpan>()?.try_borrow()?;
            let symbol = span.symbol.bind(py).borrow();
            if symbol.category == SymbolCategory::INITIAL {
                let covered = span.parts.bind(py);
                let short = !covered.is_empty()
                    && covered
                        .get_item(0)?
                        .cast::<PyNamePart>()?
                        .try_borrow()?
                        .form_str()
                        .chars()
                        .count()
                        <= 1;
                initials.push((symbol.clone(), short));
            }
        }
        Ok(NameView {
            form: &self.form_str,
            norm_form: &self.norm_form_str,
            tag: self.tag,
            parts,
            initials,
        })
    }
}

/// Has a single-part `Span` carrying `symbol` over exactly `part`
/// already been appended?
///
/// The [`PyName::apply_part`] idempotency guard. Keys on part
/// identity (`index` is unique within a `Name`), not the surface
/// form — two same-form parts each get their own span, while a
/// second tagger run over the same part must not duplicate it.
fn part_span_already_applied(
    py: Python<'_>,
    spans: &Py<PyList>,
    symbol: &Py<Symbol>,
    part: &Py<PyNamePart>,
) -> PyResult<bool> {
    let target_symbol = symbol.bind(py).borrow();
    let part_index = part.bind(py).borrow().index;
    let spans_bound = spans.bind(py);
    for item in spans_bound.iter() {
        let span = item.cast::<PySpan>()?.borrow();
        let existing_symbol = span.symbol.bind(py).borrow();
        if *existing_symbol != *target_symbol {
            continue;
        }
        let parts_bound = span.parts.bind(py);
        if parts_bound.len() != 1 {
            continue;
        }
        let existing_part = parts_bound.get_item(0)?.cast::<PyNamePart>()?.borrow();
        if existing_part.index == part_index {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Has a `Span` carrying `symbol` over a parts sequence whose
/// `form_str` join equals `phrase` already been appended?
///
/// The `Name.apply_phrase` idempotency guard, keeping the
/// invariant that no two `Span`s on the same `Name` share both a
/// symbol and a parts-form sequence — needed once more than one
/// tagger fires on the same `Name` (e.g. the org and person taggers
/// both running on an `ENT` input). Form-keying is correct here
/// because a single `apply_phrase` call spans every occurrence of
/// the phrase atomically; [`PyName::apply_part`] targets one part and
/// uses the identity-keyed guard above instead.
fn span_already_applied(
    py: Python<'_>,
    spans: &Py<PyList>,
    symbol: &Py<Symbol>,
    phrase: &str,
) -> PyResult<bool> {
    let target_symbol = symbol.bind(py).borrow();
    let spans_bound = spans.bind(py);
    for item in spans_bound.iter() {
        let span = item.cast::<PySpan>()?.borrow();
        let existing_symbol = span.symbol.bind(py).borrow();
        if *existing_symbol != *target_symbol {
            continue;
        }
        let parts_bound = span.parts.bind(py);
        let mut joined = String::new();
        for (idx, part_item) in parts_bound.iter().enumerate() {
            if idx > 0 {
                joined.push(' ');
            }
            let part = part_item.cast::<PyNamePart>()?.borrow();
            joined.push_str(part.form_str());
        }
        if joined == phrase {
            return Ok(true);
        }
    }
    Ok(false)
}
