"""Check the Rust link contract against Cargo on a dependency-free workspace."""

from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parents[2] / "scripts"))
from atomic_write import write_text_atomic

REPOSITORY = Path(__file__).resolve().parents[2]


def fixture_file(root: Path, relative: str, content: str) -> None:
    path = root / relative
    path.parent.mkdir(parents=True, exist_ok=True)
    write_text_atomic(path, content)


def package(name: str) -> str:
    return f'[package]\nname = "{name}"\nversion = "0.1.0"\nedition = "2024"\n'


class CargoLinkOracleTest(unittest.TestCase):
    def test_dependency_name_and_library_root(self):
        with tempfile.TemporaryDirectory(prefix="fdu-cargo-link-") as directory:
            root = Path(directory)
            workspace = """\
[workspace]
resolver = "3"
members = ["consumer", "provider", "default-provider"]
exclude = ["decoy"]
"""
            inherited_dependency = """\
[workspace.dependencies]
workspace-alias = { package = "provider-package", path = "provider" }
"""
            provider = (
                package("provider-package")
                + """\

[lib]
name = "custom_provider"
path = "src/library.rs"
"""
            )
            fixture_file(root, "provider/Cargo.toml", provider)
            fixture_file(root, "provider/src/library.rs", "pub fn provided() {}\n")
            fixture_file(root, "default-provider/Cargo.toml", package("default-provider"))
            fixture_file(root, "default-provider/src/lib.rs", "pub fn defaulted() {}\n")
            fixture_file(root, "decoy/Cargo.toml", package("provider-package"))
            fixture_file(root, "decoy/src/lib.rs", "pub fn decoy() {}\n")

            cargo = os.environ.get("CARGO", "cargo")
            manifest = ["--manifest-path", str(root / "Cargo.toml")]
            # Keep both Cargo artifact directories owned by the generated workspace.
            env = {
                **os.environ,
                "CARGO_TARGET_DIR": str(root / "target"),
                "CARGO_BUILD_BUILD_DIR": str(root / "build"),
                "CARGO_INCREMENTAL": "0",
            }
            cases = {
                "custom_provider": 'provider-package = { path = "../provider" }',
                "local_alias": 'local-alias = { package = "provider-package", path = "../provider" }',
                "provider_package": 'provider-package = { package = "provider-package", path = "../provider" }',
                "workspace_alias": "workspace-alias = { workspace = true }",
            }
            for alias_name, dependency in cases.items():
                with self.subTest(alias=alias_name):
                    inheritance = inherited_dependency if alias_name == "workspace_alias" else ""
                    fixture_file(root, "Cargo.toml", workspace + inheritance)
                    fixture_file(
                        root,
                        "consumer/Cargo.toml",
                        package("consumer")
                        + f"""\

[dependencies]
default-provider = {{ path = "../default-provider" }}
{dependency}
""",
                    )
                    fixture_file(
                        root,
                        "consumer/src/lib.rs",
                        f"""\
use {alias_name}::provided;
use default_provider::defaulted;

pub fn call() {{
    provided();
    defaulted();
}}
""",
                    )
                    # Compilation confirms that the source-visible names work. Metadata
                    # retains target identity even when a second package shares the name.
                    subprocess.run(
                        [cargo, "check", *manifest, "--quiet", "--offline", "-p", "consumer"],
                        check=True,
                        cwd=REPOSITORY,
                        env=env,
                        timeout=60,
                    )
                    metadata = subprocess.check_output(
                        [
                            cargo,
                            "metadata",
                            *manifest,
                            "--locked",
                            "--offline",
                            "--format-version",
                            "1",
                        ],
                        cwd=REPOSITORY,
                        env=env,
                        timeout=60,
                    )
                    self.assertEqual(
                        self.library_roots(json.loads(metadata), root),
                        {
                            "default_provider": "default-provider/src/lib.rs",
                            alias_name: "provider/src/library.rs",
                        },
                    )

            # The same source exists and appears in metadata, but these library
            # targets cannot supply the previously valid Rust import.
            for library_kind in ("cdylib", "staticlib"):
                with self.subTest(library_kind=library_kind):
                    fixture_file(
                        root, "provider/Cargo.toml", provider + f'crate-type = ["{library_kind}"]\n'
                    )
                    check = subprocess.run(
                        [
                            cargo,
                            "check",
                            *manifest,
                            "--offline",
                            "-p",
                            "consumer",
                            "--message-format=json",
                        ],
                        check=False,
                        capture_output=True,
                        cwd=REPOSITORY,
                        env=env,
                        timeout=60,
                    )
                    self.assertNotEqual(check.returncode, 0, library_kind)
                    messages = [json.loads(line) for line in check.stdout.splitlines()]
                    codes = [
                        message["message"].get("code")
                        for message in messages
                        if message["reason"] == "compiler-message"
                    ]
                    self.assertTrue(
                        any(code and code["code"] == "E0432" for code in codes), check.stderr
                    )

    def library_roots(self, metadata: dict, root: Path) -> dict[str, str]:
        packages = {package["id"]: package for package in metadata["packages"]}
        consumers = [
            node
            for node in metadata["resolve"]["nodes"]
            if packages[node["id"]]["name"] == "consumer"
        ]
        self.assertEqual(len(consumers), 1)
        sources = {}
        for dependency in consumers[0]["deps"]:
            targets = packages[dependency["pkg"]]["targets"]
            libraries = [target for target in targets if target["kind"] == ["lib"]]
            self.assertEqual(len(libraries), 1)
            self.assertNotIn(dependency["name"], sources)
            src = Path(libraries[0]["src_path"]).resolve()
            sources[dependency["name"]] = src.relative_to(root.resolve()).as_posix()
        return sources


if __name__ == "__main__":
    unittest.main()
