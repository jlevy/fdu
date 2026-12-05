//! Compare the native syntax parsers under a common input and arena lifetime policy.

use std::{
    ffi::{OsStr, OsString},
    hint::black_box,
    io::{self, Write},
    num::NonZeroUsize,
    path::Path,
    time::Instant,
};

use oxc_allocator::Allocator as OxcAllocator;
use oxc_parser::{ParseOptions, Parser as OxcParser};
use oxc_span::SourceType as OxcSourceType;
use serde::Serialize;
use swc_next_allocator::Allocator as SwcAllocator;
use swc_next_ecma_ast::SourceType as SwcSourceType;
use swc_next_ecma_parser::{CommentMode, Lang, NoTokenParserConfig, Options, Parser as SwcParser};

use super::{BenchmarkInput, benchmark_checksum, benchmark_inputs, benchmark_source_error};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Backend {
    Oxc,
    SwcNext,
}

#[derive(Clone, Copy)]
pub(super) struct Dialect {
    oxc: OxcSourceType,
    pub(super) swc: Options,
    name: &'static str,
}

impl Dialect {
    pub(super) fn from_path(path: &Path) -> io::Result<Self> {
        let oxc = OxcSourceType::from_path(path)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        let (oxc, lang, name) = if oxc.is_javascript() {
            (oxc.with_jsx(true), Lang::Jsx, "jsx")
        } else if oxc.is_typescript_definition() {
            (oxc, Lang::Dts, "dts")
        } else if oxc.is_jsx() {
            (oxc, Lang::Tsx, "tsx")
        } else {
            (oxc, Lang::Ts, "ts")
        };

        let source_type = match path.extension().and_then(OsStr::to_str) {
            Some("mjs" | "mts") => SwcSourceType::Module,
            Some("cjs" | "cts") => SwcSourceType::CommonJs,
            _ => SwcSourceType::Unambiguous,
        };
        let swc = Options { source_type, lang, preserve_parens: true, comments: CommentMode::Flat };
        Ok(Self { oxc, swc, name })
    }
}

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Timings {
    parse_ns: u128,
    parse_and_drop_ns: u128,
}

struct ParseOutcome {
    accepted: bool,
    diagnostic_count: usize,
}

fn measure_file(source: &str, dialect: Dialect, backend: Backend) -> (Timings, ParseOutcome) {
    let started = Instant::now();
    let (parse_ns, outcome) = match backend {
        Backend::Oxc => {
            let arena = OxcAllocator::default();
            let parsed = OxcParser::new(&arena, black_box(source), dialect.oxc)
                .with_options(ParseOptions { preserve_parens: true, ..ParseOptions::default() })
                .parse();
            black_box(&parsed);
            let parse_ns = started.elapsed().as_nanos();
            let outcome = ParseOutcome {
                accepted: !parsed.fatal_error && parsed.diagnostics.is_empty(),
                diagnostic_count: parsed.diagnostics.len(),
            };
            (parse_ns, outcome)
        }
        Backend::SwcNext => {
            let arena = SwcAllocator::new();
            let parsed =
                SwcParser::init(&arena, black_box(source), dialect.swc, NoTokenParserConfig)
                    .parse();
            black_box(&parsed);
            let parse_ns = started.elapsed().as_nanos();
            let outcome = ParseOutcome {
                accepted: parsed.diagnostics.is_empty(),
                diagnostic_count: parsed.diagnostics.len(),
            };
            (parse_ns, outcome)
        }
    };
    let parse_and_drop_ns = started.elapsed().as_nanos();
    (Timings { parse_ns, parse_and_drop_ns }, outcome)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FileReceipt<'input> {
    path: &'input Path,
    bytes: usize,
    source_checksum: String,
    language: &'static str,
    source_type: &'static str,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Pair {
    first: Backend,
    oxc: Timings,
    swc_next: Timings,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Report<'input> {
    schema: u32,
    scope: &'static str,
    oxc: &'static str,
    swc_next: &'static str,
    options: &'static str,
    timing: &'static str,
    checksum: &'static str,
    warmup_pairs: usize,
    files: Vec<FileReceipt<'input>>,
    pairs: Vec<Pair>,
}

fn sample(
    inputs: &[BenchmarkInput],
    dialects: &[Dialect],
    backend: Backend,
) -> io::Result<Timings> {
    let mut total = Timings::default();
    for (input, &dialect) in inputs.iter().zip(dialects) {
        let (timings, outcome) = measure_file(&input.source, dialect, backend);
        if !outcome.accepted {
            return Err(benchmark_source_error(
                &input.path,
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!(
                        "{backend:?} refused a preflight-accepted input with {} diagnostics",
                        outcome.diagnostic_count
                    ),
                ),
            ));
        }
        total.parse_ns += timings.parse_ns;
        total.parse_and_drop_ns += timings.parse_and_drop_ns;
    }
    Ok(total)
}

fn pair(inputs: &[BenchmarkInput], dialects: &[Dialect], first: Backend) -> io::Result<Pair> {
    let oxc = || sample(inputs, dialects, Backend::Oxc);
    let swc_next = || sample(inputs, dialects, Backend::SwcNext);
    let (oxc, swc_next) = match first {
        Backend::Oxc => (oxc()?, swc_next()?),
        Backend::SwcNext => {
            let swc_next = swc_next()?;
            (oxc()?, swc_next)
        }
    };
    Ok(Pair { first, oxc, swc_next })
}

fn benchmark(inputs: &[BenchmarkInput], rounds: NonZeroUsize) -> io::Result<Report<'_>> {
    let mut dialects = Vec::with_capacity(inputs.len());
    let mut files = Vec::with_capacity(inputs.len());
    for input in inputs {
        let dialect = Dialect::from_path(&input.path)
            .map_err(|error| benchmark_source_error(&input.path, error))?;
        if u32::try_from(input.source.len()).is_err() {
            return Err(benchmark_source_error(
                &input.path,
                io::Error::new(io::ErrorKind::InvalidData, "source exceeds a 32-bit byte range"),
            ));
        }
        let (_, oxc) = measure_file(&input.source, dialect, Backend::Oxc);
        let (_, swc_next) = measure_file(&input.source, dialect, Backend::SwcNext);
        if !oxc.accepted || !swc_next.accepted {
            return Err(benchmark_source_error(
                &input.path,
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!(
                        "syntax preflight refused: Oxc accepted={}, diagnostics={}; SWC Next accepted={}, diagnostics={}",
                        oxc.accepted,
                        oxc.diagnostic_count,
                        swc_next.accepted,
                        swc_next.diagnostic_count,
                    ),
                ),
            ));
        }
        dialects.push(dialect);
        files.push(FileReceipt {
            path: &input.path,
            bytes: input.source.len(),
            source_checksum: benchmark_checksum(input.source.as_bytes()),
            language: dialect.name,
            source_type: dialect.swc.source_type.as_str(),
        });
    }

    pair(inputs, &dialects, Backend::SwcNext)?;
    let mut pairs = Vec::new();
    pairs.try_reserve_exact(rounds.get()).map_err(io::Error::other)?;
    for round in 0..rounds.get() {
        let first = if round % 2 == 0 { Backend::Oxc } else { Backend::SwcNext };
        pairs.push(pair(inputs, &dialects, first)?);
    }
    Ok(Report {
        schema: 1,
        scope: "native-syntax-parser-only",
        oxc: "0.159.0",
        swc_next: "0.7.0",
        options: "fresh default arena per file, comments and parentheses retained, no tokens",
        timing: "summed per-file wall time; parse includes arena creation; parse-and-drop includes the first clock read, admission check, result and arena destruction",
        checksum: "fnv1a64",
        warmup_pairs: 1,
        files,
        pairs,
    })
}

pub(super) fn run(arguments: impl Iterator<Item = OsString>) -> io::Result<()> {
    let (rounds, inputs) = benchmark_inputs(arguments, "--benchmark-parser-pair")?;
    let report = benchmark(&inputs, rounds)?;
    let json = serde_json::to_string(&report).map_err(io::Error::other)?;
    writeln!(io::stdout().lock(), "{json}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parser_pair_preserves_sources_and_alternates_pair_order() {
        let inputs = [
            BenchmarkInput {
                path: "example.jsx".into(),
                source: "export const view = (<span/>);".into(),
            },
            BenchmarkInput {
                path: "types.d.mts".into(),
                source: "export declare function café(): string;".into(),
            },
            BenchmarkInput { path: "module.cts".into(), source: "const value: number = 3;".into() },
        ];
        let report = benchmark(&inputs, NonZeroUsize::new(3).unwrap()).unwrap();
        assert_eq!(report.files.len(), inputs.len());
        for (file, input) in report.files.iter().zip(&inputs) {
            assert_eq!(file.path, input.path);
            assert_eq!(file.bytes, input.source.len());
            assert_eq!(file.source_checksum, benchmark_checksum(input.source.as_bytes()));
        }
        assert_eq!(report.files[0].language, "jsx");
        assert_eq!(report.files[0].source_type, "unambiguous");
        assert_eq!(report.files[1].language, "dts");
        assert_eq!(report.files[1].source_type, "module");
        assert_eq!(report.files[2].language, "ts");
        assert_eq!(report.files[2].source_type, "commonjs");
        assert_eq!(
            report.pairs.iter().map(|pair| pair.first).collect::<Vec<_>>(),
            [Backend::Oxc, Backend::SwcNext, Backend::Oxc],
        );
        for pair in report.pairs {
            assert!(pair.oxc.parse_ns <= pair.oxc.parse_and_drop_ns);
            assert!(pair.swc_next.parse_ns <= pair.swc_next.parse_and_drop_ns);
        }
    }

    #[test]
    fn parser_pair_refuses_the_whole_cohort_before_timing_any_pairs() {
        let inputs = [
            BenchmarkInput { path: "valid.ts".into(), source: "const fine: number = 1;".into() },
            BenchmarkInput { path: "invalid.ts".into(), source: "function invalid(".into() },
        ];
        let error = benchmark(&inputs, NonZeroUsize::MIN).err().unwrap();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        let diagnostic = error.to_string();
        assert!(diagnostic.starts_with("invalid.ts: syntax preflight refused"));
        assert!(diagnostic.contains("Oxc accepted=false"));
        assert!(diagnostic.contains("SWC Next accepted=false"));
    }
}
