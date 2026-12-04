//! Qualify record-boundary output against an actual retained index.
//!
//! This metadata-only candidate uses a detached snapshot as an explicit copying
//! baseline. Production capture ownership and content graph admission remain separate.

use std::io::{self, Write};
use std::path::Path;
use std::sync::{Arc, mpsc};
use std::time::Duration;

use serde_json::Value;

use super::{emit_bool_field, emit_str_field, emit_u64_field, hex_bytes};
use crate::emit::{Event, IoFmt, JsonSink, Scalar, Shape, Sink};
use crate::{Attrs, EntryId, EntryKind, Index, IndexHandle, Observation, Op, ScanConfig};

#[derive(Default, Debug)]
struct WalkStats {
    visited: u64,
}

fn record(out: &mut dyn Write, emit: impl FnOnce(&mut JsonSink<IoFmt<'_>>)) -> io::Result<()> {
    let mut sink = JsonSink::line_to(out);
    emit(&mut sink);
    sink.finish().finish()?;
    out.write_all(b"\n")
}

fn write_graph(index: &Index, out: &mut dyn Write, stats: &mut WalkStats) -> io::Result<()> {
    record(out, |sink| {
        sink.event(Event::BeginMap(Shape::Inline));
        emit_str_field(sink, "record", "header");
        emit_str_field(sink, "schema", "fdu.graph/1");
        sink.event(Event::Key("inventory"));
        sink.event(Event::BeginMap(Shape::Inline));
        sink.event(Event::Key("roots"));
        sink.event(Event::BeginSeq(Shape::Inline));
        sink.event(Event::BeginMap(Shape::Inline));
        emit_str_field(sink, "key", "r0");
        emit_str_field(sink, "label", "fixture");
        sink.event(Event::EndMap);
        sink.event(Event::EndSeq);
        emit_str_field(sink, "revision", "sink-proof");
        sink.event(Event::Key("scope"));
        sink.event(Event::BeginMap(Shape::Inline));
        sink.event(Event::EndMap);
        sink.event(Event::Key("producers"));
        sink.event(Event::BeginSeq(Shape::Inline));
        sink.event(Event::EndSeq);
        sink.event(Event::EndMap);
        sink.event(Event::EndMap);
    })?;
    write_node(index, EntryId::ROOT, out, stats)?;
    record(out, |sink| {
        sink.event(Event::BeginMap(Shape::Inline));
        emit_str_field(sink, "record", "summary");
        sink.event(Event::Key("summary"));
        sink.event(Event::BeginMap(Shape::Inline));
        emit_bool_field(sink, "complete", true);
        emit_u64_field(sink, "nodes", stats.visited);
        emit_u64_field(sink, "edges", 0);
        sink.event(Event::Key("coverage"));
        sink.event(Event::BeginMap(Shape::Inline));
        for name in [
            "unread_files",
            "unsupported_files",
            "truncated_files",
            "capped_files",
            "unreliable_files",
        ] {
            emit_u64_field(sink, name, 0);
        }
        sink.event(Event::EndMap);
        sink.event(Event::EndMap);
        sink.event(Event::EndMap);
    })?;
    out.flush()
}

fn key(path: &Path, kind: EntryKind) -> String {
    let tag = if kind == EntryKind::Dir { "d" } else { "f" };
    format!("{tag}:r0:u:{}", hex_bytes(path.to_str().expect("ASCII fixture path").bytes()))
}

fn write_node(
    index: &Index,
    id: EntryId,
    out: &mut dyn Write,
    stats: &mut WalkStats,
) -> io::Result<()> {
    let path = index.path_of(id).expect("retained path");
    let kind = index.kind(&path).expect("retained kind");
    assert!(matches!(kind, EntryKind::File | EntryKind::Dir));
    let node_key = key(&path, kind);
    let parent = path.parent().map(|parent| key(parent, EntryKind::Dir));
    stats.visited += 1;
    record(out, |sink| {
        sink.event(Event::BeginMap(Shape::Inline));
        emit_str_field(sink, "record", "node");
        sink.event(Event::Key("node"));
        sink.event(Event::BeginMap(Shape::Inline));
        emit_str_field(sink, "key", &node_key);
        emit_str_field(sink, "kind", if kind == EntryKind::Dir { "dir" } else { "file" });
        emit_str_field(sink, "root", "r0");
        emit_str_field(sink, "path", path.to_str().expect("ASCII fixture path"));
        sink.event(Event::Key("parent"));
        sink.event(Event::Scalar(parent.as_deref().map_or(Scalar::Null, Scalar::Str)));
        sink.event(Event::EndMap);
        sink.event(Event::EndMap);
    })?;
    for (_, child) in index.children_of(id).expect("retained children") {
        write_node(index, child, out, stats)?;
    }
    Ok(())
}

fn fixture() -> (tempfile::TempDir, IndexHandle) {
    let root = tempfile::tempdir().expect("fixture root");
    std::fs::create_dir(root.path().join("nested")).expect("fixture directory");
    std::fs::write(root.path().join("a.rs"), b"fn a() {}\n").expect("fixture source");
    std::fs::write(root.path().join("nested/b.py"), b"pass\n").expect("fixture source");
    let (index, scan) = crate::scan::scan_into_index(root.path(), &ScanConfig::default())
        .expect("scan actual fixture");
    assert!(scan.is_complete(), "fixture inventory is complete");
    assert_eq!(index.total().files, 2);
    (root, IndexHandle::new(index))
}

fn records(bytes: &[u8]) -> Vec<Value> {
    std::str::from_utf8(bytes)
        .expect("UTF-8 stream")
        .lines()
        .map(|line| serde_json::from_str(line).expect("complete JSON record"))
        .collect()
}

fn assert_complete(bytes: &[u8], nodes: u64) {
    let rows = records(bytes);
    assert_eq!(rows[0]["record"], "header");
    assert_eq!(rows[0]["schema"], "fdu.graph/1");
    assert_eq!(rows.len(), usize::try_from(nodes).expect("node count") + 2);
    assert!(rows[1..rows.len() - 1].iter().all(|row| row["record"] == "node"));
    let summary = rows.last().expect("terminal record");
    assert_eq!(summary["record"], "summary");
    assert_eq!(summary["summary"]["nodes"], nodes);
    assert_eq!(summary["summary"]["edges"], 0);
    assert_eq!(summary["summary"]["complete"], true);
}

struct GatedSink {
    bytes: Vec<u8>,
    reached: Option<mpsc::Sender<()>>,
    release: mpsc::Receiver<()>,
}

impl Write for GatedSink {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.bytes.extend_from_slice(bytes);
        if bytes == b"\n"
            && let Some(reached) = self.reached.take()
        {
            reached.send(()).map_err(io::Error::other)?;
            self.release.recv().map_err(io::Error::other)?;
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn a_stalled_stream_allows_a_commit_and_retains_its_original_inventory() {
    let (_root, handle) = fixture();
    // snapshot() clones under the owner's read boundary, then releases the guard.
    let captured = Arc::new(handle.snapshot().expect("detached copying baseline"));
    let (reached_tx, reached_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let writer = std::thread::spawn(move || {
        let mut out =
            GatedSink { bytes: Vec::new(), reached: Some(reached_tx), release: release_rx };
        let mut stats = WalkStats::default();
        let result = write_graph(&captured, &mut out, &mut stats);
        (result, out.bytes, stats)
    });
    let reached = reached_rx.recv_timeout(Duration::from_secs(10));
    let (commit_tx, commit_rx) = mpsc::channel();
    let owner = handle.clone();
    let committer = std::thread::spawn(move || {
        let result = owner.apply(&Observation::new(vec![Op::Upsert {
            path: "later.ts".into(),
            kind: EntryKind::File,
            attrs: Attrs { size: 7, allocated: 7, ..Attrs::default() },
        }]));
        let _ = commit_tx.send(result);
    });
    let committed_while_blocked = commit_rx.recv_timeout(Duration::from_secs(10));
    // Release and join before any assertion, including the timeout assertions.
    let released = release_tx.send(());
    let written = writer.join();
    let joined = committer.join();
    reached.expect("writer reached the header boundary");
    released.expect("release blocked writer");
    joined.expect("commit thread");
    committed_while_blocked.expect("commit completed while output was blocked").expect("commit");
    let (result, bytes, stats) = written.expect("writer thread");
    result.expect("stream completed");
    assert_eq!(stats.visited, 4);
    assert_complete(&bytes, 4);
    assert!(records(&bytes).iter().all(|row| row["node"]["path"] != "later.ts"));
    assert_eq!(handle.kind(Path::new("later.ts")).expect("live kind"), Some(EntryKind::File));
    assert_eq!(handle.snapshot().expect("new live snapshot").total().files, 3);
}

struct ScriptedSink {
    bytes: Vec<u8>,
    fail_after: Option<usize>,
    fail_flush: bool,
    short_writes: bool,
    interrupt_next: bool,
    flushes: usize,
}

impl ScriptedSink {
    fn new(fail_after: Option<usize>) -> Self {
        Self {
            bytes: Vec::new(),
            fail_after,
            fail_flush: false,
            short_writes: false,
            interrupt_next: false,
            flushes: 0,
        }
    }
}

impl Write for ScriptedSink {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.interrupt_next {
            self.interrupt_next = false;
            return Err(io::Error::new(io::ErrorKind::Interrupted, "retry this write"));
        }
        let remaining = self.fail_after.map_or(usize::MAX, |limit| limit - self.bytes.len());
        if remaining == 0 {
            return Err(io::Error::new(io::ErrorKind::BrokenPipe, "scripted write failure"));
        }
        let accepted =
            bytes.len().min(remaining).min(if self.short_writes { 2 } else { usize::MAX });
        self.bytes.extend_from_slice(&bytes[..accepted]);
        self.interrupt_next = self.short_writes;
        Ok(accepted)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.flushes += 1;
        if self.fail_flush { Err(io::Error::other("scripted flush failure")) } else { Ok(()) }
    }
}

#[test]
fn early_failure_stops_before_another_node_or_terminal_summary() {
    let (_root, handle) = fixture();
    let index = handle.snapshot().expect("snapshot");
    let mut complete = Vec::new();
    write_graph(&index, &mut complete, &mut WalkStats::default()).expect("baseline");
    let header_end = complete.iter().position(|byte| *byte == b'\n').expect("header") + 1;
    let mut sink = ScriptedSink::new(Some(header_end + 2));
    let mut stats = WalkStats::default();
    let error = write_graph(&index, &mut sink, &mut stats).expect_err("early write failure");
    assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
    assert_eq!(stats.visited, 1, "no subsequent node was traversed");
    assert_eq!(sink.flushes, 0);
    assert!(!String::from_utf8_lossy(&sink.bytes).contains("summary"));
}

#[test]
fn a_final_write_failure_can_leave_a_parseable_summary_and_still_fail() {
    let (_root, handle) = fixture();
    let index = handle.snapshot().expect("snapshot");
    let mut complete = Vec::new();
    write_graph(&index, &mut complete, &mut WalkStats::default()).expect("baseline");
    let mut sink = ScriptedSink::new(Some(complete.len() - 1));
    let error = write_graph(&index, &mut sink, &mut WalkStats::default())
        .expect_err("terminal newline write failed");
    assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
    assert_complete(&sink.bytes, 4);
    assert_eq!(sink.flushes, 0);
}

#[test]
fn flush_failure_reports_failure_after_a_complete_stream() {
    let (_root, handle) = fixture();
    let mut sink = ScriptedSink::new(None);
    sink.fail_flush = true;
    let error =
        write_graph(&handle.snapshot().expect("snapshot"), &mut sink, &mut WalkStats::default())
            .expect_err("flush failed");
    assert_eq!(error.kind(), io::ErrorKind::Other);
    assert_eq!(sink.flushes, 1);
    assert_complete(&sink.bytes, 4);
}

#[test]
fn short_writes_and_interruptions_preserve_every_record() {
    let (_root, handle) = fixture();
    let index = handle.snapshot().expect("snapshot");
    let mut expected = Vec::new();
    write_graph(&index, &mut expected, &mut WalkStats::default()).expect("baseline");
    let mut sink = ScriptedSink::new(None);
    sink.short_writes = true;
    sink.interrupt_next = true;
    write_graph(&index, &mut sink, &mut WalkStats::default()).expect("retry and finish");
    assert_eq!(sink.bytes, expected);
    assert_eq!(sink.flushes, 1);
    assert_complete(&sink.bytes, 4);
}

#[cfg(unix)]
const EXPECTED_METADATA_GRAPH: &str = r#"{"record":"header","schema":"fdu.graph/1","inventory":{"roots":[{"key":"r0","label":"fixture"}],"revision":"sink-proof","scope":{},"producers":[]}}
{"record":"node","node":{"key":"d:r0:u:","kind":"dir","root":"r0","path":"","parent":null}}
{"record":"node","node":{"key":"f:r0:u:612e7273","kind":"file","root":"r0","path":"a.rs","parent":"d:r0:u:"}}
{"record":"node","node":{"key":"d:r0:u:6e6573746564","kind":"dir","root":"r0","path":"nested","parent":"d:r0:u:"}}
{"record":"node","node":{"key":"f:r0:u:6e65737465642f622e7079","kind":"file","root":"r0","path":"nested/b.py","parent":"d:r0:u:6e6573746564"}}
{"record":"summary","summary":{"complete":true,"nodes":4,"edges":0,"coverage":{"unread_files":0,"unsupported_files":0,"truncated_files":0,"capped_files":0,"unreliable_files":0}}}
"#;

#[cfg(unix)]
#[test]
fn completed_metadata_stream_matches_the_pinned_graph_fixture() {
    let (_root, handle) = fixture();
    let mut output = Vec::new();
    write_graph(&handle.snapshot().expect("snapshot"), &mut output, &mut WalkStats::default())
        .expect("complete fixture");
    assert_eq!(records(&output), records(EXPECTED_METADATA_GRAPH.as_bytes()));
}
