"""The envelope gate must reject incomplete or altered facts and reference inventories."""

from __future__ import annotations

import argparse
import copy
import hashlib
import json
import subprocess
import sys
import unittest
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import test_rust_native_oracle as native_oracle
from compare_rust_native_candidate import (
    INPUT_FIELDS,
    compare_records,
    digest,
    invoke,
    validate_reference,
    write_text_atomic,
)


class EnvelopeGateTest(unittest.TestCase):
    def setUp(self):
        self.fact = {
            "kind": "function",
            "name": "f",
            "raw": False,
            "item": [0, 9],
            "name_span": [3, 4],
            "parameters": [4, 6],
            "body": [7, 9],
            "semicolon": None,
            "owner": {"kind": "SOURCE_FILE", "span": [0, 9]},
        }

    def test_linux_version_output_requires_the_executable_digest(self):
        fake_binary = Path(__file__)
        pins = json.loads(native_oracle.FIXTURE.read_bytes())
        with (
            patch.object(native_oracle.platform, "system", return_value="Linux"),
            patch.object(native_oracle.platform, "machine", return_value="x86_64"),
            patch.object(native_oracle, "verify_version") as invoke_version,
        ):
            with self.assertRaisesRegex(ValueError, "Wrong Linux rust-analyzer executable digest"):
                native_oracle.verify_rust_analyzer(fake_binary, pins)
            invoke_version.assert_not_called()
            linux = pins["rust_analyzer_linux_x86_64"]
            linux["binary_sha256"] = hashlib.sha256(fake_binary.read_bytes()).hexdigest()
            native_oracle.verify_rust_analyzer(fake_binary, pins)
            invoke_version.assert_called_once_with(fake_binary, linux["version"])

    def test_missing_duplicate_reordered_and_changed_facts_fail(self):
        other = {**self.fact, "name": "g", "name_span": [13, 14]}
        expected = [self.fact, other]
        self.assertEqual(compare_records(expected, expected)["status"], "exact")
        mutations = [[], [self.fact], [*expected, self.fact], expected[::-1]]
        for key, value in (
            ("raw", 0),
            ("name", "other"),
            ("item", [1, 9]),
            ("name_span", [3, 5]),
            ("parameters", [4, 5]),
            ("body", [7, 8]),
            ("semicolon", [8, 9]),
            ("owner", {"kind": "FN", "span": [0, 9]}),
            ("kind", "method"),
        ):
            mutations.append([{**self.fact, key: value}, other])
        for actual in mutations:
            with self.subTest(actual=actual):
                self.assertEqual(compare_records(actual, expected)["status"], "mismatch")

    def test_reference_requires_registered_complete_originals_and_native_facts(self):
        row = {
            "corpus": "fixture",
            "commit": "pin",
            "path": "file.rs",
            "git_blob": "blob",
            "bytes": 9,
            "sha256": "source",
            "status": "accepted",
            "records": [self.fact],
        }
        inputs = digest([{key: row[key] for key in INPUT_FIELDS}])
        facts = digest([row])
        receipt = {
            "status": "native_only_pending_scanner",
            "files": [row],
            "input_sha256": inputs,
            "facts_sha256": facts,
        }
        self.assertEqual(validate_reference(receipt, inputs, facts), [row])
        for key, value in (
            ("files", []),
            ("files", [row, row]),
            ("input_sha256", "wrong"),
            ("facts_sha256", "wrong"),
            ("status", "candidate_exact"),
        ):
            with self.subTest(key=key), self.assertRaises(ValueError):
                validate_reference({**receipt, key: value}, inputs, facts)
        changed = copy.deepcopy(receipt)
        changed["files"][0]["records"][0]["owner"]["kind"] = "FN"
        changed["facts_sha256"] = digest(changed["files"])
        with self.assertRaises(ValueError):
            validate_reference(changed, inputs, facts)

    def test_process_must_finish_successfully_without_partial_or_ambiguous_output(self):
        for code, output, error in (
            (2, b"[]", b"refused"),
            (0, b"[]", b"warning"),
            (0, b"[] []", b""),
            (0, b'[{"name":"wrong","name":"f"}]', b""),
            (0, b"[NaN]", b""),
            (0, "[]".encode("utf-16"), b""),
            (1, b"[]", b"failure"),
        ):
            with self.subTest(code=code, output=output, error=error):
                process = subprocess.CompletedProcess([], code, output, error)
                with (
                    patch("compare_rust_native_candidate.subprocess.run", return_value=process),
                    self.assertRaises((ValueError, subprocess.SubprocessError)),
                ):
                    invoke(Path("candidate"), b"fn f() {}")


def native_controls(candidate, rust_analyzer, rustfmt, output):
    """Optional held-out native boundary checks; uses existing pinned executables only."""
    import test_rust_function_records as records
    import test_rust_native_oracle as oracle

    pins = json.loads(oracle.FIXTURE.read_bytes())
    oracle.verify_rust_analyzer(rust_analyzer, pins)
    oracle.verify_version(rustfmt, pins["rustfmt"])
    sources = [
        "// attached\nfn f() {}",
        "// separate\n\nfn f() {}",
        "// separate\n  \nfn f() {}",
        "// separate\r\n\r\nfn f() {}",
        "fn a() {} // trailing\nfn b() {}",
        "/* attached */\nfn f() {}",
        "/* separate */\n\nfn f() {}",
        "//! module\n// attached\nfn f() {}",
        "/// docs\n\nfn f() {}",
        "/// docs\n\n// attached\nfn f() {}",
        "// separate\n\n// attached\nfn f() {}",
        "fn a() {} /* trailing */ fn b() {}",
        "// attached\n#[inline]\nfn f() {}",
        "fn f() { //! inner\n fn g(){} }",
        "// separate\n\n/// docs\nfn f() {}",
        "/* nested /* café */ */\nfn f() {}",
        'const TEXT: &str = r#"/* fn fake() {} */"#; fn f() {}',
        "// owner\nimpl X { // member\n fn f() { // nested\n fn g() {} } }",
        "// owner\nmod m { // trait\n trait T { // declaration\n fn f(); } }",
        "#!/usr/bin/env rust-script\r\n// comment\r\nfn café() {}\r\n",
        'unsafe extern "C" { fn foreign(); }',
        "fn outer() { let _ = const { fn nested() {} 0 }; }",
    ]
    binary_sha256 = hashlib.sha256(candidate.read_bytes()).hexdigest()
    results = []
    for text in sources:
        source = text.encode("utf-8")
        oracle.syntax_guard(rustfmt, source)
        native = records.project(oracle.native_tree(rust_analyzer, source), source, oracle)
        actual, refusal = invoke(candidate, source)
        outcome = compare_records(actual, native) if actual is not None else {"status": "refused"}
        results.append(
            {
                "source": text,
                "sha256": hashlib.sha256(source).hexdigest(),
                "native": native,
                "candidate": actual,
                "refusal": refusal,
                **outcome,
            }
        )
    # Pinned rust-analyzer rejects a BOM that rustfmt and Syn accept. Keep that
    # admission limitation explicit; it is not a comparable or exact source.
    bom_source = "\ufefffn café() {}\r\n".encode()
    oracle.syntax_guard(rustfmt, bom_source)
    try:
        records.project(oracle.native_tree(rust_analyzer, bom_source), bom_source, oracle)
    except ValueError as error:
        oracle.require(str(error) == "Native ERROR node at 0:3", "BOM rejection changed")
        admission_control = {"source": bom_source.decode(), "native_rejection": str(error)}
    else:
        raise ValueError("Pinned rust-analyzer unexpectedly admitted BOM control")
    oracle.require(
        hashlib.sha256(candidate.read_bytes()).hexdigest() == binary_sha256,
        "Candidate changed during native controls",
    )
    report = {
        "candidate_sha256": binary_sha256,
        "rust_analyzer": pins["rust_analyzer"],
        "rustfmt": pins["rustfmt"],
        "rust_analyzer_sha256": hashlib.sha256(rust_analyzer.read_bytes()).hexdigest(),
        "rustfmt_sha256": hashlib.sha256(rustfmt.read_bytes()).hexdigest(),
        "test_sha256": hashlib.sha256(Path(__file__).read_bytes()).hexdigest(),
        "cases": results,
        "known_native_admission_limit": admission_control,
    }
    write_text_atomic(output, json.dumps(report, indent=2) + "\n", encoding="utf-8")
    oracle.require(all(row["status"] == "exact" for row in results), "Native controls mismatch")
    print(f"{len(results)} held-out native envelope controls exact")


if __name__ == "__main__":
    if len(sys.argv) == 1:
        unittest.main()
    else:
        parser = argparse.ArgumentParser(description=native_controls.__doc__)
        for name in ("candidate", "rust-analyzer", "rustfmt", "output"):
            parser.add_argument("--" + name, type=Path, required=True)
        args = parser.parse_args()
        native_controls(args.candidate, args.rust_analyzer, args.rustfmt, args.output)
