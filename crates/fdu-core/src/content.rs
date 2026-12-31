//! Optional, versioned file-content analysis.
//!
//! Metadata-only scans allocate none of these structures and open no file content.
//!
//! An analysis pass reads each file in 64 KiB chunks, schedules its candidates in
//! bounded batches, classifies code lines in pieces over a bounded window
//! ([`CodeAccumulator`]), and never truncates or size-skips an eligible file. One thing
//! is retained whole per worker, because an exact answer needs it: the source of a
//! Markdown file under the words unit, since the `CommonMark` parser resolves list
//! tightness, headings, and references across the whole document. That is bounded at
//! 64 MiB (`MARKDOWN_EXACT_BYTES`, stated with its reason in the analysis module): a
//! larger Markdown file is counted as plain text and its record says so
//! ([`CoverageReason::TextOnly`]). A file of another type retains at most its 16 KiB
//! classification prefix and one chunk once the prefix has settled its type.

mod content_analysis;
mod content_basic_metrics;
mod content_cache;
mod content_code_metrics;
mod content_index;
mod content_markdown_metrics;
mod content_model;
#[cfg(test)]
mod content_unit_sets_tests;

pub use content_analysis::{AnalysisReport, AnalyzerCoverage, analyze_index};
pub(crate) use content_analysis::{
    MARKDOWN_EXACT_BYTES, VerifiedSourceRefusal, analyze_index_observed, read_verified_source_into,
    verify_source_identity,
};
pub(crate) use content_basic_metrics::has_nul_byte;
pub use content_basic_metrics::{BasicAccumulator, TextAdmission};
pub use content_cache::{
    ContentCacheLoad, content_cache_path, load_content_cache, save_content_cache,
};
pub(crate) use content_cache::{
    MAGIC as SIDECAR_MAGIC, SIDECAR_FORMAT_VERSION, SIDECAR_TRAILER, SidecarMatch, SidecarPrologue,
    check_sidecar_integrity, decode_sidecar_os_string, identify_sidecar, paired_sidecar,
    put_sidecar_fingerprint, put_sidecar_identity, read_sidecar_fingerprint, read_sidecar_identity,
    read_sidecar_image, save_content_units, sidecar_path_stays_inside_root,
    sidecar_prologue_observed,
};
pub use content_code_metrics::CodeAccumulator;
pub(crate) use content_code_metrics::find_line_break;
pub(crate) use content_index::ContentTierState;
pub use content_index::{AnalyzerTally, ContentIndex, ContentRollUp, MetricTally};
pub(crate) use content_model::{
    AnalysisApplyOutcome, AnalysisCandidate, AnalysisObservation, ContentUnits, HasRelativePath,
    PathSlotMap, RestoreCandidate, RestoreCandidates,
};
pub use content_model::{
    AnalysisRequest, AnalysisSet, AnalyzerId, AnalyzerOutcome, AnalyzerVersion, BasicMetrics,
    CODE_SLOC, CODE_STRUCTURE, CONTENT_BASIC, CodeMetrics, ContentDetection, ContentProvenance,
    ContentUnit, CoverageReason, FileAnalysis, LogicalWordStats, MARKDOWN_PROSE, METRICS,
    MetricDef, MetricRollup, MetricValues, OptionsFingerprint, TEXT_LOGICAL, WordMetrics,
    metric_def,
};
