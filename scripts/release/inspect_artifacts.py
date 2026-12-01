#!/usr/bin/env python3
"""Inspect fdu crate, wheel, and source-distribution release artifacts."""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
import tarfile
import tomllib
import zipfile
from dataclasses import asdict, dataclass
from email.parser import Parser
from pathlib import Path
from typing import Any

if __package__ in (None, ""):
    # Run as a script: make the repository root importable, as the tests have it.
    sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from scripts.atomic_write import write_text_atomic

RELEASE_WHEEL_PLATFORMS = {
    "manylinux x86-64": re.compile(r"manylinux[^-]*_x86_64\.whl$"),
    "manylinux arm64": re.compile(r"manylinux[^-]*_aarch64\.whl$"),
    "macOS x86-64": re.compile(r"macosx_[^-]*_x86_64\.whl$"),
    "macOS arm64": re.compile(r"macosx_[^-]*_arm64\.whl$"),
    "Windows x86-64": re.compile(r"win_amd64\.whl$"),
}

# Every published crate, in publication order: `fdu` resolves `fdu-core` from crates.io,
# so the engine goes first. registry_state.py names the same crates.
CRATE_PACKAGES = ("fdu-core", "fdu")

# Lint levels that turn a warning into a failed build.
FAILING_LINT_LEVELS = frozenset({"deny", "forbid"})

# The compiler lints a published manifest or source file may deny: exactly the two the
# workspace denies. Each is one fixed rule about the source as written (every public item
# is documented; no `unsafe` appears), which a newer Rust does not extend to code that
# already built. Anything else may grow under a newer Rust: `warnings` and every lint
# group gain each new lint, and `deprecated` gains each standard-library deprecation. A
# deprecation (of `fetch_update`, in Rust 1.100) is what failed fdu 0.6.0's source
# distribution, through a manifest that denied `warnings`.
DENIABLE_RUST_LINTS = frozenset({"missing_docs", "unsafe_code"})

# Lint tools whose levels only their own tool reads. An install runs neither Clippy nor
# rustdoc, so their lints may deny (the workspace denies Clippy's `pedantic`).
TOOL_ONLY_LINTS = frozenset({"clippy", "rustdoc"})

# Where an attribute starts, and a lint-level call inside it, alone or under `cfg_attr`:
# `#![deny(warnings)]` at the top of a module, `#[forbid(deprecated)]` on an item.
ATTRIBUTE_START = re.compile(r"#\s*!?\s*\[")
FAILING_LEVEL_CALL = re.compile(r"\b(deny|forbid)\s*\(")
STRING_LITERAL = re.compile(r'"(?:\\.|[^"\\])*"')

# Files that would carry this checkout's build settings into a user's build: Cargo
# configuration, whose rustflags here deny warnings, and a toolchain pin, which would make
# rustup build with this repository's Rust in place of the user's.
BUILD_SETTING_FILE = re.compile(r"(?:^|/)(?:\.cargo/config|rust-toolchain)(?:\.toml)?$")


@dataclass(frozen=True, slots=True)
class Artifact:
    """Validated artifact identity retained as release evidence."""

    filename: str
    kind: str
    package: str
    bytes: int
    sha256: str


def require(condition: bool, message: str) -> None:
    """Raise a stable validation error when an artifact contract is violated."""
    if not condition:
        raise ValueError(message)


def digest(path: Path) -> str:
    """Return one artifact's SHA-256 digest without loading it all into memory."""
    checksum = hashlib.sha256()
    with path.open("rb") as source:
        for chunk in iter(lambda: source.read(1024 * 1024), b""):
            checksum.update(chunk)
    return checksum.hexdigest()


def inspect_wheel(path: Path, version: str) -> None:
    """Validate wheel metadata, typed facade, native placement, license, and SBOM."""
    with zipfile.ZipFile(path) as archive:
        names = set(archive.namelist())
        metadata_names = [name for name in names if name.endswith(".dist-info/METADATA")]
        require(len(metadata_names) == 1, f"{path.name}: expected exactly one METADATA")
        metadata = Parser().parsestr(archive.read(metadata_names[0]).decode())
        require(metadata["Name"] == "fdu", f"{path.name}: wheel project must be fdu")
        require(metadata["Version"] == version, f"{path.name}: wheel version mismatch")
        require(metadata["License-Expression"] == "MIT", f"{path.name}: missing MIT expression")
        require("LICENSE" in metadata.get_all("License-File", []), f"{path.name}: license metadata")
        classifiers = metadata.get_all("Classifier", [])
        require("Typing :: Typed" in classifiers, f"{path.name}: missing typed classifier")
        for member in ("fdu/__init__.py", "fdu/_native.pyi", "fdu/py.typed"):
            require(member in names, f"{path.name}: missing {member}")
        native = [
            name
            for name in names
            if name.startswith("fdu/_native.") and not name.endswith((".py", ".pyi"))
        ]
        require(len(native) == 1, f"{path.name}: expected one private native extension")
        require(not any(name.startswith("fdu_py") for name in names), f"{path.name}: leaked fdu_py")
        require(
            not any("/__pycache__/" in name or name.endswith(".pyc") for name in names),
            f"{path.name}: bytecode cache leaked into wheel",
        )
        require(
            any(name.endswith(".dist-info/licenses/LICENSE") for name in names),
            f"{path.name}: license text missing",
        )
        require(
            any(".dist-info/sboms/" in name and name.endswith(".cyclonedx.json") for name in names),
            f"{path.name}: CycloneDX SBOM missing",
        )


def failing_manifest_lints(manifest: dict[str, Any]) -> list[str]:
    """Return each compiler lint a manifest's `[lints]` or `[workspace.lints]` makes fatal.

    Only the `rust` table reaches the compiler; see `TOOL_ONLY_LINTS`.
    """
    workspace = manifest.get("workspace", {})
    tables = (
        manifest.get("lints", {}),
        workspace.get("lints", {}) if isinstance(workspace, dict) else {},
    )
    failing = []
    for lints in tables:
        rust = lints.get("rust", {}) if isinstance(lints, dict) else {}
        for lint, setting in rust.items():
            level = setting.get("level") if isinstance(setting, dict) else setting
            if level in FAILING_LINT_LEVELS and lint not in DENIABLE_RUST_LINTS:
                failing.append(f"{lint} = {level!r}")
    return failing


def _closing(text: str, start: int, opening: str, closing: str) -> int:
    """Return the index just past the bracket that closes one opened before `start`."""
    depth = 1
    index = start
    while index < len(text) and depth:
        literal = STRING_LITERAL.match(text, index)
        if literal:
            index = literal.end()
            continue
        if text[index] == opening:
            depth += 1
        elif text[index] == closing:
            depth -= 1
        index += 1
    return index


def failing_source_lints(source: str) -> list[str]:
    """Return each compiler lint a `deny` or `forbid` attribute in Rust source makes fatal.

    An attribute applies to the module or item it sits on, so every shipped file counts,
    not only crate roots. The scan reads attribute syntax and not Rust's grammar, so it
    fails closed: an attribute spelled out in a comment is refused like a real one.
    """
    failing = []
    for start in ATTRIBUTE_START.finditer(source):
        end = _closing(source, start.end(), "[", "]")
        # Blank string literals, so that a `reason = "..."` cannot read as a lint.
        body = STRING_LITERAL.sub('""', source[start.end() : end - 1])
        for call in FAILING_LEVEL_CALL.finditer(body):
            arguments = body[call.end() : _closing(body, call.end(), "(", ")") - 1]
            for argument in arguments.split(","):
                lint = "".join(argument.split())
                if not lint or "=" in lint:
                    continue
                if lint in DENIABLE_RUST_LINTS or lint.split("::", 1)[0] in TOOL_ONLY_LINTS:
                    continue
                failing.append(f"{call.group(1)}({lint})")
    return failing


def require_newer_rust_builds(path: Path, archive: tarfile.TarFile) -> None:
    """Refuse a Rust source artifact that the next Rust release's warnings would fail.

    `warnings` is every lint the compiler has, a set each Rust release extends with new
    lints and deprecations, so a published manifest that denies it fails the first build
    on a newer toolchain wherever Cargo builds the package from a local path, which caps
    no lints: fdu 0.6.0's source distribution did on Rust 1.100. A crate is capped when
    Cargo downloads it, as `cargo install` does, but not when it is a path dependency or
    built unpacked, so the crates are held to the same rule.
    The same holds for `deprecated`, which each standard-library release feeds, and for
    every lint group, so a manifest's `[lints]` and a source file's `deny` or `forbid`
    attribute may make only the fixed rules in `DENIABLE_RUST_LINTS` fatal. This checkout
    denies warnings in `.cargo/config.toml`, which must not ship either, and neither may
    its toolchain pin.
    """
    names = sorted(archive.getnames())
    shipped = [name for name in names if BUILD_SETTING_FILE.search(name)]
    require(not shipped, f"{path.name}: ships build settings: {', '.join(shipped)}")
    for name in names:
        is_manifest = name.rsplit("/", 1)[-1] in ("Cargo.toml", "Cargo.toml.orig")
        if not is_manifest and not name.endswith(".rs"):
            continue
        member = archive.extractfile(name)
        if member is None:
            raise ValueError(f"{path.name}: {name} is not a regular file")
        try:
            text = member.read().decode()
            failing = (
                failing_manifest_lints(tomllib.loads(text))
                if is_manifest
                else failing_source_lints(text)
            )
        except (tomllib.TOMLDecodeError, UnicodeDecodeError) as error:
            kind = "manifest" if is_manifest else "source file"
            raise ValueError(f"{path.name}: {name} is not a readable {kind}: {error}") from error
        require(
            not failing,
            f"{path.name}: {name} sets {', '.join(failing)}, so a newer Rust fails the build",
        )


def inspect_sdist(path: Path, version: str) -> None:
    """Validate that a source build has every input it needs and builds on a newer Rust."""
    prefix = f"fdu-{version}/"
    with tarfile.open(path, "r:gz") as archive:
        names = set(archive.getnames())
        required = {
            f"{prefix}LICENSE",
            f"{prefix}README.md",
            f"{prefix}pyproject.toml",
            f"{prefix}python/fdu/__init__.py",
            f"{prefix}python/fdu/_native.pyi",
            f"{prefix}python/fdu/py.typed",
            f"{prefix}crates/fdu-py/examples/rollup_adapter.py",
        }
        missing = sorted(required - names)
        require(not missing, f"{path.name}: missing source files: {', '.join(missing)}")
        require(
            any(name.endswith("/crates/fdu-core/src/lib.rs") for name in names),
            f"{path.name}: core Rust workspace source missing",
        )
        require_newer_rust_builds(path, archive)


def inspect_crate(path: Path, package: str, version: str) -> None:
    """Validate the Cargo package's identity, legal/discovery files, and newer-Rust build."""
    prefix = f"{package}-{version}/"
    with tarfile.open(path, "r:gz") as archive:
        names = set(archive.getnames())
        for member in ("Cargo.toml", "Cargo.toml.orig", "LICENSE", "README.md", "src/lib.rs"):
            require(f"{prefix}{member}" in names, f"{path.name}: missing {member}")
        require_newer_rust_builds(path, archive)


def inspect_directory(
    directory: Path,
    version: str,
    *,
    require_release_matrix: bool = False,
) -> list[Artifact]:
    """Validate one sdist, one crate per published package and no other, and every wheel."""
    paths = sorted(path for path in directory.iterdir() if path.is_file())
    wheels = [path for path in paths if path.suffix == ".whl"]
    sdists = [path for path in paths if path.name == f"fdu-{version}.tar.gz"]
    require(bool(wheels), "no wheels found")
    require(len(sdists) == 1, "expected exactly one fdu source distribution")
    expected_crates = {f"{package}-{version}.crate" for package in CRATE_PACKAGES}
    unexpected = [
        path.name for path in paths if path.suffix == ".crate" and path.name not in expected_crates
    ]
    require(not unexpected, f"unexpected crates: {', '.join(unexpected)}")
    crates: dict[str, Path] = {}
    for package in CRATE_PACKAGES:
        matches = [path for path in paths if path.name == f"{package}-{version}.crate"]
        require(len(matches) == 1, f"expected exactly one {package} crate")
        crates[package] = matches[0]
    if require_release_matrix:
        require(len(wheels) == len(RELEASE_WHEEL_PLATFORMS), "expected exactly five wheels")
        for label, pattern in RELEASE_WHEEL_PLATFORMS.items():
            matches = [wheel.name for wheel in wheels if pattern.search(wheel.name)]
            require(len(matches) == 1, f"expected one {label} wheel, found {len(matches)}")
    for wheel in wheels:
        require(
            re.match(rf"fdu-{re.escape(version)}-cp312-abi3-", wheel.name) is not None,
            f"{wheel.name}: expected cp312-abi3 wheel",
        )
        inspect_wheel(wheel, version)
    inspect_sdist(sdists[0], version)
    for package, path in crates.items():
        inspect_crate(path, package, version)
    labelled = [
        *((path, "wheel", "fdu") for path in wheels),
        *((path, "sdist", "fdu") for path in sdists),
        *((path, "crate", package) for package, path in crates.items()),
    ]
    return [
        Artifact(path.name, kind, package, path.stat().st_size, digest(path))
        for path, kind, package in labelled
    ]


def parser() -> argparse.ArgumentParser:
    """Build the command-line parser."""
    result = argparse.ArgumentParser()
    result.add_argument("directory", type=Path)
    result.add_argument("--version", required=True)
    result.add_argument("--manifest", type=Path, required=True)
    result.add_argument("--checksums", type=Path, required=True)
    result.add_argument("--require-release-matrix", action="store_true")
    return result


def main() -> None:
    """Inspect artifacts and emit a machine manifest plus checksum file."""
    args = parser().parse_args()
    artifacts = inspect_directory(
        args.directory,
        args.version,
        require_release_matrix=args.require_release_matrix,
    )
    write_text_atomic(
        args.manifest,
        json.dumps(
            {"version": args.version, "artifacts": [asdict(item) for item in artifacts]}, indent=2
        )
        + "\n",
        encoding="utf-8",
    )
    write_text_atomic(
        args.checksums,
        "".join(f"{artifact.sha256}  {artifact.filename}\n" for artifact in artifacts),
        encoding="utf-8",
    )


if __name__ == "__main__":
    main()
