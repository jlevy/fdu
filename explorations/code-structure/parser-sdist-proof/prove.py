"""Prepare a complete parser sdist, then rebuild it with checkout reads denied."""

from __future__ import annotations

import argparse
import importlib.util
import json
import os
import re
import subprocess
import tarfile
import tomllib
from pathlib import Path, PurePosixPath

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
WHEEL_PROOF = HERE.parent / "parser-packaging-proof"
spec = importlib.util.spec_from_file_location("wheel_proof_audit", WHEEL_PROOF / "audit.py")
assert spec is not None and spec.loader is not None
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)
atomic = audit.atomic_write

# Source archives cannot carry compiled inputs hidden inside a static library or
# renamed to a source-like member. Keep this broader policy local to the sdist proof.
COMPILED_MAGICS = (
    *audit.NATIVE_MAGICS,
    b"!<arch>\n",
    b"!<thin>\n",
    b"BC\xc0\xde",
    b"\xde\xc0\x17\x0b",
)
COMPILED_SUFFIX = re.compile(
    r"\.(?:a|bc|bundle|class|dll|dylib|exe|lib|lo|o|obj|pyd|pyc|pyo|rlib|rmeta|wasm|so(?:\.\d+)*)\Z",
    re.IGNORECASE,
)


def inspect_sdist(path: Path) -> dict:
    with tarfile.open(path, "r:gz") as archive:
        members = archive.getmembers()
        names = [member.name for member in members]
        audit.require(len(set(names)) == len(names), "duplicate sdist member")
        roots = {PurePosixPath(name).parts[0] for name in names if PurePosixPath(name).parts}
        audit.require(len(roots) == 1, "sdist must have one archive root")
        contents = {}
        for member in members:
            name = PurePosixPath(member.name)
            audit.require(not name.is_absolute() and ".." not in name.parts, "unsafe sdist path")
            audit.require(member.isfile() or member.isdir(), "sdist contains a link or device")
            if member.isfile():
                stream = archive.extractfile(member)
                assert stream is not None
                data = stream.read()
                audit.require(
                    not data.startswith(COMPILED_MAGICS)
                    and COMPILED_SUFFIX.search(name.name) is None,
                    f"sdist contains a compiled artifact: {name}",
                )
                relative = str(PurePosixPath(*name.parts[1:]))
                audit.require(relative not in contents, "duplicate normalized sdist member")
                contents[relative] = data
    manifest = json.loads(contents["source-inputs.json"])
    audit.require(
        set(contents) == set(manifest["files"]) | {"source-inputs.json", "PKG-INFO"},
        "sdist contains an uninventoried input",
    )
    for name, expected in manifest["files"].items():
        audit.require(
            name in contents and audit.sha256(contents[name]) == expected,
            f"sdist input differs: {name}",
        )
    for name in (
        "backend/fdu_sdist_backend.py",
        "backend/atomic_write.py",
        "worker-src/native-frontends/Cargo.toml",
        "worker-src/native-frontends/Cargo.lock",
        "worker-src/native-frontends/src/lib.rs",
        "worker-src/native-frontends/src/worker_protocol.rs",
        "worker-src/native-frontends/src/bin/python.rs",
        "worker-src/native-frontends/src/bin/javascript.rs",
        "python/fdu_packaging_probe/supervise_worker.py",
    ):
        audit.require(name in manifest["files"], f"missing required source input: {name}")
    project = tomllib.loads(contents["pyproject.toml"].decode())
    audit.require(
        project["build-system"]
        == {
            "requires": ["maturin==1.14.1"],
            "build-backend": "fdu_sdist_backend",
            "backend-path": ["backend"],
        },
        "sdist backend configuration differs",
    )
    return {
        "sha256": audit.sha256(path.read_bytes()),
        "members": len(contents),
        "inputs": manifest,
    }


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("prepare", "rebuild"))
    for name in ("scratch", "evidence", "build-python", "uv"):
        parser.add_argument(f"--{name}", type=Path, required=True)
    parser.add_argument("--prepared", type=Path)
    parser.add_argument("--install-python", type=Path)
    parser.add_argument("--deny-read", type=Path, action="append", default=[])
    args = parser.parse_args()
    scratch, evidence = args.scratch.resolve(), args.evidence.resolve()
    audit.require(
        not scratch.exists() and not evidence.exists(),
        "proof directories must be fresh",
    )
    audit.require(
        scratch.parent.is_dir() and os.access(scratch.parent, os.W_OK),
        "scratch parent is not writable",
    )
    audit.require(
        scratch != evidence and scratch not in evidence.parents,
        "evidence must be outside scratch",
    )
    scratch.mkdir()
    evidence.mkdir(parents=True)
    (scratch / "tmp").mkdir()
    environment = dict(os.environ)
    environment.update(
        TMPDIR=str(scratch / "tmp"),
        CARGO_TARGET_DIR=str(scratch / "metadata-target"),
        CARGO_BUILD_BUILD_DIR=str(scratch / "metadata-build"),
        UV_CACHE_DIR=str(scratch / "uv-cache"),
        UV_PYTHON_DOWNLOADS="never",
        CARGO_NET_OFFLINE="true",
        RUSTUP_TOOLCHAIN="1.100.0",
        PYTHONDONTWRITEBYTECODE="1",
        MATURIN_NO_INSTALL_RUST="1",
        MACOSX_DEPLOYMENT_TARGET="11.0",
        PYTEST_ADDOPTS="-o tmp_path_retention_policy=failed -o tmp_path_retention_count=1",
        PATH=str(args.build_python.absolute().parent) + os.pathsep + os.environ["PATH"],
        VIRTUAL_ENV=str(args.build_python.absolute().parent.parent),
    )
    for name in (
        "PYTHONPATH",
        "PYTHONHOME",
        "MATURIN_PEP517_ARGS",
        "FDU_PROOF_PYTHON",
        "FDU_PROOF_JAVASCRIPT",
    ):
        environment.pop(name, None)
    commands = []

    def run(name: str, argv: list, *, timeout: int = 1800) -> str:
        command = [str(value) for value in argv]
        result = subprocess.run(
            command,
            cwd=scratch,
            env=environment,
            capture_output=True,
            text=True,
            timeout=timeout,
            check=False,
        )
        atomic.write_text_atomic(evidence / f"{name}.stdout", result.stdout)
        atomic.write_text_atomic(evidence / f"{name}.stderr", result.stderr)
        commands.append({"name": name, "argv": command, "returncode": result.returncode})
        atomic.write_text_atomic(evidence / "commands.json", json.dumps(commands, indent=2) + "\n")
        audit.require(result.returncode == 0, f"{name} failed; see its retained stderr")
        return result.stdout

    if args.action == "prepare":
        project = scratch / "source"

        def copy(source: Path, destination: Path) -> None:
            destination.parent.mkdir(parents=True, exist_ok=True)
            atomic.write_bytes_atomic(destination, source.read_bytes())

        for source in sorted((WHEEL_PROOF / "project").rglob("*")):
            if source.is_file():
                copy(source, project / source.relative_to(WHEEL_PROOF / "project"))
        native = HERE.parent / "native-frontends"
        for source in [
            native / "Cargo.toml",
            native / "Cargo.lock",
            *sorted((native / "src").rglob("*")),
            *sorted((native / "fixtures").rglob("*")),
        ]:
            if source.is_file():
                copy(
                    source,
                    project / "worker-src/native-frontends" / source.relative_to(native),
                )
        for source in sorted((HERE.parent / "fixtures").rglob("*")):
            if source.is_file():
                copy(
                    source,
                    project / "worker-src/fixtures" / source.relative_to(HERE.parent / "fixtures"),
                )
        copy(
            native / "supervise-worker.py",
            project / "python/fdu_packaging_probe/supervise_worker.py",
        )
        copy(HERE / "backend.py", project / "backend/fdu_sdist_backend.py")
        copy(REPO / "scripts/atomic_write.py", project / "backend/atomic_write.py")
        copy(REPO / "rust-toolchain.toml", project / "rust-toolchain.toml")
        config = (project / "pyproject.toml").read_text()
        config = config.replace(
            'build-backend = "maturin"',
            'build-backend = "fdu_sdist_backend"\nbackend-path = ["backend"]',
        )
        config = config.replace("[tool.maturin]", '[tool.maturin]\nprofile = "dev"')
        config = config.replace(
            "include = [",
            'include = [\n    { path = "backend/**/*", format = "sdist" },\n    { path = "worker-src/**/*", format = "sdist" },\n    { path = "source-inputs.json", format = "sdist" },\n    { path = "rust-toolchain.toml", format = "sdist" },',
        )
        atomic.write_text_atomic(project / "pyproject.toml", config)
        files = {
            str(path.relative_to(project)): audit.sha256(path.read_bytes())
            for path in sorted(project.rglob("*"))
            if path.is_file()
        }
        manifest = {
            "schema": 1,
            "source_commit": run("source-head", ["git", "-C", REPO, "rev-parse", "HEAD"]).strip(),
            "files": files,
        }
        atomic.write_text_atomic(
            project / "source-inputs.json", json.dumps(manifest, indent=2) + "\n"
        )
        run(
            "prepare-sdist",
            [
                args.uv,
                "build",
                project,
                "--sdist",
                "--offline",
                "--no-build-isolation",
                "--python",
                args.build_python,
                "--out-dir",
                scratch / "dist",
            ],
        )
        archives = list((scratch / "dist").glob("*.tar.gz"))
        audit.require(len(archives) == 1, "expected exactly one source distribution")
        result = inspect_sdist(archives[0])
        retained = evidence / archives[0].name
        atomic.write_bytes_atomic(retained, archives[0].read_bytes())
        result.update(sdist=str(retained), source_root=str(project))
        atomic.write_text_atomic(evidence / "prepared.json", json.dumps(result, indent=2) + "\n")
        print(
            json.dumps(
                {
                    "prepared": str(evidence / "prepared.json"),
                    "members": result["members"],
                }
            )
        )
        return

    audit.require(
        args.prepared is not None and args.install_python is not None,
        "rebuild needs --prepared and --install-python",
    )
    install_version = run("install-python-version", [args.install_python, "--version"]).strip()
    audit.require(install_version.startswith("Python 3.12."), "fresh install requires CPython 3.12")
    prepared = json.loads(args.prepared.read_bytes())
    archive = Path(prepared["sdist"])
    archive_report = inspect_sdist(archive)
    audit.require(archive_report["sha256"] == prepared["sha256"], "prepared sdist changed")
    common = Path(
        run("common-git-dir", ["git", "-C", REPO, "rev-parse", "--git-common-dir"]).strip()
    ).resolve()
    denied = [
        REPO,
        common.parent,
        Path(prepared["source_root"]),
        *[path.resolve() for path in args.deny_read],
    ]
    profile = (
        "(version 1)\n(allow default)\n(deny network*)\n(deny file-read*\n"
        + "\n".join(f"  (subpath {json.dumps(str(path))})" for path in denied)
        + ")\n"
    )
    atomic.write_text_atomic(scratch / "isolation.sb", profile)
    atomic.write_text_atomic(evidence / "isolation.sb", profile)
    sandbox = ["/usr/bin/sandbox-exec", "-f", scratch / "isolation.sb"]
    protected = [
        REPO / "Cargo.toml",
        Path(prepared["source_root"]) / "Cargo.toml",
        *[path.resolve() for path in args.deny_read if path.is_file()],
    ]
    control = (
        "from pathlib import Path\n"
        + f"paths={[str(path) for path in protected]!r}\n"
        + "for path in paths:\n try: Path(path).read_bytes()\n except PermissionError: pass\n else: raise AssertionError('original input remained readable: '+path)\nprint('all original-input reads denied')\n"
    )
    run("isolation-control", [*sandbox, args.build_python, "-I", "-B", "-c", control])
    build = scratch / "fresh-build"
    build.mkdir()
    environment.update(
        FDU_SDIST_BUILD_ROOT=str(build),
        FDU_PROOF_PYTHON="/unavailable/prebuilt-python",
        FDU_PROOF_JAVASCRIPT="/unavailable/prebuilt-javascript",
    )
    run(
        "rebuild-wheel",
        [
            *sandbox,
            args.uv,
            "build",
            archive,
            "--wheel",
            "--offline",
            "--no-build-isolation",
            "--python",
            args.build_python,
            "--out-dir",
            scratch / "dist",
        ],
    )
    source_build = json.loads((build / "source-build.json").read_bytes())
    audit.require(
        source_build["source_inputs"] == prepared["inputs"]["files"],
        "rebuilt source inventory differs",
    )
    inputs = {
        "target": source_build["target"],
        "workers": {
            name: {"sha256": row["sha256"]} for name, row in source_build["workers"].items()
        },
    }
    wheels = list((scratch / "dist").glob("*.whl"))
    audit.require(len(wheels) == 1, "expected one source-built wheel")
    wheel_audit = audit.audit_wheel(wheels[0], inputs)
    controls = audit.negative_controls(wheels[0], inputs, scratch / "controls")
    venv = scratch / "fresh-install"
    run(
        "create-install",
        [args.uv, "venv", "--offline", "--python", args.install_python, venv],
    )
    run(
        "install-wheel",
        [
            args.uv,
            "pip",
            "install",
            "--offline",
            "--no-deps",
            "--no-cache",
            "--python",
            venv / "bin/python",
            wheels[0],
        ],
    )
    replay = json.loads(run("installed-replay", [*sandbox, venv / "bin/fdu-packaging-probe"]))
    audit.require(
        set(replay["workers"]) == set(audit.WORKERS),
        "installed replay skipped a worker",
    )
    for name, row in replay["workers"].items():
        audit.require(
            venv in Path(row["executable"]).parents
            and row["sha256"] == inputs["workers"][name]["sha256"],
            "installed replay used a different worker",
        )
    result = {
        "source_commit": prepared["inputs"]["source_commit"],
        "sdist": archive_report,
        "source_build": source_build,
        "denied_read_roots": [str(path) for path in denied],
        "wheel_audit": wheel_audit,
        "negative_controls": controls,
        "install_python": install_version,
        "installed_replay": replay,
        "limitations": [
            "Native arm64 macOS only; macOS 11 floor was inspected, not executed.",
            "Rust registry source cache and the pinned build-tool environment were reused; compiled Cargo artifacts were not.",
            "Ordinary FDU packaging/runtime, other targets, and native CLI/provider integration are unchanged.",
        ],
    }
    atomic.write_text_atomic(evidence / "result.json", json.dumps(result, indent=2) + "\n")
    for path in (wheels[0], build / "workers.stdout", build / "workers.stderr"):
        atomic.write_bytes_atomic(evidence / path.name, path.read_bytes())
    print(
        json.dumps(
            {
                "result": str(evidence / "result.json"),
                "compiled_artifacts": len(source_build["compiled_artifacts"]),
                "workers": inputs["workers"],
            },
            indent=2,
        )
    )


if __name__ == "__main__":
    main()
