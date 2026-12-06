"""Observe one locked native-probe build and bind its mutable receipt by content.

The receipt is evidence of this wrapper's observations, not a signed build attestation
or permission to promote a component timing to a production performance claim.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import subprocess
import sys
import time
import tomllib
from collections.abc import Callable
from dataclasses import dataclass
from pathlib import Path
from typing import Any

if __package__ in {None, ""}:
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from benchmarks.atomic_write import write_text_atomic  # noqa: E402
from benchmarks.realtree import provenance  # noqa: E402

SCHEMA = "fdu-native-javascript-build-v1"
NATIVE = Path("explorations/code-structure/native-frontends")
MANIFEST = (NATIVE / "Cargo.toml").as_posix()
INTEGRITY = "mutable unsigned side evidence; bind the receipt byte SHA-256 externally"
UNOBSERVED = (
    "effective compiler selection, wrappers and compiler/linker flags beyond observed PATH "
    "tool versions and Cargo's reported profile are not attested"
)
PROFILE_FIELDS = {"opt_level", "debuginfo", "debug_assertions", "overflow_checks", "test"}
STATE_FIELDS = {"source", "native", "toolchain"}


class ReceiptError(ValueError):
    """A build or its externally bound receipt could not be verified."""


def _object(value: Any, fields: set[str], label: str) -> dict[str, Any]:
    if not isinstance(value, dict) or set(value) != fields:
        raise ReceiptError(f"invalid {label} fields")
    return value


def _digest(value: Any, length: int = 64) -> bool:
    return isinstance(value, str) and re.fullmatch(f"[0-9a-f]{{{length}}}", value) is not None


def _state(root: Path) -> dict[str, Any]:
    facts = provenance._source_facts(root)
    manifest = root / MANIFEST
    package = tomllib.loads(manifest.read_text(encoding="utf-8"))
    return {
        "source": {
            "revision": facts["commit"],
            "tree": provenance._git(root, "rev-parse", "HEAD^{tree}"),
            "native_tree": provenance._git(root, "rev-parse", f"HEAD:{NATIVE.as_posix()}"),
            "clean": facts["clean"],
            "url": facts["remote"],
        },
        "native": {
            "manifest_sha256": provenance._sha256_file(manifest),
            "lock_sha256": provenance._sha256_file(root / NATIVE / "Cargo.lock"),
            "package": package["package"]["name"],
            "version": package["package"]["version"],
            "declared_features": sorted(package["features"]),
        },
        "toolchain": {
            "rustc": facts["rust_toolchain"],
            "cargo": provenance._command(["cargo", "-Vv"], cwd=root),
            "host": facts["rust_target"],
        },
    }


def _check_state(value: Any) -> dict[str, Any]:
    state = _object(value, STATE_FIELDS, "build state")
    source = _object(state["source"], {"revision", "tree", "native_tree", "clean", "url"}, "source")
    native = _object(state["native"], {
        "manifest_sha256", "lock_sha256", "package", "version", "declared_features",
    }, "native package")
    tools = _object(state["toolchain"], {"rustc", "cargo", "host"}, "toolchain")
    features = native["declared_features"]
    if (
        any(not _digest(source[key], 40) for key in ("revision", "tree", "native_tree"))
        or source["clean"] is not True
        or not isinstance(source["url"], str) or not source["url"]
        or any(not _digest(native[key]) for key in ("manifest_sha256", "lock_sha256"))
        or native["package"] != "fdu-native-frontend-probes"
        or not isinstance(native["version"], str) or not native["version"]
        or not isinstance(features, list)
        or any(not isinstance(feature, str) for feature in features)
        or features != sorted(set(features))
        or not {"javascript", "swc-next-benchmark"}.issubset(features)
        or any(not isinstance(tools[key], str) or not tools[key] for key in tools)
        or re.fullmatch(r"[A-Za-z0-9_]+(?:-[A-Za-z0-9_]+){2,}", tools["host"]) is None
        or f"host: {tools['host']}" not in tools["rustc"].splitlines()
    ):
        raise ReceiptError("a clean exact native source and observed toolchain are required")
    return state


def command(target: str, target_directory: str) -> list[str]:
    return [
        "cargo", "build", "--manifest-path", MANIFEST, "--locked", "--all-features",
        "--release", "--target", target, "--target-dir", target_directory,
        "--message-format=json-render-diagnostics",
    ]


def _run(argv: list[str], root: Path) -> str:
    completed = subprocess.run(argv, cwd=root, capture_output=True, text=True, check=False)
    if completed.stderr:
        print(completed.stderr, end="", file=sys.stderr)
    for row in _cargo_rows(completed.stdout):
        if row.get("reason") == "compiler-message":
            message = row.get("message")
            rendered = message.get("rendered") if isinstance(message, dict) else None
            if isinstance(rendered, str):
                print(rendered, end="", file=sys.stderr)
    if completed.returncode != 0:
        raise ReceiptError(f"locked native build exited {completed.returncode}")
    return completed.stdout


def _cargo_rows(output: str) -> list[dict[str, Any]]:
    try:
        rows = [json.loads(line) for line in output.splitlines()]
    except ValueError as error:
        raise ReceiptError("Cargo produced invalid JSON messages") from error
    if any(not isinstance(row, dict) for row in rows):
        raise ReceiptError("Cargo messages must be JSON objects")
    return rows


def _identity(path: Path) -> dict[str, Any]:
    return {"sha256": provenance._sha256_file(path), "size_bytes": path.stat().st_size}


@dataclass(frozen=True)
class Observers:
    state: Callable[[Path], dict[str, Any]] = _state
    run: Callable[[list[str], Path], str] = _run
    identity: Callable[[Path], dict[str, Any]] = _identity


def _profile(value: Any) -> dict[str, Any]:
    profile = _object(value, PROFILE_FIELDS, "Cargo profile")
    debuginfo = profile["debuginfo"]
    valid_debuginfo = (
        debuginfo is None
        or (type(debuginfo) is int and debuginfo in (0, 1, 2))
        or (isinstance(debuginfo, str) and debuginfo in ("line-directives-only", "line-tables-only"))
    )
    if (
        not isinstance(profile["opt_level"], str)
        or profile["opt_level"] not in {"0", "1", "2", "3", "s", "z"}
        or not valid_debuginfo
        or any(
            type(profile[key]) is not bool
            for key in ("debug_assertions", "overflow_checks", "test")
        )
        or profile["test"] is not False
    ):
        raise ReceiptError("invalid observed Cargo release profile")
    return dict(profile)


def _builder(value: Any) -> dict[str, Any]:
    if value == {"kind": "local-process"}:
        return {"kind": "local-process"}
    builder = _object(value, {"kind", "run_url", "run_attempt", "job"}, "builder")
    if (
        builder["kind"] != "github-actions"
        or not isinstance(builder["run_url"], str)
        or re.fullmatch(
            r"https://github\.com/[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+/actions/runs/[1-9][0-9]*",
            builder["run_url"],
        ) is None
        or type(builder["run_attempt"]) is not int or builder["run_attempt"] < 1
        or builder["job"] != "native-corpora"
    ):
        raise ReceiptError("invalid explicit GitHub build context")
    return dict(builder)


def build(
    root: Path, target_directory: Path, *, target: str,
    builder: dict[str, Any] | None = None, observers: Observers | None = None,
) -> dict[str, Any]:
    """Run the single all-probe build; never execute or ask the probe for a version."""
    observers = observers or Observers()
    builder = _builder({"kind": "local-process"} if builder is None else builder)
    before = _check_state(observers.state(root))
    if target != before["toolchain"]["host"]:
        raise ReceiptError("this first receipt wrapper supports an explicit host target only")
    started = time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime())
    output = observers.run(command(target, str(target_directory)), root)
    rows = _cargo_rows(output)
    finished = [row for row in rows if row.get("reason") == "build-finished"]
    if len(finished) != 1 or finished[0].get("success") is not True:
        raise ReceiptError("Cargo did not report a successful completed build")
    artifacts = [
        row for row in rows
        if row.get("reason") == "compiler-artifact"
        and isinstance(row.get("target"), dict)
        and row["target"].get("name") == "javascript-probe"
    ]
    if len(artifacts) != 1:
        raise ReceiptError("one exact JavaScript compiler artifact is required")
    artifact = artifacts[0]
    expected = target_directory / target / "release/javascript-probe"
    native = before["native"]
    if (
        artifact["target"].get("kind") != ["bin"]
        or artifact["target"].get("src_path") != str(root / NATIVE / "src/bin/javascript.rs")
        or artifact.get("executable") != str(expected)
        or not isinstance(artifact.get("features"), list)
        or any(not isinstance(feature, str) for feature in artifact["features"])
        or sorted(artifact["features"]) != native["declared_features"]
        or type(artifact.get("fresh")) is not bool
    ):
        raise ReceiptError("Cargo's JavaScript artifact differs from the requested native build")
    identity = _object(
        observers.identity(expected), {"sha256", "size_bytes"}, "executable identity"
    )
    after = _check_state(observers.state(root))
    if after != before:
        raise ReceiptError("source, lock, manifest or toolchain changed during the native build")
    document = {
        "schema": SCHEMA,
        "claim_grade": False,
        "integrity_scope": INTEGRITY,
        "unobserved_configuration": UNOBSERVED,
        "started_utc": started,
        "finished_utc": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
        "builder": builder,
        "state": before,
        "build": {
            "argv": command(target, "${CARGO_TARGET_DIR}"),
            "target": target,
            "requested_profile": "release",
            "reported_profile": _profile(artifact.get("profile")),
            "features": list(native["declared_features"]),
            "artifact_fresh": artifact["fresh"],
        },
        "executable": {
            "name": "javascript-probe",
            "target_relative_path": f"{target}/release/javascript-probe",
            **identity,
        },
    }
    document["manifest_id"] = provenance._manifest_id(document)
    validate(document, executable=identity)
    return document


def validate(document: Any, *, executable: dict[str, Any]) -> None:
    """Validate retained facts and compare the executable without re-running a build."""
    document = _object(document, {
        "schema", "claim_grade", "integrity_scope", "unobserved_configuration",
        "started_utc", "finished_utc", "builder", "state", "build", "executable", "manifest_id",
    }, "receipt")
    state = _check_state(document["state"])
    measured = _object(document["build"], {
        "argv", "target", "requested_profile", "reported_profile", "features", "artifact_fresh",
    }, "build")
    observed = _object(document["executable"], {
        "name", "target_relative_path", "sha256", "size_bytes",
    }, "executable")
    _builder(document["builder"])
    target = state["toolchain"]["host"]
    _profile(measured["reported_profile"])
    if (
        document["schema"] != SCHEMA or document["claim_grade"] is not False
        or document["integrity_scope"] != INTEGRITY
        or document["unobserved_configuration"] != UNOBSERVED
        or document["manifest_id"] != provenance._manifest_id(document)
        or measured["target"] != target
        or measured["argv"] != command(target, "${CARGO_TARGET_DIR}")
        or measured["requested_profile"] != "release"
        or measured["features"] != state["native"]["declared_features"]
        or type(measured["artifact_fresh"]) is not bool
        or observed["name"] != "javascript-probe"
        or observed["target_relative_path"] != f"{target}/release/javascript-probe"
        or not _digest(observed["sha256"])
        or type(observed["size_bytes"]) is not int or observed["size_bytes"] < 1
        or {key: observed[key] for key in ("sha256", "size_bytes")} != executable
        or any(
            not isinstance(document[key], str)
            or re.fullmatch(r"\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z", document[key]) is None
            for key in ("started_utc", "finished_utc")
        )
    ):
        raise ReceiptError("native build receipt does not bind these observed facts and executable")


def verify(raw: bytes, *, receipt_sha256: str, executable: dict[str, Any]) -> dict[str, Any]:
    """Require the caller's external byte binding as well as the internal checksum."""
    if not _digest(receipt_sha256) or hashlib.sha256(raw).hexdigest() != receipt_sha256:
        raise ReceiptError("native build receipt byte SHA-256 differs from the external binding")
    try:
        document = json.loads(raw)
    except ValueError as error:
        raise ReceiptError("native build receipt is not valid JSON") from error
    validate(document, executable=executable)
    return document


def main(argv: list[str]) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    compiled = commands.add_parser("build")
    compiled.add_argument("--source-root", type=Path, required=True)
    compiled.add_argument("--target-dir", type=Path, required=True)
    compiled.add_argument("--target", required=True)
    compiled.add_argument("--output", type=Path, required=True)
    compiled.add_argument("--github-run-url")
    compiled.add_argument("--github-run-attempt", type=int)
    checked = commands.add_parser("verify")
    checked.add_argument("--receipt", type=Path, required=True)
    checked.add_argument("--receipt-sha256", required=True)
    checked.add_argument("--probe", type=Path, required=True)
    args = parser.parse_args(argv)
    try:
        if args.command == "build":
            builder = {"kind": "local-process"}
            if args.github_run_url is not None or args.github_run_attempt is not None:
                builder = {
                    "kind": "github-actions", "run_url": args.github_run_url,
                    "run_attempt": args.github_run_attempt, "job": "native-corpora",
                }
            document = build(
                args.source_root.resolve(strict=True), args.target_dir.resolve(),
                target=args.target, builder=builder,
            )
            raw = json.dumps(document, ensure_ascii=False, allow_nan=False, indent=2) + "\n"
            write_text_atomic(args.output, raw, encoding="utf-8", newline="\n")
            print(hashlib.sha256(raw.encode("utf-8")).hexdigest())
        else:
            verify(
                args.receipt.read_bytes(), receipt_sha256=args.receipt_sha256,
                executable=_identity(args.probe),
            )
            print("native build receipt and executable verified; side evidence remains unsigned")
        return 0
    except (ValueError, OSError, KeyError, TypeError, provenance.ProvenanceError) as error:
        print(f"native build receipt refused: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
