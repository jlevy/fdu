"""Small refusal checks for the private source-build boundary; no Cargo invocation."""

from __future__ import annotations

import importlib.util
import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from unittest import mock

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[2] / "scripts"))
spec = importlib.util.spec_from_file_location("sdist_backend", HERE / "backend.py")
assert spec is not None and spec.loader is not None
backend = importlib.util.module_from_spec(spec)
spec.loader.exec_module(backend)


class SourceBoundaryTests(unittest.TestCase):
    def setUp(self) -> None:
        self.directory = tempfile.TemporaryDirectory(prefix="fdu-sdist-controls-")
        self.addCleanup(self.directory.cleanup)
        self.root = Path(self.directory.name)
        self.source = self.root / "source"
        self.source.mkdir()
        self.input = self.source / "worker.rs"
        backend.atomic_write.write_text_atomic(self.input, "fn main() {}\n")
        self.manifest = {
            "schema": 1,
            "source_commit": "test-only",
            "files": {"worker.rs": backend.digest(self.input)},
        }
        self.publish_manifest()
        self.addCleanup(mock.patch.stopall)
        mock.patch.object(backend, "ROOT", self.source).start()

    def publish_manifest(self) -> None:
        backend.atomic_write.write_text_atomic(
            self.source / "source-inputs.json", json.dumps(self.manifest)
        )

    def test_present_inputs_match(self) -> None:
        self.assertEqual(backend.verify_sources(), self.manifest)

    def test_changed_source_is_refused(self) -> None:
        backend.atomic_write.write_text_atomic(self.input, "fn changed() {}\n")
        with self.assertRaisesRegex(ValueError, "source differs"):
            backend.verify_sources()

    def test_missing_input_is_refused(self) -> None:
        self.input.unlink()
        with self.assertRaisesRegex(ValueError, "source differs"):
            backend.verify_sources()

    def test_symlink_to_identical_bytes_is_refused(self) -> None:
        target = self.root / "outside.rs"
        self.input.rename(target)
        self.input.symlink_to(target)
        with self.assertRaisesRegex(ValueError, "source escaped"):
            backend.verify_sources()

    def test_inventory_escape_is_refused(self) -> None:
        self.manifest["files"] = {"../outside.rs": "unused"}
        self.publish_manifest()
        with self.assertRaisesRegex(ValueError, "source escaped"):
            backend.verify_sources()

    def configure_build(self) -> Path:
        root = self.root / "build"
        root.mkdir()
        mock.patch.dict(os.environ, FDU_SDIST_BUILD_ROOT=str(root)).start()
        mock.patch.object(backend.platform, "system", return_value="Darwin").start()
        mock.patch.object(backend.platform, "machine", return_value="arm64").start()
        return root

    def test_existing_target_is_refused_before_cargo(self) -> None:
        root = self.configure_build()
        (root / "worker-target").mkdir()
        with (
            mock.patch.object(backend.subprocess, "run") as run,
            self.assertRaisesRegex(ValueError, "requires a fresh worker-target"),
        ):
            backend.build_workers()
        run.assert_not_called()

    def test_cached_cargo_artifact_is_refused(self) -> None:
        self.configure_build()
        cached = {"reason": "compiler-artifact", "fresh": True}
        result = subprocess.CompletedProcess([], 0, stdout=json.dumps(cached), stderr="")
        with (
            mock.patch.object(backend.subprocess, "run", return_value=result),
            self.assertRaisesRegex(ValueError, "reused compiled artifacts"),
        ):
            backend.build_workers()

    def test_build_setting_override_is_refused(self) -> None:
        with self.assertRaisesRegex(ValueError, "no configurable build settings"):
            backend.settings({"maturin.build-args": ["--target", "some-other-target"]})


if __name__ == "__main__":
    unittest.main()
