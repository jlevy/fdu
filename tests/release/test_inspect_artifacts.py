"""Fixture tests for artifact inspection failures and evidence."""

from __future__ import annotations

import io
import tarfile
import tempfile
import unittest
import zipfile
from pathlib import Path

from scripts.release.inspect_artifacts import CRATE_PACKAGES, inspect_directory

VERSION = "0.2.1"

# The lints a release ships: named lints deny, and `warnings` stays a warning.
WORKSPACE_MANIFEST = b'[workspace.lints.rust]\nmissing_docs = "deny"\nunsafe_code = "deny"\n'
CRATE_MANIFEST = b'[package]\nname = "fixture"\n\n[lints.rust]\nmissing_docs = "deny"\n'


def add_tar(archive: tarfile.TarFile, name: str, content: bytes = b"fixture") -> None:
    """Add one deterministic in-memory file to a tar archive."""
    info = tarfile.TarInfo(name)
    info.size = len(content)
    archive.addfile(info, io.BytesIO(content))


class InspectArtifactsTests(unittest.TestCase):
    """Artifact contents are contracts, not filename conventions."""

    def setUp(self) -> None:
        self.temporary = tempfile.TemporaryDirectory()
        self.directory = Path(self.temporary.name)
        self._write_wheel()
        self._write_sdist()
        for package in CRATE_PACKAGES:
            self._write_crate(package)

    def tearDown(self) -> None:
        self.temporary.cleanup()

    def _write_wheel(self, *, typed: bool = True) -> None:
        path = self.directory / f"fdu-{VERSION}-cp312-abi3-manylinux_2_17_x86_64.whl"
        metadata = "\n".join(
            [
                "Metadata-Version: 2.4",
                "Name: fdu",
                f"Version: {VERSION}",
                "License-Expression: MIT",
                "License-File: LICENSE",
                "Classifier: Typing :: Typed",
                "",
            ]
        )
        with zipfile.ZipFile(path, "w") as archive:
            archive.writestr(f"fdu-{VERSION}.dist-info/METADATA", metadata)
            archive.writestr("fdu/__init__.py", "")
            archive.writestr("fdu/_native.pyi", "")
            if typed:
                archive.writestr("fdu/py.typed", "")
            archive.writestr("fdu/_native.abi3.so", b"native")
            archive.writestr(f"fdu-{VERSION}.dist-info/licenses/LICENSE", "MIT")
            archive.writestr(f"fdu-{VERSION}.dist-info/sboms/fdu.cyclonedx.json", "{}")

    def _write_sdist(
        self, *, manifest: bytes = WORKSPACE_MANIFEST, extra: tuple[str, ...] = ()
    ) -> None:
        path = self.directory / f"fdu-{VERSION}.tar.gz"
        prefix = f"fdu-{VERSION}/"
        with tarfile.open(path, "w:gz") as archive:
            add_tar(archive, prefix + "Cargo.toml", manifest)
            add_tar(archive, prefix + "crates/fdu-core/Cargo.toml", b"[lints]\nworkspace = true\n")
            for name in (
                "LICENSE",
                "README.md",
                "pyproject.toml",
                "python/fdu/__init__.py",
                "python/fdu/_native.pyi",
                "python/fdu/py.typed",
                "crates/fdu-py/examples/rollup_adapter.py",
                "crates/fdu-core/src/lib.rs",
                *extra,
            ):
                add_tar(archive, prefix + name)

    def _write_crate(self, package: str, *, manifest: bytes = CRATE_MANIFEST) -> None:
        path = self.directory / f"{package}-{VERSION}.crate"
        prefix = f"{package}-{VERSION}/"
        with tarfile.open(path, "w:gz") as archive:
            add_tar(archive, prefix + "Cargo.toml", manifest)
            add_tar(archive, prefix + "Cargo.toml.orig", b"[lints]\nworkspace = true\n")
            for name in ("LICENSE", "README.md", "src/lib.rs"):
                add_tar(archive, prefix + name)

    def test_valid_artifacts_produce_hash_evidence(self) -> None:
        artifacts = inspect_directory(self.directory, VERSION)
        self.assertEqual({item.kind for item in artifacts}, {"crate", "sdist", "wheel"})
        self.assertTrue(all(len(item.sha256) == 64 for item in artifacts))
        # Both crates are evidence, in the order they must be published.
        self.assertEqual(
            [(item.package, item.filename) for item in artifacts if item.kind == "crate"],
            [("fdu-core", f"fdu-core-{VERSION}.crate"), ("fdu", f"fdu-{VERSION}.crate")],
        )

    def test_a_missing_core_crate_is_rejected(self) -> None:
        (self.directory / f"fdu-core-{VERSION}.crate").unlink()
        with self.assertRaisesRegex(ValueError, "expected exactly one fdu-core crate"):
            inspect_directory(self.directory, VERSION)

    def test_an_unexpected_crate_is_rejected_by_name(self) -> None:
        # Left out, it would reach neither the manifest nor SHA256SUMS, and so never the
        # registry audit's own unexpected-crate guard.
        self._write_crate("fdu-py")
        with self.assertRaisesRegex(ValueError, f"unexpected crates: fdu-py-{VERSION}.crate"):
            inspect_directory(self.directory, VERSION)

    def test_a_core_crate_without_its_library_is_rejected(self) -> None:
        path = self.directory / f"fdu-core-{VERSION}.crate"
        with tarfile.open(path, "w:gz") as archive:
            for name in ("Cargo.toml", "Cargo.toml.orig", "LICENSE", "README.md"):
                add_tar(archive, f"fdu-core-{VERSION}/{name}")
        with self.assertRaisesRegex(ValueError, f"fdu-core-{VERSION}.crate: missing src/lib.rs"):
            inspect_directory(self.directory, VERSION)

    def test_a_source_distribution_that_denies_warnings_is_rejected(self) -> None:
        # Its build fails on the first Rust release that adds a warning, as 0.6.0's did.
        self._write_sdist(manifest=WORKSPACE_MANIFEST + b'warnings = "deny"\n')
        with self.assertRaisesRegex(ValueError, "Cargo.toml sets warnings = 'deny'"):
            inspect_directory(self.directory, VERSION)

    def test_a_crate_that_forbids_warnings_is_rejected(self) -> None:
        # Cargo caps a downloaded crate's lints, but not those of one it builds from a local
        # path: a path dependency or an unpacked crate.
        self._write_crate(
            "fdu", manifest=CRATE_MANIFEST + b'warnings = { level = "forbid", priority = -1 }\n'
        )
        with self.assertRaisesRegex(ValueError, f"fdu-{VERSION}.crate: .* warnings = 'forbid'"):
            inspect_directory(self.directory, VERSION)

    def test_a_warning_level_that_still_builds_is_accepted(self) -> None:
        self._write_crate("fdu", manifest=CRATE_MANIFEST + b'warnings = "warn"\n')
        inspect_directory(self.directory, VERSION)

    def test_a_source_distribution_carrying_cargo_configuration_is_rejected(self) -> None:
        # The checkout's .cargo/config.toml denies warnings; shipped, it would apply to the
        # user's build.
        self._write_sdist(extra=(".cargo/config.toml",))
        with self.assertRaisesRegex(ValueError, r"ships build settings: .*\.cargo/config\.toml"):
            inspect_directory(self.directory, VERSION)

    def test_a_source_distribution_carrying_the_toolchain_pin_is_rejected(self) -> None:
        # rustup would build it with this repository's Rust rather than the user's.
        self._write_sdist(extra=("rust-toolchain.toml",))
        with self.assertRaisesRegex(ValueError, "ships build settings: .*rust-toolchain.toml"):
            inspect_directory(self.directory, VERSION)

    def test_an_unreadable_manifest_is_rejected(self) -> None:
        self._write_crate("fdu-core", manifest=b"not = [toml")
        with self.assertRaisesRegex(ValueError, "Cargo.toml is not a readable manifest"):
            inspect_directory(self.directory, VERSION)

    def test_missing_typing_marker_is_rejected(self) -> None:
        self._write_wheel(typed=False)
        with self.assertRaisesRegex(ValueError, "py.typed"):
            inspect_directory(self.directory, VERSION)

    def test_release_matrix_rejects_a_host_only_wheel_set(self) -> None:
        with self.assertRaisesRegex(ValueError, "exactly five wheels"):
            inspect_directory(self.directory, VERSION, require_release_matrix=True)


if __name__ == "__main__":
    unittest.main()
