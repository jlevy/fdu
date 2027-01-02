//! Language-extensible graph extraction CLI presentation over `fdu-core`'s writers.

use std::io::Write;
use std::time::SystemTime;

use clap::{ArgMatches, CommandFactory, parser::ValueSource};
use fdu_core::graph::{GraphEncoding, GraphExportOptions};
use fdu_core::query::{
    AxisNames, Delivery, ReportProvenance, ReportSource, Request, RequestSpec, RootsRequest,
};
use fdu_core::report_format;
use fdu_core::structure::{ExtractionLimits, StructureLanguage, StructureRegistry};

use super::{Cli, RunOutcome, STYLE_WARNING, paint, refused, usage, walk_error};

const ALLOWED: &[&str] = &[
    "paths",
    "extract",
    "format",
    "graph_lang",
    "graph_metrics",
    "graph_max_file_bytes",
    "graph_max_files",
    "scan_depth",
    "one_filesystem",
    "gitignore_budget",
    "gitignore_line_limit",
    "no_gitignore",
    "ignored",
    "include",
    "exclude",
    "min_size",
    "max_size",
    "size",
    "since",
    "before",
    "time",
    "kind",
    "subtree",
    "analyze",
    "analysis_workers",
    "cache",
    "stale_ok",
    "cache_dir",
    "allow_partial",
    "color",
    "quiet",
];

const CAPABILITIES_ALLOWED: &[&str] = &["capabilities", "format", "color", "quiet"];

fn graph_encoding(format: &str) -> Option<GraphEncoding> {
    match report_format::Format::parse(format)? {
        report_format::Format::Json => Some(GraphEncoding::Document),
        report_format::Format::Jsonl => Some(GraphEncoding::JsonLines),
        _ => None,
    }
}

fn parse_graph_languages(spec: &str) -> anyhow::Result<Vec<StructureLanguage>> {
    let mut languages = Vec::new();
    for raw in spec.split(',') {
        let token = raw.trim();
        if token.is_empty() {
            continue;
        }
        let lang = StructureLanguage::from_name(token).ok_or_else(|| {
            let allowed: Vec<&str> = StructureLanguage::ALL.iter().map(|l| l.as_str()).collect();
            usage(&anyhow::anyhow!(
                "unknown --graph-lang value '{token}'; expected one of: {}",
                allowed.join(", ")
            ))
        })?;
        if !languages.contains(&lang) {
            languages.push(lang);
        }
    }
    if languages.is_empty() {
        return Err(usage(&anyhow::anyhow!("--graph-lang requires at least one language name")));
    }
    Ok(languages)
}

/// Reject options that `--capabilities` or `--extract=*` cannot honor, including explicit
/// defaults. Clap supplies presence, so positional paths are never reinterpreted.
pub(super) fn validate_matches(matches: &ArgMatches, cli: &Cli) -> anyhow::Result<()> {
    if cli.capabilities {
        let command = Cli::command();
        for argument in command.get_arguments() {
            let id = argument.get_id();
            if matches.value_source(id.as_str()) == Some(ValueSource::CommandLine)
                && !CAPABILITIES_ALLOWED.contains(&id.as_str())
            {
                if id.as_str() == "paths" {
                    return Err(usage(&anyhow::anyhow!("--capabilities does not scan paths")));
                }
                let flag = argument.get_long().unwrap_or(id.as_str());
                return Err(usage(&anyhow::anyhow!("--capabilities does not support --{flag}")));
            }
        }
        if matches.value_source("format") == Some(ValueSource::CommandLine)
            && !matches!(
                report_format::Format::parse(&cli.format),
                Some(report_format::Format::Json | report_format::Format::Yaml)
            )
        {
            return Err(usage(&anyhow::anyhow!(
                "--capabilities requires --format=json or --format=yaml"
            )));
        }
        return Ok(());
    }

    let Some(kind) = cli.extract.as_deref() else {
        return Ok(());
    };
    let command = Cli::command();
    for argument in command.get_arguments() {
        let id = argument.get_id();
        if matches.value_source(id.as_str()) == Some(ValueSource::CommandLine)
            && !ALLOWED.contains(&id.as_str())
        {
            let flag = argument.get_long().unwrap_or(id.as_str());
            return Err(usage(&anyhow::anyhow!("--extract={kind} does not support --{flag}")));
        }
    }
    if matches.value_source("format") == Some(ValueSource::CommandLine)
        && graph_encoding(&cli.format).is_none()
    {
        return Err(usage(&anyhow::anyhow!(
            "--extract={kind} requires --format=json or --format=jsonl"
        )));
    }
    if !cli.graph_metrics {
        if matches.value_source("analyze") == Some(ValueSource::CommandLine) {
            return Err(usage(&anyhow::anyhow!(
                "--analyze with --extract={kind} requires --graph-metrics"
            )));
        }
        if matches.value_source("analysis_workers") == Some(ValueSource::CommandLine) {
            return Err(usage(&anyhow::anyhow!(
                "--workers with --extract={kind} requires --graph-metrics"
            )));
        }
    } else if matches.value_source("analyze") == Some(ValueSource::CommandLine)
        && cli.analyze.trim().eq_ignore_ascii_case("none")
    {
        return Err(usage(&anyhow::anyhow!(
            "--graph-metrics cannot be combined with --analyze=none; choose lines, code, words, all, or metrics"
        )));
    }
    if kind == "metadata-graph"
        && (cli.graph_lang.is_some()
            || cli.graph_max_file_bytes.is_some()
            || cli.graph_max_files.is_some())
    {
        return Err(usage(&anyhow::anyhow!(
            "--extract=metadata-graph does not accept --graph-lang or --graph-max-* limit flags"
        )));
    }
    let _ = cli.graph_export_options()?;
    Ok(())
}

impl Cli {
    fn graph_export_options(&self) -> anyhow::Result<GraphExportOptions> {
        let include_structure = self.extract.as_deref() == Some("graph");
        let mut options = if include_structure {
            let mut opts = GraphExportOptions::structure();
            if let Some(spec) = self.graph_lang.as_deref() {
                opts = opts.with_languages(parse_graph_languages(spec)?);
            }
            let mut limits = ExtractionLimits::default();
            if let Some(max_bytes) = self.graph_max_file_bytes {
                limits = limits.with_max_file_bytes(max_bytes);
            }
            if let Some(max_files) = self.graph_max_files {
                limits = limits.with_total_limits(
                    max_files,
                    limits.max_total_entities,
                    limits.max_total_relations,
                );
            }
            opts.with_limits(limits)
        } else {
            GraphExportOptions::metadata()
        };
        options = options.with_metrics(self.graph_metrics);
        options
            .validate(&StructureRegistry::builtin())
            .map_err(|msg| usage(&anyhow::anyhow!("{msg}")))?;
        Ok(options)
    }

    pub(super) fn run_capabilities(&self, out: &mut dyn Write) -> anyhow::Result<RunOutcome> {
        let caps = fdu_core::Capabilities::current();
        let cli_version = Some(env!("FDU_BUILD_VERSION"));
        match report_format::Format::parse(&self.format) {
            Some(report_format::Format::Yaml) => caps.write_yaml(out, cli_version)?,
            _ => caps.write_json(out, cli_version)?,
        }
        Ok(RunOutcome::Complete)
    }

    pub(super) fn run_graph_extraction(
        &self,
        out: &mut dyn Write,
        diagnostic: &mut dyn Write,
        diagnostic_color: bool,
    ) -> anyhow::Result<RunOutcome> {
        let options = self.graph_export_options()?;
        let encoding = graph_encoding(&self.format).unwrap_or(GraphEncoding::JsonLines);
        let path = self.paths.first().ok_or_else(|| usage(&anyhow::anyhow!("missing PATH")))?;
        let typed = self.typed_values();
        let mut spec = RequestSpec::new(path);
        spec.scan_depth = typed.scan_depth.as_deref();
        spec.one_filesystem = self.one_filesystem;
        spec.read_controls = self.no_gitignore.then_some(false);
        spec.control_budget = self.gitignore_budget.as_deref();
        spec.control_line_limit = self.gitignore_line_limit.as_deref();
        spec.analyze = if self.graph_metrics {
            if self.analyze.trim().eq_ignore_ascii_case("none") {
                Some("metrics")
            } else {
                Some(&self.analyze)
            }
        } else {
            Some("none")
        };
        spec.read.views = Some("files");
        spec.read.limit = Some("all");
        spec.read.include = &self.include;
        spec.read.exclude = &self.exclude;
        spec.read.min_size = self.min_size.as_deref();
        spec.read.max_size = self.max_size.as_deref();
        spec.read.size = Some(&self.size);
        spec.read.since = self.since.as_deref();
        spec.read.before = self.before.as_deref();
        spec.read.time = self.time.as_deref();
        spec.read.kinds = self.kind.as_deref();
        spec.read.ignored = self.ignored.as_deref();
        spec.read.subtree = self.subtree.as_deref();

        let request = Request::build(&spec, SystemTime::now(), &AxisNames::FLAGS)
            .map_err(|error| usage(&refused(&error)))?;
        request.validate().map_err(|error| usage(&refused(&error)))?;
        let content_analysis = request.basis.content;
        let mut delivery =
            Delivery::new(self.parse_cache_policy().map_err(|error| usage(&error))?, None);
        delivery.cache_dir = fdu_core::default_cache_dir(self.cache_dir.as_deref())?;
        delivery.stale_ok = self.stale_ok;
        delivery.accept_partial = self.allow_partial;
        if self.graph_metrics {
            delivery.workers.analysis = self.analysis_workers;
        }
        let request =
            RootsRequest::resolve(&self.paths, request, &delivery).map_err(
                |error| match error {
                    fdu_core::Error::InvalidRequest(refusal) => usage(&refused(&refusal)),
                    other => self.root_error(other),
                },
            )?;
        let mut capture = fdu_core::prepare_capture(&request, &delivery).map_err(walk_error)?;
        let written = capture.write_graph(&options, encoding, out);
        // A broken sink must not abandon any completed root's pending cache write.
        let save_warnings: Vec<String> = capture
            .take_pending_save()
            .join_all()
            .into_iter()
            .map(|failure| format!("warn: {failure}"))
            .collect();
        if written.is_err() {
            for warning in &save_warnings {
                let _ = writeln!(diagnostic, "{}", paint(warning, STYLE_WARNING, diagnostic_color));
            }
        }
        let report = written?;
        let stale_answer = capture.indexes().any(|index| {
            ReportProvenance::of(index, content_analysis, SystemTime::now()).source
                == ReportSource::CacheOnly
        });
        if stale_answer {
            let warning = format!(
                "warn: stale answer: served from the snapshot without filesystem verification; \
                 drop {} for a fresh answer",
                AxisNames::FLAGS.stale_ok
            );
            writeln!(diagnostic, "{}", paint(&warning, STYLE_WARNING, diagnostic_color))?;
        }
        for warning in &save_warnings {
            writeln!(diagnostic, "{}", paint(warning, STYLE_WARNING, diagnostic_color))?;
        }
        diagnostic.flush()?;
        Ok(if report.status.is_complete() || self.allow_partial {
            RunOutcome::Complete
        } else {
            RunOutcome::Partial
        })
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    #[test]
    fn parses_graph_language_list_and_rejects_unknown() {
        let langs = parse_graph_languages("python,ts,rust,lean").expect("valid list");
        assert_eq!(
            langs,
            vec![
                StructureLanguage::Python,
                StructureLanguage::TypeScript,
                StructureLanguage::Rust,
                StructureLanguage::Lean,
            ]
        );
        assert!(parse_graph_languages("cobol").is_err());
    }

    #[test]
    fn metadata_graph_rejects_structure_options() {
        let matches = Cli::command()
            .try_get_matches_from(["fdu", "--extract=metadata-graph", "--graph-lang=rust", "."])
            .expect("clap parse");
        let mut cli = super::super::tests_cli_default();
        cli.extract = Some("metadata-graph".to_owned());
        cli.graph_lang = Some("rust".to_owned());
        assert!(validate_matches(&matches, &cli).is_err());
    }

    #[test]
    fn graph_extraction_streams_valid_json_and_jsonl() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(dir.path().join("hello.txt"), "hi\n").expect("write");
        let mut cli = super::super::tests_cli_default();
        cli.paths = vec![dir.path().to_path_buf()];
        cli.extract = Some("metadata-graph".to_owned());
        cli.format = "json".to_owned();
        let mut out = Vec::new();
        let mut err = Vec::new();
        let outcome = cli.run_graph_extraction(&mut out, &mut err, false).expect("extract");
        assert_eq!(outcome, RunOutcome::Complete);
        let doc: serde_json::Value = serde_json::from_slice(&out).expect("json");
        assert_eq!(doc["schema"], "fdu.graph/1");
    }

    #[test]
    fn graph_extraction_honors_ignored_filters_metrics_and_cumulative_limits() {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(dir.path().join(".gitignore"), "ignored/\n").expect("gitignore");
        fs::create_dir(dir.path().join("ignored")).expect("ignored dir");
        fs::create_dir(dir.path().join("src")).expect("src dir");
        fs::write(dir.path().join("ignored/skip.py"), "def skip(): pass\n").expect("skip");
        fs::write(dir.path().join("src/app.py"), "def app():\n    return 1\n").expect("app");
        fs::write(dir.path().join("src/Spec.hlean"), "def h := 1\n").expect("hlean");

        let mut cli = super::super::tests_cli_default();
        cli.paths = vec![dir.path().to_path_buf()];
        cli.extract = Some("metadata-graph".to_owned());
        cli.format = "json".to_owned();
        cli.ignored = Some("exclude".to_owned());
        cli.include = vec!["*.py".to_owned(), "*.hlean".to_owned()];
        cli.graph_metrics = true;

        let mut out = Vec::new();
        let mut err = Vec::new();
        let outcome = cli.run_graph_extraction(&mut out, &mut err, false).expect("extract v2");
        assert_eq!(outcome, RunOutcome::Complete);
        let doc: serde_json::Value = serde_json::from_slice(&out).expect("json");
        assert_eq!(doc["schema"], "fdu.graph/2");
        assert_eq!(doc["inventory"]["scope"]["population"], "exclude");
        assert_eq!(doc["inventory"]["scope"]["include_metrics"], true);
        let files: Vec<&serde_json::Value> = doc["nodes"]
            .as_array()
            .expect("nodes")
            .iter()
            .filter(|n| n["kind"] == "file")
            .collect();
        assert_eq!(files.len(), 2);
        assert!(files.iter().any(|n| n["portable_path"] == "src/app.py"
            && n["language"] == "python"
            && n["metrics"]["code"]["code_lines"] == 2));
        assert!(files.iter().any(|n| n["portable_path"] == "src/Spec.hlean"
            && n["language"] == "lean"
            && n["metrics"]["lines"]["physical_lines"] == 1));

        // Verify `--graph-max-files` cumulative limit is honored on `--extract=graph` (`A8`).
        #[cfg(feature = "structure")]
        {
            let mut capped_cli = super::super::tests_cli_default();
            capped_cli.paths = vec![dir.path().to_path_buf()];
            capped_cli.extract = Some("graph".to_owned());
            capped_cli.format = "json".to_owned();
            capped_cli.ignored = Some("exclude".to_owned());
            capped_cli.include = vec!["*.py".to_owned(), "*.hlean".to_owned()];
            capped_cli.graph_max_files = Some(1);
            let mut capped_out = Vec::new();
            let mut capped_err = Vec::new();
            let capped_outcome = capped_cli
                .run_graph_extraction(&mut capped_out, &mut capped_err, false)
                .expect("extract capped");
            assert_eq!(capped_outcome, RunOutcome::Partial);
            let capped_doc: serde_json::Value = serde_json::from_slice(&capped_out).expect("json");
            assert_eq!(capped_doc["schema"], "fdu.graph/2");
            assert_eq!(capped_doc["summary"]["coverage"]["admitted_files"], 1);
            assert_eq!(capped_doc["summary"]["coverage"]["capped_files"], 1);
        }
    }

    #[test]
    fn capabilities_prints_scan_free_json_and_yaml_and_refuses_paths() {
        let matches = Cli::command()
            .try_get_matches_from(["fdu", "--capabilities", "--format", "json"])
            .expect("parse");
        let mut cli = super::super::tests_cli_default();
        cli.paths.clear();
        cli.capabilities = true;
        cli.format = "json".to_owned();
        validate_matches(&matches, &cli).expect("valid");
        let mut out = Vec::new();
        let outcome = cli.run_capabilities(&mut out).expect("caps");
        assert_eq!(outcome, RunOutcome::Complete);
        let doc: serde_json::Value = serde_json::from_slice(&out).expect("json");
        assert_eq!(doc["schema"], "fdu.capabilities/1");
        assert_eq!(doc["schemas"]["report"], "fdu.report/15");
        assert_eq!(doc["schemas"]["graph"], serde_json::json!(["fdu.graph/1", "fdu.graph/2"]));
        assert_eq!(doc["graph_metrics"], true);

        let yaml_matches = Cli::command()
            .try_get_matches_from(["fdu", "--capabilities", "--format", "yaml"])
            .expect("parse yaml");
        let mut yaml_cli = super::super::tests_cli_default();
        yaml_cli.paths.clear();
        yaml_cli.capabilities = true;
        yaml_cli.format = "yaml".to_owned();
        validate_matches(&yaml_matches, &yaml_cli).expect("valid yaml");
        let mut yaml_out = Vec::new();
        yaml_cli.run_capabilities(&mut yaml_out).expect("caps yaml");
        let yaml_str = String::from_utf8(yaml_out).expect("utf8");
        assert!(yaml_str.contains("schema: fdu.capabilities/1\n"));
        assert!(yaml_str.contains("graph_metrics: true\n"));

        let bad_matches = Cli::command()
            .try_get_matches_from(["fdu", "--capabilities", "."])
            .expect("parse with path");
        let mut bad_cli = super::super::tests_cli_default();
        bad_cli.capabilities = true;
        assert!(validate_matches(&bad_matches, &bad_cli).is_err());
    }
}
