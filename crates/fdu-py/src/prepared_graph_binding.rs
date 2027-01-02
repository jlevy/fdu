//! Coarse Python control operations over one native graph capture.

use std::io::{self, Write};
use std::path::PathBuf;
use std::time::SystemTime;

use fdu_core::graph::{GraphEncoding, GraphExportOptions, GraphExportReport, GraphSchemaVersion};
use fdu_core::query::{
    AxisNames, Delivery, Request, RequestSpec, RootsRequest, parse_cache_policy,
};
use fdu_core::structure::{ExtractionLimits, StructureLanguage, StructureRegistry};
use fdu_core::{PreparedCapture, prepare_capture};
use pyo3::exceptions::{PyAttributeError, PyBlockingIOError, PyOSError, PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyBool, PyBytes, PyDict, PyInt};

use super::{ANALYZE_DEFAULT, PyOneShot, opened_binding, to_py_err, value_error};

/// Upper bound on bytes buffered inside [`PyBinarySink`] before flushing to the borrowed
/// Python binary writable sink (also bounds each individual `PyBytes` chunk passed to
/// `sink.write(...)`).
const PY_SINK_BUFFER_BYTES: usize = 64 * 1024;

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

#[allow(clippy::too_many_arguments)]
fn build_graph_options(
    capture: &PreparedCapture,
    include_structure: bool,
    include_metrics: bool,
    languages: Option<Vec<String>>,
    filter: Option<&Bound<'_, PyDict>>,
    schema: Option<&str>,
    max_file_bytes: Option<usize>,
    max_entities_per_file: Option<usize>,
    max_relations_per_file: Option<usize>,
    max_total_files: Option<usize>,
    max_total_entities: Option<usize>,
    max_total_relations: Option<usize>,
) -> PyResult<GraphExportOptions> {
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
        let mut opts = GraphExportOptions::structure();
        if let Some(langs) = languages {
            opts = opts.with_languages(parse_languages(langs)?);
        }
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
        opts.with_limits(limits)
    } else {
        GraphExportOptions::metadata()
    };
    options = options.with_metrics(include_metrics);
    if let Some(schema_name) = schema {
        let version = GraphSchemaVersion::parse(schema_name).ok_or_else(|| {
            PyValueError::new_err(format!(
                "unknown graph schema {schema_name:?}; expected 'fdu.graph/1' or 'fdu.graph/2'"
            ))
        })?;
        options = options.with_schema_version(version);
    }
    if let Some(filter_dict) = filter {
        let req = capture.request().request();
        let parsed = opened_binding::parse_filter_for_graph(
            filter_dict,
            req.basis.scope.read_controls,
            req.basis.scope.population,
            req.basis.scope.types.clone(),
            req.now,
        )?;
        options = options.with_filter(parsed);
    }
    options
        .validate_for_capture(capture, &StructureRegistry::builtin())
        .map_err(PyValueError::new_err)?;
    Ok(options)
}

fn graph_report_to_dict<'py>(
    py: Python<'py>,
    capture: &PreparedCapture,
    report: &GraphExportReport,
) -> PyResult<Bound<'py, PyDict>> {
    let result = PyDict::new(py);
    result.set_item("snapshot", capture.snapshot().to_string())?;
    result.set_item("schema", report.schema.as_str())?;
    result.set_item("complete", report.status.is_complete())?;
    result.set_item("selected_dirs", report.coverage.selected_dirs)?;
    result.set_item("structural_context_dirs", report.coverage.structural_context_dirs)?;
    result.set_item("selected_files", report.coverage.selected_files)?;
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

/// Bounded-buffer `io::Write` adapter over a borrowed Python binary writable object (`B.3`).
///
/// Rust extraction and formatting run off-GIL (`py.detach`) while `PyBinarySink` remains
/// owned on the GIL-holding stack frame so its `Py<PyAny>` references always drop with the
/// GIL held (`A4`). Writes coalesce up to [`PY_SINK_BUFFER_BYTES`] and acquire the GIL
/// strictly outside any engine lock only to invoke `sink.write(chunk)` (handling short
/// writes and refusing zero writes) and `sink.flush()`. The original Python exception is
/// captured and returned out-of-band past `_call()` after workers have joined (`B7`).
struct PyBinarySink {
    write_fn: Py<PyAny>,
    flush_fn: Option<Py<PyAny>>,
    buf: Vec<u8>,
    py_err: Option<PyErr>,
}

impl PyBinarySink {
    fn from_py(destination: &Bound<'_, PyAny>) -> PyResult<Self> {
        let py = destination.py();
        let io_mod = py.import("io")?;
        let text_io_base = io_mod.getattr("TextIOBase")?;
        if destination.is_instance(&text_io_base)? {
            return Err(PyTypeError::new_err(
                "destination must be a binary writable object, not a text stream",
            ));
        }
        // Only translate `AttributeError` into `TypeError`; real exceptions raised by a
        // `@property` or custom `__getattr__` propagate untouched (`A4`, `B7`).
        let write_fn = match destination.getattr("write") {
            Ok(method) => method,
            Err(err) if err.is_instance_of::<PyAttributeError>(py) => {
                return Err(PyTypeError::new_err(
                    "destination must expose a callable binary write() method",
                ));
            }
            Err(err) => return Err(err),
        };
        if !write_fn.is_callable() {
            return Err(PyTypeError::new_err(
                "destination must expose a callable binary write() method",
            ));
        }
        let flush_fn = match destination.getattr("flush") {
            Ok(method) if method.is_callable() => Some(method.unbind()),
            Ok(_) => None,
            Err(err) if err.is_instance_of::<PyAttributeError>(py) => None,
            Err(err) => return Err(err),
        };
        Ok(Self {
            write_fn: write_fn.unbind(),
            flush_fn,
            buf: Vec::with_capacity(PY_SINK_BUFFER_BYTES.min(8 * 1024)),
            py_err: None,
        })
    }

    fn write_slice_to_py(&mut self, mut data: &[u8]) -> io::Result<()> {
        while !data.is_empty() {
            let chunk_len = data.len().min(PY_SINK_BUFFER_BYTES);
            let slice = &data[..chunk_len];
            let written = Python::attach(|py| -> PyResult<usize> {
                let bytes = PyBytes::new(py, slice);
                let ret = self.write_fn.bind(py).call1((bytes,))?;
                if ret.is_none() {
                    return Err(PyBlockingIOError::new_err(
                        "binary sink write() returned None (non-blocking write made no progress)",
                    ));
                }
                if ret.is_instance_of::<PyBool>() {
                    return Err(PyTypeError::new_err(
                        "binary sink write() must return an int byte count, not bool",
                    ));
                }
                if !ret.is_instance_of::<PyInt>() {
                    return Err(PyTypeError::new_err(
                        "binary sink write() must return an integer number of bytes written",
                    ));
                }
                // `ret` is a genuine Python `int` (not `bool`), so extraction failure means
                // out-of-range integer overflow (negative or larger than `isize::MAX`),
                // which is a `ValueError`, never a `TypeError` (`A4`).
                let count: isize = ret.extract().map_err(|_| {
                    PyValueError::new_err(format!(
                        "binary sink write() returned out-of-range byte count for a {}-byte chunk",
                        slice.len()
                    ))
                })?;
                if count < 0 {
                    return Err(PyValueError::new_err(format!(
                        "binary sink write() returned negative count {count}"
                    )));
                }
                let count = usize::try_from(count).map_err(|_| {
                    PyValueError::new_err(format!(
                        "binary sink write() returned invalid count {count}"
                    ))
                })?;
                if count == 0 {
                    return Err(PyOSError::new_err(
                        "binary sink write() returned 0 bytes for non-empty chunk",
                    ));
                }
                if count > slice.len() {
                    return Err(PyValueError::new_err(format!(
                        "binary sink write() returned {count} bytes for a {}-byte chunk",
                        slice.len()
                    )));
                }
                Ok(count)
            });
            match written {
                Ok(n) => data = &data[n..],
                Err(err) => {
                    self.py_err = Some(err);
                    return Err(io::Error::new(
                        io::ErrorKind::WriteZero,
                        "Python binary sink write() failed",
                    ));
                }
            }
        }
        Ok(())
    }

    fn flush_buffer(&mut self) -> io::Result<()> {
        if self.buf.is_empty() {
            return Ok(());
        }
        let pending = std::mem::take(&mut self.buf);
        let result = self.write_slice_to_py(&pending);
        if result.is_ok() {
            let mut reused = pending;
            reused.clear();
            if reused.capacity() <= PY_SINK_BUFFER_BYTES {
                self.buf = reused;
            }
        }
        result
    }

    fn take_py_err(&mut self) -> Option<PyErr> {
        self.py_err.take()
    }
}

impl Write for PyBinarySink {
    fn write(&mut self, incoming: &[u8]) -> io::Result<usize> {
        if self.py_err.is_some() {
            return Err(io::Error::other("Python binary sink already failed"));
        }
        if incoming.is_empty() {
            return Ok(0);
        }
        if self.buf.len().saturating_add(incoming.len()) <= PY_SINK_BUFFER_BYTES {
            self.buf.extend_from_slice(incoming);
            return Ok(incoming.len());
        }
        self.flush_buffer()?;
        if incoming.len() >= PY_SINK_BUFFER_BYTES {
            self.write_slice_to_py(incoming)?;
        } else {
            self.buf.extend_from_slice(incoming);
        }
        Ok(incoming.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.py_err.is_some() {
            return Err(io::Error::other("Python binary sink already failed"));
        }
        self.flush_buffer()?;
        if let Some(flush_fn) = &self.flush_fn {
            let res = Python::attach(|py| flush_fn.bind(py).call0().map(|_| ()));
            if let Err(err) = res {
                self.py_err = Some(err);
                return Err(io::Error::other("Python binary sink flush() failed"));
            }
        }
        Ok(())
    }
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

    #[pyo3(signature = (destination, *, format = "jsonl"))]
    fn write_metadata_to<'py>(
        &self,
        py: Python<'py>,
        destination: &Bound<'py, PyAny>,
        format: &str,
    ) -> PyResult<Option<Bound<'py, PyAny>>> {
        let encoding = graph_encoding(format)?;
        // Return sink-inspection exceptions out-of-band past `_call()` so exact sink
        // exception types are never rewritten into `fdu` error classes (`B7`).
        let mut sink = match PyBinarySink::from_py(destination) {
            Ok(sink) => sink,
            Err(err) => return Ok(Some(err.into_value(py).into_bound(py).into_any())),
        };
        // Borrow `&mut sink` inside `py.detach` so `sink` and its `Py<PyAny>` fields always
        // drop on this GIL-holding frame (`A4`).
        let result = py.detach(|| self.capture.write_metadata_graph(encoding, &mut sink));
        if let Some(err) = sink.take_py_err() {
            return Ok(Some(err.into_value(py).into_bound(py).into_any()));
        }
        result.map_err(|source| {
            to_py_err(fdu_core::Error::Io { path: PathBuf::from("<sink>"), source })
        })?;
        Ok(None)
    }

    #[pyo3(signature = (
        destination,
        *,
        format = "jsonl",
        include_structure = true,
        include_metrics = false,
        languages = None,
        filter = None,
        schema = None,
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
        include_metrics: bool,
        languages: Option<Vec<String>>,
        filter: Option<&Bound<'_, PyDict>>,
        schema: Option<&str>,
        max_file_bytes: Option<usize>,
        max_entities_per_file: Option<usize>,
        max_relations_per_file: Option<usize>,
        max_total_files: Option<usize>,
        max_total_entities: Option<usize>,
        max_total_relations: Option<usize>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let encoding = graph_encoding(format)?;
        let options = build_graph_options(
            &self.capture,
            include_structure,
            include_metrics,
            languages,
            filter,
            schema,
            max_file_bytes,
            max_entities_per_file,
            max_relations_per_file,
            max_total_files,
            max_total_entities,
            max_total_relations,
        )?;
        let report = py
            .detach(move || {
                self.capture
                    .create_graph_file(&options, encoding, &destination)
                    .map_err(|source| fdu_core::Error::Io { path: destination, source })
            })
            .map_err(to_py_err)?;
        graph_report_to_dict(py, &self.capture, &report)
    }

    #[pyo3(signature = (
        destination,
        *,
        format = "jsonl",
        include_structure = true,
        include_metrics = false,
        languages = None,
        filter = None,
        schema = None,
        max_file_bytes = None,
        max_entities_per_file = None,
        max_relations_per_file = None,
        max_total_files = None,
        max_total_entities = None,
        max_total_relations = None,
    ))]
    #[allow(clippy::too_many_arguments, clippy::type_complexity)]
    fn write_graph_to<'py>(
        &self,
        py: Python<'py>,
        destination: &Bound<'py, PyAny>,
        format: &str,
        include_structure: bool,
        include_metrics: bool,
        languages: Option<Vec<String>>,
        filter: Option<&Bound<'_, PyDict>>,
        schema: Option<&str>,
        max_file_bytes: Option<usize>,
        max_entities_per_file: Option<usize>,
        max_relations_per_file: Option<usize>,
        max_total_files: Option<usize>,
        max_total_entities: Option<usize>,
        max_total_relations: Option<usize>,
    ) -> PyResult<(Option<Bound<'py, PyDict>>, Option<Bound<'py, PyAny>>)> {
        let encoding = graph_encoding(format)?;
        let options = build_graph_options(
            &self.capture,
            include_structure,
            include_metrics,
            languages,
            filter,
            schema,
            max_file_bytes,
            max_entities_per_file,
            max_relations_per_file,
            max_total_files,
            max_total_entities,
            max_total_relations,
        )?;
        // Inspect destination AFTER validating encoding and graph options so invalid graph
        // arguments still raise `InvalidArgumentError`, while sink-inspection exceptions
        // propagate out-of-band unmodified (`B7`).
        let mut sink = match PyBinarySink::from_py(destination) {
            Ok(sink) => sink,
            Err(err) => return Ok((None, Some(err.into_value(py).into_bound(py).into_any()))),
        };
        // Borrow `&mut sink` inside `py.detach` so `sink` and its `Py<PyAny>` fields always
        // drop on this GIL-holding frame (`A4`).
        let result = py.detach(|| self.capture.write_graph(&options, encoding, &mut sink));
        if let Some(err) = sink.take_py_err() {
            return Ok((None, Some(err.into_value(py).into_bound(py).into_any())));
        }
        let report = result.map_err(|source| {
            to_py_err(fdu_core::Error::Io { path: PathBuf::from("<sink>"), source })
        })?;
        Ok((Some(graph_report_to_dict(py, &self.capture, &report)?), None))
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
    ignored = None,
    filter = None,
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
    ignored: Option<&str>,
    filter: Option<&Bound<'_, PyDict>>,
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
    let request = opened_binding::build_fresh_graph_request(
        Box::new(spec),
        filter,
        ignored,
        SystemTime::now(),
    )?;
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
