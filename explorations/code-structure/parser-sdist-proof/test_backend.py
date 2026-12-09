"""Small refusal checks for the private source-build boundary; no Cargo invocation."""

from __future__ import annotations

import importlib.util
import io
import json
import os
import struct
import subprocess
import sys
import tarfile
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
proof_spec = importlib.util.spec_from_file_location("sdist_proof", HERE / "prove.py")
assert proof_spec is not None and proof_spec.loader is not None
proof = importlib.util.module_from_spec(proof_spec)
proof_spec.loader.exec_module(proof)


class SdistArchiveTests(unittest.TestCase):
    def setUp(self) -> None:
        directory = tempfile.TemporaryDirectory(prefix="fdu-sdist-archive-controls-")
        self.addCleanup(directory.cleanup)
        self.root = Path(directory.name)

    def archive_with(self, extra: dict[str, bytes]) -> Path:
        # The native-rejection controls carry a valid inventory, so neither a missing
        # member nor a stale digest can explain their refusal.
        files = dict.fromkeys(
            (
                "backend/fdu_sdist_backend.py",
                "backend/atomic_write.py",
                "worker-src/native-frontends/Cargo.toml",
                "worker-src/native-frontends/Cargo.lock",
                "worker-src/native-frontends/src/lib.rs",
                "worker-src/native-frontends/src/worker_protocol.rs",
                "worker-src/native-frontends/src/bin/python.rs",
                "worker-src/native-frontends/src/bin/javascript.rs",
                "python/fdu_packaging_probe/supervise_worker.py",
            ),
            b"source-only inventory fixture\n",
        )
        files["pyproject.toml"] = (
            b'[build-system]\nrequires = ["maturin==1.14.1"]\n'
            b'build-backend = "fdu_sdist_backend"\nbackend-path = ["backend"]\n'
        )
        files.update(extra)
        files["source-inputs.json"] = json.dumps(
            {
                "schema": 1,
                "source_commit": "test-only",
                "files": {name: proof.audit.sha256(data) for name, data in files.items()},
            }
        ).encode()
        files["PKG-INFO"] = b"Metadata-Version: 2.4\nName: fixture\nVersion: 0.0.0\n"
        path = self.root / "fixture.tar.gz"
        with (
            backend.atomic_write.open_atomic(path, "wb") as output,
            tarfile.open(fileobj=output, mode="w:gz") as archive,
        ):
            for name, data in sorted(files.items()):
                member = tarfile.TarInfo(f"fixture-0.0.0/{name}")
                member.size = len(data)
                archive.addfile(member, io.BytesIO(data))
        return path

    @staticmethod
    def macho_archive() -> bytes:
        # A little-endian arm64 MH_OBJECT header in a regular ar member.
        object_bytes = struct.pack("<IiiIIIII", 0xFEEDFACF, 0x0100000C, 0, 1, 0, 0, 0, 0)
        header = f"{'worker.o':<16}{0:<12}{0:<6}{0:<6}{'644':<8}{len(object_bytes):<10}`\n"
        return b"!<arch>\n" + header.encode("ascii") + object_bytes

    def test_source_inventory_passes(self) -> None:
        report = proof.inspect_sdist(self.archive_with({}))
        self.assertEqual(report["members"], 12)

    def test_inventoried_macho_archive_is_refused(self) -> None:
        with self.assertRaisesRegex(ValueError, "sdist contains a .*artifact"):
            proof.inspect_sdist(
                self.archive_with({"worker-src/native-frontends/prebuilt.a": self.macho_archive()})
            )

    def test_compiled_signatures_without_compiled_suffix_are_refused(self) -> None:
        for label, data in (
            ("ar", self.macho_archive()),
            ("thin-ar", b"!<thin>\n"),
            ("raw-bitcode", b"BC\xc0\xde"),
            ("wrapped-bitcode", b"\xde\xc0\x17\x0b"),
            ("thin-macho", b"\xcf\xfa\xed\xfe"),
            ("fat-macho", b"\xca\xfe\xba\xbe"),
            ("elf", b"\x7fELF"),
            ("pe", b"MZ"),
        ):
            with (
                self.subTest(format=label),
                self.assertRaisesRegex(ValueError, "sdist contains a .*artifact"),
            ):
                proof.inspect_sdist(self.archive_with({"worker-src/prebuilt.data": data}))

    def test_compiled_suffixes_without_known_magic_are_refused(self) -> None:
        for suffix in (
            ".a",
            ".bc",
            ".bundle",
            ".class",
            ".dll",
            ".dylib",
            ".exe",
            ".lib",
            ".lo",
            ".o",
            ".obj",
            ".pyd",
            ".pyc",
            ".pyo",
            ".rlib",
            ".rmeta",
            ".so",
            ".so.1.2",
            ".wasm",
            ".LIB",
            ".SO.1",
        ):
            with (
                self.subTest(suffix=suffix),
                self.assertRaisesRegex(ValueError, "sdist contains a .*artifact"),
            ):
                proof.inspect_sdist(
                    self.archive_with({f"worker-src/prebuilt{suffix}": b"opaque build output\n"})
                )

    def test_compiled_suffix_inside_source_name_is_not_a_compiled_suffix(self) -> None:
        proof.inspect_sdist(self.archive_with({"worker-src/fixture.so.rs": b"fn source() {}\n"}))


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
