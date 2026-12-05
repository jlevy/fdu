"""Independent CPython/tokenize witnesses for explicit written PEP 695 aliases."""

import io
import tokenize


def written_rhs_span(source, node, span):
    """Keep outer grouping and internal trivia; exclude a trailing separator/comment."""
    begin, end = span(node)
    raw = source[begin:end]
    lines = raw.splitlines(keepends=True)

    def byte(position):
        line, column = position
        return (
            begin
            + sum(map(len, lines[: line - 1]))
            + len(lines[line - 1].decode("utf-8")[:column].encode("utf-8"))
        )

    with io.TextIOWrapper(io.BytesIO(raw), encoding="utf-8", newline=None) as text:
        events = list(tokenize.generate_tokens(text.readline))
    depth = 0
    after_equal = False
    for event in events:
        if event.type in {
            tokenize.COMMENT,
            tokenize.NL,
            tokenize.NEWLINE,
            tokenize.ENDMARKER,
        }:
            continue
        if after_equal:
            return [byte(event.start), end]
        if event.type != tokenize.OP:
            continue
        if event.string in "([{":
            depth += 1
        elif event.string in ")]}":
            depth -= 1
        elif event.string == "=" and depth == 0:
            after_equal = True
    raise ValueError("type alias has no written RHS")


def alias_record(source, node, parent, span):
    name_span = span(node.name)
    return [
        "type_alias",
        source[slice(*name_span)].decode("utf-8"),
        parent,
        span(node),
        name_span,
        written_rhs_span(source, node, span),
    ]
