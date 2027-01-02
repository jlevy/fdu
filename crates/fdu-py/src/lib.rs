//! Python bindings for fdu.
//!
//! # API shape
//!
//! The Report API returns one selected answer with the native state that request needs.
//! The index API (`Index`) returns after requested preparation; the caller controls
//! refresh. The progressive API (`OpenedIndex`) allows reads during discovery and owns
//! optional background observation. Both keep inventory in Rust and submit coarse native
//! operations rather than require a Python callback per file. Result detail is separate:
//! `Index` can return a small roll-up, and `OpenedIndex` can return a large eager report.
//! Python conversion cost follows the selected result and its representation. Per-file
//! work and engine lifecycle belong in Rust; Python should use coarse control/query calls
//! and request the answers it needs, while complete materialization remains supported.
//!
//! `open()`, `scan()`, the native reconciliation phase of `Index.refresh()`, and the
//! capacity observation of an `Index.report` that names `volumes` release the GIL. One
//! `PyIndex` still owns one ordinary Rust [`fdu_core::Index`]: `refresh()` keeps
//! `PyO3`'s exclusive object borrow for the whole detached reconciliation, so an
//! overlapping call on that same Python object is rejected by `PyO3`'s runtime borrow
//! check rather than becoming an unsynchronized shared-index read. Calls on independent
//! indexes may run concurrently. Python dictionary/list conversion happens after native
//! work returns and therefore runs with the GIL held.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use pyo3::exceptions::{PyOSError, PyRuntimeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyAny, PyBool, PyDict, PyList};

use fdu_core::content::AnalysisSet;
use fdu_core::query::{
    AxisNames, Basis, Delivery, ReadSpec, Report, Request, RequestError, RequestSpec, TreeStatus,
    ViewSpec, WatchDelivery, parse_cache_policy, parse_kind,
};
use fdu_core::watch::WatchConfig;
use fdu_core::watch_session::{ChangeKind, Session};
use fdu_core::{CachePolicy, EntryKind, Freshness, IndexHandle, RollUp};
use std::time::{Duration, SystemTime};

mod opened_binding;
mod prepared_graph_binding;

fn to_py_err(err: fdu_core::Error) -> PyErr {
    match err {
        fdu_core::Error::Io { path, source } => PyOSError::new_err((
            source.raw_os_error(),
            source.to_string(),
            path.as_os_str().to_os_string(),
        )),

        // The caller asked for something the grammar or the scope does not allow. These
        // are argument errors, and `except InvalidArgumentError` should catch exactly
        // them.
        error @ (fdu_core::Error::PathEscapesRoot(_)
        | fdu_core::Error::InvalidPortablePath { .. }
        | fdu_core::Error::UnsupportedScanConfig(_)
        | fdu_core::Error::ScanScopeMismatch { .. }
        | fdu_core::Error::SubtreeOutsideScanScope { .. }
        | fdu_core::Error::InvalidValue { .. }
        | fdu_core::Error::JournalCapacityTooSmall { .. }
        | fdu_core::Error::WatchRootMismatch { .. }) => PyValueError::new_err(error.to_string()),

        // A request no holder of its basis can answer is an argument error too, and it
        // already renders itself in this API's field names.
        fdu_core::Error::InvalidRequest(refusal) => value_error(&refusal),

        // Everything else is the operation failing on its own terms: the cache had no
        // usable snapshot, a lock was poisoned, a watch worker stopped. The arguments were
        // fine, so calling these ValueError told a caller to look in the wrong place -- and
        // it made `--cache only`, now `--stale-ok`, exit 2 as a usage error where the command
        // line exits 1
        // (fdu-4msv).
        operational => PyRuntimeError::new_err(operational.to_string()),
    }
}

fn rollup_dict<'py>(py: Python<'py>, roll: &RollUp) -> PyResult<Bound<'py, PyDict>> {
    let dict = PyDict::new(py);
    dict.set_item("files", roll.files)?;
    dict.set_item("dirs", roll.dirs)?;
    dict.set_item("symlinks", roll.symlinks)?;
    dict.set_item("others", roll.others)?;
    dict.set_item("incomplete_dirs", roll.incomplete_dirs)?;
    dict.set_item("bytes", roll.bytes)?;
    dict.set_item("allocated", roll.allocated)?;
    dict.set_item("newest_mtime_ns", roll.newest_mtime_ns)?;
    dict.set_item("newest_changed_ns", roll.newest_changed_ns)?;

    let by_ext = PyDict::new(py);
    for (ext, tally) in &roll.by_ext {
        let entry = PyDict::new(py);
        entry.set_item("files", tally.files)?;
        entry.set_item("bytes", tally.bytes)?;
        entry.set_item("allocated", tally.allocated)?;
        by_ext.set_item(ext, entry)?;
    }
    dict.set_item("by_extension", by_ext)?;
    Ok(dict)
}

fn entry_kind_label(kind: EntryKind) -> &'static str {
    match kind {
        EntryKind::File => "file",
        EntryKind::Dir => "dir",
        EntryKind::Symlink => "symlink",
        EntryKind::Other => "other",
    }
}

fn freshness_label(freshness: Freshness) -> &'static str {
    match freshness {
        Freshness::Fresh => "fresh",
        Freshness::Reconciling => "reconciling",
        Freshness::Stale => "stale",
        Freshness::Partial => "partial",
    }
}

/// A live index over one directory tree.
#[pyclass(name = "Index", module = "fdu._native")]
pub struct PyIndex {
    inner: fdu_core::Index,
    /// Root, scope, and analyzers: what this index holds for its lifetime, and what every
    /// read of it is validated against.
    basis: Basis,
    /// How this index was delivered: the cache policy it was opened under, which decides
    /// whether it may be watched, and the worker count a later `refresh` re-runs its
    /// analyzers with.
    delivery: Delivery,
}

#[pymethods]
impl PyIndex {
    /// The absolute root this index covers.
    #[getter]
    fn root(&self) -> OsString {
        self.inner.root_path().as_os_str().to_os_string()
    }

    /// The current logical clock. Pass it to `since()` later to get what changed.
    #[getter]
    fn clock(&self) -> u64 {
        self.inner.clock().0
    }

    /// Whether every path in this index's configured scope is currently trustworthy.
    #[getter]
    fn complete(&self) -> bool {
        self.tree_status().complete
    }

    /// Current trust state: fresh, reconciling, stale, or partial.
    #[getter]
    fn freshness(&self) -> &'static str {
        freshness_label(self.inner.freshness())
    }

    /// Error details from the most recent scan or refresh.
    #[getter]
    fn errors(&self) -> Vec<String> {
        self.tree_status().errors.into_iter().map(|detail| detail.issue.message).collect()
    }

    /// Coverage, currency, origin, and structured non-fatal errors.
    fn status<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        status_dict(py, self)
    }

    /// Number of entries held, including the root.
    fn __len__(&self) -> usize {
        usize::try_from(self.inner.len()).unwrap_or(usize::MAX)
    }

    /// Build one report and hand back the finished value.
    ///
    /// Returns a handle rather than rendered bytes so every renderer a caller reaches for
    /// answers from the same report. Re-projecting the index per format instead would make
    /// one `Report` disagree with itself the moment the index moved: `as_dict` would hold
    /// the values the call was answered with and `render` would quietly return newer ones
    /// (fdu-4gno). The one-shot and the watch already return their report this way; this is
    /// the third and last producer to.
    #[pyo3(signature = (
        *,
        views = None,
        format = None,
        include = None,
        exclude = None,
        min_size = None,
        max_size = None,
        since = None,
        since_ns = None,
        before = None,
        before_ns = None,
        time = None,
        kind = None,
        ignored = None,
        subtree = None,
        subtree_include_self = false,
        path_prefix = None,
        directory_metrics = None,
        ancestor_names = None,
        logical_extensions = None,
        terminal_extensions = None,
        exact_names = None,
        kind_ids = None,
        family_ids = None,
        group_ids = None,
        extension_level = None,
        include_ignored_from = false,
        depth = None,
        limit = None,
        breadth = None,
        type_mix = None,
        min_share = None,
        sort = None,
        reverse = false,
        size = None,
        words_per_page = fdu_core::query::Request::DEFAULTS.words_per_page
    ))]
    #[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)]
    fn report_handle(
        &self,
        py: Python<'_>,
        views: Option<Vec<String>>,
        format: Option<&str>,
        include: Option<Vec<String>>,
        exclude: Option<Vec<String>>,
        min_size: Option<&str>,
        max_size: Option<String>,
        since: Option<&str>,
        since_ns: Option<&Bound<'_, PyAny>>,
        before: Option<&str>,
        before_ns: Option<&Bound<'_, PyAny>>,
        time: Option<&str>,
        kind: Option<Vec<String>>,
        ignored: Option<&str>,
        subtree: Option<&Bound<'_, PyAny>>,
        subtree_include_self: bool,
        path_prefix: Option<String>,
        directory_metrics: Option<String>,
        ancestor_names: Option<Vec<String>>,
        logical_extensions: Option<Vec<String>>,
        terminal_extensions: Option<Vec<String>>,
        exact_names: Option<Vec<String>>,
        kind_ids: Option<Vec<String>>,
        family_ids: Option<Vec<String>>,
        group_ids: Option<Vec<String>>,
        extension_level: Option<String>,
        include_ignored_from: bool,
        depth: Option<&str>,
        limit: Option<&str>,
        breadth: Option<&str>,
        type_mix: Option<&str>,
        min_share: Option<&str>,
        sort: Option<&str>,
        reverse: bool,
        size: Option<&str>,
        words_per_page: u64,
    ) -> PyResult<PyOneShot> {
        let extra = ReadExtraArgs {
            max_size,
            since_ns: extract_optional_i64_ns(since_ns, "since")?,
            before_ns: extract_optional_i64_ns(before_ns, "before")?,
            extension_level,
            include_ignored_from,
            subtree: subtree.map(opened_binding::parse_entry_path).transpose()?,
            subtree_include_self,
            path_prefix,
            directory_metrics,
            ancestor_names: ancestor_names.unwrap_or_default(),
            logical_extensions: logical_extensions.unwrap_or_default(),
            terminal_extensions: terminal_extensions.unwrap_or_default(),
            exact_names: exact_names.unwrap_or_default(),
            kind_ids: kind_ids.unwrap_or_default(),
            family_ids: family_ids.unwrap_or_default(),
            group_ids: group_ids.unwrap_or_default(),
        };
        let report = self.build_report(
            py,
            views,
            format,
            include,
            exclude,
            min_size,
            since,
            before,
            time,
            kind,
            ignored,
            depth,
            limit,
            breadth,
            type_mix,
            min_share,
            sort,
            reverse,
            size,
            words_per_page,
            extra,
        )?;
        Ok(PyOneShot { report })
    }

    /// Watch this tree, yielding batches of changes as they arrive.
    ///
    /// Detection is event-driven, so an idle tree costs nothing; `interval` bounds how
    /// long a single wait blocks before yielding an empty batch.
    #[pyo3(signature = (
        *,
        interval = WatchDelivery::DEFAULT_INTERVAL.as_secs_f64(),
        views = None,
        format = None,
        include = None,
        exclude = None,
        min_size = None,
        max_size = None,
        since = None,
        since_ns = None,
        before = None,
        before_ns = None,
        time = None,
        kind = None,
        ignored = None,
        subtree = None,
        subtree_include_self = false,
        path_prefix = None,
        directory_metrics = None,
        ancestor_names = None,
        logical_extensions = None,
        terminal_extensions = None,
        exact_names = None,
        kind_ids = None,
        family_ids = None,
        group_ids = None,
        extension_level = None,
        include_ignored_from = false,
        depth = None,
        limit = None,
        breadth = None,
        type_mix = None,
        min_share = None,
        sort = None,
        reverse = false,
        size = None,
        words_per_page = fdu_core::query::Request::DEFAULTS.words_per_page
    ))]
    #[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)]
    fn watch(
        &self,
        interval: f64,
        views: Option<Vec<String>>,
        format: Option<&str>,
        include: Option<Vec<String>>,
        exclude: Option<Vec<String>>,
        min_size: Option<&str>,
        max_size: Option<String>,
        since: Option<&str>,
        since_ns: Option<&Bound<'_, PyAny>>,
        before: Option<&str>,
        before_ns: Option<&Bound<'_, PyAny>>,
        time: Option<&str>,
        kind: Option<Vec<String>>,
        ignored: Option<&str>,
        subtree: Option<&Bound<'_, PyAny>>,
        subtree_include_self: bool,
        path_prefix: Option<String>,
        directory_metrics: Option<String>,
        ancestor_names: Option<Vec<String>>,
        logical_extensions: Option<Vec<String>>,
        terminal_extensions: Option<Vec<String>>,
        exact_names: Option<Vec<String>>,
        kind_ids: Option<Vec<String>>,
        family_ids: Option<Vec<String>>,
        group_ids: Option<Vec<String>>,
        extension_level: Option<String>,
        include_ignored_from: bool,
        depth: Option<&str>,
        limit: Option<&str>,
        breadth: Option<&str>,
        type_mix: Option<&str>,
        min_share: Option<&str>,
        sort: Option<&str>,
        reverse: bool,
        size: Option<&str>,
        words_per_page: u64,
    ) -> PyResult<PyWatch> {
        let extra = ReadExtraArgs {
            max_size,
            since_ns: extract_optional_i64_ns(since_ns, "since")?,
            before_ns: extract_optional_i64_ns(before_ns, "before")?,
            extension_level,
            include_ignored_from,
            subtree: subtree.map(opened_binding::parse_entry_path).transpose()?,
            subtree_include_self,
            path_prefix,
            directory_metrics,
            ancestor_names: ancestor_names.unwrap_or_default(),
            logical_extensions: logical_extensions.unwrap_or_default(),
            terminal_extensions: terminal_extensions.unwrap_or_default(),
            exact_names: exact_names.unwrap_or_default(),
            kind_ids: kind_ids.unwrap_or_default(),
            family_ids: family_ids.unwrap_or_default(),
            group_ids: group_ids.unwrap_or_default(),
        };
        // No default view of its own: a watch serves what a report of the same basis serves,
        // which for an index with no analyzers is the tree. Passing `files` here was the
        // last place a request meant one thing at this door and another at the next.
        let request = build_request(
            SystemTime::now(),
            RequestBasis::Held(&self.basis),
            views,
            format,
            include,
            exclude,
            min_size,
            since,
            before,
            time,
            kind,
            ignored,
            depth,
            limit,
            breadth,
            type_mix,
            min_share,
            sort,
            reverse,
            size,
            words_per_page,
            extra,
        )?;

        // Refused here, in this API's own names, rather than as the session's typed error:
        // an index that holds analyzers, or one opened from a snapshot nothing verified,
        // cannot be watched, exactly as `--watch` refuses both.
        let interval = watch_duration(interval)?;
        let delivery =
            Delivery { watch: Some(WatchDelivery { interval }), ..self.delivery.clone() };
        request.validate_delivery(&delivery).map_err(|error| value_error(&error))?;

        // The index is cloned into the session: a watcher owns its own handle, so closing
        // the feed cannot disturb the caller's index.
        let handle = IndexHandle::new(self.inner.clone());
        let session =
            Session::new(handle, request, &delivery, WatchConfig::default()).map_err(to_py_err)?;

        Ok(PyWatch { session: Some(session), timeout: interval })
    }

    /// Roll-up totals for the whole tree.
    fn total<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let value = rollup_dict(py, &self.inner.total())?;
        value.set_item(
            "provenance",
            self.inner
                .provenance(Path::new(""))
                .map(|value| provenance_dict(py, value))
                .transpose()?,
        )?;
        Ok(value)
    }

    /// Roll-up totals for one directory, or `None` if it is absent or not a directory.
    #[pyo3(signature = (path))]
    #[allow(clippy::needless_pass_by_value)]
    fn rollup<'py>(&self, py: Python<'py>, path: PathBuf) -> PyResult<Option<Bound<'py, PyDict>>> {
        match self.inner.rollup(&path) {
            Some(roll) => {
                let value = rollup_dict(py, &roll)?;
                value.set_item(
                    "provenance",
                    self.inner
                        .provenance(&path)
                        .map(|value| provenance_dict(py, value))
                        .transpose()?,
                )?;
                Ok(Some(value))
            }
            None => Ok(None),
        }
    }

    /// Every direct child of a directory, with its roll-up, in one call.
    ///
    /// Returns `None` when the path is absent or is not a directory — distinct from an
    /// empty list, which means a directory with no children.
    #[pyo3(signature = (path = None))]
    fn children<'py>(
        &self,
        py: Python<'py>,
        path: Option<PathBuf>,
    ) -> PyResult<Option<Bound<'py, PyList>>> {
        let path = path.unwrap_or_default();
        let Some(children) = self.inner.children(&path) else {
            return Ok(None);
        };

        let out = PyList::empty(py);
        for (name, id) in children {
            let entry = PyDict::new(py);
            entry.set_item("name", name)?;
            let kind = self.inner.kind_of(id).expect("child handle is live");
            entry.set_item("kind", entry_kind_label(kind))?;
            let child_path = path.join(name);
            let provenance = self.inner.provenance(&child_path).expect("child handle is live");
            entry.set_item("provenance", provenance_dict(py, provenance)?)?;
            if let Some(roll) = self.inner.rollup_of(id) {
                entry.set_item("rollup", rollup_dict(py, &roll)?)?;
            } else {
                let attrs = self.inner.attrs_of(id).expect("child handle is live");
                entry.set_item("bytes", attrs.size)?;
                entry.set_item("allocated", attrs.allocated)?;
                entry.set_item("mtime_ns", attrs.mtime_ns)?;
            }
            out.append(entry)?;
        }
        Ok(Some(out))
    }

    /// Provenance for one retained path, or `None` when it is absent.
    #[pyo3(signature = (path = None))]
    fn provenance<'py>(
        &self,
        py: Python<'py>,
        path: Option<PathBuf>,
    ) -> PyResult<Option<Bound<'py, PyDict>>> {
        let path = path.unwrap_or_default();
        let Some(provenance) = self.inner.provenance(&path) else {
            return Ok(None);
        };
        Ok(Some(provenance_dict(py, provenance)?))
    }

    /// Reconcile the index against the filesystem and return what changed.
    ///
    /// This is the revalidation tier: unchanged entries cost a stat and nothing more,
    /// because an upsert whose complete observed state already matches is a no-op.
    fn refresh<'py>(&mut self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let report = py
            .detach(|| fdu_core::refresh(&mut self.inner, &self.basis, &self.delivery))
            .map_err(to_py_err)?;
        let applied = report.apply;
        let status = self.tree_status();
        let out = PyDict::new(py);
        out.set_item("inserted", applied.inserted)?;
        out.set_item("updated", applied.updated)?;
        out.set_item("removed", applied.removed)?;
        out.set_item("unchanged", applied.unchanged)?;
        out.set_item("stale", applied.stale)?;
        set_tree_status(py, &out, &status)?;
        out.set_item("ignore_rules", ignore_rules_value(py, &self.inner.control_coverage())?)?;
        out.set_item("clock", self.inner.clock().0)?;
        Ok(out)
    }

    /// Changes applied after `clock`.
    ///
    /// `truncated` is the field that matters: when it is true the caller has fallen
    /// further behind than the retained journal and must re-read state instead of
    /// trusting the returned ops. Ignoring it is how an index silently diverges.
    ///
    /// Each upsert carries the entry's change time beside its modification time, as a
    /// watch's records do. The root's own entry, which holds only the device its walk read
    /// it on and which no report counts, is never upserted or removed here, as a watch
    /// never lists it either; an invalidation of the whole tree still is (review I4 on
    /// #209).
    #[pyo3(signature = (clock))]
    fn since<'py>(&self, py: Python<'py>, clock: u64) -> PyResult<Bound<'py, PyDict>> {
        let since = self.inner.since(fdu_core::Clock(clock));
        let ops = PyList::empty(py);
        for commit in &since.commits {
            for change in &commit.changes {
                let item = match change {
                    fdu_core::EffectiveChange::Inserted { path, .. }
                    | fdu_core::EffectiveChange::Updated { path, .. }
                    | fdu_core::EffectiveChange::Removed { path, .. }
                        if path.as_os_str().is_empty() =>
                    {
                        continue;
                    }
                    fdu_core::EffectiveChange::Inserted { path, kind, attrs }
                    | fdu_core::EffectiveChange::Updated { path, kind, current: attrs, .. } => {
                        let item = PyDict::new(py);
                        item.set_item("clock", commit.clock.0)?;
                        item.set_item("path", path.as_os_str())?;
                        item.set_item("op", "upsert")?;
                        item.set_item("kind", entry_kind_label(*kind))?;
                        item.set_item("bytes", attrs.size)?;
                        item.set_item("mtime_ns", attrs.mtime_ns)?;
                        item.set_item("changed_ns", attrs.change_time_ns())?;
                        item
                    }
                    fdu_core::EffectiveChange::Removed { path, .. } => {
                        let item = PyDict::new(py);
                        item.set_item("clock", commit.clock.0)?;
                        item.set_item("path", path.as_os_str())?;
                        item.set_item("op", "remove")?;
                        item
                    }
                    fdu_core::EffectiveChange::Invalidated { path, reason } => {
                        let item = PyDict::new(py);
                        item.set_item("clock", commit.clock.0)?;
                        item.set_item("path", path.as_os_str())?;
                        item.set_item("op", "invalidate_subtree")?;
                        item.set_item("reason", format!("{reason:?}"))?;
                        item
                    }
                    fdu_core::EffectiveChange::ControlUpdated { .. }
                    | fdu_core::EffectiveChange::ControlRefusalUpdated { .. }
                    | fdu_core::EffectiveChange::Reclassified { .. } => continue,
                };
                ops.append(item)?;
            }
        }

        let out = PyDict::new(py);
        out.set_item("truncated", since.truncated)?;
        out.set_item("clock", self.inner.clock().0)?;
        out.set_item("ops", ops)?;
        Ok(out)
    }
}

impl PyIndex {
    fn tree_status(&self) -> TreeStatus {
        let request =
            Request::new(self.basis.clone(), fdu_core::query::Query::default(), SystemTime::now());
        TreeStatus::of(&self.inner, &request)
    }

    #[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)]
    fn build_report(
        &self,
        py: Python<'_>,
        views: Option<Vec<String>>,
        format: Option<&str>,
        include: Option<Vec<String>>,
        exclude: Option<Vec<String>>,
        min_size: Option<&str>,
        since: Option<&str>,
        before: Option<&str>,
        time: Option<&str>,
        kind: Option<Vec<String>>,
        ignored: Option<&str>,
        depth: Option<&str>,
        limit: Option<&str>,
        breadth: Option<&str>,
        type_mix: Option<&str>,
        min_share: Option<&str>,
        sort: Option<&str>,
        reverse: bool,
        size: Option<&str>,
        words_per_page: u64,
        extra: ReadExtraArgs,
    ) -> PyResult<Report> {
        // `now` is the report's own generated_at as well as the clock the time bounds are
        // resolved against, so both come from one reading rather than two.
        let now = SystemTime::now();
        let request = build_request(
            now,
            RequestBasis::Held(&self.basis),
            views,
            format,
            include,
            exclude,
            min_size,
            since,
            before,
            time,
            kind,
            ignored,
            depth,
            limit,
            breadth,
            type_mix,
            min_share,
            sort,
            reverse,
            size,
            words_per_page,
            extra,
        )?;
        // A serving route: capacity is observed here, inside the native call, and passed to
        // the pure reader; `observe_volumes` makes no call for a request without `volumes`.
        // For one that names it, the observation reads the filesystem and waits as long as a
        // filesystem takes to answer, so it runs without the GIL: a mount that answers
        // slowly then delays this call, not every thread. Released, the GIL lets another
        // thread reach this index meanwhile, which PyO3's borrow check refuses
        // (`RuntimeError: Already borrowed`), so only a report that names `volumes` opens
        // that window; every other report holds the GIL throughout, as before.
        let observe = || fdu_core::query::observe_volumes(&[&self.inner], &request);
        let capacity = if request.query.views.contains(&ViewSpec::Volumes) {
            py.detach(observe)
        } else {
            observe()
        };
        fdu_core::query::report(&self.inner, &request, now, capacity.as_ref()).map_err(to_py_err)
    }
}

/// The request model's refusal, in the Python API's words.
///
/// A `ValueError`, like every other refusal of an argument: the caller asked for something
/// the grammar does not allow.
fn value_error(error: &RequestError) -> PyErr {
    PyValueError::new_err(error.message(&AxisNames::FIELDS))
}

fn watch_duration(interval: f64) -> PyResult<Duration> {
    let duration = Duration::try_from_secs_f64(interval).map_err(|_| {
        PyValueError::new_err("interval must be finite, positive, and within the supported range")
    })?;
    if duration.is_zero() || interval < 1e-9 {
        return Err(PyValueError::new_err(
            "interval must be finite, positive, and within the supported range",
        ));
    }
    Ok(duration)
}

/// Largest finite binary64 interval that `Duration` can represent.
///
/// `Duration::MAX.as_secs_f64()` rounds upward to exactly 2^64 seconds, which the
/// fallible constructor correctly refuses. The preceding binary64 value is the public
/// upper bound so Python and the native boundary accept exactly the same domain.
const MAX_WATCH_INTERVAL_SECONDS: f64 = f64::from_bits(0x43ef_ffff_ffff_ffff);

/// The default analyzer set, as the grammar spells it.
///
/// Read from the model the same way the command line does. The empty set is the one
/// analyzer set a `const` can spell, so the assertion is what makes this a reading of
/// the table rather than a guess about it.
const ANALYZE_DEFAULT: &str = AnalysisSet::NONE_LABEL;
const _: () = assert!(
    !Request::DEFAULTS.content.is_enabled(),
    "Python signatures print the default analyzer set; a table that enables one needs a spelling here"
);

/// The basis an `open`, a `scan`, or a one-shot holds, built by the request model.
///
/// Root, scope, and analyzers are the axes a holder is fixed with, and the model parses
/// them from the words the caller wrote: `max_depth` is typed by this API and reaches it
/// through `Display`, as the command line's typed flags do.
#[allow(clippy::too_many_arguments)]
fn build_basis(
    root: &Path,
    max_depth: Option<usize>,
    one_filesystem: bool,
    read_controls: bool,
    control_budget: Option<&str>,
    control_line_limit: Option<&str>,
    analyze: &str,
    ignored: Option<&str>,
) -> PyResult<Basis> {
    let scan_depth = max_depth.map(|depth| depth.to_string());
    let mut spec = RequestSpec::new(root);
    spec.scan_depth = scan_depth.as_deref();
    spec.one_filesystem = one_filesystem;
    spec.read_controls = Some(read_controls);
    spec.control_budget = control_budget;
    spec.control_line_limit = control_line_limit;
    spec.analyze = Some(analyze);
    spec.read.ignored = ignored;
    Basis::build(&spec, &AxisNames::FIELDS).map_err(|error| value_error(&error))
}

fn status_dict<'py>(py: Python<'py>, index: &PyIndex) -> PyResult<Bound<'py, PyDict>> {
    let tree = index.tree_status();
    let status = PyDict::new(py);
    set_tree_status(py, &status, &tree)?;
    status.set_item("ignore_rules", ignore_rules_value(py, &index.inner.control_coverage())?)?;
    Ok(status)
}

fn set_tree_status(
    py: Python<'_>,
    target: &Bound<'_, PyDict>,
    status: &TreeStatus,
) -> PyResult<()> {
    target.set_item("complete", status.complete)?;
    let coverage = PyDict::new(py);
    match status.coverage {
        fdu_core::Coverage::Complete => coverage.set_item("kind", "complete")?,
        fdu_core::Coverage::Partial(reason) => {
            coverage.set_item("kind", "partial")?;
            coverage.set_item("reason", structural_coverage_reason_label(reason))?;
        }
    }
    target.set_item("coverage", coverage)?;
    let errors = PyList::empty(py);
    // An index has one root, so every issue is its own and carries no root position.
    for issue in status.errors.iter().map(|detail| &detail.issue) {
        let item = PyDict::new(py);
        if let Some(path) = &issue.path {
            item.set_item("path", path.as_os_str())?;
        }
        item.set_item("kind", issue.kind.as_str())?;
        item.set_item("message", &issue.message)?;
        if let Some(os_error) = issue.os_error {
            item.set_item("os_error", os_error)?;
        }
        errors.append(item)?;
    }
    target.set_item("errors", errors)?;
    target.set_item("errors_omitted", status.errors_omitted)?;
    Ok(())
}

fn structural_coverage_reason_label(reason: fdu_core::CoverageReason) -> &'static str {
    match reason {
        fdu_core::CoverageReason::Building => "building",
        fdu_core::CoverageReason::Budget => "budget",
        fdu_core::CoverageReason::Cancelled => "cancelled",
        fdu_core::CoverageReason::Inaccessible => "inaccessible",
        fdu_core::CoverageReason::Failed => "failed",
    }
}

/// `None` when no control file was read, else the shape a report's `ignore_rules` carries.
fn ignore_rules_value<'py>(
    py: Python<'py>,
    coverage: &fdu_core::control::ControlCoverage,
) -> PyResult<Bound<'py, PyAny>> {
    match coverage {
        fdu_core::control::ControlCoverage::NotObserved => Ok(py.None().into_bound(py)),
        fdu_core::control::ControlCoverage::Observed(observed) => {
            Ok(opened_binding::control_observation_dict(py, observed)?.into_any())
        }
    }
}

fn value_source_label(source: fdu_core::Source) -> &'static str {
    match source {
        fdu_core::Source::Scanned => "scanned",
        fdu_core::Source::Revalidated => "revalidated",
        fdu_core::Source::JournalScoped => "journal_scoped",
        fdu_core::Source::Cached => "cached",
    }
}

fn coverage_label_value(status: fdu_core::Status) -> &'static str {
    match status {
        fdu_core::Status::Complete => "complete",
        _ => "partial",
    }
}

fn provenance_dict(
    py: Python<'_>,
    provenance: fdu_core::Provenance,
) -> PyResult<Bound<'_, PyDict>> {
    let value = PyDict::new(py);
    value.set_item("source", value_source_label(provenance.source))?;
    value.set_item("observed_at_ns", provenance.observed_at_ns)?;
    value.set_item("status", coverage_label_value(provenance.status))?;
    Ok(value)
}

/// Name a cache tier for Python callers, matching the CLI's machine output.
/// Parse a serialization name.
///
/// The package can render fdu's own output, not only structured values: a caller who wants
/// what the command line prints should not have to shell out to the binary to get it.
fn parse_format(value: &str) -> PyResult<fdu_core::report_format::Format> {
    fdu_core::report_format::Format::parse(value).ok_or_else(|| {
        PyValueError::new_err(format!(
            "invalid format {value:?}: expected one of {}",
            fdu_core::report_format::Format::ALL.join(", ")
        ))
    })
}

/// Parse the `control_budget` and `control_line_limit` tokens with the engine's grammar,
/// each on its own; an absent token keeps that limit's default.
pub(crate) fn parse_control_limits(
    budget: Option<&str>,
    line_limit: Option<&str>,
) -> PyResult<fdu_core::ControlLimits> {
    let defaults = fdu_core::ControlLimits::default();
    Ok(fdu_core::ControlLimits {
        budget: budget.map_or(Ok(defaults.budget), |value| {
            fdu_core::query::parse_control_budget(value).map_err(to_py_err)
        })?,
        line_limit: line_limit.map_or(Ok(defaults.line_limit), |value| {
            fdu_core::query::parse_control_line_limit(value).map_err(to_py_err)
        })?,
    })
}

/// A live change feed over one index.
///
/// Iteration applies verified updates and yields one list of selected changes per batch.
/// A tick with no changes yields an empty list, so the caller can regain control between
/// waits. Native waiting releases the GIL.
// Unsendable because the event queue belongs to the thread that created it: sharing one
// feed across threads would give each an arbitrary half of the stream, and Python is
// better told that at the boundary than left to discover it.
#[pyclass(name = "Watch", module = "fdu._native", unsendable)]
struct PyWatch {
    session: Option<Session>,
    timeout: Duration,
}

#[pymethods]
impl PyWatch {
    /// Snapshot the latest state applied by this query-bound session's iterator.
    ///
    /// Reporting does not consume pending events or update the originating `Index`.
    /// The returned snapshot renders the same answer on repeated calls; its ages, the
    /// tree's and the `ages` bands, use this report call's instant, while query selection
    /// windows remain fixed, so a file crosses a band edge in the answer of the next call.
    fn report(&mut self, py: Python<'_>) -> PyResult<PyOneShot> {
        let session =
            self.session.as_mut().ok_or_else(|| PyRuntimeError::new_err("this watch is closed"))?;
        // A report that names `volumes` observes capacity, which reads the filesystem and can
        // wait on it, so the GIL is released for it as it is for a wait.
        let report = py.detach(move || session.report(SystemTime::now())).map_err(to_py_err)?;
        Ok(PyOneShot { report })
    }

    fn __iter__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
        slf
    }

    /// Wait for the next batch, yielding a possibly empty list of changes.
    fn __next__(&mut self, py: Python<'_>) -> PyResult<Option<Py<PyList>>> {
        let Some(session) = self.session.as_mut() else {
            // A closed feed is exhausted rather than an error, so `for ... in` ends
            // cleanly after close().
            return Ok(None);
        };

        // The GIL is released for the whole wait: this blocks for up to `timeout`, and
        // holding the GIL across it would freeze every other Python thread.
        let batch = py.detach(|| session.next_batch(self.timeout)).map_err(to_py_err)?;
        let saved = py.detach(|| session.persist_due(std::time::Instant::now()));
        if let fdu_core::SaveOutcome::Failed(error) = saved {
            py.import("warnings")?
                .call_method1("warn", (format!("cache persistence failed: {error}"),))?;
        }

        let list = PyList::empty(py);
        if let Some(batch) = batch {
            for change in &batch.changes {
                let dict = PyDict::new(py);
                dict.set_item("path", change.path.as_os_str())?;
                dict.set_item(
                    "op",
                    match change.kind {
                        ChangeKind::Upsert => "upsert",
                        ChangeKind::Remove => "remove",
                        ChangeKind::Invalidate => "invalidate",
                    },
                )?;
                dict.set_item("clock", change.clock)?;
                dict.set_item("kind", change.entry_kind.map(entry_kind_label))?;
                dict.set_item("bytes", change.bytes)?;
                dict.set_item("allocated", change.allocated)?;
                dict.set_item("mtime_ns", change.mtime_ns)?;
                dict.set_item("changed_ns", change.changed_ns)?;
                dict.set_item("ignored", change.ignored)?;
                list.append(dict)?;
            }
        }
        Ok(Some(list.unbind()))
    }

    /// Stop watching and release the backend registration.
    fn close(&mut self) {
        self.session = None;
    }

    fn __enter__(slf: Py<Self>) -> Py<Self> {
        slf
    }

    #[pyo3(signature = (*_args))]
    fn __exit__(&mut self, _args: &Bound<'_, pyo3::types::PyTuple>) -> bool {
        self.close();
        false
    }
}

/// Extract an optional epoch-nanosecond `i64` bound, rejecting `bool` instances and
/// values outside signed 64-bit integer range.
pub(crate) fn extract_optional_i64_ns(
    value: Option<&Bound<'_, PyAny>>,
    name: &str,
) -> PyResult<Option<i64>> {
    let Some(value) = value else {
        return Ok(None);
    };
    if value.is_none() {
        return Ok(None);
    }
    if value.is_instance_of::<PyBool>() {
        return Err(PyValueError::new_err(format!(
            "invalid {name}: bool is not a valid nanosecond timestamp; pass an int, datetime, or str"
        )));
    }
    value.extract::<i64>().map(Some).map_err(|_| {
        PyValueError::new_err(format!(
            "invalid {name}: nanosecond timestamp must fit in signed 64-bit integer range"
        ))
    })
}

/// Additional unified filter and report-shape arguments shared across Python read routes.
#[derive(Default)]
pub(crate) struct ReadExtraArgs {
    pub max_size: Option<String>,
    pub since_ns: Option<i64>,
    pub before_ns: Option<i64>,
    pub extension_level: Option<String>,
    pub include_ignored_from: bool,
    pub subtree: Option<fdu_core::EntryPath>,
    pub subtree_include_self: bool,
    pub path_prefix: Option<String>,
    pub directory_metrics: Option<String>,
    pub ancestor_names: Vec<String>,
    pub logical_extensions: Vec<String>,
    pub terminal_extensions: Vec<String>,
    pub exact_names: Vec<String>,
    pub kind_ids: Vec<String>,
    pub family_ids: Vec<String>,
    pub group_ids: Vec<String>,
}

/// A new scan derives its population from the request; a retained read uses held scope.
enum RequestBasis<'a> {
    Held(&'a Basis),
    /// An opened root's basis (carrying its active type registry, if customized), so a
    /// refusal says that an opened root runs no analyzer and registry IDs validate
    /// against the root's own registry.
    Opened(Option<std::sync::Arc<fdu_core::classify::TypeRegistry>>),
    Fresh(Box<RequestSpec<'a>>),
}

/// Build one request from the keyword arguments every report path accepts.
///
/// `basis` is what the index or the one-shot holds -- root, scope, and analyzers -- and the
/// arguments are what this read names; the model owns every grammar, every default, and
/// every rule that relates one axis to another. Extracted so the session path, the index
/// path, and the one-shot cannot disagree about what a request means, which they did when
/// each parsed its own.
#[allow(clippy::too_many_arguments, clippy::needless_pass_by_value)]
fn build_request(
    now: SystemTime,
    basis: RequestBasis<'_>,
    views: Option<Vec<String>>,
    format: Option<&str>,
    include: Option<Vec<String>>,
    exclude: Option<Vec<String>>,
    min_size: Option<&str>,
    since: Option<&str>,
    before: Option<&str>,
    time: Option<&str>,
    kind: Option<Vec<String>>,
    ignored: Option<&str>,
    depth: Option<&str>,
    limit: Option<&str>,
    breadth: Option<&str>,
    type_mix: Option<&str>,
    min_share: Option<&str>,
    sort: Option<&str>,
    reverse: bool,
    size: Option<&str>,
    words_per_page: u64,
    extra: ReadExtraArgs,
) -> PyResult<Request> {
    if since.is_some() && extra.since_ns.is_some() {
        return Err(PyValueError::new_err("since and since_ns cannot both be specified"));
    }
    if before.is_some() && extra.before_ns.is_some() {
        return Err(PyValueError::new_err("before and before_ns cannot both be specified"));
    }
    if extra.subtree_include_self && extra.subtree.is_none() {
        return Err(PyValueError::new_err("subtree_include_self requires subtree"));
    }
    // A closed vocabulary is a comma list to the model, as it is on the command line; this
    // API takes a sequence and joins it, so ["tree", "tree"] is the typo the one grammar
    // calls it rather than a silent no-op. A raw spec arrives as a single element and
    // survives the join intact.
    let views = views.map(|values| values.join(","));
    // An empty sequence names no kind at all, as it always has here; only a list with an
    // entry in it is a list the grammar reads.
    let kinds = kind.filter(|values| !values.is_empty()).map(|values| values.join(","));
    let include = include.unwrap_or_default();
    let exclude = exclude.unwrap_or_default();
    // Typed by this API and read back through `Display`, exactly as the command line's
    // typed flags are, so both doors hand the model the same words.
    let words_per_page = words_per_page.to_string();
    let mut spec = ReadSpec::new();
    spec.views = views.as_deref();
    spec.format = format;
    spec.words_per_page = Some(&words_per_page);
    spec.include = &include;
    spec.exclude = &exclude;
    spec.min_size = min_size;
    spec.max_size = extra.max_size.as_deref();
    spec.since = since;
    spec.before = before;
    spec.time = time;
    spec.kinds = kinds.as_deref();
    spec.ignored = ignored;
    spec.depth = depth;
    spec.limit = limit;
    spec.breadth = breadth;
    spec.type_mix = type_mix;
    spec.min_share = min_share;
    spec.sort = sort;
    spec.reverse = reverse;
    spec.size = size;
    spec.extension_level = extra.extension_level.as_deref();
    spec.include_ignored_from = extra.include_ignored_from;
    spec.path_prefix = extra.path_prefix.as_deref();
    spec.directory_metrics = extra.directory_metrics.as_deref();
    spec.ancestor_names = &extra.ancestor_names;
    spec.logical_extensions = &extra.logical_extensions;
    spec.terminal_extensions = &extra.terminal_extensions;
    spec.exact_names = &extra.exact_names;
    spec.kind_ids = &extra.kind_ids;
    spec.family_ids = &extra.family_ids;
    spec.group_ids = &extra.group_ids;
    let mut request = match basis {
        RequestBasis::Held(basis) => Request::read(basis.clone(), &spec, now, &AxisNames::FIELDS),
        RequestBasis::Opened(types) => {
            Request::read_opened_with_types(&spec, types, now, &AxisNames::FIELDS)
        }
        RequestBasis::Fresh(mut fresh) => {
            fresh.read = spec;
            Request::build(&fresh, now, &AxisNames::FIELDS).and_then(|request| {
                request.validate()?;
                Ok(request)
            })
        }
    }
    .map_err(|error| value_error(&error))?;
    let mut recheck = false;
    if let Some(ns) = extra.since_ns {
        request.query.selection.filter.window.since = Some(ns);
        recheck = true;
    }
    if let Some(ns) = extra.before_ns {
        request.query.selection.filter.window.before = Some(ns);
        recheck = true;
    }
    if let Some(path) = extra.subtree {
        request.query.selection.filter.subtree = Some(
            fdu_core::query::SubtreeScope::new(path).with_include_self(extra.subtree_include_self),
        );
        recheck = true;
    }
    if recheck {
        request.validate().map_err(|error| value_error(&error))?;
    }
    Ok(request)
}

/// One report, holding only what the request needed.
///
/// Owns the finished report so a caller can render it in more than one format without
/// paying for the walk again. A one-shot retains no index, so re-rendering from a query
/// would mean rescanning -- which is the cost the one-shot exists to avoid.
#[pyclass(name = "OneShot", module = "fdu._native", frozen)]
struct PyOneShot {
    report: fdu_core::query::Report,
}

#[pymethods]
impl PyOneShot {
    #[pyo3(signature = (format, color, bar_size=10))]
    fn render(&self, format: &str, color: bool, bar_size: i64) -> PyResult<String> {
        let bar_size = usize::try_from(bar_size.max(0)).map_err(|_| {
            PyValueError::new_err("bar_size exceeds this platform's supported width")
        })?;
        fdu_core::report_format::render_with_options(
            &self.report,
            parse_format(format)?,
            fdu_core::report_format::RenderOptions { color, bar_size },
        )
        .map_err(to_py_err)
    }

    /// What the report says about itself, as values rather than as rendered text.
    ///
    /// The wire envelope excludes these deliberately, so a caller reading the typed report
    /// would otherwise have to scrape them out of the text rendering to learn that a view
    /// was dropped -- which is the gap on the library side that carrying them on `Report`
    /// closed in the first place (fdu-7wd1).
    fn notes(&self) -> Vec<String> {
        use fdu_core::report_format::{self, Format};
        if matches!(self.report.format, Format::Paths | Format::Long) {
            report_format::flat_diagnostic_lines(&self.report).notes
        } else {
            report_format::report_notes(&self.report)
        }
    }
    /// Actionable suggestions, separate from factual notes and formatted output.
    fn tips(&self) -> Vec<String> {
        fdu_core::report_format::report_tips(&self.report)
    }
    /// What the reader must not miss about the answer itself, such as a `stale_ok` answer
    /// nothing verified. The command line prints these even under `--quiet`.
    fn warnings(&self) -> Vec<String> {
        fdu_core::report_format::report_warnings(&self.report)
    }
}

/// Produce one report the way the command line does, retaining the least state it needs.
///
/// `open` takes the session path: it retains an index and writes a snapshot, which is
/// right for a caller asking many questions and wrong for one asking a single question.
/// An unfiltered summary is answered by a transient tier that retains no index, so writing
/// a snapshot for it caches state the walk never saved -- and a Python caller therefore
/// left cache state on a tree that the same command would not have, which a later
/// cache-only read could see (fdu-4msv).
///
/// `read_controls`, `control_budget`, and `control_line_limit` are the engine's, with the
/// defaults [`open`] has: on, 4 MiB, and 16 KiB. The report observes `.gitignore` as they
/// say (fdu-elnn).
#[pyfunction]
#[pyo3(signature = (
    roots,
    *,
    cache = "auto",
    stale_ok = false,
    cache_dir = None,
    max_depth = None,
    one_filesystem = false,
    read_controls = fdu_core::query::Request::DEFAULTS.read_controls,
    control_budget = None,
    control_line_limit = None,
    analyze = ANALYZE_DEFAULT,
    analysis_workers = 0,
    views = None,
    format = None,
    include = None,
    exclude = None,
    min_size = None,
    max_size = None,
    since = None,
    since_ns = None,
    before = None,
    before_ns = None,
    time = None,
    kind = None,
    ignored = None,
    subtree = None,
    subtree_include_self = false,
    path_prefix = None,
    directory_metrics = None,
    ancestor_names = None,
    logical_extensions = None,
    terminal_extensions = None,
    exact_names = None,
    kind_ids = None,
    family_ids = None,
    group_ids = None,
    extension_level = None,
    include_ignored_from = false,
    depth = None,
    limit = None,
    breadth = None,
    type_mix = None,
    min_share = None,
    sort = None,
    reverse = false,
    size = None,
    words_per_page = fdu_core::query::Request::DEFAULTS.words_per_page,
))]
#[allow(
    clippy::too_many_arguments,
    clippy::needless_pass_by_value,
    clippy::fn_params_excessive_bools
)]
fn report_once(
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
    views: Option<Vec<String>>,
    format: Option<&str>,
    include: Option<Vec<String>>,
    exclude: Option<Vec<String>>,
    min_size: Option<&str>,
    max_size: Option<String>,
    since: Option<&str>,
    since_ns: Option<&Bound<'_, PyAny>>,
    before: Option<&str>,
    before_ns: Option<&Bound<'_, PyAny>>,
    time: Option<&str>,
    kind: Option<Vec<String>>,
    ignored: Option<&str>,
    subtree: Option<&Bound<'_, PyAny>>,
    subtree_include_self: bool,
    path_prefix: Option<String>,
    directory_metrics: Option<String>,
    ancestor_names: Option<Vec<String>>,
    logical_extensions: Option<Vec<String>>,
    terminal_extensions: Option<Vec<String>>,
    exact_names: Option<Vec<String>>,
    kind_ids: Option<Vec<String>>,
    family_ids: Option<Vec<String>>,
    group_ids: Option<Vec<String>>,
    extension_level: Option<String>,
    include_ignored_from: bool,
    depth: Option<&str>,
    limit: Option<&str>,
    breadth: Option<&str>,
    type_mix: Option<&str>,
    min_share: Option<&str>,
    sort: Option<&str>,
    reverse: bool,
    size: Option<&str>,
    words_per_page: u64,
) -> PyResult<PyOneShot> {
    let extra = ReadExtraArgs {
        max_size,
        since_ns: extract_optional_i64_ns(since_ns, "since")?,
        before_ns: extract_optional_i64_ns(before_ns, "before")?,
        extension_level,
        include_ignored_from,
        subtree: subtree.map(opened_binding::parse_entry_path).transpose()?,
        subtree_include_self,
        path_prefix,
        directory_metrics,
        ancestor_names: ancestor_names.unwrap_or_default(),
        logical_extensions: logical_extensions.unwrap_or_default(),
        terminal_extensions: terminal_extensions.unwrap_or_default(),
        exact_names: exact_names.unwrap_or_default(),
        kind_ids: kind_ids.unwrap_or_default(),
        family_ids: family_ids.unwrap_or_default(),
        group_ids: group_ids.unwrap_or_default(),
    };
    // One instant for the whole request: the report's `generated_at` and the clock its time
    // bounds resolve against come from one reading rather than two.
    let now = SystemTime::now();
    let scan_depth = max_depth.map(|depth| depth.to_string());
    // Several roots share one request, built for the first and rooted at each by the
    // engine; an empty list is the engine's refusal, after the request's own.
    let first = roots.first().cloned().unwrap_or_default();
    let mut fresh = RequestSpec::new(&first);
    fresh.scan_depth = scan_depth.as_deref();
    fresh.one_filesystem = one_filesystem;
    fresh.read_controls = Some(read_controls);
    fresh.control_budget = control_budget;
    fresh.control_line_limit = control_line_limit;
    fresh.analyze = Some(analyze);
    // Refused before any scan, in the API's own names; the engine refuses the same request
    // with the same typed value for a Rust caller.
    let request = build_request(
        now,
        RequestBasis::Fresh(Box::new(fresh)),
        views,
        format,
        include,
        exclude,
        min_size,
        since,
        before,
        time,
        kind,
        ignored,
        depth,
        limit,
        breadth,
        type_mix,
        min_share,
        sort,
        reverse,
        size,
        words_per_page,
        extra,
    )?;

    let delivery = Delivery {
        cache: parse_cache_policy(cache, AxisNames::FIELDS.cache)
            .map_err(|error| value_error(&error))?,
        stale_ok,
        cache_path: None,
        // The directory every root's snapshot is named in, resolved here because this
        // function caches by default; a bad `cache_dir` fails before any root is resolved,
        // as it always has.
        cache_dir: fdu_core::default_cache_dir(cache_dir.as_deref()).map_err(to_py_err)?,
        workers: fdu_core::query::Workers { analysis: analysis_workers, ..Default::default() },
        batch_size: fdu_core::ScanConfig::default().batch_size,
        order: fdu_core::ScanOrder::default(),
        // A one-shot report is neither partial-tolerant nor repeated: this function
        // returns one complete answer or raises.
        accept_partial: false,
        watch: None,
    };

    // The roots, refused in the order one root's report always has been -- a missing root,
    // then a delivery no route can carry, then a root that is not a directory or overlaps
    // another -- and then the run, both without the GIL: resolving many roots reads each
    // one's metadata, and nothing here touches a Python object.
    let prepared = py.detach(|| {
        let request = fdu_core::query::RootsRequest::resolve(&roots, request, &delivery)?;
        fdu_core::prepare_roots_report(&request, &delivery)
    });
    let fdu_core::RootsPrepared { report, pending, .. } = prepared.map_err(to_py_err)?;
    // Joined before returning: the command line overlaps the writes with rendering, but a
    // caller who gets a value back should not still owe the filesystem a write. Every
    // root's save is joined before the first failure is raised.
    pending.join().map_err(to_py_err)?;
    Ok(PyOneShot { report })
}

/// The rule that separates one watch repaint from the one before it.
///
/// A watch run has no final answer and so no performance footer, which leaves consecutive
/// text repaints with nothing between them: the last row of one and the first row of the
/// next are adjacent lines. A blank line will not do -- that is already what separates two
/// views inside a single report -- so the rule carries the instant it was drawn, which is
/// also the one fact distinguishing two repaints whose numbers happen to match.
#[pyfunction]
fn watch_rule(at_nanos: i64) -> String {
    // Nanoseconds because that is what a Change already carries, so a caller repainting
    // after a batch has the instant to hand without converting through a platform clock.
    // Windows SystemTime has 100-nanosecond precision and would truncate the last two
    // digits of a value that this API promises to render exactly.
    fdu_core::report_format::watch_rule_nanos(at_nanos)
}

/// Render one watch record the way the CLI streams it, in any format.
///
/// `Index.watch` yields the facts of a change and nothing turned them into fdu's bytes, so
/// a caller streaming changes had to invent a format that would drift from the one the
/// command line emits (fdu-m66a). This is the renderer `--watch` uses.
///
/// Takes the record's fields rather than a reconstructed value, because the fields ARE the
/// record: `Change` carries exactly these, and a parity session pins that the two surfaces
/// emit the same line.
#[pyfunction]
#[pyo3(signature = (path, op, clock, kind = None, bytes = None, allocated = None, mtime_ns = None, changed_ns = None, ignored = None, format = "jsonl"))]
#[allow(clippy::needless_pass_by_value, clippy::too_many_arguments)]
fn render_change(
    path: PathBuf,
    op: &str,
    clock: u64,
    kind: Option<&str>,
    bytes: Option<u64>,
    allocated: Option<u64>,
    mtime_ns: Option<i64>,
    changed_ns: Option<i64>,
    ignored: Option<bool>,
    format: &str,
) -> PyResult<String> {
    let change = fdu_core::Change {
        path,
        kind: match op {
            "upsert" => fdu_core::ChangeKind::Upsert,
            "remove" => fdu_core::ChangeKind::Remove,
            "invalidate" => fdu_core::ChangeKind::Invalidate,
            other => {
                return Err(PyValueError::new_err(format!(
                    "invalid op {other:?}: expected upsert, remove, or invalidate"
                )));
            }
        },
        entry_kind: kind
            .map(|value| parse_kind(value, AxisNames::FIELDS.kind))
            .transpose()
            .map_err(|error| value_error(&error))?,
        bytes,
        allocated,
        mtime_ns,
        changed_ns,
        ignored,
        clock,
    };
    Ok(fdu_core::report_format::render_change(&change, parse_format(format)?))
}

/// Render cache statuses the way the CLI does, in any format.
///
/// The human layout lives in `report_format` beside every other human layout, so this is
/// the same renderer `--cache-status` uses rather than a second copy. Without it a caller
/// holding `CacheStatus` values had no way to print them as fdu prints them, and the
/// parity shim fell back to `repr()`.
///
/// `scope` is the request the statuses answer, `root` or `all`. It decides only which
/// clearing command the text rendering names.
///
/// Takes the statuses as paths rather than as reconstructed values: re-reading the files
/// is cheap, keeps one definition of what a status *is*, and means a caller cannot hand
/// the renderer a status the engine never produced.
#[pyfunction]
#[pyo3(signature = (paths, scope, format = "text", color = false))]
#[allow(clippy::needless_pass_by_value)]
fn render_cache_status(
    paths: Vec<PathBuf>,
    scope: &str,
    format: &str,
    color: bool,
) -> PyResult<String> {
    let scope = fdu_core::CacheScope::parse(scope).ok_or_else(|| {
        PyValueError::new_err(format!(
            "invalid cache scope {:?}: expected one of {}",
            scope.trim(),
            fdu_core::CacheScope::LABELS.join(", ")
        ))
    })?;
    let format = parse_format(format)?;
    let statuses = paths
        .iter()
        .map(|path| fdu_core::cache_status(path).map_err(to_py_err))
        .collect::<PyResult<Vec<_>>>()?;
    Ok(fdu_core::report_format::render_cache_status_with_options(
        &statuses,
        scope,
        format,
        fdu_core::report_format::RenderOptions { color, ..Default::default() },
    ))
}

/// Decode the authoritative cache wire row instead of maintaining a second schema.
fn cache_status_dict<'py>(
    py: Python<'py>,
    status: &fdu_core::CacheStatus,
) -> PyResult<Bound<'py, PyDict>> {
    let document = fdu_core::report_format::render_cache_status(
        std::slice::from_ref(status),
        fdu_core::CacheScope::Root,
        fdu_core::report_format::Format::Json,
    );
    let parsed = py.import("json")?.call_method1("loads", (document,))?;
    Ok(parsed.get_item("caches")?.get_item(0)?.cast_into::<PyDict>()?)
}

/// The metadata snapshot path this build would use for a root.
#[pyfunction]
#[pyo3(signature = (root, *, cache_dir = None))]
#[allow(clippy::needless_pass_by_value)]
fn cache_path(root: PathBuf, cache_dir: Option<PathBuf>) -> PyResult<Option<PathBuf>> {
    fdu_core::default_cache_path_in(&root, cache_dir.as_deref()).map_err(to_py_err)
}

/// The cache destination this build would use, independent of any root.
#[pyfunction]
#[pyo3(signature = (*, cache_dir = None))]
#[allow(clippy::needless_pass_by_value)]
fn cache_directory(cache_dir: Option<PathBuf>) -> PyResult<Option<PathBuf>> {
    fdu_core::default_cache_dir(cache_dir.as_deref()).map_err(to_py_err)
}

/// Status of the snapshot for one root.
#[pyfunction]
#[pyo3(signature = (root, *, cache_dir = None))]
#[allow(clippy::needless_pass_by_value)]
fn cache_status(
    py: Python<'_>,
    root: PathBuf,
    cache_dir: Option<PathBuf>,
) -> PyResult<Option<Bound<'_, PyDict>>> {
    let Some(path) =
        fdu_core::default_cache_path_in(&root, cache_dir.as_deref()).map_err(to_py_err)?
    else {
        return Ok(None);
    };
    let status = fdu_core::cache_status(&path).map_err(to_py_err)?;
    Ok(Some(cache_status_dict(py, &status)?))
}

/// Every cache file this build can see, recognized or not.
#[pyfunction]
#[pyo3(signature = (*, cache_dir = None))]
#[allow(clippy::needless_pass_by_value)]
fn list_caches(py: Python<'_>, cache_dir: Option<PathBuf>) -> PyResult<Bound<'_, PyList>> {
    let list = PyList::empty(py);
    let Some(dir) = fdu_core::default_cache_dir(cache_dir.as_deref()).map_err(to_py_err)? else {
        return Ok(list);
    };
    for status in fdu_core::list_caches(&dir).map_err(to_py_err)? {
        list.append(cache_status_dict(py, &status)?)?;
    }
    Ok(list)
}

/// Remove the snapshot for one root, current or stale. Returns whether one was removed.
#[pyfunction]
#[pyo3(signature = (root, *, cache_dir = None))]
#[allow(clippy::needless_pass_by_value)]
fn clear_cache(root: PathBuf, cache_dir: Option<PathBuf>) -> PyResult<bool> {
    match fdu_core::default_cache_path_in(&root, cache_dir.as_deref()).map_err(to_py_err)? {
        Some(path) => fdu_core::clear_cache(&path).map_err(to_py_err),
        None => Ok(false),
    }
}

/// Clear one root's snapshot, reporting sidecars that could not be identified and stayed.
#[pyfunction]
#[pyo3(signature = (root, *, cache_dir = None))]
#[allow(clippy::needless_pass_by_value)]
fn clear_snapshot(
    py: Python<'_>,
    root: PathBuf,
    cache_dir: Option<PathBuf>,
) -> PyResult<Bound<'_, PyDict>> {
    let cleared =
        match fdu_core::default_cache_path_in(&root, cache_dir.as_deref()).map_err(to_py_err)? {
            Some(path) => fdu_core::clear_snapshot(&path).map_err(to_py_err)?,
            None => fdu_core::SnapshotClear::default(),
        };
    let dict = PyDict::new(py);
    dict.set_item("removed", cleared.removed)?;
    dict.set_item("left", cleared.left)?;
    Ok(dict)
}

/// Remove every fdu snapshot, current or stale, and reclaim the files fdu left behind,
/// leaving unrecognized files alone. Returns the two counts as a dict.
#[pyfunction]
#[pyo3(signature = (*, cache_dir = None))]
#[allow(clippy::needless_pass_by_value)]
fn clear_all_caches(py: Python<'_>, cache_dir: Option<PathBuf>) -> PyResult<Bound<'_, PyDict>> {
    let summary = match fdu_core::default_cache_dir(cache_dir.as_deref()).map_err(to_py_err)? {
        Some(dir) => fdu_core::clear_all_caches(&dir).map_err(to_py_err)?,
        None => fdu_core::ClearSummary::default(),
    };
    let dict = PyDict::new(py);
    dict.set_item("snapshots", summary.snapshots)?;
    dict.set_item("leftovers", summary.leftovers)?;
    Ok(dict)
}

/// Open a directory tree, using the snapshot cache according to `cache`.
///
/// `read_controls` is the engine's [`ScanConfig::read_controls`], on by default as it is
/// there. On, the index shares its snapshot scope with a one-shot report that observes
/// too, under the same control limits. Off, it observes no `.gitignore` control state,
/// which is a snapshot scope of its own, shared only with a report or scan that also
/// turned observation off.
#[pyfunction]
#[pyo3(signature = (
    root,
    *,
    cache = "auto",
    stale_ok = false,
    cache_dir = None,
    max_depth = None,
    one_filesystem = false,
    read_controls = fdu_core::query::Request::DEFAULTS.read_controls,
    control_budget = None,
    control_line_limit = None,
    analyze = ANALYZE_DEFAULT,
    ignored = None,
    analysis_workers = 0
))]
#[allow(
    clippy::needless_pass_by_value,
    clippy::fn_params_excessive_bools,
    clippy::too_many_arguments
)]
fn open(
    py: Python<'_>,
    root: PathBuf,
    cache: &str,
    stale_ok: bool,
    cache_dir: Option<PathBuf>,
    max_depth: Option<usize>,
    one_filesystem: bool,
    read_controls: bool,
    control_budget: Option<&str>,
    control_line_limit: Option<&str>,
    analyze: &str,
    ignored: Option<&str>,
    analysis_workers: usize,
) -> PyResult<PyIndex> {
    let basis = build_basis(
        &root,
        max_depth,
        one_filesystem,
        read_controls,
        control_budget,
        control_line_limit,
        analyze,
        ignored,
    )?;
    let delivery = Delivery {
        cache: parse_cache_policy(cache, AxisNames::FIELDS.cache)
            .map_err(|error| value_error(&error))?,
        stale_ok,
        cache_path: fdu_core::default_cache_path_in(&root, cache_dir.as_deref())
            .map_err(to_py_err)?,
        cache_dir: None,
        workers: fdu_core::query::Workers { analysis: analysis_workers, ..Default::default() },
        batch_size: fdu_core::ScanConfig::default().batch_size,
        order: fdu_core::ScanOrder::default(),
        accept_partial: false,
        // An index is opened here and may be watched later; `Index.watch` states the
        // watch delivery then, over this one.
        watch: None,
    };

    let opened = py.detach(|| fdu_core::open(&basis, &delivery));
    let (index, _report) = opened.map_err(to_py_err)?;
    Ok(PyIndex { inner: index, basis, delivery })
}

/// Walk a tree with no cache at all and return the index.
///
/// `read_controls` is on by default, as it is for [`open`].
#[pyfunction]
#[pyo3(signature = (
    root,
    *,
    max_depth = None,
    one_filesystem = false,
    read_controls = fdu_core::query::Request::DEFAULTS.read_controls,
    control_budget = None,
    control_line_limit = None,
    analyze = ANALYZE_DEFAULT,
    ignored = None,
    analysis_workers = 0
))]
#[allow(
    clippy::needless_pass_by_value,
    clippy::fn_params_excessive_bools,
    clippy::too_many_arguments
)]
fn scan(
    py: Python<'_>,
    root: PathBuf,
    max_depth: Option<usize>,
    one_filesystem: bool,
    read_controls: bool,
    control_budget: Option<&str>,
    control_line_limit: Option<&str>,
    analyze: &str,
    ignored: Option<&str>,
    analysis_workers: usize,
) -> PyResult<PyIndex> {
    let basis = build_basis(
        &root,
        max_depth,
        one_filesystem,
        read_controls,
        control_budget,
        control_line_limit,
        analyze,
        ignored,
    )?;
    // A bare scan consults no cache at all, so its delivery names none.
    let delivery = Delivery {
        cache: CachePolicy::Off,
        stale_ok: false,
        cache_path: None,
        cache_dir: None,
        workers: fdu_core::query::Workers { analysis: analysis_workers, ..Default::default() },
        batch_size: fdu_core::ScanConfig::default().batch_size,
        order: fdu_core::ScanOrder::default(),
        accept_partial: false,
        watch: None,
    };
    let scanned = py.detach(|| fdu_core::open(&basis, &delivery));
    let (index, _report) = scanned.map_err(to_py_err)?;
    // A bare scan never consults the cache, so it is always cold.
    Ok(PyIndex { inner: index, basis, delivery })
}

/// Run the native CLI using Python's process arguments.
///
/// The generated console-script wrapper adds its own executable path to `sys.argv`, so
/// reading the process's native argument vector here would parse the wrapper twice.
#[pyfunction]
fn main(py: Python<'_>) -> PyResult<u8> {
    // PyO3's OsString conversion round-trips Python's surrogateescaped Unix argv and
    // native Windows wide strings. Narrowing here to String would make the wheel's
    // console script reject paths the native Rust binary accepts.
    let args: Vec<OsString> = py.import("sys")?.getattr("argv")?.extract()?;
    Ok(py.detach(move || {
        let measurement = fdu_core::counters::Measurement::from_env();
        let exit = fdu::run_process(args);
        if let Some(report) = measurement.finish() {
            eprint!("{report}");
        }
        exit
    }))
}

/// The sort key a spelling names, as the request model's grammar reads it.
///
/// The public `SortKey` asks here for any value that is not one of its members. A
/// spelling the grammar accepts comes back as the key's label, and one it refuses is
/// refused in the library's own sentence under this API's field names, so a key an
/// earlier release spelled differently says what replaced it without that sentence being
/// written a second time in Python.
#[pyfunction]
fn parse_sort(value: &str) -> PyResult<&'static str> {
    fdu_core::query::parse_sort(value, AxisNames::FIELDS.sort)
        .map(fdu_core::query::SortKey::label)
        .map_err(|refusal| value_error(&refusal))
}

/// Canonical cross-language vocabulary used by the public facade's parity test.
#[pyfunction]
fn contract(py: Python<'_>) -> PyResult<Bound<'_, PyDict>> {
    let contract = PyDict::new(py);
    contract.set_item("cache_policies", ["auto", "on", "off"])?;
    contract.set_item("analysis", ["none", "lines", "code", "words", "all", "metrics"])?;
    // Derived, never copied. A hand-written list here is a second definition of a
    // grammar the library owns, and a parity test comparing two copies of the same
    // mistake passes: this list had drifted out of ViewSpec::ALL order and the
    // assertion never noticed, because Python had been written from the same copy
    // (fdu-ggux). Deriving it means the next view needs no edit in this file.
    let mut views: Vec<&str> = ViewSpec::ALL.iter().map(|view| view.label()).collect();
    views.push("full");
    contract.set_item("views", views)?;
    contract.set_item("formats", fdu_core::report_format::Format::ALL)?;
    contract.set_item("entry_kinds", ["file", "dir", "symlink", "other"])?;
    contract.set_item("size_metrics", ["allocated", "apparent"])?;
    let time_bases: Vec<&str> =
        fdu_core::TimeBasis::ALL.iter().map(|basis| basis.label()).collect();
    contract.set_item("time_bases", time_bases)?;
    // Derived like the views: `fdu.opened.IssueKind` decodes each label by value and
    // raises on one it lacks, so a cause the engine adds fails public_smoke until Python
    // lists it, not a caller's read of a root that reports it (review A5 on #242).
    let issue_kinds: Vec<&str> =
        fdu_core::IssueKind::ALL.iter().map(|kind| kind.as_str()).collect();
    contract.set_item("issue_kinds", issue_kinds)?;
    let sort_keys: Vec<_> = ["size", "count", "time", "name"]
        .into_iter()
        .chain(fdu_core::content::METRICS.iter().map(|metric| metric.name))
        .collect();
    contract.set_item("sort_keys", sort_keys)?;
    contract.set_item("cache_scopes", fdu_core::CacheScope::LABELS)?;
    contract.set_item("cache_states", fdu_core::CacheState::LABELS)?;
    contract.set_item("content_states", fdu_core::ContentState::LABELS)?;
    // Derived like the issue kinds: `fdu.ContentUnit` decodes each label by value, and
    // reads one it lacks as a later build's plain label, so a unit the engine adds fails
    // public_smoke until Python lists it, rather than reaching a caller as a `str`.
    let content_units: Vec<&str> =
        fdu_core::content::ContentUnit::ALL.iter().map(|unit| unit.label()).collect();
    contract.set_item("content_units", content_units)?;
    contract.set_item("stale_reasons", fdu_core::StaleReason::LABELS)?;
    contract.set_item("leftover_kinds", fdu_core::LeftoverKind::LABELS)?;
    contract.set_item(
        "extension_levels",
        fdu_core::query::ExtensionLevel::ALL.iter().map(|level| level.label()).collect::<Vec<_>>(),
    )?;
    contract.set_item(
        "directory_metric_bases",
        fdu_core::query::DirectoryMetricBasis::ALL
            .iter()
            .map(|basis| basis.label())
            .collect::<Vec<_>>(),
    )?;
    Ok(contract)
}

#[pymodule]
#[pyo3(name = "_native")]
fn native_module(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("__version__", env!("CARGO_PKG_VERSION"))?;
    // The defaults table, so the Python models state one default rather than a second copy
    // of it: `Query.words_per_page` and `Selection.size` read these.
    m.add("DEFAULT_WORDS_PER_PAGE", Request::DEFAULTS.words_per_page)?;
    m.add("DEFAULT_WATCH_INTERVAL_SECONDS", WatchDelivery::DEFAULT_INTERVAL.as_secs_f64())?;
    m.add("DEFAULT_SIZE", Request::DEFAULTS.size.label())?;
    m.add("DEFAULT_READ_CONTROLS", Request::DEFAULTS.read_controls)?;
    m.add("MAX_WATCH_INTERVAL_SECONDS", MAX_WATCH_INTERVAL_SECONDS)?;
    m.add("MIN_WATCH_INTERVAL_SECONDS", 1e-9_f64)?;
    m.add_class::<PyIndex>()?;
    m.add_class::<PyWatch>()?;
    m.add_function(wrap_pyfunction!(open, m)?)?;
    m.add_function(wrap_pyfunction!(cache_path, m)?)?;
    m.add_function(wrap_pyfunction!(cache_directory, m)?)?;
    m.add_function(wrap_pyfunction!(cache_status, m)?)?;
    m.add_function(wrap_pyfunction!(render_cache_status, m)?)?;
    m.add_function(wrap_pyfunction!(report_once, m)?)?;
    m.add_function(wrap_pyfunction!(render_change, m)?)?;
    m.add_function(wrap_pyfunction!(watch_rule, m)?)?;
    m.add_class::<PyOneShot>()?;
    m.add_function(wrap_pyfunction!(list_caches, m)?)?;
    m.add_function(wrap_pyfunction!(clear_cache, m)?)?;
    m.add_function(wrap_pyfunction!(clear_snapshot, m)?)?;
    m.add_function(wrap_pyfunction!(clear_all_caches, m)?)?;
    m.add_function(wrap_pyfunction!(scan, m)?)?;
    m.add_function(wrap_pyfunction!(main, m)?)?;
    m.add_function(wrap_pyfunction!(contract, m)?)?;
    m.add_function(wrap_pyfunction!(parse_sort, m)?)?;
    opened_binding::register(m)?;
    prepared_graph_binding::register(m)?;

    Ok(())
}

// PyO3's extension-module mode deliberately omits libpython linkage. The mandatory
// `python-concurrency` gate disables that default feature and runs these embedding
// tests inside the project's locked uv environment.
#[cfg(all(test, not(feature = "extension-module")))]
mod tests {
    use super::*;
    use std::sync::mpsc::sync_channel;
    use std::time::Duration;

    #[test]
    fn cache_policy_names_the_stale_answer_in_this_apis_words() {
        let axis = AxisNames::FIELDS.cache;
        assert_eq!(parse_cache_policy("on", axis).expect("a policy"), CachePolicy::On);
        let refused = parse_cache_policy("only", axis).expect_err("retired");
        assert_eq!(
            refused.message(&AxisNames::FIELDS),
            "invalid cache policy \"only\": answering from the snapshot alone is now stale_ok"
        );
    }

    #[test]
    fn native_watch_interval_conversion_refuses_values_that_would_panic() {
        for interval in
            [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0, 0.0, 1e-300, 0.1e-9, f64::MAX]
        {
            assert!(watch_duration(interval).is_err(), "{interval:?}");
        }
        assert_eq!(watch_duration(0.25).expect("valid interval"), Duration::from_millis(250));
        assert!(watch_duration(MAX_WATCH_INTERVAL_SECONDS).is_ok());
        assert!(watch_duration(f64::from_bits(MAX_WATCH_INTERVAL_SECONDS.to_bits() + 1)).is_err());
    }

    #[test]
    fn same_python_index_uses_runtime_borrow_exclusion() {
        Python::initialize();
        Python::attach(|py| {
            let index = Py::new(
                py,
                PyIndex {
                    inner: fdu_core::Index::new("/unused"),
                    basis: Basis::new(
                        PathBuf::from("/unused"),
                        fdu_core::query::Scope::default(),
                        AnalysisSet::NONE,
                    ),
                    delivery: Delivery {
                        cache: CachePolicy::Off,
                        stale_ok: false,
                        cache_path: None,
                        cache_dir: None,
                        accept_partial: false,
                        watch: None,
                        workers: fdu_core::query::Workers::default(),
                        batch_size: fdu_core::ScanConfig::default().batch_size,
                        order: fdu_core::ScanOrder::default(),
                    },
                },
            )
            .expect("allocate Python index");

            let read = index.try_borrow(py).expect("initial immutable borrow");
            assert!(index.try_borrow_mut(py).is_err());
            drop(read);
            assert!(index.try_borrow_mut(py).is_ok());
        });
    }

    #[test]
    fn detached_native_work_allows_another_python_thread_to_progress() {
        Python::initialize();
        Python::attach(|py| {
            let (ready_tx, ready_rx) = sync_channel(1);
            let (progress_tx, progress_rx) = sync_channel(1);
            let worker = std::thread::spawn(move || {
                ready_tx.send(()).expect("signal worker ready");
                Python::attach(|_| progress_tx.send(()).expect("report Python progress"));
            });
            ready_rx.recv().expect("worker ready");

            py.detach(move || {
                progress_rx
                    .recv_timeout(Duration::from_secs(5))
                    .expect("another Python thread must run while native work is detached");
            });
            worker.join().expect("Python worker");
        });
    }
}
