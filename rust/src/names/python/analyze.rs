use super::PyName;
use crate::names::{AnalyzeConfig, NamePartTag, NameTypeTag, analyze_names};
use pyo3::prelude::*;
use pyo3::types::{PyDict, PySet};

/// PyO3 wrapper.
#[pyfunction]
#[pyo3(name = "analyze_names")]
#[pyo3(signature = (type_tag, names, part_tags = None, *, infer_initials = false, symbols = true, phonetics = true, numerics = true, consolidate = true, rewrite = true))]
#[allow(clippy::too_many_arguments)]
pub fn py_analyze_names(
    py: Python<'_>,
    type_tag: NameTypeTag,
    names: Vec<String>,
    part_tags: Option<Bound<'_, PyDict>>,
    infer_initials: bool,
    symbols: bool,
    phonetics: bool,
    numerics: bool,
    consolidate: bool,
    rewrite: bool,
) -> PyResult<Py<PySet>> {
    // Convert by iterating the dict, not by extracting a HashMap:
    // PyDict iteration follows Python's insertion order, which is
    // load-bearing for first-writer-wins tag application.
    let mut tags: Vec<(NamePartTag, Vec<String>)> = Vec::new();
    if let Some(dict) = &part_tags {
        tags.reserve(dict.len());
        for (key, value) in dict.iter() {
            tags.push((key.extract()?, value.extract()?));
        }
    }

    let config = AnalyzeConfig {
        infer_initials,
        symbols,
        phonetics,
        numerics,
        consolidate,
        rewrite,
    };
    let built = py.detach(|| analyze_names(type_tag, &names, &tags, &config));
    let out = PySet::empty(py)?;
    for name in built {
        out.add(Py::new(py, PyName::from_native(py, name)?)?)?;
    }
    Ok(out.unbind())
}
