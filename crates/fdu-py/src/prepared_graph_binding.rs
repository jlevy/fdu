//! Coarse Python control operations over one native graph capture.

use std::path::PathBuf;
use std::time::SystemTime;

use fdu_core::graph::{GraphEncoding, GraphExportOptions};
use fdu_core::query::{
    AxisNames, Delivery, Request, RequestSpec, RootsRequest, parse_cache_policy,
};
use fdu_core::structure::{ExtractionLimits, StructureLanguage, StructureRegistry};
use fdu_core::{PreparedCapture, prepare_capture};
use pyo3::exceptions::PyValueError;
use pyo3::prelude::*;
use pyo3::types::PyDict;

use super::{ANALYZE_DEFAULT, PyOneShot, to_py_err, value_error};

#[pyclass(name = "PreparedGraph", module = "fdu._native", frozen)]
struct PyPreparedGraph {
    capture: PreparedCapture,
}

fn graph_encoding(format: &str) -> PyResult<GraphEncoding> {
    match format {
        "json" => Ok(GraphEncoding::Document),
        "jsonl" => Ok(GraphEncoding::JsonLines),
        _ => Err(PyValueError::new_err("graph format must be 'json' or 'jsonl'")),
    }
}

fn parse_languages(names: Vec<String>) -> PyResult<Vec<StructureLanguage>> {
    if names.is_empty() {
        return Err(PyValueError::new_err("languages must not be empty"));
    }
    let mut parsed = Vec::with_capacity(names.len());
    for name in names {
        let lang = StructureLanguage::from_name(&name).ok_or_else(|| {
            let allowed: Vec<&str> = StructureLanguage::ALL.iter().map(|l| l.as_str()).collect();
            PyValueError::new_err(format!(
                "unknown language '{name}'; expected one of: {}",
                allowed.join(", ")
            ))
        })?;
        if !parsed.contains(&lang) {
            parsed.push(lang);
        }
    }
    Ok(parsed)
}

#[pymethods]
impl PyPreparedGraph {
    #[getter]
    fn snapshot(&self) -> String {
        self.capture.snapshot().to_string()
    }

    fn report_handle(&self, py: Python<'_>) -> PyResult<PyOneShot> {
        let report = py.detach(|| self.capture.report()).map_err(to_py_err)?;
        Ok(PyOneShot { report })
    }

    #[pyo3(signature = (destination, *, format = "jsonl"))]
    fn write_metadata(&self, py: Python<'_>, destination: PathBuf, format: &str) -> PyResult<()> {
        let encoding = graph_encoding(format)?;
        py.detach(move || {
            self.capture
                .create_metadata_graph_file(encoding, &destination)
                .map_err(|source| fdu_core::Error::Io { path: destination, source })
        })
        .map_err(to_py_err)
    }

    #[pyo3(signature = (
        destination,
        *,
        format = "jsonl",
        include_structure = true,
        languages = None,
        max_file_bytes = None,
        max_entities_per_file = None,
        max_relations_per_file = None,
        max_total_files = None,
        max_total_entities = None,
        max_total_relations = None,
    ))]
    #[allow(clippy::too_many_arguments)]
    fn write_graph<'py>(
        &self,
        py: Python<'py>,
        destination: PathBuf,
        format: &str,
        include_structure: bool,
        languages: Option<Vec<String>>,
        max_file_bytes: Option<usize>,
        max_entities_per_file: Option<usize>,
        max_relations_per_file: Option<usize>,
        max_total_files: Option<usize>,
        max_total_entities: Option<usize>,
        max_total_relations: Option<usize>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let encoding = graph_encoding(format)?;
        let has_limits = max_file_bytes.is_some()
            || max_entities_per_file.is_some()
            || max_relations_per_file.is_some()
            || max_total_files.is_some()
            || max_total_entities.is_some()
            || max_total_relations.is_some();
        if !include_structure && (languages.is_some() || has_limits) {
            return Err(PyValueError::new_err(
                "languages and limits cannot be set when include_structure=False",
            ));
        }
        let mut options = if include_structure {
            let supported = StructureRegistry::builtin().supported_languages();
            if supported.is_empty() {
                return Err(PyValueError::new_err(
                    "include_structure=True requires fdu built with the 'structure' build feature; \
                     pass include_structure=False for metadata only",
                ));
            }
            let mut opts = GraphExportOptions::structure();
            if let Some(langs) = languages {
                let requested = parse_languages(langs)?;
                for lang in &requested {
                    if !supported.contains(lang) {
                        let available: Vec<&str> = supported.iter().map(|l| l.as_str()).collect();
                        return Err(PyValueError::new_err(format!(
                            "language '{lang}' is not supported by this build; available: {}",
                            available.join(", ")
                        )));
                    }
                }
                opts = opts.with_languages(requested);
            }
            opts
        } else {
            GraphExportOptions::metadata()
        };
        let mut limits = ExtractionLimits::default();
        if let Some(v) = max_file_bytes {
            limits = limits.with_max_file_bytes(v);
        }
        if max_entities_per_file.is_some() || max_relations_per_file.is_some() {
            limits = limits.with_per_file_limits(
                max_entities_per_file.unwrap_or(limits.max_entities_per_file),
                max_relations_per_file.unwrap_or(limits.max_relations_per_file),
            );
        }
        if max_total_files.is_some()
            || max_total_entities.is_some()
            || max_total_relations.is_some()
        {
            limits = limits.with_total_limits(
                max_total_files.unwrap_or(limits.max_total_files),
                max_total_entities.unwrap_or(limits.max_total_entities),
                max_total_relations.unwrap_or(limits.max_total_relations),
            );
        }
        options = options.with_limits(limits);

        let report = py
            .detach(move || {
                self.capture
                    .create_graph_file(&options, encoding, &destination)
                    .map_err(|source| fdu_core::Error::Io { path: destination, source })
            })
            .map_err(to_py_err)?;
        let result = PyDict::new(py);
        result.set_item("snapshot", self.capture.snapshot().to_string())?;
        result.set_item("complete", report.status.is_complete())?;
        result.set_item("admitted_files", report.coverage.admitted_files)?;
        result.set_item("inapplicable_files", report.coverage.inapplicable_files)?;
        result.set_item("unsupported_files", report.coverage.unsupported_files)?;
        result.set_item("capped_files", report.coverage.capped_files)?;
        result.set_item("parse_error_files", report.coverage.parse_error_files)?;
        result.set_item("io_error_files", report.coverage.io_error_files)?;
        result.set_item("entities", report.coverage.entities)?;
        result.set_item("relations", report.coverage.relations)?;
        Ok(result)
    }
}

#[pyfunction]
#[pyo3(signature = (
    roots,
    *,
    cache = "auto",
    stale_ok = false,
    cache_dir = None,
    max_depth = None,
    one_filesystem = false,
    read_controls = Request::DEFAULTS.read_controls,
    control_budget = None,
    control_line_limit = None,
    analyze = ANALYZE_DEFAULT,
    analysis_workers = 0,
))]
#[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)]
fn prepare_graph(
    py: Python<'_>,
    roots: Vec<PathBuf>,
    cache: &str,
    stale_ok: bool,
    cache_dir: Option<PathBuf>,
    max_depth: Option<usize>,
    one_filesystem: bool,
    read_controls: bool,
    control_budget: Option<&str>,
    control_line_limit: Option<&str>,
    analyze: &str,
    analysis_workers: usize,
) -> PyResult<PyPreparedGraph> {
    let scan_depth = max_depth.map(|depth| depth.to_string());
    let first = roots.first().map_or_else(|| std::path::Path::new(""), PathBuf::as_path);
    let mut spec = RequestSpec::new(first);
    spec.scan_depth = scan_depth.as_deref();
    spec.one_filesystem = one_filesystem;
    spec.read_controls = Some(read_controls);
    spec.control_budget = control_budget;
    spec.control_line_limit = control_line_limit;
    spec.analyze = Some(analyze);
    spec.read.views = Some("files");
    spec.read.limit = Some("all");
    let request = Request::build(&spec, SystemTime::now(), &AxisNames::FIELDS)
        .and_then(|request| {
            request.validate()?;
            Ok(request)
        })
        .map_err(|error| value_error(&error))?;
    let cache =
        parse_cache_policy(cache, AxisNames::FIELDS.cache).map_err(|error| value_error(&error))?;
    py.detach(move || {
        let mut delivery = Delivery::new(cache, None);
        delivery.cache_dir = fdu_core::default_cache_dir(cache_dir.as_deref())?;
        delivery.stale_ok = stale_ok;
        delivery.workers.analysis = analysis_workers;
        let request = RootsRequest::resolve(&roots, request, &delivery)?;
        let mut capture = prepare_capture(&request, &delivery)?;
        capture.take_pending_save().join()?;
        Ok(PyPreparedGraph { capture })
    })
    .map_err(to_py_err)
}

pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<PyPreparedGraph>()?;
    module.add_function(wrap_pyfunction!(prepare_graph, module)?)
}
