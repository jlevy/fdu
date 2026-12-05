//! Explicit bulk extraction presentation over the core's streaming writers.

use std::fmt;
use std::io::Write;
use std::time::SystemTime;

use clap::{ArgMatches, CommandFactory, parser::ValueSource};
use fdu_core::graph::{GraphEncoding, PythonAdmissionLimits, PythonDeclarationWorker};
use fdu_core::query::{AxisNames, Delivery, Request, RequestSpec, RootsRequest};

use super::{Cli, RunOutcome, refused, usage, walk_error};

const ALLOWED: &[&str] = &[
    "paths",
    "extract",
    "format",
    "graph_unit",
    "graph_python_worker",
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
        && !matches!(cli.format.as_str(), "json" | "jsonl")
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
        Ok(Some((
            worker.clone(),
            PythonAdmissionLimits::new(bounds[0], bounds[1], bounds[2], bounds[3], bounds[4]),
        )))
    }

    pub(super) fn run_graph_extraction(
        &self,
        out: &mut dyn Write,
        diagnostic: &mut dyn Write,
    ) -> anyhow::Result<RunOutcome> {
        let projection = self.graph_projection()?;
        let encoding =
            if self.format == "json" { GraphEncoding::Document } else { GraphEncoding::JsonLines };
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
        let mut provider =
            projection.as_ref().map(|(path, _)| PythonDeclarationWorker::new(path)).transpose()?;
        let mut capture = fdu_core::prepare_capture(&request, &delivery).map_err(walk_error)?;
        let written = if let Some((_, limits)) = projection {
            capture
                .write_python_graph_with_status(
                    provider.as_mut().expect("explicit provider"),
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
        for failure in capture.take_pending_save().join_all() {
            let warning = writeln!(diagnostic, "warn: {failure}");
            if written.is_ok() {
                warning?;
            }
        }
        let status = written?;
        diagnostic.flush()?;
        Ok(if status.is_complete() || self.allow_partial {
            RunOutcome::Complete
        } else {
            RunOutcome::Partial
        })
    }
}

#[derive(Debug)]
struct StreamError(anyhow::Error);

impl fmt::Display for StreamError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        fmt::Display::fmt(&self.0, formatter)
    }
}

impl std::error::Error for StreamError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(self.0.as_ref())
    }
}

pub(super) fn stream_error(error: anyhow::Error) -> anyhow::Error {
    anyhow::Error::new(StreamError(error))
}

pub(super) fn is_stream_error(error: &anyhow::Error) -> bool {
    error.chain().any(|cause| cause.downcast_ref::<StreamError>().is_some())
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
}
