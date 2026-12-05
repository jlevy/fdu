//! Explicit same-work instrumentation, not an independent corpus qualification.
//!
//! Run only after separately qualifying the exact executable and full originals.
//! The collector must bind that receipt before interpreting these samples.

use std::{
    ffi::OsString,
    io::{self, Write},
    num::NonZeroUsize,
    path::Path,
};

use serde::Serialize;

use super::{
    Backend, Dialect, FileMeasurement, Pair, ParseOutcome, Work, input_dialect, measure_file,
    paired_samples,
};
use crate::{
    BenchmarkInput, EntityProjection, benchmark_checksum, benchmark_inputs, benchmark_source_error,
};

const PROJECTION: &str = "js-ts-authored-entities-v1";
const QUALIFICATION: &str = "not verified by this instrument; requires an independent exact full-original entity receipt for this executable";
const OPTIONS: &str = "fresh default arena per file, comments and parentheses retained, no tokens; decoded owned names, lexical owners and ordered original identifier spans";
const TIMING: &str = "summed per-file wall endpoints; parse includes arena creation; parse-and-entities includes admission, projection and sorting before AST destruction; final endpoint includes the clock reads and AST/arena destruction but excludes owned-row destruction; exact row comparisons and serialization are outside all endpoints";

#[derive(Default, Serialize)]
#[serde(rename_all = "camelCase")]
struct Timings {
    parse_ns: u128,
    parse_and_entities_ns: u128,
    parse_and_entities_and_ast_drop_ns: u128,
}

struct ProjectedFile {
    timings: Timings,
    entities: EntityProjection,
}

fn projected_file(
    path: &Path,
    backend: Backend,
    measured: FileMeasurement,
) -> io::Result<ProjectedFile> {
    if !measured.outcome.accepted {
        return Err(benchmark_source_error(
            path,
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "{backend:?} refused a preflight-accepted input with {} diagnostics",
                    measured.outcome.diagnostic_count
                ),
            ),
        ));
    }
    match (measured.entities, measured.parse_and_entities_ns) {
        (Some(entities), Some(parse_and_entities_ns)) => Ok(ProjectedFile {
            timings: Timings {
                parse_ns: measured.timings.parse_ns,
                parse_and_entities_ns,
                parse_and_entities_and_ast_drop_ns: measured.timings.parse_and_drop_ns,
            },
            entities,
        }),
        _ => Err(benchmark_source_error(
            path,
            io::Error::other("missing measured entity projection"),
        )),
    }
}

fn check_rows(
    path: &Path,
    expected: &EntityProjection,
    actual: &EntityProjection,
    phase: &str,
) -> io::Result<()> {
    if actual != expected {
        return Err(benchmark_source_error(
            path,
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("{phase}: complete ordered authored entity rows differ"),
            ),
        ));
    }
    Ok(())
}

fn check_admission(path: &Path, oxc: &ParseOutcome, swc: &ParseOutcome) -> io::Result<()> {
    if !oxc.accepted || !swc.accepted {
        return Err(benchmark_source_error(
            path,
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!(
                    "entity preflight refused: Oxc accepted={}, diagnostics={}; SWC Next accepted={}, diagnostics={}",
                    oxc.accepted, oxc.diagnostic_count, swc.accepted, swc.diagnostic_count,
                ),
            ),
        ));
    }
    Ok(())
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct FileReceipt<'input> {
    #[serde(flatten)]
    source: super::FileReceipt<'input>,
    entity_count: usize,
    entity_checksum: String,
}

fn file_receipt<'input>(
    input: &'input BenchmarkInput,
    dialect: Dialect,
    entities: &EntityProjection,
) -> io::Result<FileReceipt<'input>> {
    let encoded = serde_json::to_vec(entities).map_err(io::Error::other)?;
    Ok(FileReceipt {
        source: super::FileReceipt {
            path: &input.path,
            bytes: input.source.len(),
            source_checksum: benchmark_checksum(input.source.as_bytes()),
            language: dialect.name,
            source_type: dialect.swc.source_type.as_str(),
        },
        entity_count: entities.entities.len(),
        entity_checksum: benchmark_checksum(&encoded),
    })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Report<'input> {
    schema: u32,
    scope: &'static str,
    projection: &'static str,
    claim_grade: bool,
    qualification: &'static str,
    oxc: &'static str,
    swc_next: &'static str,
    options: &'static str,
    timing: &'static str,
    resources: &'static str,
    checksum: &'static str,
    warmup_pairs: usize,
    files: Vec<FileReceipt<'input>>,
    pairs: Vec<Pair<Timings>>,
}

fn sample(
    inputs: &[BenchmarkInput],
    dialects: &[Dialect],
    expected: &[EntityProjection],
    backend: Backend,
) -> io::Result<Timings> {
    let mut total = Timings::default();
    for ((input, &dialect), expected) in inputs.iter().zip(dialects).zip(expected) {
        let measured = measure_file(&input.source, dialect, backend, Work::AuthoredEntities);
        let projected = projected_file(&input.path, backend, measured)?;
        // All endpoints have stopped, including AST and arena destruction. The
        // shared rows contain owned strings, so comparison needs no parser state.
        check_rows(&input.path, expected, &projected.entities, "after timing")?;
        total.parse_ns += projected.timings.parse_ns;
        total.parse_and_entities_ns += projected.timings.parse_and_entities_ns;
        total.parse_and_entities_and_ast_drop_ns +=
            projected.timings.parse_and_entities_and_ast_drop_ns;
    }
    Ok(total)
}

fn benchmark(inputs: &[BenchmarkInput], rounds: NonZeroUsize) -> io::Result<Report<'_>> {
    let mut dialects = Vec::with_capacity(inputs.len());
    let mut files = Vec::with_capacity(inputs.len());
    let mut expected = Vec::with_capacity(inputs.len());
    for input in inputs {
        let dialect = input_dialect(input)?;
        let oxc = measure_file(&input.source, dialect, Backend::Oxc, Work::AuthoredEntities);
        let swc = measure_file(&input.source, dialect, Backend::SwcNext, Work::AuthoredEntities);
        check_admission(&input.path, &oxc.outcome, &swc.outcome)?;
        let oxc = projected_file(&input.path, Backend::Oxc, oxc)?;
        let swc = projected_file(&input.path, Backend::SwcNext, swc)?;
        check_rows(&input.path, &oxc.entities, &swc.entities, "entity preflight")?;
        files.push(file_receipt(input, dialect, &oxc.entities)?);
        dialects.push(dialect);
        expected.push(oxc.entities);
    }

    // Every original must pass before the shared scheduler can warm or record an arm.
    let pairs = paired_samples(rounds, |backend| sample(inputs, &dialects, &expected, backend))?;
    Ok(Report {
        schema: 1,
        scope: "native-parse-and-authored-entities-instrument",
        projection: PROJECTION,
        claim_grade: false,
        qualification: QUALIFICATION,
        oxc: "0.159.0",
        swc_next: "0.7.0",
        options: OPTIONS,
        timing: TIMING,
        resources: "per-arm CPU and RSS are not measured; a collector's paired-process RSS includes both backends, preloaded sources and retained expected rows",
        checksum: "fnv1a64",
        warmup_pairs: 1,
        files,
        pairs,
    })
}

pub(crate) fn run(arguments: impl Iterator<Item = OsString>) -> io::Result<()> {
    let (rounds, inputs) = benchmark_inputs(arguments, "--benchmark-entity-pair")?;
    let report = benchmark(&inputs, rounds)?;
    let json = serde_json::to_string(&report).map_err(io::Error::other)?;
    writeln!(io::stdout().lock(), "{json}")
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct SingleReport<'input> {
    schema: u32,
    scope: &'static str,
    projection: &'static str,
    backend: Backend,
    backend_version: &'static str,
    claim_grade: bool,
    qualification: &'static str,
    options: &'static str,
    timing: &'static str,
    resources: &'static str,
    checksum: &'static str,
    preflight_passes: usize,
    warmup_passes: usize,
    files: Vec<FileReceipt<'input>>,
    samples: Vec<Timings>,
}

fn single_samples<T>(
    backend: Backend,
    rounds: NonZeroUsize,
    mut sample: impl FnMut(Backend) -> io::Result<T>,
) -> io::Result<Vec<T>> {
    sample(backend)?;
    let mut samples = Vec::new();
    samples.try_reserve_exact(rounds.get()).map_err(io::Error::other)?;
    for _ in 0..rounds.get() {
        samples.push(sample(backend)?);
    }
    Ok(samples)
}

fn single_benchmark(
    inputs: &[BenchmarkInput],
    rounds: NonZeroUsize,
    backend: Backend,
) -> io::Result<SingleReport<'_>> {
    let mut dialects = Vec::with_capacity(inputs.len());
    let mut files = Vec::with_capacity(inputs.len());
    let mut expected = Vec::with_capacity(inputs.len());
    for input in inputs {
        let dialect = input_dialect(input)?;
        let measured = measure_file(&input.source, dialect, backend, Work::AuthoredEntities);
        if !measured.outcome.accepted {
            return Err(benchmark_source_error(
                &input.path,
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!(
                        "single-backend preflight refused: {backend:?}, diagnostics={}",
                        measured.outcome.diagnostic_count
                    ),
                ),
            ));
        }
        let projected = projected_file(&input.path, backend, measured)?;
        files.push(file_receipt(input, dialect, &projected.entities)?);
        dialects.push(dialect);
        expected.push(projected.entities);
    }

    // This process never calls the paired preflight or scheduler. Expected rows,
    // warmup and measured passes all use exactly the selected frontend.
    let samples =
        single_samples(backend, rounds, |backend| sample(inputs, &dialects, &expected, backend))?;
    Ok(SingleReport {
        schema: 1,
        scope: "native-single-backend-authored-entities-instrument",
        projection: PROJECTION,
        backend,
        backend_version: match backend {
            Backend::Oxc => "0.159.0",
            Backend::SwcNext => "0.7.0",
        },
        claim_grade: false,
        qualification: QUALIFICATION,
        options: OPTIONS,
        timing: TIMING,
        resources: "CPU and peak RSS are not measured here; a collector's whole-child values include startup, source reads, selected-backend preflight, warmup and samples, exact row verification, serialization and exit; peak RSS includes preloaded sources and retained expected rows; these are not per-parse CPU or RSS",
        checksum: "fnv1a64",
        preflight_passes: 1,
        warmup_passes: 1,
        files,
        samples,
    })
}

fn backend_argument(argument: Option<OsString>) -> io::Result<Backend> {
    match argument {
        Some(value) if value == "oxc" => Ok(Backend::Oxc),
        Some(value) if value == "swc-next" => Ok(Backend::SwcNext),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "usage: javascript-probe --benchmark-entity-arm oxc|swc-next ROUNDS [--] FILE...",
        )),
    }
}

pub(crate) fn run_arm(mut arguments: impl Iterator<Item = OsString>) -> io::Result<()> {
    let backend = backend_argument(arguments.next())?;
    let (rounds, inputs) = benchmark_inputs(arguments, "--benchmark-entity-arm oxc|swc-next")?;
    let report = single_benchmark(&inputs, rounds, backend)?;
    let json = serde_json::to_string(&report).map_err(io::Error::other)?;
    writeln!(io::stdout().lock(), "{json}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{EntityKind, project_entities};

    #[test]
    fn projected_pairs_keep_sources_zero_files_and_alternating_equal_work() {
        let inputs = [
            BenchmarkInput {
                path: "entities.ts".into(),
                source: include_str!("../../../../fixtures/javascript-entities.ts").into(),
            },
            BenchmarkInput { path: "empty.jsx".into(), source: "// no named declarations".into() },
        ];
        let report = benchmark(&inputs, NonZeroUsize::new(3).unwrap()).unwrap();
        assert_eq!(report.scope, "native-parse-and-authored-entities-instrument");
        assert!(!report.claim_grade);
        assert_eq!(report.files.len(), inputs.len());
        for (file, input) in report.files.iter().zip(&inputs) {
            let expected = project_entities(&input.source, &input.path).unwrap();
            assert_eq!(file.source.path, input.path);
            assert_eq!(file.source.bytes, input.source.len());
            assert_eq!(file.source.source_checksum, benchmark_checksum(input.source.as_bytes()));
            assert_eq!(file.entity_count, expected.entities.len());
            assert_eq!(
                file.entity_checksum,
                benchmark_checksum(&serde_json::to_vec(&expected).unwrap())
            );
        }
        assert_eq!(report.files[1].entity_count, 0);
        assert_eq!(
            report.pairs.iter().map(|pair| pair.first).collect::<Vec<_>>(),
            [Backend::Oxc, Backend::SwcNext, Backend::Oxc]
        );
        for pair in report.pairs {
            for arm in [pair.oxc, pair.swc_next] {
                assert!(arm.parse_ns <= arm.parse_and_entities_ns);
                assert!(arm.parse_and_entities_ns <= arm.parse_and_entities_and_ast_drop_ns);
            }
        }
    }

    #[test]
    fn refused_original_prevents_recording_any_projected_pairs() {
        let inputs = [
            BenchmarkInput { path: "valid.ts".into(), source: "function before() {}".into() },
            BenchmarkInput {
                path: "broken.ts".into(),
                source: "function validPrefix() {} function broken(".into(),
            },
        ];
        let error = benchmark(&inputs, NonZeroUsize::MIN).err().unwrap();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert!(error.to_string().starts_with("broken.ts: entity preflight refused"));
    }

    #[test]
    fn equal_counts_never_replace_ordered_field_checks_before_or_after_timing() {
        let path = Path::new("scope.js");
        let source = "function outer(){function inner(){}} function later(){}";
        let expected = project_entities(source, path).unwrap();
        let mutations: &[fn(&mut EntityProjection)] = &[
            |rows| rows.entities[0].kind = EntityKind::Class,
            |rows| rows.entities[0].name.push('x'),
            |rows| rows.entities[0].start += 1,
            |rows| rows.entities[0].end += 1,
            |rows| rows.entities[1].owner = None,
            |rows| rows.entities.swap(0, 1),
        ];
        for phase in ["entity preflight", "after timing"] {
            for mutate in mutations {
                let mut actual = project_entities(source, path).unwrap();
                mutate(&mut actual);
                assert_eq!(actual.entities.len(), expected.entities.len());
                assert!(check_rows(path, &expected, &actual, phase).is_err());
            }
        }
    }

    #[test]
    fn admission_differences_cannot_enter_the_common_accepted_population() {
        let path = Path::new("scope.js");
        for (oxc, swc) in [(true, false), (false, true), (false, false)] {
            let outcome =
                |accepted| ParseOutcome { accepted, diagnostic_count: usize::from(!accepted) };
            assert!(check_admission(path, &outcome(oxc), &outcome(swc)).is_err());
        }
    }

    #[test]
    fn single_frontend_scheduler_never_calls_the_other_backend() {
        for backend in [Backend::Oxc, Backend::SwcNext] {
            let mut calls = Vec::new();
            let samples = single_samples(backend, NonZeroUsize::new(3).unwrap(), |called| {
                calls.push(called);
                Ok(())
            })
            .unwrap();
            assert_eq!(calls, vec![backend; 4]);
            assert_eq!(samples.len(), 3);
        }
    }

    #[test]
    fn single_frontend_reports_preserve_all_source_and_ordered_entity_receipts() {
        let inputs = [
            BenchmarkInput {
                path: "entities.ts".into(),
                source: include_str!("../../../../fixtures/javascript-entities.ts").into(),
            },
            BenchmarkInput { path: "empty.jsx".into(), source: "// no named declarations".into() },
        ];
        for backend in [Backend::Oxc, Backend::SwcNext] {
            let report = single_benchmark(&inputs, NonZeroUsize::new(2).unwrap(), backend).unwrap();
            assert_eq!(report.backend, backend);
            assert!(!report.claim_grade);
            assert_eq!(report.preflight_passes, 1);
            assert_eq!(report.warmup_passes, 1);
            assert_eq!(report.samples.len(), 2);
            assert_eq!(report.files.len(), inputs.len());
            for (file, input) in report.files.iter().zip(&inputs) {
                let expected = project_entities(&input.source, &input.path).unwrap();
                assert_eq!(file.source.path, input.path);
                assert_eq!(file.source.bytes, input.source.len());
                assert_eq!(
                    file.source.source_checksum,
                    benchmark_checksum(input.source.as_bytes())
                );
                assert_eq!(file.entity_count, expected.entities.len());
                assert_eq!(
                    file.entity_checksum,
                    benchmark_checksum(&serde_json::to_vec(&expected).unwrap())
                );
            }
            assert_eq!(report.files[1].entity_count, 0);
            let encoded = serde_json::to_value(&report).unwrap();
            assert_eq!(encoded["scope"], "native-single-backend-authored-entities-instrument");
            assert_eq!(
                encoded["backend"],
                match backend {
                    Backend::Oxc => "oxc",
                    Backend::SwcNext => "swcNext",
                }
            );
            assert!(encoded.get("pairs").is_none());
        }
    }

    #[test]
    fn single_frontend_refusal_cannot_return_a_partial_report() {
        let inputs = [
            BenchmarkInput { path: "valid.ts".into(), source: "function before() {}".into() },
            BenchmarkInput {
                path: "broken.ts".into(),
                source: "function validPrefix() {} function broken(".into(),
            },
        ];
        for backend in [Backend::Oxc, Backend::SwcNext] {
            let error = single_benchmark(&inputs, NonZeroUsize::MIN, backend).err().unwrap();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData);
            assert!(error.to_string().starts_with("broken.ts: single-backend preflight refused"));
        }
    }

    #[test]
    fn single_frontend_command_requires_an_explicit_supported_backend() {
        assert_eq!(backend_argument(Some("oxc".into())).unwrap(), Backend::Oxc);
        assert_eq!(backend_argument(Some("swc-next".into())).unwrap(), Backend::SwcNext);
        for argument in [None, Some("both".into()), Some("swcNext".into())] {
            assert!(backend_argument(argument).is_err());
        }
    }
}
