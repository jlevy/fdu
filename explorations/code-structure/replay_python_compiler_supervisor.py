"""Replay immutable Python originals through the private Rust compiler supervisor.

Run with the selected CPython 3.12.13 and -I -B -S. Supply absolute executable paths,
their expected SHA-256 digests, named repository paths and a new output directory.
No checkout files are compiled and no missing object is fetched. The default scope
is all 2,257 registered originals; --corpus selects an explicitly smaller scope.
Encoding exclusions still travel as their exact original bytes. Operational failures
and malformed receipts remain unavailable, with partial evidence marked incomplete.

The pack uses bounded big-endian JSON metadata frames followed by original bytes;
the Rust test owns compilation transport. Executable digests are caller-supplied QA
pins, not proof of the binary's build provenance or of the complete Python runtime.
This driver supports POSIX process-group cleanup on Linux and macOS. It makes no
performance, peak-memory, native-extraction or public-provider claim.
"""

from __future__ import annotations

import argparse
import contextlib
import hashlib
import io
import json
import os
import re
import signal
import stat
import struct
import subprocess
import sys
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from dataclasses import dataclass
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))
from atomic_write import open_atomic, write_text_atomic
from compare_retained_python_corpus import COHORTS, file_hash
from python_compiler_admission import (
    COMPILER_PROFILE,
    compiler_admission,
    projection_encoding,
)
from qualify_captured_python_module_inventory import strict_json

SCHEMA = "fdu.python-compiler-supervisor-replay/1"
TEST = "graph::graph_python_worker::replay_compiler_verified_originals"
SOURCE_BYTES = 2 * 1024 * 1024
TREE_BYTES = 4 * 1024 * 1024
RECEIPT_BYTES = 16 * 1024 * 1024
HEX64 = re.compile(r"[0-9a-f]{64}\Z")
HEX40 = re.compile(r"[0-9a-f]{40}\Z")
ROOT = Path(__file__).resolve().parents[2]
PINS = {
    **{
        name: {
            key: pin[key] for key in ("commit", "inventory", "roots", "files", "bytes")
        }
        for name, pin in COHORTS.items()
    },
    "cpython": {
        "commit": "3bb231a6a5dc02b95658877318bf61501a7209e9",
        "inventory": "f8c75fe4587b81f021225a6fc506a6cee28561e8b5bab0ec58f73843c45b96b9",
        "roots": ["Lib"],
        "files": 1807,
        "bytes": 32621490,
    },
}
ROW_FIELDS = {
    "sequence",
    "source_bytes",
    "expected_status",
    "expected_sha256",
    "observed_status",
    "observed_sha256",
    "error_kind",
    "status_matches",
    "digest_matches",
}


class ReplayFault(Exception):
    """A redacted operational failure, kept separate from a source refusal."""

    def __init__(self, stage: str, code: str):
        self.stage, self.code = stage, code
        super().__init__(f"{stage}: {code}")


@dataclass(frozen=True)
class Settings:
    python: Path
    python_sha256: str
    test_binary: Path
    test_binary_sha256: str
    repositories: dict[str, Path]
    corpora: tuple[str, ...]
    output: Path
    timeout: float = 300


def stop(process: subprocess.Popen) -> None:
    with contextlib.suppress(ProcessLookupError):
        os.killpg(process.pid, signal.SIGKILL)
    process.wait(timeout=10)


def captured(
    command: list[str], *, env: dict | None = None, limit: int = TREE_BYTES
) -> bytes:
    """Bound both buffered output and the wait for a trusted local tool."""
    with (
        subprocess.Popen(
            command,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            env=env,
            start_new_session=True,
        ) as process,
        ThreadPoolExecutor(max_workers=1) as reader,
    ):
        future = reader.submit(process.stdout.read, limit + 1)
        try:
            result = future.result(timeout=20)
            if len(result) > limit:
                raise ReplayFault("local_tool", "output_limit")
            if process.wait(timeout=20) != 0:
                raise ReplayFault("local_tool", "nonzero_exit")
            return result
        except BaseException:
            stop(process)
            raise


def git_command(repo: Path, *arguments: str) -> list[str]:
    return [
        "git",
        "--no-replace-objects",
        "-c",
        "protocol.allow=never",
        "-c",
        "core.hooksPath=/dev/null",
        "-C",
        str(repo),
        *arguments,
    ]


def git_environment() -> dict:
    return {**os.environ, "GIT_NO_LAZY_FETCH": "1", "GIT_OPTIONAL_LOCKS": "0"}


def inventory(repo: Path, pin: dict) -> list[dict]:
    if not repo.is_dir():
        raise ReplayFault("inventory", "missing_repository")
    commit = (
        captured(
            git_command(repo, "rev-parse", "--verify", pin["commit"] + "^{commit}"),
            env=git_environment(),
            limit=256,
        )
        .decode("ascii")
        .strip()
    )
    if commit != pin["commit"] or not HEX40.fullmatch(commit):
        raise ReplayFault("inventory", "commit_identity")
    listing = captured(
        git_command(repo, "ls-tree", "-r", "-l", "-z", commit, "--", *pin["roots"]),
        env=git_environment(),
    )
    rows = []
    for item in listing.split(b"\0"):
        if not item:
            continue
        header, path = item.split(b"\t", 1)
        mode, kind, blob, size = header.split()
        if (
            kind != b"blob"
            or mode not in {b"100644", b"100755"}
            or not path.endswith(b".py")
        ):
            continue
        oid = blob.decode("ascii")
        length = int(size)
        if not HEX40.fullmatch(oid) or not 0 <= length <= SOURCE_BYTES:
            raise ReplayFault("inventory", "blob_identity_or_size")
        rows.append({"path": os.fsdecode(path), "git_blob": oid, "bytes": length})
    rows.sort(key=lambda row: row["path"])
    digest = hashlib.sha256(
        "".join(f"{row['git_blob']}\t{row['path']}\n" for row in rows).encode(
            "utf-8", errors="surrogateescape"
        )
    ).hexdigest()
    if (
        len(rows) != pin["files"]
        or len({row["path"] for row in rows}) != len(rows)
        or sum(row["bytes"] for row in rows) != pin["bytes"]
        or digest != pin["inventory"]
    ):
        raise ReplayFault("inventory", "registered_tree_differs")
    return rows


def exact(stream, length: int) -> bytes:
    result = bytearray()
    while len(result) < length:
        chunk = stream.read(length - len(result))
        if not chunk:
            raise ReplayFault("blob", "truncated_body")
        result.extend(chunk)
    return bytes(result)


def read_blob(process, row: dict) -> bytes:
    """Reject the announced size before allocation, then verify the Git object."""
    process.stdin.write(row["git_blob"].encode("ascii") + b"\n")
    process.stdin.flush()
    header = process.stdout.readline(256)
    fields = header.split()
    if not header.endswith(b"\n") or len(fields) != 3:
        raise ReplayFault("blob", "malformed_header")
    blob, kind, size = fields
    if (
        blob.decode("ascii") != row["git_blob"]
        or kind != b"blob"
        or int(size) != row["bytes"]
        or not 0 <= int(size) <= SOURCE_BYTES
    ):
        raise ReplayFault("blob", "identity_or_size")
    raw = exact(process.stdout, int(size))
    if exact(process.stdout, 1) != b"\n":
        raise ReplayFault("blob", "missing_separator")
    actual = hashlib.sha1(
        b"blob " + str(len(raw)).encode() + b"\0" + raw, usedforsecurity=False
    ).hexdigest()
    if actual != row["git_blob"]:
        raise ReplayFault("blob", "digest_differs")
    return raw


def frame(value: dict) -> bytes:
    payload = json.dumps(value, separators=(",", ":")).encode("utf-8")
    if not 0 < len(payload) <= 512:
        raise ReplayFault("pack", "metadata_limit")
    return struct.pack(">I", len(payload)) + payload


def observation(raw: bytes) -> tuple[dict, dict]:
    # Shared helpers retain diagnostic messages; this byte-identity receipt does not
    # publish source-bearing diagnostic text or execute the compiled code object.
    try:
        direct = compiler_admission(raw, "source.py")
    except Exception as error:  # noqa: BLE001 -- unexpected compiler failures stay unavailable
        direct = {"status": "unavailable", "kind": type(error).__name__}
    encoding = projection_encoding(raw)
    return (
        {key: value for key, value in direct.items() if key != "message"},
        {key: value for key, value in encoding.items() if key != "message"},
    )


def verify_runtime(settings: Settings) -> None:
    if os.name != "posix":
        raise ReplayFault("runtime", "posix_cleanup_required")
    if not settings.python.is_absolute() or not settings.test_binary.is_absolute():
        raise ReplayFault("runtime", "absolute_executable_required")
    if (
        sys.implementation.name != "cpython"
        or sys.version_info[:5] != (3, 12, 13, "final", 0)
        or not sys.flags.isolated
        or not sys.flags.no_site
        or not sys.flags.dont_write_bytecode
        or sys.flags.optimize != 0
        or sys.get_int_max_str_digits() != 4300
        or sys.int_info.default_max_str_digits != 4300
        or Path(sys.executable).resolve() != settings.python.resolve()
    ):
        raise ReplayFault("runtime", "run_selected_cpython_31213_with_I_B_S")
    for path, expected in [
        (settings.python, settings.python_sha256),
        (settings.test_binary, settings.test_binary_sha256),
    ]:
        if (
            not HEX64.fullmatch(expected)
            or not path.is_file()
            or file_hash(path) != expected
        ):
            raise ReplayFault("runtime", "executable_digest_differs")


def registered_controls() -> dict:
    path = (
        Path(__file__).resolve().parent
        / "native-frontends/python-cpython-lib-refusals.json"
    )
    data = strict_json(path.read_text(encoding="utf-8"))
    if data["source_commit"] != PINS["cpython"]["commit"]:
        raise ReplayFault("inventory", "refusal_registry_commit")
    rows = {(row["path"], row["git_blob"]): row["reason"] for row in data["refusals"]}
    if len(rows) != 20 or Counter(rows.values()) != {
        "compiler_refused": 17,
        "unsupported_encoding": 3,
    }:
        raise ReplayFault("inventory", "refusal_registry_shape")
    return rows


def write_pack(settings: Settings, report: dict, pins: dict) -> Path:
    inventories = []
    controls = registered_controls()
    for name in settings.corpora:
        if name not in settings.repositories:
            raise ReplayFault("inventory", "missing_repository_argument")
        repo = settings.repositories[name].resolve()
        entries = inventory(repo, pins[name])
        if name == "cpython" and not set(controls).issubset(
            {(row["path"], row["git_blob"]) for row in entries}
        ):
            raise ReplayFault("inventory", "missing_registered_refusal")
        inventories.append((name, repo, entries))
        report["inventories"].append(
            {"corpus": name, "repository": str(repo), **pins[name]}
        )
    count = sum(len(rows) for _, _, rows in inventories)
    pack = settings.output / "originals.pack"
    with open_atomic(pack, "xb") as output:
        output.write(frame({"schema": SCHEMA, "cases": count}))
        for name, repo, entries in inventories:
            with (
                subprocess.Popen(
                    git_command(repo, "cat-file", "--batch"),
                    stdin=subprocess.PIPE,
                    stdout=subprocess.PIPE,
                    stderr=subprocess.DEVNULL,
                    env=git_environment(),
                    start_new_session=True,
                ) as process,
                ThreadPoolExecutor(max_workers=1) as reader,
            ):
                try:
                    for entry in entries:
                        raw = reader.submit(read_blob, process, entry).result(
                            timeout=20
                        )
                        direct, encoding = observation(raw)
                        sequence = len(report["files"]) + 1
                        sha256 = hashlib.sha256(raw).hexdigest()
                        reason = (
                            controls.get((entry["path"], entry["git_blob"]))
                            if name == "cpython"
                            else None
                        )
                        expected = (
                            "refused" if reason == "compiler_refused" else "accepted"
                        )
                        mismatches = []
                        if direct["status"] not in {expected, "unavailable"}:
                            mismatches.append("registered_compiler_status")
                        if (encoding["status"] == "excluded") != (
                            reason == "unsupported_encoding"
                        ):
                            mismatches.append("registered_encoding_exclusion")
                        row = {
                            "sequence": sequence,
                            "corpus": name,
                            **entry,
                            "sha256": sha256,
                            "direct": direct,
                            "projection_encoding": encoding,
                            "registered_status": expected,
                            "rust": None,
                            "mismatches": mismatches,
                        }
                        report["files"].append(row)
                        if direct["status"] == "unavailable":
                            continue
                        output.write(
                            frame(
                                {
                                    "sequence": sequence,
                                    "source_bytes": len(raw),
                                    "source_sha256": sha256,
                                    "status": direct["status"],
                                }
                            )
                        )
                        output.write(raw)
                    process.stdin.close()
                    if process.wait(timeout=20) != 0:
                        raise ReplayFault("blob", "git_exit")
                except BaseException:
                    stop(process)
                    raise
        if any(row["direct"]["status"] == "unavailable" for row in report["files"]):
            raise ReplayFault("direct_compile", "unavailable_no_pack_published")
    return pack


def invoke_rust(settings: Settings, pack: Path, report: dict) -> tuple[Path, int]:
    receipt = settings.output / "rust-receipts.jsonl"
    command = [
        str(settings.test_binary),
        TEST,
        "--exact",
        "--ignored",
        "--test-threads=1",
    ]
    environment = {
        **os.environ,
        "FDU_QA_CPYTHON312": str(settings.python),
        "FDU_QA_COMPILER_PACK": str(pack),
        "FDU_QA_COMPILER_RECEIPTS": str(receipt),
    }
    report["rust_command"] = command
    with (
        open_atomic(settings.output / "rust.log", "xb") as log,
        subprocess.Popen(
            command,
            env=environment,
            stdout=log,
            stderr=subprocess.STDOUT,
            start_new_session=True,
        ) as process,
    ):
        try:
            code = process.wait(timeout=settings.timeout)
        except subprocess.TimeoutExpired:
            stop(process)
            report["rust_exit_code"] = process.returncode
            # Finish the atomic log even when the operation is unavailable.
            code = None
        except BaseException:
            stop(process)
            raise
    if code is None:
        raise ReplayFault("rust", "timeout")
    report["rust_exit_code"] = code
    if (settings.output / "rust.log").stat().st_size > TREE_BYTES:
        raise ReplayFault("rust", "log_limit")
    return receipt, code


def receipt_json(line: bytes):
    try:
        return strict_json(line.decode("utf-8"))
    except (UnicodeError, ValueError) as error:
        raise ReplayFault("rust_receipts", "invalid_json") from error


def read_receipt(path: Path) -> bytes:
    try:
        with open(
            path,
            "rb",
            opener=lambda name, _: os.open(name, os.O_RDONLY | os.O_NONBLOCK),
        ) as source:
            if not stat.S_ISREG(os.fstat(source.fileno()).st_mode):
                raise ReplayFault("rust_receipts", "not_regular_file")
            raw = source.read(RECEIPT_BYTES + 1)
    except FileNotFoundError as error:
        raise ReplayFault("rust_receipts", "missing") from error
    if len(raw) > RECEIPT_BYTES:
        raise ReplayFault("rust_receipts", "file_limit")
    return raw


def check_receipts(raw: bytes, rows: list[dict], exit_code: int) -> dict:
    mismatch_count = 0
    with io.BytesIO(raw) as source:
        for original in rows:
            line = source.readline(2049)
            if len(line) > 2048 or not line.endswith(b"\n"):
                raise ReplayFault("rust_receipts", "line_limit_or_truncation")
            value = receipt_json(line)
            if not isinstance(value, dict) or set(value) != ROW_FIELDS:
                raise ReplayFault("rust_receipts", "row_fields")
            expected = {
                "sequence": original["sequence"],
                "source_bytes": original["bytes"],
                "expected_status": original["direct"]["status"],
                "expected_sha256": original["sha256"],
            }
            if (
                any(value[key] != wanted for key, wanted in expected.items())
                or type(value["sequence"]) is not int
                or type(value["source_bytes"]) is not int
            ):
                raise ReplayFault("rust_receipts", "request_identity")
            observed, digest, error = (
                value["observed_status"],
                value["observed_sha256"],
                value["error_kind"],
            )
            if observed is None:
                valid = (
                    digest is None and isinstance(error, str) and 0 < len(error) <= 64
                )
            else:
                valid = (
                    observed in {"accepted", "refused", "unavailable"}
                    and error is None
                    and isinstance(digest, str)
                    and HEX64.fullmatch(digest)
                )
            if not valid:
                raise ReplayFault("rust_receipts", "outcome_envelope")
            status_matches = observed == original["direct"]["status"]
            digest_matches = digest == original["sha256"]
            if (
                type(value["status_matches"]) is not bool
                or type(value["digest_matches"]) is not bool
                or value["status_matches"] != status_matches
                or value["digest_matches"] != digest_matches
            ):
                raise ReplayFault("rust_receipts", "incoherent_match_flags")
            original["rust"] = value
            if not status_matches or not digest_matches:
                original["mismatches"].append("rust_outcome_or_digest")
                mismatch_count += 1
        line = source.readline(2049)
        if len(line) > 2048 or not line.endswith(b"\n"):
            raise ReplayFault("rust_receipts", "completion_truncated")
        completion = receipt_json(line)
        expected = {
            "schema": SCHEMA,
            "complete": True,
            "cases": len(rows),
            "mismatches": mismatch_count,
        }
        if (
            not isinstance(completion, dict)
            or set(completion) != {*expected, "launches"}
            or any(completion[key] != value for key, value in expected.items())
            or type(completion["complete"]) is not bool
            or type(completion["cases"]) is not int
            or type(completion["mismatches"]) is not int
            or type(completion["launches"]) is not int
            or not 1 <= completion["launches"] <= 3
            or source.read(1)
        ):
            raise ReplayFault("rust_receipts", "completion_identity")
        if (exit_code == 0) != (mismatch_count == 0):
            raise ReplayFault("rust_receipts", "exit_status_disagrees")
    return completion


def summary(rows: list[dict]) -> dict:
    return {
        "files": len(rows),
        "bytes": sum(row["bytes"] for row in rows),
        "direct": dict(Counter(row["direct"]["status"] for row in rows)),
        "projection_encoding": dict(
            Counter(row["projection_encoding"]["status"] for row in rows)
        ),
        "rust": dict(
            Counter(
                row["rust"]["observed_status"] if row["rust"] else "unobserved"
                for row in rows
            )
        ),
        "mismatching_files": sum(bool(row["mismatches"]) for row in rows),
    }


def run(settings: Settings, *, pins: dict | None = None) -> tuple[int, dict]:
    pins = PINS if pins is None else pins
    settings.output.mkdir(parents=True, exist_ok=False)
    report = {
        "schema": SCHEMA,
        "complete": False,
        "status": "unavailable",
        "selected_corpora": list(settings.corpora),
        "requested_repositories": {
            name: str(path.resolve()) for name, path in settings.repositories.items()
        },
        "source_pins": {name: pins[name] for name in settings.corpora},
        "selected_executables": {
            "python": {"path": str(settings.python), "sha256": settings.python_sha256},
            "test_binary": {
                "path": str(settings.test_binary),
                "sha256": settings.test_binary_sha256,
            },
        },
        "inventories": [],
        "files": [],
        "compiler_profile": COMPILER_PROFILE,
        "int_max_str_digits": 4300,
        "qualification_scope": "compile admission and original-byte Rust transport only",
    }
    watched, before = [], {}
    pack, pack_sha = None, None
    receipt = settings.output / "rust-receipts.jsonl"
    received_sha = None
    try:
        verify_runtime(settings)
        watched = [
            settings.python,
            settings.test_binary,
            Path(__file__).resolve(),
            ROOT / "scripts/atomic_write.py",
            Path(__file__).with_name("python_compiler_admission.py"),
            Path(__file__).with_name("compare_retained_python_corpus.py"),
            Path(__file__).with_name("qualify_captured_python_module_inventory.py"),
            Path(__file__).parent / "native-frontends/python-cpython-lib-refusals.json",
        ]
        before = {str(path): file_hash(path) for path in watched}
        report["provenance"] = {
            "before": before,
            "python": str(settings.python),
            "test_binary": str(settings.test_binary),
            "binary_build_provenance": "caller must retain independently",
        }
        if (
            before[str(settings.python)] != settings.python_sha256
            or before[str(settings.test_binary)] != settings.test_binary_sha256
        ):
            raise ReplayFault("provenance", "changed_before_selection")
        listed = captured(
            [str(settings.test_binary), TEST, "--exact", "--list"], limit=65536
        )
        if listed.decode("utf-8").splitlines().count(f"{TEST}: test") != 1:
            raise ReplayFault("runtime", "missing_exact_rust_test")
        if any(file_hash(path) != before[str(path)] for path in watched):
            raise ReplayFault("provenance", "changed_during_selection")
        pack = write_pack(settings, report, pins)
        pack_sha = file_hash(pack)
        report["pack"] = {"sha256": pack_sha, "bytes": pack.stat().st_size}
        if any(file_hash(path) != before[str(path)] for path in watched):
            raise ReplayFault("provenance", "changed_before_rust")
        receipt, code = invoke_rust(settings, pack, report)
        raw = read_receipt(receipt)
        received_sha = hashlib.sha256(raw).hexdigest()
        report["rust_completion"] = check_receipts(raw, report["files"], code)
        report["receipt_sha256"] = received_sha
        del raw
        report["complete"] = True
        unavailable = any(
            row["rust"]["observed_status"] in {None, "unavailable"}
            for row in report["files"]
        )
        mismatches = any(row["mismatches"] for row in report["files"])
        report["status"] = (
            "unavailable" if unavailable else "mismatch" if mismatches else "exact"
        )
    except ReplayFault as error:
        report["fault"] = {"stage": error.stage, "code": error.code}
    except Exception as error:  # noqa: BLE001 -- retain unexpected operational failure without source text
        report["fault"] = {"stage": "operation", "code": type(error).__name__}
    finally:
        if before:
            after = {}
            for path in watched:
                try:
                    after[str(path)] = file_hash(path)
                except OSError:
                    after[str(path)] = None
            report["provenance"]["after"] = after
            try:
                pack_changed = pack_sha is not None and file_hash(pack) != pack_sha
            except OSError:
                pack_changed = True
            if before != after or pack_changed:
                fault = {"stage": "provenance", "code": "changed_during_replay"}
                if "fault" in report:
                    report.setdefault("additional_faults", []).append(fault)
                else:
                    report["fault"] = fault
                report["complete"], report["status"] = False, "unavailable"
    report["artifacts"] = {}
    for name in ("originals.pack", "rust.log"):
        path = settings.output / name
        if path.is_file():
            report["artifacts"][name] = {
                "bytes": path.stat().st_size,
                "sha256": file_hash(path),
            }
    retained_sha = None
    try:
        retained = read_receipt(receipt)
    except ReplayFault as error:
        if error.code != "missing":
            report["receipt_artifact_fault"] = error.code
    except OSError as error:
        report["receipt_artifact_fault"] = type(error).__name__
    else:
        retained_sha = hashlib.sha256(retained).hexdigest()
        report["artifacts"][receipt.name] = {
            "bytes": len(retained),
            "sha256": retained_sha,
        }
    if received_sha is not None and retained_sha != received_sha:
        fault = {"stage": "rust_receipts", "code": "changed_after_read"}
        if "fault" in report:
            report.setdefault("additional_faults", []).append(fault)
        else:
            report["fault"] = fault
        report["complete"], report["status"] = False, "unavailable"
    report["qualified"] = report["complete"] and report["status"] == "exact"
    report["summary"] = summary(report["files"])
    report["by_corpus"] = {
        name: summary([row for row in report["files"] if row["corpus"] == name])
        for name in settings.corpora
    }
    report["all_registered_originals"] = (
        report["complete"]
        and set(settings.corpora) == set(PINS)
        and len(report["files"]) == 2257
    )
    write_text_atomic(
        settings.output / "report.json",
        json.dumps(report, indent=2) + "\n",
        encoding="utf-8",
    )
    write_text_atomic(
        settings.output / "encoding-exclusions.json",
        json.dumps(
            {
                "files": [
                    row
                    for row in report["files"]
                    if row["projection_encoding"]["status"] == "excluded"
                ]
            },
            indent=2,
        )
        + "\n",
        encoding="utf-8",
    )
    return {"exact": 0, "mismatch": 1, "unavailable": 2}[report["status"]], report


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--python", type=Path, required=True)
    parser.add_argument("--python-sha256", required=True)
    parser.add_argument("--test-binary", type=Path, required=True)
    parser.add_argument("--test-binary-sha256", required=True)
    parser.add_argument("--repo", action="append", default=[], metavar="NAME=PATH")
    parser.add_argument("--corpus", choices=PINS, action="append")
    parser.add_argument("--output", type=Path, required=True)
    parser.add_argument(
        "--timeout",
        type=float,
        default=300,
        help="whole Rust replay deadline in seconds",
    )
    args = parser.parse_args()
    repositories = {}
    for value in args.repo:
        name, separator, path = value.partition("=")
        if not separator or name not in PINS or not path or name in repositories:
            parser.error("--repo requires each selected NAME=PATH exactly once")
        repositories[name] = Path(path)
    corpora = tuple(args.corpus or PINS)
    if len(set(corpora)) != len(corpora) or not 0 < args.timeout <= 3600:
        parser.error("choose distinct corpora and a finite timeout in (0, 3600]")
    settings = Settings(
        args.python,
        args.python_sha256,
        args.test_binary,
        args.test_binary_sha256,
        repositories,
        corpora,
        args.output.resolve(),
        args.timeout,
    )
    try:
        code, report = run(settings)
    except OSError as error:
        print(
            json.dumps(
                {
                    "complete": False,
                    "status": "unavailable",
                    "fault": type(error).__name__,
                }
            )
        )
        return 2
    print(
        json.dumps(
            {
                key: report[key]
                for key in (
                    "complete",
                    "qualified",
                    "status",
                    "summary",
                    "all_registered_originals",
                )
            }
        )
    )
    return code


if __name__ == "__main__":
    raise SystemExit(main())
