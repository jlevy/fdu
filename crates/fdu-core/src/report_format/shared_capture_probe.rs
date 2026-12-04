//! Exercise candidate graph joins against the real report reader and retained index.
#![cfg(any(unix, windows))]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::UNIX_EPOCH;

use serde_json::Value;

use super::{Format, hex_bytes, raw_os_identity, render};
use crate::content::{AnalysisRequest, AnalysisSet, analyze_index};
use crate::query::{Bound, Query, Report, Roots, Section, Selection, ViewSpec, report_roots};
use crate::{Attrs, EntryId, EntryKind, Index, Observation, Op, ScanConfig};

// The allocation is an identity scoped to this test process. Keeping either result
// alive keeps its identity alive. Production will need a wire token and must measure
// the cost of retaining analyzer state across output; this proof defines neither.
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

    fn report(&self, limit: Bound) -> Report {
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
        report_roots(&indexes, &self.roots, &request, UNIX_EPOCH, None)
            .expect("report reads captured indexes")
    }

    fn graph_files(&self) -> BTreeMap<String, (usize, Option<u64>)> {
        let mut facts = BTreeMap::new();
        for (position, index) in self.indexes.iter().enumerate() {
            let mut pending = vec![EntryId::ROOT];
            while let Some(id) = pending.pop() {
                let path = index.path_of(id).expect("retained entry");
                pending.extend(index.children_of(id).expect("live ID").map(|(_, child)| child));
                if index.kind(&path) != Some(EntryKind::File) {
                    continue;
                }
                let (encoding, hex) = match raw_os_identity(path.as_os_str()) {
                    Some((encoding, bytes)) => (encoding, bytes),
                    None => ("utf8", hex_bytes(path.to_str().expect("UTF-8 path").bytes())),
                };
                let lines = index
                    .content()
                    .and_then(|content| content.file(&path))
                    .and_then(|file| file.lines.value())
                    .map(|metrics| metrics.physical_lines);
                let key = file_key(&self.root_keys[position], encoding, &hex);
                assert!(facts.insert(key, (position, lines)).is_none(), "duplicate graph key");
            }
        }
        facts
    }

    fn report_keys(&self, report: &Report) -> BTreeMap<String, usize> {
        let json: Value =
            serde_json::from_str(&render(report, Format::Json, false).expect("report JSON"))
                .expect("parse report JSON");
        json["reports"][0]["files"]
            .as_array()
            .expect("file rows")
            .iter()
            .map(|row| {
                let position = row["root"].as_u64().unwrap_or(0) as usize;
                let (encoding, hex) = if let Some(raw) = row.get("path_raw") {
                    (raw["encoding"].as_str().unwrap(), raw["hex"].as_str().unwrap().to_owned())
                } else {
                    ("utf8", hex_bytes(row["path"].as_str().unwrap().bytes()))
                };
                (file_key(&self.root_keys[position], encoding, &hex), position)
            })
            .collect()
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

fn file_key(root: &str, encoding: &str, hex: &str) -> String {
    let tag = match encoding {
        "utf8" => "u",
        "unix-bytes" => "b",
        "windows-wtf16le" => "w",
        _ => panic!("unexpected report path encoding {encoding}"),
    };
    format!("f:{root}:{tag}:{hex}")
}

fn scan(path: &Path) -> Index {
    crate::scan::scan_into_index(path, &ScanConfig::default()).expect("fixture scan").0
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
    let forward_keys = forward.report_keys(&forward.report(Bound::All));
    let reverse_keys = reverse.report_keys(&reverse.report(Bound::All));
    assert_eq!(forward_keys.len(), 2);
    assert!(forward_keys.keys().eq(reverse_keys.keys()));
    for capture in [&forward, &reverse] {
        let all = capture.report_keys(&capture.report(Bound::All));
        let graph: BTreeMap<_, _> =
            capture.graph_files().into_iter().map(|(key, (position, _))| (key, position)).collect();
        assert_eq!(all, graph);
        let preview = capture.report(Bound::Limit(1));
        assert!(matches!(&preview.sections[0], Section::Files { total: 2, .. }));
        let shown = capture.report_keys(&preview);
        assert_eq!(shown.len(), 1);
        assert!(shown.iter().all(|(key, position)| graph.get(key) == Some(position)));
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
    assert!(!Arc::ptr_eq(&before.identity, &after.identity));
    assert!(!Arc::ptr_eq(&after.identity, &independent.identity));
    assert!(Arc::ptr_eq(&after.indexes[0], &independent.indexes[0]));
    let before_report = before.report(Bound::All);
    let after_report = after.report(Bound::All);
    assert_eq!(before_report.requested_analysis, after_report.requested_analysis);
    assert_eq!(before.report_keys(&before_report), after.report_keys(&after_report));
    assert_eq!(before.graph_files().into_values().collect::<Vec<_>>(), [(0, None)]);
    assert_eq!(after.graph_files().into_values().collect::<Vec<_>>(), [(0, Some(2))]);
    assert_eq!(after.graph_files(), independent.graph_files());
    let Section::Files { rows, .. } = &after_report.sections[0] else {
        panic!("expected file rows");
    };
    let metrics = &rows[0].metrics().expect("hydrated report measure").all;
    assert_eq!(metrics.metric("physical_lines"), Some(2));
}

#[test]
fn report_raw_paths_disambiguate_colliding_native_names() {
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
    let temp = tempfile::tempdir().expect("fixture directory");
    let mut index = Index::new(temp.path().canonicalize().expect("canonical fixture"));
    index.apply_ok(&Observation::new(
        names
            .into_iter()
            .map(|name| Op::Upsert {
                path: PathBuf::from(name),
                kind: EntryKind::File,
                attrs: Attrs { size: 1, allocated: 1, ..Attrs::default() },
            })
            .collect(),
    ));
    index.set_initial_freshness(false);
    let capture = Capture::new(vec![Arc::new(index)]);
    let join = capture.report_keys(&capture.report(Bound::All));
    assert!(join.keys().map(String::as_str).eq(expected.iter().copied()));
    assert!(capture.graph_files().keys().eq(join.keys()));
}
