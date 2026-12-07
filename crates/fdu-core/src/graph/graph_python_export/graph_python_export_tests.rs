use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde_json::{Value, json};

use super::*;
use crate::CachePolicy;
use crate::content::{AnalysisSet, AnalyzerId, AnalyzerVersion, OptionsFingerprint};
use crate::graph::PythonSource;
use crate::query::{
    Basis, Bound, Delivery, Query, Request, Roots, RootsRequest, Scope, Selection, ViewSpec,
};

const PRODUCER: PythonProducer = PythonProducer::new(
    AnalyzerId("fixture-python-declarations"),
    AnalyzerVersion(1),
    OptionsFingerprint(7),
);
const LIMITS: PythonAdmissionLimits = PythonAdmissionLimits::new(4096, 16, 32_768, 8, 64);
const SOURCE: &[u8] = b"def f(): pass\n";
const NESTED: &[u8] = b"\xef\xbb\xbfclass C:\r\n    def __init__(self): pass\r\n    async def m(self):\r\n        def inner(): pass\r\n        return inner\r\ndef top(): pass\r\n";

fn declaration() -> PythonDeclaration {
    PythonDeclaration::new(PythonDeclarationKind::Function, None, 0, 13, 4, 5, 8)
}

fn nested() -> Vec<PythonDeclaration> {
    use PythonDeclarationKind::{AsyncFunction, Class, Function};
    vec![
        PythonDeclaration::new(Class, None, 3, 114, 9, 10, 11),
        PythonDeclaration::new(Function, Some(3), 17, 41, 21, 29, 36),
        PythonDeclaration::new(AsyncFunction, Some(3), 47, 114, 57, 58, 65),
        PythonDeclaration::new(Function, Some(47), 75, 92, 79, 84, 87),
        PythonDeclaration::new(Function, None, 116, 131, 120, 123, 126),
    ]
}

struct Provider {
    reply: Result<Vec<PythonDeclaration>, PythonProviderRefusal>,
    calls: Vec<PathBuf>,
}

impl Provider {
    fn new(rows: Vec<PythonDeclaration>) -> Self {
        Self { reply: Ok(rows), calls: Vec::new() }
    }
}

impl PythonSourceProvider for Provider {
    fn identity(&self) -> PythonProducer {
        PRODUCER
    }

    fn declarations(
        &mut self,
        source: PythonSource<'_>,
        _limits: PythonAdmissionLimits,
    ) -> Result<Vec<PythonDeclaration>, PythonProviderRefusal> {
        self.calls.push(source.path.to_path_buf());
        self.reply.clone()
    }
}

fn capture(paths: &[PathBuf], scope: Scope) -> PreparedCapture {
    let roots = Roots::resolve(paths).expect("fixture roots");
    let request = RootsRequest::new(
        roots,
        Request::new(
            Basis::new(paths[0].clone(), scope, AnalysisSet::NONE),
            Query {
                views: vec![ViewSpec::Files],
                selection: Selection { limit: Some(Bound::Limit(1)), ..Selection::default() },
                ..Query::default()
            },
            UNIX_EPOCH,
        ),
    );
    let mut capture =
        crate::prepare_capture(&request, &Delivery::new(CachePolicy::Off, None)).expect("capture");
    capture.take_pending_save().join().expect("no saves");
    capture
}

#[test]
fn path_writers_share_the_capture_and_refuse_to_overwrite_an_input() {
    let dir = tempfile::tempdir().expect("workspace");
    let input = dir.path().join("source.py");
    fs::write(&input, SOURCE).expect("fixture source");
    let capture = one_root(dir.path());
    let mut provider = Provider::new(vec![declaration()]);

    let collision = capture
        .create_python_graph_file(&mut provider, LIMITS, GraphEncoding::Document, &input)
        .expect_err("output must preserve the source");
    assert_eq!(collision.kind(), io::ErrorKind::AlreadyExists);
    assert_eq!(provider.calls, [] as [PathBuf; 0]);
    assert_eq!(fs::read(&input).expect("input preserved"), SOURCE);

    let sub = dir.path().join("subdir");
    fs::create_dir(&sub).expect("fixture subdir");
    #[cfg_attr(not(any(unix, windows)), allow(unused_mut))]
    let mut directory_syntax = vec![
        dir.path().join("nonexistent").join("."),
        dir.path().join("nonexistent").join(".."),
        PathBuf::from(format!("{}/nonexistent/", dir.path().display())),
        PathBuf::from(format!("{}/subdir/", dir.path().display())),
    ];
    #[cfg(unix)]
    {
        let dangling = dir.path().join("dangling_link");
        std::os::unix::fs::symlink(dir.path().join("missing"), &dangling).expect("dangling link");
        directory_syntax.push(PathBuf::from(format!("{}/", dangling.display())));
    }
    #[cfg(windows)]
    {
        directory_syntax.push(PathBuf::from(format!("{}\\nonexistent\\.", dir.path().display())));
        directory_syntax.push(PathBuf::from(format!("{}\\nonexistent\\", dir.path().display())));
        directory_syntax.push(PathBuf::from(format!("{}\\subdir\\", dir.path().display())));
    }
    for invalid in &directory_syntax {
        let error = capture
            .create_python_graph_file(&mut provider, LIMITS, GraphEncoding::Document, invalid)
            .expect_err("directory-syntax destination must be refused before provider calls");
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput, "path: {invalid:?}");
    }
    assert_eq!(provider.calls, [] as [PathBuf; 0]);
    assert!(
        fs::symlink_metadata(dir.path().join("nonexistent")).is_err(),
        "nonexistent/. must not create a file"
    );
    fs::remove_dir(&sub).expect("cleanup fixture subdir");
    #[cfg(unix)]
    fs::remove_file(dir.path().join("dangling_link")).expect("cleanup dangling link");

    let metadata = dir.path().join("metadata.json");
    capture
        .create_metadata_graph_file(GraphEncoding::Document, &metadata)
        .expect("metadata publication");
    let metadata: Value = serde_json::from_slice(&fs::read(metadata).expect("metadata bytes"))
        .expect("metadata JSON");
    let target = dir.path().join("graph.jsonl");
    let result = capture
        .create_python_graph_file(&mut provider, LIMITS, GraphEncoding::JsonLines, &target)
        .expect("Python graph publication");
    assert_eq!(result.prepared, 1);
    assert_eq!(provider.calls, [PathBuf::from("source.py")]);
    let bytes = fs::read_to_string(target).expect("graph bytes");
    let records: Vec<Value> = bytes
        .lines()
        .map(|line| serde_json::from_str(line).expect("framed graph record"))
        .collect();
    assert_eq!(records[0]["inventory"]["snapshot"], metadata["inventory"]["snapshot"]);
    assert_eq!(records.last().expect("summary")["summary"]["complete"], true);
    assert_eq!(fs::read_dir(dir.path()).expect("list directory").count(), 3);
}

#[test]
fn writer_status_matches_terminal_coverage() {
    let dir = tempfile::tempdir().expect("workspace");
    fs::write(dir.path().join("source.py"), SOURCE).expect("fixture source");
    let capture = one_root(dir.path());
    let mut provider = Provider::new(vec![declaration()]);
    let mut output = Vec::new();
    let metadata_status = capture
        .write_metadata_graph_with_status(GraphEncoding::Document, &mut output)
        .expect("metadata graph");
    assert!(metadata_status.is_complete());
    let metadata: Value = serde_json::from_slice(&output).expect("metadata JSON");
    assert_eq!(metadata["summary"]["complete"], metadata_status.is_complete());

    for (limits, complete) in
        [(LIMITS, true), (PythonAdmissionLimits { source_bytes: 0, ..LIMITS }, false)]
    {
        output.clear();
        let (status, report) = capture
            .write_python_graph_with_status(
                &mut provider,
                limits,
                GraphEncoding::Document,
                &mut output,
            )
            .expect("Python graph");
        let document: Value = serde_json::from_slice(&output).expect("graph JSON");
        assert!(status.inventory_complete && status.controls_complete);
        assert_eq!(status.units_complete, complete);
        assert_eq!(status.is_complete(), complete);
        assert_eq!(document["summary"]["complete"], status.is_complete());
        assert_eq!(document["summary"]["coverage"]["units"][0]["refused"], report.refused);
    }
}

fn one_root(path: &Path) -> PreparedCapture {
    capture(&[path.to_path_buf()], Scope::default())
}

fn write(
    capture: &PreparedCapture,
    provider: &mut Provider,
    limits: PythonAdmissionLimits,
    encoding: GraphEncoding,
) -> (Vec<u8>, PythonPreparationReport) {
    let mut bytes = Vec::new();
    let (_, report) = write_capture(capture, provider, limits, encoding, &mut bytes, UNIX_EPOCH)
        .expect("write Python graph");
    (bytes, report)
}

fn equivalent(
    capture: &PreparedCapture,
    provider: &mut Provider,
    limits: PythonAdmissionLimits,
) -> Value {
    let (bytes, _) = write(capture, provider, limits, GraphEncoding::Document);
    let document: Value = serde_json::from_slice(&bytes).expect("document");
    let (bytes, _) = write(capture, provider, limits, GraphEncoding::JsonLines);
    let records: Vec<Value> = std::str::from_utf8(&bytes)
        .expect("UTF-8")
        .lines()
        .map(|line| serde_json::from_str(line).expect("record"))
        .collect();
    assert_eq!(records[0]["record"], "header");
    assert_eq!(records.last().expect("summary")["record"], "summary");
    assert_eq!(
        document,
        json!({
            "schema": records[0]["schema"],
            "inventory": records[0]["inventory"],
            "nodes": records.iter().filter(|row| row["record"] == "node").map(|row| &row["node"]).collect::<Vec<_>>(),
            "edges": [],
            "summary": records.last().expect("summary")["summary"],
        })
    );
    document
}

#[test]
#[ignore = "requires FDU_PYTHON_GRAPH_QA pointing to a fresh output directory"]
fn emit_prepared_python_graph_qa() {
    let destination =
        PathBuf::from(std::env::var_os("FDU_PYTHON_GRAPH_QA").expect("set FDU_PYTHON_GRAPH_QA"));
    fs::create_dir(&destination).expect("fresh graph output directory");
    fs::write(destination.join("source.py"), NESTED).expect("original qualification bytes");
    let temp = tempfile::tempdir().expect("fixture");
    for (name, limits) in [
        ("complete", LIMITS),
        ("capped", PythonAdmissionLimits { source_bytes: 1, ..LIMITS }),
        ("unread", LIMITS),
    ] {
        let root = temp.path().join(name);
        fs::create_dir(&root).expect("fixture root");
        let source = root.join("source.py");
        fs::write(&source, NESTED).expect("fixture Python source");
        fs::write(root.join("notes.txt"), b"notes\n").expect("inapplicable source");
        let capture = one_root(&root);
        if name == "unread" {
            fs::remove_file(source).expect("remove source after capturing inventory");
        }
        let output = destination.join(name);
        fs::create_dir(&output).expect("graph phase directory");
        let mut metadata =
            fs::File::create(output.join("metadata.json")).expect("metadata-only graph output");
        capture
            .write_metadata_graph(GraphEncoding::Document, &mut metadata)
            .expect("metadata-only output from the same capture");
        for (filename, encoding) in
            [("graph.json", GraphEncoding::Document), ("graph.jsonl", GraphEncoding::JsonLines)]
        {
            let mut target = fs::File::create(output.join(filename)).expect("Python graph output");
            let mut provider = Provider::new(nested());
            capture
                .write_python_graph(&mut provider, limits, encoding, &mut target)
                .expect("public Python graph output");
        }
    }
}

#[test]
fn admitted_original_byte_declarations_keep_lexical_parents_and_shared_entity_kinds() {
    let temp = tempfile::tempdir().expect("fixture");
    fs::create_dir(temp.path().join("pkg")).expect("directory");
    let source_path = Path::new("pkg").join("source.py");
    fs::write(temp.path().join(&source_path), NESTED).expect("Python source");
    fs::write(temp.path().join("notes.txt"), SOURCE).expect("inapplicable source");
    let capture = one_root(temp.path());
    let mut provider = Provider::new(nested());
    let document = equivalent(&capture, &mut provider, LIMITS);
    let header = &document["inventory"];
    assert_eq!(header["snapshot"], capture.snapshot().to_string());
    assert_eq!(header["revision"], header["snapshot"]);
    assert_eq!(header["scope"]["analyze"], json!([UNIT]));
    assert_eq!(header["scope"]["offsets"], "original-source-bytes");
    assert_eq!(header["scope"]["links"], json!([]));
    assert_eq!(header["producers"][0]["options_fingerprint"], 7);
    assert_eq!(header["scope"]["admission_limits"]["source_bytes"], LIMITS.source_bytes);
    let nodes = document["nodes"].as_array().expect("nodes");
    let file =
        nodes.iter().find(|row| row["path"].as_str() == source_path.to_str()).expect("file node");
    assert_eq!(
        file["coverage"],
        json!([{"producer": PRODUCER.analyzer.0, "unit": UNIT, "outcome": "complete"}])
    );
    let key = file["key"].as_str().expect("file key");
    let entities: Vec<_> = nodes.iter().filter(|row| row["kind"] == "entity").collect();
    assert_eq!(entities.len(), 5);
    for (entity, witness) in entities.iter().zip(nested()) {
        assert_eq!(entity["file"], key);
        assert_eq!(entity["key"], entity_key(key, witness.start));
        assert_eq!(
            entity["parent"],
            witness.owner.map_or_else(|| key.to_owned(), |owner| entity_key(key, owner))
        );
        assert_eq!(entity["start"], witness.start);
        assert_eq!(entity["end"], witness.end);
        assert_eq!(entity["name_start"], witness.name_start);
        assert_eq!(entity["name_end"], witness.name_end);
        assert_eq!(entity["header_end"], witness.header_end);
        assert_eq!(
            entity["name"],
            std::str::from_utf8(&NESTED[witness.name_start as usize..witness.name_end as usize])
                .expect("name")
        );
    }
    assert_eq!(
        entities.iter().map(|row| row["entity_kind"].as_str().expect("kind")).collect::<Vec<_>>(),
        ["class", "constructor", "method", "function", "function"]
    );
    assert_eq!(
        entities.iter().map(|row| row["async"].as_bool().expect("async")).collect::<Vec<_>>(),
        [false, false, true, false, false]
    );
    assert_eq!(document["summary"]["complete"], true);
    assert_eq!(document["summary"]["nodes"], nodes.len());
    assert_eq!(document["summary"]["coverage"]["units"][0]["prepared"], 1);
    assert_eq!(document["summary"]["coverage"]["units"][0]["inapplicable"], 1);
    assert_eq!(document["summary"]["coverage"]["links"], json!([]));
    assert_eq!(provider.calls, [source_path.clone(), source_path]);
    let mut public = Vec::new();
    let report = capture
        .write_python_graph(&mut provider, LIMITS, GraphEncoding::Document, &mut public)
        .expect("public writer");
    assert_eq!(report.declarations, 5);
    assert_eq!(
        serde_json::from_slice::<Value>(&public).expect("public JSON")["nodes"],
        document["nodes"]
    );
}

#[test]
fn python_graph_file_keys_match_metadata_across_reordered_roots_and_do_not_mutate_capture() {
    let temp = tempfile::tempdir().expect("fixture");
    let paths: Vec<_> = (0..16).map(|root| temp.path().join(format!("root-{root:02}"))).collect();
    for path in &paths {
        fs::create_dir(path).expect("root");
        fs::write(path.join("same.py"), SOURCE).expect("source");
    }
    let forward = capture(&paths, Scope::default());
    let reverse_paths: Vec<_> = paths.iter().rev().cloned().collect();
    let reverse = capture(&reverse_paths, Scope::default());
    let limits = PythonAdmissionLimits { retained_files: paths.len(), ..LIMITS };
    let mut file_keys = Vec::new();
    for capture in [&forward, &reverse] {
        let mut before = Vec::new();
        capture.write_metadata_graph(GraphEncoding::Document, &mut before).expect("metadata");
        let metadata: Value = serde_json::from_slice(&before).expect("metadata JSON");
        let document = equivalent(capture, &mut Provider::new(vec![declaration()]), limits);
        assert_eq!(document["summary"]["complete"], true);
        assert_eq!(document["summary"]["coverage"]["units"][0]["prepared"], paths.len());
        let keys: BTreeSet<_> = document["nodes"]
            .as_array()
            .expect("nodes")
            .iter()
            .filter(|row| row["kind"] == "file")
            .map(|row| row["key"].as_str().expect("key").to_owned())
            .collect();
        assert_eq!(keys.len(), paths.len());
        for node in metadata["nodes"].as_array().expect("metadata nodes") {
            let actual = document["nodes"]
                .as_array()
                .expect("nodes")
                .iter()
                .find(|row| row["key"] == node["key"])
                .expect("same retained path");
            assert_eq!(actual["attrs"], node["attrs"]);
            assert_eq!(actual["parent"], node["parent"]);
        }
        let mut after = Vec::new();
        capture
            .write_metadata_graph(GraphEncoding::Document, &mut after)
            .expect("metadata after Python");
        let after: Value = serde_json::from_slice(&after).expect("metadata JSON");
        assert_eq!(after["nodes"], metadata["nodes"]);
        assert_eq!(after["summary"], metadata["summary"]);
        assert_eq!(after["inventory"]["producers"], json!([]));
        assert_eq!(after["inventory"]["scope"]["analyze"], json!([]));
        file_keys.push(keys);
    }
    assert_eq!(file_keys[0], file_keys[1]);
}

#[test]
fn refused_files_emit_no_entities_and_preserve_typed_reason_and_partial_counts() {
    let temp = tempfile::tempdir().expect("fixture");
    fs::write(temp.path().join("source.py"), SOURCE).expect("source");
    let capture = one_root(temp.path());
    let mut invalid = declaration();
    invalid.end = 100;
    for (reply, limits, outcome, stage, reason, counter, calls) in [
        (
            Err(PythonProviderRefusal::Unsupported),
            LIMITS,
            "unsupported",
            "provider",
            "unsupported",
            "unsupported_files",
            2,
        ),
        (
            Err(PythonProviderRefusal::UnsupportedEncoding),
            LIMITS,
            "unsupported",
            "source",
            "unsupported_encoding",
            "unsupported_files",
            2,
        ),
        (
            Err(PythonProviderRefusal::DeclarationLimit),
            LIMITS,
            "capped",
            "admission",
            "declarations",
            "capped_files",
            2,
        ),
        (
            Err(PythonProviderRefusal::Failed),
            LIMITS,
            "unreliable",
            "provider",
            "failed",
            "unreliable_files",
            2,
        ),
        (
            Ok(vec![invalid]),
            LIMITS,
            "unreliable",
            "admission",
            "invalid_declaration",
            "unreliable_files",
            2,
        ),
        (
            Ok(vec![declaration()]),
            PythonAdmissionLimits { declarations: 0, ..LIMITS },
            "capped",
            "admission",
            "declarations",
            "capped_files",
            2,
        ),
        (
            Ok(vec![declaration()]),
            PythonAdmissionLimits { source_bytes: 1, ..LIMITS },
            "capped",
            "admission",
            "source_bytes",
            "capped_files",
            0,
        ),
        (
            Ok(vec![declaration()]),
            PythonAdmissionLimits { retained_files: 0, ..LIMITS },
            "capped",
            "admission",
            "retained_files",
            "capped_files",
            0,
        ),
    ] {
        let mut provider = Provider { reply, calls: Vec::new() };
        let document = equivalent(&capture, &mut provider, limits);
        let file = document["nodes"]
            .as_array()
            .expect("nodes")
            .iter()
            .find(|row| row["kind"] == "file")
            .expect("file");
        assert_eq!(
            file["coverage"][0],
            json!({"producer": PRODUCER.analyzer.0, "unit": UNIT, "outcome": outcome, "stage": stage, "reason": reason})
        );
        let nodes = document["nodes"].as_array().expect("nodes");
        assert_eq!(nodes.len(), 2);
        assert!(nodes.iter().all(|row| row["kind"] != "entity"));
        assert_eq!(document["summary"]["coverage"][counter], 1);
        assert_eq!(document["summary"]["coverage"]["units"][0]["refused"], 1);
        assert_eq!(document["summary"]["coverage"]["units"][0]["declarations"], 0);
        assert_eq!(document["summary"]["complete"], false);
        assert_eq!(provider.calls.len(), calls);
    }
    fs::remove_file(temp.path().join("source.py")).expect("remove captured source");
    let mut provider = Provider::new(vec![declaration()]);
    let document = equivalent(&capture, &mut provider, LIMITS);
    assert_eq!(document["summary"]["coverage"]["unread_files"], 1);
    assert_eq!(document["summary"]["complete"], false);
    assert_eq!(provider.calls, Vec::<PathBuf>::new());
}

#[test]
fn cumulative_admission_stops_source_reads_and_inapplicable_sources_need_no_provider() {
    let temp = tempfile::tempdir().expect("fixture");
    for name in ["a.py", "b.py", "c.py", "notes.txt"] {
        fs::write(temp.path().join(name), SOURCE).expect("source");
    }
    let capture = one_root(temp.path());
    let mut provider = Provider::new(vec![declaration()]);
    let document =
        equivalent(&capture, &mut provider, PythonAdmissionLimits { retained_files: 1, ..LIMITS });
    assert_eq!(provider.calls, [Path::new("a.py"), Path::new("a.py")]);
    assert_eq!(document["summary"]["coverage"]["capped_files"], 2);
    assert_eq!(document["summary"]["coverage"]["units"][0]["inapplicable"], 1);
    assert_eq!(document["summary"]["coverage"]["units"][0]["declarations"], 1);
    assert_eq!(document["summary"]["complete"], false);
    let temp = tempfile::tempdir().expect("inapplicable fixture");
    fs::write(temp.path().join("notes.txt"), SOURCE).expect("source");
    let document = equivalent(&one_root(temp.path()), &mut provider, LIMITS);
    assert_eq!(document["summary"]["complete"], true);
    assert_eq!(document["summary"]["coverage"]["units"][0]["prepared"], 0);
    assert_eq!(document["summary"]["coverage"]["units"][0]["inapplicable"], 1);
    assert_eq!(provider.calls.len(), 2);
}

#[test]
fn refused_controls_remain_partial_even_when_no_python_file_was_read() {
    let temp = tempfile::tempdir().expect("fixture");
    fs::write(temp.path().join(".gitignore"), b"ignored/\n").expect("control");
    fs::write(temp.path().join("source.py"), SOURCE).expect("source");
    let mut scope = Scope::default();
    scope.control_limits.budget = Some(0);
    let capture = capture(&[temp.path().to_path_buf()], scope);
    let document = equivalent(&capture, &mut Provider::new(vec![declaration()]), LIMITS);
    assert_eq!(document["summary"]["coverage"]["controls_complete"], false);
    assert_eq!(document["summary"]["complete"], false);
}

struct FailingSink {
    bytes: Vec<u8>,
    limit: usize,
    failed: bool,
    writes_after_failure: usize,
    fail_flush: bool,
}

impl Write for FailingSink {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if self.failed {
            self.writes_after_failure += 1;
        }
        let remaining = self.limit.saturating_sub(self.bytes.len());
        if remaining == 0 {
            self.failed = true;
            return Err(io::Error::new(io::ErrorKind::BrokenPipe, "writer failed"));
        }
        let accepted = remaining.min(bytes.len());
        self.bytes.extend_from_slice(&bytes[..accepted]);
        Ok(accepted)
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.fail_flush { Err(io::Error::other("flush failed")) } else { Ok(()) }
    }
}

#[test]
fn sink_failure_stops_before_the_next_provider_and_late_errors_are_returned() {
    let temp = tempfile::tempdir().expect("fixture");
    for name in ["a.py", "b.py"] {
        fs::write(temp.path().join(name), SOURCE).expect("source");
    }
    let capture = one_root(temp.path());
    for encoding in [GraphEncoding::Document, GraphEncoding::JsonLines] {
        let (baseline, _) =
            write(&capture, &mut Provider::new(vec![declaration()]), LIMITS, encoding);
        let first_entity = baseline
            .windows(b"\"name\": \"f\"".len())
            .position(|bytes| bytes == b"\"name\": \"f\"")
            .expect("entity name");
        for (limit, calls, fail_flush) in [
            (0, 0, false),
            (first_entity, 1, false),
            (baseline.len() - 1, 2, false),
            (usize::MAX, 2, true),
        ] {
            let mut sink = FailingSink {
                bytes: Vec::new(),
                limit,
                failed: false,
                writes_after_failure: 0,
                fail_flush,
            };
            let mut provider = Provider::new(vec![declaration()]);
            let error =
                write_capture(&capture, &mut provider, LIMITS, encoding, &mut sink, UNIX_EPOCH)
                    .expect_err("output failure");
            assert_eq!(
                error.kind(),
                if fail_flush { io::ErrorKind::Other } else { io::ErrorKind::BrokenPipe }
            );
            assert_eq!(provider.calls.len(), calls);
            assert_eq!(sink.writes_after_failure, 0);
            if calls < 2 {
                assert!(!String::from_utf8_lossy(&sink.bytes).contains("\"summary\""));
            }
            if fail_flush {
                assert_eq!(sink.bytes, baseline, "terminal summary cannot prove flush success");
            }
        }
    }
}

#[test]
fn producer_identity_is_fixed_before_header_output_and_changed_producers_supply_no_entities() {
    use std::cell::Cell;

    struct ChangingProvider {
        identities: Cell<u64>,
        calls: usize,
    }

    impl PythonSourceProvider for ChangingProvider {
        fn identity(&self) -> PythonProducer {
            let options = self.identities.get();
            self.identities.set(options + 1);
            PythonProducer { options: OptionsFingerprint(options), ..PRODUCER }
        }

        fn declarations(
            &mut self,
            _source: PythonSource<'_>,
            _limits: PythonAdmissionLimits,
        ) -> Result<Vec<PythonDeclaration>, PythonProviderRefusal> {
            self.calls += 1;
            Ok(vec![declaration()])
        }
    }

    let temp = tempfile::tempdir().expect("fixture");
    fs::write(temp.path().join("source.py"), SOURCE).expect("source");
    let capture = one_root(temp.path());
    let mut provider = ChangingProvider { identities: Cell::new(0), calls: 0 };
    let mut bytes = Vec::new();
    let report = capture
        .write_python_graph(&mut provider, LIMITS, GraphEncoding::Document, &mut bytes)
        .expect("typed identity refusal");
    let document: Value = serde_json::from_slice(&bytes).expect("JSON");
    assert_eq!(report.producer.options, OptionsFingerprint(0));
    assert_eq!(document["inventory"]["producers"][0]["options_fingerprint"], 0);
    let file = document["nodes"]
        .as_array()
        .expect("nodes")
        .iter()
        .find(|node| node["kind"] == "file")
        .expect("file");
    assert_eq!(file["coverage"][0]["reason"], "identity");
    assert_eq!(document["summary"]["coverage"]["unreliable_files"], 1);
    assert_eq!(document["summary"]["complete"], false);
    assert_eq!(provider.calls, 0);
}
