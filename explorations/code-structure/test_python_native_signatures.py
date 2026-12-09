"""Check authored signature roles and byte spans before whole-file qualification."""

import argparse
import codecs
import sys
from copy import deepcopy
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from compare_python_native_candidate import compare, native_syntax_records


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("candidate", type=Path)
    args = parser.parse_args()

    source = codecs.BOM_UTF8 + (
        "@decorator\r\n"
        "async def outer(\N{KELVIN SIGN}: int = (123), /, value=lambda x: x, "
        "*others: str, required: list[int], e\u0301=(456), **options) -> bytes:\r\n"
        "    def inner(z, *, flag=False): pass\r\n"
        "    def empty(): pass\r\n"
    ).encode("utf-8")

    def byte_span(text):
        token = text.encode("utf-8")
        begin = source.index(token)
        return [begin, begin + len(token)]

    def parameter(kind, name, annotation=None, default=None):
        return [
            kind,
            name,
            byte_span(name),
            None if annotation is None else byte_span(annotation),
            None if default is None else byte_span(default),
        ]

    expected = [
        [
            source.index(b"async def"),
            [
                parameter("positional_only", "\N{KELVIN SIGN}", "int", "123"),
                parameter("positional_or_keyword", "value", default="lambda x: x"),
                parameter("variadic_positional", "others", "str"),
                parameter("keyword_only", "required", "list[int]"),
                parameter("keyword_only", "e\u0301", default="456"),
                parameter("variadic_keyword", "options"),
            ],
            byte_span("bytes"),
        ],
        [
            source.index(b"def inner"),
            [
                parameter("positional_or_keyword", "z"),
                parameter("keyword_only", "flag", default="False"),
            ],
            None,
        ],
        [source.index(b"def empty"), [], None],
    ]
    native, error, count = native_syntax_records(source, "control.py", "signatures")
    if error or native != expected or count != len(expected):
        raise AssertionError((native, error, expected))

    outcome = compare(args.candidate, source, expected, None, "signatures")
    if outcome["status"] != "exact":
        raise AssertionError(outcome)

    wrong_default = deepcopy(expected)
    wrong_default[0][1][0][4] = byte_span("456")
    for wrong in (expected[1:], expected[::-1], wrong_default):
        outcome = compare(args.candidate, source, wrong, None, "signatures")
        if outcome["status"] != "mismatch":
            raise AssertionError(outcome)

    refused = b"def invalid(*,): pass\n"
    _, error, _ = native_syntax_records(refused, "invalid.py", "signatures")
    outcome = compare(args.candidate, refused, None, error, "signatures")
    if error is None or outcome["status"] != "candidate_rejected":
        raise AssertionError((error, outcome))

    print("Python signature controls passed: five roles, original ranges, mismatches, refusal")


if __name__ == "__main__":
    main()
