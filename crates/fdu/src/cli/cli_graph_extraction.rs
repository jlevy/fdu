//! Explicit bulk extraction presentation over the core's streaming writers.

use std::io::Write;
use std::time::SystemTime;

use clap::{ArgMatches, CommandFactory, parser::ValueSource};
use fdu_core::content::AnalysisSet;
use fdu_core::graph::{
    GraphEncoding, PythonAdmissionLimits, PythonCompilerDeclarationWorker, PythonDeclarationWorker,
    PythonSourceProvider,
};
use fdu_core::query::{
    AxisNames, Delivery, ReportProvenance, ReportSource, Request, RequestSpec, RootsRequest,
};
use fdu_core::report_format;

use super::{Cli, RunOutcome, STYLE_WARNING, paint, refused, usage, walk_error};

const ALLOWED: &[&str] = &[
    "paths",
    "extract",
    "format",
    "graph_unit",
    "graph_python_worker",
    "graph_python_compiler",
    "graph_source_bytes",
    "graph_declarations",
    "graph_retained_bytes",
    "graph_retained_files",
    "graph_retained_declarations",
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

enum GraphPythonProvider {
    Declaration(PythonDeclarationWorker),
    Compiled(PythonCompilerDeclarationWorker),
}

impl GraphPythonProvider {
    fn as_provider_mut(&mut self) -> &mut dyn PythonSourceProvider {
        match self {
            Self::Declaration(worker) => worker,
            Self::Compiled(worker) => worker,
        }
    }

    fn startup_refusal(&self) -> Option<&'static str> {
        match self {
            Self::Declaration(worker) => worker.startup_refusal(),
            Self::Compiled(worker) => worker.startup_refusal(),
        }
    }
}

fn graph_encoding(format: &str) -> Option<GraphEncoding> {
    match report_format::Format::parse(format)? {
        report_format::Format::Json => Some(GraphEncoding::Document),
        report_format::Format::Jsonl => Some(GraphEncoding::JsonLines),
        _ => None,
    }
}

/// Reject options the all-retained projection cannot honor, including explicit
/// defaults. Clap supplies presence, so positional paths are never reinterpreted.
pub(super) fn validate_matches(matches: &ArgMatches, cli: &Cli) -> anyhow::Result<()> {
    if cli.extract.is_none() {
        return Ok(());
    }
    let command = Cli::command();
    for argument in command.get_arguments() {
        let id = argument.get_id();
        if matches.value_source(id.as_str()) == Some(ValueSource::CommandLine)
            && !ALLOWED.contains(&id.as_str())
        {
            let flag = argument.get_long().unwrap_or(id.as_str());
            return Err(usage(&anyhow::anyhow!("--extract=graph does not support --{flag}")));
        }
    }
    if matches.value_source("format") == Some(ValueSource::CommandLine)
        && graph_encoding(&cli.format).is_none()
    {
        return Err(usage(&anyhow::anyhow!(
            "--extract=graph requires --format=json or --format=jsonl"
        )));
    }
    cli.graph_projection()?;
    Ok(())
}

impl Cli {
    fn graph_projection(
        &self,
    ) -> anyhow::Result<Option<(std::path::PathBuf, PythonAdmissionLimits)>> {
        if self.graph_unit.is_none() {
            return Ok(None);
        }
        let required = [
            ("--graph-source-bytes", self.graph_source_bytes),
            ("--graph-declarations", self.graph_declarations),
            ("--graph-retained-bytes", self.graph_retained_bytes),
            ("--graph-retained-files", self.graph_retained_files),
            ("--graph-retained-declarations", self.graph_retained_declarations),
        ];
        let mut bounds = Vec::new();
        for (name, value) in required {
            bounds.push(value.ok_or_else(|| {
                usage(&anyhow::anyhow!("--graph-unit=python-declarations requires {name}"))
            })?);
        }
        let worker = self.graph_python_worker.as_ref().ok_or_else(|| {
            usage(&anyhow::anyhow!(
                "--graph-unit=python-declarations requires --graph-python-worker"
            ))
        })?;
        if !worker.is_absolute() {
            return Err(usage(&anyhow::anyhow!("--graph-python-worker must be an absolute path")));
        }
        if self.graph_python_compiler.as_ref().is_some_and(|path| !path.is_absolute()) {
            return Err(usage(&anyhow::anyhow!(
                "--graph-python-compiler must be an absolute path"
            )));
        }
        Ok(Some((
            worker.clone(),
            PythonAdmissionLimits::new(bounds[0], bounds[1], bounds[2], bounds[3], bounds[4]),
        )))
    }

    pub(super) fn run_graph_extraction(
        &self,
        out: &mut dyn Write,
        diagnostic: &mut dyn Write,
        diagnostic_color: bool,
    ) -> anyhow::Result<RunOutcome> {
        let projection = self.graph_projection()?;
        let encoding = graph_encoding(&self.format).unwrap_or(GraphEncoding::JsonLines);
        let path = self.paths.first().ok_or_else(|| usage(&anyhow::anyhow!("missing PATH")))?;
        // A full retained inventory has no report projection or implicit analyzer.
        // The same value grammar used by Rust/Python owns every scope/cache option.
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
        // Select the trusted worker without launching it, before capturing roots.
        let mut provider = projection
            .as_ref()
            .map(|(path, _)| -> fdu_core::Result<GraphPythonProvider> {
                match self.graph_python_compiler.as_deref() {
                    Some(compiler) => {
                        let _ = PythonDeclarationWorker::new(path)
                            .map_err(|source| fdu_core::Error::Io { path: path.clone(), source })?;
                        Ok(GraphPythonProvider::Compiled(
                            PythonCompilerDeclarationWorker::new(path, compiler).map_err(
                                |source| fdu_core::Error::Io {
                                    path: compiler.to_path_buf(),
                                    source,
                                },
                            )?,
                        ))
                    }
                    None => Ok(GraphPythonProvider::Declaration(
                        PythonDeclarationWorker::new(path)
                            .map_err(|source| fdu_core::Error::Io { path: path.clone(), source })?,
                    )),
                }
            })
            .transpose()?;
        let mut capture = fdu_core::prepare_capture(&request, &delivery).map_err(walk_error)?;
        let written = if let Some((_, limits)) = projection {
            capture
                .write_python_graph_with_status(
                    provider.as_mut().expect("explicit provider").as_provider_mut(),
                    limits,
                    encoding,
                    out,
                )
                .map(|(status, _)| status)
        } else {
            capture.write_metadata_graph_with_status(encoding, out)
        };
        // A broken sink must not abandon any completed root's pending cache write.
        // Keep the writer's first failure even if warning output also fails.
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
        let status = written?;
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
        if let Some(reason) = provider.as_ref().and_then(GraphPythonProvider::startup_refusal) {
            let warning = format!("warn: {reason}");
            writeln!(diagnostic, "{}", paint(&warning, STYLE_WARNING, diagnostic_color))?;
        }
        for warning in &save_warnings {
            writeln!(diagnostic, "{}", paint(warning, STYLE_WARNING, diagnostic_color))?;
        }
        diagnostic.flush()?;
        Ok(if status.is_complete() || self.allow_partial {
            RunOutcome::Complete
        } else {
            RunOutcome::Partial
        })
    }
}

#[cfg(test)]
mod tests {
    use std::ffi::OsString;
    use std::fs;
    use std::io;

    use super::*;
    use crate::progress_line::TerminalFacts;
    use crate::progress_ticker::ProgressIo;

    struct ClosedSink {
        bytes: Vec<u8>,
        fail_write: bool,
    }

    impl Write for ClosedSink {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            if self.fail_write {
                return Err(io::Error::new(io::ErrorKind::BrokenPipe, "closed graph sink"));
            }
            self.bytes.extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Err(io::Error::new(io::ErrorKind::BrokenPipe, "late graph flush"))
        }
    }

    fn invoke(args: &[OsString], out: &mut dyn Write) -> (u8, String) {
        let mut diagnostic = Vec::new();
        let status = super::super::run_with_io(
            args,
            out,
            &mut diagnostic,
            false,
            &TerminalFacts::default(),
            ProgressIo::inert(),
        );
        (status, String::from_utf8(diagnostic).expect("diagnostic"))
    }

    #[test]
    fn graph_sink_failures_are_errors_and_join_every_pending_save() {
        let fixture = tempfile::tempdir().expect("fixture");
        let root = fixture.path().join("root");
        let second = fixture.path().join("second");
        let cache = fixture.path().join("cache");
        for path in [&root, &second] {
            fs::create_dir(path).expect("root");
            fs::write(path.join("file.txt"), b"retained").expect("file");
        }
        let args = vec![
            OsString::from("fdu"),
            OsString::from("--extract=graph"),
            OsString::from("--cache=on"),
            OsString::from("--cache-dir"),
            cache.as_os_str().to_owned(),
            root.as_os_str().to_owned(),
            second.as_os_str().to_owned(),
        ];
        for fail_write in [true, false] {
            let mut out = ClosedSink { bytes: Vec::new(), fail_write };
            let (status, diagnostic) = invoke(&args, &mut out);
            assert_eq!(status, 1, "{diagnostic}");
            assert!(diagnostic.contains("fdu:"));
            assert_eq!(String::from_utf8_lossy(&out.bytes).contains("\"summary\""), !fail_write);
            for path in [&root, &second] {
                let snapshot = fdu_core::default_cache_path_in(path, Some(&cache))
                    .expect("cache path")
                    .expect("enabled cache");
                assert!(matches!(
                    fdu_core::cache_status(&snapshot).expect("joined cache").state,
                    fdu_core::CacheState::Current(_)
                ));
            }
        }
        let report_args =
            [OsString::from("fdu"), OsString::from("--cache=off"), root.into_os_string()];
        let mut out = ClosedSink { bytes: Vec::new(), fail_write: true };
        assert_eq!(invoke(&report_args, &mut out).0, 0, "ordinary report pipe policy");
    }

    #[test]
    fn graph_stale_ok_and_save_warnings_use_warning_style_and_keep_stdout_plain() {
        const STALE_WARNING: &str = "warn: stale answer: served from the snapshot without \
                                     filesystem verification; drop --stale-ok for a fresh answer";
        let fixture = tempfile::tempdir().expect("fixture");
        let root = fixture.path().join("root");
        let cache = fixture.path().join("cache");
        fs::create_dir(&root).expect("root");
        fs::write(root.join("file.txt"), b"retained").expect("file");

        // Seed a snapshot with --cache=on; a verified scan carries no stale warning.
        let mut out = Vec::new();
        let (status, seeded_err) = invoke(
            &[
                OsString::from("fdu"),
                OsString::from("--extract=graph"),
                OsString::from("--cache=on"),
                OsString::from("--cache-dir"),
                cache.as_os_str().to_owned(),
                root.as_os_str().to_owned(),
            ],
            &mut out,
        );
        assert_eq!(status, 0, "{seeded_err}");
        assert!(!seeded_err.contains("warn:"), "verified scan is not stale: {seeded_err}");

        // Plain and quiet --stale-ok runs emit the mandatory warning on both formats.
        for (format, quiet) in [("--format=jsonl", false), ("--format=json", true)] {
            let mut args = vec![
                OsString::from("fdu"),
                OsString::from("--extract=graph"),
                OsString::from(format),
                OsString::from("--stale-ok"),
                OsString::from("--color=never"),
                OsString::from("--cache-dir"),
                cache.as_os_str().to_owned(),
                root.as_os_str().to_owned(),
            ];
            if quiet {
                args.push(OsString::from("--quiet"));
            }
            let mut out = Vec::new();
            let (status, err) = invoke(&args, &mut out);
            assert_eq!(status, 0, "{err}");
            assert_eq!(err, format!("{STALE_WARNING}\n"));
            assert!(!out.contains(&0x1b), "machine stdout must stay ANSI-free");
        }

        // Forced color styles the stale warning with STYLE_WARNING while keeping stdout plain.
        let mut out = Vec::new();
        let (status, colored_err) = invoke(
            &[
                OsString::from("fdu"),
                OsString::from("--extract=graph"),
                OsString::from("--stale-ok"),
                OsString::from("--color=always"),
                OsString::from("--cache-dir"),
                cache.as_os_str().to_owned(),
                root.as_os_str().to_owned(),
            ],
            &mut out,
        );
        assert_eq!(status, 0, "{colored_err}");
        assert_eq!(colored_err, format!("{}\n", paint(STALE_WARNING, STYLE_WARNING, true)));
        assert!(!out.contains(&0x1b), "machine stdout must stay ANSI-free");

        // Pending-save warnings also follow STYLE_WARNING on both successful and failed sinks.
        let blocked_cache = fixture.path().join("blocked-cache");
        fs::write(&blocked_cache, b"not a directory").expect("blocked cache file");
        let save_args = [
            OsString::from("fdu"),
            OsString::from("--extract=graph"),
            OsString::from("--cache=on"),
            OsString::from("--color=always"),
            OsString::from("--cache-dir"),
            blocked_cache.as_os_str().to_owned(),
            root.as_os_str().to_owned(),
        ];
        let mut out = Vec::new();
        let (status, save_err) = invoke(&save_args, &mut out);
        assert_eq!(status, 0, "{save_err}");
        let expected_prefix = paint("warn: ", STYLE_WARNING, true);
        let yellow_prefix = expected_prefix.split("warn: ").next().expect("warning style prefix");
        assert!(
            save_err.starts_with(&format!("{yellow_prefix}warn: ")),
            "save warning should use STYLE_WARNING: {save_err:?}"
        );
        assert!(!out.contains(&0x1b), "machine stdout must stay ANSI-free");

        let mut closed = ClosedSink { bytes: Vec::new(), fail_write: true };
        let (status, closed_err) = invoke(&save_args, &mut closed);
        assert_eq!(status, 1, "{closed_err}");
        assert!(
            closed_err.starts_with(&format!("{yellow_prefix}warn: ")),
            "save warning on closed sink should use STYLE_WARNING: {closed_err:?}"
        );
    }

    #[test]
    fn graph_format_parses_case_and_whitespace_like_other_cli_modes() {
        let fixture = tempfile::tempdir().expect("fixture");
        let root = fixture.path().join("root");
        fs::create_dir(&root).expect("root");
        fs::write(root.join("file.txt"), b"retained").expect("file");

        for (value, is_document) in
            [("JSON", true), (" json ", true), ("JSONL", false), (" JsonL ", false)]
        {
            let mut out = Vec::new();
            let (status, err) = invoke(
                &[
                    OsString::from("fdu"),
                    OsString::from("--extract=graph"),
                    OsString::from("--cache=off"),
                    OsString::from("--format"),
                    OsString::from(value),
                    root.as_os_str().to_owned(),
                ],
                &mut out,
            );
            assert_eq!(status, 0, "{value:?}: {err}");
            assert!(err.is_empty(), "{value:?}: {err}");
            let body = String::from_utf8(out).expect("UTF-8 graph");
            assert_eq!(body.contains("\"record\""), !is_document, "{value:?}: {body}");
            assert_eq!(body.contains("\"nodes\": ["), is_document, "{value:?}: {body}");
            assert_eq!(body.lines().count() == 1, is_document, "{value:?}: {body}");
        }

        for rejected in ["TEXT", "YAML", "unknown"] {
            let mut out = Vec::new();
            let (status, err) = invoke(
                &[
                    OsString::from("fdu"),
                    OsString::from("--extract=graph"),
                    OsString::from("--cache=off"),
                    OsString::from("--format"),
                    OsString::from(rejected),
                    root.as_os_str().to_owned(),
                ],
                &mut out,
            );
            assert_eq!(status, 2, "{rejected:?}: {err}");
            assert!(out.is_empty(), "{rejected:?}");
            assert!(err.contains("--extract=graph requires --format=json or --format=jsonl"));
        }
    }

    #[test]
    fn graph_io_errors_do_not_duplicate_underlying_cause() {
        let fixture = tempfile::tempdir().expect("fixture");
        let missing = fixture.path().join("missing-root");

        let mut ordinary_out = Vec::new();
        let (ordinary_status, ordinary_err) = invoke(
            &[OsString::from("fdu"), OsString::from("--cache=off"), missing.as_os_str().to_owned()],
            &mut ordinary_out,
        );
        let mut graph_out = Vec::new();
        let (graph_status, graph_err) = invoke(
            &[
                OsString::from("fdu"),
                OsString::from("--extract=graph"),
                OsString::from("--cache=off"),
                missing.into_os_string(),
            ],
            &mut graph_out,
        );
        assert_eq!(ordinary_status, 1);
        assert_eq!(graph_status, 1);
        assert_eq!(graph_out, [] as [u8; 0]);
        assert_eq!(graph_err, ordinary_err);
        assert!(!graph_err.contains("caused by:"), "duplicate cause printed:\n{graph_err}");
    }
}
