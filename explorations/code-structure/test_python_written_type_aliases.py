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
from collect_python_binding_oracle import UnsupportedSourceEncoding, class_base_loads
from compare_python_corpus import native
from compare_python_native_candidate import compare, native_syntax_records


def annotation_scope_controls(candidate):
    # Compile without evaluating aliases: names and awaitables are intentionally unbound.
    cases = {
        True: [
            "((await f()) for x in xs)",
            "(x for x in xs if await f())",
            "(x for x in xs for y in await f())",
            "((x for x in await f()) for y in ys)",
            "(x for x in ((await f()) for y in ys))",
            "([await f() for y in ys] for x in xs)",
            "((lambda y=await f(): y) for x in xs)",
            "(lambda y=((await f()) for x in xs): y)",
            "((lambda: (v := int)) for x in xs)",
            "((lambda: (yield int)) for x in xs)",
            "((lambda: (yield from xs)) for x in xs)",
            "(x async for x in xs)",
            "([y async for y in ys] for x in xs)",
            "(lambda: [(v := int) for x in xs])",
            "(lambda: ((await f()) for x in xs))",
        ],
        False: [
            "(x for x in await f())",
            "(x for x in (y for y in await f()))",
            "(x for x in [await f() for y in ys])",
            "[await f() for x in xs]",
            "{await f() for x in xs}",
            "{x: await f() for x in xs}",
            "(((await f()) for x in xs), await f())",
            "((v := int) for x in xs)",
            "(x for x in xs if (v := int))",
            "(x for x in xs for y in (v := int))",
            "((yield int) for x in xs)",
            "((yield from xs) for x in xs)",
            "((lambda y=(v := int): y) for x in xs)",
            "((lambda y=(yield int): y) for x in xs)",
            "((await (v := f())) for x in xs)",
            "((await (yield int)) for x in xs)",
            "((await (yield from xs)) for x in xs)",
            "(lambda: await f())",
            "((lambda: await f()) for x in xs)",
            "(lambda y=(lambda: await f()): y)",
            "[x async for x in xs]",
            "{x async for x in xs}",
            "{x: int async for x in xs}",
            "(lambda: [x async for x in xs])",
            "(x for x in [y async for y in ys])",
            "[x for x in xs if [y async for y in ys]]",
            "[x for x in (lambda: (v := int))]",
            "(x for x in xs for y in (lambda: (v := int)))",
        ],
    }
    count = 0
    for accepted, expressions in cases.items():
        for expression in expressions:
            for statement in (
                f"type A = {expression}",
                f"type A[T: {expression}] = list[T]",
                f"type A[T: (int, {expression})] = list[T]",
            ):
                source = f"type Good = int\n{statement}\n".encode()
                rows, error, _ = native_syntax_records(
                    source, "annotation-scope.py", "type-aliases"
                )
                assert (error is None) == accepted, (source, error)
                result = compare(candidate, source, rows, error, "type-aliases")
                assert result["status"] == ("exact" if accepted else "source_refused"), (
                    source,
                    result,
                )
                count += 1
    print(
        f"Annotation scopes: {count} paired CPython/native RHS, bound and constraint controls passed"
    )


def future_directive_controls(candidate):
    barry = "from __future__ import barry_as_FLUFL"
    angle_alias = "type A = int if 1 <> 2 else str"
    cases = [
        (True, '"doc" "string"; from __future__ import annotations'),
        (True, "from __future__ import (division, annotations as flag,)"),
        (True, "from .__future__ import annotations"),
        (True, "from elsewhere.__future__ import unknown"),
        (True, f"{barry}\n{angle_alias}"),
        (True, f"{barry}; {angle_alias}"),
        (True, f"{barry}\ntype A = Literal[f'{1} <> != {{1 <> 2}}'] # != <>"),
        (
            True,
            "from __futur\uff45__ import barry_as_\uff26\uff2c\uff35\uff26\uff2c\n" + angle_alias,
        ),
        (
            True,
            "from .__future__ import barry_as_FLUFL\ntype A = int if 1 != 2 else str",
        ),
        (False, 'f"doc"; from __future__ import annotations'),
        (False, 'b"doc"; from __future__ import annotations'),
        (False, '"first"\n"second"\nfrom __future__ import annotations'),
        (
            False,
            "from __future__ import annotations; pass; from __future__ import annotations",
        ),
        (False, "if False:\n    from __future__ import annotations"),
        (False, "pass\nfrom .__futur\uff45__ import annotations"),
        (False, "from .__future__ import unknown"),
        (False, "from __future__ import *"),
        (False, "from __future__ import braces"),
        (False, f"{barry}\ntype A = int if 1 != 2 else str"),
        (False, f"{barry}\ntype A = Literal[f'{{1 != 2}}']"),
        (False, f"{barry}\ntype A = int if 1 < > 2 else str"),
        (False, "from .__future__ import barry_as_FLUFL\n" + angle_alias),
        (False, angle_alias),
    ]
    for accepted, prefix in cases:
        source = f"{prefix}\ntype Good = tuple[int, ...]\n".encode()
        rows, error, _ = native_syntax_records(source, "future-directive.py", "type-aliases")
        assert (error is None) == accepted, (source, error)
        comparison = compare(candidate, source, rows, error, "type-aliases")
        assert comparison["status"] == ("exact" if accepted else "source_refused"), (
            source,
            comparison,
        )
    print(f"Future directives: {len(cases)} compiler and original-byte controls passed")


def encoding_cookie_controls(candidate):
    cases = [
        ("first_utf8", "# coding: utf-8\n", "", True, True),
        ("second_utf8", "# comment\n# coding: UTF_8\n", "", True, True),
        ("blank_second_utf8", "\n# coding: utf-8\n", "", True, True),
        ("first_latin1", "# coding: latin-1\n", "", True, False),
        ("second_latin1", "# comment\n# coding: latin-1\n", "", True, False),
        ("first_unknown", "# coding: no-such-codec\n", "", False, False),
        ("second_unknown", "# comment\n# coding: no-such-codec\n", "", False, False),
        ("late_latin1", "# comment\n", "# coding: latin-1\n", True, True),
        ("late_unknown", "# comment\n", "# coding: no-such-codec\n", True, True),
        ("code_first", "value = 1\n# coding: latin-1\n", "", True, True),
        ("string_lookalike", "text = '# coding: latin-1'\n", "", True, True),
    ]
    count = 0
    for ending in ("\n", "\r\n", "\r"):
        for bom in (b"", codecs.BOM_UTF8):
            for label, prefix, suffix, compilable, supported in cases:
                body = (
                    "class Ω(Base):\n    type \N{KELVIN SIGN} = (list[int])\n"
                    if supported
                    else "class C(Base):\n    type A = (list[int])\n"
                )
                source = bom + (prefix + body + suffix).replace("\n", ending).encode()
                compiler_admitted = True
                try:
                    compile(source, label, "exec", dont_inherit=True, optimize=0)
                except SyntaxError:
                    compiler_admitted = False
                assert compiler_admitted == (compilable and (supported or not bom)), (
                    label,
                    ending,
                    bom,
                    compiler_admitted,
                )
                rows, error, total = native_syntax_records(source, label, "type-aliases")
                assert (error is None) == supported, (label, ending, bom, error)
                result = compare(candidate, source, rows, error, "type-aliases")
                assert result["status"] == ("exact" if supported else "source_refused"), (
                    label,
                    ending,
                    bom,
                    result,
                )
                declarations, declaration_error, declaration_total = native(source, label)
                assert (declaration_error is None) == supported, (
                    label,
                    ending,
                    bom,
                    declaration_error,
                )
                if supported:
                    begin = source.index("type \N{KELVIN SIGN}".encode())
                    name = source.index("\N{KELVIN SIGN}".encode())
                    rhs = source.index(b"(list[int])")
                    assert (
                        rows
                        == [
                            [
                                "type_alias",
                                "\N{KELVIN SIGN}",
                                source.index(b"class "),
                                [begin, rhs + len(b"(list[int])")],
                                [name, name + len("\N{KELVIN SIGN}".encode())],
                                [rhs, rhs + len(b"(list[int])")],
                            ]
                        ]
                        and total == 1
                    ), (source, rows)
                    assert declaration_total == 1
                    assert (
                        compare(candidate, source, declarations, None, "declarations")["status"]
                        == "exact"
                    )
                    bases = class_base_loads(source, label)
                    base = source.index(b"Base")
                    assert len(bases) == 1 and bases[0]["base_span"] == [base, base + 4]
                    assert bases[0]["source_text"] == "Base"
                else:
                    try:
                        class_base_loads(source, label)
                    except (SyntaxError, UnsupportedSourceEncoding):
                        pass
                    else:
                        raise AssertionError((label, ending, bom, "binding oracle admitted"))
                count += 1
    # The third physical line is comment text, even when no LF occurs anywhere.
    source = b"# comment\rtype A = int\r# coding: latin-1\r"
    compile(source, "minimal.py", "exec", dont_inherit=True, optimize=0)
    expected = [["type_alias", "A", None, [10, 22], [15, 16], [19, 22]]]
    rows, error, total = native_syntax_records(source, "minimal.py", "type-aliases")
    assert rows == expected and error is None and total == 1, (rows, error, total)
    assert compare(candidate, source, expected, None, "type-aliases")["status"] == "exact"
    print(
        f"Encoding cookies: {count + 1} direct compiler/native/oracle physical-line controls passed"
    )


def class_annotation_scope_controls(candidate):
    # The nearest lexical body controls whether an alias sees a class namespace.
    declarations = (
        ("type A = {expression}", "RHS"),
        ("type A[T: {expression}] = list[T]", "bound"),
        ("type A[T: (int, {expression})] = list[T]", "constraint"),
    )
    owners = (
        ("", "", True),
        ("def outer():\n", "    ", True),
        ("class C:\n    def method(self):\n", "        ", True),
        ("class C:\n    async def method(self):\n", "        ", True),
        ("class C:\n", "    ", False),
        ("class C:\n    if True:\n", "        ", False),
        ("class C:\n    class Nested:\n", "        ", False),
        ("def outer():\n    class C:\n", "        ", False),
    )
    expressions = (
        "(lambda: 1)",
        "(x for x in values)",
        "[x for x in values]",
        "{x for x in values}",
        "{x: int for x in values}",
        "(lambda: 1 <> 2)",
    )
    projection = "type-aliases"
    count = 0
    for template, field in declarations:
        for header, indent, admitted in owners:
            for expression in expressions:
                future = "from __future__ import barry_as_FLUFL\n" if "<>" in expression else ""
                statement = template.format(expression=expression)
                source = f"{future}type Good = int\n{header}{indent}{statement}\n".encode()
                rows, error, _ = native_syntax_records(source, "class-annotation.py", projection)
                assert (error is None) == admitted, (field, source, error)
                result = compare(candidate, source, rows, error, projection)
                assert result["status"] == ("exact" if admitted else "source_refused"), (
                    field,
                    source,
                    result,
                )
                count += 1
    print(f"Class annotation scopes: {count} paired compiler and native controls passed")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path)
    args = parser.parse_args()
    if not __debug__ or sys.implementation.name != "cpython" or sys.version_info[:3] != (3, 12, 13):
        parser.error("requires CPython 3.12.13 without optimization")
    encoding_cookie_controls(args.candidate)
    annotation_scope_controls(args.candidate)
    class_annotation_scope_controls(args.candidate)
    future_directive_controls(args.candidate)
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
    known_gaps = [b"type A = int\nreturn 1\n"]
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
