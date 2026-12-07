use super::{super::Boundary, Context, Kind, Token, TokenSink, layout::LayoutKind};
use crate::content::content_code_metrics::{
    ClassifierSink, CodeMachine, EmptySink, LINE_WINDOW_BYTES, LexicalContext, UTF8_BOM,
};
use std::ops::Range;

#[derive(Clone, Debug, PartialEq, Eq)]
struct Observed {
    label: String,
    span: Range<usize>,
}

fn observed(token: Token<'_>) -> Observed {
    let context = match token.context {
        Context::Code => "code",
        Context::Replacement => "expression",
    };
    let kind = match token.kind {
        Kind::Name(Some(_)) => "name",
        Kind::Name(None) => "incomplete_name",
        Kind::Number => "number",
        Kind::Operator(_) => "operator",
        Kind::Continuation => "continuation",
        Kind::String(_) => "string",
        Kind::FormattedStart(_) => "formatted_start",
        Kind::FormattedEnd => "formatted_end",
        Kind::Layout(kind) => {
            let label = match kind {
                LayoutKind::Newline => "NEWLINE",
                LayoutKind::NonLogicalNewline => "NL",
                LayoutKind::Indent => "INDENT",
                LayoutKind::Dedent => "DEDENT",
                LayoutKind::End => "ENDMARKER",
            };
            return Observed { label: label.to_owned(), span: token.span };
        }
        Kind::ContextLost => "context_lost",
    };
    let label = if matches!(token.kind, Kind::FormattedEnd | Kind::ContextLost) {
        kind.to_owned()
    } else {
        format!("{context}.{kind}")
    };
    Observed { label, span: token.span }
}

impl Observed {
    fn is_layout(&self) -> bool {
        matches!(self.label.as_str(), "NEWLINE" | "NL" | "INDENT" | "DEDENT" | "ENDMARKER")
    }
}

fn replay(source: &[u8], split: usize, window: usize, layout: bool) -> Vec<Observed> {
    let mut actual = replay_events(source, split, window, layout);
    actual.retain(|token| token.is_layout() == layout || token.label == "context_lost");
    actual
}

fn replay_events(source: &[u8], split: usize, window: usize, layout: bool) -> Vec<Observed> {
    let mut actual = Vec::new();
    let observe = |token: Token<'_>| {
        let original = &source[token.span.clone()];
        if let Kind::Name(Some(spelling)) = token.kind {
            assert_eq!(spelling.as_bytes(), original);
        }
        if let Kind::Operator(operator) = &token.kind {
            assert_eq!(operator.as_bytes(), original);
        }
        actual.push(observed(token));
    };
    let sink = if layout { TokenSink::with_layout(observe) } else { TokenSink::new(observe) };
    let mut machine = CodeMachine::new("python", window, sink).expect("Python classifier");
    let mut control = CodeMachine::new("python", window, EmptySink).expect("count-only classifier");
    for chunk in [&source[..split], &source[split..]] {
        machine.push(chunk);
        control.push(chunk);
    }
    machine.finish_unterminated();
    machine.sink.finish();
    control.finish_unterminated();
    assert_eq!(machine.metrics, control.metrics, "split {split}, window {window}");
    actual
}

fn parse_reference(reference: &str) -> Vec<Observed> {
    reference
        .lines()
        .map(|line| {
            let mut fields = line.split('\t');
            let label = fields.next().expect("native token kind").to_owned();
            let start = fields.next().expect("native start").parse().expect("offset");
            let end = fields.next().expect("native end").parse().expect("offset");
            assert!(fields.next().is_none());
            Observed { label, span: start..end }
        })
        .collect()
}

#[test]
fn scanner_tokens_match_native_original_bytes_across_every_split() {
    let canonical = include_bytes!("../../../../../tests/fixtures/python-scanner-tokens.py");
    let reference = include_str!("../../../../../tests/fixtures/python-scanner-tokens.tsv");
    let expected = parse_reference(reference);

    for ending in [b"\n".as_slice(), b"\r\n", b"\r"] {
        for bom in [b"".as_slice(), UTF8_BOM] {
            let mut source = bom.to_vec();
            let mut offsets = vec![bom.len()];
            for &byte in canonical {
                if byte == b'\n' {
                    source.extend_from_slice(ending);
                } else {
                    source.push(byte);
                }
                offsets.push(source.len());
            }
            let expected: Vec<_> = expected
                .iter()
                .map(|item| Observed {
                    label: item.label.clone(),
                    span: offsets[item.span.start]..offsets[item.span.end],
                })
                .collect();
            for split in 0..=source.len() {
                for window in [1, 3, LINE_WINDOW_BYTES] {
                    assert_eq!(
                        replay(&source, split, window, false),
                        expected,
                        "ending {ending:?}, BOM {bom:?}, split {split}, window {window}"
                    );
                }
            }
        }
    }
}

#[test]
fn scanner_tokens_match_the_pinned_fdu_rollup_adapter() {
    // Byte-for-byte FDU example crates/fdu-py/examples/rollup_adapter.py at f72082d0.
    // Blob 390d1885b3126137e0809d8a27f8e75fc55d71ff keeps this witness independent
    // of later example edits. The native oracle checks the same committed snapshot.
    let source = include_bytes!("../../../../../tests/fixtures/python-scanner-fdu-rollup.py");
    let reference = include_str!("../../../../../tests/fixtures/python-scanner-fdu-rollup.tsv");
    let expected = parse_reference(reference);
    for split in [0, 1, source.len() / 2, source.len() - 1, source.len()] {
        for window in [1, 3, LINE_WINDOW_BYTES] {
            assert_eq!(
                replay(source, split, window, false),
                expected,
                "split {split}, window {window}"
            );
        }
    }
}

#[test]
fn name_cap_keeps_the_full_span_and_the_next_complete_token() {
    let name = "é".repeat(4096) + "r";
    let source = format!("{name}\"text\"; match");
    let source = source.as_bytes();
    for split in [0, 1, 255, 256, 257, name.len() - 1, name.len(), name.len() + 1, source.len()] {
        let result = replay(source, split, 3, false);
        assert_eq!(result[0].label, "code.incomplete_name");
        assert_eq!(result[0].span, 0..name.len());
        assert_eq!(result[1].label, "code.string");
        assert_eq!(result[1].span, name.len()..name.len() + 6);
        assert_eq!(result.last().expect("soft keyword").label, "code.name");
    }
}

#[test]
fn ambiguous_dots_and_exponents_keep_native_token_boundaries() {
    let source = b"float_value = 12..real\nreturning = (..., 1e+7, 0b_10, 2.5E-3J, .5j)";
    let expected = [
        ("code.name", b"float_value".as_slice()),
        ("code.operator", b"="),
        ("code.number", b"12."),
        ("code.operator", b"."),
        ("code.name", b"real"),
        ("code.name", b"returning"),
        ("code.operator", b"="),
        ("code.operator", b"("),
        ("code.operator", b"..."),
        ("code.operator", b","),
        ("code.number", b"1e+7"),
        ("code.operator", b","),
        ("code.number", b"0b_10"),
        ("code.operator", b","),
        ("code.number", b"2.5E-3J"),
        ("code.operator", b","),
        ("code.number", b".5j"),
        ("code.operator", b")"),
    ];
    for split in 0..=source.len() {
        let actual = replay(source, split, 1, false);
        let text: Vec<_> =
            actual.iter().map(|item| (item.label.as_str(), &source[item.span.clone()])).collect();
        assert_eq!(text, expected);
    }
}

#[test]
fn uncertainty_keeps_the_confirmed_prefix_and_refuses_later_claims() {
    for source in [
        b"kept = 0x\nclass Fake: pass".as_slice(),
        b"kept = 1e+\nclass Fake: pass",
        b"kept = 0b12\nclass Fake: pass",
        b"kept = 0o78\nclass Fake: pass",
        b"kept = \\ \nclass Fake: pass",
        b"kept = \\x\nclass Fake: pass",
        b"kept = \\\xC3\nclass Fake: pass",
        b"kept = \\",
        b"kept = 'open\nclass Fake: pass",
        b"kept = \xC3\nclass Fake: pass",
        "kept = \u{a0}\nclass Fake: pass".as_bytes(),
        "kept = \u{088f}\nclass Fake: pass".as_bytes(),
    ] {
        for split in 0..=source.len() {
            let result = replay(source, split, 3, false);
            assert_eq!(result.first().expect("trusted prefix").span, 0..4);
            assert_eq!(result.last().expect("context loss").label, "context_lost");
            assert!(!result.iter().any(|item| item.label == "code.continuation"));
            assert!(result.windows(2).all(|pair| pair[0].span.end <= pair[1].span.start));
            assert!(!result.iter().any(|item| &source[item.span.clone()] == b"Fake"));
        }
    }
}

#[test]
fn truncated_utf8_after_backslash_loses_context_without_continuation() {
    let expected = [
        Observed { label: "code.name".to_owned(), span: 0..4 },
        Observed { label: "code.operator".to_owned(), span: 5..6 },
        Observed { label: "context_lost".to_owned(), span: 8..8 },
    ];
    for source in [
        b"kept = \\\xC3\nclass Fake: pass".as_slice(),
        b"kept = \\\xC3\r\nclass Fake: pass",
        b"kept = \\\xC3\rclass Fake: pass",
        b"kept = \\\xE2\x82\nclass Fake: pass",
    ] {
        for split in 0..=source.len() {
            for window in [1, 3, LINE_WINDOW_BYTES] {
                for layout in [false, true] {
                    assert_eq!(
                        replay_events(source, split, window, layout),
                        expected,
                        "source {source:?}, split {split}, window {window}, layout {layout}"
                    );
                }
            }
        }
    }
}

#[test]
fn truncated_utf8_before_quote_loses_context_without_stale_prefix_or_layout() {
    let expected_tokens = [
        Observed { label: "code.name".to_owned(), span: 0..2 },
        Observed { label: "code.operator".to_owned(), span: 3..4 },
        Observed { label: "code.number".to_owned(), span: 5..6 },
        Observed { label: "context_lost".to_owned(), span: 8..8 },
    ];
    let expected_with_layout = [
        Observed { label: "code.name".to_owned(), span: 0..2 },
        Observed { label: "code.operator".to_owned(), span: 3..4 },
        Observed { label: "code.number".to_owned(), span: 5..6 },
        Observed { label: "NEWLINE".to_owned(), span: 6..7 },
        Observed { label: "context_lost".to_owned(), span: 8..8 },
    ];
    for source in [
        b"rb = 1\nr\xC3'hello'\nclass Fake: pass".as_slice(),
        b"rb = 1\nr\xC3'''hello'''\nclass Fake: pass",
    ] {
        for split in 0..=source.len() {
            for window in [1, 3, LINE_WINDOW_BYTES] {
                assert_eq!(
                    replay_events(source, split, window, false),
                    expected_tokens,
                    "source {source:?}, split {split}, window {window}"
                );
                assert_eq!(
                    replay_events(source, split, window, true),
                    expected_with_layout,
                    "source {source:?}, split {split}, window {window}"
                );
            }
        }
    }

    // Before the fix, `ordinary_start` read stale `self.name[1] == b'b'`, deferred
    // `ContextLost`, and passed the fabricated `Ordinary.start` to `layout.begin`,
    // emitting a spurious `DEDENT` or `INDENT` before `context_lost`.
    let suite_prefix = [
        Observed { label: "code.name".to_owned(), span: 0..2 },
        Observed { label: "code.name".to_owned(), span: 3..7 },
        Observed { label: "code.operator".to_owned(), span: 7..8 },
        Observed { label: "NEWLINE".to_owned(), span: 8..9 },
        Observed { label: "INDENT".to_owned(), span: 9..13 },
        Observed { label: "code.name".to_owned(), span: 13..15 },
        Observed { label: "code.operator".to_owned(), span: 16..17 },
        Observed { label: "code.number".to_owned(), span: 18..19 },
        Observed { label: "NEWLINE".to_owned(), span: 19..20 },
    ];
    for (source, loss_offset) in [
        (b"if True:\n    rb = 1\nr\xC3'hello'\nclass Fake: pass".as_slice(), 21),
        (b"if True:\n    rb = 1\n        r\xC3'hello'\nclass Fake: pass".as_slice(), 29),
    ] {
        let mut expected = suite_prefix.to_vec();
        expected
            .push(Observed { label: "context_lost".to_owned(), span: loss_offset..loss_offset });
        for split in 0..=source.len() {
            for window in [1, 3, LINE_WINDOW_BYTES] {
                let events = replay_events(source, split, window, true);
                assert_eq!(events, expected, "source {source:?}, split {split}, window {window}");
            }
        }
    }

    // Verify directly at the `Boundary::QuoteStart` seam (before any string body
    // fragment arrives) that `ordinary_start` immediately reports `ContextLost`
    // and leaves no pending ordinary literal from stale `self.name` bytes.
    let mut direct = Vec::new();
    let mut sink = TokenSink::new(|token| direct.push(observed(token)));
    sink.fragment(LexicalContext::Code, b"rb");
    sink.fragment(LexicalContext::LineEnding, b"\n");
    sink.fragment(LexicalContext::Code, b"r\xC3");
    sink.python_boundary(Boundary::QuoteStart, 1);
    assert!(sink.lost);
    assert!(sink.ordinary.is_none());
    assert_eq!(
        direct,
        [
            Observed { label: "code.name".to_owned(), span: 0..2 },
            Observed { label: "context_lost".to_owned(), span: 4..4 },
        ]
    );
}

#[test]
fn explicit_joins_require_an_adjacent_physical_newline() {
    for ending in [b"\n".as_slice(), b"\r\n", b"\r"] {
        let source = [b"x = 1 + \\".as_slice(), ending, b"  2"].concat();
        for split in 0..=source.len() {
            let actual = replay(&source, split, 1, false);
            assert_eq!(actual[4].label, "code.continuation");
            assert_eq!(&source[actual[4].span.clone()], b"\\");
            assert_eq!(actual[5].label, "code.number");
        }
    }
}

#[test]
fn scanner_layout_matches_native_original_bytes_across_every_split() {
    let canonical = include_bytes!("../../../../../tests/fixtures/python-layout.py");
    let expected = parse_reference(include_str!("../../../../../tests/fixtures/python-layout.tsv"));

    for ending in [b"\n".as_slice(), b"\r\n", b"\r"] {
        for bom in [b"".as_slice(), UTF8_BOM] {
            let mut source = bom.to_vec();
            let mut offsets = vec![bom.len()];
            for &byte in canonical {
                if byte == b'\n' {
                    source.extend_from_slice(ending);
                } else {
                    source.push(byte);
                }
                offsets.push(source.len());
            }
            let mut expected: Vec<_> = expected
                .iter()
                .map(|item| Observed {
                    label: item.label.clone(),
                    span: offsets[item.span.start]..offsets[item.span.end],
                })
                .collect();
            let original_eof = source.len();
            for terminated in [false, true] {
                if terminated {
                    source.extend_from_slice(ending);
                    for item in expected.iter_mut().filter(|item| item.span.start == original_eof) {
                        item.span.end = source.len();
                        if item.label != "NEWLINE" {
                            item.span.start = source.len();
                        }
                    }
                }
                for split in 0..=source.len() {
                    for window in [1, 3, LINE_WINDOW_BYTES] {
                        assert_eq!(
                            replay(&source, split, window, true),
                            expected,
                            "ending {ending:?}, BOM {bom:?}, terminated {terminated}, split {split}, window {window}"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn scanner_layout_handles_joined_indentation_and_format_text() {
    // CPython 3.12 uses the first nonzero indentation before a join, and
    // returns the raw span on the line that supplies the first code token.
    let cases = [
        (
            b"if 1:\n  \\\n    pass\n  pass\n".as_slice(),
            "NEWLINE\t5\t6\nINDENT\t10\t14\nNEWLINE\t18\t19\nNEWLINE\t25\t26\nDEDENT\t26\t26\nENDMARKER\t26\t26",
        ),
        (
            b"f\"{x:fmt\n# comment\n}\"\n",
            "NL\t8\t9\nNL\t18\t19\nNEWLINE\t21\t22\nENDMARKER\t22\t22",
        ),
        (b"f\"\"\"{x:\n>{w}\n}\"\"\"\n", "NEWLINE\t17\t18\nENDMARKER\t18\t18"),
        (b"x = 1\\\n# comment", "NEWLINE\t16\t16\nENDMARKER\t16\t16"),
        (b"\\\n ", "NL\t3\t3\nENDMARKER\t3\t3"),
        (b"x\n  ", "NEWLINE\t1\t2\nNL\t4\t4\nENDMARKER\t4\t4"),
    ];
    for (source, expected) in cases {
        let expected = parse_reference(expected);
        for split in 0..=source.len() {
            assert_eq!(replay(source, split, 1, true), expected, "{source:?}, split {split}");
        }
    }
}

#[test]
fn scanner_layout_stops_at_unverified_indentation_or_grouping() {
    for source in [
        b"x = (]\nclass Fake: pass".as_slice(),
        b"if True:\n    pass\n  class Fake: pass",
        b"if True:\n\tpass\n        class Fake: pass",
        b"x = (1\n",
        b"x = 1 + \\\n",
    ] {
        for split in 0..=source.len() {
            let actual = replay(source, split, 1, true);
            assert_eq!(actual.last().expect("context loss").label, "context_lost");
            assert!(
                !actual.iter().any(|event| matches!(event.label.as_str(), "DEDENT" | "ENDMARKER"))
            );
        }
    }
}

#[test]
fn scanner_layout_matches_the_pinned_fdu_rollup_adapter() {
    let source = include_bytes!("../../../../../tests/fixtures/python-scanner-fdu-rollup.py");
    let reference =
        include_str!("../../../../../tests/fixtures/python-scanner-fdu-rollup.layout.tsv");
    let expected = parse_reference(reference);
    for split in [0, 1, source.len() / 2, source.len() - 1, source.len()] {
        for window in [1, 3, LINE_WINDOW_BYTES] {
            assert_eq!(
                replay(source, split, window, true),
                expected,
                "split {split}, window {window}"
            );
        }
    }
}

#[test]
fn scanner_layout_preserves_verified_module_boundaries_after_grammar_errors() {
    let missing = include_bytes!(
        "../../../../../../../explorations/code-structure/fixtures/bounds/missing-closer.py.in"
    );
    let complete = include_bytes!(
        "../../../../../../../explorations/code-structure/fixtures/bounds/verified-dedent.py.in"
    );
    for (source, verified) in [(missing.as_slice(), false), (complete.as_slice(), true)] {
        let after = source
            .windows(b"def after".len())
            .position(|part| part == b"def after")
            .expect("suffix declaration");
        for split in 0..=source.len() {
            let actual = replay(source, split, 1, true);
            let module_boundary =
                actual.iter().any(|event| event.label == "DEDENT" && event.span == (after..after));
            assert_eq!(module_boundary, verified, "split {split}");
            assert_eq!(
                actual.last().expect("terminal event").label,
                if verified { "ENDMARKER" } else { "context_lost" }
            );
        }
    }
}

#[test]
fn scanner_layout_applies_native_grouping_limit_across_formatted_fields() {
    for (outer, literal, fits) in [
        (198, "f\"{(x)}\"", true),
        (199, "f\"{(x)}\"", false),
        (199, "f\"{x}\"", true),
        (200, "f\"{x}\"", false),
        (198, "f\"{f'{x}'}\"", true),
        (199, "f\"{f'{x}'}\"", false),
    ] {
        let source = format!("{}{literal}{}\n", "(".repeat(outer), ")".repeat(outer));
        for split in 0..=source.len() {
            let actual = replay(source.as_bytes(), split, 3, true);
            assert_eq!(
                actual.last().expect("terminal event").label,
                if fits { "ENDMARKER" } else { "context_lost" },
                "outer {outer}, literal {literal}, split {split}"
            );
        }
    }
}

#[test]
fn scanner_preserves_combined_token_and_layout_order() {
    let source = b"if True:\r\n    \"\"\"doc\r\n    continued\"\"\"\r\n    result = f\"\"\"{(\r\n        value\r\n    )}\"\"\"\r\nafter = result\r\n";
    let ordinary = replay_events(source, 0, LINE_WINDOW_BYTES, false);
    for split in 0..=source.len() {
        for window in [1, 3, LINE_WINDOW_BYTES] {
            let events = replay_events(source, split, window, true);
            let layout_disabled = events.iter().filter(|event| !event.is_layout());
            assert!(ordinary.iter().eq(layout_disabled), "split {split}, window {window}");
            assert!(events.windows(2).all(|pair| pair[0].span.start <= pair[1].span.start));

            let indent =
                events.iter().position(|event| event.label == "INDENT").expect("suite indentation");
            assert_eq!(events[indent - 1].label, "NEWLINE");
            assert_eq!(&source[events[indent - 1].span.clone()], b"\r\n");
            assert_eq!(events[indent + 1].label, "code.string");

            let field = events
                .iter()
                .position(|event| event.label == "NL")
                .expect("replacement-field continuation");
            assert_eq!(events[field + 1].label, "expression.name");
            assert_eq!(&source[events[field + 1].span.clone()], b"value");

            let dedent =
                events.iter().position(|event| event.label == "DEDENT").expect("module dedent");
            assert_eq!(events[dedent - 1].label, "NEWLINE");
            assert_eq!(&source[events[dedent + 1].span.clone()], b"after");
        }
    }
}
