//! CLI contract tests for language-extensible `--extract=graph` and `--extract=metadata-graph`.

#[cfg(feature = "structure")]
use std::collections::BTreeSet;
use std::fs;
use std::process::Command;

use serde_json::Value;

fn fdu_bin() -> &'static str {
    env!("CARGO_BIN_EXE_fdu")
}

#[test]
fn extract_metadata_graph_streams_jsonl_and_json_without_reading_source() {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("notes.txt"), "hello\n").expect("write");

    let jsonl = Command::new(fdu_bin())
        .args(["--cache=off", "--extract=metadata-graph"])
        .arg(dir.path())
        .output()
        .expect("run jsonl");
    assert!(jsonl.status.success(), "stderr: {}", String::from_utf8_lossy(&jsonl.stderr));
    let lines: Vec<Value> = String::from_utf8_lossy(&jsonl.stdout)
        .lines()
        .map(|line| serde_json::from_str(line).expect("valid jsonl line"))
        .collect();
    assert!(lines.len() >= 3);
    assert_eq!(lines[0]["record"], "header");
    assert_eq!(lines[0]["schema"], "fdu.graph/1");
    assert_eq!(lines.last().expect("summary")["record"], "summary");
    assert_eq!(lines.last().expect("summary")["summary"]["complete"], Value::Bool(true));

    let json = Command::new(fdu_bin())
        .args(["--cache=off", "--extract=metadata-graph", "--format=json"])
        .arg(dir.path())
        .output()
        .expect("run json");
    assert!(json.status.success());
    let doc: Value = serde_json::from_slice(&json.stdout).expect("valid json document");
    assert_eq!(doc["schema"], "fdu.graph/1");
    assert_eq!(doc["inventory"]["producers"].as_array().map(Vec::len), Some(0));
    assert_eq!(doc["summary"]["complete"], Value::Bool(true));
}

#[cfg(feature = "structure")]
#[test]
fn extract_graph_polyglot_covers_python_js_jsx_ts_tsx_rust_lean_c_and_cpp() {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(
        dir.path().join("app.py"),
        "import os\nclass Greeter(Base):\n    def __init__(self): pass\n    async def run(self): pass\n",
    )
    .expect("write py");
    fs::write(
        dir.path().join("util.js"),
        "import { x } from './dep';\nexport class Box extends Base { open() {} }\nexport const helper = () => 1;\n",
    )
    .expect("write js");
    fs::write(dir.path().join("widget.jsx"), "export function Widget() { return <div />; }\n")
        .expect("write jsx");
    fs::write(
        dir.path().join("types.ts"),
        "import type { Id } from './id';\nexport interface Named extends Base { name: string; }\nexport enum Mode { Fast }\nexport type Alias = string;\n",
    )
    .expect("write ts");
    fs::write(dir.path().join("page.tsx"), "export const Page = () => <main />;\n")
        .expect("write tsx");
    fs::write(
        dir.path().join("lib.rs"),
        "use std::io::{self, Read};\npub struct Engine { pub count: usize }\nimpl Display for Engine { fn fmt(&self) {} }\npub fn start() {}\n",
    )
    .expect("write rs");
    fs::write(
        dir.path().join("Main.lean"),
        "import Init.Data.Nat\nnamespace Demo\nstructure Point extends Base where\n  x : Nat\ndef origin : Nat := 0\ntheorem origin_zero : origin = 0 := rfl\nend Demo\n",
    )
    .expect("write lean");
    fs::write(
        dir.path().join("core.c"),
        "#include <stdint.h>\ntypedef struct { int x; } Vec2;\nint vec_sum(Vec2 v) { return v.x; }\n",
    )
    .expect("write c");
    fs::write(
        dir.path().join("c_api.h"),
        "#ifdef __cplusplus\nextern \"C\" {\n#endif\nint c_api_init(void);\n#ifdef __cplusplus\n}\n#endif\n",
    )
    .expect("write c header");
    fs::write(
        dir.path().join("cpp_api.h"),
        "#include <string>\nnamespace engine {\nclass Service : public Base {\npublic:\n  void run() override;\n};\n}\n",
    )
    .expect("write cpp header");
    fs::write(
        dir.path().join("service.cpp"),
        "#include \"cpp_api.h\"\nnamespace engine {\nvoid Service::run() {}\n}\n",
    )
    .expect("write cpp");
    fs::write(dir.path().join("README.txt"), "plain text\n").expect("write txt");

    let output = Command::new(fdu_bin())
        .args(["--cache=off", "--extract=graph", "--format=json"])
        .arg(dir.path())
        .output()
        .expect("run polyglot graph");
    assert!(output.status.success(), "stderr: {}", String::from_utf8_lossy(&output.stderr));

    let doc: Value = serde_json::from_slice(&output.stdout).expect("valid json");
    assert_eq!(doc["schema"], "fdu.graph/1");
    assert_eq!(doc["summary"]["complete"], Value::Bool(true));
    assert_eq!(doc["summary"]["coverage"]["admitted_files"], Value::from(11));
    assert_eq!(doc["summary"]["coverage"]["inapplicable_files"], Value::from(1));

    let producers: BTreeSet<&str> = doc["inventory"]["producers"]
        .as_array()
        .expect("producers")
        .iter()
        .filter_map(|p| p["id"].as_str())
        .collect();
    assert_eq!(
        producers,
        BTreeSet::from(["fdu-c-cpp", "fdu-lean", "oxc-js-ts", "ruff-python", "syn-rust"])
    );

    // Unfiltered export advertises every compiled-in dialect in `inventory.scope.languages`.
    let scope_langs: BTreeSet<&str> = doc["inventory"]["scope"]["languages"]
        .as_array()
        .expect("scope.languages")
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(
        scope_langs,
        BTreeSet::from([
            "c",
            "cpp",
            "javascript",
            "jsx",
            "lean",
            "python",
            "rust",
            "tsx",
            "typescript",
        ])
    );

    let nodes = doc["nodes"].as_array().expect("nodes");
    let entity_langs: BTreeSet<&str> = nodes
        .iter()
        .filter(|n| n["kind"] != "dir" && n["kind"] != "file")
        .filter_map(|n| n["language"].as_str())
        .collect();
    assert_eq!(
        entity_langs,
        BTreeSet::from([
            "c",
            "cpp",
            "javascript",
            "jsx",
            "lean",
            "python",
            "rust",
            "tsx",
            "typescript",
        ])
    );

    let edges = doc["edges"].as_array().expect("edges");
    let edge_kinds: BTreeSet<&str> = edges.iter().filter_map(|e| e["kind"].as_str()).collect();
    assert!(edge_kinds.contains("imports"));
    assert!(edge_kinds.contains("inherits"));
    assert!(edge_kinds.contains("implements"));

    // Language filter restricts extraction cleanly to requested subset.
    let filtered = Command::new(fdu_bin())
        .args(["--cache=off", "--extract=graph", "--graph-lang=rust,lean", "--format=json"])
        .arg(dir.path())
        .output()
        .expect("run filtered graph");
    assert!(filtered.status.success());
    let fdoc: Value = serde_json::from_slice(&filtered.stdout).expect("filtered json");
    assert_eq!(fdoc["summary"]["coverage"]["admitted_files"], Value::from(2));
    assert_eq!(fdoc["summary"]["coverage"]["inapplicable_files"], Value::from(10));

    // `.h` disambiguation respects `--graph-lang=c` vs `--graph-lang=cpp` with exact file,
    // entity, parent, language, span-bounds, and edge tuples in both JSON and JSONL encodings.
    let extract_tuples = |nodes: &[Value], edges: &[Value]| {
        let mut file_by_key = std::collections::HashMap::new();
        for n in nodes {
            if n["kind"] == "file" {
                file_by_key.insert(
                    n["key"].as_str().expect("file key").to_owned(),
                    n["path"].as_str().expect("file path").to_owned(),
                );
            }
        }
        let mut path_by_source = file_by_key.clone();
        for n in nodes {
            if n["kind"] != "dir" && n["kind"] != "file" {
                let fk = n["file"].as_str().expect("entity file");
                if let Some(p) = file_by_key.get(fk) {
                    path_by_source
                        .insert(n["key"].as_str().expect("entity key").to_owned(), p.clone());
                }
            }
        }
        let mut ent: Vec<(String, String, String, String, bool)> = nodes
            .iter()
            .filter(|n| n["kind"] != "dir" && n["kind"] != "file")
            .map(|n| {
                let fk = n["file"].as_str().expect("entity file");
                let has_parent = n["parent"].as_str().is_some_and(|p| p != fk);
                let b0 = n["byte_span"][0].as_u64().expect("byte_span[0]");
                let b1 = n["byte_span"][1].as_u64().expect("byte_span[1]");
                let n0 = n["name_span"][0].as_u64().expect("name_span[0]");
                let n1 = n["name_span"][1].as_u64().expect("name_span[1]");
                let l0 = n["line_span"][0].as_u64().expect("line_span[0]");
                let l1 = n["line_span"][1].as_u64().expect("line_span[1]");
                assert!(b0 <= n0 && n0 < n1 && n1 <= b1, "invalid byte/name spans on {n}");
                assert!(1 <= l0 && l0 <= l1, "invalid line_span on {n}");
                (
                    file_by_key.get(fk).cloned().unwrap_or_default(),
                    n["kind"].as_str().expect("entity kind").to_owned(),
                    n["name"].as_str().expect("entity name").to_owned(),
                    n["language"].as_str().expect("entity language").to_owned(),
                    has_parent,
                )
            })
            .collect();
        ent.sort();
        let mut ed: Vec<(String, String, String, String)> = edges
            .iter()
            .map(|e| {
                let src = e["source"].as_str().expect("edge source");
                (
                    path_by_source.get(src).cloned().unwrap_or_default(),
                    e["kind"].as_str().expect("edge kind").to_owned(),
                    e["target"].as_str().expect("edge target").to_owned(),
                    e["language"].as_str().expect("edge language").to_owned(),
                )
            })
            .collect();
        ed.sort();
        (ent, ed)
    };

    let c_only = Command::new(fdu_bin())
        .args(["--cache=off", "--extract=graph", "--graph-lang=c", "--format=json"])
        .arg(dir.path())
        .output()
        .expect("run c-only graph");
    assert!(c_only.status.success());
    let cdoc: Value = serde_json::from_slice(&c_only.stdout).expect("c-only json");
    assert_eq!(cdoc["summary"]["coverage"]["admitted_files"], Value::from(2));
    assert_eq!(cdoc["summary"]["coverage"]["inapplicable_files"], Value::from(10));
    let (c_ents, c_edges) = extract_tuples(
        cdoc["nodes"].as_array().expect("c nodes"),
        cdoc["edges"].as_array().expect("c edges"),
    );
    assert_eq!(
        c_ents,
        vec![
            ("c_api.h".into(), "function".into(), "c_api_init".into(), "c".into(), false),
            ("core.c".into(), "field".into(), "x".into(), "c".into(), true),
            ("core.c".into(), "function".into(), "vec_sum".into(), "c".into(), false),
            ("core.c".into(), "struct".into(), "Vec2".into(), "c".into(), false),
        ]
    );
    assert_eq!(c_edges, vec![("core.c".into(), "imports".into(), "<stdint.h>".into(), "c".into())]);

    let cpp_only = Command::new(fdu_bin())
        .args(["--cache=off", "--extract=graph", "--graph-lang=cpp", "--format=json"])
        .arg(dir.path())
        .output()
        .expect("run cpp-only graph");
    assert!(cpp_only.status.success());
    let cppdoc: Value = serde_json::from_slice(&cpp_only.stdout).expect("cpp-only json");
    assert_eq!(cppdoc["summary"]["coverage"]["admitted_files"], Value::from(2));
    assert_eq!(cppdoc["summary"]["coverage"]["inapplicable_files"], Value::from(10));
    let (cpp_ents, cpp_edges) = extract_tuples(
        cppdoc["nodes"].as_array().expect("cpp nodes"),
        cppdoc["edges"].as_array().expect("cpp edges"),
    );
    assert_eq!(
        cpp_ents,
        vec![
            ("cpp_api.h".into(), "class".into(), "Service".into(), "cpp".into(), true),
            ("cpp_api.h".into(), "method".into(), "run".into(), "cpp".into(), true),
            ("cpp_api.h".into(), "namespace".into(), "engine".into(), "cpp".into(), false),
            ("service.cpp".into(), "method".into(), "Service::run".into(), "cpp".into(), true),
            ("service.cpp".into(), "namespace".into(), "engine".into(), "cpp".into(), false),
        ]
    );
    assert_eq!(
        cpp_edges,
        vec![
            ("cpp_api.h".into(), "imports".into(), "<string>".into(), "cpp".into()),
            ("cpp_api.h".into(), "inherits".into(), "Base".into(), "cpp".into()),
            ("service.cpp".into(), "imports".into(), "cpp_api.h".into(), "cpp".into()),
        ]
    );

    // JSONL encoding matches the exact C-only and C++-only tuples.
    for (lang_flag, expected) in [("c", (c_ents, c_edges)), ("cpp", (cpp_ents, cpp_edges))] {
        let jsonl = Command::new(fdu_bin())
            .args([
                "--cache=off",
                "--extract=graph",
                &format!("--graph-lang={lang_flag}"),
                "--format=jsonl",
            ])
            .arg(dir.path())
            .output()
            .expect("run jsonl");
        assert!(jsonl.status.success());
        let mut j_nodes = Vec::new();
        let mut j_edges = Vec::new();
        for line in String::from_utf8_lossy(&jsonl.stdout).lines() {
            let rec: Value = serde_json::from_str(line).expect("jsonl line");
            match rec["record"].as_str() {
                Some("node") => j_nodes.push(rec["node"].clone()),
                Some("edge") => j_edges.push(rec["edge"].clone()),
                _ => {}
            }
        }
        assert_eq!(extract_tuples(&j_nodes, &j_edges), expected);
    }
}

#[cfg(feature = "structure")]
#[test]
fn extract_graph_fails_closed_on_truncated_c_and_cpp_eof() {
    for (filename, content) in [
        ("broken_struct.h", "typedef struct { int x;"),
        ("broken_fn.c", "int f(void) {"),
        ("broken_str.cpp", "const char *s = \"unterminated"),
    ] {
        let dir = tempfile::tempdir().expect("tempdir");
        fs::write(dir.path().join(filename), content).expect("write malformed file");

        let out = Command::new(fdu_bin())
            .args(["--cache=off", "--extract=graph", "--format=json"])
            .arg(dir.path())
            .output()
            .expect("run malformed graph");
        assert_eq!(
            out.status.code(),
            Some(2),
            "expected exit 2 on {filename}, stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let doc: Value = serde_json::from_slice(&out.stdout).expect("valid json");
        assert_eq!(doc["summary"]["complete"], Value::Bool(false));
        assert_eq!(doc["summary"]["coverage"]["admitted_files"], Value::from(0));
        assert_eq!(doc["summary"]["coverage"]["unreliable_files"], Value::from(1));
        assert_eq!(doc["summary"]["coverage"]["units"][0]["entities"], Value::from(0));
        assert_eq!(doc["summary"]["coverage"]["units"][0]["relations"], Value::from(0));
        let leaked_entities = doc["nodes"]
            .as_array()
            .expect("nodes")
            .iter()
            .filter(|n| n["kind"] != "dir" && n["kind"] != "file")
            .count();
        assert_eq!(leaked_entities, 0, "{filename} leaked entities");
        assert_eq!(doc["edges"].as_array().expect("edges").len(), 0, "{filename} leaked edges");
    }
}

#[cfg(not(feature = "structure"))]
#[test]
fn extract_graph_refuses_cleanly_without_structure_build_feature() {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("app.py"), "def demo(): pass\n").expect("write");
    let output = Command::new(fdu_bin())
        .args(["--cache=off", "--extract=graph"])
        .arg(dir.path())
        .output()
        .expect("run extract=graph without structure");
    assert_eq!(output.status.code(), Some(2));
}

#[test]
fn extract_graph_rejects_invalid_combinations() {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("sample.rs"), "pub fn hi() {}\n").expect("write");

    let bad_lang = Command::new(fdu_bin())
        .args(["--cache=off", "--extract=graph", "--graph-lang=cobol"])
        .arg(dir.path())
        .output()
        .expect("run bad lang");
    assert!(!bad_lang.status.success());
    assert!(String::from_utf8_lossy(&bad_lang.stderr).contains("--graph-lang"));

    let bad_format = Command::new(fdu_bin())
        .args(["--cache=off", "--extract=graph", "--format=text"])
        .arg(dir.path())
        .output()
        .expect("run bad format");
    assert!(!bad_format.status.success());
    assert!(
        String::from_utf8_lossy(&bad_format.stderr).contains("--format=json or --format=jsonl")
    );

    let bad_meta = Command::new(fdu_bin())
        .args(["--cache=off", "--extract=metadata-graph", "--graph-lang=rust"])
        .arg(dir.path())
        .output()
        .expect("run bad metadata-graph");
    assert!(!bad_meta.status.success());
}
