"""Private compile-only endpoint; launch a selected CPython with ``-I -B -S``.

Requests have a four-byte big-endian payload length, a four-byte big-endian ID,
and exact original source bytes. The payload is 4..SOURCE_BYTES+4 bytes; its
length includes the ID. IDs increase strictly within a process, starting with
any nonzero u32. Validate the ID before reading or compiling its source.
CPython interprets the original encoding cookie; graph capture policy is separate.

Hello and replies are bounded UTF-8 JSON frames. Replies contain identity, byte
count, QA SHA-256 and accepted/refused/unavailable status. Failures add one fixed
error code, with no source or compiler diagnostic. A syntax refusal permits the
next request. An operational failure retires the worker after an unavailable
reply when possible. Invalid transport terminates with exit 2 and no result for
that request; clean EOF exits 0. The hello describes compatibility, not peer
authentication. Process deadlines and cleanup belong to the direct supervisor;
frame limits are not a CPU or RSS bound.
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
REQUEST_BYTES = SOURCE_BYTES + 4
RESPONSE_BYTES = 512
HELLO_BYTES = 512
INT_MAX_STR_DIGITS = 4300
_READ_CHUNK_BYTES = 64 * 1024


def runtime_matches() -> bool:
    return (
        sys.implementation.name == "cpython"
        and sys.version_info[:5] == (3, 12, 13, "final", 0)
        and sys.flags.isolated == 1
        and sys.flags.no_site == 1
        and sys.flags.dont_write_bytecode == 1
        and sys.flags.optimize == 0
        and sys.get_int_max_str_digits()
        == sys.int_info.default_max_str_digits
        == INT_MAX_STR_DIGITS
    )


def write_frame(output: BinaryIO, value: dict, maximum: int) -> None:
    payload = json.dumps(value, ensure_ascii=True, separators=(",", ":")).encode("utf-8")
    if not 0 < len(payload) <= maximum:
        raise ValueError("response frame exceeds limit")
    output.write(struct.pack(">I", len(payload)) + payload)
    output.flush()


def read_exact(source: BinaryIO, count: int) -> bytes:
    if count == 0:
        return b""
    part = source.read(min(count, _READ_CHUNK_BYTES))
    if len(part) == count:
        return part
    if not part:
        raise EOFError("truncated request frame")
    # Probe once before allocating a multi-chunk assembly buffer: a short read
    # normally precedes immediate EOF on a truncated frame, while frames larger
    # than _READ_CHUNK_BYTES also continue into the bounded read loop below.
    remaining = count - len(part)
    second = source.read(min(remaining, _READ_CHUNK_BYTES))
    if not second:
        raise EOFError("truncated request frame")
    if len(second) == remaining:
        return part + second
    data = bytearray(part)
    data.extend(second)
    readinto = getattr(source, "readinto", None)
    if readinto is not None:
        scratch = bytearray(min(count - len(data), _READ_CHUNK_BYTES))
        with memoryview(scratch) as view:
            while len(data) < count:
                need = count - len(data)
                got = readinto(view[:need] if need < len(scratch) else view)
                if not got:
                    raise EOFError("truncated request frame")
                data.extend(view[:got])
        return bytes(data)
    while len(data) < count:
        chunk = source.read(min(count - len(data), _READ_CHUNK_BYTES))
        if not chunk:
            raise EOFError("truncated request frame")
        data.extend(chunk)
    return bytes(data)


def _compile_admission(raw: bytes) -> dict:
    try:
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


def admission(raw: bytes, *, suppress_warnings: bool = True) -> dict:
    if suppress_warnings:
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            return _compile_admission(raw)
    return _compile_admission(raw)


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
                "intMaxStrDigits": INT_MAX_STR_DIGITS,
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
    with warnings.catch_warnings():
        warnings.simplefilter("ignore")
        while header := source.read(4):
            if len(header) < 4:
                header += read_exact(source, 4 - len(header))
            length = struct.unpack(">I", header)[0]
            if not 4 <= length <= REQUEST_BYTES:
                raise ValueError("request frame exceeds limit")
            ident = struct.unpack(">I", read_exact(source, 4))[0]
            if ident <= previous_id:
                raise ValueError("invalid request ID")
            raw = read_exact(source, length - 4)
            previous_id = ident
            result = admission(raw, suppress_warnings=False)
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
