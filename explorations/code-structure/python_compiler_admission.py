"""Explicit CPython compile-only and original-byte eligibility observations for QA."""

import re
import tokenize
import warnings

COMPILER_PROFILE = {
    "implementation": "CPython",
    "version": "3.12.13",
    "mode": "exec",
    "flags": 0,
    "dont_inherit": True,
    "optimize": 0,
    "input": "original_bytes",
    "warnings": "ignore",
}
PHYSICAL_LINES = re.compile(rb"[^\r\n]*(?:\r\n|\r|\n|$)")


def compiler_admission(source: bytes, filename: str) -> dict:
    try:
        with warnings.catch_warnings():
            warnings.simplefilter("ignore")
            compile(source, filename, "exec", flags=0, dont_inherit=True, optimize=0)
    except SyntaxError as error:
        return {
            "status": "refused",
            "kind": type(error).__name__,
            "message": error.msg,
            "line": error.lineno,
            "offset": error.offset,
        }
    except (ValueError, OverflowError, RecursionError, MemoryError) as error:
        return {"status": "unavailable", "kind": type(error).__name__, "message": str(error)}
    return {"status": "accepted"}


def projection_encoding(source: bytes) -> dict:
    lines = (line.group() for line in PHYSICAL_LINES.finditer(source))
    try:
        encoding, _ = tokenize.detect_encoding(lambda: next(lines, b""))
        if encoding not in {"utf-8", "utf-8-sig"}:
            return {"status": "excluded", "encoding": encoding}
        source.decode("utf-8")
    except (SyntaxError, UnicodeDecodeError) as error:
        return {"status": "invalid", "kind": type(error).__name__, "message": str(error)}
    return {"status": "eligible", "encoding": encoding}


def combined_outcome(compiler: str, encoding: str, extraction: str) -> str:
    if compiler == "unavailable" or extraction in {"candidate_failed", "reference_failed"}:
        return "unavailable"
    if compiler == "refused":
        return "compiler_refused"
    if encoding != "eligible":
        return "encoding_unavailable"
    if extraction != "exact":
        return "extraction_unqualified"
    return "exact"
