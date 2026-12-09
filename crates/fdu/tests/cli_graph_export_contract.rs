//! Native CLI grammar, retained file projection and explicit Python admission.

use std::ffi::{OsStr, OsString};
#[cfg(unix)]
use std::fmt::Write as _;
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
    use std::os::unix::ffi::{OsStrExt, OsStringExt};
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
    let stored_name = fs::read_dir(&root)
        .expect("root listing")
        .next()
        .expect("native filename")
        .expect("native directory entry")
        .file_name();
    let file_key = |name: &OsStr| {
        let tag = if name.to_str().is_some() { 'u' } else { 'b' };
        let mut key = format!("f:r0:{tag}:");
        for byte in name.as_bytes() {
            write!(key, "{byte:02x}").expect("write filename bytes to a string");
        }
        key
    };
    let raw_name = OsString::from_vec(b"raw-\xff.txt".to_vec());
    let raw_created = match fs::write(root.join(&raw_name), b"raw") {
        Ok(()) => true,
        Err(error) if cfg!(target_os = "macos") && error.raw_os_error() == Some(92) => false,
        Err(error) => panic!("unexpected native-name fixture error: {error}"),
    };
    let output = run(fixture.path(), &[OsStr::new("--extract=graph"), root.as_os_str()]);
    assert!(output.status.success(), "{output:?}");
    let body = text(&output);
    assert!(body.contains(&file_key(&stored_name)));
    if raw_created {
        // Some filesystems accept the byte spelling but store an escaped name.
        let raw_stored = fs::read_dir(&root)
            .expect("root listing after creating byte filename")
            .map(|entry| entry.expect("native directory entry").file_name())
            .find(|name| name != &stored_name)
            .expect("second file");
        let raw_key = file_key(&raw_stored);
        let raw_node = body
            .lines()
            .find(|line| {
                line.contains(&format!("\"key\": \"{raw_key}\""))
                    && line.contains("\"kind\": \"file\"")
            })
            .expect("serialized file node for raw filename");
        assert_eq!(
            raw_node.contains("\"path_raw\": {\"encoding\": \"unix-bytes\""),
            raw_stored.to_str().is_none(),
            "{raw_node}"
        );
    }
}

#[test]
fn stale_ok_emits_stderr_warning_accepts_case_insensitive_formats_and_elides_duplicate_io_cause() {
    const STALE_WARNING: &str = "warn: stale answer: served from the snapshot without filesystem \
                                 verification; drop --stale-ok for a fresh answer\n";
    let fixture = tempfile::tempdir().expect("fixture");
    let root = fixture.path().join("tree");
    let cache = fixture.path().join("cache");
    fs::create_dir(&root).expect("root");
    fs::write(root.join("file.txt"), b"payload").expect("file");

    let seed = Command::new(env!("CARGO_BIN_EXE_fdu"))
        .current_dir(fixture.path())
        .args(["--extract=graph", "--cache=on", "--cache-dir"])
        .arg(&cache)
        .arg(&root)
        .output()
        .expect("seed graph cache");
    assert!(seed.status.success(), "{seed:?}");
    assert!(seed.stderr.is_empty(), "cold scan is not stale: {:?}", seed.stderr);

    for (format, quiet, expect_document) in
        [("--format=JSON", false, true), ("--format=JSONL", true, false)]
    {
        let mut command = Command::new(env!("CARGO_BIN_EXE_fdu"));
        command
            .current_dir(fixture.path())
            .args(["--extract=graph", format, "--stale-ok", "--cache-dir"])
            .arg(&cache);
        if quiet {
            command.arg("--quiet");
        }
        let output = command.arg(&root).output().expect("stale graph");
        assert!(output.status.success(), "{output:?}");
        let body = text(&output);
        assert!(body.contains("fdu.graph/1"));
        assert_eq!(body.contains("\"nodes\": ["), expect_document);
        assert_eq!(body.contains("\"record\""), !expect_document);
        assert_eq!(body.lines().count() == 1, expect_document);
        assert_eq!(String::from_utf8(output.stderr).expect("UTF-8 stderr"), STALE_WARNING);
    }

    let missing = run(fixture.path(), &[OsStr::new("--extract=graph"), OsStr::new("missing-root")]);
    assert_eq!(missing.status.code(), Some(1), "{missing:?}");
    assert_eq!(missing.stdout, [] as [u8; 0]);
    let stderr = String::from_utf8(missing.stderr).expect("UTF-8 stderr");
    assert!(stderr.starts_with("fdu: "), "{stderr}");
    assert!(!stderr.contains("caused by:"), "duplicate I/O cause:\n{stderr}");
}

#[test]
fn compiler_selection_requires_python_unit_and_absolute_existing_path() {
    let fixture = tempfile::tempdir().expect("fixture");
    let worker = fixture.path().join("selected-worker");
    fs::write(&worker, b"not launched").expect("worker selection");
    let output =
        run(fixture.path(), &[OsStr::new("--graph-python-compiler=python3"), OsStr::new(".")]);
    assert_eq!(output.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&output.stderr).contains("--graph-unit"));
    assert_eq!(output.stdout, [] as [u8; 0]);
    let mut args = python_args(&worker);
    args.push("--graph-python-compiler".into());
    args.push("python3".into());
    let output = run(fixture.path(), &args.iter().map(OsString::as_os_str).collect::<Vec<_>>());
    assert_eq!(output.status.code(), Some(2));
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("--graph-python-compiler must be an absolute path")
    );
    assert_eq!(output.stdout, [] as [u8; 0]);
    args.pop();
    let missing_compiler = fixture.path().join("no-such-compiler");
    args.push(missing_compiler.clone().into_os_string());
    let output = run(fixture.path(), &args.iter().map(OsString::as_os_str).collect::<Vec<_>>());
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(output.stdout, [] as [u8; 0]);
    let missing_stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
        missing_stderr.contains("no-such-compiler"),
        "stderr must name the missing compiler path: {missing_stderr}"
    );

    // Reject a directory passed as --graph-python-compiler.
    args.pop();
    args.push(fixture.path().as_os_str().to_owned());
    let output = run(fixture.path(), &args.iter().map(OsString::as_os_str).collect::<Vec<_>>());
    assert_eq!(output.status.code(), Some(1));
    assert_eq!(output.stdout, [] as [u8; 0]);
    assert!(
        !String::from_utf8_lossy(&output.stderr).trim().is_empty(),
        "directory compiler refusal must emit an error on stderr"
    );

    // Under --graph-source-bytes=0, a non-executable compiler file is accepted for selection
    // and never launched when every Python source is capped before admission.
    let compiler_stub = fixture.path().join("selected-compiler");
    fs::write(&compiler_stub, b"not launched").expect("compiler selection");
    fs::write(fixture.path().join("capped.py"), b"def capped(): pass\n").expect("capped source");
    args.pop();
    args.push(compiler_stub.into_os_string());
    args.push("--allow-partial".into());
    let output = run(fixture.path(), &args.iter().map(OsString::as_os_str).collect::<Vec<_>>());
    assert!(output.status.success(), "{output:?}");
    let body = text(&output);
    assert!(
        body.contains(
            "\"id\": \"ruff-python-parser-0.0.23/py312/declarations+cpython-3.12.13/compile\""
        ),
        "{body}"
    );
    assert!(body.contains("\"outcome\": \"capped\""), "{body}");
    assert!(body.contains("\"reason\": \"source_bytes\""), "{body}");
    assert!(body.contains("\"complete\": false"), "{body}");
    assert!(output.stderr.is_empty(), "never-launched worker/compiler must stay silent");
}

#[cfg(unix)]
#[test]
fn incompatible_worker_or_compiler_handshake_emits_concise_stderr_warning() {
    use std::os::unix::fs::PermissionsExt;

    let fixture = tempfile::tempdir().expect("fixture");
    fs::write(fixture.path().join("sample.py"), b"def hello():\n    return 1\n").expect("source");

    let write_exec = |name: &str, script: &str| {
        let path = fixture.path().join(name);
        fs::write(&path, script).expect("write script");
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700)).expect("chmod");
        path
    };

    // (1) Incompatible declaration worker that prints non-protocol text on stdout.
    let bad_worker = write_exec("bad-worker", "#!/bin/sh\necho 'not a valid worker'\n");
    let mut args = python_args(&bad_worker);
    args[2] = "--graph-source-bytes=4096".into();
    args.push("--format=json".into());
    args.push("--quiet".into());
    let output = run(fixture.path(), &args.iter().map(OsString::as_os_str).collect::<Vec<_>>());
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let body = text(&output);
    assert!(body.contains("\"complete\": false"), "{body}");
    assert!(body.contains("\"reason\": \"failed\""), "{body}");
    assert!(!output.stdout.contains(&0x1b), "stdout must remain ANSI-free");
    let stderr = String::from_utf8(output.stderr).expect("UTF-8 stderr");
    assert_eq!(
        stderr, "warn: Python declaration worker failed protocol/identity handshake\n",
        "unexpected worker handshake stderr: {stderr:?}"
    );

    // (2) Incompatible compiler executable (exits without hello, like wrong CPython version).
    let wrong_compiler = write_exec("wrong-compiler", "#!/bin/sh\nexit 2\n");
    let mut compiled_args = python_args(&bad_worker);
    compiled_args[2] = "--graph-source-bytes=4096".into();
    compiled_args.push("--graph-python-compiler".into());
    compiled_args.push(wrong_compiler.into_os_string());
    compiled_args.push("--format=jsonl".into());
    let output =
        run(fixture.path(), &compiled_args.iter().map(OsString::as_os_str).collect::<Vec<_>>());
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let body = text(&output);
    assert!(body.contains("\"complete\": false"), "{body}");
    assert!(body.contains("\"reason\": \"failed\""), "{body}");
    assert!(!output.stdout.contains(&0x1b), "stdout must remain ANSI-free");
    let stderr = String::from_utf8(output.stderr).expect("UTF-8 stderr");
    assert_eq!(
        stderr, "warn: Python compiler failed to start or did not match CPython 3.12.13\n",
        "unexpected compiler handshake stderr: {stderr:?}"
    );
}

#[test]
#[ignore = "requires FDU_VERIFIED_PYTHON_PROBE and pinned FDU_QA_CPYTHON312"]
fn explicit_compiler_exports_distinct_producer_and_whole_file_refusal_in_both_formats() {
    let worker =
        std::env::var_os("FDU_VERIFIED_PYTHON_PROBE").expect("explicit declaration worker");
    let compiler = std::env::var_os("FDU_QA_CPYTHON312").expect("explicit CPython 3.12.13");
    let fixture = tempfile::tempdir().expect("fixture");
    fs::write(fixture.path().join("good.py"), b"def kept(): pass\n").expect("accepted source");
    fs::write(fixture.path().join("refused.py"), b"def withheld(): pass\nreturn\n")
        .expect("compiler-refused source");
    fs::write(fixture.path().join("encoding.py"), b"#coding:latin1\r\n\r\n\r\n\r\n")
        .expect("compiler-accepted source with an excluded encoding");
    for format in ["--format=json", "--format=jsonl"] {
        let mut args = python_args(Path::new(&worker));
        args[2] = "--graph-source-bytes=4096".into();
        args.push(format.into());
        let original =
            run(fixture.path(), &args.iter().map(OsString::as_os_str).collect::<Vec<_>>());
        assert_eq!(original.status.code(), Some(2), "{original:?}");
        let body = text(&original);
        assert!(body.contains("\"id\": \"ruff-python-parser-0.0.23/py312/declarations\""));
        assert!(body.contains("\"name\": \"withheld\""));
        assert!(body.contains("\"reason\": \"failed\""));
        assert!(!body.contains("\"reason\": \"unsupported_encoding\""));
        args.extend([OsString::from("--graph-python-compiler"), compiler.clone()]);
        let result = run(fixture.path(), &args.iter().map(OsString::as_os_str).collect::<Vec<_>>());
        assert_eq!(result.status.code(), Some(2), "{result:?}");
        assert_eq!(result.stderr, [] as [u8; 0]);
        let body = text(&result);
        assert!(body.contains(
            "\"id\": \"ruff-python-parser-0.0.23/py312/declarations+cpython-3.12.13/compile\""
        ));
        assert!(body.contains("\"name\": \"kept\""));
        assert!(!body.contains("\"name\": \"withheld\""));
        assert!(body.contains("\"reason\": \"unsupported\""));
        assert!(body.contains("\"reason\": \"unsupported_encoding\""));
        assert!(!body.contains("\"reason\": \"failed\""));
        assert!(body.contains("\"complete\": false"));
        args.push("--allow-partial".into());
        assert!(
            run(fixture.path(), &args.iter().map(OsString::as_os_str).collect::<Vec<_>>())
                .status
                .success()
        );
        args[3] = "--graph-declarations=0".into();
        let capped = run(fixture.path(), &args.iter().map(OsString::as_os_str).collect::<Vec<_>>());
        assert!(capped.status.success(), "{capped:?}");
        let body = text(&capped);
        assert!(body.contains("\"reason\": \"declarations\""));
        assert!(body.contains("\"capped_files\": 1"));
        assert!(!body.contains("\"name\": \"kept\""));
        assert!(!body.contains("\"kind\": \"entity\""));

        args.truncate(args.len() - 3);
        args.push("--allow-partial".into());
        let ordinary =
            run(fixture.path(), &args.iter().map(OsString::as_os_str).collect::<Vec<_>>());
        assert!(ordinary.status.success(), "{ordinary:?}");
        let body = text(&ordinary);
        assert!(body.contains("\"reason\": \"declarations\""));
        assert!(body.contains("\"capped_files\": 2"));
        assert!(!body.contains("\"name\": \"kept\""));
        assert!(!body.contains("\"name\": \"withheld\""));
        assert!(!body.contains("\"kind\": \"entity\""));
    }
}
