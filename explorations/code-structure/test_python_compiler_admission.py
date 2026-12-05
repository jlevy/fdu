"""Exercise the compile-only gate and preserve independent extraction outcomes."""

import ast
import codecs
import json
import subprocess
import sys
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compare_python_native_candidate import (
    compare,
    native_syntax_records,
    reference_projection,
    reference_unavailable,
)
from python_compiler_admission import combined_outcome, compiler_admission, projection_encoding


class CompilerAdmissionTest(unittest.TestCase):
    def test_compiler_refusal_and_raw_projection_are_separate(self):
        source = b"type A = int\nreturn\n"
        self.assertIsInstance(ast.parse(source), ast.Module)
        self.assertEqual(compiler_admission(source, "return.py")["status"], "refused")
        projected, error, count = native_syntax_records(
            source, "return.py", "type-aliases", compile_aliases=False
        )
        self.assertIsNone(error)
        self.assertEqual(count, 1)
        self.assertEqual(projected[0][1], "A")
        legacy, error, count = native_syntax_records(source, "return.py", "type-aliases")
        self.assertIsNone(legacy)
        self.assertIsNotNone(error)
        self.assertIsNone(count)

    def test_preserves_original_bom_and_physical_lines(self):
        for newline in (b"\n", b"\r\n", b"\r"):
            source = codecs.BOM_UTF8 + newline.join(
                (b"# comment", b"# coding: utf-8", b"def valid(): pass", b"")
            )
            with self.subTest(newline=newline):
                self.assertEqual(compiler_admission(source, "bom.py"), {"status": "accepted"})
                self.assertEqual(
                    projection_encoding(source), {"status": "eligible", "encoding": "utf-8-sig"}
                )
                with self.assertRaises(SyntaxError):
                    compile(source.decode("utf-8"), "bom.py", "exec", dont_inherit=True)

    def test_compiler_accepts_an_encoding_the_projection_cannot_represent(self):
        source = b"# coding: latin-1\nname = '\xe9'\n"
        self.assertEqual(compiler_admission(source, "latin.py"), {"status": "accepted"})
        self.assertEqual(projection_encoding(source)["status"], "excluded")
        bad = b"# coding: unknown-test-encoding\nvalue = 1\n"
        self.assertEqual(compiler_admission(bad, "invalid.py")["status"], "refused")
        self.assertEqual(projection_encoding(bad)["status"], "invalid")

    def test_never_executes_module_or_inherits_the_previous_future(self):
        source = b"import this_does_not_exist\nraise RuntimeError('executed')\n"
        self.assertEqual(compiler_admission(source, "inert.py"), {"status": "accepted"})
        future = b"from __future__ import barry_as_FLUFL\n1 <> 2\n"
        self.assertEqual(compiler_admission(future, "future.py"), {"status": "accepted"})
        self.assertEqual(compiler_admission(b"1 <> 2\n", "inert.py")["status"], "refused")

    def test_unavailable_does_not_become_a_compiler_refusal(self):
        with patch("builtins.compile", side_effect=RecursionError("bounded test")):
            self.assertEqual(compiler_admission(b"pass\n", "inert.py")["status"], "unavailable")
        rows = {
            ("accepted", "eligible", "exact"): "exact",
            ("refused", "eligible", "exact"): "compiler_refused",
            ("refused", "eligible", "candidate_failed"): "unavailable",
            ("unavailable", "eligible", "exact"): "unavailable",
            ("accepted", "excluded", "exact"): "encoding_unavailable",
            ("accepted", "eligible", "candidate_rejected"): "extraction_unqualified",
            ("accepted", "eligible", "mismatch"): "extraction_unqualified",
        }
        for inputs, expected in rows.items():
            self.assertEqual(combined_outcome(*inputs), expected)

    def test_reference_extractor_failure_preserves_the_compiler_decision(self):
        source = b"type Alias=int\nx=" + b"+".join([b"1"] * 1000) + b"\n"
        compiler = compiler_admission(source, "deep.py")
        self.assertEqual(compiler["status"], "accepted")
        rows, error, count = reference_projection(
            source, "deep.py", "type-aliases", compiler_qa=True
        )
        self.assertIsNone(rows)
        self.assertIsNone(count)
        self.assertEqual(error["stage"], "reference_extraction")
        self.assertEqual(error["kind"], "RecursionError")
        self.assertEqual(
            combined_outcome(compiler["status"], "eligible", "reference_failed"), "unavailable"
        )
        with self.assertRaises(RecursionError):
            reference_projection(source, "deep.py", "type-aliases")

    def test_returned_reference_failure_survives_independent_compiler_refusal(self):
        source = b"def before(): pass\nx=" + b"+".join([b"1"] * 1000) + b"\n"
        for suffix, compiler_status in ((b"", "accepted"), (b"return\n", "refused")):
            with self.subTest(compiler_status=compiler_status):
                raw = source + suffix
                compiler = compiler_admission(raw, "deep-declaration.py")
                self.assertEqual(compiler["status"], compiler_status)
                _, error, _ = reference_projection(
                    raw, "deep-declaration.py", "declarations", compiler_qa=True
                )
                self.assertEqual(error["kind"], "RecursionError")
                self.assertTrue(reference_unavailable(error))
                self.assertEqual(
                    combined_outcome(compiler_status, "eligible", "reference_failed"), "unavailable"
                )

    def test_reference_projection_failures_are_separate_from_input_refusals(self):
        compiler = compiler_admission(b"return\n", "refused.py")
        self.assertEqual(compiler["status"], "refused")
        for kind in ("AssertionError", "IndexError", "StopIteration"):
            with self.subTest(kind=kind):
                returned = {"stage": "projection", "kind": kind, "message": "oracle fault"}
                with patch(
                    "compare_python_native_candidate.native", return_value=(None, returned, 1)
                ):
                    _, error, count = reference_projection(
                        b"return\n", "refused.py", "declarations", compiler_qa=True
                    )
                self.assertEqual(count, 1)
                self.assertEqual(error, returned)
                self.assertTrue(reference_unavailable(error))
                self.assertEqual(
                    combined_outcome(compiler["status"], "eligible", "reference_failed"),
                    "unavailable",
                )
        for stage, kind in (
            ("projection", "NonUtf8"),
            ("ast", "SyntaxError"),
            ("tokenize", "TokenError"),
        ):
            with self.subTest(stage=stage, kind=kind):
                self.assertFalse(reference_unavailable({"stage": stage, "kind": kind}))

    def test_retains_zero_records_without_changing_legacy_receipts(self):
        result = subprocess.CompletedProcess([], 0, stdout=json.dumps([]).encode(), stderr=b"")
        with patch("compare_python_native_candidate.subprocess.run", return_value=result):
            legacy = compare("fake-probe", b"pass\n", [], None, "declarations")
            selected = compare(
                "fake-probe", b"pass\n", [], None, "declarations", retain_records=True
            )
        self.assertNotIn("native", legacy)
        self.assertEqual(selected, {**legacy, "native": [], "candidate": []})


if __name__ == "__main__":
    if sys.implementation.name != "cpython" or sys.version_info[:3] != (3, 12, 13) or not __debug__:
        sys.exit("run compiler admission controls with unoptimized CPython 3.12.13")
    unittest.main()
