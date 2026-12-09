"""Exercise a disposable native parser worker with bounded frames and deadlines."""

from __future__ import annotations

import argparse
import contextlib
import json
import os
import selectors
import struct
import subprocess
import sys
import time
from pathlib import Path

REQUEST_BYTES = 2 * 1024 * 1024
RESPONSE_BYTES = 4 * 1024 * 1024


class WorkerProtocolError(ValueError):
    """A worker exited or sent an invalid response to a live request."""


def unique_json_object(pairs):
    result = dict(pairs)
    if len(result) != len(pairs):
        raise WorkerProtocolError("worker sent a duplicate JSON field")
    return result


def reject_json_constant(value):
    raise WorkerProtocolError(f"worker sent an invalid JSON constant: {value}")


def wait_ready(selector, deadline):
    remaining = deadline - time.monotonic()
    if remaining <= 0 or not selector.select(remaining):
        raise TimeoutError("parser worker exceeded the request deadline")


def write_frame(selector, descriptor, data, deadline):
    selector.register(descriptor, selectors.EVENT_WRITE)
    try:
        remaining = memoryview(data)
        while remaining:
            wait_ready(selector, deadline)
            try:
                written = os.write(descriptor, remaining)
            except BlockingIOError:
                continue
            if written == 0:
                raise WorkerProtocolError("worker did not accept the request")
            remaining = remaining[written:]
    finally:
        selector.unregister(descriptor)


def read_exact(selector, descriptor, length, deadline):
    data = bytearray()
    while len(data) < length:
        wait_ready(selector, deadline)
        try:
            chunk = os.read(descriptor, min(length - len(data), 64 * 1024))
        except BlockingIOError:
            continue
        if not chunk:
            raise WorkerProtocolError("worker closed an incomplete response")
        data.extend(chunk)
    return data


class ParserWorker:
    def __init__(self, probe, deadline_seconds):
        self.probe = probe
        self.deadline_seconds = deadline_seconds
        self.process = None
        self.starts = 0

    def start(self):
        # The shell program is fixed. The absolute executable travels as an argument.
        # This test creates a 2 MiB worker stack and leaves crash dumps disabled.
        self.process = subprocess.Popen(
            [
                "/bin/sh",
                "-c",
                'ulimit -c 0 && ulimit -s 2048 && exec "$@"',
                "fdu-worker",
                self.probe,
                "--worker",
            ],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
            stderr=subprocess.DEVNULL,
            bufsize=0,
        )
        self.starts += 1
        os.set_blocking(self.process.stdin.fileno(), False)
        os.set_blocking(self.process.stdout.fileno(), False)

    def close(self, *, wait_seconds=0.0):
        if self.process is None:
            return None
        process = self.process
        self.process = None
        try:
            if process.stdin is not None:
                with contextlib.suppress(OSError):
                    process.stdin.close()
            if wait_seconds > 0:
                with contextlib.suppress(subprocess.TimeoutExpired):
                    process.wait(timeout=wait_seconds)
            if process.poll() is None:
                process.kill()
            process.wait()
            return process.returncode
        finally:
            if process.poll() is None:
                with contextlib.suppress(OSError):
                    process.kill()
                with contextlib.suppress(OSError):
                    process.wait()
            if process.stdin is not None:
                with contextlib.suppress(OSError):
                    process.stdin.close()
            if process.stdout is not None:
                with contextlib.suppress(OSError):
                    process.stdout.close()

    def exchange(self, encoded):
        if self.process is None:
            self.start()
        deadline = time.monotonic() + self.deadline_seconds
        with selectors.DefaultSelector() as selector:
            write_frame(
                selector, self.process.stdin.fileno(), struct.pack(">I", len(encoded)), deadline
            )
            write_frame(selector, self.process.stdin.fileno(), encoded, deadline)
            source = self.process.stdout.fileno()
            selector.register(source, selectors.EVENT_READ)
            length = struct.unpack(">I", read_exact(selector, source, 4, deadline))[0]
            if not 0 < length <= RESPONSE_BYTES:
                raise WorkerProtocolError("worker response exceeded the frame bound")
            return json.loads(
                read_exact(selector, source, length, deadline).decode("utf-8"),
                object_pairs_hook=unique_json_object,
                parse_constant=reject_json_constant,
            )

    def project(self, request_id, source_name, raw):
        if len(raw) > REQUEST_BYTES:
            return self.failure(request_id, "request_too_large")
        try:
            source = raw.decode("utf-8")
        except UnicodeDecodeError:
            return self.failure(request_id, "source_refused")
        encoded = json.dumps(
            {"id": request_id, "sourceName": source_name, "source": source},
            ensure_ascii=False,
            separators=(",", ":"),
        ).encode("utf-8")
        if len(encoded) > REQUEST_BYTES:
            return self.failure(request_id, "request_too_large")
        try:
            response = self.exchange(encoded)
            if (
                not isinstance(response, dict)
                or type(response.get("id")) is not int
                or response["id"] != request_id
            ):
                raise WorkerProtocolError("response did not match the active request")
            payload = response.get("payload")
            projected = isinstance(payload, list) or (
                isinstance(payload, dict) and isinstance(payload.get("entities"), list)
            )
            if response.get("status") == "complete" and projected and "error" not in response:
                return response
            error = response.get("error")
            if (
                response.get("status") == "error"
                and isinstance(error, dict)
                and error.get("code") in ("source_refused", "response_too_large")
                and "payload" not in response
            ):
                return response
            raise WorkerProtocolError("unexpected worker response envelope")
        except TimeoutError:
            self.close()
            return self.failure(request_id, "worker_timeout")
        except (OSError, ValueError, RecursionError):
            return_code = self.close(wait_seconds=0.1)
            return self.failure(request_id, "worker_failed", return_code=return_code)

    @staticmethod
    def failure(request_id, code, **details):
        return {"id": request_id, "status": "error", "error": {"code": code, **details}}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--probe", type=Path, required=True)
    parser.add_argument("--deadline", type=float, default=3.0)
    parser.add_argument("sources", nargs="+", type=Path)
    args = parser.parse_args()
    if not 0 < args.deadline < float("inf"):
        parser.error("deadline must be finite and positive")
    worker = ParserWorker(args.probe.resolve(strict=True), args.deadline)
    completed = 0
    try:
        for request_id, path in enumerate(args.sources):
            with path.open("rb") as source:
                raw = source.read(REQUEST_BYTES + 1)
            response = worker.project(request_id, path.name, raw)
            response["source"] = path.as_posix()
            completed += response["status"] == "complete"
            print(json.dumps(response, ensure_ascii=False))
    finally:
        worker.close()
    print(
        json.dumps(
            {
                "record": "summary",
                "files": len(args.sources),
                "complete": completed,
                "worker_starts": worker.starts,
            }
        )
    )
    return int(completed != len(args.sources))


if __name__ == "__main__":
    sys.exit(main())
