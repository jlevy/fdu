"""Private PEP 517 backend for the source-rebuild experiment, not FDU packaging."""

from __future__ import annotations

import hashlib
import importlib
import importlib.metadata
import json
import os
import platform
import subprocess
from pathlib import Path

import atomic_write

ROOT = Path(__file__).resolve().parent.parent
TARGET = "aarch64-apple-darwin"
WORKERS = ("python", "javascript")


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(message)


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def verify_sources() -> dict:
    manifest = json.loads((ROOT / "source-inputs.json").read_bytes())
    require(manifest["schema"] == 1 and manifest["files"], "missing source inventory")
    for name, expected in manifest["files"].items():
        path = ROOT / name
        require(ROOT in path.resolve().parents and not path.is_symlink(), "source escaped sdist")
        require(path.is_file() and digest(path) == expected, f"sdist source differs: {name}")
    return manifest


def maturin_backend():
    require(importlib.metadata.version("maturin") == "1.14.1", "maturin pin differs")
    os.environ["MATURIN_NO_INSTALL_RUST"] = "1"
    return importlib.import_module("maturin")


def settings(config_settings: dict | None) -> dict:
    require(not config_settings, "this proof has no configurable build settings")
    return {
        "maturin.build-args": ["--locked", "--offline", "--target", TARGET, "--auditwheel", "check"]
    }


def build_workers() -> None:
    manifest = verify_sources()
    require(platform.system() == "Darwin" and platform.machine() == "arm64", "unqualified host")
    root = Path(os.environ["FDU_SDIST_BUILD_ROOT"])
    require(root.is_absolute() and root.is_dir(), "explicit build root must exist")
    for name in ("worker-target", "worker-build", "extension-target", "extension-build"):
        require(not (root / name).exists(), f"source proof requires a fresh {name}")
    environment = dict(os.environ)
    environment.update(
        CARGO_TARGET_DIR=str(root / "worker-target"),
        CARGO_BUILD_BUILD_DIR=str(root / "worker-build"),
        RUSTUP_TOOLCHAIN="1.100.0",
        RUSTC_WRAPPER="",
        RUSTC_WORKSPACE_WRAPPER="",
        MACOSX_DEPLOYMENT_TARGET="11.0",
    )
    command = [
        "cargo",
        "build",
        "--locked",
        "--offline",
        "--release",
        "--target",
        TARGET,
        "--manifest-path",
        str(ROOT / "worker-src/native-frontends/Cargo.toml"),
        "--features",
        "python,javascript",
        "--bin",
        "python-probe",
        "--bin",
        "javascript-probe",
        "--message-format=json-render-diagnostics",
        "--jobs",
        "2",
    ]
    result = subprocess.run(
        command,
        cwd=ROOT,
        env=environment,
        capture_output=True,
        text=True,
        timeout=1800,
        check=False,
    )
    atomic_write.write_text_atomic(root / "workers.stdout", result.stdout)
    atomic_write.write_text_atomic(root / "workers.stderr", result.stderr)
    require(result.returncode == 0, f"worker source build failed: {result.stderr[-4000:]}")
    artifacts = [json.loads(line) for line in result.stdout.splitlines() if line.startswith("{")]
    artifacts = [row for row in artifacts if row.get("reason") == "compiler-artifact"]
    require(
        bool(artifacts) and all(row["fresh"] is False for row in artifacts),
        "source build reused compiled artifacts",
    )
    workers = {}
    for language in WORKERS:
        matches = [
            row
            for row in artifacts
            if row["target"]["name"] == f"{language}-probe" and row.get("executable")
        ]
        require(len(matches) == 1, f"missing freshly compiled {language} worker")
        path = Path(matches[0]["executable"]).resolve()
        require((root / "worker-target").resolve() in path.parents, "worker escaped fresh target")
        workers[language] = {"path": str(path), "sha256": digest(path)}
    inputs = {
        "target": TARGET,
        "workers": {name: {"sha256": row["sha256"]} for name, row in workers.items()},
    }
    atomic_write.write_text_atomic(
        ROOT / "python/fdu_packaging_probe/inputs.json", json.dumps(inputs, indent=2) + "\n"
    )
    atomic_write.write_text_atomic(
        root / "source-build.json",
        json.dumps(
            {
                "command": command,
                "source_commit": manifest["source_commit"],
                "source_inputs": manifest["files"],
                "target": TARGET,
                "workers": workers,
                "compiled_artifacts": [
                    {
                        "package_id": row["package_id"],
                        "target": row["target"]["name"],
                        "fresh": row["fresh"],
                    }
                    for row in artifacts
                ],
            },
            indent=2,
        )
        + "\n",
    )
    os.environ.update(
        CARGO_TARGET_DIR=str(root / "extension-target"),
        CARGO_BUILD_BUILD_DIR=str(root / "extension-build"),
        FDU_PROOF_TARGET=TARGET,
        FDU_PROOF_PYTHON=workers["python"]["path"],
        FDU_PROOF_JAVASCRIPT=workers["javascript"]["path"],
        RUSTUP_TOOLCHAIN="1.100.0",
        RUSTC_WRAPPER="",
        RUSTC_WORKSPACE_WRAPPER="",
        MACOSX_DEPLOYMENT_TARGET="11.0",
    )


def build_sdist(sdist_directory: str, config_settings: dict | None = None) -> str:
    verify_sources()
    require(not config_settings, "this proof has no configurable build settings")
    # Source publication never needs an existing worker or a native compilation.
    return maturin_backend().build_sdist(sdist_directory, config_settings)


def build_wheel(
    wheel_directory: str, config_settings: dict | None = None, metadata_directory: str | None = None
) -> str:
    options = settings(config_settings)
    backend = maturin_backend()
    build_workers()
    return backend.build_wheel(wheel_directory, options, metadata_directory)


def get_requires_for_build_wheel(config_settings: dict | None = None) -> list[str]:
    return maturin_backend().get_requires_for_build_wheel(settings(config_settings))


def get_requires_for_build_sdist(config_settings: dict | None = None) -> list[str]:
    require(not config_settings, "this proof has no configurable build settings")
    return maturin_backend().get_requires_for_build_sdist(config_settings)


def prepare_metadata_for_build_wheel(
    metadata_directory: str, config_settings: dict | None = None
) -> str:
    verify_sources()
    return maturin_backend().prepare_metadata_for_build_wheel(
        metadata_directory, settings(config_settings)
    )
