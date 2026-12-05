"""Labelled original-byte type-alias witnesses and independent forged-candidate controls."""

import argparse
import codecs
import json
import subprocess
import sys
from copy import deepcopy
from pathlib import Path
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compare_python_native_candidate import compare, native_syntax_records


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path)
    args = parser.parse_args()
    if not __debug__ or sys.implementation.name != "cpython" or sys.version_info[:3] != (3, 12, 13):
        parser.error("requires CPython 3.12.13 without optimization")
    projection = "type-aliases"
    text = (
        "# café 🦀\n"
        "type type = ( int ); type \N{KELVIN SIGN}[T] = tuple[T]\n"
        "@decorate\nclass Outer:\n"
        "    type ClassAlias = dict[str, int]\n"
        "    @decorate\n    async def method(self):\n"
        "        if True:\n"
        "            type é = (\n                list[type] # internal comment\n            ); type Other = tuple[int, ...];\n"
        "def outer():\n"
        "    type Local[*Ts, **P] = Callable[P, tuple[*Ts]]\n"
        "type match = tuple[()]; type case = int # trailing comment\n"
        "type = int\nClassic: TypeAlias = list[int]\nFake = 'type Hidden = int'\n"
    )
    labelled = [
        ("type", "type type = ( int )", "( int )", None),
        ("\N{KELVIN SIGN}", "type \N{KELVIN SIGN}[T] = tuple[T]", "tuple[T]", None),
        (
            "ClassAlias",
            "type ClassAlias = dict[str, int]",
            "dict[str, int]",
            "class Outer",
        ),
        (
            "é",
            "type é = (\n                list[type] # internal comment\n            )",
            "(\n                list[type] # internal comment\n            )",
            "async def method",
        ),
        (
            "Other",
            "type Other = tuple[int, ...]",
            "tuple[int, ...]",
            "async def method",
        ),
        (
            "Local",
            "type Local[*Ts, **P] = Callable[P, tuple[*Ts]]",
            "Callable[P, tuple[*Ts]]",
            "def outer",
        ),
        ("match", "type match = tuple[()]", "tuple[()]", None),
        ("case", "type case = int", "int", None),
    ]
    for ending in ("\n", "\r\n", "\r"):
        for bom in (b"", codecs.BOM_UTF8):
            source = bom + text.replace("\n", ending).encode()

            def interval(fragment, source=source, ending=ending):
                raw = fragment.replace("\n", ending).encode()
                begin = source.index(raw)
                return [begin, begin + len(raw)]

            expected = []
            for name, statement, rhs, owner in labelled:
                statement_span = interval(statement)
                name_begin = statement_span[0] + len("type ")
                expected.append(
                    [
                        "type_alias",
                        name,
                        None if owner is None else interval(owner)[0],
                        statement_span,
                        [name_begin, name_begin + len(name.encode())],
                        interval(rhs),
                    ]
                )
            # Repeated short RHS spellings must be anchored inside their own statement.
            for row, (_, statement, rhs, _) in zip(expected, labelled, strict=True):
                offset = (
                    statement.replace("\n", ending)
                    .encode()
                    .index(rhs.replace("\n", ending).encode())
                )
                row[5] = [row[3][0] + offset, row[3][1]]
            observed, error, count = native_syntax_records(source, "labelled.py", projection)
            assert error is None and observed == expected and count == 8, (
                observed,
                error,
                expected,
            )
            result = compare(args.candidate, source, expected, None, projection)
            assert result["status"] == "exact", result
    source = text.encode()
    expected, error, _ = native_syntax_records(source, "labelled.py", projection)
    assert error is None
    for mutate in [
        lambda rows: rows.pop(),
        lambda rows: rows.append(rows[0]),
        lambda rows: rows.reverse(),
        lambda rows: rows[0].__setitem__(0, "class"),
        lambda rows: rows[0].__setitem__(1, "inferred"),
        lambda rows: rows[2].__setitem__(2, None),
        lambda rows: rows[0][3].__setitem__(0, rows[0][3][0] + 1),
        lambda rows: rows[0][4].__setitem__(1, rows[0][4][1] - 1),
        lambda rows: rows[0][5].__setitem__(0, rows[0][5][0] + 1),
    ]:
        forged = deepcopy(expected)
        mutate(forged)
        run = subprocess.CompletedProcess([], 0, json.dumps(forged).encode(), b"")
        with patch("compare_python_native_candidate.subprocess.run", return_value=run):
            assert (
                compare(args.candidate, source, expected, None, projection)["status"] == "mismatch"
            )
    for zero in [
        b"",
        b"type = int\nAlias = list[int]\nAnnotated: TypeAlias = int\ntext='type Fake = int'\n",
    ]:
        rows, error, count = native_syntax_records(zero, "zero.py", projection)
        assert rows == [] and error is None and count == 0
        assert compare(args.candidate, zero, rows, None, projection)["status"] == "exact"
    for refused in [
        b"type Good = int\nif )\n",
        b"type New[T = int] = list[T]\n",
        b"type A = (yield int)\n",
        b"type A = (x := int)\n",
        b"type A = await value\n",
        b"type A[T: (x := int)] = list[T]\n",
        b"type A = (lambda x=(y := int): x)\n",
        b"type A = [(x := int) for y in [1]]\n",
        b"type A = ((x := int) for y in [1])\n",
        b"type A = [(lambda x=(z := int): x) for y in [1]]\n",
        b"type A =\n",
        b"\xff",
        b"# coding: latin-1\ntype A = int\n",
    ]:
        rows, error, _ = native_syntax_records(refused, "refused.py", projection)
        assert rows is None and error is not None, refused
        result = compare(args.candidate, refused, rows, error, projection)
        assert result["status"] == "source_refused", (refused, result)
    # Preserve inherited compiler-profile disagreements as failures, rather than
    # claiming whole-language admission or filtering the source out of a census.
    known_gaps = [b"type A = int\nreturn 1\n", b"type A = [x async for x in gen()]\n"]
    for raw in known_gaps:
        rows, error, _ = native_syntax_records(raw, "compiler-gap.py", projection)
        assert rows is None and error is not None
        result = compare(args.candidate, raw, rows, error, projection)
        assert result["status"] in {"oracle_unavailable", "source_refused"}, result
        print(
            "Compiler admission evidence:",
            json.dumps({"source": raw.decode(), **result}),
        )
    for raw in [
        b"type A = (lambda: (yield int))\n",
        b"type A = (lambda: (x := int))\n",
        b"type A = [(lambda: (x := int)) for y in [1]]\n",
        b"type A = (x async for x in xs)\n",
        b"type A[T: (lambda: (x := int))] = list[T]\n",
    ]:
        rows, error, _ = native_syntax_records(raw, "nested-permissions.py", projection)
        assert error is None
        assert compare(args.candidate, raw, rows, None, projection)["status"] == "exact"
    refused = subprocess.CompletedProcess([], 2, b"[]", b"refused")
    with patch("compare_python_native_candidate.subprocess.run", return_value=refused):
        try:
            compare(args.candidate, source, expected, None, projection)
        except ValueError:
            pass
        else:
            raise AssertionError("refusal emitted a payload")
    print(
        "Python written aliases: eight labelled records across BOM/CRLF/CR, nine forged payloads, zero files and whole-source/3.13 refusals passed"
    )


if __name__ == "__main__":
    main()
