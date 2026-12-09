"""Check scanner-facing Python facts against CPython's tokenizer."""

from __future__ import annotations

import ast
import codecs
import io
import sys
import tokenize
import unicodedata
import unittest
from collections.abc import Callable
from pathlib import Path
from token import FSTRING_END, FSTRING_MIDDLE, FSTRING_START

CONTINUATIONS = (
    "@wrap\n"
    "async def café(\n"
    "    arg: int,\n"
    "):\n"
    '    """def fake(): pass\n'
    '    still a docstring"""\n'
    "    value = 1 + \\\n"
    "        2\n"
    '    first = "a" "b"; second = value\n'
    "    return first, second\n"
    "final = 0"
)
HAZARDS = Path(__file__).parent / "fixtures" / "expectations" / "python-hazards.py"
BOUNDARY_SOURCE = (
    Path(__file__).resolve().parents[2]
    / "crates/fdu-core/tests/fixtures/python-literal-boundaries.py"
)

LAYOUT_SOURCE = BOUNDARY_SOURCE.with_name("python-layout.py")
LAYOUT_TYPES = {
    tokenize.NEWLINE,
    tokenize.NL,
    tokenize.INDENT,
    tokenize.DEDENT,
    tokenize.ENDMARKER,
}

SCANNER_TOKEN_SOURCE = BOUNDARY_SOURCE.with_name("python-scanner-tokens.py")
SCANNER_TOKEN_KINDS = {
    tokenize.NAME: "name",
    tokenize.NUMBER: "number",
    tokenize.OP: "operator",
}


def tokens(source: bytes) -> list[tokenize.TokenInfo]:
    with io.TextIOWrapper(io.BytesIO(source), encoding="utf-8-sig", newline=None) as text:
        return list(tokenize.generate_tokens(text.readline))


def original_byte_offsets(source: bytes) -> Callable[[tuple[int, int]], int]:
    """Index original line starts and the byte columns of non-ASCII lines."""
    lines: list[tuple[int, int, int, list[int] | None]] = []
    end = 0
    for line_number, original in enumerate(source.splitlines(keepends=True)):
        start = end
        end += len(original)
        if line_number == 0 and original.startswith(codecs.BOM_UTF8):
            start += len(codecs.BOM_UTF8)
            original = original[len(codecs.BOM_UTF8) :]
        body = original.rstrip(b"\r\n")
        columns = None
        if not body.isascii():
            columns = [0]
            for character in body.decode():
                columns.append(columns[-1] + len(character.encode()))
        line_columns = len(body) if columns is None else len(columns) - 1
        lines.append((start, end, line_columns, columns))

    def offset(coordinate: tuple[int, int]) -> int:
        line, column = coordinate
        if line > len(lines):
            return len(source)
        start, end, line_columns, columns = lines[line - 1]
        if column > line_columns:
            return end
        return start + (column if columns is None else columns[column])

    return offset


def native_literal_boundaries(source: bytes) -> list[tuple[str, int, int]]:
    """Project native STRING and f-string delimiter tokens to original byte ranges."""
    offset = original_byte_offsets(source)
    result: list[tuple[str, int, int]] = []
    formatted_depth = 0
    for event in tokens(source):
        if event.type not in {tokenize.STRING, FSTRING_START, FSTRING_END}:
            continue
        start = offset(event.start)
        end = offset(event.end)
        if event.type == FSTRING_START:
            formatted_depth += 1
            kind = (
                "raw_formatted_start"
                if event.string[:2].lower() in {"rf", "fr"}
                else "formatted_start"
            )
            result.append((kind, start, end))
        elif event.type == FSTRING_END:
            formatted_depth -= 1
            result.append(("literal_end", start, end))
        else:
            prefix_size = len(event.string) - len(event.string.lstrip("bBrRuU"))
            prefix = event.string[:prefix_size].lower()
            quote = event.string[prefix_size]
            width = 3 if event.string[prefix_size:].startswith(quote * 3) else 1
            if formatted_depth:
                kind = {
                    "": "text_start",
                    "u": "text_start",
                    "r": "raw_text_start",
                    "b": "bytes_start",
                    "br": "raw_bytes_start",
                    "rb": "raw_bytes_start",
                }[prefix]
                result.append((kind, start, start + prefix_size + width))
            else:
                start += prefix_size
                result.append(("quote_start", start, start + width))
            result.append(("literal_end", end - width, end))
    assert formatted_depth == 0
    return result


def native_scanner_tokens(source: bytes) -> list[tuple[str, int, int]]:
    """Project the CPython scanner tokens to original byte spans."""
    offset = original_byte_offsets(source)
    result: list[tuple[str, int, int]] = []
    formatted_depth = 0
    for event in tokens(source):
        context = "expression" if formatted_depth else "code"
        if event.type == FSTRING_START:
            kind = f"{context}.formatted_start"
            formatted_depth += 1
        elif event.type == FSTRING_END:
            kind = "formatted_end"
            formatted_depth -= 1
        elif event.type == tokenize.STRING:
            kind = f"{context}.string"
        elif kind := SCANNER_TOKEN_KINDS.get(event.type):
            kind = f"{context}.{kind}"
        else:
            continue
        result.append((kind, offset(event.start), offset(event.end)))
    assert formatted_depth == 0
    return result


def native_layout(source: bytes) -> list[tuple[str, int, int]]:
    """Project normalized native layout events to original UTF-8 byte ranges.

    INDENT includes raw leading whitespace. DEDENT and ENDMARKER are zero-width;
    the implicit final NEWLINE maps to a zero-width EOF range as well.
    This is a valid-source oracle; malformed-input recovery is an FDU contract.
    """
    offset = original_byte_offsets(source)
    return [
        (tokenize.tok_name[event.type], offset(event.start), offset(event.end))
        for event in tokens(source)
        if event.type in LAYOUT_TYPES
    ]


def native_declarations(
    source: bytes,
) -> list[tuple[str, str, int | None, int, int, int, int, int]]:
    """Project lexical parents and bytes for declarations in the canonical LF fixtures."""
    line_starts = [0]
    for line in source.splitlines(keepends=True):
        line_starts.append(line_starts[-1] + len(line))
    position = original_byte_offsets(source)
    native = [(event, position(event.start)) for event in tokens(source)]
    result = []
    kinds = {
        ast.ClassDef: "class",
        ast.FunctionDef: "function",
        ast.AsyncFunctionDef: "async_function",
    }

    def walk(node: ast.AST, parent: int | None = None) -> None:
        if isinstance(node, ast.ClassDef | ast.FunctionDef | ast.AsyncFunctionDef):
            assert node.end_lineno is not None and node.end_col_offset is not None
            # AST columns are already UTF-8 bytes; tokenizer columns are characters.
            start = line_starts[node.lineno - 1] + node.col_offset
            end = line_starts[node.end_lineno - 1] + node.end_col_offset
            header = [
                event
                for event, offset in native
                if start <= offset < end and event.type not in LAYOUT_TYPES
            ]
            keyword_index = int(isinstance(node, ast.AsyncFunctionDef))
            assert header[keyword_index].string == (
                "class" if isinstance(node, ast.ClassDef) else "def"
            )
            name = header[keyword_index + 1]
            assert name.type == tokenize.NAME
            assert unicodedata.normalize("NFKC", name.string) == node.name
            groups = 0
            for event in header:
                if event.type != tokenize.OP:
                    continue
                if event.string in {"(", "[", "{"}:
                    groups += 1
                elif event.string in {")", "]", "}"}:
                    groups -= 1
                elif event.string == ":" and groups == 0:
                    result.append(
                        (
                            kinds[type(node)],
                            name.string,
                            parent,
                            start,
                            end,
                            position(name.start),
                            position(name.end),
                            position(event.end),
                        )
                    )
                    break
            else:
                raise AssertionError("native declaration has no header colon")
            parent = start
        for child in ast.iter_child_nodes(node):
            walk(child, parent)

    walk(ast.parse(source))
    return sorted(result, key=lambda item: item[3])


class PythonEventExpectations(unittest.TestCase):
    def test_offsets_index_the_bom_unicode_newlines_and_eof(self):
        offset = original_byte_offsets(codecs.BOM_UTF8 + "x𐐀\r\nπ\rz".encode())
        coordinates = [(1, 0), (1, 1), (1, 2), (1, 3), (2, 1), (2, 2), (3, 0), (4, 0)]
        self.assertEqual([offset(point) for point in coordinates], [3, 4, 8, 10, 12, 13, 13, 14])

    def test_literal_boundaries_match_the_shared_fixture(self):
        source = BOUNDARY_SOURCE.read_bytes()
        ast.parse(source)
        expected = [
            (kind, int(start), int(end))
            for kind, start, end in (
                line.split()
                for line in BOUNDARY_SOURCE.with_suffix(".tsv").read_text().splitlines()
            )
        ]
        self.assertEqual(native_literal_boundaries(source), expected)

    def test_scanner_tokens_match_the_shared_fixture(self):
        source = SCANNER_TOKEN_SOURCE.read_bytes()
        ast.parse(source)
        expected = [
            (kind, int(start), int(end))
            for kind, start, end in (
                line.split()
                for line in SCANNER_TOKEN_SOURCE.with_suffix(".tsv").read_text().splitlines()
            )
        ]
        for ending in (b"\n", b"\r\n", b"\r"):
            for marker in (b"", codecs.BOM_UTF8):
                with self.subTest(ending=ending, marker=marker):
                    normalized = marker + source.replace(b"\n", ending)
                    actual = native_scanner_tokens(normalized)

                    offsets = {
                        value: len(marker)
                        + value
                        + source.count(b"\n", 0, value) * (len(ending) - 1)
                        for _, start, end in expected
                        for value in (start, end)
                    }
                    self.assertEqual(
                        actual,
                        [(kind, offsets[start], offsets[end]) for kind, start, end in expected],
                    )

    def test_scanner_tokens_match_the_pinned_fdu_rollup_adapter(self):
        fixture = SCANNER_TOKEN_SOURCE.with_name("python-scanner-fdu-rollup.py")
        source = fixture.read_bytes()
        ast.parse(source)
        expected = [
            (kind, int(start), int(end))
            for kind, start, end in (
                line.split() for line in fixture.with_suffix(".tsv").read_text().splitlines()
            )
        ]
        self.assertEqual(native_scanner_tokens(source), expected)

    def test_scanner_layout_matches_the_pinned_fdu_rollup_adapter(self):
        fixture = SCANNER_TOKEN_SOURCE.with_name("python-scanner-fdu-rollup.py")
        source = fixture.read_bytes()
        ast.parse(source)
        expected = [
            (kind, int(start), int(end))
            for kind, start, end in (
                line.split() for line in fixture.with_suffix(".layout.tsv").read_text().splitlines()
            )
        ]
        self.assertEqual(native_layout(source), expected)

    def test_declaration_proof_matches_native_source_spans_and_parents(self):
        cases = {
            "callable": BOUNDARY_SOURCE.with_name("python-declaration-callable.py"),
            "class_bases": BOUNDARY_SOURCE.with_name("python-declaration-class-bases.py"),
            "generics": BOUNDARY_SOURCE.with_name("python-declaration-generics.py"),
            "hazards": HAZARDS,
            "identifiers": BOUNDARY_SOURCE.with_name("python-declaration-identifiers.py"),
            "layout": LAYOUT_SOURCE,
            "parameter_markers": BOUNDARY_SOURCE.with_name(
                "python-declaration-parameter-markers.py"
            ),
            "real": SCANNER_TOKEN_SOURCE.with_name("python-scanner-fdu-rollup.py"),
            "scope": HAZARDS.with_name("python.py"),
        }
        actual = []
        for label, fixture in cases.items():
            for row in native_declarations(fixture.read_bytes()):
                values = (label, *("-" if value is None else str(value) for value in row))
                actual.append("\t".join(values))
        expected = BOUNDARY_SOURCE.with_name("python-declaration-proof.tsv")
        self.assertEqual(actual, expected.read_text().splitlines())

    def test_cpython_rejects_invalid_parameters(self):
        fixture = BOUNDARY_SOURCE.with_name("python-declaration-parameter-markers.invalid")
        supported = fixture.with_suffix(".py")
        compile(supported.read_bytes(), supported.name, "exec")
        for header in fixture.read_text().splitlines():
            with self.subTest(header=header):
                source = f"{header}: pass\n"
                debug_binding = "__debug__" in header
                if debug_binding:
                    ast.parse(source)  # Binding validity is checked during compilation.
                with self.assertRaises(SyntaxError) as failure:
                    compile(source, fixture.name, "exec")
                if debug_binding:
                    self.assertEqual(failure.exception.msg, "cannot assign to __debug__")

    def test_cpython_distinguishes_callable_refusal_cases(self):
        fixture = BOUNDARY_SOURCE.with_name("python-declaration-callable.refusals")
        for witness in fixture.read_text().splitlines():
            kind, header = witness.split("\t", 1)
            with self.subTest(header=header):
                source = f"{header}: pass\n"
                if kind == "syntax_error":
                    with self.assertRaises(SyntaxError):
                        compile(source, fixture.name, "exec")
                else:
                    self.assertEqual(kind, "unsupported")
                    compile(source, fixture.name, "exec")

    def test_escaped_triple_quote_does_not_end_the_native_literal(self):
        source = BOUNDARY_SOURCE.with_name("python-escaped-triple-quote.py").read_bytes()
        ast.parse(source)
        self.assertEqual(
            native_literal_boundaries(source), [("quote_start", 4, 7), ("literal_end", 33, 36)]
        )

    def test_continued_short_literal_without_a_close_is_unterminated(self):
        for quote in (b"'", b'"'):
            for ending in (b"\n", b"\r\n", b"\r"):
                with self.subTest(quote=quote, ending=ending), self.assertRaises(SyntaxError):
                    ast.parse(quote + b"before\\" + ending)

    def test_continuations_and_suite_boundaries(self):
        events = tokens(CONTINUATIONS.encode())
        self.assertEqual([event.start[0] for event in events if event.type == tokenize.NL], [2, 3])
        self.assertEqual(
            [event.start[0] for event in events if event.type == tokenize.NEWLINE],
            [1, 4, 6, 8, 9, 10, 11],
        )
        self.assertEqual(
            [
                (event.type, event.start)
                for event in events
                if event.type in {tokenize.INDENT, tokenize.DEDENT}
            ],
            [(tokenize.INDENT, (5, 0)), (tokenize.DEDENT, (11, 0))],
        )
        spellings = [event.string for event in events]
        declaration = spellings.index("async")
        self.assertEqual(spellings[declaration : declaration + 3], ["async", "def", "café"])

    def test_missing_final_newline_still_closes_the_suite(self):
        source = b"class Example:\n    pass"
        events = tokens(source)
        self.assertEqual(
            [(event.type, event.string) for event in events[-3:]],
            [(tokenize.NEWLINE, ""), (tokenize.DEDENT, ""), (tokenize.ENDMARKER, "")],
        )
        self.assertEqual(events[-2].start, (3, 0))

    def test_initial_utf8_marker_preserves_keyword_and_source_spans(self):
        for ending in (b"\n", b"\r\n", b"\r"):
            with self.subTest(ending=ending):
                source = codecs.BOM_UTF8 + b"def function():" + ending + b"    pass" + ending
                offset = original_byte_offsets(source)
                keyword, name, *_ = tokens(source)
                self.assertEqual((keyword.string, name.string), ("def", "function"))
                self.assertEqual((offset(keyword.start), offset(keyword.end)), (3, 6))
                self.assertEqual((offset(name.start), offset(name.end)), (7, 15))
                definition = ast.parse(source).body[0]
                assert isinstance(definition, ast.FunctionDef)
                self.assertEqual(definition.name, "function")

    def test_original_byte_spans_and_adjacent_literals(self):
        for ending in ("\n", "\r\n", "\r"):
            with self.subTest(ending=repr(ending)):
                source = CONTINUATIONS.replace("\n", ending).encode()
                events = tokens(source)
                offset = original_byte_offsets(source)
                name = next(event for event in events if event.string == "café")
                opener = next(event for event in events if event.string == "(")
                name_start = source.index(b"caf\xc3\xa9(")
                self.assertEqual(offset(name.start), name_start)
                self.assertEqual(offset(name.end), name_start + 5)
                self.assertEqual(offset(opener.start), name_start + 5)
                self.assertEqual(offset(opener.end), name_start + 6)
                self.assertEqual(name.end[1] - name.start[1], 4)
                first_newline = next(event for event in events if event.type == tokenize.NL)
                self.assertEqual(
                    source[offset(first_newline.start) : offset(first_newline.end)],
                    ending.encode(),
                )
                self.assertEqual(
                    [event.start[0] for event in events if event.type == tokenize.NEWLINE],
                    [1, 4, 6, 8, 9, 10, 11],
                )
                self.assertEqual(
                    [event.start for event in events if event.type == tokenize.DEDENT],
                    [(11, 0)],
                )
                self.assertEqual(
                    [event.string for event in events if event.type == tokenize.STRING][1:],
                    ['"a"', '"b"'],
                )
                self.assertTrue(any(event.string == ";" for event in events))
                definition = ast.parse(source).body[0]
                assert isinstance(definition, ast.AsyncFunctionDef)
                self.assertEqual(
                    ast.get_docstring(definition), "def fake(): pass\nstill a docstring"
                )

    def test_nested_f_string_boundaries(self):
        source = b"""f'{f"literal {value}"}'"""
        events = tokens(source)
        visible = {FSTRING_START, FSTRING_MIDDLE, FSTRING_END, tokenize.NAME}
        self.assertEqual(
            [event.type for event in events if event.type in visible],
            [FSTRING_START, FSTRING_START, FSTRING_MIDDLE, tokenize.NAME, FSTRING_END, FSTRING_END],
        )
        self.assertIn("value", [event.string for event in events if event.type == tokenize.NAME])

    def test_nested_f_string_keeps_lexical_context(self):
        events = tokens(HAZARDS.read_bytes())
        names = {event.string for event in events if event.type == tokenize.NAME}
        self.assertTrue({"match", "TypeOnly", "inspect_match", "actual_in_case"} <= names)
        self.assertFalse(any(name.startswith("FakePython") for name in names))
        start = next(i for i, event in enumerate(events) if event.type == FSTRING_START)
        end = next(i for i, event in enumerate(events) if event.type == FSTRING_END)
        self.assertTrue(any(event.string == "dict" for event in events[start:end]))
        self.assertTrue(any("FakePythonFString" in event.string for event in events[start:end]))


class PythonLayoutExpectations(unittest.TestCase):
    """Native acceptance only; FDU recovery and every-byte-split replay remain separate."""

    @classmethod
    def setUpClass(cls):
        if sys.implementation.name != "cpython" or sys.version_info[:2] != (3, 12):
            raise RuntimeError("this native acceptance tier requires CPython 3.12")

    def test_layout_matches_the_shared_fixture_in_original_bytes(self):
        source = LAYOUT_SOURCE.read_bytes()
        expected = [
            (kind, int(start), int(end))
            for kind, start, end in (
                line.split() for line in LAYOUT_SOURCE.with_suffix(".tsv").read_text().splitlines()
            )
        ]
        self.assertTrue(expected)
        self.assertFalse(source.endswith(b"\n"))
        for ending in (b"\n", b"\r\n", b"\r"):
            for marker in (b"", codecs.BOM_UTF8):
                with self.subTest(ending=ending, marker=marker):
                    variant = marker + source.replace(b"\n", ending)
                    ast.parse(variant)
                    offsets = {
                        value: len(marker)
                        + value
                        + source.count(b"\n", 0, value) * (len(ending) - 1)
                        for _, start, end in expected
                        for value in (start, end)
                    }
                    self.assertEqual(
                        native_layout(variant),
                        [(kind, offsets[start], offsets[end]) for kind, start, end in expected],
                    )

    def test_fixture_landmarks_distinguish_physical_and_logical_lines(self):
        events = tokens(LAYOUT_SOURCE.read_bytes())
        self.assertEqual(
            [event.start[0] for event in events if event.type == tokenize.NEWLINE],
            [4, 5, 7, 14, 16, 17, 23, 24, 25, 26, 28, 29, 30, 31, 33, 34, 35, 36, 38, 39, 40],
        )
        self.assertEqual(
            [event.start[0] for event in events if event.type == tokenize.NL],
            [1, 2, 3, 8, 9, 10, 11, 12, 13, 18, 19, 20, 21, 22, 27, 32, 37],
        )
        self.assertEqual(
            [(event.start, event.string) for event in events if event.type == tokenize.INDENT],
            [
                ((6, 0), "    "),
                ((25, 0), "        "),
                ((29, 0), "\t"),
                ((30, 0), "\t\t"),
                ((34, 0), " \f    "),
                ((35, 0), "    \f        "),
                ((39, 0), "    "),
                ((40, 0), "        "),
            ],
        )
        self.assertEqual(
            [event.start for event in events if event.type == tokenize.DEDENT],
            [(26, 4), (28, 0), (31, 1), (33, 0), (36, 5), (38, 0), (41, 0), (41, 0)],
        )

    def test_eof_closes_nested_suites_with_and_without_a_final_newline(self):
        source = b"def pending():\n    if True:\n        pass"
        for ending in (b"\n", b"\r\n", b"\r"):
            for final in (b"", ending):
                with self.subTest(ending=ending, final=final):
                    variant = source.replace(b"\n", ending) + final
                    ast.parse(variant)
                    eof = len(variant)
                    self.assertEqual(
                        native_layout(variant)[-4:],
                        [
                            ("NEWLINE", eof - len(final), eof),
                            ("DEDENT", eof, eof),
                            ("DEDENT", eof, eof),
                            ("ENDMARKER", eof, eof),
                        ],
                    )
        for source in (b"", codecs.BOM_UTF8, b"# comment", b"  # comment\n\n"):
            with self.subTest(source=source):
                events = native_layout(source)
                self.assertFalse(any(kind == "NEWLINE" for kind, _, _ in events))
                self.assertEqual(events[-1], ("ENDMARKER", len(source), len(source)))

    def test_original_offsets_keep_formfeed_bom_unicode_and_eof(self):
        source = codecs.BOM_UTF8 + " \f𐐀\r\nπ\rz".encode()
        offset = original_byte_offsets(source)
        coordinates = [(1, 0), (1, 2), (1, 3), (1, 4), (2, 1), (2, 2), (3, 0), (4, 0)]
        self.assertEqual([offset(point) for point in coordinates], [3, 5, 9, 11, 13, 14, 14, 15])

    def test_raw_cr_bom_and_character_columns_are_negative_controls(self):
        source = codecs.BOM_UTF8 + "def café():\r\n    pass".encode()
        native = tokens(source)
        raw_cr = list(tokenize.generate_tokens(io.StringIO("x = 1\ry = 2").readline))
        normalized_cr = tokens(b"x = 1\ry = 2")
        self.assertEqual(
            [event.start[0] for event in raw_cr if event.type == tokenize.NEWLINE], [1]
        )
        self.assertEqual(
            [event.start[0] for event in normalized_cr if event.type == tokenize.NEWLINE], [1, 2]
        )
        raw_bom = list(tokenize.generate_tokens(io.StringIO(source.decode()).readline))
        self.assertNotEqual(raw_bom[0].string, "def")
        self.assertEqual(native[0].string, "def")
        newline = next(event for event in native if event.type == tokenize.NEWLINE)
        self.assertNotEqual(original_byte_offsets(source)(newline.start), newline.start[1])

    def test_malformed_grouping_and_dedent_have_no_native_recovery_oracle(self):
        sources = (
            b"def broken():\n    value = (\nmodule = 2\n",
            b"def broken():\n    pass\n  module = 2\n",
        )
        for source in sources:
            with self.subTest(source=source):
                with self.assertRaises(SyntaxError):
                    ast.parse(source)
                with self.assertRaises((tokenize.TokenError, IndentationError)):
                    native_layout(source)


if __name__ == "__main__":
    unittest.main()
