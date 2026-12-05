"""Exercise the private compiler endpoint with an explicitly selected CPython 3.12.13."""

import hashlib
import importlib.util
import io
import json
import struct
import subprocess
import sys
import tempfile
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
    },
    "limits": {
        "sourceBytes": 2 * 1024 * 1024,
        "requestBytes": 2 * 1024 * 1024,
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


def request(raw, ident=1, **changes):
    value = {
        "id": ident,
        "profile": PROFILE,
        "sourceBytes": len(raw),
        "source": raw.decode("utf-8"),
    }
    value.update(changes)
    payload = json.dumps(value, ensure_ascii=False, separators=(",", ":")).encode("utf-8")
    return raw_frame(payload)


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

    def test_unknown_missing_duplicate_and_wrongly_typed_fields_fail_closed(self):
        valid = {"id": 1, "profile": PROFILE, "sourceBytes": 5, "source": "pass\n"}
        values = [[], None, {**valid, "unknown": 1}]
        values += [
            {key: value for key, value in valid.items() if key != missing} for missing in valid
        ]
        changes = (
            [("id", value) for value in (0, -1, 2**32, True, 1.0, "1", None)]
            + [
                ("sourceBytes", value)
                for value in (-1, 2 * 1024 * 1024 + 1, True, 5.0, "5", None, 4)
            ]
            + [("profile", value) for value in ("other-profile", None, {}, True)]
            + [("source", value) for value in (None, {}, [], 1, "\ud800")]
        )
        values += [{**valid, key: value} for key, value in changes]
        payloads = [json.dumps(value).encode() for value in values]
        original = json.dumps(valid).encode()
        payloads += [original[:-1] + b',"id":1}', original[:-1] + b',"\\u0069d":1}']
        for payload in payloads:
            with self.subTest(payload=payload):
                result = invoke(raw_frame(payload))
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(frames(result.stdout), [HELLO])
                self.assertEqual(result.stderr, b"")

    def test_malformed_frames_do_not_produce_an_admission_or_resume(self):
        valid = request(b"pass\n")
        payloads = [
            b"",
            b"{",
            b"null",
            b"[]",
            b"{} {}",
            b"\xff",
            b"\xef\xbb\xbf{}",
            '{"id":1}'.encode("utf-16"),
            b"[" * 2000 + b"]" * 2000,
            b'{"id":NaN}',
            b'{"id":Infinity}',
            b'{"id":-Infinity}',
        ]
        wires = [raw_frame(payload) for payload in payloads]
        wires += [b"\x00", b"\x00\x00\x00", struct.pack(">I", 2 * 1024 * 1024 + 1), valid[:-1]]
        for wire in wires:
            with self.subTest(wire=wire[:80]):
                result = invoke(wire)
                self.assertNotEqual(result.returncode, 0)
                self.assertEqual(frames(result.stdout), [HELLO])
                self.assertEqual(result.stderr, b"")
        result = invoke(raw_frame(b"{}") + valid)
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(frames(result.stdout), [HELLO])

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

    def test_encoded_frame_cap_is_independent_of_original_byte_count(self):
        maximum = 2 * 1024 * 1024
        raw = b"#" + b"x" * (maximum - 200)
        for _ in range(3):
            difference = maximum - (len(request(raw)) - 4)
            raw = raw + b"x" * difference if difference >= 0 else raw[:difference]
        wire = request(raw)
        self.assertEqual(len(wire), maximum + 4)
        result = invoke(wire)
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(frames(result.stdout)[1]["sourceSha256"], hashlib.sha256(raw).hexdigest())
        result = invoke(request(raw + b"x"))
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(frames(result.stdout), [HELLO])
        self.assertEqual(result.stderr, b"")
        text = "#" + "é" * 10
        result = invoke(request(text.encode(), sourceBytes=len(text)))
        self.assertNotEqual(result.returncode, 0)
        self.assertEqual(frames(result.stdout), [HELLO])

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
        result = invoke(request(b"value = '\\q'\n"), flags=("-I", "-B", "-S", "-Werror"))
        self.assertEqual(result.returncode, 0, result.stderr)
        self.assertEqual(frames(result.stdout)[1]["status"], "accepted")
        self.assertEqual(result.stderr, b"")

    def test_short_reads_and_oversize_prefix_are_checked_before_compilation(self):
        module = endpoint()

        class Fragments:
            def __init__(self, wire):
                self.stream = io.BytesIO(wire)

            def read(self, size):
                return self.stream.read(min(size, 3))

        output = io.BytesIO()
        module.serve(Fragments(request(b"pass\n")), output)
        self.assertEqual(frames(output.getvalue())[1]["status"], "accepted")
        for wire in (struct.pack(">I", 2 * 1024 * 1024 + 1), request(b"pass\n")[:-1]):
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


if __name__ == "__main__":
    if (
        sys.implementation.name != "cpython"
        or sys.version_info[:5] != (3, 12, 13, "final", 0)
        or not (sys.flags.isolated and sys.flags.no_site and sys.flags.dont_write_bytecode)
        or sys.flags.optimize
    ):
        sys.exit("run compiler worker controls with CPython 3.12.13 -I -B -S")
    unittest.main()
