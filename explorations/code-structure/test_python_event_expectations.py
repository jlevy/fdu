"""Check scanner-facing Python facts against CPython's tokenizer."""

from __future__ import annotations

import ast
import codecs
import io
import tokenize
import unittest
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

SCANNER_TOKEN_SOURCE = BOUNDARY_SOURCE.with_name("python-scanner-tokens.py")
SCANNER_TOKEN_KINDS = {
    tokenize.NAME: "name",
    tokenize.NUMBER: "number",
    tokenize.OP: "operator",
}


def tokens(source: bytes) -> list[tokenize.TokenInfo]:
    with io.TextIOWrapper(io.BytesIO(source), encoding="utf-8-sig", newline=None) as text:
        return list(tokenize.generate_tokens(text.readline))


def byte_offset(lines: list[bytes], coordinate: tuple[int, int]) -> int:
    line, column = coordinate
    prefix = sum(map(len, lines[: line - 1]))
    if line > len(lines):
        return prefix
    original = lines[line - 1]
    marker_size = 0
    if line == 1 and original.startswith(codecs.BOM_UTF8):
        marker_size = len(codecs.BOM_UTF8)
    text = original[marker_size:].rstrip(b"\r\n").decode()
    if column > len(text):
        return prefix + len(original)
    return prefix + marker_size + len(text[:column].encode())


def native_literal_boundaries(source: bytes) -> list[tuple[str, int, int]]:
    """Project native STRING and f-string delimiter tokens to original byte ranges."""
    lines = source.splitlines(keepends=True)
    result: list[tuple[str, int, int]] = []
    formatted_depth = 0
    for event in tokens(source):
        if event.type not in {tokenize.STRING, FSTRING_START, FSTRING_END}:
            continue
        start = byte_offset(lines, event.start)
        end = byte_offset(lines, event.end)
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
    lines = source.splitlines(keepends=True)
    result: list[tuple[str, int, int]] = []
    formatted_depth = 0
    for event in tokens(source):
        start = byte_offset(lines, event.start)
        end = byte_offset(lines, event.end)
        context = "expression" if formatted_depth else "code"
        if event.type == FSTRING_START:
            result.append((f"{context}.formatted_start", start, end))
            formatted_depth += 1
        elif event.type == FSTRING_END:
            result.append(("formatted_end", start, end))
            formatted_depth -= 1
        elif event.type == tokenize.STRING:
            result.append((f"{context}.string", start, end))
        elif kind := SCANNER_TOKEN_KINDS.get(event.type):
            result.append((f"{context}.{kind}", start, end))
    assert formatted_depth == 0
    return result


class PythonEventExpectations(unittest.TestCase):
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
                lines = source.splitlines(keepends=True)
                keyword, name, *_ = tokens(source)
                self.assertEqual((keyword.string, name.string), ("def", "function"))
                self.assertEqual(
                    (byte_offset(lines, keyword.start), byte_offset(lines, keyword.end)), (3, 6)
                )
                self.assertEqual(
                    (byte_offset(lines, name.start), byte_offset(lines, name.end)), (7, 15)
                )
                definition = ast.parse(source).body[0]
                assert isinstance(definition, ast.FunctionDef)
                self.assertEqual(definition.name, "function")

    def test_original_byte_spans_and_adjacent_literals(self):
        for ending in ("\n", "\r\n", "\r"):
            with self.subTest(ending=repr(ending)):
                source = CONTINUATIONS.replace("\n", ending).encode()
                events = tokens(source)
                lines = source.splitlines(keepends=True)
                name = next(event for event in events if event.string == "café")
                opener = next(event for event in events if event.string == "(")
                name_start = source.index(b"caf\xc3\xa9(")
                self.assertEqual(byte_offset(lines, name.start), name_start)
                self.assertEqual(byte_offset(lines, name.end), name_start + 5)
                self.assertEqual(byte_offset(lines, opener.start), name_start + 5)
                self.assertEqual(byte_offset(lines, opener.end), name_start + 6)
                self.assertEqual(name.end[1] - name.start[1], 4)
                first_newline = next(event for event in events if event.type == tokenize.NL)
                self.assertEqual(
                    source[
                        byte_offset(lines, first_newline.start) : byte_offset(
                            lines, first_newline.end
                        )
                    ],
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


if __name__ == "__main__":
    unittest.main()
