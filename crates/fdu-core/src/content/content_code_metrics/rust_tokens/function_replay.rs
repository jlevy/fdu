use super::{Event, GROUPS, NAME_BYTES, Stop, TokenSink};
use crate::content::content_code_metrics::{
    ClassifierSink, CodeMachine, EmptySink, LINE_WINDOW_BYTES, LexicalContext,
};

const FIXTURE: &[u8] = include_bytes!("../../../../tests/fixtures/rust-scanner-functions.rs");
const ADMISSION: &[u8] = include_bytes!(
    "../../../../../../explorations/code-structure/fixtures/rust-native/admission.rs"
);

// The optional native oracle regenerates these exact rows from rust-analyzer.
const ORACLE: &str = include_str!("../../../../tests/fixtures/rust-scanner-functions.tsv");

// This is exactly the pre-test-module prefix of blob
// 6bfbe920f78cc446662bd265468f6136bdca5616.
const ADMISSION_END: usize = 5564;

fn replay(chunks: &[&[u8]], window: usize) -> (Vec<Event>, bool) {
    let mut events = Vec::new();
    let complete = {
        let mut observed =
            CodeMachine::new("rust", window, TokenSink::new(|event| events.push(event)))
                .expect("Rust is supported");
        let mut empty = CodeMachine::new("rust", window, EmptySink).expect("Rust is supported");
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

fn expect_names(source: &[u8], events: &[Event], case: &str) {
    let expected: Vec<_> = ORACLE
        .lines()
        .filter_map(|row| {
            let fields: Vec<_> = row.split('\t').collect();
            let [fixture, name, start, end, raw] = fields.as_slice() else {
                panic!("invalid native Rust oracle row");
            };
            if *fixture != case {
                return None;
            }
            let start = start.parse().expect("original start");
            let end = end.parse().expect("original end");
            let raw = raw.parse().expect("raw identifier marker");
            assert_eq!(&source[start..end], name.as_bytes());
            Some(Event::Function { name: start..end, raw })
        })
        .collect();
    assert_eq!(events, expected);
}

#[test]
fn native_function_names_survive_every_fixture_split_and_window() {
    for split in 0..=FIXTURE.len() {
        let chunks = [&FIXTURE[..split], &FIXTURE[split..]];
        for window in [1, 3, LINE_WINDOW_BYTES] {
            let (events, complete) = replay(&chunks, window);
            assert!(complete, "split {split}, window {window}: {events:?}");
            expect_names(FIXTURE, &events, "fixture");
        }
    }
}

#[test]
fn native_admission_prefix_names_survive_bytewise_and_chunked_input() {
    assert!(ADMISSION[ADMISSION_END..].starts_with(b"#[cfg(test)]"));
    let source = &ADMISSION[..ADMISSION_END];
    for chunk in [1, 7, 257, source.len()] {
        let chunks: Vec<_> = source.chunks(chunk).collect();
        for window in [1, 3, LINE_WINDOW_BYTES] {
            let (events, complete) = replay(&chunks, window);
            assert!(complete, "chunk {chunk}, window {window}: {events:?}");
            expect_names(source, &events, "admission");
        }
    }
}

#[test]
fn bounds_and_unsupported_input_stop_without_truncated_or_later_names() {
    let prefix = b"fn good() {}\n";
    let cases = [
        ([b"fn ".as_slice(), &vec![b'a'; NAME_BYTES + 1], b"() {}"].concat(), Stop::NameLimit),
        ("fn café() {}".as_bytes().to_vec(), Stop::NonAsciiCode),
        ([b"discard!".as_slice(), &[b'('; GROUPS + 1]].concat(), Stop::GroupLimit),
        (b"fn unfinished".to_vec(), Stop::Unfinished),
    ];
    for (body, reason) in cases {
        let source = if reason == Stop::Unfinished {
            [prefix.as_slice(), &body].concat()
        } else {
            [prefix.as_slice(), &body, b"\nfn later() {}"].concat()
        };
        for window in [1, 3, LINE_WINDOW_BYTES] {
            let chunks: Vec<_> = source.chunks(1).collect();
            let (events, complete) = replay(&chunks, window);
            assert!(!complete);
            assert_eq!(events.len(), 2, "{events:?}");
            assert_eq!(events[0], Event::Function { name: 3..7, raw: false });
            assert!(matches!(events[1], Event::Stopped { reason: actual, .. } if actual == reason));
        }
    }
}

#[test]
fn escaped_identifiers_are_barriers_and_context_loss_is_permanent() {
    let mut events = Vec::new();
    let complete = {
        let mut sink = TokenSink::new(|event| events.push(event));
        sink.fragment(LexicalContext::Code, b"fn ");
        sink.fragment(LexicalContext::EscapedIdentifier, b"fn fake()");
        sink.fragment(LexicalContext::Code, b" fn real() {}");
        sink.finish()
    };
    assert!(complete);
    assert_eq!(events, [Event::Function { name: 16..20, raw: false }]);

    events.clear();
    let complete = {
        let mut sink = TokenSink::new(|event| events.push(event));
        sink.fragment(LexicalContext::Code, b"fn good() {}");
        sink.context_lost();
        sink.fragment(LexicalContext::Code, b" fn later() {}");
        sink.context_lost();
        sink.finish()
    };
    assert!(!complete);
    assert_eq!(
        events,
        [
            Event::Function { name: 3..7, raw: false },
            Event::Stopped { offset: 12, reason: Stop::ContextLost },
        ]
    );
}
