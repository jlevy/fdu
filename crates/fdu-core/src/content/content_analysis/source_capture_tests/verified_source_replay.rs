//! Replay the verified content worker over a pinned, unpacked source archive.

use std::env;
use std::io::{self, BufWriter, Write as _};
use std::path::{Path, PathBuf};

use crate::content::{
    AnalysisApplyOutcome, AnalysisCandidate, AnalysisObservation, ContentProvenance,
};
use crate::emit::{Event, JsonSink, Scalar, Shape, Sink as _};
use crate::scan::{ScanConfig, scan_into_index};

use super::super::{AnalysisLimits, SourceCapture, analyze_open_file};
use super::REQUEST;

const CAPTURE_LIMIT: usize = 16 * 1024 * 1024;

pub(super) fn required_path(variable: &str) -> io::Result<PathBuf> {
    env::var_os(variable).map(PathBuf::from).ok_or_else(|| {
        io::Error::new(io::ErrorKind::InvalidInput, format!("{variable} is required"))
    })
}

fn selected_extensions() -> io::Result<&'static [&'static str]> {
    match env::var("FDU_VERIFIED_SOURCE_LANGUAGE").as_deref() {
        Ok("python") => Ok(&["py"]),
        Ok("javascript") => Ok(&["js", "mjs", "cjs", "jsx"]),
        Ok("typescript") => Ok(&["ts", "tsx", "mts", "cts"]),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "FDU_VERIFIED_SOURCE_LANGUAGE must be python, javascript, or typescript",
        )),
    }
}

pub(super) fn source_name(path: &Path) -> io::Result<String> {
    // Components retain their original spelling. In particular, a backslash inside a
    // POSIX path component must never become a separator in the corpus inventory.
    path.iter()
        .map(std::ffi::OsStr::to_str)
        .collect::<Option<Vec<_>>>()
        .map(|components| components.join("/"))
        .ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidData,
                format!("corpus source path is not UTF-8: {path:?}"),
            )
        })
}

fn write_line(output: &mut dyn io::Write, fields: &[(&'static str, Scalar<'_>)]) -> io::Result<()> {
    let mut json = JsonSink::line_to(output);
    json.event(Event::BeginMap(Shape::Inline));
    for &(name, value) in fields {
        json.event(Event::Key(name));
        json.event(Event::Scalar(value));
    }
    json.event(Event::EndMap);
    json.finish().finish()?;
    output.write_all(b"\n")
}

pub(super) struct Corpus {
    pub index: crate::Index,
    pub candidates: Vec<(String, AnalysisCandidate)>,
}

pub(super) fn scan_corpus(root: &Path, extensions: &[&str]) -> io::Result<Corpus> {
    // The pinned inventory includes every tracked regular source in its selected roots.
    // No ignore filtering happens here. The independent comparator verifies membership.
    let config = ScanConfig { read_controls: false, ..ScanConfig::default() };
    let (mut index, scan) = scan_into_index(root, &config).map_err(io::Error::other)?;
    if !scan.is_complete() {
        return Err(io::Error::other(format!("corpus metadata scan failed: {:?}", scan.errors)));
    }
    index.prepare_content_analysis(REQUEST);
    let candidates = source_candidates(&index, extensions)?;
    Ok(Corpus { index, candidates })
}

pub(super) fn source_candidates(
    index: &crate::Index,
    extensions: &[&str],
) -> io::Result<Vec<(String, AnalysisCandidate)>> {
    let mut candidates = index
        .analysis_candidates(REQUEST.profile)
        .into_iter()
        .filter(|candidate| {
            candidate
                .relative_path
                .extension()
                .is_some_and(|extension| extensions.iter().any(|name| extension == *name))
        })
        .map(|candidate| Ok((source_name(&candidate.relative_path)?, candidate)))
        .collect::<io::Result<Vec<_>>>()?;
    candidates.sort_unstable_by(|(left, _), (right, _)| left.cmp(right));
    if candidates.is_empty() || candidates.windows(2).any(|pair| pair[0].0 == pair[1].0) {
        return Err(io::Error::other("corpus has no selected sources or ambiguous source paths"));
    }
    Ok(candidates)
}

#[test]
#[ignore = "requires a pinned source archive tree, dialect, and fresh output path"]
fn verified_source_corpus() -> io::Result<()> {
    let root = required_path("FDU_VERIFIED_SOURCE_ROOT")?;
    let destination = required_path("FDU_VERIFIED_SOURCE_OUTPUT")?;
    let Corpus { mut index, candidates } = scan_corpus(&root, selected_extensions()?)?;

    let parent = destination.parent().filter(|path| !path.as_os_str().is_empty());
    let mut temporary = tempfile::NamedTempFile::new_in(parent.unwrap_or_else(|| Path::new(".")))?;
    let mut output = BufWriter::new(temporary.as_file_mut());
    let provenance = ContentProvenance::for_request(REQUEST, index.types().fingerprint());
    let files = u64::try_from(candidates.len()).map_err(io::Error::other)?;
    let mut bytes = 0_u64;
    for (file, candidate) in candidates {
        let mut staged = None;
        let (analysis, size) = analyze_open_file::<true, _>(
            index.types(),
            &candidate,
            REQUEST,
            AnalysisLimits::default(),
            SourceCapture {
                limit: CAPTURE_LIMIT,
                cancelled: None,
                parse: <[u8]>::to_vec,
                staged: &mut staged,
            },
        );
        let source = staged
            .ok_or_else(|| {
                io::Error::other(format!(
                    "{file}: source capture did not complete ({})",
                    analysis.lines.coverage().as_str(),
                ))
            })?
            .map_err(|reason| {
                io::Error::other(format!("{file}: source capture refused ({reason:?})"))
            })?;
        let source = std::str::from_utf8(&source).map_err(io::Error::other)?;
        let observation = AnalysisObservation {
            candidate,
            profile: REQUEST.profile,
            provenance: provenance.clone(),
            analysis,
        };
        if index.apply_analysis(observation) != AnalysisApplyOutcome::Applied {
            return Err(io::Error::other(format!("{file}: index refused the source observation")));
        }
        bytes = bytes.checked_add(size).ok_or_else(|| io::Error::other("corpus byte overflow"))?;
        write_line(
            &mut output,
            &[
                ("record", Scalar::Str("source")),
                ("file", Scalar::Str(&file)),
                ("status", Scalar::Str("committed")),
                ("bytes", Scalar::U64(size)),
                ("source", Scalar::Str(source)),
            ],
        )?;
    }
    write_line(
        &mut output,
        &[
            ("record", Scalar::Str("summary")),
            ("files", Scalar::U64(files)),
            ("bytes", Scalar::U64(bytes)),
        ],
    )?;
    output.flush()?;
    drop(output);
    temporary.as_file().sync_all()?;
    temporary.persist_noclobber(destination)?;
    Ok(())
}
