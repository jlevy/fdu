//! Repository-only component probe for the performance evidence harness.
//!
//! This example is excluded from published packages. It uses only supported public
//! APIs and emits one compact, versioned JSON object after the measured component has
//! completed. The parent harness owns authoritative process timing and exact corpus
//! validation.

// Measurement scaffolding, kept out of the library so the engine's unsafe-free
// guarantee stands: counting allocations needs `unsafe impl GlobalAlloc`, and the
// probe is the right place to pay for that.
fn open_planned(root: &std::path::Path, options: OpenOptions) -> fdu_core::Result<OpenedIndex> {
    let mut delivery = fdu_core::query::Delivery::new(fdu_core::CachePolicy::Off, None);
    delivery.batch_size = options.batch_size;
    let plan = options.plan(root, &delivery)?;
    OpenedIndex::open(&plan, options)
}

use std::env;
use std::ffi::OsString;
use std::fmt::Write as _;
use std::hint::black_box;
use std::path::{Component, Path, PathBuf};
use std::process::ExitCode;
use std::time::{Duration, Instant};

use fdu_core::content::{AnalysisRequest, AnalysisSet, CoverageReason};
use fdu_core::query::{Basis, Bound, Delivery, Query, Request, Selection, ViewSpec, Workers};
use fdu_core::{
    Attrs, CachePolicy, ChangeOutcome, ChangeRequest, Clock, Commit, Coverage, EffectiveChange,
    EngineVersion, EntryId, EntryKind, Index, IndexState, Knowledge, LifecyclePhase, Observation,
    Op, OpenOptions, OpenedIndex, PageRequest, ProjectionResult, ReadProjection, ReadRequest,
    ReportRequest, RowShape, ScanConfig, ScanOrder,
};

const PROBE_SCHEMA: &str = "fdu-perf-probe-v1";
const DIGEST_ALGORITHM: &str = "fdu-index-record-v1/sha256-multiset-v1";
const COMMIT_DIGEST_ALGORITHM: &str = "fdu-commit-debug-v1/sha256-sequence-v1";
const OPENED_PROBE_JOURNAL_CAPACITY_BYTES: usize = 4 * 1024 * 1024;

/// Count what the run allocates.
///
/// Always installed, and inert until recording is enabled: the wrapper checks one
/// relaxed atomic the branch predictor always gets right, which is nothing next to an
/// allocation. One binary that can be asked for numbers beats two that differ in
/// whether they have any. exp-052 measured the whole arrangement at no detectable cost.
#[global_allocator]
static ALLOCATOR: fdu_core::counters::alloc::CountingAlloc<std::alloc::System> =
    fdu_core::counters::system_allocator();

fn main() -> ExitCode {
    let arguments: Vec<_> = env::args_os().skip(1).collect();
    if arguments.len() == 1 && arguments[0] == "--version" {
        println!("fdu-perf-probe {}", env!("FDU_BUILD_VERSION"));
        return ExitCode::SUCCESS;
    }
    // `FDU_COUNTERS=1` turns recording on. Off by default so a probe run measured
    // against a control is not measuring the instrument, and on by one environment
    // variable when a run is meant to explain itself.
    let measurement = fdu_core::counters::Measurement::from_env();
    let exit = match Arguments::parse(arguments.into_iter())
        .and_then(|arguments| execute_repeated(&arguments))
    {
        Ok(output) => {
            println!("{}", output.render());
            // stderr, not the JSON: the harness parses stdout against a versioned
            // schema, and per-layer tallies describe an implementation rather than the
            // measurement contract. A schema bump can follow if the harness ever wants
            // to store them.
            if output.summary.complete { ExitCode::SUCCESS } else { ExitCode::from(2) }
        }
        Err(error) => {
            eprintln!("fdu perf probe: {}", error.0);
            ExitCode::from(1)
        }
    };
    if let Some(report) = measurement.finish() {
        eprint!("{report}");
    }
    exit
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mode {
    AllUnitsCacheHit,
    AllUnitsSeed,
    CodeSloc,
    CodeSlocCacheHit,
    CodeSlocSeed,
    ContentAlternatingUnits,
    ContentBasic,
    ContentBinaryGate,
    ContentCacheHit,
    ContentDisabled,
    ContentOpen,
    ContentQuery,
    ContentSeed,
    DetectAmbiguous,
    DetectResolved,
    DocumentCacheHit,
    DocumentSeed,
    DeltaApply,
    DeltaApplyBatched,
    DeltaApplyLarge,
    GraphExtract,
    GraphMetadata,
    MarkdownProse,
    OpenedDiscovery,
    OpenedSecondReport,
    OpenedFlatSelected,
    OpenedAggregateSelected,
    OpenedOverviewReports,
    IndexSecondReport,
    Query,
    RenderJson,
    RenderJsonString,
    RenderJsonl,
    RenderJsonlString,
    RenderLong,
    RenderPaths,
    RenderYaml,
    RenderYamlString,
    ColdOpenSave,
    DefaultTree,
    Revalidate,
    RootsDefaultTree,
    RootsSummary,
    RowMeasuresTypeMix,
    ScanIndex,
    ScanProducer,
    SnapshotLoad,
    Summary,
    SnapshotSave,
    TextProse,
    ValidateIndex,
}

impl Mode {
    fn parse(value: &str) -> ProbeResult<Self> {
        match value {
            "all-units-cache-hit" => Ok(Self::AllUnitsCacheHit),
            "all-units-seed" => Ok(Self::AllUnitsSeed),
            "code-sloc" => Ok(Self::CodeSloc),
            "code-sloc-cache-hit" => Ok(Self::CodeSlocCacheHit),
            "code-sloc-seed" => Ok(Self::CodeSlocSeed),
            "content-alternating-units" => Ok(Self::ContentAlternatingUnits),
            "content-basic" => Ok(Self::ContentBasic),
            "content-binary-gate" => Ok(Self::ContentBinaryGate),
            "content-cache-hit" => Ok(Self::ContentCacheHit),
            "content-disabled" => Ok(Self::ContentDisabled),
            "content-open" => Ok(Self::ContentOpen),
            "content-query" => Ok(Self::ContentQuery),
            "content-seed" => Ok(Self::ContentSeed),
            "detect-ambiguous" => Ok(Self::DetectAmbiguous),
            "detect-resolved" => Ok(Self::DetectResolved),
            "document-cache-hit" => Ok(Self::DocumentCacheHit),
            "document-seed" => Ok(Self::DocumentSeed),
            "delta-apply" => Ok(Self::DeltaApply),
            "delta-apply-batched" => Ok(Self::DeltaApplyBatched),
            "delta-apply-large" => Ok(Self::DeltaApplyLarge),
            "graph-extract" => Ok(Self::GraphExtract),
            "graph-metadata" => Ok(Self::GraphMetadata),
            "markdown-prose" => Ok(Self::MarkdownProse),
            "opened-discovery" => Ok(Self::OpenedDiscovery),
            "opened-second-report" => Ok(Self::OpenedSecondReport),
            "opened-flat-selected" => Ok(Self::OpenedFlatSelected),
            "opened-aggregate-selected" => Ok(Self::OpenedAggregateSelected),
            "opened-overview-reports" => Ok(Self::OpenedOverviewReports),
            "index-second-report" => Ok(Self::IndexSecondReport),
            "query" => Ok(Self::Query),
            "render-json" => Ok(Self::RenderJson),
            "render-json-string" => Ok(Self::RenderJsonString),
            "render-jsonl" => Ok(Self::RenderJsonl),
            "render-jsonl-string" => Ok(Self::RenderJsonlString),
            "render-long" => Ok(Self::RenderLong),
            "render-paths" => Ok(Self::RenderPaths),
            "render-yaml" => Ok(Self::RenderYaml),
            "render-yaml-string" => Ok(Self::RenderYamlString),
            "revalidate" => Ok(Self::Revalidate),
            "roots-default-tree" => Ok(Self::RootsDefaultTree),
            "roots-summary" => Ok(Self::RootsSummary),
            "row-measures-type-mix" => Ok(Self::RowMeasuresTypeMix),
            "cold-open-save" => Ok(Self::ColdOpenSave),
            "default-tree" => Ok(Self::DefaultTree),
            "scan-index" => Ok(Self::ScanIndex),
            "scan-producer" => Ok(Self::ScanProducer),
            "snapshot-load" => Ok(Self::SnapshotLoad),
            "snapshot-save" => Ok(Self::SnapshotSave),
            "summary" => Ok(Self::Summary),
            "text-prose" => Ok(Self::TextProse),
            "validate-index" => Ok(Self::ValidateIndex),
            _ => Err(ProbeError(format!("unknown mode {value:?}"))),
        }
    }

    const fn name(self) -> &'static str {
        match self {
            Self::AllUnitsCacheHit => "all-units-cache-hit",
            Self::AllUnitsSeed => "all-units-seed",
            Self::CodeSloc => "code-sloc",
            Self::CodeSlocCacheHit => "code-sloc-cache-hit",
            Self::CodeSlocSeed => "code-sloc-seed",
            Self::ContentAlternatingUnits => "content-alternating-units",
            Self::ContentBasic => "content-basic",
            Self::ContentBinaryGate => "content-binary-gate",
            Self::ContentCacheHit => "content-cache-hit",
            Self::ContentDisabled => "content-disabled",
            Self::ContentOpen => "content-open",
            Self::ContentQuery => "content-query",
            Self::ContentSeed => "content-seed",
            Self::DetectAmbiguous => "detect-ambiguous",
            Self::DetectResolved => "detect-resolved",
            Self::DocumentCacheHit => "document-cache-hit",
            Self::DocumentSeed => "document-seed",
            Self::DeltaApply => "delta-apply",
            Self::DeltaApplyBatched => "delta-apply-batched",
            Self::DeltaApplyLarge => "delta-apply-large",
            Self::GraphExtract => "graph-extract",
            Self::GraphMetadata => "graph-metadata",
            Self::MarkdownProse => "markdown-prose",
            Self::OpenedDiscovery => "opened-discovery",
            Self::OpenedSecondReport => "opened-second-report",
            Self::OpenedFlatSelected => "opened-flat-selected",
            Self::OpenedAggregateSelected => "opened-aggregate-selected",
            Self::OpenedOverviewReports => "opened-overview-reports",
            Self::IndexSecondReport => "index-second-report",
            Self::Query => "query",
            Self::RenderJson => "render-json",
            Self::RenderJsonString => "render-json-string",
            Self::RenderJsonl => "render-jsonl",
            Self::RenderJsonlString => "render-jsonl-string",
            Self::RenderLong => "render-long",
            Self::RenderPaths => "render-paths",
            Self::RenderYaml => "render-yaml",
            Self::RenderYamlString => "render-yaml-string",
            Self::Revalidate => "revalidate",
            Self::RootsDefaultTree => "roots-default-tree",
            Self::RootsSummary => "roots-summary",
            Self::RowMeasuresTypeMix => "row-measures-type-mix",
            Self::ColdOpenSave => "cold-open-save",
            Self::DefaultTree => "default-tree",
            Self::ScanIndex => "scan-index",
            Self::ScanProducer => "scan-producer",
            Self::SnapshotLoad => "snapshot-load",
            Self::SnapshotSave => "snapshot-save",
            Self::Summary => "summary",
            Self::TextProse => "text-prose",
            Self::ValidateIndex => "validate-index",
        }
    }
}

#[derive(Debug)]
#[allow(clippy::struct_excessive_bools, reason = "each flag is one independent probe switch")]
struct Arguments {
    mode: Mode,
    root: PathBuf,
    /// Every `--root`, in order; `root` is the first. Only the several-root modes take
    /// more than one, or `--child-roots`, which names each subdirectory of the one root.
    roots: Vec<PathBuf>,
    child_roots: bool,
    snapshot: Option<PathBuf>,
    operations: usize,
    queries: usize,
    repeat: usize,
    oracle_enabled: bool,
    diagnostics: bool,
    worker_policy: fdu_core::scan::WorkerPolicyExperiment,
    /// Attach a [`fdu_core::Progress`] handle and poll it as the command line's ticker
    /// does; see [`prepare_one_shot`].
    progress: bool,
    scan: ScanConfig,
}

impl Arguments {
    fn parse(arguments: impl Iterator<Item = OsString>) -> ProbeResult<Self> {
        let mut arguments = arguments;
        let mode = arguments
            .next()
            .ok_or_else(|| ProbeError("missing probe mode".into()))?
            .into_string()
            .map_err(|_| ProbeError("probe mode must be Unicode".into()))?;
        let mut roots = Vec::new();
        let mut child_roots = false;
        let mut snapshot = None;
        let mut operations = 1_000_usize;
        let mut queries = 1_000_usize;
        let mut repeat = 1_usize;
        let mut oracle_enabled = true;
        let mut diagnostics = false;
        let mut worker_policy = fdu_core::scan::WorkerPolicyExperiment::ShippedOneShot;
        let mut scan = ScanConfig::default();
        // A walk setting or walk trace that an opened root has no option for, so opened
        // discovery would silently measure, and the record would claim, something other
        // than what the command line asked for.
        let mut walk_only_flag = None;
        // Tracked apart from `walk_only_flag`, which only ever refuses these two for
        // opened-discovery: `--diagnostics` is read by scan-producer, scan-index,
        // validate-index, and default-tree (through `prepare_report_with_scan_diagnostics`),
        // while `--worker-policy` is read only by the first three -- default-tree's
        // diagnostics call takes no worker-policy argument, so it never chooses one
        // (fdu-unv3). Every other mode reads neither.
        let mut saw_diagnostics_flag = false;
        let mut saw_worker_policy_flag = false;
        let mut progress = false;
        while let Some(flag) = arguments.next() {
            match flag.to_str() {
                Some("--root") => roots.push(next_path(&mut arguments, "--root")?),
                Some("--child-roots") => child_roots = true,
                Some("--snapshot") => {
                    snapshot = Some(next_path(&mut arguments, "--snapshot")?);
                }
                Some("--operations") => {
                    operations = next_usize(&mut arguments, "--operations")?;
                }
                Some("--queries") => {
                    queries = next_usize(&mut arguments, "--queries")?;
                }
                Some("--repeat") => {
                    repeat = next_usize(&mut arguments, "--repeat")?;
                }
                Some("--no-oracle") => oracle_enabled = false,
                Some("--no-controls") => {
                    // What `--no-gitignore` does for the command line, in every mode that
                    // scans, the one-shot report modes included.
                    scan.read_controls = false;
                    walk_only_flag = Some("--no-controls");
                }
                Some("--diagnostics") => {
                    diagnostics = true;
                    walk_only_flag = Some("--diagnostics");
                    saw_diagnostics_flag = true;
                }
                Some("--worker-policy") => {
                    let value = arguments
                        .next()
                        .ok_or_else(|| ProbeError("--worker-policy requires a value".into()))?;
                    worker_policy = match value.to_str() {
                        Some("shipped") => fdu_core::scan::WorkerPolicyExperiment::ShippedOneShot,
                        Some("repeated") => fdu_core::scan::WorkerPolicyExperiment::RepeatedWindows,
                        Some("staged-gated") => {
                            fdu_core::scan::WorkerPolicyExperiment::StagedGatedWindows
                        }
                        _ => {
                            return Err(ProbeError(format!(
                                "unknown worker policy \"{}\"",
                                value.display()
                            )));
                        }
                    };
                    diagnostics = true;
                    walk_only_flag = Some("--worker-policy");
                    saw_worker_policy_flag = true;
                }
                Some("--progress") => progress = true,
                Some("--batch-size") => {
                    scan.batch_size = next_usize(&mut arguments, "--batch-size")?;
                }
                Some("--order") => {
                    let value = arguments
                        .next()
                        .ok_or_else(|| ProbeError("--order requires a value".into()))?;
                    scan.order = match value.to_str() {
                        Some("breadth-first") => ScanOrder::BreadthFirst,
                        Some("depth-first") => ScanOrder::DepthFirst,
                        _ => {
                            return Err(ProbeError(format!(
                                "unknown order \"{}\"",
                                value.display()
                            )));
                        }
                    };
                    walk_only_flag = Some("--order");
                }
                Some("--threads") => {
                    scan.threads = Some(next_usize(&mut arguments, "--threads")?);
                    walk_only_flag = Some("--threads");
                }
                Some("--max-depth") => {
                    scan.max_depth = Some(next_usize(&mut arguments, "--max-depth")?);
                    walk_only_flag = Some("--max-depth");
                }
                _ => return Err(ProbeError(format!("unknown argument \"{}\"", flag.display()))),
            }
        }
        let root = roots.first().cloned().ok_or_else(|| ProbeError("--root is required".into()))?;
        if operations == 0 || queries == 0 {
            return Err(ProbeError("--operations and --queries must be nonzero".into()));
        }
        if repeat == 0 {
            return Err(ProbeError("--repeat must be nonzero".into()));
        }
        let mode = Mode::parse(&mode)?;
        let several_roots = matches!(mode, Mode::RootsDefaultTree | Mode::RootsSummary);
        if (roots.len() > 1 || child_roots) && !several_roots {
            // One root is what every other mode measures, so a second would be ignored.
            return Err(ProbeError(format!(
                "{} takes one --root: only roots-default-tree and roots-summary take several \
                 or --child-roots",
                mode.name()
            )));
        }
        if child_roots && roots.len() > 1 {
            return Err(ProbeError(
                "--child-roots names the subdirectories of one --root, not of several".into(),
            ));
        }
        if let (
            Mode::OpenedDiscovery
            | Mode::OpenedSecondReport
            | Mode::OpenedFlatSelected
            | Mode::OpenedAggregateSelected
            | Mode::OpenedOverviewReports,
            Some(flag),
        ) = (mode, walk_only_flag)
        {
            // OpenOptions has no such setting: an opened root discovers its whole scope
            // with one breadth-first producer, always observes control state, and has no
            // worker-policy experiment or scan diagnostics to select or record.
            return Err(ProbeError(format!(
                "{flag} does not apply to {}, whose walk is fixed by the opened \
                 root and records no scan diagnostics",
                mode.name()
            )));
        }
        if saw_diagnostics_flag
            && !matches!(
                mode,
                Mode::ScanProducer | Mode::ScanIndex | Mode::ValidateIndex | Mode::DefaultTree
            )
        {
            // Only these four modes produce a `scan_diagnostics` output: the two
            // index-returning scans, their validate-index alias, and the default-tree
            // report, which carries diagnostics through `prepare_report_with_scan_diagnostics`.
            // Every other mode has no field to fill, so accepting the flag would record a
            // run under a trace nothing produced.
            return Err(ProbeError(format!(
                "--diagnostics does not apply to {}: only scan-producer, scan-index, \
                 validate-index, and default-tree read scan diagnostics",
                mode.name()
            )));
        }
        if saw_worker_policy_flag
            && !matches!(mode, Mode::ScanProducer | Mode::ScanIndex | Mode::ValidateIndex)
        {
            // default-tree reads diagnostics but not this: `prepare_report_with_scan_diagnostics`
            // takes no worker-policy argument, so a run recorded under `--worker-policy
            // repeated` would still have used the shipped policy.
            return Err(ProbeError(format!(
                "--worker-policy does not apply to {}: only scan-producer, scan-index, and \
                 validate-index select a worker-policy experiment",
                mode.name()
            )));
        }
        if progress
            && !matches!(
                mode,
                Mode::DefaultTree | Mode::Summary | Mode::RootsDefaultTree | Mode::RootsSummary
            )
        {
            // The handle enters a one-shot report through `prepare_report_with_progress` or
            // `prepare_roots_report_with_progress`, and only these modes prepare one. Every
            // other mode would run without a handle while the record said it had one.
            return Err(ProbeError(format!(
                "--progress does not apply to {}: only default-tree, summary, and their \
                 roots- forms prepare a one-shot report a progress handle can observe",
                mode.name()
            )));
        }
        if progress && diagnostics {
            // No public entry point takes both, so a run asking for both would silently
            // drop one of them.
            return Err(ProbeError(
                "--progress cannot be combined with --diagnostics: \
                 prepare_report_with_scan_diagnostics takes no progress handle"
                    .into(),
            ));
        }
        Ok(Self {
            mode,
            root,
            roots,
            child_roots,
            snapshot,
            operations,
            queries,
            repeat,
            oracle_enabled,
            diagnostics,
            worker_policy,
            progress,
            scan,
        })
    }

    fn snapshot(&self) -> ProbeResult<&Path> {
        self.snapshot
            .as_deref()
            .ok_or_else(|| ProbeError("--snapshot is required for this mode".into()))
    }
}

fn next_path(arguments: &mut impl Iterator<Item = OsString>, flag: &str) -> ProbeResult<PathBuf> {
    arguments
        .next()
        .map(PathBuf::from)
        .ok_or_else(|| ProbeError(format!("{flag} requires a value")))
}

fn next_usize(arguments: &mut impl Iterator<Item = OsString>, flag: &str) -> ProbeResult<usize> {
    let value = arguments.next().ok_or_else(|| ProbeError(format!("{flag} requires a value")))?;
    let value = value.to_str().ok_or_else(|| ProbeError(format!("{flag} must be Unicode")))?;
    value.parse().map_err(|_| ProbeError(format!("{flag} must be a positive integer")))
}

/// Run the measured component `--repeat` times and report the last iteration.
///
/// This exists for sampling profilers, not for timing. A single scan of a large tree
/// finishes in a few hundred milliseconds, which at a 1 ms sampling interval is a few
/// hundred stacks — enough to see the top frame and not much else. Repeating the work
/// in one process buys resolution without changing what the code does.
///
/// Timing evidence never comes from a repeated run: by the second iteration the page
/// cache, the allocator, and the branch predictors are all warmer than any real
/// invocation would find them. The harness measures `--repeat 1` and profiles
/// separately, and the two are reported separately.
fn execute_repeated(arguments: &Arguments) -> ProbeResult<ProbeOutput> {
    for _ in 1..arguments.repeat {
        black_box(execute(arguments)?);
    }
    let mut output = execute(arguments)?;
    output.oracle_enabled = arguments.oracle_enabled;
    Ok(output)
}

fn execute(arguments: &Arguments) -> ProbeResult<ProbeOutput> {
    match arguments.mode {
        Mode::AllUnitsCacheHit => content_open(arguments, true, all_units_request()),
        Mode::AllUnitsSeed => {
            let mut output = content_open(arguments, false, all_units_request())?;
            output.summary.complete = true;
            Ok(output)
        }
        Mode::CodeSloc => content_analysis(arguments, code_request()),
        Mode::CodeSlocCacheHit => content_open(arguments, true, code_request()),
        Mode::CodeSlocSeed => {
            let mut output = content_open(arguments, false, code_request())?;
            output.summary.complete = true;
            Ok(output)
        }
        Mode::ContentAlternatingUnits => content_alternating_units(arguments),
        Mode::ContentBasic | Mode::ContentBinaryGate => {
            content_analysis(arguments, basic_request())
        }
        Mode::ContentCacheHit => content_open(arguments, true, basic_request()),
        Mode::ContentDisabled => content_analysis(arguments, AnalysisRequest::default()),
        Mode::ContentOpen => content_open(arguments, false, basic_request()),
        Mode::ContentQuery => content_query(arguments),
        Mode::ContentSeed => {
            let mut output = content_open(arguments, false, basic_request())?;
            output.summary.complete = true;
            Ok(output)
        }
        Mode::DetectAmbiguous => classification_probe(arguments, true),
        Mode::DetectResolved => classification_probe(arguments, false),
        Mode::DocumentCacheHit => content_open(arguments, true, document_request()),
        Mode::DocumentSeed => {
            let mut output = content_open(arguments, false, document_request())?;
            output.summary.complete = true;
            Ok(output)
        }
        Mode::ScanProducer => scan_producer(arguments),
        Mode::ScanIndex | Mode::ValidateIndex => scan_index(arguments),
        Mode::SnapshotSave => snapshot_save(arguments),
        Mode::ColdOpenSave => cold_open_save(arguments),
        Mode::DefaultTree => default_tree(arguments),
        Mode::SnapshotLoad => snapshot_load(arguments),
        Mode::Summary => summary_tier(arguments),
        Mode::Revalidate => revalidate(arguments),
        Mode::RootsDefaultTree => roots_report(arguments, true),
        Mode::RootsSummary => roots_report(arguments, false),
        Mode::RowMeasuresTypeMix => row_measures_type_mix(arguments),
        Mode::DeltaApply | Mode::DeltaApplyLarge => delta_apply(arguments),
        Mode::DeltaApplyBatched => delta_apply_batched(arguments),
        Mode::GraphExtract => graph_export(arguments, true),
        Mode::GraphMetadata => graph_export(arguments, false),
        Mode::OpenedDiscovery => opened_discovery(arguments),
        Mode::OpenedSecondReport => opened_second_report(arguments),
        Mode::OpenedFlatSelected => opened_selected_read(arguments, SelectedRead::Flat),
        Mode::OpenedAggregateSelected => opened_selected_read(arguments, SelectedRead::Aggregate),
        Mode::OpenedOverviewReports => opened_selected_read(arguments, SelectedRead::Overview),
        Mode::IndexSecondReport => index_second_report(arguments),
        Mode::MarkdownProse | Mode::TextProse => content_analysis(arguments, document_request()),
        Mode::Query => query(arguments),
        Mode::RenderJson => render_report(arguments, fdu_core::report_format::Format::Json, false),
        Mode::RenderJsonString => {
            render_report(arguments, fdu_core::report_format::Format::Json, true)
        }
        Mode::RenderJsonl => {
            render_report(arguments, fdu_core::report_format::Format::Jsonl, false)
        }
        Mode::RenderJsonlString => {
            render_report(arguments, fdu_core::report_format::Format::Jsonl, true)
        }
        Mode::RenderLong => render_report(arguments, fdu_core::report_format::Format::Long, false),
        Mode::RenderPaths => {
            render_report(arguments, fdu_core::report_format::Format::Paths, false)
        }
        Mode::RenderYaml => render_report(arguments, fdu_core::report_format::Format::Yaml, false),
        Mode::RenderYamlString => {
            render_report(arguments, fdu_core::report_format::Format::Yaml, true)
        }
    }
}

/// Serialize one unbounded tree and file listing after an untimed retained-index setup.
///
/// The plain mode calls the product's streaming `write` path through a byte-counting
/// discard writer. The `-string` control calls `render`, retaining the complete document
/// until the timed component ends. Both construct the same report before the timer starts,
/// so their component wall time and allocation deltas isolate serialization. Process RSS
/// still includes the common scan, index, and report; compare paired modes on one subject
/// and treat a flat result as "the shared baseline dominated", not as zero writer memory.
/// A one-off run is diagnostic only: CPU or speed conclusions require the harness's
/// interleaved paired protocol under one declared host-pressure regime.
fn render_report(
    arguments: &Arguments,
    format: fdu_core::report_format::Format,
    materialize: bool,
) -> ProbeResult<ProbeOutput> {
    let views = if matches!(
        format,
        fdu_core::report_format::Format::Paths | fdu_core::report_format::Format::Long
    ) {
        vec![ViewSpec::Files]
    } else {
        vec![ViewSpec::Tree, ViewSpec::Files]
    };
    let (index, report) = report_for_render(arguments, views)?;

    let counters = begin_component_counters();
    let started = Instant::now();
    let bytes = if materialize {
        let rendered = fdu_core::report_format::render(&report, format, false)?;
        let bytes = rendered.len();
        black_box(rendered);
        bytes
    } else {
        let mut writer = CountingWriter::default();
        fdu_core::report_format::write(&report, format, false, &mut writer)?;
        writer.bytes
    };
    black_box(bytes);
    let component = started.elapsed();
    let counters = finish_component_counters(counters.as_ref());

    let mut summary = summarize_index(arguments, &index)?;
    summary.counters = counters;
    summary.errors = u64::try_from(report.status.errors.len()).unwrap_or(u64::MAX);
    summary.complete = report.status.complete;
    Ok(ProbeOutput::new(arguments.mode, "report-retained", component, summary))
}

fn report_for_render(
    arguments: &Arguments,
    views: Vec<ViewSpec>,
) -> ProbeResult<(Index, fdu_core::query::Report)> {
    let (index, scan) = fdu_core::scan::scan_into_index(&arguments.root, &arguments.scan)?;
    if !scan.is_complete() {
        return Err(ProbeError("report render setup scan was partial".into()));
    }
    let mut query = Query { views, ..Query::default() };
    query.selection.depth = Some(Bound::All);
    query.selection.limit = Some(Bound::All);
    let now = std::time::SystemTime::now();
    let request = Request::new(
        Basis::new(
            index.root_path().to_path_buf(),
            arguments.scan.clone().into(),
            index.content_set(),
        ),
        query,
        now,
    );
    let report = fdu_core::query::report(&index, &request, now, None)?;
    Ok((index, report))
}

/// Time unbounded tree report construction with per-directory `TypeMix` row measures.
fn row_measures_type_mix(arguments: &Arguments) -> ProbeResult<ProbeOutput> {
    let (index, scan) = fdu_core::scan::scan_into_index(&arguments.root, &arguments.scan)?;
    if !scan.is_complete() {
        return Err(ProbeError("row-measures-type-mix setup scan was partial".into()));
    }
    let mut query = Query { views: vec![ViewSpec::Tree], ..Query::default() };
    query.selection.depth = Some(Bound::All);
    query.selection.limit = Some(Bound::All);
    query.selection.type_mix = Some(Bound::Limit(3));
    let now = std::time::SystemTime::now();
    let request = Request::new(
        Basis::new(
            index.root_path().to_path_buf(),
            arguments.scan.clone().into(),
            index.content_set(),
        ),
        query,
        now,
    );
    let counters = begin_component_counters();
    let started = Instant::now();
    let report = fdu_core::query::report(&index, &request, now, None)?;
    black_box(&report);
    let component = started.elapsed();
    let counters = finish_component_counters(counters.as_ref());

    let mut summary = summarize_index(arguments, &index)?;
    summary.counters = counters;
    summary.errors = u64::try_from(report.status.errors.len()).unwrap_or(u64::MAX);
    summary.complete = report.status.complete;
    Ok(ProbeOutput::new(arguments.mode, "report-retained", component, summary))
}

/// Time streaming graph export (metadata-only or full code-structure) over a prepared capture.
fn graph_export(arguments: &Arguments, include_structure: bool) -> ProbeResult<ProbeOutput> {
    let (basis, delivery) = open_plan(
        &arguments.root,
        &arguments.scan,
        CachePolicy::Off,
        None,
        AnalysisRequest::default(),
    );
    let query = Query { views: vec![ViewSpec::Summary], ..Query::default() };
    let request = Request::new(basis, query, std::time::SystemTime::now());
    let roots = fdu_core::query::RootsRequest::resolve(
        std::slice::from_ref(&arguments.root),
        request,
        &delivery,
    )?;
    let mut capture = fdu_core::prepare_capture(&roots, &delivery)?;
    let _ = capture.take_pending_save().join_all();
    if !capture.report()?.status.complete {
        return Err(ProbeError("graph export setup capture was partial".into()));
    }
    let options = if include_structure {
        fdu_core::graph::GraphExportOptions::structure()
    } else {
        fdu_core::graph::GraphExportOptions::metadata()
    };
    let registry = fdu_core::structure::StructureRegistry::builtin();
    if let Err(reason) = options.validate(&registry) {
        return Err(ProbeError(reason));
    }

    let counters = begin_component_counters();
    let started = Instant::now();
    let mut writer = CountingWriter::default();
    let (complete, errors, analyzed, records, digest_record) = if include_structure {
        let outcome = capture
            .write_graph(&options, fdu_core::graph::GraphEncoding::JsonLines, &mut writer)
            .map_err(|error| ProbeError(format!("graph export failed: {error}")))?;
        let cov = outcome.coverage;
        // Only operational I/O failures belong in `summary.errors` / `summary.complete`,
        // matching `content_analysis`: real source trees routinely contain syntax-error test
        // fixtures, non-UTF-8 files, or files above per-file caps. Every coverage counter
        // (admitted, inapplicable, unsupported, capped, parse_err, io_err, entities,
        // relations) remains hashed into `content_digest` so cross-variant oracles still
        // verify exact parity.
        let record = format!(
            "fdu-graph-structure-v1\0admitted={}\0inapplicable={}\0unsupported={}\0capped={}\0parse_err={}\0io_err={}\0entities={}\0relations={}",
            cov.admitted_files,
            cov.inapplicable_files,
            cov.unsupported_files,
            cov.capped_files,
            cov.parse_error_files,
            cov.io_error_files,
            cov.entities,
            cov.relations,
        );
        black_box(&outcome);
        (
            outcome.status.inventory_complete
                && outcome.status.controls_complete
                && cov.io_error_files == 0,
            cov.io_error_files,
            cov.admitted_files,
            cov.entities.saturating_add(cov.relations),
            record,
        )
    } else {
        let status = capture
            .write_metadata_graph_with_status(
                fdu_core::graph::GraphEncoding::JsonLines,
                &mut writer,
            )
            .map_err(|error| ProbeError(format!("metadata graph export failed: {error}")))?;
        let record = format!(
            "fdu-graph-metadata-v1\0complete={}\0bytes={}",
            status.is_complete(),
            writer.bytes,
        );
        black_box(&status);
        (status.is_complete(), 0, 0, u64::try_from(writer.bytes).unwrap_or(u64::MAX), record)
    };
    black_box(writer.bytes);
    let component = started.elapsed();
    let counters = finish_component_counters(counters.as_ref());

    let inventory = capture.graph_inventory();
    let root_index = inventory
        .roots()
        .first()
        .ok_or_else(|| ProbeError("graph export capture had no root index".into()))?
        .index();
    let mut summary = summarize_index(arguments, root_index)?;
    summary.counters = counters;
    summary.complete = complete;
    summary.errors = errors;
    summary.content_analyzed = analyzed;
    summary.content_records = records;
    summary.content_digest = Some(hex(&Sha256::digest(digest_record.as_bytes())));
    Ok(ProbeOutput::new(
        arguments.mode,
        if include_structure { "graph-structure" } else { "graph-metadata" },
        component,
        summary,
    ))
}

/// Time alternating warm per-unit sidecar restores (code then documents) on one seeded snapshot.
fn content_alternating_units(arguments: &Arguments) -> ProbeResult<ProbeOutput> {
    let snapshot = arguments.snapshot()?.to_path_buf();
    let (code_basis, mut code_delivery) = open_plan(
        &arguments.root,
        &arguments.scan,
        CachePolicy::Auto,
        Some(snapshot.clone()),
        code_request(),
    );
    code_delivery.stale_ok = true;
    let (doc_basis, mut doc_delivery) = open_plan(
        &arguments.root,
        &arguments.scan,
        CachePolicy::Auto,
        Some(snapshot.clone()),
        document_request(),
    );
    doc_delivery.stale_ok = true;

    let counters = begin_component_counters();
    let started = Instant::now();
    let (code_index, code_report) = fdu_core::open(&code_basis, &code_delivery)?;
    // Drop the first index before opening the second so peak RSS reflects one retained
    // index at a time rather than holding both full indexes resident simultaneously.
    drop(code_index);
    let (doc_index, doc_report) = fdu_core::open(&doc_basis, &doc_delivery)?;
    let component = started.elapsed();
    let counters = finish_component_counters(counters.as_ref());

    if code_report.path_taken != fdu_core::OpenPath::CacheOnly
        || doc_report.path_taken != fdu_core::OpenPath::CacheOnly
    {
        return Err(ProbeError(format!(
            "content-alternating-units missed warm cache (code={:?}, documents={:?})",
            code_report.path_taken, doc_report.path_taken,
        )));
    }
    let fresh_applied = code_report
        .analysis
        .as_ref()
        .map_or(0, |a| a.applied)
        .saturating_add(doc_report.analysis.as_ref().map_or(0, |a| a.applied));
    if fresh_applied > 0 {
        return Err(ProbeError(format!(
            "content-alternating-units performed fresh analysis on {fresh_applied} files instead of sidecar restore"
        )));
    }

    let mut summary = summarize_index(arguments, &doc_index)?;
    attach_content_summary(&mut summary, &doc_index);
    summary.counters = counters;
    summary.content_cache_hits =
        code_report.content_cache.hits.saturating_add(doc_report.content_cache.hits);
    summary.content_candidates = code_report
        .analysis
        .as_ref()
        .map_or(0, |a| a.candidates)
        .saturating_add(doc_report.analysis.as_ref().map_or(0, |a| a.candidates));
    summary.content_applied = fresh_applied;
    summary.complete = code_report.is_complete() && doc_report.is_complete();
    summary.errors = u64::try_from(code_report.scan.errors.len() + doc_report.scan.errors.len())
        .unwrap_or(u64::MAX);
    summary.snapshot_bytes = snapshot.metadata().ok().map(|metadata| metadata.len());
    Ok(ProbeOutput::new(arguments.mode, "content-cache", component, summary))
}

#[derive(Default)]
struct CountingWriter {
    bytes: usize,
}

impl std::io::Write for CountingWriter {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.bytes = self.bytes.saturating_add(bytes.len());
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn classification_probe(arguments: &Arguments, ambiguous: bool) -> ProbeResult<ProbeOutput> {
    let (index, scan) = fdu_core::scan::scan_into_index(&arguments.root, &arguments.scan)?;
    if !scan.is_complete() {
        return Err(ProbeError("classification probe setup scan was partial".into()));
    }
    let resolved = [
        "src/main.rs",
        "src/lib.py",
        "web/app.ts",
        "docs/guide.md",
        "data/config.json",
        "assets/photo.png",
        "archive.tar.zst",
        "Makefile",
    ];
    let ambiguous_cases = [
        ("include/value.h", b"namespace demo { constexpr int value = 1; }\n" as &[u8]),
        ("script.inc", b"# vim: set filetype=rust:\nfn main() {}\n"),
        ("manual.1", b".TH FDU 1\n.SH NAME\nfdu - disk usage\n"),
        ("document.unknown", b"<?xml version=\"1.0\"?><root/>"),
        ("download", b"%PDF-1.7\nfixture"),
        ("program", b"#!/usr/bin/env python3\nprint('ok')\n"),
    ];
    let started = Instant::now();
    let mut observed = 0_u64;
    for iteration in 0..arguments.operations {
        let classification = if ambiguous {
            let (path, prefix) = ambiguous_cases[iteration % ambiguous_cases.len()];
            fdu_core::classify::classify_path_with_prefix(Path::new(path), Some(prefix))
        } else {
            fdu_core::classify::classify_path(Path::new(resolved[iteration % resolved.len()]))
        };
        observed = observed.saturating_add(
            u64::try_from(classification.file_type.as_str().len()).unwrap_or(u64::MAX),
        );
        black_box(classification);
    }
    let component = started.elapsed();
    let mut summary = summarize_index(arguments, &index)?;
    summary.query_iterations = u64::try_from(arguments.operations).unwrap_or(u64::MAX);
    summary.query_observations = observed;
    Ok(ProbeOutput::new(arguments.mode, "synthetic", component, summary))
}

/// Keep the scanner's semantic scope and its operational settings on their respective
/// execution-plan axes, matching the command line's one-shot route.
fn open_plan(
    root: &Path,
    scan: &ScanConfig,
    policy: CachePolicy,
    cache_path: Option<PathBuf>,
    analysis: AnalysisRequest,
) -> (Basis, Delivery) {
    let basis = Basis::new(root.to_path_buf(), scan.clone().into(), analysis.profile);
    let mut delivery = Delivery::new(policy, cache_path);
    delivery.workers = Workers { scan: scan.threads, analysis: analysis.workers };
    delivery.batch_size = scan.batch_size;
    delivery.order = scan.order;
    (basis, delivery)
}

fn basic_request() -> AnalysisRequest {
    AnalysisRequest::new(AnalysisSet::NONE.with_lines(), 0)
}

/// Every unit, as `--analyze all` asks: one sidecar per unit, each restored on a warm
/// open.
fn all_units_request() -> AnalysisRequest {
    AnalysisRequest::new(AnalysisSet::ALL, 0)
}

fn code_request() -> AnalysisRequest {
    AnalysisRequest::new(AnalysisSet::NONE.with_code(), 0)
}

/// The words analyzer, with its shared line pass.
///
/// Also what the grouped `content-query` job analyzes before it times its four views:
/// `documents` needs `words` on a held basis, so a lines-only index can no longer answer
/// them. That job analyzed lines only before this change, so its timings before and after
/// are different regimes; the performance runbook's pickup records it.
fn document_request() -> AnalysisRequest {
    AnalysisRequest::new(AnalysisSet::NONE.with_words(), 0)
}

fn content_analysis(arguments: &Arguments, request: AnalysisRequest) -> ProbeResult<ProbeOutput> {
    let (mut index, scan) = fdu_core::scan::scan_into_index(&arguments.root, &arguments.scan)?;
    if !scan.is_complete() {
        return Err(ProbeError("content-analysis setup scan was partial".into()));
    }
    let enabled = request.profile.is_enabled();
    let started = Instant::now();
    let report = fdu_core::content::analyze_index(&mut index, request);
    black_box(report);
    let component = started.elapsed();
    let mut summary = summarize_index(arguments, &index)?;
    attach_content_summary(&mut summary, &index);
    summary.content_candidates = report.candidates;
    summary.content_applied = report.applied;
    summary.complete = scan.is_complete() && (!enabled || report.is_complete());
    Ok(ProbeOutput::new(arguments.mode, "scan", component, summary))
}

fn content_open(
    arguments: &Arguments,
    stale_ok: bool,
    analysis: AnalysisRequest,
) -> ProbeResult<ProbeOutput> {
    let snapshot = arguments.snapshot()?.to_path_buf();
    let (basis, mut delivery) = open_plan(
        &arguments.root,
        &arguments.scan,
        CachePolicy::Auto,
        Some(snapshot.clone()),
        analysis,
    );
    delivery.stale_ok = stale_ok;
    let started = Instant::now();
    let (index, report) = fdu_core::open(&basis, &delivery)?;
    let component = started.elapsed();
    let mut summary = summarize_index(arguments, &index)?;
    attach_content_summary(&mut summary, &index);
    summary.content_cache_hits = report.content_cache.hits;
    if let Some(analysis) = report.analysis {
        summary.content_candidates = analysis.candidates;
        summary.content_applied = analysis.applied;
    }
    summary.complete = report.is_complete();
    summary.errors = u64::try_from(report.scan.errors.len()).unwrap_or(u64::MAX);
    summary.snapshot_bytes = snapshot.metadata().ok().map(|metadata| metadata.len());
    let source = match report.path_taken {
        fdu_core::OpenPath::ColdScan => "cold-scan",
        fdu_core::OpenPath::WarmRevalidate => "warm-revalidate",
        fdu_core::OpenPath::CacheOnly => "content-cache",
    };
    Ok(ProbeOutput::new(arguments.mode, source, component, summary))
}

fn content_query(arguments: &Arguments) -> ProbeResult<ProbeOutput> {
    let (mut index, scan) = fdu_core::scan::scan_into_index(&arguments.root, &arguments.scan)?;
    if !scan.is_complete() {
        return Err(ProbeError("content-query setup scan was partial".into()));
    }
    let analysis = fdu_core::content::analyze_index(&mut index, document_request());
    let query = Query {
        views: vec![ViewSpec::Types, ViewSpec::Families, ViewSpec::Languages, ViewSpec::Documents],
        ..Query::default()
    };
    let read = Request::new(
        Basis::new(
            index.root_path().to_path_buf(),
            arguments.scan.clone().into(),
            index.content_set(),
        ),
        query,
        std::time::SystemTime::now(),
    );
    let started = Instant::now();
    for _ in 0..arguments.queries {
        black_box(
            fdu_core::query::report(&index, &read, std::time::UNIX_EPOCH, None).expect("report"),
        );
    }
    let component = started.elapsed();
    let oracle_report =
        fdu_core::query::report(&index, &read, std::time::UNIX_EPOCH, None).expect("oracle report");
    verify_content_query_report(&index, &read, &oracle_report)?;
    let mut summary = summarize_index(arguments, &index)?;
    attach_content_summary(&mut summary, &index);
    summary.content_candidates = analysis.candidates;
    summary.content_applied = analysis.applied;
    summary.query_iterations = u64::try_from(arguments.queries).unwrap_or(u64::MAX);
    summary.complete = analysis.is_complete();
    Ok(ProbeOutput::new(arguments.mode, "scan", component, summary))
}

/// Compare the measured multi-view answer with each view's independent report path.
///
/// The timed loop discards its reports, while the historical probe oracle covers only
/// retained index and content facts. This outside-timer differential makes row values,
/// totals, ordering, and projection part of the timing evidence without charging the
/// measured component for validation.
fn verify_content_query_report(
    index: &Index,
    request: &Request,
    combined: &fdu_core::query::Report,
) -> ProbeResult<()> {
    if combined.requested_views != request.query.views
        || combined.sections.len() != request.query.views.len()
    {
        return Err(ProbeError(
            "content-query report omitted or reordered a requested view".into(),
        ));
    }
    for (position, view) in request.query.views.iter().copied().enumerate() {
        let actual = &combined.sections[position];
        if actual.view() != view {
            return Err(ProbeError(format!(
                "content-query section {position} answered {:?} instead of {view:?}",
                actual.view()
            )));
        }
        let mut independent = request.clone();
        independent.query.views = vec![view];
        independent.query.omitted_views.clear();
        let expected = fdu_core::query::report(index, &independent, std::time::UNIX_EPOCH, None)?;
        let Some(expected) = expected.sections.first() else {
            return Err(ProbeError(format!("content-query independent {view:?} report was empty")));
        };
        if format!("{actual:?}") != format!("{expected:?}") {
            return Err(ProbeError(format!(
                "content-query combined {view:?} section disagreed with its independent report"
            )));
        }
    }
    Ok(())
}

fn scan_producer(arguments: &Arguments) -> ProbeResult<ProbeOutput> {
    let mut summary = Summary::default();
    let started = Instant::now();
    let report = if arguments.diagnostics {
        let (report, diagnostics) = fdu_core::scan::scan_with_policy_diagnostics(
            &arguments.root,
            &arguments.scan,
            &mut |observation| summary.observe(&observation),
            arguments.worker_policy,
        )?;
        summary.scan_diagnostics = Some(diagnostics);
        report
    } else {
        fdu_core::scan::scan(&arguments.root, &arguments.scan, &mut |observation| {
            summary.observe(&observation);
        })?
    };
    let component = started.elapsed();
    summary.entries = summary.entries.saturating_add(1);
    summary.dirs = summary.dirs.saturating_add(1);
    summary.dirs_read = report.dirs_read;
    summary.attribution = Some(report.attribution);
    summary.errors = u64::try_from(report.errors.len()).unwrap_or(u64::MAX);
    summary.complete = report.is_complete();
    if summary.complete && arguments.oracle_enabled {
        // The exact oracle is deliberately outside the component timer. A producer
        // summary that is faster because it skipped, duplicated, or misclassified an
        // entry must never become an accepted performance sample.
        let (validation_index, validation_report) =
            fdu_core::scan::scan_into_index(&arguments.root, &arguments.scan)?;
        if !validation_report.is_complete() {
            return Err(ProbeError("scan-producer validation scan was partial".into()));
        }
        let validation = summarize_index(arguments, &validation_index)?;
        validate_producer_summary(&summary, &validation)?;
        summary.engine_digest = validation.engine_digest;
        summary.index_len = validation.index_len;
    }
    Ok(ProbeOutput::new(arguments.mode, "scan", component, summary))
}

fn validate_producer_summary(producer: &Summary, validation: &Summary) -> ProbeResult<()> {
    let matches = producer.entries == validation.entries
        && producer.files == validation.files
        && producer.dirs == validation.dirs
        && producer.symlinks == validation.symlinks
        && producer.other == validation.other
        && producer.apparent_bytes == validation.apparent_bytes
        && producer.allocated_bytes == validation.allocated_bytes
        && producer.newest_file_mtime_ns == validation.newest_file_mtime_ns;
    if !matches {
        return Err(ProbeError(
            "scan-producer compact summary disagreed with exact validation".into(),
        ));
    }
    Ok(())
}

fn scan_index(arguments: &Arguments) -> ProbeResult<ProbeOutput> {
    let counters = begin_component_counters();
    let started = Instant::now();
    let (index, report, diagnostics) = if arguments.diagnostics {
        let (index, report, diagnostics) = fdu_core::scan::scan_into_index_with_policy_diagnostics(
            &arguments.root,
            &arguments.scan,
            arguments.worker_policy,
        )?;
        (index, report, Some(diagnostics))
    } else {
        let (index, report) = fdu_core::scan::scan_into_index(&arguments.root, &arguments.scan)?;
        (index, report, None)
    };
    let component = started.elapsed();
    let counters = finish_component_counters(counters.as_ref());
    let mut summary = summarize_index(arguments, &index)?;
    summary.counters = counters;
    summary.scan_diagnostics = diagnostics;
    summary.dirs_read = report.dirs_read;
    summary.attribution = Some(report.attribution);
    summary.errors = u64::try_from(report.errors.len()).unwrap_or(u64::MAX);
    summary.complete = report.is_complete();
    Ok(ProbeOutput::new(arguments.mode, "scan", component, summary))
}

/// The aggregate tier: five exact tallies, no retained index, no snapshot.
///
/// Under `--no-controls` this is `fdu --no-gitignore --view summary`: the plan
/// `plan_report` selects when a caller asks one unfiltered question, reads no
/// `.gitignore`, and keeps nothing. Without it the mode runs `fdu --view summary`, whose
/// scan observes `.gitignore` as the command line does by default. Until fdu-1ovb that
/// fell closed to the index, because the transient tier kept no table to classify the
/// summary's ignored share with (fdu-elnn); it now keeps the control table and folds the
/// share, so a controls-on run measures the index on a build without that change and the
/// transient tier on one with it. The aggregate tier is the tier closest to the machine
/// floor (1.20x on the primary synthetic subject, 1.59x on `/usr`) and it was the only
/// tier with no probe mode, so every number about it came from the command line and
/// carried process spawn, argument parsing, canonicalization and rendering. exp-043 and
/// exp-044 both resolved on wall changes of +0.67% and -1.15% while user CPU fell 40% and
/// 50%, with no component timer available to tell dilution from a real effect.
///
/// The blocker recorded against this in `fdu-tyjx` was that the planner was
/// `pub(crate)`, so an example could not reach the tier at all. `fdu-z7sp` has since
/// exported `prepare_report` for an unrelated reason -- a library caller wanting one
/// report without retaining an index -- and that is the whole API this needs.
///
/// **The oracle is different here, and it has to be.** Every other mode returns
/// `engine_digest`, a multiset hash over every entry the index retained. This tier
/// retains nothing to hash. What it can prove is that its five tallies agree with an
/// independent walk, which is the same check the tool comparison already makes against
/// third-party walkers; `Job.oracle` selects it. A tier that reported no oracle at all
/// would be a tier whose speed nobody could trust.
fn summary_tier(arguments: &Arguments) -> ProbeResult<ProbeOutput> {
    // `cache_path: None` with `CachePolicy::Off` is what keeps the planner on the transient
    // tier: `On` would demand an index to write, and a stale answer a snapshot to read. Off
    // is also what the measured invocation uses.
    let (basis, delivery) = open_plan(
        &arguments.root,
        &arguments.scan,
        CachePolicy::Off,
        None,
        AnalysisRequest::default(),
    );
    let query = Query { views: vec![ViewSpec::Summary], ..Query::default() };

    let request = Request::new(basis, query, std::time::SystemTime::now());
    let started = Instant::now();
    // `performance` is what the command line prints in its footer; this tier's tallies
    // come out of the report itself, so it is read only to check an attached handle.
    let (report, pending, performance, progress) =
        prepare_one_shot(arguments, &request, &delivery)?;
    let component = started.elapsed();
    verify_progress(progress.as_ref(), &performance)?;
    // Nothing to join on this tier -- it writes no cache -- but joining is what the
    // command line does, and a mode that skipped it would stop measuring the same thing
    // the moment the tier ever gained a write.
    pending.join()?;

    let row = report
        .sections
        .iter()
        .find_map(|section| match section {
            fdu_core::query::Section::Summary(row) => Some(*row),
            _ => None,
        })
        .ok_or_else(|| ProbeError("summary plan returned no summary section".to_string()))?;

    let mut summary = Summary {
        files: row.files,
        dirs: row.dirs,
        apparent_bytes: u128::from(row.bytes),
        allocated_bytes: u128::from(row.allocated),
        newest_file_mtime_ns: row.newest_file.map(|times| times.modified),
        // Deliberately absent rather than zero: this tier never observed an index, and a
        // zero digest would read as "no entries" to an oracle rather than "not offered".
        engine_digest: None,
        index_len: None,
        ..Summary::default()
    };
    summary.errors = u64::try_from(report.status.errors.len()).unwrap_or(u64::MAX);
    summary.complete = report.status.complete;
    // The walk counted more than the summary reports -- symlinks and other kinds are
    // observed and then deliberately not tallied -- so entries is the honest total of
    // what this tier can speak for, not of what it touched.
    summary.entries = row.files + row.dirs;
    Ok(ProbeOutput::new(arguments.mode, "scan", component, summary))
}

/// The default command, `fdu <dir>`: scan, index, and rendered tree.
///
/// This is the path a user takes by typing nothing else, and no ledger job measured it
/// before this mode existed: `cold-scan-index`, the proxy every cumulative checkpoint
/// used, is the walk plus the index build and excludes the render and, until the default
/// stopped writing one, the snapshot write, which the cache-layers plan priced at about a
/// third of a default run. Two defects found in the PR #38 review live in exactly that
/// blind spot (`fdu-2um8`, `fdu-n75m`).
///
/// Faithful to the command line rather than to the cheapest probe-able shape: cache
/// policy `Auto` with a real cache path, the tree view at its default depth, the text
/// renderer run to completion, and any save joined before returning -- which is what the
/// command line does before it exits. Under `Auto` a one-shot metadata report neither
/// reads nor writes the snapshot, so a run over a tree whose snapshot a session left
/// behind scans cold and leaves the file alone; `snapshot_written` says whether it did.
///
/// The oracle is `tallies`, read off the tree's root node, because the index is consumed
/// inside `prepare_report` and never returned -- the same reason the aggregate tier has no
/// digest. The five numbers the user sees at the top of the tree are what is checked.
fn default_tree(arguments: &Arguments) -> ProbeResult<ProbeOutput> {
    let snapshot = arguments.snapshot()?.to_path_buf();
    let identity_before = snapshot_identity(&snapshot);
    // Preserve `.gitignore` observation (or `--no-controls`) from the probe's scan
    // settings, matching the command line's `--no-gitignore` scope.
    let (basis, delivery) = open_plan(
        &arguments.root,
        &arguments.scan,
        CachePolicy::Auto,
        Some(snapshot.clone()),
        AnalysisRequest::default(),
    );
    let query = Query { views: vec![ViewSpec::Tree], ..Query::default() };

    let request = Request::new(basis, query, std::time::SystemTime::now());
    let counters = begin_component_counters();
    let started = Instant::now();
    let (report, pending, performance, scan_diagnostics, progress) = if arguments.diagnostics {
        let (report, pending, performance, diagnostics) =
            fdu_core::prepare_report_with_scan_diagnostics(&request, &delivery)?;
        (report, pending, performance, diagnostics, None)
    } else {
        let (report, pending, performance, progress) =
            prepare_one_shot(arguments, &request, &delivery)?;
        (report, pending, performance, None, progress)
    };
    // Rendered to a string the way the command line renders into its writer; the bytes
    // are not printed because stdout carries this probe's JSON, and `black_box` keeps the
    // render from being optimised away as an unused value.
    let rendered =
        fdu_core::report_format::render(&report, fdu_core::report_format::Format::Text, false)?;
    black_box(rendered.len());
    pending.join()?;
    let component = started.elapsed();
    let counters = finish_component_counters(counters.as_ref());
    verify_progress(progress.as_ref(), &performance)?;

    let root = report
        .sections
        .iter()
        .find_map(|section| match section {
            fdu_core::query::Section::Tree { root: node, .. } => node.as_deref(),
            _ => None,
        })
        .ok_or_else(|| ProbeError("default tree returned no tree section".to_string()))?;
    let identity_after = snapshot_identity(&snapshot);

    let mut summary = Summary {
        files: root.files,
        dirs: root.dirs,
        apparent_bytes: u128::from(root.bytes),
        allocated_bytes: u128::from(root.allocated),
        newest_file_mtime_ns: root.newest_file.map(|times| times.modified),
        // Absent rather than zero, as for the aggregate tier: the index was consumed
        // inside `prepare_report`, so this mode has no digest to offer and says so.
        engine_digest: None,
        index_len: None,
        ..Summary::default()
    };
    summary.errors = u64::try_from(report.status.errors.len()).unwrap_or(u64::MAX);
    summary.counters = counters;
    summary.scan_diagnostics = scan_diagnostics;
    summary.complete = report.status.complete;
    summary.entries = root.files + root.dirs;
    summary.snapshot_bytes = snapshot.metadata().ok().map(|metadata| metadata.len());
    // A rewrite lands a fresh temporary and renames it over the path, so the file's
    // identity changes; a run that found the bytes identical leaves the file in place
    // and only moves its mtime. Identity, not mtime, is therefore the signal, and it is
    // the number a reader of this job wants beside the wall time.
    summary.snapshot_written = Some(identity_after.is_some() && identity_after != identity_before);
    Ok(ProbeOutput::new(arguments.mode, "scan", component, summary))
}

/// `roots-default-tree` (`tree`) and `roots-summary`: the default tree or the summary
/// through the door the command line and Python take, `RootsRequest::resolve` and then
/// `prepare_roots_report`, over every `--root` or, with `--child-roots`, over each
/// subdirectory of the one root, as `fdu ROOT/*/` names them.
///
/// Over one root this measures what `default-tree` and `summary` measure plus that door:
/// resolving and validating the root (review C3 on #192). Over several it is the
/// several-root report, every root's walk one after another and one read; set beside a
/// run over their parent it prices each root's fixed cost (review C2, `fdu-ich9`). The
/// component includes resolving the roots, as the command line pays it before any walk.
///
/// The cache is `auto` with no location, so no snapshot is named (review D8 on #192). The
/// command line passes its default cache directory and names one, a hash of the root's
/// path, but under `auto` a one-shot metadata report neither reads nor writes it, so the
/// walk measured is the same.
///
/// The oracle is `tallies`, read off the total row over several roots and off the root
/// node or summary row over one, so one root's run checks against an independent walk as
/// `default-tree` does. Over child roots of a root that holds only directories, the
/// children's tallies are the root's but for the children themselves, which the root's
/// walk counts as directories and theirs do not; adding them back makes the same oracle
/// hold, so a run over the children and a run over the root pair in one measured run. A
/// root holding anything but directories is refused, since a file at its top is in no
/// child.
fn roots_report(arguments: &Arguments, tree: bool) -> ProbeResult<ProbeOutput> {
    let paths = if arguments.child_roots {
        let mut children = Vec::new();
        for entry in std::fs::read_dir(&arguments.root)? {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                return Err(ProbeError(format!(
                    "--child-roots needs a root that holds only directories; {} is not one",
                    entry.path().display()
                )));
            }
            children.push(entry.path());
        }
        children.sort();
        if children.is_empty() {
            return Err(ProbeError("--child-roots found no subdirectory".into()));
        }
        children
    } else {
        arguments.roots.clone()
    };
    let children = if arguments.child_roots { paths.len() as u64 } else { 0 };
    let (basis, delivery) =
        open_plan(&paths[0], &arguments.scan, CachePolicy::Auto, None, AnalysisRequest::default());
    let view = if tree { ViewSpec::Tree } else { ViewSpec::Summary };
    let query = Query { views: vec![view], ..Query::default() };
    let request = Request::new(basis, query, std::time::SystemTime::now());
    let counters = begin_component_counters();
    let started = Instant::now();
    let request = fdu_core::query::RootsRequest::resolve(&paths, request, &delivery)?;
    let (prepared, progress) = if arguments.progress {
        let progress = fdu_core::Progress::new();
        let poller = ProgressPoller::start(progress.clone())?;
        let prepared = fdu_core::prepare_roots_report_with_progress(&request, &delivery, &progress);
        poller.stop()?;
        (prepared?, Some(progress))
    } else {
        (fdu_core::prepare_roots_report(&request, &delivery)?, None)
    };
    let fdu_core::RootsPrepared { report, pending, performance } = prepared;
    if tree {
        let rendered =
            fdu_core::report_format::render(&report, fdu_core::report_format::Format::Text, false)?;
        black_box(rendered.len());
    }
    if let Some(failure) = pending.join_all().into_iter().next() {
        return Err(failure.into());
    }
    let component = started.elapsed();
    let counters = finish_component_counters(counters.as_ref());
    verify_progress(progress.as_ref(), &fdu_core::PerformanceSummary::sum(&performance))?;

    let tallies = report.sections.iter().find_map(|section| match section {
        fdu_core::query::Section::Summary(row) => {
            Some((row.files, row.dirs, row.bytes, row.allocated, row.newest_file))
        }
        fdu_core::query::Section::Tree { root: Some(node), .. } => {
            Some((node.files, node.dirs, node.bytes, node.allocated, node.newest_file))
        }
        fdu_core::query::Section::Tree { roots: Some(trees), .. } => trees.total.map(|total| {
            (total.files, total.dirs, total.bytes, total.allocated, total.newest_file)
        }),
        _ => None,
    });
    let (files, dirs, bytes, allocated, newest) =
        tallies.ok_or_else(|| ProbeError("the report returned no tallies".to_string()))?;
    let dirs = dirs + children;
    let mut summary = Summary {
        files,
        dirs,
        apparent_bytes: u128::from(bytes),
        allocated_bytes: u128::from(allocated),
        newest_file_mtime_ns: newest.map(|times| times.modified),
        engine_digest: None,
        index_len: None,
        ..Summary::default()
    };
    summary.errors = u64::try_from(report.status.errors.len()).unwrap_or(u64::MAX);
    summary.counters = counters;
    summary.complete = report.status.complete;
    summary.entries = files + dirs;
    Ok(ProbeOutput::new(arguments.mode, "scan", component, summary))
}

/// How often the poller reads the handle: the command line ticker's redraw interval
/// (`REDRAW_INTERVAL` in the `fdu` crate's `progress_ticker`).
const PROGRESS_POLL_INTERVAL: Duration = Duration::from_millis(80);

/// A one-shot report prepared as the command line prepares it, with or without a progress
/// handle attached.
///
/// Without `--progress` this is `prepare_report`, which every existing record measured.
/// With it, the report goes through `prepare_report_with_progress` while a second thread
/// polls the handle every [`PROGRESS_POLL_INTERVAL`] and is stopped and joined as soon as
/// the report is prepared, before rendering or the save join -- the order the command
/// line's ticker follows. The poller reads snapshots and draws nothing, so the pair
/// measures the engine's share of the indicator: the counting in the walkers, the phase
/// stores, the thread, and the polls. It polls from the start, where the ticker waits
/// 500 ms before its first frame, so it reads the handle at least as often as the command
/// line does.
fn prepare_one_shot(
    arguments: &Arguments,
    request: &Request,
    delivery: &Delivery,
) -> ProbeResult<(
    fdu_core::query::Report,
    fdu_core::PendingSave,
    fdu_core::PerformanceSummary,
    Option<fdu_core::Progress>,
)> {
    if !arguments.progress {
        let (report, pending, performance) = fdu_core::prepare_report(request, delivery)?;
        return Ok((report, pending, performance, None));
    }
    let progress = fdu_core::Progress::new();
    let poller = ProgressPoller::start(progress.clone())?;
    let prepared = fdu_core::prepare_report_with_progress(request, delivery, &progress);
    poller.stop()?;
    let (report, pending, performance) = prepared?;
    Ok((report, pending, performance, Some(progress)))
}

/// Refuse a `--progress` run whose handle did not observe the walk it was attached to.
///
/// Read after the component timer stops. The engine promises that a completed walk leaves
/// the handle's files and bytes equal to the report's walked totals, so a handle that was
/// never wired in -- still `Starting`, or short of the totals -- would otherwise be
/// recorded as the cost of one that was.
fn verify_progress(
    progress: Option<&fdu_core::Progress>,
    performance: &fdu_core::PerformanceSummary,
) -> ProbeResult<()> {
    let Some(progress) = progress else { return Ok(()) };
    let snapshot = progress.snapshot();
    if snapshot.phase == fdu_core::ProgressPhase::Starting
        || snapshot.files != performance.walked_files
        || snapshot.bytes != performance.walked_bytes
        || snapshot.allocated != performance.walked_allocated
    {
        return Err(ProbeError(format!(
            "the progress handle did not observe the walk: {snapshot:?} after a report that \
             walked {} files, {} bytes, and {} allocated bytes",
            performance.walked_files, performance.walked_bytes, performance.walked_allocated
        )));
    }
    Ok(())
}

/// A thread that reads a progress handle on the command line ticker's cadence.
struct ProgressPoller {
    /// Dropped to stop: the timed receive returns at once when the sender is gone.
    stop: std::sync::mpsc::Sender<()>,
    thread: std::thread::JoinHandle<()>,
}

impl ProgressPoller {
    fn start(progress: fdu_core::Progress) -> ProbeResult<Self> {
        use std::sync::mpsc::RecvTimeoutError;

        let (stop, stopped) = std::sync::mpsc::channel::<()>();
        let thread = std::thread::Builder::new().name("perf-probe-progress".to_string()).spawn(
            move || {
                loop {
                    match stopped.recv_timeout(PROGRESS_POLL_INTERVAL) {
                        Err(RecvTimeoutError::Timeout) => {}
                        Ok(()) | Err(RecvTimeoutError::Disconnected) => return,
                    }
                    black_box(progress.snapshot());
                }
            },
        )?;
        Ok(Self { stop, thread })
    }

    fn stop(self) -> ProbeResult<()> {
        let Self { stop, thread } = self;
        drop(stop);
        thread.join().map_err(|_| ProbeError("the progress poller panicked".into()))
    }
}

/// Something that changes when a file is replaced and survives when it is left alone.
///
/// The inode where the platform has one; elsewhere the creation time, which a rename of
/// a fresh temporary also moves. `None` when there is no file.
fn snapshot_identity(path: &Path) -> Option<(u64, Option<std::time::SystemTime>)> {
    let metadata = path.metadata().ok()?;
    #[cfg(unix)]
    let inode = {
        use std::os::unix::fs::MetadataExt;
        metadata.ino()
    };
    #[cfg(not(unix))]
    let inode = 0u64;
    Some((inode, metadata.created().ok()))
}

/// A cold scan that also writes its cache, through the real `open` path.
///
/// `snapshot-save` calls `snapshot::save` directly, so it never exercises what a
/// cache-writing run actually costs: `spawn_save`'s hand-off to the writer thread and
/// the join that a one-shot caller performs before exiting. That is the shape of
/// `fdu --cache on` over a tree with no snapshot, and of the first `open` or watch, and
/// it was unmeasurable under the accept rule until this job existed.
fn cold_open_save(arguments: &Arguments) -> ProbeResult<ProbeOutput> {
    let snapshot = arguments.snapshot()?.to_path_buf();
    // `On` so the job always writes. It reads as an `open` does, so the harness removes
    // the snapshot before every trial, and a stray one is refused below rather than
    // silently turning one trial into a warm open.
    let (basis, delivery) = open_plan(
        &arguments.root,
        &arguments.scan,
        CachePolicy::On,
        Some(snapshot.clone()),
        AnalysisRequest::default(),
    );
    let started = Instant::now();
    let (index, report, pending) = fdu_core::open_with_pending_save(&basis, &delivery)?;
    pending.join()?;
    let component = started.elapsed();
    if !report.is_complete() {
        return Err(ProbeError("cold-open-save scan was partial".into()));
    }
    if report.path_taken != fdu_core::OpenPath::ColdScan {
        return Err(ProbeError("cold-open-save found a snapshot and did not scan cold".into()));
    }
    let mut summary = summarize_index(arguments, &index)?;
    summary.complete = report.is_complete();
    summary.errors = u64::try_from(report.scan.errors.len()).unwrap_or(u64::MAX);
    summary.dirs_read = report.scan.dirs_read;
    summary.snapshot_bytes = snapshot.metadata().ok().map(|metadata| metadata.len());
    Ok(ProbeOutput::new(arguments.mode, "scan", component, summary))
}

fn snapshot_save(arguments: &Arguments) -> ProbeResult<ProbeOutput> {
    let (index, report) = fdu_core::scan::scan_into_index(&arguments.root, &arguments.scan)?;
    if !report.is_complete() {
        return Err(ProbeError("snapshot setup scan was partial".into()));
    }
    let snapshot = arguments.snapshot()?;
    let started = Instant::now();
    fdu_core::snapshot::save(&index, snapshot)?;
    let component = started.elapsed();
    let mut summary = summarize_index(arguments, &index)?;
    summary.snapshot_bytes = Some(snapshot.metadata()?.len());
    Ok(ProbeOutput::new(arguments.mode, "scan", component, summary))
}

fn snapshot_load(arguments: &Arguments) -> ProbeResult<ProbeOutput> {
    let snapshot = arguments.snapshot()?;
    let started = Instant::now();
    let index = load_snapshot(snapshot)?;
    let component = started.elapsed();
    let mut summary = summarize_index(arguments, &index)?;
    summary.snapshot_bytes = Some(snapshot.metadata()?.len());
    Ok(ProbeOutput::new(arguments.mode, "snapshot", component, summary))
}

fn revalidate(arguments: &Arguments) -> ProbeResult<ProbeOutput> {
    let snapshot = arguments.snapshot()?;
    let mut index = load_snapshot(snapshot)?;
    let started = Instant::now();
    let report = fdu_core::scan::reconcile(&mut index, &arguments.scan, &mut |_| {})?;
    let component = started.elapsed();
    let mut summary = summarize_index(arguments, &index)?;
    summary.dirs_read = report.scan.dirs_read;
    // Deliberately left None: neither reconciliation path has complete attribution yet
    // (tracked in fdu-78wr). Null says "not instrumented"; zeros would lie.
    summary.errors = u64::try_from(report.scan.errors.len()).unwrap_or(u64::MAX);
    summary.complete = report.is_complete();
    summary.apply = ApplySummary {
        inserted: report.apply.inserted,
        invalidated: report.apply.invalidated,
        removed: report.apply.removed,
        stale: report.apply.stale,
        unchanged: report.apply.unchanged,
        updated: report.apply.updated,
    };
    summary.snapshot_bytes = Some(snapshot.metadata()?.len());
    Ok(ProbeOutput::new(arguments.mode, "snapshot", component, summary))
}

fn delta_apply(arguments: &Arguments) -> ProbeResult<ProbeOutput> {
    let observation = Observation::new(synthetic_operations(arguments.operations));
    let mut index = Index::new(&arguments.root);
    let counters = begin_component_counters();
    let started = Instant::now();
    let outcome = index.apply(&observation)?;
    let component = started.elapsed();
    let counters = finish_component_counters(counters.as_ref());
    let mut summary = summarize_index(arguments, &index)?;
    summary.counters = counters;
    summary.apply.add(outcome.stats);
    summary.commit = Some(summarize_commits(&outcome.commit.into_iter().collect::<Vec<_>>()));
    Ok(ProbeOutput::new(arguments.mode, "synthetic", component, summary))
}

fn delta_apply_batched(arguments: &Arguments) -> ProbeResult<ProbeOutput> {
    let observations: Vec<_> = synthetic_operations(arguments.operations)
        .chunks(arguments.scan.batch_size)
        .map(|operations| Observation::new(operations.to_vec()))
        .collect();
    let mut index = Index::new(&arguments.root);
    let mut apply = ApplySummary::default();
    let mut commits = Vec::with_capacity(observations.len());
    let counters = begin_component_counters();
    let started = Instant::now();
    for observation in &observations {
        let outcome = index.apply(observation)?;
        apply.add(outcome.stats);
        if let Some(commit) = outcome.commit {
            commits.push(commit);
        }
    }
    let component = started.elapsed();
    let counters = finish_component_counters(counters.as_ref());
    let mut summary = summarize_index(arguments, &index)?;
    summary.counters = counters;
    summary.apply = apply;
    summary.commit = Some(summarize_commits(&commits));
    Ok(ProbeOutput::new(arguments.mode, "synthetic", component, summary))
}

fn synthetic_operations(operations: usize) -> Vec<Op> {
    let mut generated = Vec::with_capacity(operations.saturating_add(1));
    generated.push(Op::Upsert {
        path: PathBuf::from("synthetic"),
        kind: EntryKind::Dir,
        attrs: Attrs::default(),
    });
    generated.extend((0..operations).map(|index| Op::Upsert {
        path: PathBuf::from(format!("synthetic/entry-{index:09}.dat")),
        kind: EntryKind::File,
        attrs: Attrs {
            size: u64::try_from(index % 4096).unwrap_or(0),
            allocated: 4096,
            mtime_ns: i64::try_from(index).unwrap_or(i64::MAX),
            ctime_ns: i64::try_from(index).unwrap_or(i64::MAX),
            inode: u64::try_from(index).unwrap_or(u64::MAX),
            dev: 1,
        },
    }));
    generated
}

/// Shutdown after a probe path that already failed. The first error is the one the
/// caller sees; a later close failure must not replace it.
fn close_after_error(opened: &OpenedIndex) {
    let _ = opened.close();
}

fn settle_opened(
    opened: &OpenedIndex,
    mut cursor: EngineVersion,
    idle: &str,
    reset: &str,
) -> ProbeResult<(IndexState, EngineVersion, Vec<Commit>)> {
    let mut commits = Vec::new();
    loop {
        let poll = match opened.changes(ChangeRequest::new(cursor, Duration::from_secs(30))) {
            Ok(poll) => poll,
            Err(error) => {
                close_after_error(opened);
                return Err(error.into());
            }
        };
        cursor = poll.cursor;
        match poll.outcome {
            ChangeOutcome::Changes { commits: next, .. } => commits.extend(next),
            ChangeOutcome::Idle => {
                close_after_error(opened);
                return Err(ProbeError(idle.into()));
            }
            ChangeOutcome::Reset { .. } => {
                close_after_error(opened);
                return Err(ProbeError(reset.into()));
            }
            // A commits poll answers with commits, idle, or a reset; any later outcome
            // answers a poll that asked for it, which this one does not.
            _ => {
                close_after_error(opened);
                return Err(ProbeError("a commits poll returned another outcome".into()));
            }
        }
        if matches!(
            poll.state.phase,
            LifecyclePhase::Ready
                | LifecyclePhase::Watching
                | LifecyclePhase::Stopped
                | LifecyclePhase::Failed
        ) {
            return Ok((poll.state, cursor, commits));
        }
    }
}

fn opened_discovery(arguments: &Arguments) -> ProbeResult<ProbeOutput> {
    let options = OpenOptions {
        batch_size: arguments.scan.batch_size,
        follow_symlinks: arguments.scan.follow_symlinks,
        one_filesystem: arguments.scan.one_filesystem,
        hidden: arguments.scan.hidden.clone(),
        exclude_special: arguments.scan.exclude_special,
        types: arguments.scan.types.clone(),
        journal_capacity_bytes: OPENED_PROBE_JOURNAL_CAPACITY_BYTES,
        ..OpenOptions::default()
    };
    opened_discovery_with_options(arguments, options)
}

fn opened_discovery_with_options(
    arguments: &Arguments,
    options: OpenOptions,
) -> ProbeResult<ProbeOutput> {
    let counters = begin_component_counters();
    let started = Instant::now();
    let opened = open_planned(&arguments.root, options)?;
    let initial = opened.read(ReadRequest::default())?;
    let cursor = fdu_core::EngineVersion { sequence: Clock::ZERO, ..initial.version };
    let (terminal, cursor, commits) = settle_opened(
        &opened,
        cursor,
        "opened discovery did not settle before timeout",
        "opened discovery outran the probe's exact journal capacity",
    )?;
    // Read the measured index before closing it. A separate scan can be correct while
    // this backend silently drops facts, so only these rows reach the parent harness's
    // independent tree oracle. The commit digest below is diagnostic, not that oracle.
    let validation_started = Instant::now();
    let validation_before = counters.map(|_| fdu_core::counters::thread_snapshot());
    let summary = if arguments.oracle_enabled {
        summarize_opened(&opened, cursor)
    } else {
        Ok(Summary::default())
    };
    let validation_after = counters.map(|_| fdu_core::counters::thread_snapshot());
    let validation_time = validation_started.elapsed();
    // Shutdown remains measured and joined even if validation failed. Worker counter
    // folds can arrive after Ready; excluding a process-wide validation delta would
    // accidentally subtract that engine work too. Only the read thread is excluded.
    opened.close()?;
    let component = started.elapsed().saturating_sub(validation_time);
    let counters = counters.as_ref().map(|before| {
        CounterSummary::between(
            before,
            &fdu_core::counters::snapshot(),
            validation_before.as_ref().zip(validation_after.as_ref()),
        )
    });
    let mut summary = summary?;
    summary.counters = counters;
    summary.dirs_read = terminal.progress.directories_complete;
    summary.errors = terminal.issues.retained.saturating_add(terminal.issues.omitted);
    summary.complete = terminal.coverage == Coverage::Complete;
    for commit in &commits {
        for change in &commit.changes {
            match change {
                EffectiveChange::Inserted { .. } => {
                    summary.apply.inserted = summary.apply.inserted.saturating_add(1);
                }
                EffectiveChange::Updated { .. } => {
                    summary.apply.updated = summary.apply.updated.saturating_add(1);
                }
                EffectiveChange::Removed { .. } => {
                    summary.apply.removed = summary.apply.removed.saturating_add(1);
                }
                EffectiveChange::Invalidated { .. } => {
                    summary.apply.invalidated = summary.apply.invalidated.saturating_add(1);
                }
                EffectiveChange::ControlUpdated { .. }
                | EffectiveChange::ControlRefusalUpdated { .. }
                | EffectiveChange::Reclassified { .. } => {}
            }
        }
    }
    summary.commit = Some(summarize_commits(&commits));
    Ok(ProbeOutput::new(arguments.mode, "opened", component, summary))
}

/// Second retained tree report after the opened root is Ready.
///
/// Discovery and the first complete report are setup. The timed component is only the
/// second `ReadProjection::Report` of the same tree query `default-tree` uses.
fn opened_second_report(arguments: &Arguments) -> ProbeResult<ProbeOutput> {
    let options = OpenOptions {
        batch_size: arguments.scan.batch_size,
        follow_symlinks: arguments.scan.follow_symlinks,
        one_filesystem: arguments.scan.one_filesystem,
        hidden: arguments.scan.hidden.clone(),
        exclude_special: arguments.scan.exclude_special,
        types: arguments.scan.types.clone(),
        journal_capacity_bytes: OPENED_PROBE_JOURNAL_CAPACITY_BYTES,
        ..OpenOptions::default()
    };
    let opened = open_planned(&arguments.root, options)?;
    let initial = match opened.read(ReadRequest::default()) {
        Ok(initial) => initial,
        Err(error) => {
            close_after_error(&opened);
            return Err(error.into());
        }
    };
    let cursor = fdu_core::EngineVersion { sequence: Clock::ZERO, ..initial.version };
    let (terminal, cursor, _commits) = settle_opened(
        &opened,
        cursor,
        "opened second report did not settle before timeout",
        "opened second report outran the probe's exact journal capacity",
    )?;
    if matches!(terminal.phase, LifecyclePhase::Failed | LifecyclePhase::Stopped) {
        close_after_error(&opened);
        return Err(ProbeError(
            "opened second report settled Failed or Stopped; not a valid retained-read cell".into(),
        ));
    }

    let request = ReadRequest {
        projections: vec![ReadProjection::Report(ReportRequest::new(
            Query { views: vec![ViewSpec::Tree], ..Query::default() },
            std::time::SystemTime::now(),
            fdu_core::MAX_PAGE_WORK,
        ))],
        expected: None,
    };
    let first = match opened.read(request.clone()) {
        Ok(first) => first,
        Err(error) => {
            close_after_error(&opened);
            return Err(error.into());
        }
    };
    black_box(&first);

    let started = Instant::now();
    let second = match opened.read(request) {
        Ok(second) => second,
        Err(error) => {
            close_after_error(&opened);
            return Err(error.into());
        }
    };
    let report = match second.results.first() {
        Some(ProjectionResult::Report(report)) => report,
        Some(_) => {
            close_after_error(&opened);
            return Err(ProbeError(
                "opened second report did not return a report projection".into(),
            ));
        }
        None => {
            close_after_error(&opened);
            return Err(ProbeError("opened second report returned no projection".into()));
        }
    };
    let rendered =
        fdu_core::report_format::render(report, fdu_core::report_format::Format::Text, false)?;
    black_box(rendered.len());
    let component = started.elapsed();

    let summary = if arguments.oracle_enabled {
        summarize_opened(&opened, cursor)
    } else {
        Ok(Summary::default())
    };
    opened.close()?;
    let mut summary = summary?;
    summary.dirs_read = terminal.progress.directories_complete;
    summary.errors = terminal.issues.retained.saturating_add(terminal.issues.omitted);
    summary.complete = terminal.coverage == Coverage::Complete;
    Ok(ProbeOutput::new(arguments.mode, "opened-retained", component, summary))
}

/// Which selected opened-root read [`opened_selected_read`] times.
#[derive(Clone, Copy)]
enum SelectedRead {
    /// Every `Flat` page of full rows, followed through its continuations.
    Flat,
    /// One exact `Aggregate` count.
    Aggregate,
    /// One read of the selected reports an overview of the root asks for together.
    Overview,
}

/// Selected `Flat`, `Aggregate`, or `Report` reads of a Ready opened root, as a browser's
/// catalog, count, or overview asks them.
///
/// Opening and discovery are setup. The timed component is `--queries` repetitions of the
/// read alone (default 1,000, as for `query`; pass `--queries 1` for one read of a large
/// tree): every page of a full-row flat listing of regular files, one exact count of them,
/// or [`overview_reports`]. A files-only selection is the narrowest one that still rejects
/// entries, so the component pays for both the rows it returns and the entries it looks
/// at and skips; the summary's query observations are the rows or count the last
/// repetition returned.
fn opened_selected_read(arguments: &Arguments, read: SelectedRead) -> ProbeResult<ProbeOutput> {
    let options = OpenOptions {
        batch_size: arguments.scan.batch_size,
        follow_symlinks: arguments.scan.follow_symlinks,
        one_filesystem: arguments.scan.one_filesystem,
        hidden: arguments.scan.hidden.clone(),
        exclude_special: arguments.scan.exclude_special,
        types: arguments.scan.types.clone(),
        journal_capacity_bytes: OPENED_PROBE_JOURNAL_CAPACITY_BYTES,
        ..OpenOptions::default()
    };
    let opened = open_planned(&arguments.root, options)?;
    let initial = match opened.read(ReadRequest::default()) {
        Ok(initial) => initial,
        Err(error) => {
            close_after_error(&opened);
            return Err(error.into());
        }
    };
    let cursor = fdu_core::EngineVersion { sequence: Clock::ZERO, ..initial.version };
    let (terminal, cursor, _commits) = settle_opened(
        &opened,
        cursor,
        "opened selected read did not settle before timeout",
        "opened selected read outran the probe's exact journal capacity",
    )?;
    if matches!(terminal.phase, LifecyclePhase::Failed | LifecyclePhase::Stopped) {
        close_after_error(&opened);
        return Err(ProbeError(
            "opened selected read settled Failed or Stopped; not a valid retained-read cell".into(),
        ));
    }

    let mut filter = fdu_core::query::Filter::default();
    filter.kinds = vec![EntryKind::File];
    // This thread's counts, not the process's: the reads run here, and a discovery worker
    // that flushes its counts as it exits after settling would otherwise be charged to
    // them.
    let counters = fdu_core::counters::enabled().then(fdu_core::counters::thread_snapshot);
    let started = Instant::now();
    let mut observed = 0_u64;
    for _ in 0..arguments.queries {
        let result = match read {
            SelectedRead::Flat => selected_flat_rows(&opened, &filter),
            SelectedRead::Aggregate => selected_count(&opened, &filter),
            SelectedRead::Overview => overview_reports(&opened),
        };
        observed = match result {
            Ok(observed) => observed,
            Err(error) => {
                close_after_error(&opened);
                return Err(error);
            }
        };
    }
    black_box(observed);
    let component = started.elapsed();
    let counters = counters.map(|before| {
        CounterSummary::between(&before, &fdu_core::counters::thread_snapshot(), None)
    });

    let summary = if arguments.oracle_enabled {
        summarize_opened(&opened, cursor)
    } else {
        Ok(Summary::default())
    };
    opened.close()?;
    let mut summary = summary?;
    summary.dirs_read = terminal.progress.directories_complete;
    summary.errors = terminal.issues.retained.saturating_add(terminal.issues.omitted);
    summary.complete = terminal.coverage == Coverage::Complete;
    summary.counters = counters;
    summary.query_iterations = u64::try_from(arguments.queries).unwrap_or(u64::MAX);
    summary.query_observations = observed;
    Ok(ProbeOutput::new(arguments.mode, "opened-retained", component, summary))
}

/// The selected reports an interactive overview of a root reads together, at one
/// version: the summary, extensions, and types of everything; the types of what no
/// `.gitignore` rule ignores; the oldest file; and a file summary for each of five
/// windows back from now. Every one walks the index under a selection, so the read is
/// as long as the walks, and the index's read guard is held for all of it. Returns the
/// rows the reports returned.
fn overview_reports(opened: &OpenedIndex) -> ProbeResult<u64> {
    const WINDOWS_SECONDS: [i64; 5] = [60, 3_600, 86_400, 7 * 86_400, 30 * 86_400];
    let now = std::time::SystemTime::now();
    let now_ns = now
        .duration_since(std::time::UNIX_EPOCH)
        .ok()
        .and_then(|elapsed| i64::try_from(elapsed.as_nanos()).ok())
        .ok_or_else(|| ProbeError("the clock is outside the range a window can hold".into()))?;
    let every = Some(Bound::All);
    // Each report's selection is the base with `edit` applied.
    let report = |views: Vec<ViewSpec>, edit: &dyn Fn(&mut Selection)| {
        let mut selection = Selection::default();
        selection.filter.size = fdu_core::query::SizeMetric::Apparent;
        selection.filter.time = fdu_core::TimeBasis::Modified;
        edit(&mut selection);
        let query = Query { views, selection, ..Query::default() };
        ReadProjection::Report(ReportRequest::new(query, now, fdu_core::MAX_PAGE_WORK))
    };
    let ranked = |selection: &mut Selection| {
        selection.limit = every;
        selection.min_share = fdu_core::query::ShareThreshold::parse("0%");
    };
    let mut projections = vec![
        report(vec![ViewSpec::Summary, ViewSpec::Extensions, ViewSpec::Types], &ranked),
        report(vec![ViewSpec::Types], &|selection| {
            ranked(selection);
            selection.filter.ignored = fdu_core::query::IgnoredEntries::Exclude;
        }),
        report(vec![ViewSpec::Recent], &|selection| {
            selection.limit = Some(Bound::Limit(1));
            selection.reverse = true;
            selection.filter.kinds = vec![EntryKind::File];
        }),
    ];
    projections.extend(WINDOWS_SECONDS.map(|seconds| {
        let since = now_ns.saturating_sub(seconds.saturating_mul(1_000_000_000));
        report(vec![ViewSpec::Summary], &|selection| {
            selection.filter.kinds = vec![EntryKind::File];
            selection.filter.window =
                fdu_core::query::TimeWindow { since: Some(since), before: None };
        })
    }));
    let response = opened.read(ReadRequest { projections, expected: None })?;
    if let Some(other) =
        response.results.iter().find(|result| !matches!(result, ProjectionResult::Report(_)))
    {
        return Err(ProbeError(format!("an overview report did not answer: {other:?}")));
    }
    black_box(&response.results);
    Ok(response.work.rows_returned)
}

/// Every full row `filter` admits, page by page; returns how many there were.
fn selected_flat_rows(opened: &OpenedIndex, filter: &fdu_core::query::Filter) -> ProbeResult<u64> {
    let page = PageRequest { limit: fdu_core::MAX_PAGE_ROWS, max_work: fdu_core::MAX_PAGE_WORK };
    let mut projection =
        ReadProjection::Flat { filter: filter.clone(), shape: RowShape::Full, page };
    let mut rows = 0_u64;
    loop {
        let response =
            opened.read(ReadRequest { projections: vec![projection], expected: None })?;
        let [ProjectionResult::Flat(flat)] = response.results.as_slice() else {
            return Err(ProbeError("opened selected read returned no complete flat page".into()));
        };
        rows = rows.saturating_add(u64::try_from(flat.rows.len()).unwrap_or(u64::MAX));
        black_box(&flat.rows);
        let Some(continuation) = flat.next else {
            return Ok(rows);
        };
        projection = ReadProjection::continue_from(continuation, page);
    }
}

/// The exact number of entries `filter` admits.
fn selected_count(opened: &OpenedIndex, filter: &fdu_core::query::Filter) -> ProbeResult<u64> {
    let response = opened.read(ReadRequest {
        projections: vec![ReadProjection::Aggregate {
            filter: filter.clone(),
            count_cap: fdu_core::MAX_COUNT_CAP,
            max_work: fdu_core::MAX_PAGE_WORK,
        }],
        expected: None,
    })?;
    match response.results.as_slice() {
        [ProjectionResult::Aggregate(fdu_core::CountResult::Exact(count))] => Ok(*count),
        _ => Err(ProbeError("opened selected read returned no exact count".into())),
    }
}

/// Second `query::report` on a retained detached `Index`.
///
/// Setup is the product `fdu.scan()` / `Index` construction and the first
/// `Index.report()`. The timed component is only the second report — the same
/// `query::report` path Python `Index.report()` and CLI `--watch` `Session.report()`
/// use. Discovery stays untimed. Not a snapshot load on one-shot `fdu PATH`.
fn index_second_report(arguments: &Arguments) -> ProbeResult<ProbeOutput> {
    let (index, scan) = fdu_core::scan::scan_into_index(&arguments.root, &arguments.scan)?;
    if !scan.is_complete() {
        return Err(ProbeError("index second report setup scan was partial".into()));
    }

    let query = Query { views: vec![ViewSpec::Tree], ..Query::default() };
    let now = std::time::SystemTime::now();
    let request = Request::new(
        Basis::new(
            index.root_path().to_path_buf(),
            arguments.scan.clone().into(),
            index.content_set(),
        ),
        query,
        now,
    );
    let first = fdu_core::query::report(&index, &request, now, None)?;
    let first_rendered =
        fdu_core::report_format::render(&first, fdu_core::report_format::Format::Text, false)?;
    black_box(first_rendered.len());

    let started = Instant::now();
    let second = fdu_core::query::report(&index, &request, now, None)?;
    let rendered =
        fdu_core::report_format::render(&second, fdu_core::report_format::Format::Text, false)?;
    black_box(rendered.len());
    let component = started.elapsed();

    let mut summary = summarize_index(arguments, &index)?;
    summary.errors = u64::try_from(second.status.errors.len()).unwrap_or(u64::MAX);
    summary.complete = second.status.complete;
    Ok(ProbeOutput::new(arguments.mode, "index-retained", component, summary))
}

fn summarize_opened(opened: &OpenedIndex, version: EngineVersion) -> ProbeResult<Summary> {
    let root = opened.read(ReadRequest {
        projections: vec![ReadProjection::lookup(PathBuf::new()), ReadProjection::Diagnostics],
        expected: Some(version),
    })?;
    let [
        ProjectionResult::Lookup(Knowledge::Present(root)),
        ProjectionResult::Diagnostics(diagnostics),
    ] = root.results.as_slice()
    else {
        return Err(ProbeError("opened oracle could not read its retained root".into()));
    };
    let total =
        root.rollup.ok_or_else(|| ProbeError("opened oracle root had no roll-up".into()))?.all;
    let mut summary = Summary::default();
    let mut digest = MultisetDigest::default();
    summary.observe_entry(root.kind, &root.attrs);
    digest.add(&engine_record(&normalized_path(&root.path)?, root.kind, &root.attrs)?);

    // Flat excludes the root and includes both ignored partitions. Drain every page
    // at the terminal version; the bound limits temporary rows, not corpus size.
    let page = PageRequest { limit: fdu_core::MAX_PAGE_ROWS, max_work: fdu_core::MAX_PAGE_WORK };
    let mut projection = ReadProjection::Flat {
        filter: fdu_core::query::Filter::default(),
        shape: RowShape::Compact,
        page,
    };
    loop {
        let response =
            opened.read(ReadRequest { projections: vec![projection], expected: Some(version) })?;
        let [ProjectionResult::Flat(rows)] = response.results.as_slice() else {
            return Err(ProbeError("opened oracle could not read a complete flat page".into()));
        };
        for row in &rows.rows {
            summary.observe_entry(row.kind, &row.attrs);
            digest.add(&engine_record(&normalized_path(&row.path)?, row.kind, &row.attrs)?);
        }
        let Some(continuation) = rows.next else { break };
        projection = ReadProjection::continue_from(continuation, page);
    }
    if summary.entries != diagnostics.entries
        || summary.files != total.files
        || summary.dirs != total.dirs.saturating_add(1)
        || summary.apparent_bytes != u128::from(total.bytes)
        || summary.allocated_bytes != u128::from(total.allocated)
        || summary.newest_file_mtime_ns != total.newest_mtime_ns
    {
        return Err(ProbeError("opened oracle rows disagreed with retained totals".into()));
    }
    summary.index_len = Some(diagnostics.entries);
    summary.engine_digest = Some(digest.finish());
    Ok(summary)
}

fn summarize_commits(commits: &[Commit]) -> CommitSummary {
    let mut digest = Sha256::new();
    digest.update(COMMIT_DIGEST_ALGORITHM.as_bytes());
    digest.update(&[0]);
    let mut summary = CommitSummary::default();
    for commit in commits {
        let record = format!("{commit:?}");
        digest.update(&u64::try_from(record.len()).unwrap_or(u64::MAX).to_be_bytes());
        digest.update(record.as_bytes());
        summary.commits = summary.commits.saturating_add(1);
        summary.changes =
            summary.changes.saturating_add(u64::try_from(commit.changes.len()).unwrap_or(u64::MAX));
        summary.state_transitions = summary
            .state_transitions
            .saturating_add(u64::try_from(commit.state.len()).unwrap_or(u64::MAX));
        summary.observations = summary.observations.saturating_add(commit.work.observations);
        let impact_count = commit
            .impact
            .removed_subtrees
            .len()
            .saturating_add(commit.impact.changed_paths.len())
            .saturating_add(commit.impact.ancestor_paths.len());
        summary.dirty_paths =
            summary.dirty_paths.saturating_add(u64::try_from(impact_count).unwrap_or(u64::MAX));
        summary.all_dirty_commits =
            summary.all_dirty_commits.saturating_add(u64::from(commit.impact.all_dirty));
        summary.first_clock.get_or_insert(commit.clock.0);
        summary.last_clock = Some(commit.clock.0);
    }
    summary.digest = hex(&digest.finalize());
    summary
}

fn query(arguments: &Arguments) -> ProbeResult<ProbeOutput> {
    let index = if let Some(snapshot) = arguments.snapshot.as_deref() {
        load_snapshot(snapshot)?
    } else {
        let (index, report) = fdu_core::scan::scan_into_index(&arguments.root, &arguments.scan)?;
        if !report.is_complete() {
            return Err(ProbeError("query setup scan was partial".into()));
        }
        index
    };
    let started = Instant::now();
    let mut observed = 0_u64;
    for _ in 0..arguments.queries {
        let child_count = index.children(Path::new("")).map_or(0, |children| children.len());
        observed = observed.saturating_add(u64::try_from(child_count).unwrap_or(u64::MAX));
        black_box(index.total());
    }
    black_box(observed);
    let component = started.elapsed();
    let mut summary = summarize_index(arguments, &index)?;
    summary.query_iterations = u64::try_from(arguments.queries).unwrap_or(u64::MAX);
    summary.query_observations = observed;
    Ok(ProbeOutput::new(
        arguments.mode,
        if arguments.snapshot.is_some() { "snapshot" } else { "scan" },
        component,
        summary,
    ))
}

fn load_snapshot(path: &Path) -> ProbeResult<Index> {
    fdu_core::snapshot::load(path)?.ok_or_else(|| ProbeError("snapshot was not usable".into()))
}

#[derive(Debug, Default)]
struct ApplySummary {
    inserted: u64,
    updated: u64,
    removed: u64,
    unchanged: u64,
    invalidated: u64,
    stale: u64,
}

impl ApplySummary {
    fn add(&mut self, stats: fdu_core::ApplyStats) {
        self.inserted = self.inserted.saturating_add(stats.inserted);
        self.updated = self.updated.saturating_add(stats.updated);
        self.removed = self.removed.saturating_add(stats.removed);
        self.unchanged = self.unchanged.saturating_add(stats.unchanged);
        self.invalidated = self.invalidated.saturating_add(stats.invalidated);
        self.stale = self.stale.saturating_add(stats.stale);
    }
}

#[derive(Debug, Default)]
struct CommitSummary {
    commits: u64,
    changes: u64,
    state_transitions: u64,
    observations: u64,
    dirty_paths: u64,
    all_dirty_commits: u64,
    first_clock: Option<u64>,
    last_clock: Option<u64>,
    digest: String,
}

#[derive(Debug)]
struct CounterSummary {
    allocs: u64,
    reallocs: u64,
    frees: u64,
    bytes_allocated: u64,
    baseline_batches: u64,
    baseline_accepted_ops: u64,
    detached_builds: u64,
    detached_entries: u64,
    detached_walk_us: u64,
    detached_finish_us: u64,
    opened_batches: u64,
    opened_accepted_ops: u64,
    public_batches: u64,
    public_accepted_ops: u64,
    ancestry_overlay_inserts: u64,
    ancestry_path_comparisons: u64,
    ancestry_parent_proofs: u64,
    effect_paths: u64,
    effect_path_bytes: u64,
    impact_candidates: u64,
    impact_ancestor_visits: u64,
    impact_retained_dirty_paths: u64,
    impact_all_dirty: u64,
    journal_retained_commits: u64,
    journal_cloned_commits: u64,
    journal_oversized_commits: u64,
    journal_dropped_commits: u64,
}

impl CounterSummary {
    fn between(
        before: &fdu_core::counters::Counts,
        after: &fdu_core::counters::Counts,
        excluded: Option<(&fdu_core::counters::Counts, &fdu_core::counters::Counts)>,
    ) -> Self {
        macro_rules! delta {
            ($field:ident) => {
                after.$field.saturating_sub(before.$field).saturating_sub(
                    excluded.map_or(0, |(start, end)| end.$field.saturating_sub(start.$field)),
                )
            };
        }
        Self {
            allocs: delta!(allocs),
            reallocs: delta!(reallocs),
            frees: delta!(frees),
            bytes_allocated: delta!(bytes_allocated),
            baseline_batches: delta!(baseline_batches),
            baseline_accepted_ops: delta!(baseline_accepted_ops),
            detached_builds: delta!(detached_builds),
            detached_entries: delta!(detached_entries),
            detached_walk_us: delta!(detached_walk_us),
            detached_finish_us: delta!(detached_finish_us),
            opened_batches: delta!(opened_batches),
            opened_accepted_ops: delta!(opened_accepted_ops),
            public_batches: delta!(public_batches),
            public_accepted_ops: delta!(public_accepted_ops),
            ancestry_overlay_inserts: delta!(ancestry_overlay_inserts),
            ancestry_path_comparisons: delta!(ancestry_path_comparisons),
            ancestry_parent_proofs: delta!(ancestry_parent_proofs),
            effect_paths: delta!(effect_paths),
            effect_path_bytes: delta!(effect_path_bytes),
            impact_candidates: delta!(impact_candidates),
            impact_ancestor_visits: delta!(impact_ancestor_visits),
            impact_retained_dirty_paths: delta!(impact_retained_dirty_paths),
            impact_all_dirty: delta!(impact_all_dirty),
            journal_retained_commits: delta!(journal_retained_commits),
            journal_cloned_commits: delta!(journal_cloned_commits),
            journal_oversized_commits: delta!(journal_oversized_commits),
            journal_dropped_commits: delta!(journal_dropped_commits),
        }
    }
}

fn begin_component_counters() -> Option<fdu_core::counters::Counts> {
    fdu_core::counters::enabled().then(fdu_core::counters::snapshot)
}

fn finish_component_counters(
    before: Option<&fdu_core::counters::Counts>,
) -> Option<CounterSummary> {
    before.map(|before| CounterSummary::between(before, &fdu_core::counters::snapshot(), None))
}

#[derive(Debug)]
struct Summary {
    allocated_bytes: u128,
    attribution: Option<fdu_core::scan::WalkAttribution>,
    apparent_bytes: u128,
    apply: ApplySummary,
    complete: bool,
    content_analyzed: u64,
    content_applied: u64,
    content_binary: u64,
    content_cache_hits: u64,
    content_candidates: u64,
    content_digest: Option<String>,
    content_invalid_utf8: u64,
    content_records: u64,
    commit: Option<CommitSummary>,
    counters: Option<CounterSummary>,
    dirs: u64,
    dirs_read: u64,
    engine_digest: Option<String>,
    entries: u64,
    errors: u64,
    files: u64,
    index_len: Option<u64>,
    newest_file_mtime_ns: Option<i64>,
    other: u64,
    query_iterations: u64,
    query_observations: u64,
    scan_diagnostics: Option<fdu_core::scan::ScanDiagnostics>,
    snapshot_bytes: Option<u64>,
    /// Whether the run replaced the snapshot file; `None` for modes that have no snapshot.
    snapshot_written: Option<bool>,
    symlinks: u64,
}

impl Default for Summary {
    fn default() -> Self {
        Self {
            allocated_bytes: 0,
            attribution: None,
            apparent_bytes: 0,
            apply: ApplySummary::default(),
            complete: true,
            content_analyzed: 0,
            content_applied: 0,
            content_binary: 0,
            content_cache_hits: 0,
            content_candidates: 0,
            content_digest: None,
            content_invalid_utf8: 0,
            content_records: 0,
            commit: None,
            counters: None,
            dirs: 0,
            dirs_read: 0,
            engine_digest: None,
            entries: 0,
            errors: 0,
            files: 0,
            index_len: None,
            newest_file_mtime_ns: None,
            other: 0,
            query_iterations: 0,
            query_observations: 0,
            scan_diagnostics: None,
            snapshot_bytes: None,
            snapshot_written: None,
            symlinks: 0,
        }
    }
}

fn attach_content_summary(summary: &mut Summary, index: &Index) {
    let Some(content) = index.content() else {
        summary.content_digest = Some(hex(&Sha256::digest(b"fdu-content-summary-v2\0disabled")));
        return;
    };
    let profile = index.content_set();
    let mut record = format!("fdu-content-summary-v2\0profile={}\0", profile.bits());
    let Some(root) = content.rollup(Path::new("")) else {
        record.push_str("empty");
        summary.content_digest = Some(hex(&Sha256::digest(record.as_bytes())));
        return;
    };
    summary.content_records = root.total.files;
    summary.content_analyzed = root.total.lines.analyzed_files;
    summary.content_binary =
        root.total.lines.coverage.get(&CoverageReason::Binary).copied().unwrap_or(0);
    summary.content_invalid_utf8 =
        root.total.lines.coverage.get(&CoverageReason::InvalidUtf8).copied().unwrap_or(0);
    let lines = root.total.lines.metrics;
    let code = root.total.code.metrics;
    let words = root.total.words.metrics;
    let _ = write!(
        record,
        concat!(
            "records={}\0analyzed={}\0binary={}\0invalid_utf8={}\0",
            "physical={}\0blank={}\0nonblank={}\0code={}\0comment={}\0",
            "code_blank={}\0raw_words={}\0logical_words={}\0paragraphs={}\0visible_words={}\0",
            "visible_logical_words={}"
        ),
        summary.content_records,
        summary.content_analyzed,
        summary.content_binary,
        summary.content_invalid_utf8,
        lines.physical_lines,
        lines.blank_lines,
        lines.nonblank_lines,
        code.code_lines,
        code.comment_lines,
        code.code_blank_lines,
        lines.raw_words,
        words.logical_word_stats.logical_words(),
        words.paragraphs,
        words.visible_words,
        words.visible_logical_word_stats.logical_words(),
    );
    for (unit, coverage) in [
        ("lines", &root.total.lines.coverage),
        ("code", &root.total.code.coverage),
        ("words", &root.total.words.coverage),
    ] {
        for (reason, count) in coverage {
            let reason = reason.as_str();
            let _ = write!(record, "\0{unit}.{reason}={count}");
        }
    }
    summary.content_digest = Some(hex(&Sha256::digest(record.as_bytes())));
}

impl Summary {
    fn observe(&mut self, observation: &Observation) {
        for observed in &observation.ops {
            let Op::Upsert { path, kind, attrs } = &observed.op else {
                continue;
            };
            // The walk's record of its root's device; the root is counted once, after.
            if path.as_os_str().is_empty() {
                continue;
            }
            self.observe_entry(*kind, attrs);
        }
    }

    fn observe_entry(&mut self, kind: EntryKind, attrs: &Attrs) {
        self.entries = self.entries.saturating_add(1);
        match kind {
            EntryKind::File => {
                self.files = self.files.saturating_add(1);
                self.apparent_bytes = self.apparent_bytes.saturating_add(attrs.size.into());
                self.allocated_bytes = self.allocated_bytes.saturating_add(attrs.allocated.into());
                self.newest_file_mtime_ns = Some(
                    self.newest_file_mtime_ns
                        .map_or(attrs.mtime_ns, |newest| newest.max(attrs.mtime_ns)),
                );
            }
            EntryKind::Dir => self.dirs = self.dirs.saturating_add(1),
            EntryKind::Symlink => self.symlinks = self.symlinks.saturating_add(1),
            EntryKind::Other => self.other = self.other.saturating_add(1),
        }
    }
}

fn summarize_index(arguments: &Arguments, index: &Index) -> ProbeResult<Summary> {
    if !arguments.oracle_enabled {
        let total = index.total();
        let entries = index.len();
        let dirs = total.dirs.saturating_add(1);
        return Ok(Summary {
            allocated_bytes: total.allocated.into(),
            apparent_bytes: total.bytes.into(),
            dirs,
            entries,
            files: total.files,
            index_len: Some(entries),
            newest_file_mtime_ns: (total.files > 0).then_some(total.newest_mtime_ns),
            other: entries.saturating_sub(total.files).saturating_sub(dirs),
            ..Summary::default()
        });
    }
    let mut summary = Summary::default();
    let mut digest = MultisetDigest::default();
    let mut stack = vec![EntryId::ROOT];
    while let Some(id) = stack.pop() {
        let kind = index
            .kind_of(id)
            .ok_or_else(|| ProbeError("index contained a stale kind handle".into()))?;
        let attrs = index
            .attrs_of(id)
            .ok_or_else(|| ProbeError("index contained a stale attribute handle".into()))?;
        let relative = index
            .path_of(id)
            .ok_or_else(|| ProbeError("index contained a stale path handle".into()))?;
        let normalized = normalized_path(&relative)?;
        digest.add(&engine_record(&normalized, kind, attrs)?);
        summary.entries = summary.entries.saturating_add(1);
        match kind {
            EntryKind::File => summary.files = summary.files.saturating_add(1),
            EntryKind::Dir => summary.dirs = summary.dirs.saturating_add(1),
            EntryKind::Symlink => summary.symlinks = summary.symlinks.saturating_add(1),
            EntryKind::Other => summary.other = summary.other.saturating_add(1),
        }
        let children = index
            .children_of(id)
            .ok_or_else(|| ProbeError("index contained a stale child handle".into()))?;
        stack.extend(children.map(|(_, child)| child));
    }
    let total = index.total();
    summary.apparent_bytes = total.bytes.into();
    summary.allocated_bytes = total.allocated.into();
    summary.newest_file_mtime_ns = (total.files > 0).then_some(total.newest_mtime_ns);
    summary.index_len = Some(index.len());
    summary.engine_digest = Some(digest.finish());
    Ok(summary)
}

fn normalized_path(path: &Path) -> ProbeResult<String> {
    if path.as_os_str().is_empty() {
        return Ok(".".into());
    }
    let mut normalized = String::new();
    for component in path.components() {
        let Component::Normal(name) = component else {
            return Err(ProbeError("index path was not relative and normalized".into()));
        };
        let name = name
            .to_str()
            .ok_or_else(|| ProbeError("benchmark corpus path was not Unicode".into()))?;
        if !normalized.is_empty() {
            normalized.push('/');
        }
        normalized.push_str(name);
    }
    Ok(normalized)
}

/// One entry's record in the engine digest, as the reference tree's oracle encodes it.
///
/// The root's record carries only the device its walk read it on, which names the host's
/// numbering, not the tree, so the digest encodes the root with no attributes, as the
/// oracle always has.
fn engine_record(path: &str, kind: EntryKind, attrs: &Attrs) -> ProbeResult<Vec<u8>> {
    let attrs = if path == "." { &Attrs::default() } else { attrs };
    let path_len = u32::try_from(path.len())
        .map_err(|_| ProbeError("engine digest path exceeds u32".into()))?;
    let mut record = Vec::with_capacity(path.len().saturating_add(53));
    record.extend_from_slice(&path_len.to_be_bytes());
    record.extend_from_slice(path.as_bytes());
    record.push(kind as u8);
    record.extend_from_slice(&attrs.size.to_be_bytes());
    record.extend_from_slice(&attrs.allocated.to_be_bytes());
    record.extend_from_slice(&attrs.mtime_ns.to_be_bytes());
    record.extend_from_slice(&attrs.ctime_ns.to_be_bytes());
    record.extend_from_slice(&attrs.inode.to_be_bytes());
    record.extend_from_slice(&attrs.dev.to_be_bytes());
    Ok(record)
}

struct ProbeOutput {
    component_ns: u128,
    mode: Mode,
    oracle_enabled: bool,
    source: &'static str,
    summary: Summary,
}

impl ProbeOutput {
    fn new(mode: Mode, source: &'static str, component: Duration, summary: Summary) -> Self {
        Self { component_ns: component.as_nanos(), mode, oracle_enabled: true, source, summary }
    }

    fn render(&self) -> String {
        let summary = &self.summary;
        let digest = json_optional_string(summary.engine_digest.as_deref());
        let content_digest = json_optional_string(summary.content_digest.as_deref());
        let commit = json_commit_summary(summary.commit.as_ref());
        let counters = json_counter_summary(summary.counters.as_ref());
        let index_len = json_optional_u64(summary.index_len);
        let newest_file_mtime_ns = json_optional_i64(summary.newest_file_mtime_ns);
        let snapshot_bytes = json_optional_u64(summary.snapshot_bytes);
        let snapshot_written = summary
            .snapshot_written
            .map_or_else(|| "null".to_string(), |written| written.to_string());
        format!(
            concat!(
                "{{\"component_ns\":{},\"attribution\":{},\"mode\":\"{}\",",
                "\"oracle_enabled\":{},\"schema\":\"{}\",",
                "\"scan_diagnostics\":{},\"source\":\"{}\",\"summary\":{{",
                "\"allocated_bytes\":{},\"apparent_bytes\":{},",
                "\"apply\":{{\"inserted\":{},\"invalidated\":{},",
                "\"removed\":{},\"stale\":{},\"unchanged\":{},\"updated\":{}}},",
                "\"complete\":{},\"dirs\":{},\"dirs_read\":{},",
                "\"content\":{{\"analyzed\":{},\"applied\":{},\"binary\":{},",
                "\"cache_hits\":{},\"candidates\":{},\"digest\":{},",
                "\"invalid_utf8\":{},\"records\":{}}},",
                "\"commit\":{},",
                "\"counters\":{},",
                "\"engine_digest\":{},\"entries\":{},\"errors\":{},",
                "\"files\":{},\"index_len\":{},\"newest_file_mtime_ns\":{},\"other\":{},",
                "\"query_iterations\":{},\"query_observations\":{},",
                "\"snapshot_bytes\":{},\"snapshot_written\":{},",
                "\"symlinks\":{}}}}}"
            ),
            self.component_ns,
            json_attribution(self.summary.attribution.as_ref()),
            self.mode.name(),
            self.oracle_enabled,
            PROBE_SCHEMA,
            json_scan_diagnostics(self.summary.scan_diagnostics.as_ref()),
            self.source,
            summary.allocated_bytes,
            summary.apparent_bytes,
            summary.apply.inserted,
            summary.apply.invalidated,
            summary.apply.removed,
            summary.apply.stale,
            summary.apply.unchanged,
            summary.apply.updated,
            summary.complete,
            summary.dirs,
            summary.dirs_read,
            summary.content_analyzed,
            summary.content_applied,
            summary.content_binary,
            summary.content_cache_hits,
            summary.content_candidates,
            content_digest,
            summary.content_invalid_utf8,
            summary.content_records,
            commit,
            counters,
            digest,
            summary.entries,
            summary.errors,
            summary.files,
            index_len,
            newest_file_mtime_ns,
            summary.other,
            summary.query_iterations,
            summary.query_observations,
            snapshot_bytes,
            snapshot_written,
            summary.symlinks,
        )
    }
}

fn json_commit_summary(summary: Option<&CommitSummary>) -> String {
    let Some(summary) = summary else {
        return "null".into();
    };
    format!(
        concat!(
            "{{\"algorithm\":\"{}\",\"all_dirty_commits\":{},",
            "\"changes\":{},\"commits\":{},\"digest\":\"{}\",",
            "\"dirty_paths\":{},\"first_clock\":{},\"last_clock\":{},",
            "\"observations\":{},\"state_transitions\":{}}}"
        ),
        COMMIT_DIGEST_ALGORITHM,
        summary.all_dirty_commits,
        summary.changes,
        summary.commits,
        summary.digest,
        summary.dirty_paths,
        json_optional_u64(summary.first_clock),
        json_optional_u64(summary.last_clock),
        summary.observations,
        summary.state_transitions,
    )
}

fn json_counter_summary(summary: Option<&CounterSummary>) -> String {
    let Some(summary) = summary else {
        return "null".into();
    };
    format!(
        concat!(
            "{{\"allocs\":{},\"reallocs\":{},\"frees\":{},\"bytes_allocated\":{},",
            "\"baseline_batches\":{},\"baseline_accepted_ops\":{},",
            "\"detached_builds\":{},\"detached_entries\":{},",
            "\"detached_walk_us\":{},\"detached_finish_us\":{},",
            "\"opened_batches\":{},\"opened_accepted_ops\":{},",
            "\"public_batches\":{},\"public_accepted_ops\":{},",
            "\"ancestry_overlay_inserts\":{},\"ancestry_path_comparisons\":{},",
            "\"ancestry_parent_proofs\":{},\"effect_paths\":{},",
            "\"effect_path_bytes\":{},\"impact_candidates\":{},",
            "\"impact_ancestor_visits\":{},\"impact_retained_dirty_paths\":{},",
            "\"impact_all_dirty\":{},",
            "\"journal_retained_commits\":{},\"journal_cloned_commits\":{},",
            "\"journal_oversized_commits\":{},\"journal_dropped_commits\":{}}}"
        ),
        summary.allocs,
        summary.reallocs,
        summary.frees,
        summary.bytes_allocated,
        summary.baseline_batches,
        summary.baseline_accepted_ops,
        summary.detached_builds,
        summary.detached_entries,
        summary.detached_walk_us,
        summary.detached_finish_us,
        summary.opened_batches,
        summary.opened_accepted_ops,
        summary.public_batches,
        summary.public_accepted_ops,
        summary.ancestry_overlay_inserts,
        summary.ancestry_path_comparisons,
        summary.ancestry_parent_proofs,
        summary.effect_paths,
        summary.effect_path_bytes,
        summary.impact_candidates,
        summary.impact_ancestor_visits,
        summary.impact_retained_dirty_paths,
        summary.impact_all_dirty,
        summary.journal_retained_commits,
        summary.journal_cloned_commits,
        summary.journal_oversized_commits,
        summary.journal_dropped_commits,
    )
}

fn json_scan_diagnostics(value: Option<&fdu_core::scan::ScanDiagnostics>) -> String {
    value.map_or_else(|| "null".into(), fdu_core::scan::ScanDiagnostics::to_json)
}

fn json_attribution(value: Option<&fdu_core::scan::WalkAttribution>) -> String {
    value.map_or_else(
        || "null".into(),
        |a| {
            format!(
                concat!(
                    "{{\"wall_ns\":{},\"work_ns\":{},\"starved_ns\":{},",
                    "\"lock_wait_ns\":{},\"send_ns\":{},\"claims\":{},",
                    "\"lock_ops\":{},\"lock_contended\":{}}}"
                ),
                a.wall_ns,
                a.work_ns,
                a.starved_ns,
                a.lock_wait_ns,
                a.send_ns,
                a.claims,
                a.lock_ops,
                a.lock_contended,
            )
        },
    )
}

fn json_optional_string(value: Option<&str>) -> String {
    value.map_or_else(|| "null".into(), |value| format!("\"{}\"", json_escape(value)))
}

fn json_optional_u64(value: Option<u64>) -> String {
    value.map_or_else(|| "null".into(), |value| value.to_string())
}

fn json_optional_i64(value: Option<i64>) -> String {
    value.map_or_else(|| "null".into(), |value| value.to_string())
}

fn json_escape(value: &str) -> String {
    let mut escaped = String::new();
    for character in value.chars() {
        match character {
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '\u{08}' => escaped.push_str("\\b"),
            '\u{0c}' => escaped.push_str("\\f"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            character if character <= '\u{1f}' => {
                let _ = write!(escaped, "\\u{:04x}", u32::from(character));
            }
            character => escaped.push(character),
        }
    }
    escaped
}

#[derive(Default)]
struct MultisetDigest {
    count: u64,
    sum: [u8; 32],
    xor: [u8; 32],
}

impl MultisetDigest {
    fn add(&mut self, record: &[u8]) {
        let leaf = Sha256::digest(record);
        let mut carry = 0_u16;
        for index in (0..32).rev() {
            self.xor[index] ^= leaf[index];
            let total = u16::from(self.sum[index]) + u16::from(leaf[index]) + carry;
            self.sum[index] = total.to_be_bytes()[1];
            carry = total >> 8;
        }
        self.count = self.count.saturating_add(1);
    }

    fn finish(self) -> String {
        let mut final_record = Vec::with_capacity(DIGEST_ALGORITHM.len() + 73);
        final_record.extend_from_slice(DIGEST_ALGORITHM.as_bytes());
        final_record.push(0);
        final_record.extend_from_slice(&self.count.to_be_bytes());
        final_record.extend_from_slice(&self.xor);
        final_record.extend_from_slice(&self.sum);
        hex(&Sha256::digest(&final_record))
    }
}

struct Sha256 {
    buffer: [u8; 64],
    buffer_len: usize,
    length_bytes: u64,
    state: [u32; 8],
}

impl Sha256 {
    const INITIAL: [u32; 8] = [
        0x6a09_e667,
        0xbb67_ae85,
        0x3c6e_f372,
        0xa54f_f53a,
        0x510e_527f,
        0x9b05_688c,
        0x1f83_d9ab,
        0x5be0_cd19,
    ];

    fn new() -> Self {
        Self { buffer: [0; 64], buffer_len: 0, length_bytes: 0, state: Self::INITIAL }
    }

    fn digest(bytes: &[u8]) -> [u8; 32] {
        let mut hash = Self::new();
        hash.update(bytes);
        hash.finalize()
    }

    fn update(&mut self, mut bytes: &[u8]) {
        self.length_bytes =
            self.length_bytes.saturating_add(u64::try_from(bytes.len()).unwrap_or(u64::MAX));
        if self.buffer_len > 0 {
            let wanted = (64 - self.buffer_len).min(bytes.len());
            self.buffer[self.buffer_len..self.buffer_len + wanted]
                .copy_from_slice(&bytes[..wanted]);
            self.buffer_len += wanted;
            bytes = &bytes[wanted..];
            if self.buffer_len == 64 {
                Self::compress(&mut self.state, &self.buffer);
                self.buffer_len = 0;
            }
        }
        while bytes.len() >= 64 {
            let (block, remaining) = bytes.split_at(64);
            let mut block_array = [0_u8; 64];
            block_array.copy_from_slice(block);
            Self::compress(&mut self.state, &block_array);
            bytes = remaining;
        }
        self.buffer[..bytes.len()].copy_from_slice(bytes);
        self.buffer_len = bytes.len();
    }

    fn finalize(mut self) -> [u8; 32] {
        let bit_length = self.length_bytes.saturating_mul(8);
        self.buffer[self.buffer_len] = 0x80;
        self.buffer_len += 1;
        if self.buffer_len > 56 {
            self.buffer[self.buffer_len..].fill(0);
            Self::compress(&mut self.state, &self.buffer);
            self.buffer = [0; 64];
        } else {
            self.buffer[self.buffer_len..56].fill(0);
        }
        self.buffer[56..].copy_from_slice(&bit_length.to_be_bytes());
        Self::compress(&mut self.state, &self.buffer);
        let mut output = [0_u8; 32];
        for (chunk, word) in output.as_chunks_mut::<4>().0.iter_mut().zip(self.state) {
            *chunk = word.to_be_bytes();
        }
        output
    }

    #[allow(clippy::many_single_char_names)]
    fn compress(state: &mut [u32; 8], block: &[u8; 64]) {
        const K: [u32; 64] = [
            0x428a_2f98,
            0x7137_4491,
            0xb5c0_fbcf,
            0xe9b5_dba5,
            0x3956_c25b,
            0x59f1_11f1,
            0x923f_82a4,
            0xab1c_5ed5,
            0xd807_aa98,
            0x1283_5b01,
            0x2431_85be,
            0x550c_7dc3,
            0x72be_5d74,
            0x80de_b1fe,
            0x9bdc_06a7,
            0xc19b_f174,
            0xe49b_69c1,
            0xefbe_4786,
            0x0fc1_9dc6,
            0x240c_a1cc,
            0x2de9_2c6f,
            0x4a74_84aa,
            0x5cb0_a9dc,
            0x76f9_88da,
            0x983e_5152,
            0xa831_c66d,
            0xb003_27c8,
            0xbf59_7fc7,
            0xc6e0_0bf3,
            0xd5a7_9147,
            0x06ca_6351,
            0x1429_2967,
            0x27b7_0a85,
            0x2e1b_2138,
            0x4d2c_6dfc,
            0x5338_0d13,
            0x650a_7354,
            0x766a_0abb,
            0x81c2_c92e,
            0x9272_2c85,
            0xa2bf_e8a1,
            0xa81a_664b,
            0xc24b_8b70,
            0xc76c_51a3,
            0xd192_e819,
            0xd699_0624,
            0xf40e_3585,
            0x106a_a070,
            0x19a4_c116,
            0x1e37_6c08,
            0x2748_774c,
            0x34b0_bcb5,
            0x391c_0cb3,
            0x4ed8_aa4a,
            0x5b9c_ca4f,
            0x682e_6ff3,
            0x748f_82ee,
            0x78a5_636f,
            0x84c8_7814,
            0x8cc7_0208,
            0x90be_fffa,
            0xa450_6ceb,
            0xbef9_a3f7,
            0xc671_78f2,
        ];
        let mut words = [0_u32; 64];
        for (index, chunk) in block.as_chunks::<4>().0.iter().enumerate() {
            words[index] = u32::from_be_bytes(*chunk);
        }
        for index in 16..64 {
            let s0 = words[index - 15].rotate_right(7)
                ^ words[index - 15].rotate_right(18)
                ^ (words[index - 15] >> 3);
            let s1 = words[index - 2].rotate_right(17)
                ^ words[index - 2].rotate_right(19)
                ^ (words[index - 2] >> 10);
            words[index] =
                words[index - 16].wrapping_add(s0).wrapping_add(words[index - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = *state;
        for index in 0..64 {
            let sum1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let choice = (e & f) ^ (!e & g);
            let temporary1 = h
                .wrapping_add(sum1)
                .wrapping_add(choice)
                .wrapping_add(K[index])
                .wrapping_add(words[index]);
            let sum0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let majority = (a & b) ^ (a & c) ^ (b & c);
            let temporary2 = sum0.wrapping_add(majority);
            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temporary1);
            d = c;
            c = b;
            b = a;
            a = temporary1.wrapping_add(temporary2);
        }
        for (slot, value) in state.iter_mut().zip([a, b, c, d, e, f, g, h]) {
            *slot = slot.wrapping_add(value);
        }
    }
}

fn hex(bytes: &[u8]) -> String {
    let mut output = String::with_capacity(bytes.len().saturating_mul(2));
    for byte in bytes {
        let _ = write!(output, "{byte:02x}");
    }
    output
}

#[derive(Debug)]
struct ProbeError(String);

type ProbeResult<T> = Result<T, ProbeError>;

impl From<fdu_core::Error> for ProbeError {
    fn from(error: fdu_core::Error) -> Self {
        Self(error.to_string())
    }
}

impl From<std::io::Error> for ProbeError {
    fn from(error: std::io::Error) -> Self {
        Self(error.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn content_digest_distinguishes_equal_values_with_different_unit_outcomes() {
        fn summarize_empty_file(name: &str, profile: AnalysisSet) -> Summary {
            let root = tempfile::tempdir().expect("root");
            std::fs::write(root.path().join(name), []).expect("empty file");
            let (mut index, _) =
                fdu_core::scan::scan_into_index(root.path(), &ScanConfig::default()).expect("scan");
            let report =
                fdu_core::content::analyze_index(&mut index, AnalysisRequest::new(profile, 1));
            assert!(report.is_complete());
            let total = &index.content().expect("content").rollup(Path::new("")).unwrap().total;
            assert_eq!(total.lines.metrics, Default::default());
            assert_eq!(total.code.metrics, Default::default());
            assert_eq!(total.words.metrics, Default::default());
            let mut summary = Summary::default();
            attach_content_summary(&mut summary, &index);
            summary
        }

        let analyzed = summarize_empty_file("empty.rs", AnalysisSet::ALL);
        let unsupported = summarize_empty_file("empty.hs", AnalysisSet::ALL);
        let unrequested = summarize_empty_file("empty.rs", AnalysisSet::NONE.with_lines());
        assert_eq!(analyzed.content_records, unsupported.content_records);
        assert_eq!(analyzed.content_analyzed, unsupported.content_analyzed);
        assert_eq!(analyzed.content_binary, unsupported.content_binary);
        assert_eq!(analyzed.content_invalid_utf8, unsupported.content_invalid_utf8);
        assert_ne!(analyzed.content_digest, unsupported.content_digest);
        assert_ne!(analyzed.content_digest, unrequested.content_digest);
        assert_ne!(unsupported.content_digest, unrequested.content_digest);
    }

    #[test]
    fn sha256_matches_standard_vectors() {
        assert_eq!(
            hex(&Sha256::digest(b"")),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hex(&Sha256::digest(b"abc")),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn multiset_digest_is_order_independent() {
        let mut first = MultisetDigest::default();
        first.add(b"one");
        first.add(b"two");
        let mut second = MultisetDigest::default();
        second.add(b"two");
        second.add(b"one");
        assert_eq!(first.finish(), second.finish());
    }

    #[test]
    fn json_render_is_one_complete_object() {
        let rendered =
            ProbeOutput::new(Mode::ScanIndex, "scan", Duration::from_nanos(7), Summary::default())
                .render();
        assert!(rendered.starts_with("{\"component_ns\":7,"));
        assert!(rendered.ends_with('}'));
        assert!(rendered.contains("\"schema\":\"fdu-perf-probe-v1\""));
        assert!(rendered.contains("\"oracle_enabled\":true"));
    }

    #[test]
    fn no_oracle_profile_summary_does_not_walk_the_index() {
        let arguments = Arguments::parse(
            ["scan-index", "--root", "/root", "--no-oracle"].into_iter().map(OsString::from),
        )
        .expect("profile arguments");
        let index = Index::new("/root");

        let summary = summarize_index(&arguments, &index).expect("unverified summary");

        assert!(!arguments.oracle_enabled);
        assert_eq!(summary.entries, 1);
        assert_eq!(summary.dirs, 1);
        assert!(summary.engine_digest.is_none());
    }

    #[test]
    fn opened_oracle_reports_the_measured_state_not_a_fresh_scan() {
        let root = tempfile::tempdir().expect("opened oracle root");
        std::fs::write(root.path().join("visible.txt"), b"visible").expect("visible file");
        std::fs::write(root.path().join(".hidden.txt"), b"hidden").expect("hidden file");
        let arguments = Arguments::parse(
            [
                OsString::from("opened-discovery"),
                OsString::from("--root"),
                root.path().as_os_str().to_owned(),
            ]
            .into_iter(),
        )
        .expect("probe arguments");
        let expected = scan_index(&arguments).expect("independent full scan").summary;
        let options = OpenOptions {
            // Stand in for a backend bug that silently omits a retained entry. The
            // probe must expose that difference to the independent corpus oracle.
            hidden: Some(std::sync::Arc::new(fdu_core::HiddenPolicy::prune_hidden(
                Vec::<OsString>::new(),
            ))),
            ..OpenOptions::default()
        };

        let actual =
            opened_discovery_with_options(&arguments, options).expect("opened discovery").summary;

        assert!(actual.complete);
        assert_eq!(expected.files, 2);
        assert_eq!(actual.files, 1, "summary must describe the measured opened index");
        assert_ne!(actual.engine_digest, expected.engine_digest);
        assert!(validate_producer_summary(&actual, &expected).is_err());
    }

    #[test]
    fn opened_oracle_matches_detached_rows_across_pages_and_on_an_empty_tree() {
        let root = tempfile::tempdir().expect("opened oracle root");
        let arguments = Arguments::parse(
            [
                OsString::from("opened-discovery"),
                OsString::from("--root"),
                root.path().as_os_str().to_owned(),
            ]
            .into_iter(),
        )
        .expect("probe arguments");
        for file_count in [0, fdu_core::MAX_PAGE_ROWS + 1] {
            for file in 0..file_count {
                std::fs::write(root.path().join(format!("file-{file}.txt")), b"row")
                    .expect("fixture file");
            }
            let expected = scan_index(&arguments).expect("independent scan").summary;
            let actual = opened_discovery(&arguments).expect("opened discovery").summary;

            assert!(actual.complete);
            assert_eq!(actual.files, u64::try_from(file_count).expect("file count"));
            assert_eq!(actual.index_len, expected.index_len);
            assert_eq!(actual.engine_digest, expected.engine_digest);
            validate_producer_summary(&actual, &expected).expect("exact totals");
        }
    }

    #[test]
    fn opened_oracle_rejects_an_unavailable_version() {
        let root = tempfile::tempdir().expect("opened oracle root");
        let opened = open_planned(root.path(), OpenOptions::default()).expect("open");
        let initial = opened.read(ReadRequest::default()).expect("initial read");
        let unavailable = EngineVersion { sequence: Clock(u64::MAX), ..initial.version };

        let result = summarize_opened(&opened, unavailable);

        opened.close().expect("close");
        assert!(result.is_err(), "validation must not read a different committed version");
    }

    #[test]
    fn opened_profile_can_skip_validation_without_claiming_a_digest() {
        let root = tempfile::tempdir().expect("opened profile root");
        let arguments = Arguments::parse(
            [
                OsString::from("opened-discovery"),
                OsString::from("--root"),
                root.path().as_os_str().to_owned(),
                OsString::from("--no-oracle"),
            ]
            .into_iter(),
        )
        .expect("probe arguments");

        let output = execute_repeated(&arguments).expect("unverified profile");

        assert!(!output.oracle_enabled);
        assert!(output.summary.engine_digest.is_none());
        assert!(output.summary.complete);
    }

    #[test]
    fn opened_discovery_refuses_walk_flags_it_cannot_apply() {
        // The last two select and record a one-shot walk trace. An opened root has neither,
        // so accepting them would label a run with a policy or trace it never had.
        let walk_only: [&[&str]; 6] = [
            &["--threads", "1"],
            &["--no-controls"],
            &["--max-depth", "2"],
            &["--order", "depth-first"],
            &["--diagnostics"],
            &["--worker-policy", "repeated"],
        ];
        for flag in walk_only {
            let error = Arguments::parse(
                ["opened-discovery", "--root", "/root"]
                    .into_iter()
                    .chain(flag.iter().copied())
                    .map(OsString::from),
            )
            .expect_err("opened discovery has no option for this walk setting");
            assert!(error.0.contains(flag[0]), "{}", error.0);

            // The same setting still reaches the modes that apply it.
            Arguments::parse(
                ["scan-index", "--root", "/root"]
                    .into_iter()
                    .chain(flag.iter().copied())
                    .map(OsString::from),
            )
            .expect("a detached scan applies this walk setting");
        }
        Arguments::parse(
            ["opened-discovery", "--root", "/root", "--batch-size", "2"]
                .into_iter()
                .map(OsString::from),
        )
        .expect("opened discovery applies its batch size");
        for flag in walk_only {
            let error = Arguments::parse(
                ["opened-second-report", "--root", "/root"]
                    .into_iter()
                    .chain(flag.iter().copied())
                    .map(OsString::from),
            )
            .expect_err("opened second report has no option for this walk setting");
            assert!(error.0.contains(flag[0]), "{}", error.0);
        }
    }

    #[test]
    fn one_shot_report_modes_apply_no_controls_as_the_command_line_applies_no_gitignore() {
        for mode in ["default-tree", "summary"] {
            let observing = Arguments::parse(
                [mode, "--root", "/root", "--snapshot", "/snapshot"]
                    .into_iter()
                    .map(OsString::from),
            )
            .expect("the default invocation");
            assert!(observing.scan.read_controls, "{mode} observes .gitignore by default");
            let blind = Arguments::parse(
                [mode, "--root", "/root", "--snapshot", "/snapshot", "--no-controls"]
                    .into_iter()
                    .map(OsString::from),
            )
            .expect("the one-shot planner follows the caller's observation");
            assert!(!blind.scan.read_controls, "{mode} applies --no-controls");
        }

        // An index-returning scan is not planned, so the flag still reaches it.
        let arguments = Arguments::parse(
            ["scan-index", "--root", "/root", "--no-controls"].into_iter().map(OsString::from),
        )
        .expect("a detached scan applies --no-controls");
        assert!(!arguments.scan.read_controls);
    }

    /// Every probe mode but opened-discovery, which refuses walk flags on its own terms.
    const ALL_MODES: &[&str] = &[
        "all-units-cache-hit",
        "all-units-seed",
        "code-sloc",
        "code-sloc-cache-hit",
        "code-sloc-seed",
        "content-alternating-units",
        "content-basic",
        "content-binary-gate",
        "content-cache-hit",
        "content-disabled",
        "content-open",
        "content-query",
        "content-seed",
        "detect-ambiguous",
        "detect-resolved",
        "document-cache-hit",
        "document-seed",
        "delta-apply",
        "delta-apply-batched",
        "delta-apply-large",
        "graph-extract",
        "graph-metadata",
        "markdown-prose",
        "query",
        "render-json",
        "render-json-string",
        "render-jsonl",
        "render-jsonl-string",
        "render-long",
        "render-paths",
        "render-yaml",
        "render-yaml-string",
        "revalidate",
        "cold-open-save",
        "default-tree",
        "row-measures-type-mix",
        "scan-index",
        "scan-producer",
        "snapshot-load",
        "snapshot-save",
        "summary",
        "text-prose",
        "validate-index",
        "opened-second-report",
        "opened-flat-selected",
        "opened-aggregate-selected",
        "opened-overview-reports",
        "index-second-report",
        // opened-discovery is covered by opened_discovery_refuses_walk_flags_it_cannot_apply.
    ];

    #[test]
    fn every_mode_refuses_diagnostics_and_worker_policy_it_cannot_apply() {
        // Mirrors `execute`'s dispatch, not the bead that reported this: `scan_producer`
        // and `scan_index` (which `validate-index` also runs through) read both
        // `arguments.diagnostics` and `arguments.worker_policy`; `default_tree` reads only
        // diagnostics, because `prepare_report_with_scan_diagnostics` takes no
        // worker-policy argument. Every other mode -- opened-discovery included, covered
        // above -- reads neither field at all.
        const DIAGNOSTICS_MODES: &[&str] =
            &["scan-producer", "scan-index", "validate-index", "default-tree"];
        const WORKER_POLICY_MODES: &[&str] = &["scan-producer", "scan-index", "validate-index"];

        for mode in ALL_MODES.iter().copied() {
            let diagnostics_result = Arguments::parse(
                [mode, "--root", "/root", "--snapshot", "/snapshot", "--diagnostics"]
                    .into_iter()
                    .map(OsString::from),
            );
            if DIAGNOSTICS_MODES.contains(&mode) {
                diagnostics_result
                    .unwrap_or_else(|error| panic!("{mode} applies --diagnostics: {}", error.0));
            } else {
                let error = diagnostics_result
                    .expect_err(&format!("{mode} has no scan-diagnostics output to fill"));
                assert!(error.0.contains("--diagnostics"), "{}", error.0);
                assert!(error.0.contains(mode), "{}", error.0);
            }

            let worker_policy_result = Arguments::parse(
                [mode, "--root", "/root", "--snapshot", "/snapshot", "--worker-policy", "repeated"]
                    .into_iter()
                    .map(OsString::from),
            );
            if WORKER_POLICY_MODES.contains(&mode) {
                worker_policy_result
                    .unwrap_or_else(|error| panic!("{mode} applies --worker-policy: {}", error.0));
            } else {
                let error = worker_policy_result
                    .expect_err(&format!("{mode} has no worker-policy experiment to select"));
                assert!(error.0.contains("--worker-policy"), "{}", error.0);
                assert!(error.0.contains(mode), "{}", error.0);
            }
        }
    }

    #[test]
    fn every_mode_refuses_a_progress_handle_it_cannot_attach() {
        // Mirrors `execute`'s dispatch: only `default_tree` and `summary_tier` prepare a
        // one-shot report, which is where `prepare_report_with_progress` attaches a handle.
        const PROGRESS_MODES: &[&str] = &["default-tree", "summary"];

        for mode in ALL_MODES.iter().copied().chain(["opened-discovery"]) {
            let result = Arguments::parse(
                [mode, "--root", "/root", "--snapshot", "/snapshot", "--progress"]
                    .into_iter()
                    .map(OsString::from),
            );
            if PROGRESS_MODES.contains(&mode) {
                let arguments =
                    result.unwrap_or_else(|error| panic!("{mode} applies --progress: {}", error.0));
                assert!(arguments.progress, "{mode}");
            } else {
                let error = result.expect_err(&format!("{mode} has no one-shot report to observe"));
                assert!(error.0.contains("--progress"), "{}", error.0);
                assert!(error.0.contains(mode), "{}", error.0);
            }
        }

        // No entry point takes a handle and retains scan diagnostics, in either order.
        for flags in [["--progress", "--diagnostics"], ["--diagnostics", "--progress"]] {
            let error = Arguments::parse(
                ["default-tree", "--root", "/root", "--snapshot", "/snapshot"]
                    .into_iter()
                    .chain(flags)
                    .map(OsString::from),
            )
            .expect_err("a handle and diagnostics have no common entry point");
            assert!(error.0.contains("--progress"), "{}", error.0);
            assert!(error.0.contains("--diagnostics"), "{}", error.0);
        }
    }

    #[test]
    fn one_shot_report_modes_count_the_walk_through_an_attached_handle() {
        let root = tempfile::tempdir().expect("root tempdir");
        let scratch = tempfile::tempdir().expect("scratch tempdir");
        std::fs::create_dir(root.path().join("nested")).expect("nested directory");
        std::fs::write(root.path().join("nested/one.txt"), b"one").expect("file");
        std::fs::write(root.path().join("two.txt"), b"two!").expect("file");
        for mode in ["default-tree", "summary"] {
            let parse = |extra: &[&str]| {
                Arguments::parse(
                    [
                        OsString::from(mode),
                        OsString::from("--root"),
                        root.path().as_os_str().to_owned(),
                        OsString::from("--snapshot"),
                        scratch.path().join(format!("{mode}.fdu")).into_os_string(),
                    ]
                    .into_iter()
                    .chain(extra.iter().map(OsString::from)),
                )
                .expect("probe arguments")
            };
            let plain = execute(&parse(&[])).expect("without a handle").summary;
            let observed = parse(&["--progress"]);
            let (basis, delivery) = open_plan(
                &observed.root,
                &observed.scan,
                CachePolicy::Off,
                None,
                AnalysisRequest::default(),
            );
            let request = Request::new(
                basis,
                Query { views: vec![ViewSpec::Summary], ..Query::default() },
                std::time::SystemTime::now(),
            );
            let (_, _, performance, progress) =
                prepare_one_shot(&observed, &request, &delivery).expect("with a handle");
            let progress = progress.expect("--progress attaches a handle");
            assert_eq!(progress.snapshot().files, 2, "{mode}: both files walked");
            verify_progress(Some(&progress), &performance).expect("the handle counted the walk");

            let summary = execute(&observed).expect("the mode with a handle").summary;
            assert_eq!(
                (summary.files, summary.dirs, summary.apparent_bytes, summary.complete),
                (plain.files, plain.dirs, plain.apparent_bytes, plain.complete),
                "{mode}: a handle observes the run and changes nothing about it"
            );
        }

        // A handle nothing reported through is refused rather than recorded as attached.
        let performance = fdu_core::PerformanceSummary { walked_files: 2, ..Default::default() };
        let error = verify_progress(Some(&fdu_core::Progress::new()), &performance)
            .expect_err("an unobserved handle");
        assert!(error.0.contains("did not observe"), "{}", error.0);
        verify_progress(None, &performance).expect("no handle, nothing to check");
    }

    #[test]
    fn component_counters_exclude_validation_but_retain_late_worker_counts() {
        use fdu_core::counters::Counts;

        // `Counts` is non-exhaustive, so a literal cannot build it from outside the crate.
        let with_allocs = |allocs: u64| {
            let mut counts = Counts::default();
            counts.allocs = allocs;
            counts
        };
        let before = with_allocs(10);
        let validation_before = with_allocs(5);
        let validation_after = with_allocs(35);
        let mut after = with_allocs(140);
        after.opened_accepted_ops = 7;

        let counts =
            CounterSummary::between(&before, &after, Some((&validation_before, &validation_after)));

        assert_eq!(counts.allocs, 100, "only the 30 validation allocations are excluded");
        assert_eq!(counts.opened_accepted_ops, 7, "late worker folds remain engine work");
    }

    #[test]
    fn default_tree_leaves_no_snapshot_and_a_written_one_matches_the_cli_scope() {
        let root = tempfile::tempdir().expect("root tempdir");
        let scratch = tempfile::tempdir().expect("scratch tempdir");
        let snapshot = scratch.path().join("snapshot.fdu");
        std::fs::write(root.path().join(".gitignore"), b"ignored.txt\n").expect("control");
        std::fs::write(root.path().join("ignored.txt"), b"still counted").expect("file");
        let arguments = Arguments::parse(
            [
                OsString::from("default-tree"),
                OsString::from("--root"),
                root.path().as_os_str().to_owned(),
                OsString::from("--snapshot"),
                snapshot.as_os_str().to_owned(),
            ]
            .into_iter(),
        )
        .expect("probe arguments");

        let output = default_tree(&arguments).expect("default-tree probe");

        assert_eq!(output.summary.files, 2, "the CLI still counts ignored files");
        // The default command is a one-shot metadata report, which `auto` never persists.
        assert!(!snapshot.exists(), "the default command leaves no snapshot");
        assert_eq!(output.summary.snapshot_written, Some(false));
        // The probe observes control state by default, as the command line does, so the
        // snapshot a writing job leaves under the same settings carries that scope.
        assert!(arguments.scan.read_controls, "the default command observes .gitignore");
        cold_open_save(&arguments).expect("write the snapshot the default command skips");
        let (mut basis, mut delivery) = open_plan(
            root.path(),
            &arguments.scan,
            CachePolicy::Auto,
            Some(snapshot),
            AnalysisRequest::default(),
        );
        delivery.stale_ok = true;
        // Inspect the stored identity: controls-off reads may lawfully project a
        // controls-on snapshot, so admission alone cannot prove which scope was saved.
        assert!(
            fdu_core::snapshot::read_header(delivery.cache_path.as_ref().expect("cache path"))
                .expect("snapshot header")
                .expect("stored snapshot")
                .identity
                .controls
                .is_observed()
        );
        let (index, report) = fdu_core::open(&basis, &delivery).expect("the CLI scope");
        assert!(report.is_complete());
        assert_eq!(index.is_ignored(std::path::Path::new("ignored.txt")).ok(), Some(Some(true)));
        basis.scope.read_controls = false;
        let (projected, _) = fdu_core::open(&basis, &delivery).expect("controls-off projection");
        assert!(matches!(
            projected.is_ignored(Path::new("ignored.txt")),
            Err(fdu_core::Error::ControlStateNotObserved)
        ));
        assert_eq!(projected.total().files, index.total().files);
    }

    #[test]
    fn default_tree_probe_can_retain_full_index_scan_diagnostics() {
        let root = tempfile::tempdir().expect("root tempdir");
        let scratch = tempfile::tempdir().expect("scratch tempdir");
        std::fs::create_dir(root.path().join("nested")).expect("nested directory");
        std::fs::write(root.path().join("nested/file.txt"), b"trace me").expect("file");
        let arguments = Arguments::parse(
            [
                OsString::from("default-tree"),
                OsString::from("--root"),
                root.path().as_os_str().to_owned(),
                OsString::from("--snapshot"),
                scratch.path().join("snapshot.fdu").into_os_string(),
                OsString::from("--diagnostics"),
            ]
            .into_iter(),
        )
        .expect("probe arguments");

        let output = default_tree(&arguments).expect("default-tree probe");

        let diagnostics = output.summary.scan_diagnostics.expect("scan diagnostics");
        assert_eq!(diagnostics.schema, fdu_core::scan::SCAN_DIAGNOSTICS_SCHEMA);
        assert_eq!(diagnostics.worker_policy.ready_directories_at_finish, 0);
        assert_eq!(diagnostics.worker_policy.in_flight_directories_at_finish, 0);
    }

    #[test]
    fn index_second_report_times_the_product_query_report_path() {
        let root = tempfile::tempdir().expect("root tempdir");
        std::fs::write(root.path().join("keep.rs"), b"fn main() {}").expect("file");
        let arguments = Arguments::parse(
            ["index-second-report", "--root", root.path().to_str().expect("utf8")]
                .into_iter()
                .map(OsString::from),
        )
        .expect("probe arguments");

        let output = index_second_report(&arguments).expect("index-second-report");

        assert_eq!(output.summary.files, 1);
        assert!(output.summary.complete);
        assert_eq!(output.source, "index-retained");
    }

    #[test]
    fn content_query_oracle_compares_every_requested_section() {
        let root = tempfile::tempdir().expect("root tempdir");
        std::fs::write(root.path().join("main.rs"), b"fn main() {}\n").expect("rust file");
        std::fs::write(root.path().join("guide.md"), b"# Guide\n\nWords.\n")
            .expect("markdown file");
        let (mut index, scan) =
            fdu_core::scan::scan_into_index(root.path(), &ScanConfig::default()).expect("scan");
        assert!(scan.is_complete());
        let analysis = fdu_core::content::analyze_index(&mut index, document_request());
        assert!(analysis.is_complete());
        let views =
            vec![ViewSpec::Types, ViewSpec::Families, ViewSpec::Languages, ViewSpec::Documents];
        let request = Request::new(
            Basis::new(
                index.root_path().to_path_buf(),
                ScanConfig::default().into(),
                index.content_set(),
            ),
            Query { views, ..Query::default() },
            std::time::SystemTime::now(),
        );
        let mut report =
            fdu_core::query::report(&index, &request, std::time::UNIX_EPOCH, None).expect("report");

        verify_content_query_report(&index, &request, &report).expect("exact sections");
        report.sections.swap(0, 1);
        assert!(
            verify_content_query_report(&index, &request, &report).is_err(),
            "section order is part of the report answer"
        );
    }

    #[test]
    fn report_render_modes_stream_the_exact_string_document() {
        let root = tempfile::tempdir().expect("root tempdir");
        std::fs::create_dir(root.path().join("nested")).expect("directory");
        std::fs::write(root.path().join("nested/one.txt"), b"one").expect("file");
        std::fs::write(root.path().join("two.json"), br#"{"two":2}"#).expect("file");
        let arguments = Arguments::parse(
            ["render-json", "--root", root.path().to_str().expect("utf8")]
                .into_iter()
                .map(OsString::from),
        )
        .expect("probe arguments");
        let (_index, report) = report_for_render(&arguments, vec![ViewSpec::Tree, ViewSpec::Files])
            .expect("render report");

        for format in [
            fdu_core::report_format::Format::Json,
            fdu_core::report_format::Format::Jsonl,
            fdu_core::report_format::Format::Yaml,
        ] {
            let materialized =
                fdu_core::report_format::render(&report, format, false).expect("render report");
            let mut streamed = Vec::new();
            fdu_core::report_format::write(&report, format, false, &mut streamed)
                .expect("stream report");
            assert_eq!(streamed, materialized.as_bytes(), "{format:?}");
        }
    }

    #[test]
    fn summary_reports_newest_regular_file_mtime() {
        let attrs = |mtime_ns| Attrs {
            size: 1,
            allocated: 512,
            mtime_ns,
            ctime_ns: mtime_ns,
            inode: u64::try_from(mtime_ns).unwrap_or_default(),
            dev: 1,
        };
        let observation = Observation::new(vec![
            Op::Upsert { path: PathBuf::from("older"), kind: EntryKind::File, attrs: attrs(10) },
            Op::Upsert {
                path: PathBuf::from("newer-directory"),
                kind: EntryKind::Dir,
                attrs: attrs(99),
            },
            Op::Upsert {
                path: PathBuf::from("newest-file"),
                kind: EntryKind::File,
                attrs: attrs(30),
            },
        ]);
        let mut summary = Summary::default();

        summary.observe(&observation);

        assert_eq!(summary.newest_file_mtime_ns, Some(30));
        let rendered =
            ProbeOutput::new(Mode::ScanProducer, "scan", Duration::ZERO, summary).render();
        assert!(rendered.contains("\"newest_file_mtime_ns\":30"));
    }

    #[test]
    fn zero_eight_probe_modes_execute_cleanly() {
        let root = tempfile::tempdir().expect("root tempdir");
        let scratch = tempfile::tempdir().expect("scratch tempdir");
        std::fs::write(root.path().join("main.rs"), b"fn main() {}\n").expect("rust file");
        std::fs::write(root.path().join("guide.md"), b"# Guide\n\nWords.\n")
            .expect("markdown file");
        let root_str = root.path().to_str().expect("utf8");
        for mode in ["render-paths", "render-long", "row-measures-type-mix", "graph-metadata"] {
            let args = Arguments::parse([mode, "--root", root_str].into_iter().map(OsString::from))
                .expect("args");
            let out = execute(&args).expect("mode executes");
            assert!(out.summary.complete, "{mode} should be complete");
            assert!(out.summary.entries >= 3, "{mode} should populate index summary");
            assert!(out.summary.engine_digest.is_some(), "{mode} should populate engine_digest");
        }
        let extract_args =
            Arguments::parse(["graph-extract", "--root", root_str].into_iter().map(OsString::from))
                .expect("extract args");
        #[cfg(feature = "structure")]
        {
            let extract_out = execute(&extract_args).expect("graph-extract executes");
            assert!(extract_out.summary.complete, "graph-extract should be complete");
            assert!(extract_out.summary.content_analyzed >= 1);
            assert!(extract_out.summary.content_digest.is_some());
            assert!(extract_out.summary.engine_digest.is_some());
        }
        #[cfg(not(feature = "structure"))]
        {
            assert!(
                execute(&extract_args).is_err(),
                "graph-extract must fail closed without --features structure"
            );
        }
        let snapshot = scratch.path().join("units.fdu");
        let snap_str = snapshot.to_str().expect("utf8");
        let seed_args = Arguments::parse(
            ["all-units-seed", "--root", root_str, "--snapshot", snap_str]
                .into_iter()
                .map(OsString::from),
        )
        .expect("seed args");
        execute(&seed_args).expect("seed all units");
        let alt_args = Arguments::parse(
            ["content-alternating-units", "--root", root_str, "--snapshot", snap_str]
                .into_iter()
                .map(OsString::from),
        )
        .expect("alt args");
        let alt_out = execute(&alt_args).expect("alternating units executes");
        assert!(alt_out.summary.complete);
        assert!(alt_out.summary.content_cache_hits >= 4);
    }
}
