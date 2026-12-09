from __future__ import annotations

import gzip
import json
import os
import random
import stat
import tempfile
import tracemalloc
import unittest
from pathlib import Path
from unittest.mock import patch

from benchmarks.realtree import tool_observations
from benchmarks.realtree.tool_observations import (
    ObservationError,
    ObservationStore,
    anchored_private_storage_available,
    json_bytes,
    sha256,
    verify_blob,
)


def sample(phase: str = "timed", ordinal: int = 0) -> dict:
    return {
        "pair": "new",
        "tool": "old",
        "ordinal": ordinal,
        "warmup": ordinal < 0,
        "phase": phase,
    }


def result(stderr: bytes = b"error\xff") -> dict:
    return {
        "stdout": b"graph\n",
        "stderr": stderr.decode("utf-8", errors="replace"),
        "raw_observation": {
            "stderr": stderr,
            "environment": {"LANG": "C"},
            "cwd": "/example/private",
            "wait4": {"rusage": {"ru_maxrss": 48}},
        },
        "exit_code": 2,
        "timed_out": False,
        "wall_ns": 200,
        "resources": {"peak_rss_bytes": None, "user_cpu_ns": 60},
    }


@unittest.skipUnless(anchored_private_storage_available(), "private capture needs anchored I/O")
class ObservationStoreTest(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.store = ObservationStore(self.root / "observations")
        self.addCleanup(self.store.close)

    def run_receipt(self, **tool):
        path = self.root / "run.json"
        path.write_bytes(
            json_bytes(
                {
                    "schema": "fdu-tool-comparison-v3",
                    "samples": [sample()],
                    "tools": {"old": tool},
                }
            )
        )
        return path

    def test_retains_exact_bytes_and_raw_counters_for_failed_work(self):
        self.store(sample("setup"), result(b""))
        self.store(sample(), result())
        run = self.run_receipt(setup_command=["setup"])
        manifest = json.loads(self.store.seal(run).read_bytes())
        self.assertEqual(manifest["measurement"]["sha256"], sha256(run.read_bytes()))
        self.assertEqual(manifest["measurement"]["observations"], 2)
        path = self.store.root / manifest["records"][1]["path"]
        record = json.loads(path.read_bytes())
        for label, original in (("stderr", b"error\xff"), ("stdout", b"graph\n")):
            blob = self.store.root / record[label]["path"]
            self.assertEqual(gzip.decompress(blob.read_bytes()), original)
            self.assertEqual(stat.S_IMODE(blob.stat().st_mode), 0o600)
        self.assertEqual(record["result"]["exit_code"], 2)
        self.assertIsNone(record["result"]["resources"]["peak_rss_bytes"])
        self.assertEqual(record["raw_observation"]["wait4"]["rusage"]["ru_maxrss"], 48)
        self.assertEqual(len(list((self.store.root / "blobs").iterdir())), 3)

    def test_rejects_duplicate_and_missing_setup(self):
        self.store(sample(), result())
        with self.assertRaisesRegex(ValueError, "duplicate"):
            self.store(sample(), result())
        with self.assertRaisesRegex(ValueError, "order differ"):
            self.store.seal(self.run_receipt(setup_command=["setup"]))

    def test_rejects_changed_gzip_and_malformed_reference(self):
        self.store(sample(), result())
        record = json.loads((self.store.root / self.store.records[0]["path"]).read_bytes())
        with self.assertRaisesRegex(ValueError, "content address"):
            verify_blob(
                self.store._blobs_fd,
                {**record["stdout"], "path": "../unrelated"},
                b"graph\n",
            )
        (self.store.root / record["stdout"]["path"]).write_bytes(gzip.compress(b"forged"))
        with self.assertRaisesRegex(ValueError, "differs from its original bytes"):
            verify_blob(self.store._blobs_fd, record["stdout"], b"graph\n")

    def test_replaced_directory_refuses_capture(self):
        redirected = self.root / "redirected"
        redirected.mkdir()
        records = self.store.root / "records"
        records.rename(self.store.root / "moved-records")
        records.symlink_to(redirected, target_is_directory=True)
        with self.assertRaisesRegex(ValueError, "directory changed"):
            self.store(sample(), result())
        self.assertEqual(list(redirected.iterdir()), [])

    def test_replaced_blob_directory_during_capture_cannot_direct_writes(self):
        redirected = self.root / "redirected"
        redirected.mkdir()
        blobs = self.store.root / "blobs"
        moved = self.store.root / "moved-blobs"
        retain = self.store._retain

        def replace_then_retain(data):
            if not moved.exists():
                blobs.rename(moved)
                blobs.symlink_to(redirected, target_is_directory=True)
            return retain(data)

        with (
            patch.object(self.store, "_retain", side_effect=replace_then_retain),
            self.assertRaisesRegex(ValueError, "directory changed"),
        ):
            self.store(sample(), result())
        self.assertEqual(list(redirected.iterdir()), [])
        self.assertEqual(len(list(moved.iterdir())), 2)
        self.assertFalse((self.store.root / "manifest.json").exists())

    def test_existing_content_address_requires_a_private_regular_file(self):
        digest = sha256(b"graph\n")
        target = self.store.root / "blobs" / (digest + ".gz")
        os.mkfifo(target, 0o600)
        with self.assertRaisesRegex(ValueError, "private regular file"):
            self.store(sample(), result())
        target.unlink()
        target.mkdir(mode=0o700)
        with self.assertRaisesRegex(ValueError, "private regular file"):
            self.store(sample(), result())
        target.rmdir()
        target.write_bytes(gzip.compress(b"graph\n"))
        target.chmod(0o644)
        with self.assertRaisesRegex(ValueError, "private regular file"):
            self.store(sample(), result())
        self.assertEqual(list((self.store.root / "records").iterdir()), [])
        target.chmod(0o600)
        self.store(sample(), result())

    def test_private_permissions_and_replaced_root_refuse_sealing(self):
        self.store(sample(), result())
        record = self.store.root / self.store.records[0]["path"]
        self.assertEqual(stat.S_IMODE(record.stat().st_mode), 0o600)
        target = self.root / "target"
        target.mkdir()
        self.store.root.rename(self.root / "renamed")
        self.store.root.symlink_to(target, target_is_directory=True)
        with self.assertRaisesRegex(ValueError, "directory changed"):
            self.store.seal(self.run_receipt())
        self.assertEqual(list(target.iterdir()), [])

    def test_replaced_root_at_publication_does_not_leave_a_manifest(self):
        self.store(sample(), result())
        target = self.root / "target"
        target.mkdir()
        moved = self.root / "moved-capture"
        publish = tool_observations.exclusive_write

        def replace_then_publish(directory_fd, name, data):
            self.store.root.rename(moved)
            self.store.root.symlink_to(target, target_is_directory=True)
            publish(directory_fd, name, data)

        with (
            patch.object(tool_observations, "exclusive_write", replace_then_publish),
            self.assertRaisesRegex(ValueError, "directory changed"),
        ):
            self.store.seal(self.run_receipt())
        self.assertFalse((moved / "manifest.json").exists())
        self.assertEqual(list(target.iterdir()), [])

    def test_rollback_suppresses_missing_manifest_and_preserves_original_error(self):
        self.store(sample(), result())
        target = self.root / "target"
        target.mkdir()
        moved = self.root / "moved-capture"
        publish = tool_observations.exclusive_write

        def replace_publish_then_remove_manifest(directory_fd, name, data):
            self.store.root.rename(moved)
            self.store.root.symlink_to(target, target_is_directory=True)
            publish(directory_fd, name, data)
            (moved / name).unlink()

        with (
            patch.object(
                tool_observations, "exclusive_write", replace_publish_then_remove_manifest
            ),
            self.assertRaisesRegex(ObservationError, "directory changed"),
        ):
            self.store.seal(self.run_receipt())
        self.assertFalse((moved / "manifest.json").exists())
        self.assertEqual(list(target.iterdir()), [])

    def test_first_and_repeated_outputs_use_bounded_temporary_memory(self):
        payload = random.Random(42).randbytes(8 * 1024 * 1024)
        observed = {**result(), "stdout": payload}
        for ordinal in (0, 1):
            with self.subTest(existing=bool(ordinal)):
                already_tracing = tracemalloc.is_tracing()
                if not already_tracing:
                    tracemalloc.start()
                try:
                    baseline = tracemalloc.get_traced_memory()[0]
                    tracemalloc.reset_peak()
                    self.store(sample(ordinal=ordinal), observed)
                    peak = tracemalloc.get_traced_memory()[1]
                finally:
                    if not already_tracing:
                        tracemalloc.stop()
                self.assertLess(peak - baseline, len(payload) // 2)


class UnsupportedStorageTest(unittest.TestCase):
    def test_requested_capture_refuses_before_creating_a_bundle(self):
        with tempfile.TemporaryDirectory() as scratch:
            root = Path(scratch) / "observations"
            with (
                patch(
                    "benchmarks.realtree.tool_observations.anchored_private_storage_available",
                    return_value=False,
                ),
                self.assertRaises(OSError),
            ):
                ObservationStore(root)
            self.assertFalse(root.exists())

    def test_anchored_private_storage_requires_link_follow_symlinks(self):
        without_link = set(os.supports_follow_symlinks) - {os.link}
        with patch.object(tool_observations.os, "supports_follow_symlinks", without_link):
            self.assertFalse(anchored_private_storage_available())


if __name__ == "__main__":
    unittest.main()
