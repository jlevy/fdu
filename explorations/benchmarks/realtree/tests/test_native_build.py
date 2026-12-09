"""Check build-receipt binding using only in-memory process and file observations."""

from __future__ import annotations

import copy
import hashlib
import io
import json
import sys
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

if __package__ in {None, ""}:
    sys.path.insert(0, str(Path(__file__).resolve().parents[3]))

from benchmarks.realtree import native_build as receipt  # noqa: E402

ROOT = Path("/private/fixture-source")
TARGET = Path("/private/fixture-target")
TRIPLE = "x86_64-unknown-linux-gnu"
IDENTITY = {"sha256": hashlib.sha256(b"observed executable").hexdigest(), "size_bytes": 19}


def state():
    return {
        "source": {
            "revision": "a" * 40, "tree": "b" * 40, "native_tree": "c" * 40,
            "clean": True, "url": "https://github.com/jlevy/fdu",
        },
        "native": {
            "manifest_sha256": "d" * 64, "lock_sha256": "e" * 64,
            "package": "fdu-native-frontend-probes", "version": "0.1.0",
            "declared_features": ["javascript", "python", "rust", "swc-next-benchmark"],
        },
        "toolchain": {
            "rustc": f"rustc 1.100.0\nhost: {TRIPLE}",
            "cargo": "cargo 1.100.0", "host": TRIPLE,
        },
    }


def artifact():
    return {
        "reason": "compiler-artifact",
        "target": {
            "name": "javascript-probe", "kind": ["bin"],
            "src_path": str(ROOT / receipt.NATIVE / "src/bin/javascript.rs"),
        },
        "executable": str(TARGET / TRIPLE / "release/javascript-probe"),
        "features": state()["native"]["declared_features"],
        "fresh": False,
        "profile": {
            "opt_level": "3", "debuginfo": 0, "debug_assertions": False,
            "overflow_checks": False, "test": False,
        },
    }


class Fixture:
    def __init__(self):
        self.calls = []
        self.identities = []
        self.states = [state(), state()]
        self.messages = [artifact(), {"reason": "build-finished", "success": True}]

    def source(self, root):
        if root != ROOT:
            raise AssertionError("unexpected source root")
        return self.states.pop(0)

    def run(self, argv, root):
        self.calls.append((argv, root))
        return "\n".join(json.dumps(row) for row in self.messages)

    def identity(self, path):
        self.identities.append(path)
        return dict(IDENTITY)

    def build(self, **kwargs):
        return receipt.build(
            ROOT, TARGET, target=TRIPLE,
            observers=receipt.Observers(self.source, self.run, self.identity), **kwargs,
        )


class NativeBuildReceiptTests(unittest.TestCase):
    def test_cargo_artifact_debug_levels_follow_the_message_contract(self):
        for level in (None, 0, 1, 2, "line-directives-only", "line-tables-only"):
            with self.subTest(level=level):
                profile = dict(artifact()["profile"], debuginfo=level)
                self.assertEqual(receipt._profile(profile), profile)
        for invalid in (-1, 3, True, "2", "full", []):
            with self.subTest(invalid=invalid):
                profile = dict(artifact()["profile"], debuginfo=invalid)
                with self.assertRaisesRegex(receipt.ReceiptError, "invalid observed Cargo release profile"):
                    receipt._profile(profile)

    def test_capture_reuses_source_facts_but_hashes_the_separate_native_lock(self):
        facts = {
            "commit": "a" * 40, "clean": True, "remote": "https://github.com/jlevy/fdu",
            "rust_toolchain": f"rustc 1.100.0\nhost: {TRIPLE}", "rust_target": TRIPLE,
        }
        manifest = '\n'.join([
            '[package]', 'name="fdu-native-frontend-probes"', 'version="0.1.0"', '[features]',
            'javascript=[]', 'python=[]', 'rust=[]', 'swc-next-benchmark=[]',
        ])
        with (
            mock.patch.object(receipt.provenance, "_source_facts", return_value=facts) as source,
            mock.patch.object(receipt.provenance, "_git", side_effect=["b" * 40, "c" * 40]),
            mock.patch.object(receipt.provenance, "_command", return_value="cargo 1.100.0"),
            mock.patch.object(
                receipt.provenance, "_sha256_file", side_effect=["d" * 64, "e" * 64]
            ) as hashes,
            mock.patch.object(Path, "read_text", return_value=manifest),
        ):
            self.assertEqual(receipt._state(ROOT), state())
        source.assert_called_once_with(ROOT)
        self.assertEqual(hashes.call_args_list, [
            mock.call(ROOT / receipt.MANIFEST), mock.call(ROOT / receipt.NATIVE / "Cargo.lock"),
        ])

    def test_one_locked_all_probe_command_captures_observed_artifact_and_redacts_paths(self):
        fixture = Fixture()
        # The existing build still compiles the Python and Rust probes too.
        fixture.messages.insert(
            0, {"reason": "compiler-artifact", "target": {"name": "python-probe"}}
        )
        fixture.messages.insert(
            0, {"reason": "compiler-artifact", "target": {"name": "rust-probe"}}
        )
        document = fixture.build()
        self.assertEqual(fixture.calls, [(receipt.command(TRIPLE, str(TARGET)), ROOT)])
        self.assertEqual(fixture.identities, [TARGET / TRIPLE / "release/javascript-probe"])
        self.assertIn("--all-features", fixture.calls[0][0])
        self.assertIn("--locked", fixture.calls[0][0])
        self.assertEqual(document["state"], state())
        self.assertEqual(document["build"]["reported_profile"], artifact()["profile"])
        self.assertFalse(document["claim_grade"])
        self.assertEqual(document["executable"]["sha256"], IDENTITY["sha256"])
        self.assertNotIn(str(ROOT), json.dumps(document))
        self.assertNotIn(str(TARGET), json.dumps(document))
        self.assertIn("not attested", document["unobserved_configuration"])

    def test_dirty_source_wrong_target_or_invalid_builder_never_builds(self):
        fixture = Fixture()
        fixture.states[0]["source"]["clean"] = False
        with self.assertRaises(receipt.ReceiptError):
            fixture.build()
        self.assertEqual(fixture.calls, [])
        fixture = Fixture()
        with self.assertRaisesRegex(receipt.ReceiptError, "explicit host target"):
            receipt.build(ROOT, TARGET, target="aarch64-apple-darwin",
                observers=receipt.Observers(fixture.source, fixture.run, fixture.identity))
        self.assertEqual(fixture.calls, [])
        fixture = Fixture()
        with self.assertRaises(receipt.ReceiptError):
            fixture.build(builder={"kind": "github-actions", "run_url": "file:///private/path",
                "run_attempt": 1, "job": "native-corpora"})
        self.assertEqual(fixture.calls, [])

    def test_source_lock_tree_manifest_or_toolchain_drift_refuses_receipt(self):
        for category, field in (
            ("source", "revision"), ("source", "tree"), ("source", "native_tree"),
            ("native", "lock_sha256"), ("native", "manifest_sha256"), ("toolchain", "cargo"),
        ):
            with self.subTest(category=category, field=field):
                fixture = Fixture()
                previous = fixture.states[1][category][field]
                fixture.states[1][category][field] = "f" * len(previous)
                with self.assertRaisesRegex(receipt.ReceiptError, "changed during"):
                    fixture.build()

    def test_missing_ambiguous_or_substituted_cargo_artifact_is_refused(self):
        for mutate in (
            lambda rows: rows.pop(0),
            lambda rows: rows.insert(0, copy.deepcopy(rows[0])),
            lambda rows: rows[1].update(success=False),
            lambda rows: rows.append({"reason": "build-finished", "success": False}),
            lambda rows: rows[0].update(executable="/another/javascript-probe"),
            lambda rows: rows[0]["target"].update(src_path="/another/javascript.rs"),
            lambda rows: rows[0].update(features=["javascript"]),
            lambda rows: rows[0].update(features=None),
            lambda rows: rows[0].update(profile=None),
            lambda rows: rows[0]["profile"].update(test=True),
            lambda rows: rows[0]["profile"].update(debug_assertions="false"),
            lambda rows: rows[0]["profile"].update(opt_level=[]),
            lambda rows: rows.insert(0, None),
        ):
            fixture = Fixture()
            mutate(fixture.messages)
            with self.assertRaises(receipt.ReceiptError):
                fixture.build()

    def test_external_byte_binding_and_executable_are_both_required(self):
        document = Fixture().build(builder={"kind": "github-actions",
            "run_url": "https://github.com/jlevy/fdu/actions/runs/123", "run_attempt": 2,
            "job": "native-corpora"})
        raw = (json.dumps(document, indent=2) + "\n").encode()
        digest = hashlib.sha256(raw).hexdigest()
        self.assertEqual(receipt.verify(raw, receipt_sha256=digest, executable=IDENTITY), document)
        with self.assertRaisesRegex(receipt.ReceiptError, "external binding"):
            receipt.verify(raw + b" ", receipt_sha256=digest, executable=IDENTITY)
        with self.assertRaises(receipt.ReceiptError):
            receipt.verify(raw, receipt_sha256=digest, executable={**IDENTITY, "size_bytes": 20})
        altered = copy.deepcopy(document)
        altered["state"]["native"]["lock_sha256"] = "f" * 64
        altered["manifest_id"] = receipt.provenance._manifest_id(altered)
        with self.assertRaisesRegex(receipt.ReceiptError, "external binding"):
            receipt.verify(json.dumps(altered).encode(), receipt_sha256=digest, executable=IDENTITY)
        for mutate in (
            lambda value: value.update(claim_grade=True),
            lambda value: value.update(debugPath="/private/path"),
            lambda value: value.update(state=None),
            lambda value: value["build"]["argv"].append("--unobserved-option"),
            lambda value: value["build"].update(reported_profile=None),
        ):
            altered = copy.deepcopy(document)
            mutate(altered)
            altered["manifest_id"] = receipt.provenance._manifest_id(altered)
            with self.assertRaises(receipt.ReceiptError):
                receipt.validate(altered, executable=IDENTITY)

    def test_verify_cli_does_not_execute_probe_or_observe_current_build_state(self):
        raw = json.dumps(Fixture().build()).encode()
        stdout = io.StringIO()
        with (
            mock.patch.object(Path, "read_bytes", return_value=raw),
            mock.patch.object(receipt, "_identity", return_value=IDENTITY),
            mock.patch.object(
                receipt, "_state", side_effect=AssertionError("live source observed")
            ),
            mock.patch.object(
                receipt.subprocess, "run", side_effect=AssertionError("process started")
            ),
            mock.patch("sys.stdout", stdout),
        ):
            result = receipt.main([
                "verify", "--receipt", "/receipt.json", "--probe", "/javascript-probe",
                "--receipt-sha256", hashlib.sha256(raw).hexdigest(),
            ])
        self.assertEqual(result, 0)
        self.assertIn("side evidence remains unsigned", stdout.getvalue())

    def test_build_cli_writes_lf_receipt_matching_printed_sha256(self):
        document = Fixture().build()
        expected_raw = json.dumps(document, ensure_ascii=False, allow_nan=False, indent=2) + "\n"
        expected_sha = hashlib.sha256(expected_raw.encode("utf-8")).hexdigest()
        stdout = io.StringIO()
        with (
            mock.patch.object(Path, "resolve", side_effect=lambda *args, **kwargs: ROOT),
            mock.patch.object(receipt, "build", return_value=document),
            mock.patch.object(receipt, "write_text_atomic") as write_atomic,
            mock.patch("sys.stdout", stdout),
        ):
            result = receipt.main([
                "build", "--source-root", str(ROOT), "--target-dir", str(TARGET),
                "--target", TRIPLE, "--output", "/receipt.json",
            ])
        self.assertEqual(result, 0)
        write_atomic.assert_called_once_with(
            Path("/receipt.json"), expected_raw, encoding="utf-8", newline="\n"
        )
        self.assertEqual(stdout.getvalue(), f"{expected_sha}\n")

    def test_build_failure_and_invalid_cargo_messages_are_refusals(self):
        for output, code in (
            ("null", 0), ("not-json", 0), ('{"reason":"build-finished","success":false}', 2),
        ):
            with self.subTest(output=output, code=code):
                completed = SimpleNamespace(stdout=output, stderr="", returncode=code)
                with mock.patch.object(
                    receipt.subprocess, "run", return_value=completed
                ) as process:
                    with self.assertRaises(receipt.ReceiptError):
                        receipt._run(receipt.command(TRIPLE, str(TARGET)), ROOT)
                self.assertEqual(process.call_args.kwargs, {
                    "cwd": ROOT, "capture_output": True, "text": True, "check": False,
                })


if __name__ == "__main__":
    unittest.main()
