//! Exercise candidate graph joins against the real report reader and retained index.
#![cfg(any(unix, windows))]

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use serde_json::Value;

pub(crate) use super::graph_sink_probe::{
    AuthoredBaseLink, AuthoredBaseLinks, AuthoredBaseResolution, GraphEncoding,
    assert_document_matches_records,
};
use super::graph_sink_probe::{
    CapturedClassGraph, assert_complete_records, key_from_identity, path_key, records,
};
use super::{Format, hex_bytes, render};
use crate::content::content_python_declarations::PythonPreparation;
use crate::content::{AnalysisRequest, AnalysisSet, analyze_index};
use crate::query::{Bound, Query, Report, Roots, Section, Selection, ViewSpec, report_roots};
use crate::{Attrs, EntryId, EntryKind, Index, Observation, Op, ScanConfig};

// The allocation identifies one preparation within this test process. Both result
// envelopes keep it alive, including when the preparation has been dropped.
struct Captured<T> {
    identity: Arc<()>,
    value: T,
}

impl<T> Captured<T> {
    fn shares_capture<U>(&self, other: &Captured<U>) -> bool {
        Arc::ptr_eq(&self.identity, &other.identity)
    }
}

type FileFacts = BTreeMap<String, (usize, Option<u64>)>;

struct Capture {
    roots: Roots,
    indexes: Vec<Arc<Index>>,
    root_keys: Vec<String>,
    identity: Arc<()>,
}

impl Capture {
    fn new(indexes: Vec<Arc<Index>>) -> Self {
        let paths: Vec<_> = indexes.iter().map(|index| index.root_path()).collect();
        let roots = Roots::resolve(&paths).expect("validated roots");
        let mut order: Vec<_> = paths.iter().enumerate().collect();
        order.sort_by_cached_key(|(_, path)| native_root_bytes(path));
        let mut root_keys = vec![String::new(); indexes.len()];
        for (ordinal, (position, _)) in order.into_iter().enumerate() {
            root_keys[position] = format!("r{ordinal}");
        }
        Self { roots, indexes, root_keys, identity: Arc::new(()) }
    }

    fn report(&self, limit: Bound) -> Captured<Report> {
        let query = Query {
            views: vec![ViewSpec::Files],
            selection: Selection {
                kinds: vec![EntryKind::File],
                limit: Some(limit),
                ..Selection::default()
            },
            ..Query::default()
        };
        let request = crate::test_support::read_of(&self.indexes[0], query);
        let indexes: Vec<_> = self.indexes.iter().map(Arc::as_ref).collect();
        let report = report_roots(&indexes, &self.roots, &request, UNIX_EPOCH, None)
            .expect("report reads captured indexes");
        Captured { identity: Arc::clone(&self.identity), value: report }
    }

    fn graph_files(&self) -> Captured<FileFacts> {
        let mut facts = BTreeMap::new();
        for (position, index) in self.indexes.iter().enumerate() {
            let mut pending = vec![EntryId::ROOT];
            while let Some(id) = pending.pop() {
                let path = index.path_of(id).expect("retained entry");
                pending.extend(index.children_of(id).expect("live ID").map(|(_, child)| child));
                if index.kind(&path) != Some(EntryKind::File) {
                    continue;
                }
                let lines = index
                    .content()
                    .and_then(|content| content.file(&path))
                    .and_then(|file| file.lines.value())
                    .map(|metrics| metrics.physical_lines);
                let key = self.graph_file_key(position, &path);
                assert!(facts.insert(key, (position, lines)).is_none(), "duplicate graph key");
            }
        }
        Captured { identity: Arc::clone(&self.identity), value: facts }
    }

    fn graph_file_key(&self, position: usize, path: &Path) -> String {
        path_key(&self.root_keys[position], EntryKind::File, path)
    }

    fn report_keys(&self, report: &Report) -> BTreeMap<String, usize> {
        let json: Value =
            serde_json::from_str(&render(report, Format::Json, false).expect("report JSON"))
                .expect("parse report JSON");
        let rows = json["reports"][0]["files"].as_array().expect("file rows");
        let keys: BTreeMap<_, _> = rows
            .iter()
            .map(|row| {
                let position = if self.roots.is_several() {
                    usize::try_from(row["root"].as_u64().expect("root position"))
                        .expect("root position fits usize")
                } else {
                    0
                };
                let (encoding, hex) = if let Some(raw) = row.get("path_raw") {
                    (
                        raw["encoding"].as_str().expect("native path encoding"),
                        raw["hex"].as_str().expect("native path hex").to_owned(),
                    )
                } else {
                    ("utf8", hex_bytes(row["path"].as_str().expect("display path").bytes()))
                };
                (
                    key_from_identity(&self.root_keys[position], EntryKind::File, encoding, &hex),
                    position,
                )
            })
            .collect();
        assert_eq!(keys.len(), rows.len(), "duplicate report key");
        keys
    }
}

/// Pair retained Python ownership with real report rows from the same immutable index.
/// The pending keys prove the corpus exports every report file exactly once.
pub(crate) struct RetainedPythonReportJoin {
    capture: Capture,
    pending: BTreeMap<String, usize>,
}

// Hold the exact immutable index revision that qualified these source/target anchors.
// A later revision may reuse both anchors for different authored declarations.
pub(crate) struct CapturedAuthoredBaseLinks {
    index: Arc<Index>,
    links: AuthoredBaseLinks,
}

impl RetainedPythonReportJoin {
    pub(crate) fn new(index: Index) -> io::Result<Self> {
        Self::from_snapshot(Arc::new(index))
    }

    pub(crate) fn from_snapshot(index: Arc<Index>) -> io::Result<Self> {
        let capture = Capture::new(vec![index]);
        let report = capture.report(Bound::All);
        let graph = capture.graph_files();
        let pending = capture.report_keys(&report.value);
        if !report.shares_capture(&graph)
            || !graph.value.iter().map(|(key, (position, _))| (key, position)).eq(pending.iter())
        {
            return Err(io::Error::other("retained graph files differ from the captured report"));
        }
        Ok(Self { capture, pending })
    }

    pub(crate) fn index(&self) -> &Index {
        &self.capture.indexes[0]
    }

    pub(crate) fn verify_file_key(&self, path: &Path) -> io::Result<String> {
        let no_row = || io::Error::other(format!("no captured report row for {path:?}"));
        let index = self.index();
        let id = index.lookup(path).ok_or_else(no_row)?;
        // Use the index's spelling, including native separators, as the report does.
        let captured_path = index.path_of(id).ok_or_else(no_row)?;
        let key = self.capture.graph_file_key(0, &captured_path);
        if self.pending.get(&key) != Some(&0) {
            return Err(no_row());
        }
        Ok(key)
    }

    pub(crate) fn take_file_key(&mut self, path: &Path) -> io::Result<String> {
        let key = self.capture.graph_file_key(0, path);
        if self.pending.remove(&key) != Some(0) {
            return Err(io::Error::other(format!("no unused captured report row for {path:?}")));
        }
        Ok(key)
    }

    pub(crate) fn finish(self) -> io::Result<()> {
        if !self.pending.is_empty() {
            return Err(io::Error::other(format!(
                "{} captured report rows have no retained source record",
                self.pending.len()
            )));
        }
        Ok(())
    }

    pub(crate) fn write_class_graph(
        self,
        prepared: &PythonPreparation,
        output: &mut dyn io::Write,
    ) -> io::Result<()> {
        super::graph_sink_probe::write_retained_class_graph(
            &self.capture.indexes[0],
            prepared,
            self.pending,
            None,
            GraphEncoding::JsonLines,
            output,
        )
    }

    pub(crate) fn capture_authored_links(
        &self,
        links: AuthoredBaseLinks,
    ) -> CapturedAuthoredBaseLinks {
        CapturedAuthoredBaseLinks { index: Arc::clone(&self.capture.indexes[0]), links }
    }

    pub(crate) fn write_captured_class_graph(
        self,
        prepared: &PythonPreparation,
        paths: impl Iterator<Item = impl AsRef<Path>>,
        links: Option<CapturedAuthoredBaseLinks>,
        output: &mut dyn io::Write,
    ) -> io::Result<()> {
        self.write_captured_graph_as(prepared, paths, links, GraphEncoding::JsonLines, output)
    }

    pub(crate) fn write_captured_graph_as(
        self,
        prepared: &PythonPreparation,
        paths: impl Iterator<Item = impl AsRef<Path>>,
        links: Option<CapturedAuthoredBaseLinks>,
        encoding: GraphEncoding,
        output: &mut dyn io::Write,
    ) -> io::Result<()> {
        let links = match links {
            Some(links) if Arc::ptr_eq(&self.capture.indexes[0], &links.index) => links.links,
            Some(_) => {
                return Err(io::Error::other(
                    "authored graph links belong to a different retained capture",
                ));
            }
            None => AuthoredBaseLinks::new(),
        };
        let mut files = BTreeSet::new();
        for path in paths {
            if !files.insert(self.verify_file_key(path.as_ref())?) {
                return Err(io::Error::other("duplicate selected graph file"));
            }
        }
        super::graph_sink_probe::write_retained_class_graph(
            &self.capture.indexes[0],
            prepared,
            self.pending,
            Some(CapturedClassGraph { files, links }),
            encoding,
            output,
        )
    }
}

fn native_root_bytes(path: &Path) -> Vec<u8> {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt as _;
        path.as_os_str().as_bytes().to_owned()
    }
    #[cfg(windows)]
    {
        use std::os::windows::ffi::OsStrExt as _;
        path.as_os_str().encode_wide().flat_map(u16::to_le_bytes).collect()
    }
}

fn scan(path: &Path) -> Index {
    crate::scan::scan_into_index(path, &ScanConfig::default()).expect("fixture scan").0
}

#[test]
fn retained_python_join_refuses_duplicate_and_uncovered_report_rows() {
    let root = tempfile::tempdir().expect("fixture root");
    for path in ["one.py", "two.py"] {
        std::fs::write(root.path().join(path), "pass\n").expect("fixture source");
    }
    let mut join = RetainedPythonReportJoin::new(scan(root.path())).expect("report and graph join");
    assert_eq!(
        join.take_file_key(Path::new("one.py")).expect("existing row"),
        "f:r0:u:6f6e652e7079"
    );
    assert!(join.take_file_key(Path::new("one.py")).is_err());
    assert!(join.take_file_key(Path::new("missing.py")).is_err());
    assert!(join.finish().is_err(), "one report row still has no declaration file");

    let mut join = RetainedPythonReportJoin::new(scan(root.path())).expect("report and graph join");
    assert_eq!(
        join.take_file_key(Path::new("two.py")).expect("existing row"),
        "f:r0:u:74776f2e7079"
    );
    join.take_file_key(Path::new("one.py")).expect("existing row");
    join.finish().expect("both report rows are claimed");
}

#[test]
fn root_order_and_preview_change_positions_and_rows_without_rekeying_files() {
    let temp = tempfile::tempdir().expect("fixture directory");
    let roots = ["alpha", "beta"].map(|label| {
        let path = temp.path().join(label);
        std::fs::create_dir(&path).expect("fixture root");
        std::fs::write(path.join("same.py"), "pass\n").expect("fixture source");
        Arc::new(scan(&path))
    });
    let forward = Capture::new(roots.to_vec());
    let reverse = Capture::new(roots.into_iter().rev().collect());
    let forward_keys = forward.report_keys(&forward.report(Bound::All).value);
    let reverse_keys = reverse.report_keys(&reverse.report(Bound::All).value);
    assert_eq!(forward_keys.len(), 2);
    assert!(forward_keys.keys().eq(reverse_keys.keys()));
    for capture in [&forward, &reverse] {
        let all = capture.report(Bound::All);
        let preview = capture.report(Bound::Limit(1));
        let graph = capture.graph_files();
        assert!(graph.shares_capture(&all));
        assert!(graph.shares_capture(&preview));
        let positions: BTreeMap<_, _> =
            graph.value.into_iter().map(|(key, (position, _))| (key, position)).collect();
        assert_eq!(capture.report_keys(&all.value), positions);
        assert!(matches!(&preview.value.sections[0], Section::Files { total: 2, .. }));
        let shown = capture.report_keys(&preview.value);
        assert_eq!(shown.len(), 1);
        assert!(shown.iter().all(|(key, position)| positions.get(key) == Some(position)));
    }
    assert!(forward_keys.iter().all(|(key, position)| reverse_keys[key] == 1 - position));
    assert!(!Arc::ptr_eq(&forward.identity, &reverse.identity));
}

#[test]
fn hydration_at_the_same_metadata_clock_requires_a_new_capture() {
    let temp = tempfile::tempdir().expect("fixture directory");
    std::fs::write(temp.path().join("notes.txt"), "one\ntwo\n").expect("fixture source");
    let request = AnalysisRequest { profile: AnalysisSet::LINES_ONLY, workers: 1 };
    let mut index = scan(temp.path());
    index.prepare_content_analysis(request);
    let mut held = Arc::new(index);
    let before = Capture::new(vec![Arc::clone(&held)]);
    let before_clock = held.clock();
    let analysis = analyze_index(Arc::make_mut(&mut held), request);
    assert_eq!(analysis.candidates, 1);
    assert_eq!(held.clock(), before_clock);
    let after = Capture::new(vec![Arc::clone(&held)]);
    let independent = Capture::new(vec![held]);
    assert!(Arc::ptr_eq(&after.indexes[0], &independent.indexes[0]));
    let before_report = before.report(Bound::All);
    let after_report = after.report(Bound::All);
    assert_eq!(before_report.value.requested_analysis, after_report.value.requested_analysis);
    assert_eq!(before.report_keys(&before_report.value), after.report_keys(&after_report.value));
    let before_graph = before.graph_files();
    let after_graph = after.graph_files();
    let independent_graph = independent.graph_files();
    drop((before, after, independent));
    assert!(before_report.shares_capture(&before_graph));
    assert!(after_report.shares_capture(&after_graph));
    assert!(!before_report.shares_capture(&after_graph));
    assert!(!after_report.shares_capture(&independent_graph));
    assert_eq!(after_graph.value, independent_graph.value);
    assert_eq!(before_graph.value.into_values().collect::<Vec<_>>(), [(0, None)]);
    assert_eq!(after_graph.value.into_values().collect::<Vec<_>>(), [(0, Some(2))]);
    let (Section::Files { rows: earlier, .. }, Section::Files { rows: later, .. }) =
        (&before_report.value.sections[0], &after_report.value.sections[0])
    else {
        panic!("expected file rows in both reports");
    };
    assert_eq!(earlier[0].metrics().and_then(|row| row.all.metric("physical_lines")), None);
    let metrics = &later[0].metrics().expect("hydrated report measure").all;
    assert_eq!(metrics.metric("physical_lines"), Some(2));
}

#[test]
fn report_and_graph_wire_disambiguate_colliding_native_names() {
    use crate::content::content_python_declarations::{PythonAdmissionLimits, PythonProducer};
    use crate::content::{AnalyzerId, AnalyzerVersion, OptionsFingerprint};

    #[cfg(unix)]
    let (names, expected) = {
        use std::os::unix::ffi::OsStringExt as _;
        let names = [b"x\xfe".as_slice(), b"x\xff", b"x\\y"]
            .map(|bytes| std::ffi::OsString::from_vec(bytes.to_vec()));
        (names.to_vec(), vec!["f:r0:b:78fe", "f:r0:b:78ff", "f:r0:u:785c79"])
    };
    #[cfg(windows)]
    let (names, expected) = {
        use std::os::windows::ffi::OsStringExt as _;
        let names =
            [[0x78, 0xd800], [0x78, 0xd801]].map(|units| std::ffi::OsString::from_wide(&units));
        (names.to_vec(), vec!["f:r0:w:780000d8", "f:r0:w:780001d8"])
    };
    assert_eq!(names[0].to_string_lossy(), names[1].to_string_lossy());
    let mut directory_name = names[0].clone();
    directory_name.push(".dir");
    let directory = PathBuf::from(directory_name);
    let nested_file = directory.join("child.py");
    let attrs = Attrs { size: 1, allocated: 1, ..Attrs::default() };
    let ops = names
        .into_iter()
        .map(|name| Op::Upsert { path: PathBuf::from(name), kind: EntryKind::File, attrs })
        .chain([
            Op::Upsert { path: directory, kind: EntryKind::Dir, attrs: Attrs::default() },
            Op::Upsert { path: nested_file.clone(), kind: EntryKind::File, attrs },
        ])
        .collect();
    let temp = tempfile::tempdir().expect("fixture directory");
    let mut index = Index::new(temp.path().canonicalize().expect("canonical fixture"));
    index.apply_ok(&Observation::new(ops));
    index.set_initial_freshness(false);
    // Select only inventory nodes through the real retained report join. Preparing
    // the slot supplies graph scope identity but admits no language observations.
    index
        .prepare_content_analysis(AnalysisRequest { profile: AnalysisSet::LINES_ONLY, workers: 1 });
    let prepared = index.prepare_python_declarations(
        PythonProducer {
            analyzer: AnalyzerId("inventory-path-test"),
            version: AnalyzerVersion(1),
            options: OptionsFingerprint(0),
        },
        PythonAdmissionLimits {
            source_bytes: 1,
            declarations: 1,
            retained_bytes: 1,
            retained_files: 1,
            retained_declarations: 1,
        },
    );
    let snapshot = Arc::new(index);
    let capture = Capture::new(vec![Arc::clone(&snapshot)]);
    let report = capture.report(Bound::All);
    let join = capture.report_keys(&report.value);
    let nested_key = capture.graph_file_key(0, &nested_file);
    assert!(expected.iter().all(|key| join.contains_key(*key)));
    assert!(join.contains_key(&nested_key));
    assert_eq!(join.len(), expected.len() + 1);
    assert!(capture.graph_files().value.keys().eq(join.keys()));

    let mut bytes = Vec::new();
    RetainedPythonReportJoin::from_snapshot(Arc::clone(&snapshot))
        .expect("join retained report inventory")
        .write_captured_class_graph(&prepared, std::iter::empty::<&Path>(), None, &mut bytes)
        .expect("stream the joined inventory");
    let records = records(&bytes);
    assert_complete_records(&records, join.len() as u64 + 2);
    let mut document = Vec::new();
    RetainedPythonReportJoin::from_snapshot(snapshot)
        .expect("join the same retained report inventory")
        .write_captured_graph_as(
            &prepared,
            std::iter::empty::<&Path>(),
            None,
            GraphEncoding::Document,
            &mut document,
        )
        .expect("write the native paths as a standalone document");
    assert_document_matches_records(&document, &records);
    let nodes: BTreeMap<_, _> = records
        .iter()
        .filter(|row| row["record"] == "node")
        .map(|row| {
            let node = &row["node"];
            (node["key"].as_str().expect("node key"), node)
        })
        .collect();
    let files: BTreeMap<_, _> = nodes
        .iter()
        .filter_map(|(&key, &node)| (node["kind"] == "file").then_some((key, node)))
        .collect();
    assert!(files.keys().copied().eq(join.keys().map(String::as_str)));
    let report_json: Value =
        serde_json::from_str(&render(&report.value, Format::Json, false).expect("report JSON"))
            .expect("parsed report JSON");
    let report_files = report_json["reports"][0]["files"].as_array().expect("report files");
    for file in report_files {
        assert_eq!(
            files
                .values()
                .filter(|node| node["path"] == file["path"]
                    && node.get("path_raw") == file.get("path_raw"))
                .count(),
            1,
            "expected a unique wire node for the complete report path identity"
        );
    }

    #[cfg(unix)]
    let parent_key = "d:r0:b:78fe2e646972";
    #[cfg(windows)]
    let parent_key = "d:r0:w:780000d82e00640069007200";
    assert_eq!(nodes[nested_key.as_str()]["parent"], parent_key);
    assert_eq!(nodes[parent_key]["parent"], "d:r0:u:");
    assert!(nodes[parent_key]["path_raw"].is_object());
    assert_eq!(nodes["d:r0:u:"]["parent"], Value::Null);
    for key in expected {
        assert_eq!(nodes[key]["parent"], "d:r0:u:");
    }
}
