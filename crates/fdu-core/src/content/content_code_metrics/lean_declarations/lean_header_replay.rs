use std::ops::Range;

use super::{DeclarationSink, Event, ImportFlags, Kind, LINE_TOKENS, NAME_BYTES, Stop};
use crate::content::content_code_metrics::{
    ClassifierSink, CodeMachine, EmptySink, LINE_WINDOW_BYTES, LexicalContext,
};

const HEADER: &[u8] = include_bytes!(
    "../../../../../../explorations/code-structure/fixtures/lean-native/MathlibDefsHeader.lean"
);
const IMPORTS: &str = include_str!(
    "../../../../../../explorations/code-structure/fixtures/lean-native/import-spans.tsv"
);
const WRITTEN_FLAGS: &[u8] = include_bytes!(
    "../../../../../../explorations/code-structure/fixtures/lean-native/WrittenImportFlags.lean"
);
const MODULE: &[u8] = include_bytes!(
    "../../../../../../explorations/code-structure/fixtures/lean-native/InitModulePilot.lean"
);
const MODULE_SPANS: &str = include_str!(
    "../../../../../../explorations/code-structure/fixtures/lean-native/module-pilot.tsv"
);

fn import(name: Range<usize>, command: Range<usize>, written: &[&str]) -> Event {
    assert!(written.iter().all(|flag| matches!(*flag, "public" | "meta" | "all")));
    Event::Import {
        name,
        command,
        flags: ImportFlags {
            public: written.contains(&"public"),
            meta: written.contains(&"meta"),
            all: written.contains(&"all"),
        },
    }
}

fn replay(chunks: &[&[u8]], window: usize) -> (Vec<Event>, bool) {
    replay_with_mode(chunks, window, false, true)
}

fn replay_with_mode(
    chunks: &[&[u8]],
    window: usize,
    module: bool,
    check_metrics: bool,
) -> (Vec<Event>, bool) {
    let mut events = Vec::new();
    let complete = {
        let emit = |event| events.push(event);
        let sink = if module {
            DeclarationSink::with_init_module(emit)
        } else {
            DeclarationSink::with_header(emit)
        };
        let mut observed = CodeMachine::new("lean", window, sink).expect("Lean is supported");
        for chunk in chunks {
            observed.push(chunk);
        }
        observed.finish_unterminated();
        if check_metrics {
            let mut empty = CodeMachine::new("lean", window, EmptySink).expect("Lean is supported");
            for chunk in chunks {
                empty.push(chunk);
            }
            empty.finish_unterminated();
            assert_eq!(observed.metrics, empty.metrics);
            assert_eq!(observed.by_line, empty.by_line);
        }
        observed.sink.finish()
    };
    (events, complete)
}

fn check_splits(source: &[u8], expected: &[Event], complete: bool) {
    check_splits_with_mode(source, expected, complete, false);
}

fn check_splits_with_mode(source: &[u8], expected: &[Event], complete: bool, module: bool) {
    for split in 0..=source.len() {
        for window in [1, 3, LINE_WINDOW_BYTES] {
            let (events, actual_complete) =
                replay_with_mode(&[&source[..split], &source[split..]], window, module, true);
            assert_eq!(actual_complete, complete, "split {split}, window {window}: {events:?}");
            assert_eq!(events, expected, "split {split}, window {window}");
        }
    }
}

#[test]
#[ignore = "requires the pinned upstream Lean corpus; run via the native corpus harness"]
fn lean_large_header_corpus() {
    use std::fmt::Write as _;
    use std::path::PathBuf;

    let root = PathBuf::from(std::env::var_os("FDU_LEAN_CORPUS_ROOT").expect("source root"));
    let manifest = std::env::var_os("FDU_LEAN_CORPUS_MANIFEST").expect("path manifest");
    let output = std::env::var_os("FDU_LEAN_CORPUS_OUTPUT").expect("replay output");
    let single_schedule = std::env::var_os("FDU_LEAN_BENCHMARK_SINGLE_SCHEDULE").is_some();
    let paths = std::fs::read_to_string(manifest).expect("read path manifest");
    assert!(!paths.is_empty(), "empty Lean corpus");
    let mut rows = String::new();
    for name in paths.lines() {
        let source =
            std::fs::read(root.join(name)).unwrap_or_else(|error| panic!("{name}: {error}"));
        let expected = replay_with_mode(&[&source], LINE_WINDOW_BYTES, false, !single_schedule);
        if !single_schedule {
            for (chunk_size, window) in [(13, 1), (257, 3)] {
                let chunks: Vec<_> = source.chunks(chunk_size).collect();
                assert_eq!(replay(&chunks, window), expected, "{name}, chunk {chunk_size}");
            }
        }
        let (events, complete) = expected;
        writeln!(rows, "file\t{name}\t{}\t{complete}", source.len()).expect("write file row");
        for event in events {
            match event {
                Event::Import { name, command, flags } => writeln!(
                    rows,
                    "import\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    name.start,
                    name.end,
                    command.start,
                    command.end,
                    flags.public,
                    flags.meta,
                    flags.all
                )
                .expect("write import row"),
                Event::Stopped { offset, reason } => {
                    writeln!(rows, "stop\t{offset}\t{reason:?}").expect("write stop row");
                }
                Event::Declaration { .. } => {
                    panic!("header observer emitted a declaration: {name}")
                }
            }
        }
    }
    std::fs::write(output, rows).expect("write corpus replay");
    if single_schedule {
        eprintln!("fdu Lean header benchmark: one observing replay");
    }
}

#[test]
fn fixed_init_module_replays_the_first_public_definition() {
    let expected: Vec<_> = MODULE_SPANS
        .lines()
        .map(|row| {
            let fields: Vec<_> = row.split('\t').collect();
            let [kind, spelling, start, end, command_start, command_end] = fields.as_slice() else {
                panic!("invalid native Lean module row");
            };
            let name = start.parse().expect("name start")..end.parse().expect("name end");
            assert_eq!(&MODULE[name.clone()], spelling.as_bytes());
            match *kind {
                "import" => import(
                    name,
                    command_start.parse().expect("command start")
                        ..command_end.parse().expect("command end"),
                    &["public"],
                ),
                "definition" => Event::Declaration { kind: Kind::Definition, name },
                _ => panic!("unknown native Lean module kind"),
            }
        })
        .collect();
    assert_eq!(expected.len(), 2);
    check_splits_with_mode(MODULE, &expected, true, true);
    check_splits_with_mode(&MODULE[..MODULE.len() - 1], &expected, true, true);
    let blocked =
        [expected[0].clone(), Event::Stopped { offset: 41, reason: Stop::UnsupportedCommand }];
    check_splits(MODULE, &blocked, false);
}

#[test]
fn module_tail_refuses_foreign_grammar_and_unconfirmed_definitions() {
    for (header, imports) in [
        (b"module\nimport Init.Other\n".as_slice(), 1),
        (b"module\nimport Init\nimport Other\n", 2),
        (b"module\nimport Init\nimport Init\n", 2),
        (b"module\nimport all Init\n", 1),
        (b"module\nmeta import Init\n", 1),
        (b"module\nmeta import all Init\n", 1),
        (b"module\npublic meta import Init\n", 1),
        (b"module\nprelude\n", 0),
        (b"import Init\n", 1),
    ] {
        let source = [header, b"public def hidden : Nat := 1\n"].concat();
        let (events, complete) = replay_with_mode(&[&source], 1, true, true);
        assert!(!complete, "{events:?}");
        assert_eq!(events.len(), imports + 1, "{events:?}");
        assert!(events[..imports].iter().all(|event| matches!(event, Event::Import { .. })));
        assert_eq!(
            events[imports],
            Event::Stopped { offset: header.len(), reason: Stop::UnsupportedCommand }
        );
    }

    let import = import(29..33, 15..33, &["public"]);
    for (suffix, stopped_at, reason) in [
        (b"  + 2\n".as_slice(), MODULE.len() + 2, Stop::UnsupportedCommand),
        (b"public def later : Nat := 2\n", MODULE.len(), Stop::UnsupportedCommand),
        (b"/- unclosed\n", MODULE.len() + 12, Stop::Unfinished),
    ] {
        let source = [MODULE, suffix].concat();
        check_splits_with_mode(
            &source,
            &[import.clone(), Event::Stopped { offset: stopped_at, reason }],
            false,
            true,
        );
    }
}

#[test]
fn native_mathlib_import_spans_survive_every_split() {
    let expected: Vec<_> = IMPORTS
        .lines()
        .enumerate()
        .map(|(index, row)| {
            let fields: Vec<_> = row.split('\t').collect();
            let [spelling, name_start, name_end, command_start, command_end] = fields.as_slice()
            else {
                panic!("invalid native Lean import row");
            };
            let name = name_start.parse().expect("name start")..name_end.parse().expect("name end");
            let command = command_start.parse().expect("command start")
                ..command_end.parse().expect("command end");
            assert_eq!(&HEADER[name.clone()], spelling.as_bytes());
            import(name, command, if index < 3 { &["public"] } else { &[] })
        })
        .collect();
    assert_eq!(expected.len(), 4);
    check_splits(HEADER, &expected, true);
}

#[test]
fn prelude_and_eof_keep_exact_import_boundaries() {
    check_splits(
        b"module\nprelude\npublic import Demo.Core\nimport Demo.Last",
        &[import(29..38, 15..38, &["public"]), import(46..55, 39..55, &[])],
        true,
    );
}

#[test]
fn module_import_modifiers_and_qualified_keywords_keep_original_ranges() {
    check_splits(
        WRITTEN_FLAGS,
        &[
            import(26..38, 15..38, &["all"]),
            import(68..80, 56..80, &["meta"]),
            import(97..106, 81..106, &["meta", "all"]),
            import(126..137, 107..137, &["public", "meta"]),
            import(152..167, 138..167, &["public"]),
            import(175..184, 168..184, &[]),
        ],
        true,
    );
}

#[test]
fn qualified_keyword_roots_are_names_not_modifiers() {
    let source = include_bytes!(
        "../../../../../../explorations/code-structure/fixtures/lean-native/QualifiedImportKeywords.lean"
    );
    check_splits(
        source,
        &[
            import(22..32, 15..32, &[]),
            import(47..55, 33..55, &["public"]),
            import(72..81, 56..81, &["meta", "all"]),
        ],
        true,
    );
}

#[test]
fn invalid_import_modifiers_stop_before_later_imports() {
    for line in [
        b"public import all Demo.Invalid\n".as_slice(),
        b"public meta import all Demo.Invalid\n",
        b"meta public import Demo.Invalid\n",
        b"meta meta import Demo.Invalid\n",
        b"import all all Demo.Invalid\n",
        b"meta import all Demo. Sort\n",
        b"import Sort .Basic\n",
    ] {
        let source =
            [b"module\nimport Demo.Valid\n".as_slice(), line, b"import Demo.Later\n"].concat();
        check_splits(
            &source,
            &[
                import(14..24, 7..24, &[]),
                Event::Stopped { offset: 25, reason: Stop::UnsupportedCommand },
            ],
            false,
        );
    }
}

#[test]
fn trailing_line_comments_preserve_import_ranges_and_mask_their_contents() {
    check_splits(
        b"import Demo.Core -- import Fake /- \"\nimport Demo.Last-- EOF",
        &[import(7..16, 0..16, &[]), import(44..53, 37..53, &[])],
        true,
    );
    check_splits(
        "module\npublic import Init-- λ\n".as_bytes(),
        &[import(21..25, 7..25, &["public"])],
        true,
    );
}

#[test]
fn comments_do_not_complete_malformed_imports_or_other_commands() {
    for invalid in [
        b"import -- missing name\n".as_slice(),
        b"import Name. -- missing component\n",
        b"import Name Other -- extra name\n",
        b"import all Name -- requires module\n",
        b"import Name /- -- block comment -/\n",
        b"import Name /-- doc comment -/\n",
        b"import Name /-! module docs -/\n",
        b"module -- unsupported module suffix\n",
        b"prelude -- unsupported prelude suffix\n",
        b"import A --x\r\n",
    ] {
        let source = [invalid, b"import Later\n"].concat();
        for split in 0..=source.len() {
            for window in [1, 3, LINE_WINDOW_BYTES] {
                let (events, complete) = replay(&[&source[..split], &source[split..]], window);
                assert!(!complete, "{invalid:?}, split {split}, window {window}");
                assert!(matches!(events.as_slice(), [Event::Stopped { .. }]), "{events:?}");
            }
        }
    }

    // A line-comment boundary cannot rescue an import after context is lost.
    let mut events = Vec::new();
    let mut sink = DeclarationSink::with_header(|event| events.push(event));
    sink.fragment(LexicalContext::Code, b"import A");
    sink.lean_header_boundary(super::HeaderBoundary::LineCommentStart);
    sink.context_lost();
    sink.fragment(LexicalContext::Comment, b"-- comment");
    sink.fragment(LexicalContext::LineEnding, b"\n");
    assert!(!sink.finish());
    assert_eq!(events, [Event::Stopped { offset: 8, reason: Stop::ContextLost }]);

    check_splits_with_mode(
        b"module\nimport Init\npublic def hidden : Nat := 1 -- unsupported tail\n",
        &[
            import(14..18, 7..18, &[]),
            Event::Stopped { offset: 19, reason: Stop::UnsupportedCommand },
        ],
        false,
        true,
    );
}

#[test]
fn unsupported_and_malformed_headers_never_resume() {
    let prefix = b"import Demo.Core\n";
    let expected = import(7..16, 0..16, &[]);
    for invalid in [
        b"public import MissingModule\n".as_slice(),
        b"import\tTabbed\n",
        b"import Name.\n",
        b"import Name .Part\n",
        b"import Name. Part\n",
        b"import .Name\n",
        b"import all\n",
        b"import all Later\n",
        b"public meta import Later\n",
        b"meta import Later\n",
        b"prelude\n",
        b"module\n",
        b"import Name /- trailing trivia -/\n",
        b"/-! doc comment -/\n",
        b"/-- another doc comment -/\n",
        b"def body := 1\n",
        "import «escaped»\n".as_bytes(),
    ] {
        let source = [prefix, invalid, b"import Later\n"].concat();
        for split in 0..=source.len() {
            for window in [1, 3, LINE_WINDOW_BYTES] {
                let (events, complete) = replay(&[&source[..split], &source[split..]], window);
                assert!(!complete, "{invalid:?}, split {split}, window {window}");
                assert_eq!(events.len(), 2, "{events:?}");
                assert_eq!(events[0], expected);
                assert!(matches!(events[1], Event::Stopped { .. }));
            }
        }
    }

    let source = [prefix.as_slice(), b"/- open\nimport Masked\n"].concat();
    check_splits(
        &source,
        &[expected, Event::Stopped { offset: source.len(), reason: Stop::Unfinished }],
        false,
    );
}

#[test]
fn raw_carriage_returns_stop_before_completing_a_line() {
    let expected = [Event::Stopped { offset: 16, reason: Stop::UnsupportedCommand }];
    check_splits(b"import Demo.Core\r\nimport Later\r\n", &expected, false);
    check_splits(b"import Demo.Core\rimport Later\r", &expected, false);
}

#[test]
fn long_header_words_and_token_sequences_keep_only_the_confirmed_prefix() {
    let prefix = b"import Demo.Core\n";
    let cases = [
        ([b"import ".as_slice(), &[b'a'; NAME_BYTES + 1]].concat(), Stop::NameLimit),
        ([b"import ".as_slice(), &b"Foo.".repeat(LINE_TOKENS)].concat(), Stop::TokenLimit),
    ];
    for (invalid, reason) in cases {
        let source = [prefix.as_slice(), &invalid, b"\nimport Later\n"].concat();
        let (events, complete) = replay(&[&source], 1);
        assert!(!complete);
        assert_eq!(events.len(), 2);
        assert_eq!(events[0], import(7..16, 0..16, &[]));
        assert!(matches!(events[1], Event::Stopped { reason: actual, .. } if actual == reason));
    }
}

#[test]
fn saturated_comment_depth_cannot_confirm_a_masked_import() {
    let prefix = b"import Demo.Core\n";
    let maximum = usize::from(u16::MAX);
    let overflow_at = prefix.len() + maximum * 3;
    let source = [
        prefix.as_slice(),
        &b"/- ".repeat(maximum + 1),
        &b"-/".repeat(maximum),
        b"\nimport Masked\n-/\n",
    ]
    .concat();
    for split in [0, overflow_at + 1, source.len()] {
        for window in [1, 3, LINE_WINDOW_BYTES] {
            let (events, complete) = replay(&[&source[..split], &source[split..]], window);
            assert!(!complete);
            assert_eq!(
                events,
                [
                    import(7..16, 0..16, &[]),
                    Event::Stopped { offset: overflow_at, reason: Stop::ContextLost },
                ]
            );
        }
    }
}
