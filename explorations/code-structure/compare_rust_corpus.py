"""Optional whole-file Rust function-name QA; uses an already-built library test binary.

No downloads or builds. Normal CI does not run this corpus tier. Rebuild --observer
from the source identified by --scanner-commit before each candidate comparison.
"""

from __future__ import annotations

import argparse
import hashlib
import importlib.util
import json
import os
import subprocess
import sys
import tempfile
from collections import Counter
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))
from atomic_write import write_bytes_atomic, write_text_atomic

ROOT = Path(__file__).resolve().parent
TEST = "content::content_code_metrics::rust_tokens::rust_corpus_replay::rust_function_name_corpus"
EZA_COMMIT = "0e544f764cfd8e774f5c602a690d677bc3f15315"


def require(condition, message):
    if not condition:
        raise ValueError(message)


def git(repo, *arguments):
    return subprocess.check_output(["git", "-C", str(repo), *arguments])


def revision(repo, value):
    return git(repo, "rev-parse", "--verify", f"{value}^{{commit}}").decode().strip()


def entries(repo, commit, prefix):
    rows = git(repo, "ls-tree", "-r", "-z", commit, "--", prefix)
    for row in rows.split(b"\0"):
        if not row:
            continue
        metadata, path = row.split(b"\t", 1)
        mode, kind, blob = metadata.decode("ascii").split()
        if path.endswith(b".rs") and kind == "blob" and mode in {"100644", "100755"}:
            yield os.fsdecode(path), blob


def digest(value):
    data = json.dumps(value, ensure_ascii=False, sort_keys=True, separators=(",", ":")).encode()
    return hashlib.sha256(data).hexdigest()


def difference(left, right):
    return [
        list(row)
        for row, count in (Counter(map(tuple, left)) - Counter(map(tuple, right))).items()
        for _ in range(count)
    ]


def native_module():
    spec = importlib.util.spec_from_file_location(
        "rust_native_oracle", ROOT / "test_rust_native_oracle.py"
    )
    require(spec is not None and spec.loader is not None, "Native oracle module is unavailable")
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def read_observer(path, sources):
    records = {}
    for line in path.read_text(encoding="utf-8").splitlines():
        kind, index, *fields = line.split("\t")
        index = int(index)
        require(0 <= index < len(sources), "Observer index outside manifest")
        source = sources[index]
        if kind == "F":
            require(
                index not in records and len(fields) == 6, "Duplicate/invalid observer file row"
            )
            require(int(fields[0]) == len(source), "Observer source size differs")
            require(fields[1] in {"true", "false"}, "Invalid completeness value")
            records[index] = {
                "complete": fields[1] == "true",
                "functions": [],
                "stop": None,
                "metrics": list(map(int, fields[2:])),
                "parity": False,
            }
            continue
        require(index in records, "Observer emitted a fact before its file row")
        record = records[index]
        if kind == "D":
            require(len(fields) == 3 and fields[2] in {"true", "false"}, "Invalid function row")
            start, end = map(int, fields[:2])
            require(0 <= start < end <= len(source), "Observer function span outside source")
            record["functions"].append(
                [source[start:end].decode("utf-8"), start, end, fields[2] == "true"]
            )
        elif kind == "S":
            require(len(fields) == 2 and record["stop"] is None, "Invalid/repeated stop")
            offset = int(fields[0])
            require(0 <= offset <= len(source), "Observer stop outside source")
            record["stop"] = {"offset": offset, "reason": fields[1]}
        elif kind == "P":
            require(fields == ["9", "true"] and not record["parity"], "Parity did not complete")
            record["parity"] = True
        else:
            raise ValueError(f"Unknown observer row {kind}")
    require(len(records) == len(sources), "Observer did not report every manifest file")
    for record in records.values():
        require(record["parity"], "Observer did not finish parity checks")
        require(record["complete"] == (record["stop"] is None), "Stop/completeness disagree")
    return records


def summarize(rows):
    comparable = [row for row in rows if row["native_status"] == "accepted"]
    statuses = Counter(row["native_status"] for row in rows)
    return {
        "files": len(rows),
        "bytes": sum(row["bytes"] for row in rows),
        "native_accepted": len(comparable),
        "unverified": len(rows) - len(comparable),
        "native_rejected": statuses["rustfmt_rejected"],
        "projection_unavailable": statuses["projection_unavailable"],
        "oracle_errors": statuses["oracle_error"],
        "complete_exact_files": sum(row["complete"] and row["ordered_exact"] for row in comparable),
        "partial_files": sum(not row["complete"] for row in rows),
        "stop_reasons": dict(Counter(row["stop"]["reason"] for row in rows if row["stop"])),
        "zero_comparable_files": sum(
            not row["native"] and not row["functions"] for row in comparable
        ),
        "native_functions": sum(len(row["native"]) for row in comparable),
        "matched_functions": sum(len(row["functions"]) - len(row["false"]) for row in comparable),
        "false_functions": sum(len(row["false"]) for row in comparable),
        "missing_functions": sum(len(row["missing"]) for row in comparable),
        "missing_before_stop": sum(len(row["missing_before_stop"]) for row in comparable),
        "missing_after_stop": sum(len(row["missing_after_stop"]) for row in comparable),
        "parity_files": sum(row["parity"] for row in rows),
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--repo", type=Path, default=Path.cwd(), help="FDU Git checkout")
    parser.add_argument(
        "--source-commit", default="HEAD", help="FDU corpus revision, resolved before replay"
    )
    parser.add_argument(
        "--scanner-commit",
        required=True,
        help="Revision used to build --observer, or WORKTREE for the current candidate; caller asserts this binary/source association",
    )
    parser.add_argument(
        "--observer",
        type=Path,
        required=True,
        help="Already-built fdu_core library test executable",
    )
    parser.add_argument(
        "--rust-analyzer", type=Path, required=True, help="Existing pinned rust-analyzer executable"
    )
    parser.add_argument(
        "--rustfmt",
        type=Path,
        required=True,
        help="Existing pinned rustfmt executable, not a version-switching shim",
    )
    parser.add_argument(
        "--eza-repo", type=Path, help="Optional existing eza Git checkout; never fetched"
    )
    parser.add_argument("--eza-commit", default=EZA_COMMIT, help="Pinned eza src revision")
    parser.add_argument(
        "--scratch", type=Path, required=True, help="Existing writable external scratch directory"
    )
    parser.add_argument(
        "--output", type=Path, required=True, help="JSON evidence path outside disposable scratch"
    )
    args = parser.parse_args()
    repo = args.repo.resolve(strict=True)
    scratch = args.scratch.resolve(strict=True)
    require(scratch.is_dir() and os.access(scratch, os.W_OK), "Scratch must exist and be writable")
    output = args.output.resolve()
    require(not output.is_relative_to(scratch), "Keep unique evidence outside disposable scratch")
    observer = args.observer.resolve(strict=True)
    analyzer = args.rust_analyzer.resolve(strict=True)
    rustfmt = args.rustfmt.resolve(strict=True)
    oracle = native_module()
    # Unnamed constants are valid Rust, but are outside this name-only FN contract.
    # Keep the shared projector's complete token coverage and ERROR-node checks.
    oracle.NAMED_KINDS = {"FN"}
    pins = json.loads((ROOT / "fixtures/rust-native/admission.expected.json").read_text())
    oracle.verify_version(analyzer, pins["rust_analyzer"])
    oracle.verify_version(rustfmt, pins["rustfmt"])
    source_commit = revision(repo, args.source_commit)
    scanner_base = revision(
        repo, "HEAD" if args.scanner_commit == "WORKTREE" else args.scanner_commit
    )
    scanner_paths = [
        "crates/fdu-core/src/content/content_code_metrics.rs",
        "crates/fdu-core/src/content/content_code_metrics/rust_tokens.rs",
    ]
    scanner = {
        "selection": args.scanner_commit,
        "base_commit": scanner_base,
        "binary_source_association": "caller_asserted",
        "source_sha256": {},
    }
    for path in scanner_paths:
        data = (
            (repo / path).read_bytes()
            if args.scanner_commit == "WORKTREE"
            else git(repo, "show", f"{scanner_base}:{path}")
        )
        scanner["source_sha256"][path] = hashlib.sha256(data).hexdigest()
    corpora = [("fdu-core", repo, source_commit, "crates/fdu-core/src", "2024")]
    if args.eza_repo:
        eza = args.eza_repo.resolve(strict=True)
        corpora.append(("eza-src", eza, revision(eza, args.eza_commit), "src", "2021"))
    run = Path(tempfile.mkdtemp(prefix="rust-function-qa-", dir=scratch))
    manifest, sources = [], []
    for name, repository, commit, prefix, edition in corpora:
        count = 0
        for path, blob in entries(repository, commit, prefix):
            data = git(repository, "cat-file", "blob", blob)
            write_bytes_atomic(run / f"{len(sources):05}.rs", data)
            manifest.append(
                {
                    "corpus": name,
                    "commit": commit,
                    "path": path,
                    "git_blob": blob,
                    "bytes": len(data),
                    "sha256": hashlib.sha256(data).hexdigest(),
                    "edition": edition,
                }
            )
            sources.append(data)
            count += 1
        require(count > 0, f"No Rust source files selected for {name}")
    write_text_atomic(
        run / "manifest.json", json.dumps(manifest, indent=2) + "\n", encoding="utf-8", newline="\n"
    )
    raw_output = run / "observer.tsv"
    environment = dict(
        os.environ,
        FDU_RUST_CORPUS_INPUT=str(run),
        FDU_RUST_CORPUS_COUNT=str(len(sources)),
        FDU_RUST_CORPUS_OUTPUT=str(raw_output),
    )
    test = subprocess.run(
        [str(observer), "--ignored", "--exact", TEST, "--nocapture"],
        env=environment,
        capture_output=True,
        timeout=300,
        check=False,
    )
    write_bytes_atomic(run / "observer.log", test.stdout + test.stderr)
    require(
        test.returncode == 0 and raw_output.exists(),
        f"Observer failed or selected no test; see {run / 'observer.log'}",
    )
    observed = read_observer(raw_output, sources)
    rows = []
    for index, (entry, source) in enumerate(zip(manifest, sources, strict=True)):
        row = {**entry, **observed[index]}
        try:
            parsed = oracle.invoke(
                rustfmt,
                "--emit",
                "stdout",
                "--edition",
                entry["edition"],
                "--config",
                "skip_children=true",
                source=source,
            )
        except (OSError, subprocess.TimeoutExpired) as error:
            row.update(native_status="oracle_error", native_error=str(error))
            rows.append(row)
            continue
        if parsed.returncode or parsed.stderr:
            status = "rustfmt_rejected" if parsed.returncode > 0 else "oracle_error"
            row.update(native_status=status, native_error=parsed.stderr.decode(errors="replace"))
            rows.append(row)
            continue
        try:
            projection = oracle.native_projection(analyzer, source)
            native = []
            for kind, name, (start, end), _, _ in projection["declarations"]:
                if kind == "FN":
                    raw = name.startswith("r#")
                    native.append([name[2:] if raw else name, start + (2 if raw else 0), end, raw])
        except (OSError, subprocess.TimeoutExpired) as error:
            row.update(native_status="oracle_error", native_error=str(error))
            rows.append(row)
            continue
        except (ValueError, KeyError, TypeError) as error:
            row.update(native_status="projection_unavailable", native_error=str(error))
            rows.append(row)
            continue
        missing = difference(native, row["functions"])
        stop = row["stop"]
        row.update(
            native_status="accepted",
            native=native,
            missing=missing,
            false=difference(row["functions"], native),
            ordered_exact=row["functions"] == native,
            missing_before_stop=[fact for fact in missing if stop and fact[2] <= stop["offset"]],
            missing_after_stop=[fact for fact in missing if stop and fact[2] > stop["offset"]],
        )
        rows.append(row)
    summaries = {
        name: summarize([row for row in rows if row["corpus"] == name]) for name, *_ in corpora
    }
    report = {
        "scanner": scanner,
        "rust_analyzer": pins["rust_analyzer"],
        "rustfmt": pins["rustfmt"],
        "scope": "Raw FN names and original half-open byte spans, including methods/nested/cfg-disabled syntax. Excludes macro token-tree contents and expansion, other kinds and function envelopes; r# is excluded from identity spans.",
        "parity": "Nine chunk/window combinations per file; events, completion, total/per-line metrics, and EmptySink parity.",
        "input_sha256": digest(manifest),
        "facts_sha256": digest(rows),
        "summary": summaries,
        "files": rows,
    }
    output.parent.mkdir(parents=True, exist_ok=True)
    write_text_atomic(output, json.dumps(report, indent=2) + "\n", encoding="utf-8", newline="\n")
    print(json.dumps(summaries, indent=2))
    print(f"Evidence: {output}\nReplay inputs and log: {run}")
    return int(
        any(
            row["native_status"] != "accepted"
            or not row["complete"]
            or not row.get("ordered_exact")
            for row in rows
        )
    )


if __name__ == "__main__":
    raise SystemExit(main())
