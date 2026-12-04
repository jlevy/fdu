"""Installed-artifact smoke test; importing this module launches no worker."""

from __future__ import annotations

import hashlib
import json
from pathlib import Path

from fdu_packaging_probe import _native
from fdu_packaging_probe.supervise_worker import ParserWorker


def require(condition: bool, message: str) -> None:
    if not condition:
        raise ValueError(message)


def replay() -> dict:
    root = Path(__file__).resolve().parent
    inputs = json.loads((root / "inputs.json").read_bytes())
    require(_native.target() == inputs["target"], "extension target identity mismatch")
    results = {}
    for language, source, suffix in (
        ("python", "def packaged(value):\n    return value\n", "py"),
        ("javascript", "export function packaged(value) { return value; }\n", "js"),
    ):
        executable = root / "_bin" / f"fdu-parser-{language}"
        require(executable.is_file(), f"missing installed {language} worker")
        digest = hashlib.sha256(executable.read_bytes()).hexdigest()
        require(
            digest == inputs["workers"][language]["sha256"], "worker artifact identity mismatch"
        )
        worker = ParserWorker(str(executable), 30.0)
        try:
            # The filename is deliberately absent: bytes cross the installed pipe.
            first = worker.project(11, f"absent/packaged.{suffix}", source.encode())
            invalid = "def incomplete(" if language == "python" else "export function {"
            refused = worker.project(12, f"absent/invalid.{suffix}", invalid.encode())
            again = worker.project(13, f"absent/again.{suffix}", source.encode())
            require(first["status"] == "complete", f"{language} real parse failed: {first}")
            require(refused["status"] == "error", f"{language} invalid source was accepted")
            require(refused["error"]["code"] == "source_refused", "wrong refusal reason")
            require(
                again.get("payload") == first["payload"], "worker did not recover after refusal"
            )
            require(worker.starts == 1, "recovery unexpectedly restarted the worker")
            if language == "python":
                require(
                    first["payload"] == [["function", "packaged", None, 0, 37, 4, 12, 20]],
                    "Python declaration names or original-byte spans differ",
                )
            else:
                entities = first["payload"]["entities"]
                require(
                    entities
                    == [
                        {
                            "kind": "function",
                            "name": "packaged",
                            "start": 16,
                            "end": 24,
                            "owner": None,
                        }
                    ],
                    "JavaScript declaration names or original-byte spans differ",
                )
            results[language] = {
                "executable": str(executable),
                "sha256": digest,
                "first": first,
                "refusal": refused,
                "recovered": again,
                "worker_starts": worker.starts,
            }
        finally:
            worker.close()
    return {"package": str(root), "target": _native.target(), "workers": results}


def main() -> None:
    print(json.dumps(replay(), sort_keys=True))
