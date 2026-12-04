use super::{EnvelopeSink, Event, Function, GROUPS, ITEM_BYTES, NAME_BYTES, Stop};
use crate::content::content_code_metrics::{CodeMachine, EmptySink, LINE_WINDOW_BYTES};

const FIXTURE: &[u8] = include_bytes!("../../../../../tests/fixtures/rust-function-envelopes.rs");
const NATIVE: &str = include_str!("../../../../../tests/fixtures/rust-function-envelopes.tsv");
const ADMISSION: &[u8] = include_bytes!(
    "../../../../../../../explorations/code-structure/fixtures/rust-native/admission.rs"
);

fn replay(source: &[u8], split: usize, window: usize) -> (Vec<Event>, bool) {
    let mut events = Vec::new();
    let complete = {
        let mut observed =
            CodeMachine::new("rust", window, EnvelopeSink::new(|event| events.push(event)))
                .expect("Rust is supported");
        let mut empty = CodeMachine::new("rust", window, EmptySink).expect("Rust is supported");
        for chunk in [&source[..split], &source[split..]] {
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

fn expected(source: &[u8], fixture: &str) -> Vec<Event> {
    NATIVE
        .lines()
        .filter_map(|row| {
            let fields: Vec<_> = row.split('\t').collect();
            let [case, spelling, os, oe, ns, ne, ps, pe, bs, be] = fields.as_slice() else {
                panic!("invalid native Rust envelope row");
            };
            if *case != fixture {
                return None;
            }
            let offset = |text: &str| text.parse::<usize>().expect("native byte offset");
            let function = Function {
                item: offset(os)..offset(oe),
                name: offset(ns)..offset(ne),
                parameters: offset(ps)..offset(pe),
                body: offset(bs)..offset(be),
            };
            assert_eq!(&source[function.name.clone()], spelling.as_bytes());
            Some(Event::Function(function))
        })
        .collect()
}

#[test]
fn native_item_parameter_and_body_spans_survive_every_input_split() {
    let crlf = FIXTURE
        .split_inclusive(|&byte| byte == b'\n')
        .flat_map(|line| {
            let body = line.strip_suffix(b"\n").unwrap_or(line);
            let ending = if body.len() == line.len() { b"".as_slice() } else { b"\r\n" };
            body.iter().chain(ending).copied()
        })
        .collect::<Vec<_>>();
    // The full admission.rs native oracle pins this direct function item at [4992, 5139).
    for (source, label, count) in [
        (FIXTURE, "fixture", 4),
        (crlf.as_slice(), "fixture-crlf", 4),
        (&ADMISSION[4992..5139], "admission-is_hidden", 1),
    ] {
        let facts = expected(source, label);
        assert_eq!(facts.len(), count);
        for split in 0..=source.len() {
            for window in [1, 3, LINE_WINDOW_BYTES] {
                let (events, complete) = replay(source, split, window);
                assert!(complete, "{label}, split {split}, window {window}: {events:?}");
                assert_eq!(events, facts, "{label}, split {split}, window {window}");
            }
        }
    }
}

#[test]
fn unsupported_or_unclosed_items_never_emit_or_resume() {
    let prefix = b"fn good() {}\n";
    let cases = [
        ("fn bad<T>() {}\nfn later() {}", Stop::UnsupportedSyntax),
        ("#[attribute]\nfn bad() {}\nfn later() {}", Stop::UnsupportedSyntax),
        ("/// nested docs\nfn bad() {}\nfn later() {}", Stop::UnsupportedSyntax),
        ("mac! { fn fake() {} }\nfn later() {}", Stop::UnsupportedSyntax),
        ("fn bad(arg) {}\nfn later() {}", Stop::UnsupportedSyntax),
        ("fn bad() - > u8 {}\nfn later() {}", Stop::UnsupportedSyntax),
        ("fn bad() { ( ] }\nfn later() {}", Stop::UnsupportedSyntax),
        ("fn bad() { let _ = '}\n}\nfn later() {}", Stop::ContextLost),
        ("fn unclosed() {", Stop::Unfinished),
        ("fn café() {}\nfn later() {}", Stop::NonAsciiCode),
    ];
    for (input, reason) in cases {
        let source = [prefix.as_slice(), input.as_bytes()].concat();
        for split in 0..=source.len() {
            for window in [1, 3, LINE_WINDOW_BYTES] {
                expect_stopped(&source, split, window, reason);
            }
        }
    }
}

#[test]
fn name_body_and_delimiter_budgets_keep_completed_prefix() {
    let prefix = b"fn good() {}\n";
    let cases = [
        (format!("fn {}() {{}}", "a".repeat(NAME_BYTES + 1)), Stop::NameLimit),
        (format!("fn bad() {{ {} }}", " ".repeat(ITEM_BYTES)), Stop::ItemLimit),
        (format!("fn bad() {{ {} }}", "(".repeat(GROUPS)), Stop::GroupLimit),
    ];
    for (input, reason) in cases {
        let source = [prefix.as_slice(), input.as_bytes(), b"\nfn later() {}"].concat();
        for split in [0, prefix.len() + input.len() / 2, source.len()] {
            for window in [1, 3, LINE_WINDOW_BYTES] {
                expect_stopped(&source, split, window, reason);
            }
        }
    }
}

fn expect_stopped(source: &[u8], split: usize, window: usize, reason: Stop) {
    let (events, complete) = replay(source, split, window);
    assert!(!complete);
    assert_eq!(events.len(), 2, "split {split}, window {window}: {events:?}");
    assert_eq!(
        events[0],
        Event::Function(Function { item: 0..12, name: 3..7, parameters: 7..9, body: 10..12 })
    );
    assert!(
        matches!(events[1], Event::Stopped { offset, reason: actual } if offset >= 13 && actual == reason),
        "split {split}, window {window}: {events:?}"
    );
}
