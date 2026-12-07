use std::fs;
use std::io::Write as _;

use crate::content::AnalysisSet;
use crate::{Observation, Op, ScanConfig};

use super::*;

mod explicit_python_corpus;
#[cfg(any(unix, windows))]
mod retained_python_authored_targets;
#[cfg(any(unix, windows))]
mod retained_python_corpus;
#[cfg(any(unix, windows))]
mod retained_python_module_cycles;
#[cfg(any(unix, windows))]
mod retained_python_modules;
#[cfg(any(unix, windows))]
mod retained_python_prerequisites;
#[cfg(test)]
mod retained_python_tests;
mod verified_parser_client;
mod verified_source_replay;

const REQUEST: AnalysisRequest = AnalysisRequest { profile: AnalysisSet::ALL, workers: 1 };

struct Fixture {
    _root: tempfile::TempDir,
    index: Index,
    candidate: AnalysisCandidate,
}

impl Fixture {
    fn new(source: &[u8]) -> Self {
        let root = tempfile::tempdir().expect("source root");
        fs::write(root.path().join("source.py"), source).expect("source file");
        let (mut index, _) =
            crate::scan::scan_into_index(root.path(), &ScanConfig::default()).expect("scan root");
        index.prepare_content_analysis(REQUEST);
        let candidate = index.pending_analysis_candidates(REQUEST).pop().expect("source candidate");
        Self { _root: root, index, candidate }
    }

    fn capture(&self, limit: usize) -> (FileAnalysis, u64, Option<CaptureResult>) {
        let mut received = None;
        let (analysis, bytes) = analyze_open_file::<true, _>(
            self.index.types(),
            &self.candidate,
            REQUEST,
            AnalysisLimits::default(),
            SourceCapture { limit, cancelled: None, parse: <[u8]>::to_vec, staged: &mut received },
        );
        (analysis, bytes, received)
    }

    fn capture_from(
        &self,
        input: impl FnMut(&mut File, &mut [u8]) -> io::Result<usize>,
        cancelled: Option<&AtomicBool>,
    ) -> (FileAnalysis, u64, Option<CaptureResult>) {
        let mut received = None;
        let file = open_capture_file(&self.candidate.absolute_path).expect("open source");
        let mut file = ControlledRead { file, input };
        let (analysis, bytes) = analyze_file::<true, _>(
            self.index.types(),
            &self.candidate,
            REQUEST,
            AnalysisLimits::default(),
            &mut file,
            SourceCapture {
                limit: READ_CHUNK_BYTES,
                cancelled,
                parse: <[u8]>::to_vec,
                staged: &mut received,
            },
        );
        (analysis, bytes, received)
    }
}

type CaptureResult = Result<Vec<u8>, CaptureUnavailable>;

struct ControlledRead<Input> {
    file: File,
    input: Input,
}

impl<Input: FnMut(&mut File, &mut [u8]) -> io::Result<usize>> Read for ControlledRead<Input> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        (self.input)(&mut self.file, bytes)
    }
}

impl<Input: FnMut(&mut File, &mut [u8]) -> io::Result<usize>> AnalysisFile
    for ControlledRead<Input>
{
    fn observation<const VERIFY_REGULAR: bool>(&self) -> io::Result<(Fingerprint, bool)> {
        self.file.observation::<VERIFY_REGULAR>()
    }
}

#[test]
fn capture_preserves_original_bom_crlf_and_split_utf8() {
    let mut source = b"\xef\xbb\xbf#".to_vec();
    source.resize(READ_CHUNK_BYTES - 1, b' ');
    source.extend_from_slice("é\r\ndef run():\r\n    pass\r\n".as_bytes());
    let fixture = Fixture::new(&source);
    let (ordinary, ordinary_read) = read_candidate(
        fixture.index.types(),
        &fixture.candidate,
        REQUEST,
        AnalysisLimits::default(),
    );

    let (captured, capture_read, bytes) = fixture.capture(source.len());
    assert_eq!(captured, ordinary);
    assert_eq!(capture_read, ordinary_read);
    assert_eq!(bytes, Some(Ok(source.clone())));

    let (capped, cap_read, bytes) = fixture.capture(source.len() - 1);
    assert_eq!(capped, ordinary, "the capture limit leaves the metrics pass complete");
    assert_eq!(cap_read, ordinary_read);
    assert_eq!(bytes, Some(Err(CaptureUnavailable::ByteLimit)));
}

#[test]
fn capture_refuses_an_initial_descriptor_mismatch() {
    let fixture = Fixture::new(b"def first(): pass\n");
    fs::write(&fixture.candidate.absolute_path, b"def replacement(): pass\n")
        .expect("replace indexed content");
    let (analysis, read, source) = fixture.capture(1024);
    assert_eq!(analysis.lines.coverage(), CoverageReason::ChangedDuringRead);
    assert_eq!(read, 0);
    assert!(source.is_none());
}

#[test]
fn a_refused_read_clears_the_previous_payload_in_the_same_slot() {
    let fixture = Fixture::new(b"def f(): pass\n");
    let mut staged = None;
    for coverage in [CoverageReason::Analyzed, CoverageReason::IoError] {
        let (analysis, _) = analyze_open_file::<true, _>(
            fixture.index.types(),
            &fixture.candidate,
            REQUEST,
            AnalysisLimits::default(),
            SourceCapture {
                limit: 1024,
                cancelled: None,
                parse: <[u8]>::to_vec,
                staged: &mut staged,
            },
        );
        assert_eq!(analysis.lines.coverage(), coverage);
        if coverage == CoverageReason::Analyzed {
            assert_eq!(
                staged.as_ref().and_then(|payload| payload.as_deref().ok()),
                Some(&b"def f(): pass\n"[..])
            );
            fs::remove_file(&fixture.candidate.absolute_path).expect("remove indexed source");
        } else {
            assert!(staged.is_none());
        }
    }
}

#[test]
fn direct_analyze_file_clears_stale_payload_on_early_refusal() {
    struct FailingObservation;

    impl Read for FailingObservation {
        fn read(&mut self, _buf: &mut [u8]) -> io::Result<usize> {
            panic!("observation failure must refuse before reading")
        }
    }

    impl AnalysisFile for FailingObservation {
        fn observation<const VERIFY_REGULAR: bool>(&self) -> io::Result<(Fingerprint, bool)> {
            Err(io::Error::other("fstat failed"))
        }
    }

    let fixture = Fixture::new(b"def f(): pass\n");

    let mut staged = Some(Ok(b"stale payload".to_vec()));
    let mut failing = FailingObservation;
    let (analysis, bytes) = analyze_file::<true, _>(
        fixture.index.types(),
        &fixture.candidate,
        REQUEST,
        AnalysisLimits::default(),
        &mut failing,
        SourceCapture { limit: 1024, cancelled: None, parse: <[u8]>::to_vec, staged: &mut staged },
    );
    assert_eq!(analysis.lines.coverage(), CoverageReason::IoError);
    assert_eq!(bytes, 0);
    assert!(staged.is_none(), "direct analyze_file must clear stale staged payload on I/O refusal");

    fs::write(&fixture.candidate.absolute_path, b"def replacement(): pass\n")
        .expect("mutate indexed file");
    let mut reopened = open_capture_file(&fixture.candidate.absolute_path).expect("open mutated");
    let mut staged = Some(Ok(b"stale payload".to_vec()));
    let (analysis, bytes) = analyze_file::<true, _>(
        fixture.index.types(),
        &fixture.candidate,
        REQUEST,
        AnalysisLimits::default(),
        &mut reopened,
        SourceCapture { limit: 1024, cancelled: None, parse: <[u8]>::to_vec, staged: &mut staged },
    );
    assert_eq!(analysis.lines.coverage(), CoverageReason::ChangedDuringRead);
    assert_eq!(bytes, 0);
    assert!(
        staged.is_none(),
        "direct analyze_file must clear stale staged payload on initial fingerprint mismatch"
    );
}

#[test]
fn capture_refuses_a_descriptor_changed_while_reading() {
    let fixture = Fixture::new(b"def first(): pass\n");
    let (analysis, read, source) = fixture.capture_from(
        |file, buf| {
            let count = file.read(buf)?;
            if count == 0 {
                File::options()
                    .append(true)
                    .open(&fixture.candidate.absolute_path)?
                    .write_all(b"# edited\n")?;
            }
            Ok(count)
        },
        None,
    );
    assert_eq!(analysis.lines.coverage(), CoverageReason::ChangedDuringRead);
    assert_eq!(read, fixture.candidate.attrs.size);
    assert!(source.is_none());
}

#[test]
fn capture_requires_eof_at_the_verified_length() {
    let source_bytes = b"def f(): pass\n";
    let fixture = Fixture::new(source_bytes);
    let mut first = true;
    let (short, read, source) = fixture.capture_from(
        |file, buf| {
            if std::mem::take(&mut first) { file.read(&mut buf[..1]) } else { Ok(0) }
        },
        None,
    );
    assert_eq!(short.lines.coverage(), CoverageReason::ChangedDuringRead);
    assert_eq!(read, 1);
    assert!(source.is_none());

    let mut calls = 0;
    let (long, read, source) = fixture.capture_from(
        |_, buf| {
            calls += 1;
            match calls {
                1 => {
                    assert_eq!(buf.len(), source_bytes.len() + 1);
                    buf[..source_bytes.len()].copy_from_slice(source_bytes);
                    Ok(source_bytes.len())
                }
                2 => {
                    assert_eq!(buf.len(), 1);
                    buf[0] = b'\n';
                    Ok(1)
                }
                _ => panic!("capturing a growing source must stop after the first excess byte"),
            }
        },
        None,
    );
    assert_eq!(long.lines.coverage(), CoverageReason::ChangedDuringRead);
    assert_eq!(read, fixture.candidate.attrs.size + 1);
    assert!(source.is_none());
}

#[test]
fn capture_never_delivers_bytes_from_failed_reads_or_nontext() {
    let fixture = Fixture::new(b"def f(): pass\n");
    let (analysis, read, source) = fixture.capture_from(
        |file, buf| {
            let count = file.read(buf)?;
            if count == 0 { Err(io::Error::other("interrupted source read")) } else { Ok(count) }
        },
        None,
    );
    assert_eq!(analysis.lines.coverage(), CoverageReason::IoError);
    assert_eq!(read, fixture.candidate.attrs.size);
    assert!(source.is_none());

    for (bytes, reason) in [
        (&b"\xff\xfe0\x00"[..], CoverageReason::UnsupportedEncoding),
        (&b"# \xff text"[..], CoverageReason::InvalidUtf8),
        (&b"def f():\x00 pass"[..], CoverageReason::Binary),
    ] {
        let (analysis, _, source) = Fixture::new(bytes).capture(1024);
        assert_eq!(analysis.lines.coverage(), reason);
        assert!(source.is_none());
    }
}

#[test]
fn cancellation_before_parser_handoff_keeps_only_the_metrics_outcome() {
    let fixture = Fixture::new(b"def f(): pass\n");
    let cancelled = AtomicBool::new(false);
    let (analysis, read, source) = fixture.capture_from(
        |file, buf| {
            let count = file.read(buf)?;
            if count == 0 {
                cancelled.store(true, Ordering::Release);
            }
            Ok(count)
        },
        Some(&cancelled),
    );
    assert_eq!(analysis.lines.coverage(), CoverageReason::Analyzed);
    assert_eq!(read, fixture.candidate.attrs.size);
    assert!(source.is_none());
}

#[test]
fn cancellation_during_parsing_discards_the_payload() {
    let fixture = Fixture::new(b"def f(): pass\n");
    let cancelled = AtomicBool::new(false);
    let mut staged = None;
    let (analysis, _) = analyze_open_file::<true, _>(
        fixture.index.types(),
        &fixture.candidate,
        REQUEST,
        AnalysisLimits::default(),
        SourceCapture {
            limit: 1024,
            cancelled: Some(&cancelled),
            parse: |source: &[u8]| {
                assert_eq!(source, b"def f(): pass\n");
                cancelled.store(true, Ordering::Release);
                source.to_vec()
            },
            staged: &mut staged,
        },
    );
    assert!(cancelled.load(Ordering::Acquire));
    assert_eq!(analysis.lines.coverage(), CoverageReason::Analyzed);
    assert!(staged.is_none());
}

#[cfg(unix)]
#[test]
fn a_file_replaced_by_a_symlink_never_reaches_the_capture_reader() {
    let fixture = Fixture::new(b"def f(): pass\n");
    let path = &fixture.candidate.absolute_path;
    let other = path.with_file_name("original.py");
    fs::rename(path, &other).expect("move original file");
    std::os::unix::fs::symlink(&other, path).expect("replace indexed file with a symlink");
    let (analysis, read, source) = fixture.capture(1024);
    assert_eq!(analysis.lines.coverage(), CoverageReason::IoError);
    assert_eq!(read, 0);
    assert!(source.is_none());
}

#[test]
fn an_index_revision_after_capture_still_refuses_the_observation() {
    let mut fixture = Fixture::new(b"def f(): pass\n");
    let (analysis, _, source) = fixture.capture(1024);
    assert!(matches!(source, Some(Ok(_))));
    let provenance = ContentProvenance::for_request(REQUEST, fixture.index.types().fingerprint());
    let observation = AnalysisObservation {
        candidate: fixture.candidate.clone(),
        profile: REQUEST.profile,
        provenance,
        analysis,
    };
    fixture
        .index
        .apply(&Observation::new(vec![Op::Remove { path: fixture.candidate.relative_path }]))
        .expect("commit entry removal");
    assert_eq!(fixture.index.apply_analysis(observation), AnalysisApplyOutcome::Stale);
}
