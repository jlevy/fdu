//! One content record set per analyzer unit, seen from the engine's entry points.
//!
//! Each test holds one guarantee the per-unit sidecar makes: a request reads no file that
//! a set it needs already describes, switching between units evicts nothing, a change to
//! one unit's identity misses that unit's set alone, and every answer is the one a cold
//! run gives, whatever history of requests left the sets behind.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::content::{AnalysisRequest, AnalysisSet, ContentRollUp, FileAnalysis};
use crate::{CachePolicy, Index, OpenFixture, OpenReport, open_fixture};

const LINES: AnalysisSet = AnalysisSet::LINES_ONLY;
const CODE: AnalysisSet = AnalysisSet::CODE_ONLY;
const WORDS: AnalysisSet = AnalysisSet::WORDS_ONLY;
const ALL: AnalysisSet = AnalysisSet::ALL;
const SETS: [AnalysisSet; 4] = [LINES, CODE, WORDS, ALL];

/// A tree holding every coverage outcome a unit can record: code each unit measures,
/// Markdown the words unit renders, plain text, a file detected from its shebang, binary
/// data, invalid UTF-8, an unsupported encoding, an empty file, and a type no analyzer
/// supports.
fn mixed_tree() -> tempfile::TempDir {
    let tree = tempfile::tempdir().expect("tree");
    let files: [(&str, &[u8]); 10] = [
        ("src/main.rs", b"fn main() {\n    // greet\n    println!(\"hi\");\n}\n"),
        ("src/lib.py", b"# doc\ndef f():\n    return 1\n\n"),
        ("docs/guide.md", b"# Title\n\nSome *visible* words.\n\n```\nhidden code\n```\n"),
        ("notes.txt", b"plain words here\n\nsecond paragraph\n"),
        ("data.bin", &[0, 1, 2, 3, 0, 255]),
        ("invalid.txt", b"valid prefix\xff"),
        ("wide.rs", &[0xff, 0xfe, b'f', 0, b'n', 0]),
        ("script", b"#!/usr/bin/env python3\nprint('x')\n"),
        ("src/empty.rs", b""),
        ("odd.xyz", b"some unknown text\n"),
    ];
    for (path, contents) in files {
        let path = tree.path().join(path);
        fs::create_dir_all(path.parent().expect("parent")).expect("dirs");
        fs::write(path, contents).expect("write");
    }
    tree
}

const FILES: u64 = 10;

fn fixture(snapshot: &Path, policy: CachePolicy, profile: AnalysisSet) -> OpenFixture {
    OpenFixture {
        cache_path: Some(snapshot.to_path_buf()),
        policy,
        analysis: AnalysisRequest { profile, ..AnalysisRequest::default() },
        ..OpenFixture::default()
    }
}

fn run(tree: &Path, snapshot: &Path, profile: AnalysisSet) -> (Index, OpenReport) {
    open_fixture(tree, &fixture(snapshot, CachePolicy::Auto, profile)).expect("analyzed open")
}

/// Files the run read: the candidates its analysis pass had to read.
fn read(report: &OpenReport) -> u64 {
    report.analysis.as_ref().map_or(0, |analysis| analysis.candidates)
}

/// Everything a content tier answers with: its identity, every record, and every roll-up.
type Answer = (
    Option<crate::ContentTierIdentity>,
    Vec<(PathBuf, FileAnalysis)>,
    BTreeMap<PathBuf, ContentRollUp>,
);

fn answer(index: &Index) -> Answer {
    let content = index.content().expect("a content tier");
    let records = content
        .records()
        .map(|(path, record)| (path.to_path_buf(), record.clone()))
        .collect::<Vec<_>>();
    let mut directories = vec![PathBuf::new()];
    for (path, _) in &records {
        let mut ancestor = path.parent();
        while let Some(directory) = ancestor {
            directories.push(directory.to_path_buf());
            ancestor = directory.parent();
        }
    }
    let rollups = directories
        .into_iter()
        .filter_map(|directory| {
            content.rollup(&directory).cloned().map(|rollup| (directory, rollup))
        })
        .collect();
    (content.identity().cloned(), records, rollups)
}

fn cold(tree: &Path, profile: AnalysisSet) -> Answer {
    let config = OpenFixture {
        policy: CachePolicy::Off,
        analysis: AnalysisRequest { profile, ..AnalysisRequest::default() },
        ..OpenFixture::default()
    };
    answer(&open_fixture(tree, &config).expect("cold open").0)
}

/// `code` after `words` after `code` reads nothing on its third run, and so on: each unit
/// is read once, and switching to another evicts nothing the first one stored.
#[test]
fn alternating_units_read_each_file_once_per_unit() {
    let tree = mixed_tree();
    let cache = tempfile::tempdir().expect("cache");
    let snapshot = cache.path().join("tree.metadata.bin");

    let (_, first) = run(tree.path(), &snapshot, CODE);
    assert_eq!(read(&first), FILES, "the first code run reads every file");
    let (_, second) = run(tree.path(), &snapshot, WORDS);
    assert_eq!(read(&second), FILES, "words has no set yet, so every file is read once");
    for (profile, label) in [(CODE, "code"), (WORDS, "words"), (CODE, "code"), (LINES, "lines")] {
        let (index, report) = run(tree.path(), &snapshot, profile);
        assert_eq!(read(&report), 0, "a {label} run after both units ran reads nothing");
        assert_eq!(report.content_cache.hits, FILES, "{label}: every file is served whole");
        assert_eq!(answer(&index), cold(tree.path(), profile), "{label} equals a cold run");
    }
}

/// Every unit a request names may come from a different run: `code` then `words` leave
/// the three sets `all` needs, and a cache-only `all` serves from them without reading.
#[test]
fn a_request_composes_its_units_from_the_runs_that_wrote_them() {
    let tree = mixed_tree();
    let cache = tempfile::tempdir().expect("cache");
    let snapshot = cache.path().join("tree.metadata.bin");
    run(tree.path(), &snapshot, CODE);
    run(tree.path(), &snapshot, WORDS);

    let (index, report) = run(tree.path(), &snapshot, ALL);
    assert_eq!(read(&report), 0, "all is composed from the code and words runs");
    assert_eq!(answer(&index), cold(tree.path(), ALL));

    let only = OpenFixture { stale_ok: true, ..fixture(&snapshot, CachePolicy::Auto, ALL) };
    let (served, report) = open_fixture(tree.path(), &only).expect("cache-only all");
    assert_eq!(report.path_taken, crate::OpenPath::CacheOnly);
    assert_eq!(report.content_cache.hits, FILES);
    assert_eq!(answer(&served), cold(tree.path(), ALL));
}

/// After a run of one unit, a request for several reads every file once more, for the
/// units no set holds, and afterwards none.
#[test]
fn a_wider_request_reads_once_for_the_units_it_lacks() {
    let tree = mixed_tree();
    let cache = tempfile::tempdir().expect("cache");
    let snapshot = cache.path().join("tree.metadata.bin");
    run(tree.path(), &snapshot, CODE);

    let (index, report) = run(tree.path(), &snapshot, ALL);
    assert_eq!(read(&report), FILES, "words has no set, so every file is read for it");
    assert_eq!(answer(&index), cold(tree.path(), ALL));
    for profile in SETS {
        let (index, report) = run(tree.path(), &snapshot, profile);
        assert_eq!(read(&report), 0, "{profile:?} reads nothing once every set exists");
        assert_eq!(answer(&index), cold(tree.path(), profile));
    }
}

/// The analyzer sets every history below draws from, each named once.
fn histories() -> Vec<Vec<AnalysisSet>> {
    let mut histories = vec![Vec::new()];
    for first in SETS {
        histories.push(vec![first]);
        for second in SETS {
            histories.push(vec![first, second]);
        }
    }
    histories.push(vec![CODE, WORDS, CODE]);
    histories.push(vec![WORDS, CODE, LINES]);
    histories.push(vec![ALL, LINES, WORDS]);
    histories
}

/// Cached against cold, for every combination of units and every history of up to two
/// earlier requests (and three longer ones): the answer after any history equals the cold
/// answer, on the verifying route and from the cache alone.
#[test]
fn every_unit_combination_after_every_history_answers_as_a_cold_run() {
    let tree = mixed_tree();
    let oracles = SETS.map(|profile| (profile, cold(tree.path(), profile)));
    for history in histories() {
        for (profile, oracle) in &oracles {
            let cache = tempfile::tempdir().expect("cache");
            let snapshot = cache.path().join("tree.metadata.bin");
            for earlier in &history {
                run(tree.path(), &snapshot, *earlier);
            }
            let (index, _) = run(tree.path(), &snapshot, *profile);
            assert_eq!(&answer(&index), oracle, "{profile:?} after {history:?}");

            let only =
                OpenFixture { stale_ok: true, ..fixture(&snapshot, CachePolicy::Auto, *profile) };
            let (served, report) = open_fixture(tree.path(), &only)
                .unwrap_or_else(|error| panic!("{profile:?} after {history:?} serves: {error}"));
            assert_eq!(report.content_cache.hits, FILES, "{profile:?} after {history:?}");
            assert_eq!(&answer(&served), oracle, "cache-only {profile:?} after {history:?}");
        }
    }
}

/// A file changed between two runs is read again for the units it is asked for, and the
/// sets of the units it is not asked for are never served for it again under its old
/// fingerprint.
#[test]
fn a_change_between_runs_of_different_units_answers_as_a_cold_run() {
    let tree = mixed_tree();
    let cache = tempfile::tempdir().expect("cache");
    let snapshot = cache.path().join("tree.metadata.bin");
    run(tree.path(), &snapshot, CODE);
    // A different length, so the fingerprint changes whatever the clock resolution.
    fs::write(tree.path().join("src/main.rs"), b"fn main() {}\n// one more line\n\n")
        .expect("change");
    let (_, report) = run(tree.path(), &snapshot, WORDS);
    assert_eq!(read(&report), FILES, "words has no set yet");

    // The words run rewrote the changed file's lines; its code is stale until a run that
    // asks for code reads it, once, and after that nothing is.
    for (profile, expected) in [(LINES, 0), (WORDS, 0), (CODE, 1), (ALL, 0), (CODE, 0)] {
        let (index, report) = run(tree.path(), &snapshot, profile);
        assert_eq!(read(&report), expected, "{profile:?}: only the changed file's code is stale");
        assert_eq!(answer(&index), cold(tree.path(), profile), "{profile:?}");
    }
}

/// Run `profile` twice and require that the first run reads one file and the second none,
/// each answering as a cold run.
fn reads_once_then_never(tree: &Path, snapshot: &Path, profile: AnalysisSet) {
    for (expected, label) in [(1, "the file is read once"), (0, "and then not again")] {
        let (index, report) = run(tree, snapshot, profile);
        assert_eq!(read(&report), expected, "{profile:?}: {label}");
        assert_eq!(answer(&index), cold(tree, profile), "{profile:?}: {label}");
    }
}

/// A file one run reads afresh is written back for its units even when every set the run
/// restored was current: a file added after a code run is read for code once and never
/// again.
#[test]
fn an_added_file_is_written_back_for_the_units_that_read_it() {
    let tree = mixed_tree();
    let cache = tempfile::tempdir().expect("cache");
    let snapshot = cache.path().join("tree.metadata.bin");
    run(tree.path(), &snapshot, CODE);
    fs::write(tree.path().join("src/added.rs"), b"fn added() {}\n").expect("add a file");
    reads_once_then_never(tree.path(), &snapshot, CODE);
}

/// A file the lines set holds and the code set lacks has its code read alone, joined to
/// its cached lines, and written back into a code set that held nothing stale, so it is
/// read for code once and never again.
#[test]
fn a_file_one_set_lacks_is_joined_and_written_back() {
    let tree = mixed_tree();
    let cache = tempfile::tempdir().expect("cache");
    let snapshot = cache.path().join("tree.metadata.bin");
    run(tree.path(), &snapshot, CODE);
    fs::write(tree.path().join("src/later.rs"), b"fn later() {}\n").expect("add a file");
    let (_, report) = run(tree.path(), &snapshot, LINES);
    assert_eq!(read(&report), 1, "a lines run reads the new file for lines alone");
    reads_once_then_never(tree.path(), &snapshot, CODE);
}
