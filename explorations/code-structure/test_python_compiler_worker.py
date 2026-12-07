"""Exercise the private compiler endpoint with an explicitly selected CPython 3.12.13."""

import hashlib
import importlib.util
import io
import json
import struct
import subprocess
import sys
import tempfile
import tracemalloc
import unittest
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from unittest.mock import patch

WORKER = (
    Path(__file__).resolve().parents[2]
    / "crates/fdu-core/src/graph/graph_python_worker/compiler_admission.py"
)
PROFILE = "cpython-3.12.13-exec-flags0-opt0-noinherit/1"
HELLO = {
    "protocol": "fdu.python-compiler-worker/1",
    "profile": PROFILE,
    "status": "ready",
    "runtime": {
        "implementation": "CPython",
        "version": "3.12.13",
        "isolated": True,
        "noSite": True,
        "writeBytecode": False,
        "intMaxStrDigits": 4300,
    },
    "limits": {
        "sourceBytes": 2 * 1024 * 1024,
        "requestBytes": 2 * 1024 * 1024 + 4,
        "responseBytes": 512,
    },
}


def frames(raw):
    rows = []
    while raw:
        if len(raw) < 4:
            raise AssertionError("truncated reply prefix")
        length = struct.unpack(">I", raw[:4])[0]
        if not 0 < length <= 512 or len(raw) < 4 + length:
            raise AssertionError("invalid or truncated reply payload")
        rows.append(json.loads(raw[4 : 4 + length].decode("utf-8")))
        raw = raw[4 + length :]
    return rows


def endpoint():
    spec = importlib.util.spec_from_file_location("compiler_worker_under_test", WORKER)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def raw_frame(payload):
    return struct.pack(">I", len(payload)) + payload


def request(raw, ident=1):
    return raw_frame(struct.pack(">I", ident) + raw)


def invoke(wire=b"", flags=("-I", "-B", "-S")):
    return subprocess.run(
        [sys.executable, *flags, str(WORKER)],
        input=wire,
        capture_output=True,
        timeout=10,
        check=False,
    )


class CompilerWorkerTest(unittest.TestCase):
    def test_hello_identifies_profile_runtime_and_transport_before_clean_eof(self):
        result = invoke()
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stderr, b"")
        self.assertEqual(frames(result.stdout), [HELLO])

    def test_compiles_original_bom_crlf_and_unicode_bytes(self):
        raw = b"\xef\xbb\xbf# coding: utf-8\r\n" + "type Café = str\r\n".encode()
        result = invoke(request(raw))
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stderr, b"")
        self.assertEqual(
            frames(result.stdout),
            [
                HELLO,
                {
                    "id": 1,
                    "profile": PROFILE,
                    "status": "accepted",
                    "sourceBytes": len(raw),
                    "sourceSha256": hashlib.sha256(raw).hexdigest(),
                },
            ],
        )

    def test_refusal_has_no_partial_result_or_raw_diagnostic(self):
        secret = "private_identifier_do_not_print"
        sources = (
            f"type {secret} = int\nreturn\n",
            f"lambda {secret}, {secret}: 0\n",
            "__debug__ = False\n",
            "type A = lambda: [(lambda y=(x := 1): y) for x in xs]\n",
            "\ufeff# coding: latin-1\npass\n",
            "pass\x00\n",
        )
        for text in sources:
            with self.subTest(source=text):
                raw = text.encode("utf-8")
                result = invoke(request(raw))
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(result.stderr, b"")
                self.assertEqual(
                    frames(result.stdout),
                    [
                        HELLO,
                        {
                            "id": 1,
                            "profile": PROFILE,
                            "status": "refused",
                            "sourceBytes": len(raw),
                            "sourceSha256": hashlib.sha256(raw).hexdigest(),
                            "error": {"code": "source_refused"},
                        },
                    ],
                )
                self.assertNotIn(secret.encode(), result.stdout + result.stderr)

    def test_compile_only_never_runs_source_imports_annotations_or_decorators(self):
        with tempfile.TemporaryDirectory() as directory:
            sentinel = Path(directory) / "must-not-exist"
            text = (
                f"open({str(sentinel)!r}, 'w').write('executed')\n"
                "import module_that_does_not_exist_for_fdu_test\n"
                "@missing_decorator\ndef f(value: 1 / 0): pass\n"
                "type Alias = 1 / 0\nraise RuntimeError('must not run')\n"
            )
            result = invoke(request(text.encode()))
            self.assertEqual(result.returncode, 0, result.stderr)
            self.assertEqual(result.stderr, b"")
            self.assertEqual(frames(result.stdout)[1]["status"], "accepted")
            self.assertFalse(sentinel.exists())
            self.assertNotIn(str(sentinel).encode(), result.stdout)

    def test_persistent_requests_preserve_future_and_byte_boundaries(self):
        sources = [
            b"from __future__ import barry_as_FLUFL\n1 <> 2\n",
            b"1 <> 2\n",
            b"def f(value: (alias := int)): pass\n",
            b"type A = lambda: [(lambda: (x := 1)) for x in xs]\n",
            b"# coding: utf-8\rname = 'ok'\r",
            b"value = '\\q'\n",
            b"",
            "name = 'e\u0301'\r\n".encode(),
        ]
        ids = [2, 5, 6, 7, 8, 9, 10, 0xFFFFFFFF]
        result = invoke(
            b"".join(request(raw, ident) for ident, raw in zip(ids, sources, strict=True))
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stderr, b"")
        rows = frames(result.stdout)
        self.assertEqual(rows[0], HELLO)
        self.assertEqual(
            [row["status"] for row in rows[1:]],
            [
                "accepted",
                "refused",
                "accepted",
                "accepted",
                "accepted",
                "accepted",
                "accepted",
                "accepted",
            ],
        )
        for ident, raw, row in zip(ids, sources, rows[1:], strict=True):
            self.assertEqual(row["id"], ident)
            self.assertEqual(row["profile"], PROFILE)
            self.assertEqual(row["sourceBytes"], len(raw))
            self.assertEqual(row["sourceSha256"], hashlib.sha256(raw).hexdigest())

    def test_hello_and_replies_arrive_without_waiting_for_stdin_eof(self):
        def receive(stream):
            def exact(size):
                data = bytearray()
                while len(data) < size:
                    chunk = stream.read(size - len(data))
                    if not chunk:
                        raise AssertionError("worker closed before a complete reply")
                    data.extend(chunk)
                return bytes(data)

            prefix = exact(4)
            size = struct.unpack(">I", prefix)[0]
            if not 0 < size <= 512:
                raise AssertionError("reply size exceeds contract")
            return frames(prefix + exact(size))[0]

        with (
            subprocess.Popen(
                [sys.executable, "-I", "-B", "-S", str(WORKER)],
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                bufsize=0,
            ) as child,
            ThreadPoolExecutor(max_workers=1) as reader,
        ):
            try:
                self.assertEqual(reader.submit(receive, child.stdout).result(timeout=5), HELLO)
                for ident, raw, status in ((1, b"pass\n", "accepted"), (2, b"return\n", "refused")):
                    child.stdin.write(request(raw, ident))
                    child.stdin.flush()
                    self.assertEqual(
                        reader.submit(receive, child.stdout).result(timeout=5)["status"], status
                    )
                child.stdin.close()
                self.assertEqual(child.wait(timeout=5), 0)
                self.assertEqual(child.stdout.read(), b"")
                self.assertEqual(child.stderr.read(), b"")
            finally:
                if child.poll() is None:
                    child.kill()
                child.wait(timeout=5)

    def test_request_id_is_validated_before_reading_source(self):
        module = endpoint()
        for first_id, invalid_id in ((None, 0), (1, 1), (2, 1), (0xFFFFFFFF, 1)):
            with self.subTest(first_id=first_id, invalid_id=invalid_id):
                prefix = b"" if first_id is None else request(b"", first_id)
                wire = prefix + struct.pack(">II", 2 * 1024 * 1024 + 4, invalid_id)
                source = io.BytesIO(wire + b"unread source sentinel")
                output = io.BytesIO()
                with self.assertRaises(ValueError):
                    module.serve(source, output)
                self.assertEqual(source.tell(), len(wire))
                rows = frames(output.getvalue())
                self.assertEqual(len(rows), 1 if first_id is None else 2)
        with subprocess.Popen(
            [sys.executable, "-I", "-B", "-S", str(WORKER)],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
        ) as child:
            try:
                child.stdin.write(struct.pack(">II", 2 * 1024 * 1024 + 4, 0))
                child.stdin.flush()
                self.assertNotEqual(child.wait(timeout=5), 0)
                self.assertEqual(frames(child.stdout.read()), [HELLO])
                self.assertEqual(child.stderr.read(), b"")
            finally:
                if child.poll() is None:
                    child.kill()
                child.wait(timeout=5)

    def test_malformed_frames_do_not_produce_an_admission_or_resume(self):
        valid = request(b"pass\n")
        wires = [raw_frame(b"x" * size) for size in range(4)]
        wires += [
            b"\x00",
            b"\x00\x00\x00",
            struct.pack(">I", 4),
            struct.pack(">I", 4) + b"\x00\x00\x00",
            struct.pack(">II", 9, 1) + b"pass",
            struct.pack(">I", 2 * 1024 * 1024 + 5),
            struct.pack(">I", 0xFFFFFFFF),
            valid[:-1],
            request(b"pass\n", 0),
        ]
        for wire in wires:
            with self.subTest(wire=wire[:80]):
                result = invoke(wire)
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(frames(result.stdout), [HELLO])
                self.assertEqual(result.stderr, b"")
        result = invoke(raw_frame(b"bad") + valid)
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(frames(result.stdout), [HELLO])
        result = invoke(valid + b"\x00")
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(len(frames(result.stdout)), 2)
        self.assertEqual(frames(result.stdout)[1]["status"], "accepted")

    def test_duplicate_or_reversed_ids_stop_before_the_next_source(self):
        for ids in ((1, 1), (2, 1), (0xFFFFFFFF, 1)):
            with self.subTest(ids=ids):
                result = invoke(b"".join(request(b"pass\n", ident) for ident in ids))
                self.assertNotEqual(result.returncode, 0)
                rows = frames(result.stdout)
                self.assertEqual(len(rows), 2)
                self.assertEqual(rows[1]["id"], ids[0])
                self.assertEqual(rows[1]["status"], "accepted")
                self.assertEqual(result.stderr, b"")

    def test_raw_cap_preserves_near_and_full_sized_utf8_sources(self):
        maximum = 2 * 1024 * 1024
        originals = (
            b"#" + b"x" * (maximum - 2),
            b"#" + b"x" * (maximum - 1),
            b"#" + b'"' * (maximum - 1),
            b"#" + b"x" * (maximum - 3) + b"\r\n",
            b"#" + "é".encode() * ((maximum - 2) // 2) + b"\n",
        )
        for index, raw in enumerate(originals):
            with self.subTest(index=index):
                raw.decode("utf-8")
                self.assertIn(len(raw), (maximum - 1, maximum))
                wire = request(raw)
                self.assertEqual(len(wire), len(raw) + 8)
                result = invoke(wire)
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(result.stderr, b"")
                self.assertEqual(
                    frames(result.stdout)[1],
                    {
                        "id": 1,
                        "profile": PROFILE,
                        "sourceBytes": len(raw),
                        "sourceSha256": hashlib.sha256(raw).hexdigest(),
                        "status": "accepted",
                    },
                )
        result = invoke(request(b"#" + b"x" * maximum))
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(frames(result.stdout), [HELLO])
        self.assertEqual(result.stderr, b"")

    def test_wrong_runtime_or_isolation_flags_emit_no_hello(self):
        for flags in (("-I", "-B"), ("-I", "-S"), ("-B", "-S"), ("-I", "-B", "-S", "-O")):
            with self.subTest(flags=flags):
                result = invoke(flags=flags)
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(result.stdout, b"")
                self.assertEqual(result.stderr, b"")
        module = endpoint()
        for version in ((3, 12, 12), (3, 12, 14), (3, 13, 0), (3, 12, 13, "candidate", 1)):
            output = io.BytesIO()
            with patch.object(module.sys, "version_info", version), self.assertRaises(ValueError):
                module.serve(io.BytesIO(), output)
            self.assertEqual(output.getvalue(), b"")

    def test_operational_failures_are_unavailable_and_retire_the_worker(self):
        module = endpoint()
        for error in (MemoryError, RecursionError, OverflowError, ValueError, RuntimeError):
            with self.subTest(error=error.__name__):
                output = io.BytesIO()
                with (
                    patch.object(
                        module, "compile", side_effect=error("private diagnostic"), create=True
                    ),
                    self.assertRaises(RuntimeError),
                ):
                    module.serve(io.BytesIO(request(b"pass\n") + request(b"pass\n", 2)), output)
                rows = frames(output.getvalue())
                self.assertEqual(len(rows), 2)
                self.assertEqual(rows[1]["status"], "unavailable")
                self.assertEqual(rows[1]["error"], {"code": "compiler_unavailable"})
                self.assertNotIn(b"private diagnostic", output.getvalue())

    def test_compile_profile_is_explicit_and_warning_policy_cannot_refuse_source(self):
        module = endpoint()
        raw = b"pass\r\n"
        with patch.object(module, "compile", return_value=None, create=True) as compiler:
            self.assertEqual(module.admission(raw), {"status": "accepted"})
        compiler.assert_called_once_with(
            raw, "source.py", "exec", flags=0, dont_inherit=True, optimize=0
        )
        warning_sources = (
            b"value = '\\q'\n",
            b"other = '\\z'\n",
            b"flag = 1 is 1\n",
        )
        result = invoke(
            b"".join(request(src, ident) for ident, src in enumerate(warning_sources, 1)),
            flags=("-I", "-B", "-S", "-Werror"),
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(
            [row["status"] for row in frames(result.stdout)[1:]],
            ["accepted", "accepted", "accepted"],
        )
        self.assertEqual(result.stderr, b"")

    def test_short_reads_and_oversize_prefix_are_checked_before_compilation(self):
        module = endpoint()

        class Fragments:
            def __init__(self, wire):
                self.stream = io.BytesIO(wire)

            def read(self, size):
                return self.stream.read(min(size, 3))

        class ReadIntoFragments(Fragments):
            def __init__(self, wire):
                super().__init__(wire)
                self.readinto_calls = 0

            def readinto(self, buf):
                self.readinto_calls += 1
                chunk = self.stream.read(min(len(buf), 3))
                buf[: len(chunk)] = chunk
                return len(chunk)

        payload = b"value = 123456\n"
        output = io.BytesIO()
        module.serve(Fragments(request(payload)), output)
        self.assertEqual(frames(output.getvalue())[1]["status"], "accepted")
        self.assertEqual(frames(output.getvalue())[1]["sourceBytes"], len(payload))

        readinto_stream = ReadIntoFragments(request(payload))
        output = io.BytesIO()
        module.serve(readinto_stream, output)
        self.assertEqual(frames(output.getvalue())[1]["status"], "accepted")
        self.assertEqual(frames(output.getvalue())[1]["sourceBytes"], len(payload))
        self.assertGreaterEqual(readinto_stream.readinto_calls, 3)

        long_source = b"#" + (b" " * (128 * 1024)) + b"\n"
        output = io.BytesIO()
        module.serve(io.BufferedReader(io.BytesIO(request(long_source))), output)
        self.assertEqual(frames(output.getvalue())[1]["status"], "accepted")
        self.assertEqual(frames(output.getvalue())[1]["sourceBytes"], len(long_source))

        # Premature EOF on a large declared length must not eagerly allocate 2 MiB.
        for stream_factory in (
            lambda: io.BytesIO(b"short"),
            lambda: io.BufferedReader(io.BytesIO(b"short")),
            lambda: ReadIntoFragments(b"abcdef"),
        ):
            stream = stream_factory()
            tracemalloc.start()
            try:
                with self.assertRaises(EOFError):
                    module.read_exact(stream, 2 * 1024 * 1024)
                _, peak = tracemalloc.get_traced_memory()
            finally:
                tracemalloc.stop()
            self.assertLess(peak, 256 * 1024)
            if isinstance(stream, ReadIntoFragments):
                self.assertGreaterEqual(stream.readinto_calls, 1)
        for wire in (struct.pack(">I", 2 * 1024 * 1024 + 5), request(b"pass\n")[:-1]):
            output = io.BytesIO()
            with (
                patch.object(module, "admission") as compiler,
                self.assertRaises((ValueError, EOFError)),
            ):
                module.serve(io.BytesIO(wire), output)
            compiler.assert_not_called()
            self.assertEqual(frames(output.getvalue()), [HELLO])
        output = io.BytesIO()
        with self.assertRaises(ValueError):
            module.write_frame(output, {"unexpected": "x" * 512}, 512)
        self.assertEqual(output.getvalue(), b"")

    def test_non_readinto_stream_bounds_read_sizes_through_premature_eof(self):
        module = endpoint()

        class BoundedReadOnlyStream:
            def __init__(self, wire):
                self.stream = io.BytesIO(wire)
                self.read_sizes = []

            def read(self, size):
                self.read_sizes.append(size)
                return self.stream.read(min(size, 3))

        stream = BoundedReadOnlyStream(b"abcdefghi")
        self.assertIsNone(getattr(stream, "readinto", None))
        tracemalloc.start()
        try:
            with self.assertRaises(EOFError):
                module.read_exact(stream, 2 * 1024 * 1024)
            _, peak = tracemalloc.get_traced_memory()
        finally:
            tracemalloc.stop()
        self.assertEqual(len(stream.read_sizes), 4)
        self.assertTrue(all(0 < size <= module._READ_CHUNK_BYTES for size in stream.read_sizes))
        self.assertLess(peak, 256 * 1024)

    def test_raw_request_preserves_encoding_cookies_and_invalid_utf8(self):
        originals = (
            (b"# coding: latin-1\nname = '\xe9'\n", "accepted"),
            (b"# coding: koi8-r\nname = '\xd1'\n", "accepted"),
            (b"# coding: latin-1\r\nname = 'plain'\r\n", "accepted"),
            (b"name = '\xff'\n", "refused"),
            (b"\xef\xbb\xbf# coding: latin-1\npass\n", "refused"),
        )
        for raw, expected in originals:
            with self.subTest(digest=hashlib.sha256(raw).hexdigest()):
                result = invoke(request(raw))
                self.assertEqual(result.returncode, 0, result.stderr)
                self.assertEqual(result.stderr, b"")
                reply = frames(result.stdout)[1]
                self.assertEqual(reply["status"], expected)
                self.assertEqual(reply["sourceBytes"], len(raw))
                self.assertEqual(reply["sourceSha256"], hashlib.sha256(raw).hexdigest())
                self.assertEqual(
                    set(reply),
                    {"id", "profile", "sourceBytes", "sourceSha256", "status"}
                    | ({"error"} if expected == "refused" else set()),
                )

    def test_changed_effective_integer_limits_refuse_before_hello(self):
        for limit, digits in ((0, 4301), (640, 641)):
            with self.subTest(limit=limit):
                result = invoke(
                    request(b"value = " + b"1" * digits + b"\n"),
                    flags=("-I", "-B", "-S", "-X", f"int_max_str_digits={limit}"),
                )
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(result.stdout, b"")
                self.assertEqual(result.stderr, b"")
        sources = (b"value = " + b"1" * 641 + b"\n", b"value = " + b"1" * 4301 + b"\n")
        result = invoke(
            b"".join(request(raw, index) for index, raw in enumerate(sources, 1)),
            flags=("-I", "-B", "-S", "-X", "int_max_str_digits=4300"),
        )
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(result.stderr, b"")
        self.assertEqual(
            [row["status"] for row in frames(result.stdout)[1:]], ["accepted", "refused"]
        )


if __name__ == "__main__":
    if (
        sys.implementation.name != "cpython"
        or sys.version_info[:5] != (3, 12, 13, "final", 0)
        or not (sys.flags.isolated and sys.flags.no_site and sys.flags.dont_write_bytecode)
        or sys.flags.optimize
        or sys.get_int_max_str_digits() != 4300
    ):
        sys.exit("run compiler worker controls with CPython 3.12.13 -I -B -S")
    unittest.main()
