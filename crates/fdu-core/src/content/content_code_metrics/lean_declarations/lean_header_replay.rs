use super::{DeclarationSink, Event, LINE_TOKENS, NAME_BYTES, Stop};
use crate::content::content_code_metrics::{CodeMachine, EmptySink, LINE_WINDOW_BYTES};

const HEADER: &[u8] = include_bytes!(
    "../../../../../../explorations/code-structure/fixtures/lean-native/MathlibDefsHeader.lean"
);
const IMPORTS: &str = include_str!(
    "../../../../../../explorations/code-structure/fixtures/lean-native/import-spans.tsv"
);

fn replay(chunks: &[&[u8]], window: usize) -> (Vec<Event>, bool) {
    let mut events = Vec::new();
    let complete = {
        let mut observed = CodeMachine::new(
            "lean",
            window,
            DeclarationSink::with_header(|event| events.push(event)),
        )
        .expect("Lean is supported");
        let mut empty = CodeMachine::new("lean", window, EmptySink).expect("Lean is supported");
        for chunk in chunks {
            observed.push(chunk);
            empty.push(chunk);
        }
        observed.finish_unterminated();
        empty.finish_unterminated();
        assert_eq!(observed.metrics, empty.metrics);
        assert_eq!(observed.by_line, empty.by_line);
        observed.sink.finish()
    };
    (events, complete)
}

fn check_splits(source: &[u8], expected: &[Event], complete: bool) {
    for split in 0..=source.len() {
        for window in [1, 3, LINE_WINDOW_BYTES] {
            let (events, actual_complete) = replay(&[&source[..split], &source[split..]], window);
            assert_eq!(actual_complete, complete, "split {split}, window {window}: {events:?}");
            assert_eq!(events, expected, "split {split}, window {window}");
        }
    }
}

#[test]
fn native_mathlib_import_spans_survive_every_split() {
    let expected: Vec<_> = IMPORTS
        .lines()
        .map(|row| {
            let fields: Vec<_> = row.split('\t').collect();
            let [spelling, name_start, name_end, command_start, command_end] = fields.as_slice()
            else {
                panic!("invalid native Lean import row");
            };
            let name = name_start.parse().expect("name start")..name_end.parse().expect("name end");
            let command = command_start.parse().expect("command start")
                ..command_end.parse().expect("command end");
            assert_eq!(&HEADER[name.clone()], spelling.as_bytes());
            Event::Import { name, command }
        })
        .collect();
    assert_eq!(expected.len(), 4);
    check_splits(HEADER, &expected, true);
}

#[test]
fn prelude_and_eof_keep_exact_import_boundaries() {
    check_splits(
        b"module\nprelude\npublic import Demo.Core\nimport Demo.Last",
        &[
            Event::Import { name: 29..38, command: 15..38 },
            Event::Import { name: 46..55, command: 39..55 },
        ],
        true,
    );
}

#[test]
fn unsupported_and_malformed_headers_never_resume() {
    let prefix = b"import Demo.Core\n";
    let expected = Event::Import { name: 7..16, command: 0..16 };
    for invalid in [
        b"public import MissingModule\n".as_slice(),
        b"import\tTabbed\n",
        b"import Name.\n",
        b"import Name .Part\n",
        b"import Name. Part\n",
        b"import .Name\n",
        b"import all\n",
        b"meta import Later\n",
        b"prelude\n",
        b"module\n",
        b"import Name -- trailing trivia\n",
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
        assert_eq!(events[0], Event::Import { name: 7..16, command: 0..16 });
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
                    Event::Import { name: 7..16, command: 0..16 },
                    Event::Stopped { offset: overflow_at, reason: Stop::ContextLost },
                ]
            );
        }
    }
}
