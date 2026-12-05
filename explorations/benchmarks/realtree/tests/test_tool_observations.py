from __future__ import annotations

import gzip
import json
import random
import tempfile
import tracemalloc
import unittest
from pathlib import Path

from benchmarks.realtree.tool_observations import (
    ObservationStore,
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


class ObservationStoreTest(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.store = ObservationStore(self.root / "observations")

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
        verify_blob(self.store.root, record["stderr"], b"error\xff")
        verify_blob(self.store.root, record["stdout"], b"graph\n")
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
        record = json.loads(
            (self.store.root / self.store.records[0]["path"]).read_bytes()
        )
        with self.assertRaisesRegex(ValueError, "content address"):
            verify_blob(
                self.store.root,
                {**record["stdout"], "path": "../unrelated"},
                b"graph\n",
            )
        (self.store.root / record["stdout"]["path"]).write_bytes(
            gzip.compress(b"forged")
        )
        with self.assertRaisesRegex(ValueError, "differs from its original bytes"):
            verify_blob(self.store.root, record["stdout"], b"graph\n")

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


if __name__ == "__main__":
    unittest.main()
