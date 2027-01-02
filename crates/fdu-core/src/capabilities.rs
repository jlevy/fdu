//! Machine-readable engine capability descriptor shared by the CLI and Python surfaces.
//!
//! Declares supported external schema versions, compiled optional build features, graph
//! extraction modes and dialects, core query vocabularies, and default extraction limits
//! from one `fdu-core` source of truth so independent CLI consumers
//! (`fdu --capabilities --format json|yaml`) and Python callers (`fdu.capabilities()`)
//! cannot drift from each other or from the compiled binary.

use std::io::{self, Write};

use crate::emit::{Event, JsonSink, Scalar, Shape, Sink, YamlSink};
use crate::graph::{GRAPH_SCHEMA, GRAPH_SCHEMA_V2};
use crate::query::{IgnoredEntries, ViewSpec};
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

/// Authoritative machine-readable descriptor of this `fdu-core` build's external capabilities.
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
    /// Valid `--extract=<MODE>` graph extraction modes (`metadata-graph`, and `graph` when
    /// the `structure` build feature is compiled in).
    pub graph_extract_modes: Vec<&'static str>,
    /// Whether single-pass per-file content metrics (`--graph-metrics` / `include_metrics`)
    /// are supported alongside graph exports.
    pub graph_metrics: bool,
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
    /// Default code-structure extraction admission limits.
    pub extraction_defaults: ExtractionLimits,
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
        let mut graph_extract_modes = vec!["metadata-graph"];
        if !structure_dialects.is_empty() {
            graph_extract_modes.push("graph");
        }

        let mut views: Vec<&'static str> = ViewSpec::ALL.iter().map(|v| v.label()).collect();
        views.push("full");

        let report_section_versions: Vec<(&'static str, u32)> =
            ViewSpec::ALL.iter().map(|&v| (v.label(), report_section_version(v))).collect();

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
            graph_extract_modes,
            graph_metrics: true,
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
            extraction_defaults: ExtractionLimits::default(),
        }
    }

    /// Render this descriptor as deterministic pretty-printed JSON.
    #[must_use]
    pub fn render_json(&self) -> String {
        self.render_json_with_cli_version(None)
    }

    /// Render this descriptor as deterministic YAML.
    #[must_use]
    pub fn render_yaml(&self) -> String {
        self.render_yaml_with_cli_version(None)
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

        emit_str_seq(sink, "graph_extract_modes", &self.graph_extract_modes);
        emit_bool_field(sink, "graph_metrics", self.graph_metrics);
        emit_str_seq(sink, "graph_encodings", self.graph_encodings);
        emit_str_seq(sink, "structure_dialects", &self.structure_dialects);
        emit_str_seq(sink, "ignore_modes", self.ignore_modes);
        emit_str_seq(sink, "cache_policies", self.cache_policies);
        emit_str_seq(sink, "analysis", self.analysis);
        emit_str_seq(sink, "views", &self.views);
        emit_str_seq(sink, "formats", self.formats);

        sink.event(Event::Key("extraction_defaults"));
        sink.event(Event::BeginMap(Shape::Block));
        emit_u64_field(sink, "max_file_bytes", self.extraction_defaults.max_file_bytes as u64);
        emit_u64_field(
            sink,
            "max_entities_per_file",
            self.extraction_defaults.max_entities_per_file as u64,
        );
        emit_u64_field(
            sink,
            "max_relations_per_file",
            self.extraction_defaults.max_relations_per_file as u64,
        );
        emit_u64_field(sink, "max_total_files", self.extraction_defaults.max_total_files as u64);
        emit_u64_field(
            sink,
            "max_total_entities",
            self.extraction_defaults.max_total_entities as u64,
        );
        emit_u64_field(
            sink,
            "max_total_relations",
            self.extraction_defaults.max_total_relations as u64,
        );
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
        assert_eq!(json["graph_metrics"], true);
        #[cfg(feature = "structure")]
        {
            assert!(
                json["structure_dialects"]
                    .as_array()
                    .expect("dialects")
                    .iter()
                    .any(|d| d == "lean")
            );
            assert_eq!(json["graph_extract_modes"], serde_json::json!(["metadata-graph", "graph"]));
        }
        #[cfg(not(feature = "structure"))]
        {
            assert_eq!(json["structure_dialects"], serde_json::json!([]));
            assert_eq!(json["graph_extract_modes"], serde_json::json!(["metadata-graph"]));
        }
        assert_eq!(
            json["extraction_defaults"]["max_total_files"],
            ExtractionLimits::default().max_total_files
        );

        // Library `render_json()` omits `cli_version` cleanly.
        let lib_json: Value = serde_json::from_str(&caps.render_json()).expect("valid lib JSON");
        assert!(lib_json.get("cli_version").is_none());
    }

    #[test]
    fn capabilities_yaml_renders_deterministically_and_matches_json_keys() {
        let caps = Capabilities::current();
        let yaml_lib = caps.render_yaml();
        let yaml_cli = caps.render_yaml_with_cli_version(Some("0.8.1-test"));
        assert!(yaml_lib.ends_with('\n'));
        assert!(yaml_cli.ends_with('\n'));
        assert!(yaml_lib.contains("schema: fdu.capabilities/1\n"));
        assert!(!yaml_lib.contains("cli_version:"));
        assert!(yaml_cli.contains("cli_version: \"0.8.1-test\"\n"));
        assert!(yaml_cli.contains("graph_metrics: true\n"));
        // YAML 1.1 boolean tokens (`on`/`off`) must stay quoted so strict YAML parsers
        // preserve strings identically to JSON (`A8`).
        assert!(caps.render_yaml_with_cli_version(Some("on")).contains("cli_version: \"on\"\n"));
        assert!(caps.render_yaml_with_cli_version(Some("off")).contains("cli_version: \"off\"\n"));

        // Verify every top-level key in JSON appears in YAML in the exact same order.
        let json: Value =
            serde_json::from_str(&caps.render_json_with_cli_version(Some("0.8.1-test")))
                .expect("valid JSON");
        let json_keys: Vec<&str> =
            json.as_object().expect("json object").keys().map(String::as_str).collect();
        let yaml_top_keys: Vec<&str> = yaml_cli
            .lines()
            .filter(|line| !line.starts_with(' ') && line.contains(':'))
            .map(|line| line.split(':').next().expect("key"))
            .collect();
        let mut sorted_yaml_keys = yaml_top_keys;
        sorted_yaml_keys.sort_unstable();
        assert_eq!(sorted_yaml_keys, json_keys);

        let mut buf = Vec::new();
        caps.write_yaml(&mut buf, Some("0.8.1-test")).expect("write_yaml");
        assert_eq!(String::from_utf8(buf).expect("utf8"), yaml_cli);
    }
}
