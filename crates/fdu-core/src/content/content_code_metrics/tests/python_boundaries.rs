use super::{
    LINE_WINDOW_BYTES, LexicalContext, UTF8_BOM, assert_python_splits, assert_same_lines, python,
    recorded_by_line, streaming_by_line,
};

fn assert_python_boundaries(parts: &[(&[u8], Option<python::Boundary>)]) {
    let mut source = Vec::new();
    let mut expected = Vec::new();
    for &(bytes, boundary) in parts {
        let start = source.len();
        source.extend_from_slice(bytes);
        if let Some(boundary) = boundary {
            expected.push((boundary, start..source.len()));
        }
    }
    assert_python_boundary_splits(&source, &expected, |_| true);
}

fn assert_python_boundary_splits(
    source: &[u8],
    expected: &[(python::Boundary, std::ops::Range<usize>)],
    keep: impl Fn(python::Boundary) -> bool,
) {
    for split in 0..=source.len() {
        let chunks = [&source[..split], &source[split..]];
        for window in [1, 3, LINE_WINDOW_BYTES] {
            let (empty, _) = streaming_by_line("python", window, &chunks);
            let (observed, sink) = recorded_by_line("python", window, &chunks);
            let label = format!("Python boundaries: split {split}, window {window}");
            assert_eq!(sink.source, source, "{label}");
            let boundaries: Vec<_> = sink
                .python_boundaries
                .into_iter()
                .filter(|&(boundary, _)| keep(boundary))
                .collect();
            assert_eq!(boundaries, expected, "{label}");
            assert_same_lines(&observed, &empty, &label);
        }
    }
}

#[test]
fn python_literal_boundaries_match_the_cpython_fixture() {
    use python::Boundary::{LiteralEnd, LiteralStart, QuoteStart};
    use python::StringKind::{Formatted, RawBytes, RawFormatted};
    let source = include_bytes!("../../../../tests/fixtures/python-literal-boundaries.py");
    let native = include_str!("../../../../tests/fixtures/python-literal-boundaries.tsv");
    let expected: Vec<_> = native
        .lines()
        .map(|line| {
            let mut columns = line.split('\t');
            let boundary = match columns.next().expect("boundary kind") {
                "quote_start" => QuoteStart,
                "literal_end" => LiteralEnd,
                "formatted_start" => LiteralStart(Formatted),
                "raw_formatted_start" => LiteralStart(RawFormatted),
                "raw_bytes_start" => LiteralStart(RawBytes),
                kind => panic!("unexpected boundary kind {kind}"),
            };
            let start = columns.next().expect("start column").parse().expect("byte offset");
            let end = columns.next().expect("end column").parse().expect("byte offset");
            assert!(columns.next().is_none());
            (boundary, start..end)
        })
        .collect();
    assert_python_boundary_splits(source, &expected, |boundary| {
        matches!(boundary, QuoteStart | LiteralStart(_) | LiteralEnd)
    });
}

#[test]
fn python_boundaries_keep_adjacent_quotes_distinct() {
    use python::Boundary::{LiteralEnd, QuoteStart};
    for ending in [b"\n".as_slice(), b"\r\n", b"\r"] {
        assert_python_boundaries(&[
            (UTF8_BOM, None),
            ("café = ".as_bytes(), None),
            (b"'", Some(QuoteStart)),
            (b"text", None),
            (b"'", Some(LiteralEnd)),
            (b"'", Some(QuoteStart)),
            (b"extra", None),
            (b"'", Some(LiteralEnd)),
            (b" r", None),
            (b"\"\"\"", Some(QuoteStart)),
            (ending, None),
            (b"# literal", None),
            (ending, None),
            (b"\"\"\"", Some(LiteralEnd)),
            (b" # real comment", None),
            (ending, None),
        ]);
    }
}

#[test]
fn python_escaped_triple_quotes_stay_inside_the_literal() {
    use python::Boundary::{LiteralEnd, QuoteStart};
    let source = include_bytes!("../../../../tests/fixtures/python-escaped-triple-quote.py");
    assert_python_boundary_splits(source, &[(QuoteStart, 4..7), (LiteralEnd, 33..36)], |_| true);
    assert_python_splits(source, b"ccc#");
    assert_python_boundaries(&[
        (b"\"\"\"", Some(QuoteStart)),
        (b"two backslashes \\\\", None),
        (b"\"\"\"", Some(LiteralEnd)),
    ]);
    assert_python_boundaries(&[
        (b"'''", Some(QuoteStart)),
        (b"escaped quote \\'", None),
        (b"'''", Some(LiteralEnd)),
    ]);
}

#[test]
fn python_boundaries_keep_nested_fstring_fields_and_literals() {
    use python::Boundary::{FieldEnd, FieldStart, FormatStart, LiteralEnd, LiteralStart};
    use python::StringKind::{Bytes, Formatted, RawFormatted};
    assert_python_boundaries(&[
        (UTF8_BOM, None),
        ("café = ".as_bytes(), None),
        (b"rf\"\"\"", Some(LiteralStart(RawFormatted))),
        (b"{{literal}} ", None),
        (b"{", Some(FieldStart)),
        (b"f\"", Some(LiteralStart(Formatted))),
        (b"{", Some(FieldStart)),
        (b"value", None),
        (b"}", Some(FieldEnd)),
        (b"\"", Some(LiteralEnd)),
        (b"!s", None),
        (b":", Some(FormatStart)),
        (b">", None),
        (b"{", Some(FieldStart)),
        (b"width", None),
        (b"}", Some(FieldEnd)),
        (b"}", Some(FieldEnd)),
        (b" ", None),
        (b"{", Some(FieldStart)),
        (b"b'", Some(LiteralStart(Bytes))),
        (b"\\N{", None),
        (b"'", Some(LiteralEnd)),
        (b"}", Some(FieldEnd)),
        (b"\"\"\"", Some(LiteralEnd)),
    ]);
}

#[test]
fn python_boundaries_mark_when_short_format_text_resumes_the_expression() {
    use python::Boundary::{
        FieldEnd, FieldStart, FormatResume, FormatStart, LiteralEnd, LiteralStart,
    };
    use python::StringKind::Formatted;
    assert_python_boundaries(&[
        (b"f\"", Some(LiteralStart(Formatted))),
        (b"{", Some(FieldStart)),
        (b"value", None),
        (b":", Some(FormatStart)),
        (b"fmt", None),
        (b"", Some(FormatResume)),
        (b"\r\n# comment\r\n", None),
        (b"}", Some(FieldEnd)),
        (b"\"", Some(LiteralEnd)),
    ]);
}

#[test]
fn python_boundaries_report_quotes_whose_end_was_never_verified() {
    use python::Boundary::{QuoteContextLost, QuoteStart};
    assert_python_boundaries(&[
        (b"'", Some(QuoteStart)),
        (b"not closed\\\\", None),
        (b"", Some(QuoteContextLost)),
        (b"\r\n", None),
        (b"\"\"\"", Some(QuoteStart)),
        (b"also not closed\r\n", None),
        (b"", Some(QuoteContextLost)),
    ]);
    assert_python_boundaries(&[
        (b"'", Some(QuoteStart)),
        (b"continued\\", None),
        (b"", Some(QuoteContextLost)),
    ]);
}

#[test]
fn python_continued_short_literal_reports_loss_at_eof() {
    use python::Boundary::{QuoteContextLost, QuoteStart};
    for ending in [b"\n".as_slice(), b"\r\n", b"\r"] {
        for quote in [b"'".as_slice(), b"\""] {
            let parts = [
                (quote, Some(QuoteStart)),
                (b"before\\".as_slice(), None),
                (ending, None),
                (b"".as_slice(), Some(QuoteContextLost)),
            ];
            assert_python_boundaries(&parts);
            let source: Vec<_> =
                parts.iter().flat_map(|&(bytes, _)| bytes.iter().copied()).collect();
            assert_python_splits(&source, b"c");
        }
    }
}

#[test]
fn python_continued_short_literals_preserve_quotes_and_code_counts() {
    use python::Boundary::{LiteralEnd, QuoteStart};
    for ending in [b"\n".as_slice(), b"\r\n", b"\r"] {
        for prefix in [b"".as_slice(), b"r", b"b", b"br", b"rb", b"u"] {
            let parts = [
                (prefix, None),
                (b"'", Some(QuoteStart)),
                (b"before\\", None),
                (ending, None),
                (b"# literal", None),
                (b"'", Some(LiteralEnd)),
                (ending, None),
                (b"# real comment", None),
                (ending, None),
            ];
            assert_python_boundaries(&parts);
            let source: Vec<_> =
                parts.iter().flat_map(|&(bytes, _)| bytes.iter().copied()).collect();
            assert_python_splits(&source, b"cc#");
        }
    }
}

fn assert_python_newline_splits(parts: &[(&[u8], Option<python::NewlineMode>)]) {
    let mut source = Vec::new();
    let mut expected = Vec::new();
    let mut expected_endings = Vec::new();
    for &(bytes, mode) in parts {
        let start = source.len();
        source.extend_from_slice(bytes);
        if let Some(mode) = mode {
            expected.push((mode, start));
            expected_endings.extend(start..source.len());
        }
    }
    for split in 0..=source.len() {
        let chunks = [&source[..split], &source[split..]];
        for window in [1, 3, LINE_WINDOW_BYTES] {
            let (empty, _) = streaming_by_line("python", window, &chunks);
            let (observed, sink) = recorded_by_line("python", window, &chunks);
            let label = format!("Python physical newlines: split {split}, window {window}");
            assert_eq!(sink.source, source, "{label}");
            assert_eq!(sink.python_newlines, expected, "{label}");
            let endings: Vec<_> = sink
                .fragments
                .iter()
                .filter(|(context, _)| *context == LexicalContext::LineEnding)
                .flat_map(|(_, span)| span.clone())
                .collect();
            assert_eq!(endings, expected_endings, "{label}");
            assert_same_lines(&observed, &empty, &label);
        }
    }
}

#[test]
fn python_physical_newlines_preserve_modes_and_original_byte_offsets() {
    use python::NewlineMode::{Code, FormatText, FormattedText, OrdinaryLiteral, Replacement};
    for ending in [b"\n".as_slice(), b"\r\n", b"\r"] {
        assert_python_newline_splits(&[
            (UTF8_BOM, None),
            ("café = 1".as_bytes(), None),
            (ending, Some(Code)),
            (b"# comment", None),
            (ending, Some(Code)),
            (ending, Some(Code)),
            (b"text = 'before\\", None),
            (ending, Some(OrdinaryLiteral)),
            (b"# still literal'", None),
            (ending, Some(Code)),
            (b"triple = '''before", None),
            (ending, Some(OrdinaryLiteral)),
            (b"after'''", None),
            (ending, Some(Code)),
            (b"message = f'''outer", None),
            (ending, Some(FormattedText)),
            (b"{(", None),
            (ending, Some(Replacement)),
            (b"f'''inner", None),
            (ending, Some(FormattedText)),
            (b"{'before\\", None),
            (ending, Some(OrdinaryLiteral)),
            (b"after'}'''", None),
            (ending, Some(Replacement)),
            (b"):", None),
            (ending, Some(FormatText)),
            (b">{width}", None),
            (ending, Some(FormatText)),
            (b"} tail'''", None),
            (ending, Some(Code)),
            (b"eof = 1", None),
        ]);
    }
    for source in [b"".as_slice(), UTF8_BOM, b"'not closed", b"f'not closed"] {
        assert_python_newline_splits(&[(source, None)]);
    }
}

#[test]
fn python_physical_newlines_precede_quote_and_format_recovery() {
    use python::NewlineMode::{
        Code, FormatText, FormattedText, Opaque, OrdinaryLiteral, Replacement,
    };
    for ending in [b"\n".as_slice(), b"\r\n", b"\r"] {
        assert_python_newline_splits(&[
            (b"'not closed", None),
            (ending, Some(OrdinaryLiteral)),
            (b"after = 1", None),
            (ending, Some(Code)),
            (b"f\"{value:fmt", None),
            (ending, Some(FormatText)),
            (b"# field comment", None),
            (ending, Some(Replacement)),
            (b"}\"", None),
            (ending, Some(Code)),
            (b"f'not closed", None),
            (ending, Some(FormattedText)),
            (b"opaque", None),
            (ending, Some(Opaque)),
            (b"unterminated tail", None),
        ]);
    }
}
