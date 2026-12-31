//! Machine-readable engine capability descriptor shared by the CLI and Python surfaces.
//!
//! Declares every supported schema version, build feature, graph projection, structure
//! dialect, vocabulary axis, and engine limit from one `fdu-core` source of truth so
//! independent CLI consumers (`fdu --capabilities --format json`) and the Python facade
//! (`contract()`) cannot drift from each other or from the compiled binary.

use std::io::{self, Write};

use crate::cache::{CacheScope, CacheState, ContentState, LeftoverKind, StaleReason};
use crate::content::{ContentUnit, METRICS};
use crate::emit::{Event, JsonSink, Scalar, Shape, Sink, YamlSink};
use crate::engine_contract::{
    DEFAULT_COUNT_CAP, IssueKind, MAX_ANCESTOR_PATHS, MAX_CHANGED_PATHS,
    MAX_CONTINUATION_RECORD_BYTES, MAX_CONTINUATIONS, MAX_COUNT_CAP, MAX_LOOKUP_PATHS,
    MAX_PAGE_ROWS, MAX_PAGE_WORK, MAX_READ_PROJECTIONS, MAX_REMOVED_SUBTREES, MAX_REPORT_VIEWS,
    TimeBasis,
};
use crate::graph::{GRAPH_SCHEMA, GRAPH_SCHEMA_V2};
use crate::opened::{MAX_PRIORITY_PATHS, MAX_REFRESH_PATHS};
use crate::query::{DirectoryMetricBasis, ExtensionLevel, IgnoredEntries, ViewSpec};
use crate::report_format::{
    CACHE_SCHEMA, Format, REPORT_ENVELOPE_VERSION, REPORT_SCHEMA, STREAM_SCHEMA, emit_bool_field,
    emit_str_field, emit_u64_field, report_section_version,
};
use crate::structure::{ExtractionLimits, StructureRegistry};

/// Schema identifier emitted by [`Capabilities::render_json`] and `fdu --capabilities`.
pub const CAPABILITIES_SCHEMA: &str = "fdu.capabilities/1";

/// Schema versions supported by this build.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct SchemaCapabilities {
    /// Active report schema identifier (`fdu.report/15`).
    pub report: &'static str,
    /// Active report envelope schema revision (`15`).
    pub report_envelope_version: u32,
    /// Per-section report schema revisions emitted under `section_versions` (`#251`).
    pub report_section_versions: Vec<(&'static str, u32)>,
    /// Supported graph schema identifiers in ascending revision order.
    pub graph: &'static [&'static str],
    /// Active watch stream schema identifier (`fdu.stream/3`).
    pub stream: &'static str,
    /// Active cache status schema identifier (`fdu.cache/4`).
    pub cache: &'static str,
    /// Active capabilities descriptor schema identifier (`fdu.capabilities/1`).
    pub capabilities: &'static str,
}

/// Optional compile-time build features active in this build.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct BuildFeatureCapabilities {
    /// Native filesystem notification support (`cfg(feature = "watch")`).
    pub watch: bool,
    /// Built-in pure-Rust code-structure extractors (`cfg(feature = "structure")`).
    pub structure: bool,
}

/// Engine limits exposed across opened-root and graph extraction surfaces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct LimitCapabilities {
    /// Maximum projections in one `OpenedIndex::read` request.
    pub max_read_projections: usize,
    /// Maximum relative paths in one `ReadProjection::LookupMany` projection.
    pub max_lookup_paths: usize,
    /// Maximum rows returned by one page projection.
    pub max_page_rows: usize,
    /// Maximum deterministic work units per page projection.
    pub max_page_work: u64,
    /// Maximum views in one opened-root report request.
    pub max_report_views: usize,
    /// Default on-demand count cap.
    pub default_count_cap: u64,
    /// Maximum caller-selected count cap.
    pub max_count_cap: u64,
    /// Maximum retained continuations per opened root.
    pub max_continuations: usize,
    /// Maximum retained bytes per continuation record.
    pub max_continuation_record_bytes: usize,
    /// Maximum paths per `OpenedIndex::refresh` call.
    pub max_refresh_paths: usize,
    /// Maximum paths per `OpenedIndex::prioritize` call.
    pub max_priority_paths: usize,
    /// Maximum prefix tombstones per `Impact`.
    pub max_removed_subtrees: usize,
    /// Maximum exact changed paths per `Impact`.
    pub max_changed_paths: usize,
    /// Maximum aggregate-only ancestor paths per `Impact`.
    pub max_ancestor_paths: usize,
    /// Default code-structure extraction admission limits.
    pub extraction_defaults: ExtractionLimits,
}

/// Authoritative machine-readable descriptor of this `fdu-core` build's capabilities.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct Capabilities {
    /// Capabilities document schema (`fdu.capabilities/1`).
    pub schema: &'static str,
    /// `fdu-core` package version.
    pub core_version: &'static str,
    /// Supported machine-output schema versions.
    pub schemas: SchemaCapabilities,
    /// Compiled optional build features.
    pub build_features: BuildFeatureCapabilities,
    /// Supported graph projection modes (`metadata-graph`, `graph`, `graph-metrics`).
    pub graph_projections: Vec<&'static str>,
    /// Supported graph wire encodings (`json`, `jsonl`).
    pub graph_encodings: &'static [&'static str],
    /// Code-structure dialects registered in [`StructureRegistry::builtin`].
    pub structure_dialects: Vec<&'static str>,
    /// Supported `.gitignore` population modes.
    pub ignore_modes: &'static [&'static str],
    /// Supported cache policies.
    pub cache_policies: &'static [&'static str],
    /// Supported `--analyze` / `analyze` tokens.
    pub analysis: &'static [&'static str],
    /// Supported `--view` / `views` tokens (in canonical order, plus `"full"`).
    pub views: Vec<&'static str>,
    /// Supported report serialization formats.
    pub formats: &'static [&'static str],
    /// Supported filesystem entry kinds.
    pub entry_kinds: &'static [&'static str],
    /// Supported size metrics.
    pub size_metrics: &'static [&'static str],
    /// Supported timestamp clocks.
    pub time_bases: Vec<&'static str>,
    /// Supported opened-root diagnostic issue kinds.
    pub issue_kinds: Vec<&'static str>,
    /// Supported report sort keys (including registered content metrics).
    pub sort_keys: Vec<&'static str>,
    /// Supported cache status/clear scopes.
    pub cache_scopes: &'static [&'static str],
    /// Supported cache entry states.
    pub cache_states: &'static [&'static str],
    /// Supported content sidecar states.
    pub content_states: &'static [&'static str],
    /// Supported per-unit content analyzers.
    pub content_units: Vec<&'static str>,
    /// Supported snapshot staleness reasons.
    pub stale_reasons: &'static [&'static str],
    /// Supported cache leftover classifications.
    pub leftover_kinds: &'static [&'static str],
    /// Supported extension grouping levels.
    pub extension_levels: Vec<&'static str>,
    /// Supported directory size/time metric bases.
    pub directory_metric_bases: Vec<&'static str>,
    /// Engine hard limits and extraction defaults.
    pub limits: LimitCapabilities,
}

impl Capabilities {
    /// Build the authoritative capability descriptor for the running `fdu-core` binary.
    #[must_use]
    pub fn current() -> Self {
        let builtin = StructureRegistry::builtin();
        let structure_dialects: Vec<&'static str> = builtin
            .supported_languages()
            .into_iter()
            .map(crate::structure::StructureLanguage::as_str)
            .collect();
        let mut graph_projections = vec!["metadata-graph"];
        if !structure_dialects.is_empty() {
            graph_projections.push("graph");
        }
        graph_projections.push("graph-metrics");

        let mut views: Vec<&'static str> = ViewSpec::ALL.iter().map(|v| v.label()).collect();
        views.push("full");

        let report_section_versions: Vec<(&'static str, u32)> =
            ViewSpec::ALL.iter().map(|&v| (v.label(), report_section_version(v))).collect();

        let sort_keys: Vec<&'static str> = ["size", "count", "time", "name"]
            .into_iter()
            .chain(METRICS.iter().map(|metric| metric.name))
            .collect();

        Self {
            schema: CAPABILITIES_SCHEMA,
            core_version: env!("CARGO_PKG_VERSION"),
            schemas: SchemaCapabilities {
                report: REPORT_SCHEMA,
                report_envelope_version: REPORT_ENVELOPE_VERSION,
                report_section_versions,
                graph: &[GRAPH_SCHEMA, GRAPH_SCHEMA_V2],
                stream: STREAM_SCHEMA,
                cache: CACHE_SCHEMA,
                capabilities: CAPABILITIES_SCHEMA,
            },
            build_features: BuildFeatureCapabilities {
                watch: cfg!(feature = "watch"),
                structure: cfg!(feature = "structure"),
            },
            graph_projections,
            graph_encodings: &["json", "jsonl"],
            structure_dialects,
            ignore_modes: const {
                &[
                    IgnoredEntries::Include.label(),
                    IgnoredEntries::Exclude.label(),
                    IgnoredEntries::Only.label(),
                ]
            },
            cache_policies: &["auto", "on", "off"],
            analysis: &["none", "lines", "code", "words", "all", "metrics"],
            views,
            formats: Format::ALL,
            entry_kinds: &["file", "dir", "symlink", "other"],
            size_metrics: &["allocated", "apparent"],
            time_bases: TimeBasis::ALL.iter().map(|b| b.label()).collect(),
            issue_kinds: IssueKind::ALL.iter().map(|k| k.as_str()).collect(),
            sort_keys,
            cache_scopes: &CacheScope::LABELS,
            cache_states: &CacheState::LABELS,
            content_states: &ContentState::LABELS,
            content_units: ContentUnit::ALL.iter().map(|u| u.label()).collect(),
            stale_reasons: &StaleReason::LABELS,
            leftover_kinds: &LeftoverKind::LABELS,
            extension_levels: ExtensionLevel::ALL.iter().map(|l| l.label()).collect(),
            directory_metric_bases: DirectoryMetricBasis::ALL.iter().map(|b| b.label()).collect(),
            limits: LimitCapabilities {
                max_read_projections: MAX_READ_PROJECTIONS,
                max_lookup_paths: MAX_LOOKUP_PATHS,
                max_page_rows: MAX_PAGE_ROWS,
                max_page_work: MAX_PAGE_WORK,
                max_report_views: MAX_REPORT_VIEWS,
                default_count_cap: DEFAULT_COUNT_CAP,
                max_count_cap: MAX_COUNT_CAP,
                max_continuations: MAX_CONTINUATIONS,
                max_continuation_record_bytes: MAX_CONTINUATION_RECORD_BYTES,
                max_refresh_paths: MAX_REFRESH_PATHS,
                max_priority_paths: MAX_PRIORITY_PATHS,
                max_removed_subtrees: MAX_REMOVED_SUBTREES,
                max_changed_paths: MAX_CHANGED_PATHS,
                max_ancestor_paths: MAX_ANCESTOR_PATHS,
                extraction_defaults: ExtractionLimits::default(),
            },
        }
    }

    /// Render this descriptor as deterministic pretty-printed JSON.
    #[must_use]
    pub fn render_json(&self) -> String {
        self.render_json_with_cli_version(None)
    }

    /// Render this descriptor as deterministic pretty-printed JSON, optionally attaching
    /// the invoking CLI build version.
    #[must_use]
    pub fn render_json_with_cli_version(&self, cli_version: Option<&str>) -> String {
        let mut sink = JsonSink::pretty();
        self.emit(&mut sink, cli_version);
        let mut out = sink.finish();
        if !out.ends_with('\n') {
            out.push('\n');
        }
        out
    }

    /// Render this descriptor as deterministic YAML, optionally attaching the invoking
    /// CLI build version.
    #[must_use]
    pub fn render_yaml_with_cli_version(&self, cli_version: Option<&str>) -> String {
        let mut sink = YamlSink::new();
        self.emit(&mut sink, cli_version);
        let mut out = sink.finish();
        if !out.ends_with('\n') {
            out.push('\n');
        }
        out
    }

    /// Write this descriptor as JSON to `out`.
    pub fn write_json(&self, out: &mut dyn Write, cli_version: Option<&str>) -> io::Result<()> {
        out.write_all(self.render_json_with_cli_version(cli_version).as_bytes())
    }

    /// Write this descriptor as YAML to `out`.
    pub fn write_yaml(&self, out: &mut dyn Write, cli_version: Option<&str>) -> io::Result<()> {
        out.write_all(self.render_yaml_with_cli_version(cli_version).as_bytes())
    }

    fn emit(&self, sink: &mut impl Sink, cli_version: Option<&str>) {
        sink.event(Event::BeginMap(Shape::Block));
        emit_str_field(sink, "schema", self.schema);
        emit_str_field(sink, "core_version", self.core_version);
        if let Some(cli_version) = cli_version {
            emit_str_field(sink, "cli_version", cli_version);
        }

        sink.event(Event::Key("schemas"));
        sink.event(Event::BeginMap(Shape::Block));
        emit_str_field(sink, "report", self.schemas.report);
        emit_u64_field(
            sink,
            "report_envelope_version",
            u64::from(self.schemas.report_envelope_version),
        );
        sink.event(Event::Key("report_section_versions"));
        sink.event(Event::BeginMap(Shape::Block));
        for &(view, rev) in &self.schemas.report_section_versions {
            emit_u64_field(sink, view, u64::from(rev));
        }
        sink.event(Event::EndMap);
        emit_str_seq(sink, "graph", self.schemas.graph);
        emit_str_field(sink, "stream", self.schemas.stream);
        emit_str_field(sink, "cache", self.schemas.cache);
        emit_str_field(sink, "capabilities", self.schemas.capabilities);
        sink.event(Event::EndMap);

        sink.event(Event::Key("build_features"));
        sink.event(Event::BeginMap(Shape::Block));
        emit_bool_field(sink, "watch", self.build_features.watch);
        emit_bool_field(sink, "structure", self.build_features.structure);
        sink.event(Event::EndMap);

        emit_str_seq(sink, "graph_projections", &self.graph_projections);
        emit_str_seq(sink, "graph_encodings", self.graph_encodings);
        emit_str_seq(sink, "structure_dialects", &self.structure_dialects);
        emit_str_seq(sink, "ignore_modes", self.ignore_modes);
        emit_str_seq(sink, "cache_policies", self.cache_policies);
        emit_str_seq(sink, "analysis", self.analysis);
        emit_str_seq(sink, "views", &self.views);
        emit_str_seq(sink, "formats", self.formats);
        emit_str_seq(sink, "entry_kinds", self.entry_kinds);
        emit_str_seq(sink, "size_metrics", self.size_metrics);
        emit_str_seq(sink, "time_bases", &self.time_bases);
        emit_str_seq(sink, "issue_kinds", &self.issue_kinds);
        emit_str_seq(sink, "sort_keys", &self.sort_keys);
        emit_str_seq(sink, "cache_scopes", self.cache_scopes);
        emit_str_seq(sink, "cache_states", self.cache_states);
        emit_str_seq(sink, "content_states", self.content_states);
        emit_str_seq(sink, "content_units", &self.content_units);
        emit_str_seq(sink, "stale_reasons", self.stale_reasons);
        emit_str_seq(sink, "leftover_kinds", self.leftover_kinds);
        emit_str_seq(sink, "extension_levels", &self.extension_levels);
        emit_str_seq(sink, "directory_metric_bases", &self.directory_metric_bases);

        sink.event(Event::Key("limits"));
        sink.event(Event::BeginMap(Shape::Block));
        emit_u64_field(sink, "max_read_projections", self.limits.max_read_projections as u64);
        emit_u64_field(sink, "max_lookup_paths", self.limits.max_lookup_paths as u64);
        emit_u64_field(sink, "max_page_rows", self.limits.max_page_rows as u64);
        emit_u64_field(sink, "max_page_work", self.limits.max_page_work);
        emit_u64_field(sink, "max_report_views", self.limits.max_report_views as u64);
        emit_u64_field(sink, "default_count_cap", self.limits.default_count_cap);
        emit_u64_field(sink, "max_count_cap", self.limits.max_count_cap);
        emit_u64_field(sink, "max_continuations", self.limits.max_continuations as u64);
        emit_u64_field(
            sink,
            "max_continuation_record_bytes",
            self.limits.max_continuation_record_bytes as u64,
        );
        emit_u64_field(sink, "max_refresh_paths", self.limits.max_refresh_paths as u64);
        emit_u64_field(sink, "max_priority_paths", self.limits.max_priority_paths as u64);
        emit_u64_field(sink, "max_removed_subtrees", self.limits.max_removed_subtrees as u64);
        emit_u64_field(sink, "max_changed_paths", self.limits.max_changed_paths as u64);
        emit_u64_field(sink, "max_ancestor_paths", self.limits.max_ancestor_paths as u64);
        sink.event(Event::Key("extraction_defaults"));
        sink.event(Event::BeginMap(Shape::Block));
        emit_u64_field(
            sink,
            "max_file_bytes",
            self.limits.extraction_defaults.max_file_bytes as u64,
        );
        emit_u64_field(
            sink,
            "max_entities_per_file",
            self.limits.extraction_defaults.max_entities_per_file as u64,
        );
        emit_u64_field(
            sink,
            "max_relations_per_file",
            self.limits.extraction_defaults.max_relations_per_file as u64,
        );
        emit_u64_field(
            sink,
            "max_total_files",
            self.limits.extraction_defaults.max_total_files as u64,
        );
        emit_u64_field(
            sink,
            "max_total_entities",
            self.limits.extraction_defaults.max_total_entities as u64,
        );
        emit_u64_field(
            sink,
            "max_total_relations",
            self.limits.extraction_defaults.max_total_relations as u64,
        );
        sink.event(Event::EndMap);
        sink.event(Event::EndMap);

        sink.event(Event::EndMap);
    }
}

fn emit_str_seq(sink: &mut impl Sink, key: &'static str, values: &[&'static str]) {
    sink.event(Event::Key(key));
    sink.event(Event::BeginSeq(Shape::Inline));
    for &value in values {
        sink.event(Event::Scalar(Scalar::Str(value)));
    }
    sink.event(Event::EndSeq);
}

#[cfg(test)]
mod tests {
    use serde_json::Value;

    use super::*;

    #[test]
    fn capabilities_json_matches_compiled_features_and_schemas() {
        let caps = Capabilities::current();
        let json: Value =
            serde_json::from_str(&caps.render_json_with_cli_version(Some("0.8.1-test")))
                .expect("valid JSON");
        assert_eq!(json["schema"], CAPABILITIES_SCHEMA);
        assert_eq!(json["core_version"], env!("CARGO_PKG_VERSION"));
        assert_eq!(json["cli_version"], "0.8.1-test");
        assert_eq!(json["schemas"]["report"], REPORT_SCHEMA);
        assert_eq!(json["schemas"]["report_envelope_version"], REPORT_ENVELOPE_VERSION);
        assert_eq!(json["schemas"]["graph"], serde_json::json!(["fdu.graph/1", "fdu.graph/2"]));
        assert_eq!(json["schemas"]["stream"], STREAM_SCHEMA);
        assert_eq!(json["schemas"]["cache"], CACHE_SCHEMA);
        assert_eq!(json["build_features"]["watch"], cfg!(feature = "watch"));
        assert_eq!(json["build_features"]["structure"], cfg!(feature = "structure"));
        #[cfg(feature = "structure")]
        {
            assert!(
                json["structure_dialects"]
                    .as_array()
                    .expect("dialects")
                    .iter()
                    .any(|d| d == "lean")
            );
            assert!(
                json["graph_projections"]
                    .as_array()
                    .expect("projections")
                    .iter()
                    .any(|p| p == "graph")
            );
        }
        #[cfg(not(feature = "structure"))]
        {
            assert_eq!(json["structure_dialects"], serde_json::json!([]));
            assert_eq!(
                json["graph_projections"],
                serde_json::json!(["metadata-graph", "graph-metrics"])
            );
        }
        assert_eq!(json["limits"]["max_lookup_paths"], MAX_LOOKUP_PATHS);
        assert_eq!(
            json["limits"]["extraction_defaults"]["max_total_files"],
            ExtractionLimits::default().max_total_files
        );
    }
}
