"""Private exact capture for compare_tools' optional observation sink."""

from __future__ import annotations

import errno
import gzip
import hashlib
import json
import os
import re
import stat
from collections.abc import Iterator, Mapping
from contextlib import ExitStack, suppress
from pathlib import Path
from typing import Any

from benchmarks.atomic_write import open_private_atomic_at

SCHEMA = "fdu.tool-observations/1"
IDENTITY_FIELDS = ("pair", "tool", "ordinal", "warmup", "phase")
OUTPUT_CHUNK_BYTES = 128 * 1024


class ObservationError(ValueError):
    """The requested capture cannot retain a valid private observation."""


def sha256(raw: bytes) -> str:
    return hashlib.sha256(raw).hexdigest()


def json_bytes(value: Any) -> bytes:
    return (json.dumps(value, sort_keys=True, allow_nan=False) + "\n").encode()


def exclusive_write(directory_fd: int, name: str, raw: bytes) -> None:
    with open_private_atomic_at(directory_fd, name) as handle:
        handle.write(raw)


def output_chunks(data: bytes) -> Iterator[memoryview]:
    view = memoryview(data)
    for offset in range(0, len(view), OUTPUT_CHUNK_BYTES):
        yield view[offset : offset + OUTPUT_CHUNK_BYTES]


def verify_blob(directory_fd: int, blob: dict[str, Any], original: bytes) -> None:
    digest = blob["sha256"]
    size = blob["bytes"]
    if not isinstance(digest, str) or re.fullmatch(r"[0-9a-f]{64}", digest) is None:
        raise ObservationError("invalid blob digest")
    if type(size) is not int or size < 0:
        raise ObservationError("invalid original blob size")
    expected = f"blobs/{digest}.gz"
    if blob["path"] != expected:
        raise ObservationError("blob reference disagrees with its content address")
    if size != len(original):
        raise ObservationError("retained output differs from its original byte size")
    descriptor = os.open(
        f"{digest}.gz", os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=directory_fd
    )
    try:
        metadata = os.fstat(descriptor)
        if not stat.S_ISREG(metadata.st_mode) or not private_owner(metadata):
            raise ObservationError("retained output must be a private regular file")
        with (
            os.fdopen(descriptor, "rb", closefd=False) as compressed,
            gzip.GzipFile(fileobj=compressed, mode="rb") as source,
        ):
            for chunk in output_chunks(original):
                if source.read(len(chunk)) != bytes(chunk):
                    raise ObservationError("retained output differs from its original bytes")
            if source.read(1):
                raise ObservationError("retained output differs from its original byte size")
    finally:
        os.close(descriptor)


def anchored_private_storage_available() -> bool:
    required = {os.open, os.mkdir, os.link, os.stat, os.unlink}
    return (
        required <= os.supports_dir_fd
        and {os.link, os.stat} <= os.supports_follow_symlinks
        and all(
            hasattr(os, name) for name in ("O_DIRECTORY", "O_NOFOLLOW", "O_NONBLOCK", "geteuid")
        )
    )


def private_owner(metadata: os.stat_result) -> bool:
    return metadata.st_uid == os.geteuid() and not stat.S_IMODE(metadata.st_mode) & 0o077


def open_private_directory(
    closers: ExitStack, path: str | Path, *, parent_fd: int | None = None
) -> int:
    descriptor = os.open(path, os.O_RDONLY | os.O_DIRECTORY | os.O_NOFOLLOW, dir_fd=parent_fd)
    closers.callback(os.close, descriptor)
    if not private_owner(os.fstat(descriptor)):
        raise ObservationError("observation storage must be private to the capturing user")
    return descriptor


class ObservationStore:
    """Keep raw bytes and counters separate from the public redacted measurement."""

    def __init__(self, root: Path) -> None:
        if not anchored_private_storage_available():
            raise OSError(
                errno.ENOTSUP,
                "private observation capture needs directory-relative I/O",
            )
        self.root = root.absolute()
        with ExitStack() as parent_closer, ExitStack() as closers:
            parent_fd = os.open(self.root.parent, os.O_RDONLY | os.O_DIRECTORY)
            parent_closer.callback(os.close, parent_fd)
            os.mkdir(self.root.name, mode=0o700, dir_fd=parent_fd)
            self._root_fd = open_private_directory(closers, self.root.name, parent_fd=parent_fd)
            os.mkdir("blobs", mode=0o700, dir_fd=self._root_fd)
            os.mkdir("records", mode=0o700, dir_fd=self._root_fd)
            self._blobs_fd = open_private_directory(closers, "blobs", parent_fd=self._root_fd)
            self._records_fd = open_private_directory(closers, "records", parent_fd=self._root_fd)
            self._verify_directories()
            self._closers = closers.pop_all()
        self.identities: dict[tuple[Any, ...], None] = {}
        self.records: list[dict[str, Any]] = []
        self.closed = False

    def close(self) -> None:
        self.closed = True
        self._closers.close()

    def _verify_directories(self) -> None:
        for path, descriptor in (
            (self.root, self._root_fd),
            (self.root / "records", self._records_fd),
            (self.root / "blobs", self._blobs_fd),
        ):
            visible = path.lstat()
            opened = os.fstat(descriptor)
            if (
                not stat.S_ISDIR(visible.st_mode)
                or (visible.st_dev, visible.st_ino) != (opened.st_dev, opened.st_ino)
                or not private_owner(visible)
            ):
                raise ObservationError("private observation directory changed during capture")

    def _retain(self, data: bytes) -> dict[str, Any]:
        digest = sha256(data)
        reference = {"path": f"blobs/{digest}.gz", "sha256": digest, "bytes": len(data)}
        try:
            # Reserve the content address before compression. Repeated graph
            # outputs reuse their blob, and new blobs stream into the atomic file.
            with (
                open_private_atomic_at(self._blobs_fd, f"{digest}.gz") as output,
                gzip.GzipFile(
                    filename="", mode="wb", fileobj=output, compresslevel=4, mtime=0
                ) as compressed,
            ):
                for chunk in output_chunks(data):
                    compressed.write(chunk)
        except FileExistsError:
            verify_blob(self._blobs_fd, reference, data)
        return reference

    def __call__(self, context: Mapping[str, Any], result: Mapping[str, Any]) -> None:
        if self.closed:
            raise ObservationError("cannot add observations after closing the capture")
        self._verify_directories()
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
            raise ObservationError("invalid observation identity")
        if identity in self.identities:
            raise ObservationError("duplicate setup or timed observation")
        raw = dict(result["raw_observation"])
        stderr = raw.pop("stderr")
        stdout = result["stdout"]
        if not isinstance(stdout, bytes) or not isinstance(stderr, bytes):
            raise ObservationError("expected original child output bytes")
        if stderr.decode("utf-8", errors="replace") != result["stderr"]:
            raise ObservationError("exact and decoded stderr disagree")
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
        name = f"{len(self.records):06d}.json"
        path = f"records/{name}"
        exclusive_write(self._records_fd, name, payload)
        self._verify_directories()
        self.records.append({"path": path, "sha256": sha256(payload), "bytes": len(payload)})
        self.identities[identity] = None

    def seal(self, measurement: Path) -> Path:
        if self.closed or not self.records:
            raise ObservationError("expected an unsealed run with observations")
        self._verify_directories()
        raw = measurement.read_bytes()
        document = json.loads(raw)
        if document["schema"] != "fdu-tool-comparison-v3":
            raise ObservationError("expected a tool-comparison measurement")
        expected = []
        for sample in document["samples"]:
            common = tuple(sample[key] for key in IDENTITY_FIELDS[:-1])
            if document["tools"][sample["tool"]].get("setup_command"):
                expected.append((*common, "setup"))
            expected.append((*common, "timed"))
        if list(self.identities) != expected:
            raise ObservationError("the comparison and retained observation order differ")
        manifest = self.root / "manifest.json"
        exclusive_write(
            self._root_fd,
            manifest.name,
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
        try:
            self._verify_directories()
        except (OSError, ObservationError):
            with suppress(FileNotFoundError):
                os.unlink(manifest.name, dir_fd=self._root_fd)
            raise
        self.close()
        return manifest
