//! Coarse Python control operations over one native graph capture.

use std::path::PathBuf;
use std::time::SystemTime;

use fdu_core::graph::{
    GraphEncoding, PythonAdmissionLimits, PythonCompilerDeclarationWorker, PythonDeclarationWorker,
    PythonSourceProvider,
};
use fdu_core::query::{
    AxisNames, Delivery, Request, RequestSpec, RootsRequest, parse_cache_policy,
};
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
        destination, *, worker, source_bytes, declarations, retained_bytes, retained_files,
        retained_declarations, format = "jsonl", compiler = None
    ))]
    #[allow(clippy::too_many_arguments)]
    fn write_python<'py>(
        &self,
        py: Python<'py>,
        destination: PathBuf,
        worker: PathBuf,
        source_bytes: usize,
        declarations: usize,
        retained_bytes: usize,
        retained_files: usize,
        retained_declarations: usize,
        format: &str,
        compiler: Option<PathBuf>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let encoding = graph_encoding(format)?;
        if !worker.is_absolute() {
            return Err(PyValueError::new_err("worker path must be absolute"));
        }
        if compiler.as_ref().is_some_and(|path| !path.is_absolute()) {
            return Err(PyValueError::new_err("compiler path must be absolute"));
        }
        let limits = PythonAdmissionLimits::new(
            source_bytes,
            declarations,
            retained_bytes,
            retained_files,
            retained_declarations,
        );
        let report = py.detach(move || {
            let mut provider: Box<dyn PythonSourceProvider> =
                if let Some(compiler) = compiler {
                    // Validate the worker path first so failures identify which path failed.
                    let _ = PythonDeclarationWorker::new(&worker).map_err(|source| {
                        to_py_err(fdu_core::Error::Io { path: worker.clone(), source })
                    })?;
                    Box::new(PythonCompilerDeclarationWorker::new(&worker, &compiler).map_err(
                        |source| to_py_err(fdu_core::Error::Io { path: compiler, source }),
                    )?)
                } else {
                    Box::new(PythonDeclarationWorker::new(&worker).map_err(|source| {
                        to_py_err(fdu_core::Error::Io { path: worker, source })
                    })?)
                };
            self.capture
                .create_python_graph_file(provider.as_mut(), limits, encoding, &destination)
                .map_err(|source| to_py_err(fdu_core::Error::Io { path: destination, source }))
        })?;
        let result = PyDict::new(py);
        result.set_item("snapshot", report.snapshot.to_string())?;
        result.set_item("producer", report.producer.analyzer.0)?;
        result.set_item("producer_version", report.producer.version.0)?;
        result.set_item("options_fingerprint", report.producer.options.0)?;
        result.set_item("files", report.files)?;
        result.set_item("prepared", report.prepared)?;
        result.set_item("refused", report.refused)?;
        result.set_item("inapplicable", report.inapplicable)?;
        result.set_item("bytes_read", report.bytes_read)?;
        result.set_item("admitted_bytes", report.admitted_bytes)?;
        result.set_item("declarations", report.declarations)?;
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
