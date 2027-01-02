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
    assert_eq!(doc["summary"]["coverage"]["admitted_files"], Value::from(7));
    assert_eq!(doc["summary"]["coverage"]["inapplicable_files"], Value::from(1));

    let producers: BTreeSet<&str> = doc["inventory"]["producers"]
        .as_array()
        .expect("producers")
        .iter()
        .filter_map(|p| p["id"].as_str())
        .collect();
    assert_eq!(producers, BTreeSet::from(["fdu-lean", "oxc-js-ts", "ruff-python", "syn-rust"]));

    let nodes = doc["nodes"].as_array().expect("nodes");
    let entity_langs: BTreeSet<&str> = nodes
        .iter()
        .filter(|n| n["kind"] != "dir" && n["kind"] != "file")
        .filter_map(|n| n["language"].as_str())
        .collect();
    assert_eq!(
        entity_langs,
        BTreeSet::from(["javascript", "jsx", "lean", "python", "rust", "tsx", "typescript"])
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
    assert_eq!(fdoc["summary"]["coverage"]["inapplicable_files"], Value::from(6));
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

    let bad_analyze_none = Command::new(fdu_bin())
        .args(["--cache=off", "--extract=metadata-graph", "--graph-metrics", "--analyze=none"])
        .arg(dir.path())
        .output()
        .expect("run bad analyze=none with graph-metrics");
    assert_eq!(bad_analyze_none.status.code(), Some(2));

    let bad_workers = Command::new(fdu_bin())
        .args(["--cache=off", "--extract=metadata-graph", "--workers=2"])
        .arg(dir.path())
        .output()
        .expect("run workers without graph-metrics");
    assert_eq!(bad_workers.status.code(), Some(2));
}

#[test]
fn capabilities_cli_contract_json_yaml_and_refusals() {
    // Bare `--capabilities` defaults to JSON without scanning paths.
    let bare = Command::new(fdu_bin()).args(["--capabilities"]).output().expect("bare caps");
    assert!(bare.status.success(), "stderr: {}", String::from_utf8_lossy(&bare.stderr));
    let doc: Value = serde_json::from_slice(&bare.stdout).expect("valid json");
    assert_eq!(doc["schema"], "fdu.capabilities/1");
    assert_eq!(doc["schemas"]["report"], "fdu.report/15");
    assert_eq!(doc["schemas"]["graph"], serde_json::json!(["fdu.graph/1", "fdu.graph/2"]));
    assert_eq!(doc["graph_metrics"], true);
    assert!(doc.get("cli_version").and_then(Value::as_str).is_some());

    // `--capabilities --format=yaml` emits valid YAML matching schema & keys.
    let yaml = Command::new(fdu_bin())
        .args(["--capabilities", "--format=yaml"])
        .output()
        .expect("yaml caps");
    assert!(yaml.status.success(), "stderr: {}", String::from_utf8_lossy(&yaml.stderr));
    let yaml_text = String::from_utf8_lossy(&yaml.stdout);
    assert!(yaml_text.contains("schema: fdu.capabilities/1\n"));
    assert!(yaml_text.contains("graph_metrics: true\n"));

    // Invalid format, positional path, and scan flags fail with exit code 2.
    for bad_args in [
        vec!["--capabilities", "--format=text"],
        vec!["--capabilities", "."],
        vec!["--capabilities", "--view=files"],
    ] {
        let out = Command::new(fdu_bin()).args(&bad_args).output().expect("bad caps");
        assert_eq!(out.status.code(), Some(2), "expected exit 2 for {bad_args:?}");
    }
}

#[cfg(feature = "structure")]
#[test]
fn extract_graph_v2_filtered_metrics_and_max_files_cli_contract() {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join(".gitignore"), "ignored/\n").expect("gitignore");
    fs::create_dir_all(dir.path().join("src")).expect("src");
    fs::create_dir_all(dir.path().join("ignored")).expect("ignored");
    fs::write(dir.path().join("src/a.py"), "def alpha():\n    return 1\n").expect("a.py");
    fs::write(dir.path().join("src/b.rs"), "pub fn beta() {}\n").expect("b.rs");
    fs::write(dir.path().join("ignored/skip.py"), "def skip(): pass\n").expect("skip.py");

    let filtered = Command::new(fdu_bin())
        .args([
            "--cache=off",
            "--extract=graph",
            "--graph-metrics",
            "--ignored=exclude",
            "--subtree=src",
            "--format=json",
        ])
        .arg(dir.path())
        .output()
        .expect("filtered v2 graph");
    assert!(filtered.status.success(), "stderr: {}", String::from_utf8_lossy(&filtered.stderr));
    let doc: Value = serde_json::from_slice(&filtered.stdout).expect("json");
    assert_eq!(doc["schema"], "fdu.graph/2");
    assert_eq!(doc["inventory"]["scope"]["population"], "exclude");
    assert_eq!(doc["inventory"]["scope"]["include_metrics"], true);
    assert_eq!(doc["summary"]["coverage"]["selected_files"], 2);
    assert_eq!(doc["summary"]["coverage"]["admitted_files"], 2);
    assert_eq!(doc["summary"]["complete"], true);

    // Cumulative `--graph-max-files=1` caps the second file and exits partial (code 2 without --allow-partial).
    let capped = Command::new(fdu_bin())
        .args([
            "--cache=off",
            "--extract=graph",
            "--ignored=exclude",
            "--subtree=src",
            "--graph-max-files=1",
            "--format=json",
        ])
        .arg(dir.path())
        .output()
        .expect("capped graph");
    assert_eq!(capped.status.code(), Some(2));
    let cdoc: Value = serde_json::from_slice(&capped.stdout).expect("capped json");
    assert_eq!(cdoc["schema"], "fdu.graph/2");
    assert_eq!(cdoc["summary"]["coverage"]["admitted_files"], 1);
    assert_eq!(cdoc["summary"]["coverage"]["capped_files"], 1);
    assert_eq!(cdoc["summary"]["complete"], false);

    // `--allow-partial` converts partial exit to 0.
    let capped_ok = Command::new(fdu_bin())
        .args([
            "--cache=off",
            "--extract=graph",
            "--ignored=exclude",
            "--subtree=src",
            "--graph-max-files=1",
            "--allow-partial",
            "--format=json",
        ])
        .arg(dir.path())
        .output()
        .expect("capped graph allow-partial");
    assert!(capped_ok.status.success());
}
