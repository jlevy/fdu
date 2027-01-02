//! Direct `PyO3` binding for the long-lived opened-root engine.
//!
//! This module is intentionally a thin boundary. It parses fdu-native request values,
//! releases the GIL for every engine operation, and converts complete engine results
//! back to ordinary Python values. It owns no scheduler, cache, or duplicate lifecycle.

fn open_planned(root: &std::path::Path, options: OpenOptions) -> fdu_core::Result<OpenedIndex> {
    let mut delivery = fdu_core::query::Delivery::new(fdu_core::CachePolicy::Off, None);
    delivery.batch_size = options.batch_size;
    let plan = options.plan(root, &delivery)?;
    OpenedIndex::open(&plan, options)
}

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use pyo3::create_exception;
use pyo3::exceptions::{PyRuntimeError, PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyAny, PyDict, PyList, PyModule};

use fdu_core::query::{Filter, Query};
use fdu_core::{
    ChangeCancel, ChangeDetail, ChangeOutcome, ChangePoll, ChangeRequest, ContinuationId,
    ContinuePolicy, CountResult, Coverage, CoverageReason, EffectiveChange, EngineVersion,
    EntryKind, EntryPath, EntryScope, EntryValue, Freshness, IgnoredFrom, Impact, ImpactDomain,
    IndexState, Issue, Knowledge, LifecyclePhase, LimitedProjection, ObservationState, OpenOptions,
    OpenedIndex, PageRequest, PortablePath, ProjectionRefusal, ProjectionResult, ReadDiagnostics,
    ReadProjection, ReadRequest, ReadResponse, RefreshResult, RollUpSummary, RowShape,
    SemanticIdentity, Source, StateTransition, Work,
};

create_exception!(fdu, OpenedIndexError, PyRuntimeError);
create_exception!(fdu, OpenedIndexClosedError, OpenedIndexError);
create_exception!(fdu, OpenedIndexStoppedError, OpenedIndexError);
create_exception!(fdu, VersionUnavailableError, OpenedIndexError);
create_exception!(fdu, ContinuationUnavailableError, OpenedIndexError);
create_exception!(fdu, ChangeCursorUnavailableError, OpenedIndexError);
create_exception!(fdu, OpenedIndexLimitError, OpenedIndexError);

fn opened_py_err(error: fdu_core::Error) -> PyErr {
    // By the engine's classification rather than by name, so a bound the engine adds later
    // raises `OpenedIndexLimitError` here too, as the README promises for every input
    // bound, instead of falling through to the wildcard below (review B2 on #242).
    if error.is_request_bound() {
        return OpenedIndexLimitError::new_err(error.to_string());
    }
    match error {
        fdu_core::Error::OpenedIndexClosed => OpenedIndexClosedError::new_err(error.to_string()),
        fdu_core::Error::OpenedIndexStopped => OpenedIndexStoppedError::new_err(error.to_string()),
        fdu_core::Error::VersionUnavailable { .. } => {
            VersionUnavailableError::new_err(error.to_string())
        }
        fdu_core::Error::ContinuationUnavailable | fdu_core::Error::ContinuationStale { .. } => {
            ContinuationUnavailableError::new_err(error.to_string())
        }
        fdu_core::Error::ChangeCursorUnavailable { .. } => {
            ChangeCursorUnavailableError::new_err(error.to_string())
        }
        // A poisoned index belongs with the lifecycle and journal poison beside it: after a
        // panic under the index write guard, every operation on this root returns it.
        fdu_core::Error::ContinuationIdentityExhausted
        | fdu_core::Error::OpenedIdentityExhausted
        | fdu_core::Error::OpenedJournalPoisoned
        | fdu_core::Error::OpenedLifecyclePoisoned
        | fdu_core::Error::IndexLockPoisoned
        | fdu_core::Error::OpenedWorkerPanicked { .. }
        | fdu_core::Error::OpenedWorkerFailed { .. }
        | fdu_core::Error::OpenedWorkerSpawn { .. } => OpenedIndexError::new_err(error.to_string()),
        fdu_core::Error::UnsupportedFlatSelection | fdu_core::Error::TreeDepthZero => {
            PyValueError::new_err(error.to_string())
        }
        other => super::to_py_err(other),
    }
}

fn required<'py>(dict: &Bound<'py, PyDict>, key: &str) -> PyResult<Bound<'py, PyAny>> {
    dict.get_item(key)?
        .ok_or_else(|| PyValueError::new_err(format!("missing required field {key:?}")))
}

fn mapping<'py>(value: Bound<'py, PyAny>, label: &str) -> PyResult<Bound<'py, PyDict>> {
    value.cast_into().map_err(|_| PyValueError::new_err(format!("{label} must be a mapping")))
}

fn optional_string(dict: &Bound<'_, PyDict>, key: &str) -> PyResult<Option<String>> {
    match dict.get_item(key)? {
        Some(value) if !value.is_none() => value.extract().map(Some),
        _ => Ok(None),
    }
}

fn optional_strings(dict: &Bound<'_, PyDict>, key: &str) -> PyResult<Option<Vec<String>>> {
    match dict.get_item(key)? {
        Some(value) if !value.is_none() => value.extract().map(Some),
        _ => Ok(None),
    }
}

/// The selection and filter axes one read names, parsed once from a Python mapping.
///
/// Held as owned values because the mapping they came out of is Python's and the request
/// model borrows what it parses; shared across `OpenedIndex`, `Index.report`,
/// `Index.watch`, and `report_once` so the four surfaces never copy-paste argument lists.
#[derive(Default)]
pub(crate) struct SelectionValues {
    pub include: Option<Vec<String>>,
    pub exclude: Option<Vec<String>>,
    pub min_size: Option<String>,
    pub max_size: Option<String>,
    pub since: Option<String>,
    pub since_ns: Option<i64>,
    pub before: Option<String>,
    pub before_ns: Option<i64>,
    pub time: Option<String>,
    pub kind: Option<Vec<String>>,
    pub ignored: Option<String>,
    pub depth: Option<String>,
    pub limit: Option<String>,
    pub breadth: Option<String>,
    pub type_mix: Option<String>,
    pub min_share: Option<String>,
    pub sort: Option<String>,
    pub reverse: bool,
    pub size: Option<String>,
    pub extension_level: Option<String>,
    pub include_ignored_from: bool,
    pub subtree: Option<fdu_core::EntryPath>,
    pub subtree_include_self: bool,
    pub directory_metrics: Option<String>,
    pub ancestor_names: Vec<String>,
    pub logical_extensions: Vec<String>,
    pub terminal_extensions: Vec<String>,
    pub exact_names: Vec<String>,
    pub kind_ids: Vec<String>,
    pub family_ids: Vec<String>,
    pub group_ids: Vec<String>,
}

impl SelectionValues {
    /// Every axis a selection or filter mapping may carry, or none at all when it is absent.
    pub(crate) fn read(dict: Option<&Bound<'_, PyDict>>) -> PyResult<Self> {
        let Some(dict) = dict else {
            return Ok(Self::default());
        };
        let min_size = match dict.get_item("min_size")? {
            Some(value) if !value.is_none() => {
                if let Ok(text) = value.extract::<String>() {
                    Some(text)
                } else {
                    Some(value.extract::<u64>()?.to_string())
                }
            }
            _ => None,
        };
        let max_size = match dict.get_item("max_size")? {
            Some(value) if !value.is_none() => {
                if let Ok(text) = value.extract::<String>() {
                    Some(text)
                } else {
                    Some(value.extract::<u64>()?.to_string())
                }
            }
            _ => None,
        };
        let since_ns =
            super::extract_optional_i64_ns(dict.get_item("since_ns")?.as_ref(), "since")?;
        let before_ns =
            super::extract_optional_i64_ns(dict.get_item("before_ns")?.as_ref(), "before")?;
        let subtree = dict
            .get_item("subtree")?
            .filter(|value| !value.is_none())
            .map(|value| parse_entry_path(&value))
            .transpose()?;
        let subtree_include_self = dict
            .get_item("subtree_include_self")?
            .filter(|value| !value.is_none())
            .map(|value| value.extract::<bool>())
            .transpose()?
            .unwrap_or(false);
        let include_ignored_from = dict
            .get_item("include_ignored_from")?
            .filter(|value| !value.is_none())
            .map(|value| value.extract::<bool>())
            .transpose()?
            .unwrap_or(false);
        let mut logical_extensions =
            optional_strings(dict, "logical_extensions")?.unwrap_or_default();
        let mut terminal_extensions =
            optional_strings(dict, "terminal_extensions")?.unwrap_or_default();
        let mut exact_names = optional_strings(dict, "exact_names")?.unwrap_or_default();
        if let Some(names_any) = dict.get_item("names")?
            && !names_any.is_none()
        {
            let names_list: Bound<'_, PyList> = names_any
                .cast_into()
                .map_err(|_| PyValueError::new_err("names must be a list of predicate objects"))?;
            for item in names_list.iter() {
                let pred = mapping(item, "name predicate")?;
                let kind: String = required(&pred, "kind")?.extract()?;
                let value: String = required(&pred, "value")?.extract()?;
                match kind.as_str() {
                    "logical_extension" => logical_extensions.push(value),
                    "terminal_suffix" => terminal_extensions.push(value),
                    "exact_name" => exact_names.push(value),
                    other => {
                        return Err(PyValueError::new_err(format!(
                            "invalid name predicate kind {other:?}: expected logical_extension, terminal_suffix, or exact_name"
                        )));
                    }
                }
            }
        }
        let kind = match optional_strings(dict, "kind")? {
            Some(values) => Some(values),
            None => optional_strings(dict, "kinds")?,
        };
        Ok(Self {
            include: optional_strings(dict, "include")?,
            exclude: optional_strings(dict, "exclude")?,
            min_size,
            max_size,
            since: optional_string(dict, "since")?,
            since_ns,
            before: optional_string(dict, "before")?,
            before_ns,
            time: optional_string(dict, "time")?,
            kind,
            ignored: optional_string(dict, "ignored")?,
            depth: optional_string(dict, "depth")?,
            limit: optional_string(dict, "limit")?,
            breadth: optional_string(dict, "breadth")?,
            type_mix: optional_string(dict, "type_mix")?,
            min_share: optional_string(dict, "min_share")?,
            sort: optional_string(dict, "sort")?,
            reverse: dict
                .get_item("reverse")?
                .map(|value| value.extract::<bool>())
                .transpose()?
                .unwrap_or(false),
            size: optional_string(dict, "size")?,
            extension_level: optional_string(dict, "extension_level")?,
            include_ignored_from,
            subtree,
            subtree_include_self,
            directory_metrics: optional_string(dict, "directory_metrics")?,
            ancestor_names: optional_strings(dict, "ancestor_names")?.unwrap_or_default(),
            logical_extensions,
            terminal_extensions,
            exact_names,
            kind_ids: optional_strings(dict, "kind_ids")?.unwrap_or_default(),
            family_ids: optional_strings(dict, "family_ids")?.unwrap_or_default(),
            group_ids: optional_strings(dict, "group_ids")?.unwrap_or_default(),
        })
    }
}

/// One opened-root read, built by the one request model.
fn opened_read(
    selection: Option<&Bound<'_, PyDict>>,
    types: Option<Arc<fdu_core::classify::TypeRegistry>>,
    views: Option<Vec<String>>,
    format: Option<&str>,
    words_per_page: u64,
    now: SystemTime,
) -> PyResult<Query> {
    let values = SelectionValues::read(selection)?;
    Ok(super::build_request(
        now,
        super::RequestBasis::Opened(types),
        views,
        format,
        words_per_page,
        values,
    )?
    .query)
}

pub(super) fn parse_filter_for_graph(
    dict: &Bound<'_, PyDict>,
    read_controls: bool,
    types: Option<Arc<fdu_core::classify::TypeRegistry>>,
    now: SystemTime,
) -> PyResult<Filter> {
    let values = SelectionValues::read(Some(dict))?;
    let mut basis = fdu_core::OpenedIndex::basis();
    basis.scope.read_controls = read_controls;
    basis.scope.types = types;
    Ok(super::build_request(
        now,
        super::RequestBasis::Held(&basis),
        Some(vec!["files".to_owned()]),
        None,
        values.include,
        values.exclude,
        values.min_size.as_deref(),
        values.since.as_deref(),
        values.before.as_deref(),
        values.time.as_deref(),
        values.kind,
        values.ignored.as_deref(),
        values.depth.as_deref(),
        values.limit.as_deref(),
        values.breadth.as_deref(),
        values.type_mix.as_deref(),
        values.min_share.as_deref(),
        values.sort.as_deref(),
        values.reverse,
        values.size.as_deref(),
        fdu_core::query::Request::DEFAULTS.words_per_page,
        values.extra,
    )?
    .query
    .selection
    .filter)
}

pub(super) fn build_fresh_graph_request(
    spec: Box<fdu_core::query::RequestSpec<'_>>,
    filter: Option<&Bound<'_, PyDict>>,
    ignored: Option<&str>,
    now: SystemTime,
) -> PyResult<fdu_core::query::Request> {
    let values = SelectionValues::read(filter)?;
    let effective_ignored = match (ignored, values.ignored.as_deref()) {
        (Some(explicit), Some(from_filter))
            if !explicit.trim().eq_ignore_ascii_case(from_filter.trim()) =>
        {
            return Err(PyValueError::new_err(format!(
                "conflicting ignored={explicit:?} and filter.ignored={from_filter:?}"
            )));
        }
        (Some(explicit), _) => Some(explicit),
        (None, Some(from_filter)) => Some(from_filter),
        (None, None) => None,
    };
    super::build_request(
        now,
        super::RequestBasis::Fresh(spec),
        Some(vec!["files".to_owned()]),
        None,
        values.include,
        values.exclude,
        values.min_size.as_deref(),
        values.since.as_deref(),
        values.before.as_deref(),
        values.time.as_deref(),
        values.kind,
        effective_ignored,
        None,
        Some("all"),
        None,
        None,
        None,
        None,
        false,
        values.size.as_deref(),
        fdu_core::query::Request::DEFAULTS.words_per_page,
        values.extra,
    )
}

fn parse_filter(
    dict: Option<&Bound<'_, PyDict>>,
    types: Option<Arc<fdu_core::classify::TypeRegistry>>,
    now: SystemTime,
) -> PyResult<Filter> {
    let Some(dict) = dict else {
        return Ok(Filter::default());
    };
    let mut values = SelectionValues::read(Some(dict))?;
    // `Filter` defaults to `DirectoryMetricBasis::Own` (while `Selection` defaults to
    // `Subtree`), so a raw filter dict omitting `directory_metrics` keeps `Own`.
    if values.directory_metrics.is_none() {
        values.directory_metrics = Some("own".to_owned());
    }
    Ok(super::build_request(
        now,
        super::RequestBasis::Opened(types),
        None,
        None,
        fdu_core::query::Request::DEFAULTS.words_per_page,
        values,
    )?
    .query
    .selection
    .filter)
}

fn parse_scope(dict: &Bound<'_, PyDict>) -> PyResult<EntryScope> {
    let max_depth = match dict.get_item("max_depth")? {
        Some(value) if !value.is_none() => Some(value.extract()?),
        _ => None,
    };
    Ok(EntryScope {
        max_depth,
        follow_symlinks: required(dict, "follow_symlinks")?.extract()?,
        one_filesystem: required(dict, "one_filesystem")?.extract()?,
        hidden_fingerprint: required(dict, "hidden_fingerprint")?.extract()?,
        population: fdu_core::query::IgnoredEntries::parse(
            &required(dict, "population")?.extract::<String>()?,
        )
        .map_err(PyValueError::new_err)?,
        control_fingerprint: required(dict, "control_fingerprint")?.extract()?,
        exclude_special: required(dict, "exclude_special")?.extract()?,
    })
}

fn parse_semantics(dict: &Bound<'_, PyDict>) -> PyResult<SemanticIdentity> {
    Ok(SemanticIdentity {
        ignore_rules_fingerprint: required(dict, "ignore_rules_fingerprint")?.extract()?,
        type_rules_fingerprint: required(dict, "type_rules_fingerprint")?.extract()?,
        reducers_fingerprint: required(dict, "reducers_fingerprint")?.extract()?,
    })
}

fn parse_version(dict: &Bound<'_, PyDict>) -> PyResult<EngineVersion> {
    let raw_session: u64 = required(dict, "session")?.extract()?;
    let session = fdu_core::SessionId::from_opaque(raw_session)
        .ok_or_else(|| PyValueError::new_err("session must be a nonzero integer"))?;
    let scope = mapping(required(dict, "scope")?, "scope")?;
    let semantics = mapping(required(dict, "semantics")?, "semantics")?;
    Ok(EngineVersion {
        session,
        sequence: fdu_core::Clock(required(dict, "sequence")?.extract()?),
        scope: parse_scope(&scope)?,
        semantics: parse_semantics(&semantics)?,
    })
}

fn parse_continuation(dict: &Bound<'_, PyDict>) -> PyResult<ContinuationId> {
    let session = required(dict, "session")?.extract()?;
    let ordinal = required(dict, "ordinal")?.extract()?;
    ContinuationId::from_opaque_parts(session, ordinal)
        .ok_or_else(|| PyValueError::new_err("continuation parts must be nonzero integers"))
}

/// Accept `"all"` or a positive integer for a tree render depth.
///
/// Spelled the way the command line spells `--depth`, so one grammar answers "how deep"
/// everywhere rather than each surface inventing its own.
fn parse_tree_depth(value: &Bound<'_, PyAny>) -> PyResult<fdu_core::query::Bound> {
    if let Ok(text) = value.extract::<String>() {
        if text.eq_ignore_ascii_case("all") {
            return Ok(fdu_core::query::Bound::All);
        }
        return Err(PyValueError::new_err(format!(
            "depth must be \"all\" or a count, got {text:?}"
        )));
    }
    let count: usize = value.extract()?;
    if count == 0 {
        return Err(PyValueError::new_err("depth must be at least one level"));
    }
    Ok(fdu_core::query::Bound::Limit(count))
}

fn parse_page(dict: &Bound<'_, PyDict>) -> PyResult<PageRequest> {
    Ok(PageRequest {
        limit: required(dict, "limit")?.extract()?,
        max_work: required(dict, "max_work")?.extract()?,
    })
}

fn system_time_from_nanos(nanos: i64) -> PyResult<SystemTime> {
    if nanos >= 0 {
        UNIX_EPOCH
            .checked_add(Duration::from_nanos(nanos.unsigned_abs()))
            .ok_or_else(|| PyValueError::new_err("generated_at_ns is outside SystemTime range"))
    } else {
        UNIX_EPOCH
            .checked_sub(Duration::from_nanos(nanos.unsigned_abs()))
            .ok_or_else(|| PyValueError::new_err("generated_at_ns is outside SystemTime range"))
    }
}

fn parse_report(
    dict: &Bound<'_, PyDict>,
    types: Option<Arc<fdu_core::classify::TypeRegistry>>,
) -> PyResult<fdu_core::ReportRequest> {
    let generated_at = system_time_from_nanos(required(dict, "generated_at_ns")?.extract()?)?;
    let selection =
        dict.get_item("selection")?.map(|value| mapping(value, "selection")).transpose()?;
    let views = optional_strings(dict, "views")?;
    let words_per_page = dict
        .get_item("words_per_page")?
        .map(|value| value.extract::<u64>())
        .transpose()?
        .unwrap_or(fdu_core::query::Request::DEFAULTS.words_per_page);
    // Views and the page denominator through the same model as the selection beside them,
    // rather than resolved and refused here: a second copy of a rule agrees today and
    // drifts tomorrow, and this one already said `words_per_page must be positive` where
    // every other route said `invalid words_per_page "0"`.
    let format: Option<String> = optional_string(dict, "format")?;
    let query = opened_read(
        selection.as_ref(),
        types,
        views,
        format.as_deref(),
        words_per_page,
        generated_at,
    )?;
    // The instant this read resolves against, which is also what it reports as its
    // `generated_at`; the wire field keeps its name.
    Ok(fdu_core::ReportRequest::new(query, generated_at, required(dict, "max_work")?.extract()?))
}

pub(super) fn parse_entry_path(value: &Bound<'_, PyAny>) -> PyResult<EntryPath> {
    if let Ok(dict) = value.cast::<PyDict>() {
        if dict.len() != 1 {
            return Err(PyValueError::new_err(
                "entry path mapping must specify exactly one of \"portable\" or \"native\"",
            ));
        }
        let portable = dict.get_item("portable")?;
        let native = dict.get_item("native")?;
        return match (portable, native) {
            (Some(portable), None) => {
                let text: String = portable.extract()?;
                let parsed = PortablePath::parse(&text).map_err(opened_py_err)?;
                Ok(EntryPath::Portable(parsed))
            }
            (None, Some(native)) => Ok(EntryPath::Native(native.extract::<PathBuf>()?)),
            _ => Err(PyValueError::new_err(
                "entry path mapping must specify exactly one of \"portable\" or \"native\"",
            )),
        };
    }
    Ok(EntryPath::Native(value.extract::<PathBuf>()?))
}

fn parse_entry_paths(
    values: &Bound<'_, PyList>,
    limit: usize,
    limit_error: impl FnOnce(usize, usize) -> fdu_core::Error,
) -> PyResult<Vec<EntryPath>> {
    let attempted = values.len();
    if attempted > limit {
        return Err(opened_py_err(limit_error(attempted, limit)));
    }
    values.iter().map(|value| parse_entry_path(&value)).collect()
}

fn parse_row_shape(value: Option<&str>, default: RowShape) -> PyResult<RowShape> {
    match value {
        None => Ok(default),
        Some("compact") => Ok(RowShape::Compact),
        Some("full") => Ok(RowShape::Full),
        Some("compact_with_ignored_from") => Ok(RowShape::CompactWithIgnoredFrom),
        Some("full_with_ignored_from") => Ok(RowShape::FullWithIgnoredFrom),
        Some(other) => Err(PyValueError::new_err(format!(
            "invalid row shape {other:?}: expected compact, full, compact_with_ignored_from, or full_with_ignored_from"
        ))),
    }
}

fn parse_continue_policy(value: Option<&str>) -> PyResult<ContinuePolicy> {
    match value {
        None | Some("fail") => Ok(ContinuePolicy::Fail),
        Some("resume") => Ok(ContinuePolicy::Resume),
        Some(other) => Err(PyValueError::new_err(format!(
            "invalid continue policy {other:?}: expected fail or resume"
        ))),
    }
}

fn parse_change_detail(value: Option<&str>) -> PyResult<ChangeDetail> {
    match value {
        None | Some("commits") => Ok(ChangeDetail::Commits),
        Some("impact") => Ok(ChangeDetail::Impact),
        Some(other) => Err(PyValueError::new_err(format!(
            "invalid change detail {other:?}: expected commits or impact"
        ))),
    }
}

fn parse_projection(
    value: Bound<'_, PyAny>,
    types: Option<Arc<fdu_core::classify::TypeRegistry>>,
    now: SystemTime,
) -> PyResult<ReadProjection> {
    let dict = mapping(value, "projection")?;
    let kind: String = required(&dict, "kind")?.extract()?;
    let path = || required(&dict, "path").and_then(|value| parse_entry_path(&value));
    let page = || {
        let value = mapping(required(&dict, "page")?, "page")?;
        parse_page(&value)
    };
    let include_ignored_from = || -> PyResult<bool> {
        Ok(dict
            .get_item("include_ignored_from")?
            .filter(|value| !value.is_none())
            .map(|value| value.extract::<bool>())
            .transpose()?
            .unwrap_or(false))
    };
    match kind.as_str() {
        "lookup" => Ok(if include_ignored_from()? {
            ReadProjection::lookup_with_ignored_from(path()?)
        } else {
            ReadProjection::lookup(path()?)
        }),
        "lookup_many" => {
            let paths = required(&dict, "paths")?
                .cast_into::<PyList>()
                .map_err(|_| PyTypeError::new_err("lookup_many paths must be a list"))?;
            let parsed =
                parse_entry_paths(&paths, fdu_core::MAX_LOOKUP_PATHS, |attempted, limit| {
                    fdu_core::Error::LookupPathLimit { attempted, limit }
                })?;
            let shape_str = dict
                .get_item("shape")?
                .filter(|value| !value.is_none())
                .map(|value| value.extract::<String>())
                .transpose()?;
            let shape = parse_row_shape(shape_str.as_deref(), RowShape::Full)?;
            Ok(ReadProjection::lookup_many(parsed, shape))
        }
        "rollup" => Ok(ReadProjection::rollup(path()?)),
        "tree" => {
            // Both default to what a caller gets today if they say nothing: one level,
            // everything visible. Making them optional keeps the existing call shape
            // working while the deeper page is opt-in.
            let depth = match dict.get_item("depth")? {
                Some(value) => parse_tree_depth(&value)?,
                None => fdu_core::query::Bound::Limit(1),
            };
            let include_ignored = match dict.get_item("include_ignored")? {
                Some(value) => value.extract::<bool>()?,
                None => true,
            };
            Ok(if include_ignored_from()? {
                ReadProjection::tree_with_ignored_from(path()?, depth, include_ignored, page()?)
            } else {
                ReadProjection::tree(path()?, depth, include_ignored, page()?)
            })
        }
        "flat" => {
            let filter = match dict.get_item("filter")? {
                Some(value) if !value.is_none() => Some(mapping(value, "filter")?),
                _ => dict
                    .get_item("selection")?
                    .filter(|value| !value.is_none())
                    .map(|value| mapping(value, "selection"))
                    .transpose()?,
            };
            let shape_str = dict
                .get_item("shape")?
                .filter(|value| !value.is_none())
                .map(|value| value.extract::<String>())
                .transpose()?;
            let shape = parse_row_shape(shape_str.as_deref(), RowShape::Compact)?;
            Ok(ReadProjection::Flat {
                filter: parse_filter(filter.as_ref(), types, now)?,
                shape,
                page: page()?,
            })
        }
        "aggregate" => {
            let filter = match dict.get_item("filter")? {
                Some(value) if !value.is_none() => Some(mapping(value, "filter")?),
                _ => dict
                    .get_item("selection")?
                    .filter(|value| !value.is_none())
                    .map(|value| mapping(value, "selection"))
                    .transpose()?,
            };
            Ok(ReadProjection::Aggregate {
                filter: parse_filter(filter.as_ref(), types, now)?,
                count_cap: required(&dict, "count_cap")?.extract()?,
                max_work: required(&dict, "max_work")?.extract()?,
            })
        }
        "report" => {
            let request = mapping(required(&dict, "request")?, "report request")?;
            Ok(ReadProjection::Report(parse_report(&request, types)?))
        }
        "continue" => {
            let continuation = mapping(required(&dict, "continuation")?, "continuation")?;
            let policy_str = dict
                .get_item("on_moved")?
                .filter(|value| !value.is_none())
                .map(|value| value.extract::<String>())
                .transpose()?;
            let on_moved = parse_continue_policy(policy_str.as_deref())?;
            Ok(ReadProjection::continue_with_policy(
                parse_continuation(&continuation)?,
                page()?,
                on_moved,
            ))
        }
        "diagnostics" => Ok(ReadProjection::Diagnostics),
        other => Err(PyValueError::new_err(format!(
            "invalid projection kind {other:?}: expected lookup, lookup_many, rollup, tree, flat, aggregate, report, continue, or diagnostics"
        ))),
    }
}

fn parse_projections(
    values: &Bound<'_, PyList>,
    types: Option<&Arc<fdu_core::classify::TypeRegistry>>,
) -> PyResult<Vec<ReadProjection>> {
    let attempted = values.len();
    if attempted > fdu_core::MAX_READ_PROJECTIONS {
        return Err(opened_py_err(fdu_core::Error::ReadProjectionLimit {
            attempted,
            limit: fdu_core::MAX_READ_PROJECTIONS,
        }));
    }
    let now = SystemTime::now();
    values.iter().map(|value| parse_projection(value, types.cloned(), now)).collect()
}

fn source_label(value: Source) -> &'static str {
    match value {
        Source::Scanned => "scanned",
        Source::Revalidated => "revalidated",
        Source::JournalScoped => "journal_scoped",
        Source::Cached => "cached",
    }
}

fn freshness_label(value: Freshness) -> &'static str {
    match value {
        Freshness::Fresh => "fresh",
        Freshness::Reconciling => "reconciling",
        Freshness::Stale => "stale",
        Freshness::Partial => "partial",
    }
}

fn phase_label(value: LifecyclePhase) -> &'static str {
    match value {
        LifecyclePhase::Discovering => "discovering",
        LifecyclePhase::Reconciling => "reconciling",
        LifecyclePhase::Ready => "ready",
        LifecyclePhase::Watching => "watching",
        LifecyclePhase::Stopped => "stopped",
        LifecyclePhase::Failed => "failed",
    }
}

fn coverage_reason_label(value: CoverageReason) -> &'static str {
    match value {
        CoverageReason::Building => "building",
        CoverageReason::Budget => "budget",
        CoverageReason::Cancelled => "cancelled",
        CoverageReason::Inaccessible => "inaccessible",
        CoverageReason::Failed => "failed",
    }
}

fn impact_domain_label(value: ImpactDomain) -> &'static str {
    match value {
        ImpactDomain::Topology => "topology",
        ImpactDomain::Metadata => "metadata",
        ImpactDomain::Classification => "classification",
        ImpactDomain::Aggregates => "aggregates",
        ImpactDomain::Content => "content",
        ImpactDomain::State => "state",
    }
}

fn invalidation_reason_label(value: fdu_core::InvalidateReason) -> &'static str {
    match value {
        fdu_core::InvalidateReason::WatchOverflow => "watch_overflow",
        fdu_core::InvalidateReason::UnpairedRename => "unpaired_rename",
        fdu_core::InvalidateReason::WatchSetupRace => "watch_setup_race",
        fdu_core::InvalidateReason::WatchRegistrationFailed => "watch_registration_failed",
        fdu_core::InvalidateReason::PeriodicSweep => "periodic_sweep",
        fdu_core::InvalidateReason::VerificationFailed => "verification_failed",
        fdu_core::InvalidateReason::UnknownAncestry => "unknown_ancestry",
        fdu_core::InvalidateReason::WatchContention => "watch_contention",
        fdu_core::InvalidateReason::Requested => "requested",
        fdu_core::InvalidateReason::ControlPopulationChanged => "control_population_changed",
    }
}

fn entry_kind_label(value: EntryKind) -> &'static str {
    super::entry_kind_label(value)
}

fn limited_projection_label(value: LimitedProjection) -> &'static str {
    match value {
        LimitedProjection::Tree => "tree",
        LimitedProjection::Flat => "flat",
        LimitedProjection::Report => "report",
        LimitedProjection::Aggregate => "aggregate",
    }
}

fn scope_dict(py: Python<'_>, scope: EntryScope) -> PyResult<Bound<'_, PyDict>> {
    let out = PyDict::new(py);
    out.set_item("max_depth", scope.max_depth)?;
    out.set_item("follow_symlinks", scope.follow_symlinks)?;
    out.set_item("one_filesystem", scope.one_filesystem)?;
    out.set_item("hidden_fingerprint", scope.hidden_fingerprint)?;
    out.set_item("population", scope.population.label())?;
    out.set_item("control_fingerprint", scope.control_fingerprint)?;
    out.set_item("exclude_special", scope.exclude_special)?;
    Ok(out)
}

fn semantics_dict(py: Python<'_>, semantics: SemanticIdentity) -> PyResult<Bound<'_, PyDict>> {
    let out = PyDict::new(py);
    out.set_item("ignore_rules_fingerprint", semantics.ignore_rules_fingerprint)?;
    out.set_item("type_rules_fingerprint", semantics.type_rules_fingerprint)?;
    out.set_item("reducers_fingerprint", semantics.reducers_fingerprint)?;
    Ok(out)
}

fn version_dict(py: Python<'_>, version: EngineVersion) -> PyResult<Bound<'_, PyDict>> {
    let out = PyDict::new(py);
    out.set_item("session", version.session.opaque())?;
    out.set_item("sequence", version.sequence.0)?;
    out.set_item("scope", scope_dict(py, version.scope)?)?;
    out.set_item("semantics", semantics_dict(py, version.semantics)?)?;
    Ok(out)
}

fn continuation_dict(py: Python<'_>, continuation: ContinuationId) -> PyResult<Bound<'_, PyDict>> {
    let (session, ordinal) = continuation.opaque_parts();
    let out = PyDict::new(py);
    out.set_item("session", session)?;
    out.set_item("ordinal", ordinal)?;
    Ok(out)
}

fn scan_scope_dict(py: Python<'_>, scope: fdu_core::ScanScope) -> PyResult<Bound<'_, PyDict>> {
    let out = PyDict::new(py);
    out.set_item("max_depth", scope.max_depth)?;
    out.set_item("follow_symlinks", scope.follow_symlinks)?;
    out.set_item("one_filesystem", scope.one_filesystem)?;
    out.set_item("hidden_fingerprint", scope.hidden_fingerprint)?;
    out.set_item("population", scope.population.label())?;
    out.set_item("exclude_special", scope.exclude_special)?;
    out.set_item("ignore_rules_fingerprint", scope.ignore_rules_fingerprint)?;
    out.set_item("type_rules_fingerprint", scope.type_rules_fingerprint)?;
    out.set_item("reducers_fingerprint", scope.reducers_fingerprint)?;
    Ok(out)
}

fn coverage_dict(py: Python<'_>, coverage: Coverage) -> PyResult<Bound<'_, PyDict>> {
    let out = PyDict::new(py);
    match coverage {
        Coverage::Complete => {
            out.set_item("kind", "complete")?;
            out.set_item("reason", py.None())?;
        }
        Coverage::Partial(reason) => {
            out.set_item("kind", "partial")?;
            out.set_item("reason", coverage_reason_label(reason))?;
        }
    }
    Ok(out)
}

fn observation_dict(py: Python<'_>, observation: ObservationState) -> PyResult<Bound<'_, PyDict>> {
    let out = PyDict::new(py);
    match observation {
        ObservationState::Disabled => {
            out.set_item("kind", "disabled")?;
            out.set_item("reason", py.None())?;
        }
        ObservationState::Starting => {
            out.set_item("kind", "starting")?;
            out.set_item("reason", py.None())?;
        }
        ObservationState::Active => {
            out.set_item("kind", "active")?;
            out.set_item("reason", py.None())?;
        }
        ObservationState::Unavailable { reason } => {
            out.set_item("kind", "unavailable")?;
            out.set_item("reason", reason.as_str())?;
        }
        _ => {
            out.set_item("kind", "unavailable")?;
            out.set_item("reason", "provider_failure")?;
        }
    }
    Ok(out)
}

fn state_dict(py: Python<'_>, state: IndexState) -> PyResult<Bound<'_, PyDict>> {
    let out = PyDict::new(py);
    out.set_item("phase", phase_label(state.phase))?;
    out.set_item("coverage", coverage_dict(py, state.coverage)?)?;
    out.set_item("freshness", freshness_label(state.freshness))?;
    out.set_item("source", source_label(state.source))?;
    out.set_item("observation", observation_dict(py, state.observation)?)?;
    let progress = PyDict::new(py);
    progress.set_item("files_retained", state.progress.files_retained)?;
    progress.set_item("directories_complete", state.progress.directories_complete)?;
    out.set_item("progress", progress)?;
    let issues = PyDict::new(py);
    issues.set_item("retained", state.issues.retained)?;
    issues.set_item("omitted", state.issues.omitted)?;
    out.set_item("issues", issues)?;
    Ok(out)
}

fn work_dict(py: Python<'_>, work: Work) -> PyResult<Bound<'_, PyDict>> {
    let out = PyDict::new(py);
    out.set_item("observations", work.observations)?;
    out.set_item("unchanged", work.unchanged)?;
    out.set_item("stale", work.stale)?;
    out.set_item("resource_refused", work.resource_refused)?;
    out.set_item("rows_visited", work.rows_visited)?;
    out.set_item("rows_returned", work.rows_returned)?;
    out.set_item("maintained_index_work", work.maintained_index_work)?;
    out.set_item("commits_visited", work.commits_visited)?;
    out.set_item("commits_returned", work.commits_returned)?;
    out.set_item("directories_read", work.directories_read)?;
    out.set_item("entries_visited", work.entries_visited)?;
    out.set_item("files_visited", work.files_visited)?;
    out.set_item("bytes_visited", work.bytes_visited)?;
    Ok(out)
}

fn attrs_dict(py: Python<'_>, attrs: fdu_core::Attrs) -> PyResult<Bound<'_, PyDict>> {
    let out = PyDict::new(py);
    out.set_item("size", attrs.size)?;
    out.set_item("allocated", attrs.allocated)?;
    out.set_item("mtime_ns", attrs.mtime_ns)?;
    out.set_item("ctime_ns", attrs.ctime_ns)?;
    out.set_item("inode", attrs.inode)?;
    out.set_item("dev", attrs.dev)?;
    Ok(out)
}

fn rollup_summary_dict(py: Python<'_>, rollup: RollUpSummary) -> PyResult<Bound<'_, PyDict>> {
    let out = PyDict::new(py);
    out.set_item("files", rollup.files)?;
    out.set_item("dirs", rollup.dirs)?;
    out.set_item("symlinks", rollup.symlinks)?;
    out.set_item("others", rollup.others)?;
    out.set_item("incomplete_dirs", rollup.incomplete_dirs)?;
    out.set_item("bytes", rollup.bytes)?;
    out.set_item("allocated", rollup.allocated)?;
    out.set_item("newest_mtime_ns", rollup.newest_mtime_ns)?;
    out.set_item("newest_changed_ns", rollup.newest_changed_ns)?;
    Ok(out)
}

fn ignored_from_py(py: Python<'_>, value: Option<IgnoredFrom>) -> PyResult<Bound<'_, PyAny>> {
    match value {
        None => Ok(py.None().into_bound(py)),
        Some(IgnoredFrom::NotIgnored) => Ok("not_ignored".into_pyobject(py)?.into_any()),
        Some(IgnoredFrom::Depth(depth)) => Ok(depth.into_pyobject(py)?.into_any()),
        Some(_) => Ok("unknown".into_pyobject(py)?.into_any()),
    }
}

fn partition_rollup_dict(
    py: Python<'_>,
    rollup: fdu_core::PartitionRollUpSummary,
) -> PyResult<Bound<'_, PyDict>> {
    let out = PyDict::new(py);
    out.set_item("all", rollup_summary_dict(py, rollup.all)?)?;
    out.set_item("unignored", rollup_summary_dict(py, rollup.unignored)?)?;
    Ok(out)
}

/// One retained entry as the positional tuple `fdu.opened._entry` decodes.
///
/// A row is the one value a read returns in bulk, so it crosses as nested tuples in
/// field order rather than as three dictionaries of named keys: the package and this
/// module ship in one wheel, so the order is the contract, and `_entry` builds the public
/// dataclasses from it without looking up or re-checking a key. The fields and nesting
/// are `Entry`'s, `Attributes`', `NameClassification`'s, and `PartitionRollUpSummary`'s.
/// Nothing here checks the order: `tests/test_opened_rows.py` does, with a value for every
/// field of a row that no other field has. A roll-up also crosses by name, in
/// `partition_rollup_dict` for the `RollUp` projection, so a field added to `RollUpSummary`
/// belongs in both.
fn entry_row<'py>(py: Python<'py>, entry: &EntryValue) -> PyResult<Bound<'py, PyAny>> {
    let attrs = entry.attrs;
    let classification = entry.classification.as_ref().map(|classification| {
        (
            classification.logical_extension(),
            classification.canonical_extension(),
            classification.kind_id(),
            classification.family_id(),
            classification.group_id(),
            classification.content_family().as_str(),
        )
    });
    let summary = |rollup: RollUpSummary| {
        (
            rollup.files,
            rollup.dirs,
            rollup.bytes,
            rollup.allocated,
            rollup.newest_mtime_ns,
            rollup.newest_changed_ns,
            rollup.symlinks,
            rollup.others,
            rollup.incomplete_dirs,
        )
    };
    let rollup = entry.rollup.map(|rollup| (summary(rollup.all), summary(rollup.unignored)));
    let ignored_from = ignored_from_py(py, entry.ignored_from)?;
    let row = (
        entry.path.as_os_str(),
        entry.portable_path.as_str(),
        entry_kind_label(entry.kind),
        (attrs.size, attrs.allocated, attrs.mtime_ns, attrs.ctime_ns, attrs.inode, attrs.dev),
        entry.ignored,
        classification,
        rollup,
        entry.children_complete,
        ignored_from,
    );
    Ok(row.into_pyobject(py)?.into_any())
}

fn issue_dict<'py>(py: Python<'py>, issue: &Issue) -> PyResult<Bound<'py, PyDict>> {
    let out = PyDict::new(py);
    out.set_item("kind", issue.kind.as_str())?;
    out.set_item("path", issue.path.as_ref().map(|path| path.as_os_str()))?;
    out.set_item("message", &issue.message)?;
    out.set_item("os_error", issue.os_error)?;
    Ok(out)
}

fn impact_dict<'py>(py: Python<'py>, impact: &Impact) -> PyResult<Bound<'py, PyDict>> {
    let out = PyDict::new(py);
    out.set_item(
        "domains",
        impact.domains.iter().copied().map(impact_domain_label).collect::<Vec<_>>(),
    )?;
    let removed_subtrees: Vec<&str> =
        impact.removed_subtrees.iter().map(PortablePath::as_str).collect();
    let changed_paths: Vec<&str> = impact.changed_paths.iter().map(PortablePath::as_str).collect();
    let ancestor_paths: Vec<&str> =
        impact.ancestor_paths.iter().map(PortablePath::as_str).collect();
    out.set_item("removed_subtrees", removed_subtrees)?;
    out.set_item("changed_paths", changed_paths)?;
    out.set_item("ancestor_paths", ancestor_paths)?;
    out.set_item("all_dirty", impact.all_dirty)?;
    Ok(out)
}

fn control_identity_dict(
    py: Python<'_>,
    identity: fdu_core::control::ControlIdentity,
) -> PyResult<Bound<'_, PyDict>> {
    let out = PyDict::new(py);
    out.set_item("bytes", identity.bytes)?;
    out.set_item("fingerprint", identity.fingerprint)?;
    Ok(out)
}

const fn control_refusal_reason_label(
    reason: fdu_core::control::ControlRefusalReason,
) -> &'static str {
    reason.label()
}

fn effective_change_dict<'py>(
    py: Python<'py>,
    change: &EffectiveChange,
) -> PyResult<Bound<'py, PyDict>> {
    let out = PyDict::new(py);
    match change {
        EffectiveChange::Inserted { path, kind, attrs } => {
            out.set_item("kind", "inserted")?;
            out.set_item("path", path.as_os_str())?;
            out.set_item("entry_kind", entry_kind_label(*kind))?;
            out.set_item("attrs", attrs_dict(py, *attrs)?)?;
        }
        EffectiveChange::Updated { path, kind, previous, current } => {
            out.set_item("kind", "updated")?;
            out.set_item("path", path.as_os_str())?;
            out.set_item("entry_kind", entry_kind_label(*kind))?;
            out.set_item("previous", attrs_dict(py, *previous)?)?;
            out.set_item("current", attrs_dict(py, *current)?)?;
        }
        EffectiveChange::Removed { path, kind, attrs } => {
            out.set_item("kind", "removed")?;
            out.set_item("path", path.as_os_str())?;
            out.set_item("entry_kind", entry_kind_label(*kind))?;
            out.set_item("attrs", attrs_dict(py, *attrs)?)?;
        }
        EffectiveChange::ControlUpdated { path, previous, current } => {
            out.set_item("kind", "control_updated")?;
            out.set_item("path", path.as_os_str())?;
            out.set_item(
                "previous",
                previous.map(|value| control_identity_dict(py, value)).transpose()?,
            )?;
            out.set_item(
                "current",
                current.map(|value| control_identity_dict(py, value)).transpose()?,
            )?;
        }
        EffectiveChange::ControlRefusalUpdated { path, previous, current } => {
            out.set_item("kind", "control_refusal_updated")?;
            out.set_item("path", path.as_os_str())?;
            out.set_item("previous", previous.map(control_refusal_reason_label))?;
            out.set_item("current", current.map(control_refusal_reason_label))?;
        }
        EffectiveChange::Reclassified { path, previous_ignored, current_ignored } => {
            out.set_item("kind", "reclassified")?;
            out.set_item("path", path.as_os_str())?;
            out.set_item("previous_ignored", previous_ignored)?;
            out.set_item("current_ignored", current_ignored)?;
        }
        EffectiveChange::Invalidated { path, reason } => {
            out.set_item("kind", "invalidated")?;
            out.set_item("path", path.as_os_str())?;
            out.set_item("reason", invalidation_reason_label(*reason))?;
        }
    }
    Ok(out)
}

fn transition_dict<'py>(
    py: Python<'py>,
    transition: &StateTransition,
) -> PyResult<Bound<'py, PyDict>> {
    let out = PyDict::new(py);
    match transition {
        StateTransition::Freshness { path, previous, current } => {
            out.set_item("kind", "freshness")?;
            out.set_item("path", path.as_os_str())?;
            out.set_item("previous", freshness_label(*previous))?;
            out.set_item("current", freshness_label(*current))?;
        }
        StateTransition::Verified { path } => {
            out.set_item("kind", "verified")?;
            out.set_item("path", path.as_os_str())?;
        }
        StateTransition::DirectoryComplete { path } => {
            out.set_item("kind", "directory_complete")?;
            out.set_item("path", path.as_os_str())?;
        }
        StateTransition::DirectoryIncomplete { path } => {
            out.set_item("kind", "directory_incomplete")?;
            out.set_item("path", path.as_os_str())?;
        }
        StateTransition::IndexState { previous, current } => {
            out.set_item("kind", "index_state")?;
            out.set_item("previous", state_dict(py, *previous)?)?;
            out.set_item("current", state_dict(py, *current)?)?;
        }
    }
    Ok(out)
}

fn commit_dict<'py>(py: Python<'py>, commit: &fdu_core::Commit) -> PyResult<Bound<'py, PyDict>> {
    let out = PyDict::new(py);
    out.set_item("sequence", commit.clock.0)?;
    let changes = PyList::empty(py);
    for change in &commit.changes {
        changes.append(effective_change_dict(py, change)?)?;
    }
    out.set_item("changes", changes)?;
    out.set_item("impact", impact_dict(py, &commit.impact)?)?;
    let transitions = PyList::empty(py);
    for transition in &commit.state {
        transitions.append(transition_dict(py, transition)?)?;
    }
    out.set_item("state", transitions)?;
    out.set_item("work", work_dict(py, commit.work)?)?;
    Ok(out)
}

fn tree_page_dict<'py>(py: Python<'py>, page: &fdu_core::TreePage) -> PyResult<Bound<'py, PyDict>> {
    let out = PyDict::new(py);
    out.set_item("directory", entry_row(py, &page.directory)?)?;
    let rows = PyList::empty(py);
    for row in &page.rows {
        rows.append(entry_row(py, row)?)?;
    }
    out.set_item("rows", rows)?;
    out.set_item("next", page.next.map(|value| continuation_dict(py, value)).transpose()?)?;
    out.set_item("complete", page.complete)?;
    out.set_item("first_version", version_dict(py, page.first_version)?)?;
    out.set_item("page_version", version_dict(py, page.page_version)?)?;
    out.set_item("mixed_versions", page.mixed_versions)?;
    Ok(out)
}

fn flat_page_dict<'py>(py: Python<'py>, page: &fdu_core::FlatPage) -> PyResult<Bound<'py, PyDict>> {
    let out = PyDict::new(py);
    let rows = PyList::empty(py);
    for row in &page.rows {
        rows.append(entry_row(py, row)?)?;
    }
    out.set_item("rows", rows)?;
    out.set_item("next", page.next.map(|value| continuation_dict(py, value)).transpose()?)?;
    out.set_item("first_version", version_dict(py, page.first_version)?)?;
    out.set_item("page_version", version_dict(py, page.page_version)?)?;
    out.set_item("mixed_versions", page.mixed_versions)?;
    Ok(out)
}

fn diagnostics_dict<'py>(
    py: Python<'py>,
    diagnostics: &ReadDiagnostics,
) -> PyResult<Bound<'py, PyDict>> {
    let out = PyDict::new(py);
    out.set_item("root", diagnostics.root.as_os_str())?;
    out.set_item("scope", scan_scope_dict(py, diagnostics.scope)?)?;
    out.set_item("entries", diagnostics.entries)?;
    let issues = PyList::empty(py);
    for issue in &diagnostics.issues {
        issues.append(issue_dict(py, issue)?)?;
    }
    out.set_item("issues", issues)?;
    out.set_item("controls", control_observation_dict(py, &diagnostics.controls)?)?;
    Ok(out)
}

/// The same shape a report's JSON `ignore_rules` field carries.
pub(crate) fn control_observation_dict<'py>(
    py: Python<'py>,
    observation: &fdu_core::control::ControlObservation,
) -> PyResult<Bound<'py, PyDict>> {
    let out = PyDict::new(py);
    let limits = PyDict::new(py);
    limits.set_item("budget", observation.limits.budget)?;
    limits.set_item("line_limit", observation.limits.line_limit)?;
    out.set_item("limits", limits)?;
    out.set_item("applied", observation.applied)?;
    out.set_item("rules", observation.rules)?;
    out.set_item("refused", observation.refused)?;
    let refusals = PyList::empty(py);
    for refusal in &observation.refusals {
        let item = PyDict::new(py);
        item.set_item("path", refusal.path.as_os_str())?;
        item.set_item("reason", refusal.reason.label())?;
        refusals.append(item)?;
    }
    out.set_item("refusals", refusals)?;
    Ok(out)
}

fn lookup_result_dict<'py>(
    py: Python<'py>,
    knowledge: &Knowledge<EntryValue>,
) -> PyResult<Bound<'py, PyDict>> {
    let out = PyDict::new(py);
    match knowledge {
        Knowledge::Present(entry) => {
            out.set_item("knowledge", "present")?;
            out.set_item("value", entry_row(py, entry)?)?;
        }
        Knowledge::Absent => {
            out.set_item("knowledge", "absent")?;
            out.set_item("value", py.None())?;
        }
        Knowledge::Unknown { reason } => {
            out.set_item("knowledge", "unknown")?;
            out.set_item("value", py.None())?;
            out.set_item("reason", coverage_reason_label(*reason))?;
        }
    }
    Ok(out)
}

fn rollup_result_dict<'py>(
    py: Python<'py>,
    knowledge: &Knowledge<fdu_core::PartitionRollUpSummary>,
) -> PyResult<Bound<'py, PyDict>> {
    let out = PyDict::new(py);
    match knowledge {
        Knowledge::Present(rollup) => {
            out.set_item("knowledge", "present")?;
            out.set_item("value", partition_rollup_dict(py, *rollup)?)?;
        }
        Knowledge::Absent => {
            out.set_item("knowledge", "absent")?;
            out.set_item("value", py.None())?;
        }
        Knowledge::Unknown { reason } => {
            out.set_item("knowledge", "unknown")?;
            out.set_item("value", py.None())?;
            out.set_item("reason", coverage_reason_label(*reason))?;
        }
    }
    Ok(out)
}

fn tree_result_dict<'py>(
    py: Python<'py>,
    knowledge: &Knowledge<fdu_core::TreePage>,
) -> PyResult<Bound<'py, PyDict>> {
    let out = PyDict::new(py);
    match knowledge {
        Knowledge::Present(page) => {
            out.set_item("knowledge", "present")?;
            out.set_item("value", tree_page_dict(py, page)?)?;
        }
        Knowledge::Absent => {
            out.set_item("knowledge", "absent")?;
            out.set_item("value", py.None())?;
        }
        Knowledge::Unknown { reason } => {
            out.set_item("knowledge", "unknown")?;
            out.set_item("value", py.None())?;
            out.set_item("reason", coverage_reason_label(*reason))?;
        }
    }
    Ok(out)
}

fn projection_result_dict<'py>(
    py: Python<'py>,
    result: &ProjectionResult,
) -> PyResult<Bound<'py, PyDict>> {
    let out = PyDict::new(py);
    match result {
        ProjectionResult::Lookup(value) => {
            out.set_item("kind", "lookup")?;
            out.set_item("value", lookup_result_dict(py, value)?)?;
        }
        ProjectionResult::LookupMany(values) => {
            out.set_item("kind", "lookup_many")?;
            let items = PyList::empty(py);
            for value in values {
                items.append(lookup_result_dict(py, value)?)?;
            }
            out.set_item("value", items)?;
        }
        ProjectionResult::RollUp(value) => {
            out.set_item("kind", "rollup")?;
            out.set_item("value", rollup_result_dict(py, value)?)?;
        }
        ProjectionResult::Tree(value) => {
            out.set_item("kind", "tree")?;
            out.set_item("value", tree_result_dict(py, value)?)?;
        }
        ProjectionResult::Flat(value) => {
            out.set_item("kind", "flat")?;
            out.set_item("value", flat_page_dict(py, value)?)?;
        }
        ProjectionResult::Aggregate(value) => {
            out.set_item("kind", "aggregate")?;
            let count = PyDict::new(py);
            match value {
                CountResult::Exact(value) => {
                    count.set_item("kind", "exact")?;
                    count.set_item("value", value)?;
                }
                CountResult::AtLeast(value) => {
                    count.set_item("kind", "at_least")?;
                    count.set_item("value", value)?;
                }
            }
            out.set_item("value", count)?;
        }
        ProjectionResult::Report(value) => {
            out.set_item("kind", "report")?;
            let encoded = fdu_core::report_format::render(
                value,
                fdu_core::report_format::Format::Json,
                false,
            )
            .map_err(super::to_py_err)?;
            let wire = py.import("json")?.call_method1("loads", (encoded,))?;
            let report = PyDict::new(py);
            report.set_item("wire", wire)?;
            let renderer = super::PyOneShot { report: value.clone() };
            report.set_item("notes", renderer.notes())?;
            report.set_item("tips", renderer.tips())?;
            report.set_item("warnings", renderer.warnings())?;
            report.set_item("renderer", Py::new(py, renderer)?)?;
            out.set_item("value", report)?;
        }
        ProjectionResult::Diagnostics(value) => {
            out.set_item("kind", "diagnostics")?;
            out.set_item("value", diagnostics_dict(py, value)?)?;
        }
        ProjectionResult::Limit(value) => {
            out.set_item("kind", "limit")?;
            let limit = PyDict::new(py);
            limit.set_item("projection", limited_projection_label(value.projection))?;
            limit.set_item("max_work", value.max_work)?;
            limit.set_item("rows_visited", value.rows_visited)?;
            out.set_item("value", limit)?;
        }
        ProjectionResult::Refused(refusal) => {
            out.set_item("kind", "refused")?;
            let value = PyDict::new(py);
            match refusal {
                ProjectionRefusal::NotADirectory { path } => {
                    value.set_item("reason", "not_a_directory")?;
                    value.set_item("path", path.as_os_str())?;
                }
                ProjectionRefusal::ContinuationRecordLimit { attempted, limit } => {
                    value.set_item("reason", "continuation_record_limit")?;
                    value.set_item("attempted", attempted)?;
                    value.set_item("limit", limit)?;
                }
                ProjectionRefusal::ContinuationUnavailable => {
                    value.set_item("reason", "continuation_unavailable")?;
                }
            }
            out.set_item("value", value)?;
        }
        // A later result answers only a later projection, which `parse_projection` must
        // learn to build before Python can ask for it, so no read reaches this arm until
        // then. If one does, it raises rather than returning a result Python cannot type.
        _ => {
            return Err(OpenedIndexError::new_err(
                "the engine returned a projection result this binding does not decode",
            ));
        }
    }
    Ok(out)
}

fn read_response_dict<'py>(
    py: Python<'py>,
    response: &ReadResponse,
) -> PyResult<Bound<'py, PyDict>> {
    let out = PyDict::new(py);
    out.set_item("version", version_dict(py, response.version)?)?;
    out.set_item("state", state_dict(py, response.state)?)?;
    let results = PyList::empty(py);
    for result in &response.results {
        results.append(projection_result_dict(py, result)?)?;
    }
    out.set_item("results", results)?;
    out.set_item("work", work_dict(py, response.work)?)?;
    out.set_item("change_cursor", version_dict(py, response.change_cursor)?)?;
    Ok(out)
}

fn change_poll_dict<'py>(py: Python<'py>, poll: &ChangePoll) -> PyResult<Bound<'py, PyDict>> {
    let out = PyDict::new(py);
    out.set_item("cursor", version_dict(py, poll.cursor)?)?;
    out.set_item("version", version_dict(py, poll.version)?)?;
    out.set_item("head_version", version_dict(py, poll.head_version)?)?;
    out.set_item("state", state_dict(py, poll.state)?)?;
    let outcome = PyDict::new(py);
    match &poll.outcome {
        ChangeOutcome::Changes { commits, impact, .. } => {
            outcome.set_item("kind", "changes")?;
            let items = PyList::empty(py);
            for commit in commits {
                items.append(commit_dict(py, commit)?)?;
            }
            outcome.set_item("commits", items)?;
            outcome.set_item("impact", impact_dict(py, impact)?)?;
        }
        ChangeOutcome::ImpactOnly { first_version, last_version, commit_count, impact, .. } => {
            outcome.set_item("kind", "impact_only")?;
            outcome.set_item("first_version", version_dict(py, *first_version)?)?;
            outcome.set_item("last_version", version_dict(py, *last_version)?)?;
            outcome.set_item("commit_count", *commit_count)?;
            outcome.set_item("impact", impact_dict(py, impact)?)?;
        }
        ChangeOutcome::Idle => {
            outcome.set_item("kind", "idle")?;
        }
        ChangeOutcome::Reset { impact, .. } => {
            outcome.set_item("kind", "reset")?;
            outcome.set_item("impact", impact_dict(py, impact)?)?;
        }
        _ => {
            return Err(OpenedIndexError::new_err(
                "the engine returned a change outcome this binding does not decode",
            ));
        }
    }
    out.set_item("outcome", outcome)?;
    out.set_item("work", work_dict(py, poll.work)?)?;
    Ok(out)
}

fn refresh_result_dict<'py>(
    py: Python<'py>,
    result: &RefreshResult,
) -> PyResult<Bound<'py, PyDict>> {
    let out = PyDict::new(py);
    out.set_item("after", version_dict(py, result.after)?)?;
    out.set_item("version", version_dict(py, result.version)?)?;
    out.set_item("state", state_dict(py, result.state)?)?;
    let accepted: Vec<&Path> = result.accepted.iter().map(PathBuf::as_path).collect();
    out.set_item("accepted", accepted)?;
    let rejected = PyList::empty(py);
    for value in &result.rejected {
        let item = PyDict::new(py);
        item.set_item("path", value.path.as_os_str())?;
        item.set_item("reason", value.reason.as_str())?;
        rejected.append(item)?;
    }
    out.set_item("rejected", rejected)?;
    out.set_item("impact", impact_dict(py, &result.impact)?)?;
    out.set_item("work", work_dict(py, result.work)?)?;
    let issues = PyList::empty(py);
    for issue in &result.issues {
        issues.append(issue_dict(py, issue)?)?;
    }
    out.set_item("issues", issues)?;
    out.set_item("omitted_issues", result.omitted_issues)?;
    Ok(out)
}

/// Native owner for one long-lived fdu root.
///
/// The Python package wraps the dictionaries this class exchanges in immutable public
/// values. The native object itself stores only the shared Rust handle.
#[pyclass(name = "OpenedIndex", module = "fdu._native", frozen)]
pub(super) struct PyOpenedIndex {
    inner: OpenedIndex,
}

/// Ends one blocked change wait without closing the root; see `fdu_core::ChangeCancel`.
#[pyclass(name = "ChangeCancel", module = "fdu._native", frozen)]
pub(super) struct PyChangeCancel {
    inner: ChangeCancel,
}

#[pymethods]
impl PyChangeCancel {
    /// A handle that has not been cancelled.
    #[new]
    fn new() -> Self {
        Self { inner: ChangeCancel::new() }
    }

    /// Stop every poll waiting with this handle, and every later one, from waiting.
    ///
    /// Detached: waking a poll takes its root's journal lock, which a poll holds across an
    /// index read, so a cancel from the event-loop thread could otherwise stall every
    /// Python thread behind a commit.
    fn cancel(&self, py: Python<'_>) {
        py.detach(|| self.inner.cancel());
    }

    /// Whether `cancel` has been called, as `fdu_core::ChangeCancel::is_cancelled`.
    #[getter]
    fn is_cancelled(&self) -> bool {
        self.inner.is_cancelled()
    }
}

#[pymethods]
impl PyOpenedIndex {
    /// Open one root and start progressive discovery.
    #[staticmethod]
    #[pyo3(signature = (
        root,
        *,
        batch_size = None,
        follow_symlinks = false,
        one_filesystem = false,
        prune_hidden = false,
        hidden_allow = None,
        exclude_special = false,
        max_files = None,
        observe = false,
        journal_capacity_bytes = None,
        type_rules = None,
        control_budget = None,
        control_line_limit = None
    ))]
    #[allow(clippy::too_many_arguments, clippy::fn_params_excessive_bools)]
    fn open(
        py: Python<'_>,
        root: PathBuf,
        batch_size: Option<usize>,
        follow_symlinks: bool,
        one_filesystem: bool,
        prune_hidden: bool,
        hidden_allow: Option<Vec<OsString>>,
        exclude_special: bool,
        max_files: Option<u64>,
        observe: bool,
        journal_capacity_bytes: Option<usize>,
        type_rules: Option<String>,
        control_budget: Option<&str>,
        control_line_limit: Option<&str>,
    ) -> PyResult<Self> {
        let allowed = hidden_allow.unwrap_or_default();
        if !prune_hidden && !allowed.is_empty() {
            return Err(PyValueError::new_err(
                "hidden_allow requires prune_hidden=True so the allowlist has a policy to modify",
            ));
        }
        let mut options = OpenOptions::default();
        if let Some(value) = batch_size {
            options.batch_size = value;
        }
        options.follow_symlinks = follow_symlinks;
        options.one_filesystem = one_filesystem;
        options.hidden =
            prune_hidden.then(|| Arc::new(fdu_core::HiddenPolicy::prune_hidden(allowed)));
        options.exclude_special = exclude_special;
        options.budget.max_files = max_files;
        options.observation = observe.then(fdu_core::watch::WatchConfig::default);
        if let Some(value) = journal_capacity_bytes {
            options.journal_capacity_bytes = value;
        }
        options.control_limits = super::parse_control_limits(control_budget, control_line_limit)?;
        let inner = py
            .detach(move || {
                // The document, never a fingerprint beside it: the engine derives the
                // identity it reports from what it parsed. A document that does not parse
                // is an argument error, raised before any discovery starts.
                if let Some(source) = type_rules {
                    options.types =
                        Some(Arc::new(fdu_core::classify::TypeRegistry::from_manifest(&source)?));
                }
                open_planned(&root, options)
            })
            .map_err(opened_py_err)?;
        Ok(Self { inner })
    }

    /// Return one coherent set of fdu-native projections.
    #[pyo3(signature = (projections, *, expected = None))]
    fn read<'py>(
        &self,
        py: Python<'py>,
        projections: &Bound<'py, PyList>,
        expected: Option<&Bound<'py, PyDict>>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let types = self.inner.types();
        let projections = parse_projections(projections, Some(&types))?;
        let expected = expected.map(parse_version).transpose()?;
        let response = py
            .detach(|| self.inner.read(ReadRequest { projections, expected }))
            .map_err(opened_py_err)?;
        read_response_dict(py, &response)
    }

    /// Return the current version and state without requesting a projection.
    fn state<'py>(&self, py: Python<'py>) -> PyResult<Bound<'py, PyDict>> {
        let response =
            py.detach(|| self.inner.read(ReadRequest::default())).map_err(opened_py_err)?;
        read_response_dict(py, &response)
    }

    /// Poll exact commits or folded impact after a previously returned engine version.
    ///
    /// With `cancel`, the wait ends idle when that handle is cancelled.
    #[pyo3(signature = (after, *, timeout_ms = 0, cancel = None, max_commits = None, detail = None))]
    fn changes<'py>(
        &self,
        py: Python<'py>,
        after: &Bound<'py, PyDict>,
        timeout_ms: u64,
        cancel: Option<&Bound<'py, PyChangeCancel>>,
        max_commits: Option<u32>,
        detail: Option<&str>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let after = parse_version(after)?;
        let detail = parse_change_detail(detail)?;
        let mut request =
            ChangeRequest::new(after, Duration::from_millis(timeout_ms)).with_detail(detail);
        if let Some(limit) = max_commits {
            let nonzero = std::num::NonZeroU32::new(limit)
                .ok_or_else(|| PyValueError::new_err("max_commits must be positive"))?;
            request = request.with_max_commits(nonzero);
        }
        // A clone shares the handle's state, so the wait needs no Python reference.
        let cancel = cancel.map(|cancel| cancel.get().inner.clone());
        let poll = py
            .detach(|| match &cancel {
                Some(cancel) => self.inner.changes_cancellable(request, cancel),
                None => self.inner.changes(request),
            })
            .map_err(opened_py_err)?;
        change_poll_dict(py, &poll)
    }

    /// Verify a bounded set of relative paths and return one coherent receipt.
    fn refresh<'py>(
        &self,
        py: Python<'py>,
        paths: &Bound<'py, PyList>,
    ) -> PyResult<Bound<'py, PyDict>> {
        let paths = parse_entry_paths(paths, fdu_core::MAX_REFRESH_PATHS, |attempted, limit| {
            fdu_core::Error::RefreshPathLimit { attempted, limit }
        })?;
        let result = py.detach(move || self.inner.refresh(&paths)).map_err(opened_py_err)?;
        refresh_result_dict(py, &result)
    }

    /// Reorder pending discovery toward a bounded set of relative paths.
    fn prioritize(&self, py: Python<'_>, paths: &Bound<'_, PyList>) -> PyResult<()> {
        let paths = parse_entry_paths(paths, fdu_core::MAX_PRIORITY_PATHS, |attempted, limit| {
            fdu_core::Error::PriorityPathLimit { attempted, limit }
        })?;
        py.detach(move || self.inner.prioritize(&paths)).map_err(opened_py_err)
    }

    /// Cancel and join every worker owned by this handle.
    fn close(&self, py: Python<'_>) -> PyResult<()> {
        py.detach(|| self.inner.close()).map_err(opened_py_err)
    }

    fn __enter__(slf: PyRef<'_, Self>) -> PyRef<'_, Self> {
        slf
    }

    fn __exit__(
        &self,
        py: Python<'_>,
        _exception_type: &Bound<'_, PyAny>,
        _exception: &Bound<'_, PyAny>,
        _traceback: &Bound<'_, PyAny>,
    ) -> PyResult<bool> {
        self.close(py)?;
        Ok(false)
    }
}

/// Validate a canonical portable path string using `fdu_core::PortablePath::parse`.
#[pyfunction]
fn parse_portable_path(value: &str) -> PyResult<String> {
    PortablePath::parse(value).map(PortablePath::into_string).map_err(opened_py_err)
}

/// Decode a validated canonical portable path string back to its unique native relative path.
#[pyfunction]
fn decode_portable_path(value: &str) -> PyResult<PathBuf> {
    PortablePath::parse(value).map(|portable| portable.to_native_path()).map_err(opened_py_err)
}

/// Encode a native relative path to its canonical portable path string.
#[pyfunction]
#[allow(clippy::needless_pass_by_value)]
fn encode_portable_path(path: PathBuf) -> String {
    PortablePath::from_native_path(&path).into_string()
}

/// Register the opened-root class, its typed native errors, and the engine's bounds.
pub(super) fn register(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_class::<PyOpenedIndex>()?;
    module.add_class::<PyChangeCancel>()?;
    module.add_function(wrap_pyfunction!(parse_portable_path, module)?)?;
    module.add_function(wrap_pyfunction!(decode_portable_path, module)?)?;
    module.add_function(wrap_pyfunction!(encode_portable_path, module)?)?;
    // Each bound under the engine's own name and value, so `fdu.opened` states them once
    // and a caller sizes requests from them instead of copying numbers (fdu-bosc).
    module.add("MAX_READ_PROJECTIONS", fdu_core::MAX_READ_PROJECTIONS)?;
    module.add("MAX_LOOKUP_PATHS", fdu_core::MAX_LOOKUP_PATHS)?;
    module.add("MAX_PAGE_ROWS", fdu_core::MAX_PAGE_ROWS)?;
    module.add("MAX_PAGE_WORK", fdu_core::MAX_PAGE_WORK)?;
    module.add("MAX_REPORT_VIEWS", fdu_core::MAX_REPORT_VIEWS)?;
    module.add("DEFAULT_COUNT_CAP", fdu_core::DEFAULT_COUNT_CAP)?;
    module.add("MAX_COUNT_CAP", fdu_core::MAX_COUNT_CAP)?;
    module.add("MAX_CONTINUATIONS", fdu_core::MAX_CONTINUATIONS)?;
    module.add("MAX_CONTINUATION_RECORD_BYTES", fdu_core::MAX_CONTINUATION_RECORD_BYTES)?;
    module.add("MAX_REFRESH_PATHS", fdu_core::MAX_REFRESH_PATHS)?;
    module.add("MAX_PRIORITY_PATHS", fdu_core::MAX_PRIORITY_PATHS)?;
    module.add("MAX_REMOVED_SUBTREES", fdu_core::MAX_REMOVED_SUBTREES)?;
    module.add("MAX_CHANGED_PATHS", fdu_core::MAX_CHANGED_PATHS)?;
    module.add("MAX_ANCESTOR_PATHS", fdu_core::MAX_ANCESTOR_PATHS)?;
    module.add("MAX_RETAINED_ISSUES", fdu_core::MAX_RETAINED_ISSUES)?;
    module.add("MAX_ISSUE_MESSAGE_BYTES", fdu_core::MAX_ISSUE_MESSAGE_BYTES)?;
    module.add("MAX_ISSUE_PATH_BYTES", fdu_core::MAX_ISSUE_PATH_BYTES)?;
    module.add("MIN_JOURNAL_CAPACITY_BYTES", fdu_core::MIN_JOURNAL_CAPACITY_BYTES)?;
    module.add("DEFAULT_JOURNAL_CAPACITY_BYTES", fdu_core::DEFAULT_JOURNAL_CAPACITY_BYTES)?;
    module.add("OpenedIndexError", module.py().get_type::<OpenedIndexError>())?;
    module.add("OpenedIndexClosedError", module.py().get_type::<OpenedIndexClosedError>())?;
    module.add("OpenedIndexStoppedError", module.py().get_type::<OpenedIndexStoppedError>())?;
    module.add("VersionUnavailableError", module.py().get_type::<VersionUnavailableError>())?;
    module.add(
        "ContinuationUnavailableError",
        module.py().get_type::<ContinuationUnavailableError>(),
    )?;
    module.add(
        "ChangeCursorUnavailableError",
        module.py().get_type::<ChangeCursorUnavailableError>(),
    )?;
    module.add("OpenedIndexLimitError", module.py().get_type::<OpenedIndexLimitError>())?;
    // The type PyO3 raises when a native call panics, a `BaseException`, named here so the
    // public package can map it to `OpenedIndexPanicError` (fdu-e0dm).
    module.add("PanicException", module.py().get_type::<pyo3::panic::PanicException>())?;
    Ok(())
}

#[cfg(all(test, not(feature = "extension-module")))]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    struct TestRoot(PathBuf);

    impl TestRoot {
        fn new() -> Self {
            static NEXT: AtomicU64 = AtomicU64::new(1);
            let ordinal = NEXT.fetch_add(1, Ordering::Relaxed);
            let root = std::env::temp_dir()
                .join(format!("fdu-py-opened-{}-{ordinal}", std::process::id()));
            std::fs::create_dir(&root).expect("create test root");
            Self(root)
        }
    }

    impl Drop for TestRoot {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// How long a tiny root may take to finish discovery before a test fails.
    ///
    /// A deadline, not a count of polls: 10,000 `yield_now` calls ran out in well under a
    /// second on a loaded host, failing 14 of 240 runs under six parallel loops. The bound
    /// only decides how long a real failure takes to report, so it is generous.
    const READY_TIMEOUT: Duration = Duration::from_secs(30);

    fn ready(opened: &OpenedIndex) -> ReadResponse {
        let deadline = std::time::Instant::now() + READY_TIMEOUT;
        loop {
            let response = opened.read(ReadRequest::default()).expect("read opened state");
            if response.state.coverage == Coverage::Complete {
                return response;
            }
            assert!(
                std::time::Instant::now() < deadline,
                "tiny opened root did not complete discovery within {READY_TIMEOUT:?}"
            );
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// A panic in a native call reaches Python as the type `register` exports as
    /// `PanicException`, the one `fdu.opened` maps to `OpenedIndexPanicError`: the panic
    /// crosses the same generated trampoline every method of the module does.
    #[test]
    fn a_native_panic_raises_the_exported_panic_type() {
        #[pyfunction]
        fn panics() {
            panic!("injected native panic");
        }

        Python::initialize();
        Python::attach(|py| {
            let module = PyModule::new(py, "panics").expect("module");
            register(&module).expect("register");
            let globals = PyDict::new(py);
            globals.set_item("native", &module).expect("bind module");
            globals
                .set_item("panics", wrap_pyfunction!(panics, &module).expect("wrap"))
                .expect("bind function");
            // Caught in Python: a `PyErr` fetched back into Rust resumes the panic instead.
            py.run(
                c"try:\n    panics()\nexcept BaseException as error:\n    raised = error\n",
                Some(&globals),
                None,
            )
            .expect("the panic is raised as a Python exception");
            let raised = globals.get_item("raised").expect("read").expect("an exception");
            let exported = module.getattr("PanicException").expect("PanicException exported");
            assert!(raised.get_type().is(&exported), "raised {}", raised.get_type());
            assert!(raised.to_string().contains("injected native panic"), "{raised}");
        });
    }

    /// Every request bound the engine refuses with raises `OpenedIndexLimitError`, which
    /// `fdu.opened` re-raises under the same name, as the README promises for every input
    /// bound. The binding maps them by the engine's `Error::is_request_bound`, a match with
    /// no wildcard, so a bound added later raises it too once the engine classifies it,
    /// rather than reaching `to_py_err`'s `RuntimeError` (review B2 on #242). The two
    /// argument errors beside the bounds stay `ValueError`, which `fdu.opened` re-raises as
    /// `InvalidArgumentError`.
    #[test]
    fn every_request_bound_raises_the_limit_error() {
        use fdu_core::Error;
        let bounds = [
            Error::PriorityPathLimit { attempted: 2, limit: 1 },
            Error::RefreshPathLimit { attempted: 2, limit: 1 },
            Error::ReadProjectionLimit { attempted: 2, limit: 1 },
            Error::LookupPathLimit { attempted: 2, limit: 1 },
            Error::PageRowLimit { attempted: 0, limit: 1 },
            Error::PageWorkLimit { attempted: 0, limit: 1 },
            Error::CountCapLimit { attempted: 0, limit: 1 },
            Error::ReportViewLimit { attempted: 2, limit: 1 },
        ];
        let arguments = [
            Error::TreeDepthZero,
            Error::JournalCapacityTooSmall { requested: 1, minimum: 2 },
            Error::InvalidPortablePath {
                input: "a\\b".to_owned(),
                reason: "portable path cannot contain a raw backslash; escape it as %5C",
            },
        ];
        Python::initialize();
        Python::attach(|py| {
            let limit = py.get_type::<OpenedIndexLimitError>();
            for error in bounds {
                assert!(error.is_request_bound(), "{error:?}");
                let message = error.to_string();
                let raised = opened_py_err(error);
                assert!(raised.get_type(py).is(&limit), "{message}: {}", raised.get_type(py));
                assert_eq!(raised.value(py).to_string(), message);
            }
            for error in arguments {
                assert!(!error.is_request_bound(), "{error:?}");
                let raised = opened_py_err(error);
                assert!(raised.get_type(py).is(py.get_type::<PyValueError>()), "{raised}");
            }
        });
    }

    /// Every bound `fdu.opened` re-exports is the engine's constant under the engine's
    /// name: the expected list is written from `fdu_core`, not from `register`, so a bound
    /// registered under another bound's name, or left out, fails here.
    #[test]
    fn every_opened_bound_is_the_engines() {
        let expected: [(&str, u64); 19] = [
            ("DEFAULT_COUNT_CAP", fdu_core::DEFAULT_COUNT_CAP),
            ("DEFAULT_JOURNAL_CAPACITY_BYTES", fdu_core::DEFAULT_JOURNAL_CAPACITY_BYTES as u64),
            ("MAX_ANCESTOR_PATHS", fdu_core::MAX_ANCESTOR_PATHS as u64),
            ("MAX_CHANGED_PATHS", fdu_core::MAX_CHANGED_PATHS as u64),
            ("MAX_CONTINUATIONS", fdu_core::MAX_CONTINUATIONS as u64),
            ("MAX_CONTINUATION_RECORD_BYTES", fdu_core::MAX_CONTINUATION_RECORD_BYTES as u64),
            ("MAX_COUNT_CAP", fdu_core::MAX_COUNT_CAP),
            ("MAX_ISSUE_MESSAGE_BYTES", fdu_core::MAX_ISSUE_MESSAGE_BYTES as u64),
            ("MAX_ISSUE_PATH_BYTES", fdu_core::MAX_ISSUE_PATH_BYTES as u64),
            ("MAX_LOOKUP_PATHS", fdu_core::MAX_LOOKUP_PATHS as u64),
            ("MAX_PAGE_ROWS", fdu_core::MAX_PAGE_ROWS as u64),
            ("MAX_PAGE_WORK", fdu_core::MAX_PAGE_WORK),
            ("MAX_PRIORITY_PATHS", fdu_core::MAX_PRIORITY_PATHS as u64),
            ("MAX_READ_PROJECTIONS", fdu_core::MAX_READ_PROJECTIONS as u64),
            ("MAX_REFRESH_PATHS", fdu_core::MAX_REFRESH_PATHS as u64),
            ("MAX_REMOVED_SUBTREES", fdu_core::MAX_REMOVED_SUBTREES as u64),
            ("MAX_REPORT_VIEWS", fdu_core::MAX_REPORT_VIEWS as u64),
            ("MAX_RETAINED_ISSUES", fdu_core::MAX_RETAINED_ISSUES as u64),
            ("MIN_JOURNAL_CAPACITY_BYTES", fdu_core::MIN_JOURNAL_CAPACITY_BYTES as u64),
        ];
        Python::initialize();
        Python::attach(|py| {
            let module = PyModule::new(py, "bounds").expect("module");
            register(&module).expect("register");
            for (name, value) in expected {
                let exported: u64 = module
                    .getattr(name)
                    .unwrap_or_else(|_| panic!("{name} is not exported"))
                    .extract()
                    .expect("an integer");
                assert_eq!(exported, value, "{name}");
            }
        });
    }

    /// A Python thread cancels a poll that is waiting with the GIL released, and the poll
    /// returns idle long before its timeout. The cancel needs the GIL, so this also proves
    /// the wait released it.
    #[test]
    fn a_python_thread_cancels_a_blocked_change_poll() {
        Python::initialize();
        let root = TestRoot::new();
        let opened = open_planned(&root.0, OpenOptions::default()).expect("open test root");
        let cursor = ready(&opened).change_cursor;

        Python::attach(|py| {
            let index =
                Py::new(py, PyOpenedIndex { inner: opened }).expect("allocate opened class");
            let cancel = Py::new(py, PyChangeCancel::new()).expect("allocate cancel");
            let canceller = cancel.clone_ref(py);
            let worker = std::thread::spawn(move || {
                Python::attach(|py| canceller.bind(py).get().cancel(py));
            });

            let after = version_dict(py, cursor).expect("convert cursor");
            let started = std::time::Instant::now();
            let poll = index
                .borrow(py)
                .changes(py, &after, 600_000, Some(cancel.bind(py)), None, None)
                .expect("cancelled poll");
            assert!(started.elapsed() < Duration::from_secs(60), "the poll waited out its time");
            let outcome = poll
                .get_item("outcome")
                .expect("read outcome")
                .expect("outcome present")
                .cast_into::<PyDict>()
                .expect("outcome mapping");
            assert_eq!(
                outcome
                    .get_item("kind")
                    .expect("read kind")
                    .expect("kind present")
                    .extract::<String>()
                    .expect("kind string"),
                "idle"
            );
            assert!(cancel.bind(py).get().is_cancelled());
            // Joined detached: the canceller re-attaches when its detached cancel returns,
            // so joining it with the GIL held deadlocks whenever this thread took the GIL
            // back first.
            py.detach(move || worker.join()).expect("Python canceller thread");
            index.borrow(py).close(py).expect("close opened index");
        });
    }

    #[test]
    fn blocking_change_poll_releases_the_gil_for_a_python_thread() {
        Python::initialize();
        let root = TestRoot::new();
        std::fs::write(root.0.join("seed.txt"), b"seed").expect("write seed");
        let opened = open_planned(&root.0, OpenOptions::default()).expect("open test root");
        let cursor = ready(&opened).change_cursor;
        let producer = opened.clone();
        let changed_path = root.0.join("changed.txt");

        Python::attach(|py| {
            let index =
                Py::new(py, PyOpenedIndex { inner: opened }).expect("allocate opened class");
            let worker = std::thread::spawn(move || {
                Python::attach(|_| {
                    std::fs::write(changed_path, b"changed").expect("write changed file");
                    producer
                        .refresh(&[EntryPath::native("changed.txt")])
                        .expect("refresh after acquiring the GIL");
                });
            });

            let cursor = version_dict(py, cursor).expect("convert cursor");
            let poll = index
                .borrow(py)
                .changes(py, &cursor, 2_000, None, None, None)
                .expect("poll through Python binding");
            let outcome = poll
                .get_item("outcome")
                .expect("read outcome")
                .expect("outcome present")
                .cast_into::<PyDict>()
                .expect("outcome mapping");
            assert_eq!(
                outcome
                    .get_item("kind")
                    .expect("read kind")
                    .expect("kind present")
                    .extract::<String>()
                    .expect("kind string"),
                "changes"
            );
            py.detach(move || worker.join()).expect("Python producer thread");
            index.borrow(py).close(py).expect("close opened index");
        });
    }
}
