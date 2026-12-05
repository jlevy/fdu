"""Private exact capture for compare_tools' optional observation sink."""

from __future__ import annotations

import gzip
import hashlib
import json
import re
from collections.abc import Iterator, Mapping
from pathlib import Path
from typing import Any

from benchmarks.atomic_write import open_atomic

SCHEMA = "fdu.tool-observations/1"
IDENTITY_FIELDS = ("pair", "tool", "ordinal", "warmup", "phase")
OUTPUT_CHUNK_BYTES = 128 * 1024


def sha256(raw: bytes) -> str:
    return hashlib.sha256(raw).hexdigest()


def json_bytes(value: Any) -> bytes:
    return (json.dumps(value, sort_keys=True, allow_nan=False) + "\n").encode()


def exclusive_write(path: Path, raw: bytes) -> None:
    with open_atomic(path, "xb") as handle:
        handle.write(raw)


def output_chunks(data: bytes) -> Iterator[memoryview]:
    view = memoryview(data)
    for offset in range(0, len(view), OUTPUT_CHUNK_BYTES):
        yield view[offset : offset + OUTPUT_CHUNK_BYTES]


def verify_blob(root: Path, blob: dict[str, Any], original: bytes) -> None:
    digest = blob["sha256"]
    size = blob["bytes"]
    if not isinstance(digest, str) or re.fullmatch(r"[0-9a-f]{64}", digest) is None:
        raise ValueError("invalid blob digest")
    if type(size) is not int or size < 0:
        raise ValueError("invalid original blob size")
    expected = f"blobs/{digest}.gz"
    if blob["path"] != expected:
        raise ValueError("blob reference disagrees with its content address")
    if (root / "blobs").is_symlink() or (root / expected).is_symlink():
        raise ValueError("a retained blob must be stored inside the evidence directory")
    if size != len(original):
        raise ValueError("retained output differs from its original byte size")
    with gzip.open(root / expected, "rb") as source:
        for chunk in output_chunks(original):
            # Compare bytes on both sides to use Python's native bulk equality.
            if source.read(len(chunk)) != bytes(chunk):
                raise ValueError("retained output differs from its original bytes")
        if source.read(1):
            raise ValueError("retained output differs from its original byte size")


class ObservationStore:
    """Keep raw bytes and counters separate from the public redacted measurement."""

    def __init__(self, root: Path) -> None:
        root.mkdir(mode=0o700)
        (root / "blobs").mkdir()
        (root / "records").mkdir()
        self.root = root
        self.identities: dict[tuple[Any, ...], None] = {}
        self.records: list[dict[str, Any]] = []
        self.finished = False

    def _retain(self, data: bytes) -> dict[str, Any]:
        digest = sha256(data)
        reference = {"path": f"blobs/{digest}.gz", "sha256": digest, "bytes": len(data)}
        destination = self.root / reference["path"]
        try:
            # Reserve the content address before compression. Repeated graph
            # outputs reuse their blob, and new blobs stream into the atomic file.
            with open_atomic(destination, "xb") as output:
                with gzip.GzipFile(
                    filename="", mode="wb", fileobj=output, compresslevel=4, mtime=0
                ) as compressed:
                    for chunk in output_chunks(data):
                        compressed.write(chunk)
        except FileExistsError:
            verify_blob(self.root, reference, data)
        return reference

    def __call__(self, context: Mapping[str, Any], result: Mapping[str, Any]) -> None:
        if self.finished:
            raise ValueError("cannot add observations after sealing the measurement")
        identity = tuple(context[key] for key in IDENTITY_FIELDS)
        pair, tool, ordinal, warmup, phase = identity
        if not (
            isinstance(pair, str)
            and pair
            and isinstance(tool, str)
            and tool
            and type(ordinal) is int
            and type(warmup) is bool
            and warmup == (ordinal < 0)
            and phase in ("setup", "timed")
        ):
            raise ValueError("invalid observation identity")
        if identity in self.identities:
            raise ValueError("duplicate setup or timed observation")
        raw = dict(result["raw_observation"])
        stderr = raw.pop("stderr")
        stdout = result["stdout"]
        if not isinstance(stdout, bytes) or not isinstance(stderr, bytes):
            raise ValueError("expected original child output bytes")
        if stderr.decode("utf-8", errors="replace") != result["stderr"]:
            raise ValueError("exact and decoded stderr disagree")
        resources = {
            key: value
            for key, value in result.items()
            if key not in ("stdout", "stderr", "raw_observation")
        }
        observation = {
            "context": dict(context),
            "result": resources,
            "raw_observation": raw,
            "stdout": self._retain(stdout),
            "stderr": self._retain(stderr),
        }
        payload = json_bytes(observation)
        path = f"records/{len(self.records):06d}.json"
        exclusive_write(self.root / path, payload)
        self.records.append(
            {"path": path, "sha256": sha256(payload), "bytes": len(payload)}
        )
        self.identities[identity] = None

    def seal(self, measurement: Path) -> Path:
        if self.finished or not self.records:
            raise ValueError("expected an unsealed run with observations")
        raw = measurement.read_bytes()
        document = json.loads(raw)
        if document["schema"] != "fdu-tool-comparison-v3":
            raise ValueError("expected a tool-comparison measurement")
        expected = []
        for sample in document["samples"]:
            common = tuple(sample[key] for key in IDENTITY_FIELDS[:-1])
            if document["tools"][sample["tool"]].get("setup_command"):
                expected.append((*common, "setup"))
            expected.append((*common, "timed"))
        if list(self.identities) != expected:
            raise ValueError("the comparison and retained observation order differ")
        manifest = self.root / "manifest.json"
        exclusive_write(
            manifest,
            json_bytes(
                {
                    "schema": SCHEMA,
                    "retention": "private original process output and environment",
                    "measurement": {
                        "sha256": sha256(raw),
                        "bytes": len(raw),
                        "observations": len(expected),
                    },
                    "records": self.records,
                }
            ),
        )
        self.finished = True
        return manifest
