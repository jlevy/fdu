"""Exercise original-byte worker replay and exact ordered-output enforcement."""

import io
import json
import struct
import sys
import unittest
from importlib import import_module
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
benchmark = import_module("benchmark-python-declarations")

SOURCES = [
    ("empty.py", b"# no declarations\n"),
    ("original.py", "\ufeff# coding: UTF-8\r\nclass É:\r\n    def fête(self): pass\r\n".encode()),
]


def frame(value):
    encoded = benchmark.canonical(value)
    return struct.pack(">I", len(encoded)) + encoded


class PythonDeclarationBenchmark(unittest.TestCase):
    def test_oracle_worker_retains_original_bytes_and_continues_after_refusal(self):
        requests = [
            {"id": index, "sourceName": name, "source": source.decode()}
            for index, (name, source) in enumerate(SOURCES)
        ]
        requests.insert(1, {"id": 99, "sourceName": "invalid.py", "source": "def broken("})
        output = io.BytesIO()
        benchmark.oracle_worker(io.BytesIO(b"".join(map(frame, requests))), output)
        output.seek(0)
        responses = [
            benchmark.read_message(output, benchmark.protocol.RESPONSE_BYTES) for _ in requests
        ]
        self.assertIsNone(benchmark.read_message(output, benchmark.protocol.RESPONSE_BYTES))
        self.assertEqual(responses[0], {"status": "complete", "id": 0, "payload": []})
        self.assertEqual(responses[1]["status"], "error")
        self.assertEqual(responses[1]["id"], 99)
        self.assertNotIn("payload", responses[1])
        self.assertEqual(
            responses[2],
            {
                "status": "complete",
                "id": 1,
                "payload": [
                    ["class", "É", None, 20, 56, 26, 28, 29],
                    ["function", "fête", 20, 35, 56, 39, 44, 51],
                ],
            },
        )

    def test_frame_reader_rejects_truncation_bounds_and_duplicate_fields(self):
        duplicate = b'{"id":0,"id":1}'
        for raw in (
            b"\x00\x00",
            struct.pack(">I", 2) + b"{",
            struct.pack(">I", benchmark.protocol.REQUEST_BYTES + 1),
            struct.pack(">I", len(duplicate)) + duplicate,
        ):
            with self.subTest(raw=raw), self.assertRaises(ValueError):
                benchmark.read_message(io.BytesIO(raw), benchmark.protocol.REQUEST_BYTES)

    def test_replay_checks_every_ordered_record_after_timing(self):
        if sys.implementation.name != "cpython" or sys.version_info[:3] != (3, 12, 13):
            self.fail("worker contract tests require the pinned CPython 3.12.13")
        command = [sys.executable, "-I", "-B", str(Path(benchmark.__file__)), "--oracle-worker"]
        expected = [
            benchmark.canonical(benchmark.corpus.native(source, name)[0])
            for name, source in SOURCES
        ]
        timing = benchmark.replay(command, SOURCES, expected)
        self.assertGreater(timing["wall_ns"], 0)
        self.assertGreater(timing["child_user_cpu_ns"], 0)
        self.assertGreater(timing["request_bytes"], sum(len(source) for _, source in SOURCES))
        self.assertGreater(timing["response_bytes"], 0)
        original = json.loads(expected[1])
        changed = json.loads(expected[1])
        changed[0][4] -= 1
        for records in (original[::-1], changed):
            with (
                self.subTest(records=records),
                self.assertRaisesRegex(ValueError, "ordered declarations differ"),
            ):
                benchmark.replay(command, SOURCES, [expected[0], benchmark.canonical(records)])


if __name__ == "__main__":
    unittest.main()
