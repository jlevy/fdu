//! Language-extensible graph extraction CLI presentation over `fdu-core`'s writers.

use std::io::Write;
use std::time::SystemTime;

use clap::{ArgMatches, CommandFactory, parser::ValueSource};
use fdu_core::content::AnalysisSet;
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
    "graph_max_file_bytes",
    "scan_depth",
    "one_filesystem",
    "gitignore_budget",
    "gitignore_line_limit",
    "no_gitignore",
    "cache",
    "stale_ok",
    "cache_dir",
    "allow_partial",
    "color",
    "quiet",
];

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

/// Reject options the all-retained projection cannot honor, including explicit
/// defaults. Clap supplies presence, so positional paths are never reinterpreted.
pub(super) fn validate_matches(matches: &ArgMatches, cli: &Cli) -> anyhow::Result<()> {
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
    if kind == "metadata-graph" && (cli.graph_lang.is_some() || cli.graph_max_file_bytes.is_some())
    {
        return Err(usage(&anyhow::anyhow!(
            "--extract=metadata-graph does not accept --graph-lang or --graph-max-file-bytes"
        )));
    }
    let _ = cli.graph_export_options()?;
    Ok(())
}

impl Cli {
    fn graph_export_options(&self) -> anyhow::Result<GraphExportOptions> {
        let include_structure = self.extract.as_deref() == Some("graph");
        if !include_structure {
            return Ok(GraphExportOptions::metadata());
        }
        let supported = StructureRegistry::builtin().supported_languages();
        if supported.is_empty() {
            return Err(usage(&anyhow::anyhow!(
                "--extract=graph requires fdu built with the 'structure' build feature; \
                 use --extract=metadata-graph for metadata only"
            )));
        }
        let mut options = GraphExportOptions::structure();
        if let Some(spec) = self.graph_lang.as_deref() {
            let requested = parse_graph_languages(spec)?;
            for lang in &requested {
                if !supported.contains(lang) {
                    let available: Vec<&str> = supported.iter().map(|l| l.as_str()).collect();
                    return Err(usage(&anyhow::anyhow!(
                        "--graph-lang value '{lang}' is not supported by this build; available: {}",
                        available.join(", ")
                    )));
                }
            }
            options = options.with_languages(requested);
        }
        if let Some(max_bytes) = self.graph_max_file_bytes {
            options =
                options.with_limits(ExtractionLimits::default().with_max_file_bytes(max_bytes));
        }
        Ok(options)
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
        spec.analyze = Some("none");
        spec.read.views = Some("files");
        spec.read.limit = Some("all");
        let request = Request::build(&spec, SystemTime::now(), &AxisNames::FLAGS)
            .map_err(|error| usage(&refused(&error)))?;
        request.validate().map_err(|error| usage(&refused(&error)))?;
        let mut delivery =
            Delivery::new(self.parse_cache_policy().map_err(|error| usage(&error))?, None);
        delivery.cache_dir = fdu_core::default_cache_dir(self.cache_dir.as_deref())?;
        delivery.stale_ok = self.stale_ok;
        delivery.accept_partial = self.allow_partial;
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
            ReportProvenance::of(index, AnalysisSet::NONE, SystemTime::now()).source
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
}
