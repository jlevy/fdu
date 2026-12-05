//! Native CLI grammar, retained file projection and explicit Python admission.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::path::Path;
use std::process::{Command, Output};

fn run(root: &Path, args: &[&OsStr]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_fdu"))
        .current_dir(root)
        .arg("--cache=off")
        .args(args)
        .output()
        .expect("native CLI")
}

fn text(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).expect("UTF-8 graph")
}

fn python_args(worker: &Path) -> Vec<OsString> {
    [
        "--extract=graph",
        "--graph-unit=python-declarations",
        "--graph-source-bytes=0",
        "--graph-declarations=16",
        "--graph-retained-bytes=4096",
        "--graph-retained-files=8",
        "--graph-retained-declarations=64",
        "--graph-python-worker",
    ]
    .into_iter()
    .map(OsString::from)
    .chain([worker.as_os_str().to_owned(), OsString::from(".")])
    .collect()
}

#[test]
fn extract_remains_a_path_and_the_flat_flag_selects_graph_framing() {
    let fixture = tempfile::tempdir().expect("fixture");
    let root = fixture.path();
    fs::create_dir(root.join("extract")).expect("extract path");
    fs::write(root.join("extract/file.txt"), b"payload").expect("file");
    for paths in [vec!["extract"], vec!["--", "extract"], vec!["./extract"]] {
        let mut args = vec![OsStr::new("--view=files"), OsStr::new("--format=json")];
        args.extend(paths.iter().map(OsStr::new));
        let output = run(root, &args);
        assert!(output.status.success(), "{output:?}");
        assert!(text(&output).contains("\"reports\""));
        assert!(!text(&output).contains("\"record\""));
    }
    for format in [None, Some("--format=jsonl"), Some("--format=json")] {
        let mut args = vec![OsStr::new("--extract=graph"), OsStr::new("./extract")];
        args.extend(format.map(OsStr::new));
        let output = run(root, &args);
        assert!(output.status.success(), "{output:?}");
        let body = text(&output);
        assert!(body.contains("fdu.graph/1"));
        assert!(body.contains("f:r0:u:66696c652e747874"));
        assert!(body.contains("\"complete\": true"));
        assert_eq!(body.contains("\"record\""), format != Some("--format=json"));
        assert_eq!(output.stderr, [] as [u8; 0]);
    }
}

#[test]
fn unsupported_options_are_usage_errors_before_root_or_worker_access() {
    let fixture = tempfile::tempdir().expect("fixture");
    for option in [
        "--view=files",
        "--include=*.py",
        "--exclude=*.txt",
        "--min-size=0",
        "--since=1d",
        "--before=1d",
        "--time=modified",
        "--kind=file",
        "--ignored=exclude",
        "--depth=all",
        "--limit=all",
        "--breadth=all",
        "--min-share=0%",
        "--full",
        "--type-mix=all",
        "--sort=name",
        "--reverse",
        "--size=allocated",
        "--analyze=all",
        "--analyze=metrics",
        "--workers=0",
        "--words-per-page=500",
        "--format=text",
        "--format=yaml",
        "--progress=never",
        "--cache-status",
        "--cache-clear",
        "--docs",
        "--skill",
        "--install-skill",
        "--tree",
        "--long",
        "--bar-size=10",
        #[cfg(feature = "watch")]
        "--watch",
        #[cfg(feature = "watch")]
        "--interval=1s",
    ] {
        let output = run(
            fixture.path(),
            &[OsStr::new("--extract=graph"), OsStr::new(option), OsStr::new("missing-root")],
        );
        assert_eq!(output.status.code(), Some(2), "{option}: {output:?}");
        assert!(output.stdout.is_empty(), "{option}");
        let diagnostic = String::from_utf8_lossy(&output.stderr);
        assert!(diagnostic.contains("--extract=graph"), "{option}: {diagnostic}");
        assert!(!diagnostic.contains("missing-root"), "{option}: {diagnostic}");
    }
}

#[test]
fn every_python_bound_and_absolute_worker_are_explicit_and_caps_are_partial() {
    let fixture = tempfile::tempdir().expect("fixture");
    fs::write(fixture.path().join("file.py"), b"def source(): pass\n").expect("source");
    // It is a real absolute file but cannot run as a worker. The zero source cap
    // must refuse before spawning; ambient parser variables cannot enable it.
    let worker = fixture.path().join("not-a-worker");
    fs::write(&worker, b"must never execute").expect("worker selection");
    let args = python_args(&worker);
    for missing in 2..7 {
        let reduced: Vec<&OsStr> = args
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != missing)
            .map(|(_, arg)| arg.as_os_str())
            .collect();
        let output = run(fixture.path(), &reduced);
        assert_eq!(output.status.code(), Some(2));
        assert_eq!(output.stdout, [] as [u8; 0]);
        assert!(String::from_utf8_lossy(&output.stderr).contains("requires --graph-"));
    }
    let mut relative = args.clone();
    relative[8] = "not-a-worker".into();
    let output = run(fixture.path(), &relative.iter().map(OsString::as_os_str).collect::<Vec<_>>());
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("absolute path"));
    let mut supplied: Vec<&OsStr> = args.iter().map(OsString::as_os_str).collect();
    let output = run(fixture.path(), &supplied);
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let body = text(&output);
    assert!(body.contains("\"complete\": false"));
    assert!(body.contains("source_bytes"));
    assert!(body.contains("\"bytes_read\": 0"));
    assert!(!body.contains("\"kind\": \"function\""));
    supplied.push(OsStr::new("--allow-partial"));
    assert!(run(fixture.path(), &supplied).status.success());
}

#[test]
fn full_retained_file_counts_and_sizes_agree_with_the_ordinary_file_rollup() {
    let fixture = tempfile::tempdir().expect("fixture");
    fs::create_dir(fixture.path().join("nested")).expect("directory");
    fs::write(fixture.path().join("a.txt"), b"abc").expect("file");
    fs::write(fixture.path().join("nested/b.txt"), b"12345").expect("file");
    let graph = run(fixture.path(), &[OsStr::new("--extract=graph"), OsStr::new(".")]);
    let report = run(
        fixture.path(),
        &[
            OsStr::new("--view=files"),
            OsStr::new("--format=json"),
            OsStr::new("--size=apparent"),
            OsStr::new("."),
        ],
    );
    assert!(graph.status.success() && report.status.success());
    assert_eq!(text(&graph).matches("\"kind\": \"file\"").count(), 2);
    assert_eq!(text(&report).matches("\"kind\": \"file\"").count(), 2);
    for size in [3, 5] {
        assert!(text(&graph).contains(&format!("\"size\": {size}")));
        assert!(text(&report).contains(&format!("\"bytes\": {size}")));
    }
}

#[cfg(unix)]
#[test]
fn graph_arguments_and_keys_preserve_native_path_spelling() {
    use std::os::unix::ffi::OsStringExt;
    let fixture = tempfile::tempdir().expect("fixture");
    let root = fixture.path().join("extract\\café");
    fs::create_dir(&root).expect("root");
    let missing_raw_root = fixture.path().join(OsString::from_vec(b"missing-root-\xff".to_vec()));
    let missing =
        run(fixture.path(), &[OsStr::new("--extract=graph"), missing_raw_root.as_os_str()]);
    assert_eq!(missing.status.code(), Some(1), "native argv must reach root resolution");
    assert_eq!(missing.stdout, [] as [u8; 0]);
    assert!(missing.stderr.starts_with(b"fdu:"));
    let name = "back\\slash-café.txt";
    fs::write(root.join(name), b"native").expect("native spelling");
    let raw_name = OsString::from_vec(b"raw-\xff.txt".to_vec());
    let raw_created = match fs::write(root.join(&raw_name), b"raw") {
        Ok(()) => true,
        Err(error) if cfg!(target_os = "macos") && error.raw_os_error() == Some(92) => false,
        Err(error) => panic!("unexpected native-name fixture error: {error}"),
    };
    let output = run(fixture.path(), &[OsStr::new("--extract=graph"), root.as_os_str()]);
    assert!(output.status.success(), "{output:?}");
    let body = text(&output);
    assert!(body.contains("f:r0:u:6261636b5c736c6173682d636166c3a92e747874"));
    if raw_created {
        assert!(body.contains("f:r0:b:7261772dff2e747874"));
        assert!(body.contains("unix-bytes"));
    }
}
