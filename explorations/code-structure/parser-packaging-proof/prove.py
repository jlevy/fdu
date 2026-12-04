"""Build and replay an experimental wheel from explicitly supplied native workers."""

from __future__ import annotations

import argparse
import importlib.util
import json
import os
import platform
import subprocess
import tomllib
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
spec = importlib.util.spec_from_file_location("proof_audit", HERE / "audit.py")
assert spec is not None and spec.loader is not None
audit = importlib.util.module_from_spec(spec)
spec.loader.exec_module(audit)


def arguments() -> argparse.Namespace:
    parser = argparse.ArgumentParser(description=__doc__)
    for name in (
        "python-probe",
        "javascript-probe",
        "maturin",
        "uv",
        "python",
        "scratch",
        "evidence",
    ):
        parser.add_argument(f"--{name}", type=Path, required=True)
    return parser.parse_args()


def main() -> None:
    args = arguments()
    audit.require(
        platform.system() == "Darwin" and platform.machine() == "arm64",
        "only native arm64 macOS is qualified",
    )
    for name in ("python_probe", "javascript_probe", "maturin", "uv", "python"):
        path = getattr(args, name).absolute()
        audit.require(path.is_file(), f"missing explicit input: {path}")
        setattr(args, name, path)
    scratch, evidence = args.scratch.resolve(), args.evidence.resolve()
    audit.require(
        not scratch.exists() and not evidence.exists(),
        "scratch and evidence must be new directories",
    )
    audit.require(
        scratch != evidence and scratch not in evidence.parents and evidence not in scratch.parents,
        "evidence must be outside disposable scratch",
    )
    # Verify the containing volume before any build or environment creation.
    audit.require(
        scratch.parent.is_dir() and os.access(scratch.parent, os.W_OK),
        "scratch volume is not writable",
    )
    known = {
        (p["name"], p["version"], p.get("checksum"))
        for p in tomllib.loads((REPO / "Cargo.lock").read_text())["package"]
    }
    packages = tomllib.loads((HERE / "project/Cargo.lock").read_text())["package"]
    audit.require(
        all(
            (p["name"], p["version"], p.get("checksum")) in known for p in packages if "source" in p
        ),
        "proof dependencies differ from the repository lock",
    )
    inputs = {"target": audit.TARGET, "workers": {}}
    for language in audit.WORKERS:
        path = getattr(args, f"{language}_probe")
        data = path.read_bytes()
        audit.native_metadata(data, executable=True)
        inputs["workers"][language] = {"sha256": audit.sha256(data)}
    scratch.mkdir()
    evidence.mkdir(parents=True)
    env = dict(os.environ)
    env.update(
        {
            "TMPDIR": str(scratch / "tmp"),
            "CARGO_TARGET_DIR": str(scratch / "target"),
            "CARGO_BUILD_BUILD_DIR": str(scratch / "build"),
            "UV_CACHE_DIR": str(scratch / "uv-cache"),
            "UV_PYTHON_DOWNLOADS": "never",
            "PYTHONDONTWRITEBYTECODE": "1",
            "PYTEST_ADDOPTS": "-o tmp_path_retention_policy=failed -o tmp_path_retention_count=1",
            "RUSTUP_TOOLCHAIN": "1.100.0",
            "MACOSX_DEPLOYMENT_TARGET": "11.0",
            "FDU_PROOF_TARGET": audit.TARGET,
            "FDU_PROOF_PYTHON": str(args.python_probe),
            "FDU_PROOF_JAVASCRIPT": str(args.javascript_probe),
        }
    )
    env.pop("PYTHONPATH", None)
    env.pop("PYTHONHOME", None)
    Path(env["TMPDIR"]).mkdir()
    commands = []

    def run(name: str, command: list[str | Path], *, cwd: Path = scratch) -> str:
        argv = [str(item) for item in command]
        completed = subprocess.run(
            argv, cwd=cwd, env=env, text=True, capture_output=True, timeout=300, check=False
        )
        audit.atomic_write.write_text_atomic(evidence / f"{name}.stdout", completed.stdout)
        audit.atomic_write.write_text_atomic(evidence / f"{name}.stderr", completed.stderr)
        commands.append(
            {"name": name, "argv": argv, "cwd": str(cwd), "returncode": completed.returncode}
        )
        audit.atomic_write.write_text_atomic(
            evidence / "commands.json", json.dumps(commands, indent=2) + "\n"
        )
        audit.require(
            completed.returncode == 0, f"{name} failed; see {evidence / (name + '.stderr')}"
        )
        return completed.stdout.strip()

    versions = {
        name: run(name + "-version", [getattr(args, name), "--version"])
        for name in ("maturin", "uv", "python")
    }
    audit.require(
        versions["maturin"] == "maturin 1.14.1", "maturin version differs from the proof pin"
    )
    audit.require(versions["python"].startswith("Python 3.12."), "proof requires CPython 3.12")
    versions["rustc"] = run("rustc-version", ["rustc", "--version"])
    audit.require(
        versions["rustc"].startswith("rustc 1.100.0 "),
        "Rust toolchain differs from the repository pin",
    )
    project = scratch / "project"
    for source in sorted((HERE / "project").rglob("*")):
        if source.is_file():
            destination = project / source.relative_to(HERE / "project")
            destination.parent.mkdir(parents=True, exist_ok=True)
            audit.atomic_write.write_bytes_atomic(destination, source.read_bytes())
    package = project / "python" / audit.PACKAGE
    supervisor = HERE.parent / "native-frontends/supervise-worker.py"
    audit.atomic_write.write_bytes_atomic(package / "supervise_worker.py", supervisor.read_bytes())
    audit.atomic_write.write_text_atomic(
        package / "inputs.json", json.dumps(inputs, indent=2) + "\n"
    )
    run(
        "build-wheel",
        [
            args.maturin,
            "build",
            "--locked",
            "--offline",
            "--target",
            audit.TARGET,
            "--interpreter",
            args.python,
            "--auditwheel",
            "check",
            "--out",
            scratch / "dist",
        ],
        cwd=project,
    )
    wheels = list((scratch / "dist").glob("*.whl"))
    audit.require(len(wheels) == 1, "expected exactly one built wheel")
    wheel = wheels[0]
    wheel_report = audit.audit_wheel(wheel, inputs)
    controls = audit.negative_controls(wheel, inputs, scratch / "controls")

    def install(name: str, artifact: Path) -> Path:
        venv = scratch / name
        run(name + "-create", [args.uv, "venv", "--offline", "--python", args.python, venv])
        run(
            name + "-install",
            [
                args.uv,
                "pip",
                "install",
                "--offline",
                "--no-deps",
                "--no-cache",
                "--python",
                venv / "bin/python",
                artifact,
            ],
        )
        return venv

    venv = install("fresh-install", wheel)
    import_output = run(
        "import-no-launch",
        [
            venv / "bin/python",
            "-I",
            "-B",
            "-c",
            "from unittest.mock import patch; import json;\nwith patch('subprocess.Popen', side_effect=AssertionError('import launched a process')):\n import fdu_packaging_probe as p\n print(json.dumps({'package': p.__file__, 'target': p._native.target()}))",
        ],
    )
    import_receipt = json.loads(import_output)
    audit.require(import_receipt["target"] == audit.TARGET, "installed extension target differs")
    installed = Path(import_receipt["package"]).resolve()
    audit.require(venv in installed.parents, "import did not load the fresh install")
    replay = json.loads(run("installed-replay", [venv / "bin/fdu-packaging-probe"]))
    audit.require(set(replay["workers"]) == set(audit.WORKERS), "installed replay skipped a worker")
    audit.require(
        Path(replay["package"]) == installed.parent, "console command loaded a different package"
    )
    for language, result in replay["workers"].items():
        executable = Path(result["executable"])
        audit.require(
            venv in executable.parents and os.access(executable, os.X_OK),
            "worker did not execute from the fresh install",
        )
        audit.require(
            result["sha256"] == inputs["workers"][language]["sha256"],
            "installed worker digest differs",
        )
    bad_venv = install("bad-install", scratch / "controls/text" / wheel.name)
    controls["installed-text"] = json.loads(
        run(
            "installed-text-refusal",
            [
                bad_venv / "bin/python",
                "-I",
                "-B",
                "-c",
                "from unittest.mock import patch; import json; import fdu_packaging_probe as p\nwith patch('subprocess.Popen', side_effect=AssertionError('bad worker was launched')):\n try: p.replay()\n except ValueError as e:\n  assert str(e) == 'worker artifact identity mismatch', str(e)\n  print(json.dumps({'rejected': True, 'reason': str(e), 'worker_launched': False}))\n else: raise AssertionError('bad worker accepted')",
            ],
        )
    )
    report = {
        "scope": "nonshipping arm64 macOS wheel replay from supplied prebuilts",
        "source_head": run("source-head", ["git", "rev-parse", "HEAD"], cwd=REPO),
        "host": platform.platform(),
        "versions": versions,
        "inputs": inputs,
        "input_paths": {
            language: str(getattr(args, f"{language}_probe")) for language in audit.WORKERS
        },
        "supervisor_sha256": audit.sha256(supervisor.read_bytes()),
        "proof_sources": {
            str(path.relative_to(HERE)): audit.sha256(path.read_bytes())
            for path in sorted(HERE.rglob("*"))
            if path.is_file() and "__pycache__" not in path.parts
        },
        "wheel_audit": wheel_report,
        "import_without_launch": import_receipt,
        "installed_replay": replay,
        "negative_controls": controls,
        "limitations": [
            "Only native arm64 macOS was built and run.",
            "The Mach-O deployment floor was inspected, not exercised on macOS 11.",
            "Worker digests and framed replies prove byte identity and behavior, not an authenticated native protocol handshake.",
            "No real-parser standalone sdist rebuild or source closure was qualified.",
            "Ordinary FDU packaging and runtime are unchanged.",
        ],
    }
    audit.atomic_write.write_text_atomic(
        evidence / "result.json", json.dumps(report, indent=2) + "\n"
    )
    # Keep the exact small artifact with its unique evidence; all build state stays disposable.
    audit.atomic_write.write_bytes_atomic(evidence / wheel.name, wheel.read_bytes())
    print(
        json.dumps(
            {
                "result": str(evidence / "result.json"),
                "wheel": wheel_report["wheel"],
                "controls": len(controls),
                "target": audit.TARGET,
            },
            indent=2,
        )
    )


if __name__ == "__main__":
    main()
