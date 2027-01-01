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
fn extract_graph_polyglot_covers_python_js_jsx_ts_tsx_rust_and_lean() {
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

    // `.h` disambiguation respects `--graph-lang=c` vs `--graph-lang=cpp` cleanly.
    let c_only = Command::new(fdu_bin())
        .args(["--cache=off", "--extract=graph", "--graph-lang=c", "--format=json"])
        .arg(dir.path())
        .output()
        .expect("run c-only graph");
    assert!(c_only.status.success());
    let cdoc: Value = serde_json::from_slice(&c_only.stdout).expect("c-only json");
    assert_eq!(cdoc["summary"]["coverage"]["admitted_files"], Value::from(2));
    assert_eq!(cdoc["summary"]["coverage"]["inapplicable_files"], Value::from(10));

    let cpp_only = Command::new(fdu_bin())
        .args(["--cache=off", "--extract=graph", "--graph-lang=cpp", "--format=json"])
        .arg(dir.path())
        .output()
        .expect("run cpp-only graph");
    assert!(cpp_only.status.success());
    let cppdoc: Value = serde_json::from_slice(&cpp_only.stdout).expect("cpp-only json");
    assert_eq!(cppdoc["summary"]["coverage"]["admitted_files"], Value::from(2));
    assert_eq!(cppdoc["summary"]["coverage"]["inapplicable_files"], Value::from(10));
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
