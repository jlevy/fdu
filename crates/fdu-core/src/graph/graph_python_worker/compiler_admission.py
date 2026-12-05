"""Private compile-only endpoint; launch a selected CPython with ``-I -B -S``.

Each frame is a nonempty UTF-8 JSON object after a four-byte big-endian length.
Requests have exactly id, profile, sourceBytes and source. IDs increase strictly
within a process, starting with any nonzero u32; gaps allow supervisor restarts.
sourceBytes counts the original UTF-8 bytes restored from the JSON string.

Replies contain identity, byte count, QA SHA-256 and accepted/refused/unavailable
status. Failures add one fixed error code, with no source or compiler diagnostic.
A syntax refusal permits the next request. An operational failure retires the
worker after an unavailable reply when possible. Invalid transport terminates
with exit 2 and no result for that request; clean EOF exits 0. The hello describes
compatibility, not peer authentication. Process deadlines and cleanup belong to
the direct supervisor; frame limits are not a CPU or RSS bound.
"""

from __future__ import annotations

import hashlib
import json
import struct
import sys
import warnings
from typing import BinaryIO

PROTOCOL = "fdu.python-compiler-worker/1"
PROFILE = "cpython-3.12.13-exec-flags0-opt0-noinherit/1"
SOURCE_BYTES = 2 * 1024 * 1024
REQUEST_BYTES = 2 * 1024 * 1024
RESPONSE_BYTES = 512
HELLO_BYTES = 512


def runtime_matches() -> bool:
    return (
        sys.implementation.name == "cpython"
        and sys.version_info[:5] == (3, 12, 13, "final", 0)
        and sys.flags.isolated == 1
        and sys.flags.no_site == 1
        and sys.flags.dont_write_bytecode == 1
        and sys.flags.optimize == 0
    )


def write_frame(output: BinaryIO, value: dict, maximum: int) -> None:
    payload = json.dumps(value, ensure_ascii=True, separators=(",", ":")).encode("utf-8")
    if not 0 < len(payload) <= maximum:
        raise ValueError("response frame exceeds limit")
    output.write(struct.pack(">I", len(payload)) + payload)
    output.flush()


def read_exact(source: BinaryIO, count: int) -> bytes:
    data = bytearray()
    while len(data) < count:
        part = source.read(count - len(data))
        if not part:
            raise EOFError("truncated request frame")
        data.extend(part)
    return bytes(data)


def unique_object(pairs: list[tuple[str, object]]) -> dict:
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError("duplicate request field")
        result[key] = value
    return result


def reject_constant(_value: str) -> None:
    raise ValueError("non-JSON constant")


def decode_request(payload: bytes, previous_id: int) -> tuple[int, bytes]:
    value = json.loads(
        payload.decode("utf-8"), object_pairs_hook=unique_object, parse_constant=reject_constant
    )
    if type(value) is not dict or set(value) != {"id", "profile", "sourceBytes", "source"}:
        raise ValueError("invalid request fields")
    ident = value["id"]
    if type(ident) is not int or not previous_id < ident <= 0xFFFFFFFF:
        raise ValueError("invalid request ID")
    if value["profile"] != PROFILE or type(value["source"]) is not str:
        raise ValueError("invalid compiler profile or source")
    size = value["sourceBytes"]
    if type(size) is not int or not 0 <= size <= SOURCE_BYTES:
        raise ValueError("invalid source size")
    raw = value["source"].encode("utf-8")
    if len(raw) != size:
        raise ValueError("original source byte count differs")
    return ident, raw


def admission(raw: bytes) -> dict:
    try:
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            # A decoded string changes BOM/cookie behavior. Compile the exact bytes,
            # then discard the code object without executing or serializing it.
            compile(raw, "source.py", "exec", flags=0, dont_inherit=True, optimize=0)
    except SyntaxError:
        return {"status": "refused", "error": {"code": "source_refused"}}
    except Exception:
        # Resource limits and unexpected compiler errors cannot prove invalid source.
        # Even SyntaxError.msg may contain source identifiers; publish no raw text.
        return {"status": "unavailable", "error": {"code": "compiler_unavailable"}}
    return {"status": "accepted"}


def serve(source: BinaryIO, output: BinaryIO) -> None:
    if not runtime_matches():
        raise ValueError("runtime profile mismatch")
    write_frame(
        output,
        {
            "protocol": PROTOCOL,
            "profile": PROFILE,
            "status": "ready",
            "runtime": {
                "implementation": "CPython",
                "version": "3.12.13",
                "isolated": True,
                "noSite": True,
                "writeBytecode": False,
            },
            "limits": {
                "sourceBytes": SOURCE_BYTES,
                "requestBytes": REQUEST_BYTES,
                "responseBytes": RESPONSE_BYTES,
            },
        },
        HELLO_BYTES,
    )
    previous_id = 0
    while first := source.read(1):
        length = struct.unpack(">I", first + read_exact(source, 3))[0]
        if not 0 < length <= REQUEST_BYTES:
            raise ValueError("request frame exceeds limit")
        ident, raw = decode_request(read_exact(source, length), previous_id)
        previous_id = ident
        result = admission(raw)
        write_frame(
            output,
            {
                "id": ident,
                "profile": PROFILE,
                "sourceBytes": len(raw),
                "sourceSha256": hashlib.sha256(raw).hexdigest(),
                **result,
            },
            RESPONSE_BYTES,
        )
        if result["status"] == "unavailable":
            raise RuntimeError("compiler unavailable; discard this worker")


def main() -> int:
    try:
        if len(sys.argv) != 1:
            raise ValueError("unexpected arguments")
        serve(sys.stdin.buffer, sys.stdout.buffer)
    except Exception:
        # Invalid transport or endpoint failure is unavailable, never source refusal.
        # Exception text can include source; leave diagnosis to the typed supervisor.
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main())
