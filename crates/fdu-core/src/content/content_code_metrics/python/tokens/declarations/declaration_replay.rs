use super::*;
use crate::content::content_code_metrics::python::tokens::TokenSink;
use crate::content::content_code_metrics::{CodeMachine, EmptySink, LINE_WINDOW_BYTES, UTF8_BOM};

const CALLABLE_FIXTURE: &[u8] =
    include_bytes!("../../../../../../tests/fixtures/python-declaration-callable.py");

fn replay(
    source: &[u8],
    split: usize,
    window: usize,
    limits: Limits,
    lose_at: Option<usize>,
) -> (Vec<Declaration>, Option<Stop>) {
    let mut proof = Proof::new(limits);
    let mut injected = false;
    let sink = TokenSink::with_layout(|token: Token<'_>| {
        if !injected && lose_at.is_some_and(|offset| token.span.start >= offset) {
            proof.observe(&Token {
                context: Context::Code,
                span: token.span.start..token.span.start,
                kind: Kind::ContextLost,
            });
            injected = true;
        }
        proof.observe(&token);
    });
    let mut machine = CodeMachine::new("python", window, sink).expect("Python observer");
    let mut control = CodeMachine::new("python", window, EmptySink).expect("Python counter");
    for chunk in [&source[..split], &source[split..]] {
        machine.push(chunk);
        control.push(chunk);
    }
    machine.finish_unterminated();
    machine.sink.finish();
    control.finish_unterminated();
    assert_eq!(machine.metrics, control.metrics);
    drop(machine);
    proof.finish()
}

fn expected(case: &str) -> Vec<Declaration> {
    include_str!("../../../../../../tests/fixtures/python-declaration-proof.tsv")
        .lines()
        .filter_map(|line| {
            let fields: Vec<_> = line.split('\t').collect();
            assert_eq!(fields.len(), 9);
            if fields[0] != case {
                return None;
            }
            let offset = |index: usize| fields[index].parse().expect("native UTF-8 offset");
            Some(Declaration {
                kind: match fields[1] {
                    "class" => DeclarationKind::Class,
                    "function" => DeclarationKind::Function,
                    "async_function" => DeclarationKind::AsyncFunction,
                    _ => panic!("unexpected native declaration kind"),
                },
                name: fields[2].to_owned(),
                parent: (fields[3] != "-").then(|| offset(3)),
                span: offset(4)..offset(5),
                name_span: offset(6)..offset(7),
                header_end: offset(8),
            })
        })
        .collect()
}

#[test]
fn declarations_match_native_spans_and_lexical_parents_at_every_split() {
    let cases = [
        ("scope", include_bytes!("../../../../../../../../explorations/code-structure/fixtures/expectations/python.py").as_slice()),
        ("hazards", include_bytes!("../../../../../../../../explorations/code-structure/fixtures/expectations/python-hazards.py").as_slice()),
        ("layout", include_bytes!("../../../../../../tests/fixtures/python-layout.py").as_slice()),
        ("identifiers", include_bytes!("../../../../../../tests/fixtures/python-declaration-identifiers.py").as_slice()),
        ("generics", include_bytes!("../../../../../../tests/fixtures/python-declaration-generics.py").as_slice()),
        ("class_bases", include_bytes!("../../../../../../tests/fixtures/python-declaration-class-bases.py").as_slice()),
        ("parameter_markers", include_bytes!("../../../../../../tests/fixtures/python-declaration-parameter-markers.py").as_slice()),
        ("callable", CALLABLE_FIXTURE),
    ];
    for (case, source) in cases {
        let wanted = expected(case);
        for split in 0..=source.len() {
            for window in [1, 3, LINE_WINDOW_BYTES] {
                let (actual, stop) = replay(source, split, window, Limits::default(), None);
                assert_eq!(stop, None, "{case}: split {split}, window {window}");
                assert_eq!(actual, wanted, "{case}: split {split}, window {window}");
            }
        }
    }
}

#[test]
fn original_byte_spans_survive_bom_and_each_physical_line_ending() {
    let layout = include_bytes!("../../../../../../tests/fixtures/python-layout.py");
    for (case, canonical) in [("layout", layout.as_slice()), ("callable", CALLABLE_FIXTURE)] {
        alternate_physical_line_endings(case, canonical);
    }
}

fn alternate_physical_line_endings(case: &str, canonical: &[u8]) {
    for ending in [b"\n".as_slice(), b"\r\n", b"\r"] {
        for marker in [b"".as_slice(), UTF8_BOM] {
            let mut source = marker.to_vec();
            let mut offsets = vec![source.len()];
            for &byte in canonical {
                if byte == b'\n' {
                    source.extend_from_slice(ending);
                } else {
                    source.push(byte);
                }
                offsets.push(source.len());
            }
            let offset = |position: usize| offsets[position];
            let wanted: Vec<_> = expected(case)
                .into_iter()
                .map(|mut record| {
                    record.parent = record.parent.map(offset);
                    record.span = offset(record.span.start)..offset(record.span.end);
                    record.name_span = offset(record.name_span.start)..offset(record.name_span.end);
                    record.header_end = offset(record.header_end);
                    record
                })
                .collect();
            for split in [0, 1, source.len() / 2, source.len() - 1, source.len()] {
                let (actual, stop) = replay(&source, split, 1, Limits::default(), None);
                assert_eq!(stop, None);
                assert_eq!(actual, wanted);
            }
        }
    }
}

#[test]
fn real_fdu_source_matches_all_native_declarations() {
    let source = include_bytes!("../../../../../../tests/fixtures/python-scanner-fdu-rollup.py");
    let wanted = expected("real");
    for split in 0..=source.len() {
        for window in [1, 3, LINE_WINDOW_BYTES] {
            let (actual, stop) = replay(source, split, window, Limits::default(), None);
            assert_eq!(stop, None, "split {split}, window {window}");
            assert_eq!(actual, wanted, "split {split}, window {window}");
        }
    }
}

#[test]
fn unsupported_or_malformed_headers_never_resume_at_later_keywords() {
    for source in [
        "def bad(x: list[]): pass\nclass After: pass\n",
        "def bad(x: list[int:]): pass\nclass After: pass\n",
        "def bad(x: list[int][str]): pass\nclass After: pass\n",
        "def bad(x: list[int,, str]): pass\nclass After: pass\n",
        "def bad(x: list[int |]): pass\nclass After: pass\n",
        "def bad(x: list[int, None.Thing]): pass\nclass After: pass\n",
        "def bad(x: list[int], y: list[int] = Empty(), z: list[int]): pass\nclass After: pass\n",
        "def bad() -> list[int] | : pass\nclass After: pass\n",
        "def bad(x: ): pass\nclass After: pass\n",
        "def bad(x: pkg.): pass\nclass After: pass\n",
        "def bad(x = Path(1)): pass\nclass After: pass\n",
        "def bad(x = 01): pass\nclass After: pass\n",
        "def unsupported(x = 1): pass\nclass After: pass\n",
        "def unsupported(x = 'text'): pass\nclass After: pass\n",
        "def unsupported(x = None.value): pass\nclass After: pass\n",
        "def bad(x = Path(), y): pass\nclass After: pass\n",
        "def bad() -> T | : pass\nclass After: pass\n",
        "def bad(f, 𝒇): pass\nclass After: pass\n",
        "def bad(x, x): pass\nclass After: pass\n",
        "def bad(1): pass\nclass After: pass\n",
        "def bad: pass\nclass After: pass\n",
        "x = 1; def Fake(): pass\nclass After: pass\n",
        "value = (\n    class Fake: pass\n)\nclass After: pass\n",
        "class Empty:\n",
    ] {
        let (records, stop) = replay(source.as_bytes(), 1, 1, Limits::default(), None);
        assert!(stop.is_some(), "{source}");
        assert_eq!(records, [], "{source}");
    }
}

#[test]
fn malformed_parameter_markers_stop_without_leaking_later_declarations() {
    let headers = include_str!(
        "../../../../../../tests/fixtures/python-declaration-parameter-markers.invalid"
    );
    for header in headers.lines() {
        let source = format!("class Before: pass\n{header}: pass\nclass After: pass\n");
        for split in 0..=source.len() {
            for window in [1, 3, LINE_WINDOW_BYTES] {
                let (records, stop) =
                    replay(source.as_bytes(), split, window, Limits::default(), None);
                assert_eq!(stop, Some(Stop::UnsupportedHeader), "{header}");
                assert_eq!(records.len(), 1, "{header}");
                assert_eq!(records[0].name, "Before", "{header}");
            }
        }
    }
}

#[test]
fn callable_refusals_keep_the_verified_prefix_at_every_split() {
    let headers =
        include_str!("../../../../../../tests/fixtures/python-declaration-callable.refusals");
    for witness in headers.lines() {
        let (kind, header) = witness.split_once('\t').expect("native expectation and header");
        let source = format!("class Before: pass\n{header}: pass\nclass After: pass\n");
        for split in 0..=source.len() {
            for window in [1, 3, LINE_WINDOW_BYTES] {
                let (records, stop) =
                    replay(source.as_bytes(), split, window, Limits::default(), None);
                if kind == "syntax_error" {
                    assert!(
                        matches!(stop, Some(Stop::UnsupportedHeader | Stop::ContextLost)),
                        "{header}"
                    );
                } else {
                    assert_eq!(stop, Some(Stop::UnsupportedHeader), "{header}");
                }
                assert_eq!(records.len(), 1, "{header}");
                assert_eq!(records[0].name, "Before", "{header}");
            }
        }
    }
}

#[test]
fn callable_parameter_lists_and_subscripts_share_the_depth_cap() {
    for depth in [TYPE_ARGUMENT_DEPTH / 2, TYPE_ARGUMENT_DEPTH / 2 + 1] {
        let annotation =
            format!("{}Leaf{}", "Callable[[".repeat(depth), "], Result]".repeat(depth));
        let source = format!("def before(): pass\ndef wrapped(value: {annotation}): pass\n");
        for split in 0..=source.len() {
            for window in [1, 3, LINE_WINDOW_BYTES] {
                let (records, stop) =
                    replay(source.as_bytes(), split, window, Limits::default(), None);
                let names: Vec<_> = records.iter().map(|record| record.name.as_str()).collect();
                if depth * 2 <= TYPE_ARGUMENT_DEPTH {
                    assert_eq!(stop, None);
                    assert_eq!(names, ["before", "wrapped"]);
                } else {
                    assert_eq!(stop, Some(Stop::GroupingCap));
                    assert_eq!(names, ["before"]);
                }
            }
        }
    }
}

#[test]
fn unsupported_class_bases_do_not_leak_declarations_or_erase_completed_prefix() {
    for header in [
        "class Bad[,](Base)",
        "class Bad[T](Base)",
        "class Bad(Base,,)",
        "class Bad(,)",
        "class Bad(pkg.)",
        "class Bad(Base[])",
        "class Bad(Base[Item:])",
        "class Bad(Base[Item][Other])",
        "class Bad(Base | Other)",
        "class Bad(None)",
        "class Bad(factory())",
        "class Bad(*bases)",
        "class Bad(Base, metaclass=Meta)",
        "class Bad(Base, feature=True)",
    ] {
        let source = format!("class Before: pass\n{header}: pass\nclass After: pass\n");
        for split in 0..=source.len() {
            for window in [1, 3, LINE_WINDOW_BYTES] {
                let (records, stop) =
                    replay(source.as_bytes(), split, window, Limits::default(), None);
                assert_eq!(stop, Some(Stop::UnsupportedHeader), "{header}");
                assert_eq!(records.len(), 1, "{header}");
                assert_eq!(records[0].name, "Before", "{header}");
            }
        }
    }
}

#[test]
fn generic_type_arguments_are_bounded_without_losing_verified_prefixes() {
    for depth in [TYPE_ARGUMENT_DEPTH, TYPE_ARGUMENT_DEPTH + 1] {
        let annotation = format!("{}Leaf{}", "T[".repeat(depth), "]".repeat(depth));
        for header in
            [format!("def generic(x: {annotation})"), format!("class generic({annotation})")]
        {
            let source = format!("def before(): pass\n{header}: pass\ndef after(): pass\n");
            for split in 0..=source.len() {
                for window in [1, 3, LINE_WINDOW_BYTES] {
                    let (records, stop) =
                        replay(source.as_bytes(), split, window, Limits::default(), None);
                    let names: Vec<_> = records.iter().map(|record| record.name.as_str()).collect();
                    if depth == TYPE_ARGUMENT_DEPTH {
                        assert_eq!(stop, None);
                        assert_eq!(names, ["before", "generic", "after"]);
                    } else {
                        assert_eq!(stop, Some(Stop::GroupingCap));
                        assert_eq!(names, ["before"]);
                    }
                }
            }
        }
    }
}

#[test]
fn unverified_input_and_explicit_loss_keep_no_unfinished_containment() {
    let cases = [
        // The consumer stops at `def` inside the still-open grouping, before the
        // lexer's EOF ContextLost. The latter is independently tested by #284.
        (include_bytes!("../../../../../../../../explorations/code-structure/fixtures/bounds/missing-closer.py.in").as_slice(), Stop::UnverifiedInput),
        (include_bytes!("../../../../../../../../explorations/code-structure/fixtures/bounds/verified-dedent.py.in").as_slice(), Stop::UnverifiedInput),
    ];
    for (source, reason) in cases {
        let (records, stop) = replay(source, source.len() / 2, 1, Limits::default(), None);
        assert_eq!(stop, Some(reason));
        assert_eq!(
            records.iter().map(|record| record.name.as_str()).collect::<Vec<_>>(),
            ["before"]
        );
    }
    let source = b"def before(): pass\nclass Outer:\n    def child(): pass\n    lost = 1\nclass After: pass\n";
    let lose_at = source.windows(4).position(|part| part == b"lost").expect("loss marker");
    let (records, stop) = replay(source, 1, 1, Limits::default(), Some(lose_at));
    assert_eq!(stop, Some(Stop::ContextLost));
    assert_eq!(records.iter().map(|record| record.name.as_str()).collect::<Vec<_>>(), ["before"]);
}

#[test]
fn protective_caps_and_incomplete_names_do_not_become_complete_entities() {
    let large =
        format!("def before(): pass\ndef large({}arg): pass\nclass After: pass\n", " ".repeat(80));
    let nested =
        "def before(): pass\nclass Outer:\n    def child():\n        pass\nclass After: pass\n";
    let cases = [
        (large.as_str(), Limits { header_bytes: 32, ..Limits::default() }, Stop::HeaderCap),
        (nested, Limits { scopes: 1, ..Limits::default() }, Stop::ScopeCap),
        (nested, Limits { declarations: 1, ..Limits::default() }, Stop::DeclarationCap),
        (
            "def before(): pass\nvalue = ((1))\nclass After: pass\n",
            Limits { scopes: 1, ..Limits::default() },
            Stop::GroupingCap,
        ),
    ];
    for (source, limits, reason) in cases {
        let (records, stop) = replay(source.as_bytes(), 1, 1, limits, None);
        assert_eq!(stop, Some(reason));
        assert_eq!(
            records.iter().map(|record| record.name.as_str()).collect::<Vec<_>>(),
            ["before"]
        );
    }
    let source = format!("class {}: pass\nclass After: pass\n", "x".repeat(257));
    let (records, stop) = replay(source.as_bytes(), 1, 1, Limits::default(), None);
    assert_eq!(stop, Some(Stop::IncompleteName));
    assert_eq!(records, []);
}
