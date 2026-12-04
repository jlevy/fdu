use std::path::Path;

use super::{
    ClassifierSink, CodeAccumulator, CodeMachine, LANGUAGES, LINE_WINDOW_BYTES, LexicalContext,
    MetricValues, RecordingSink, assert_same_lines, javascript, recorded_by_line,
    streaming_by_line, whole_by_line,
};

#[derive(Default)]
struct DialectSink {
    recording: RecordingSink,
    announcements: Vec<Option<javascript::Dialect>>,
}

impl ClassifierSink for DialectSink {
    const ENABLED: bool = true;

    fn fragment(&mut self, context: LexicalContext, bytes: &[u8]) {
        self.recording.fragment(context, bytes);
    }

    fn javascript_dialect(&mut self, dialect: Option<javascript::Dialect>) {
        assert!(self.recording.source.is_empty(), "dialect must precede source bytes");
        self.announcements.push(dialect);
    }

    fn context_lost(&mut self) {
        self.recording.context_lost();
    }
}

#[test]
fn final_extension_selects_dialect_without_reclassifying_the_file() {
    use javascript::Dialect::{JavaScript, Tsx, TypeScript};

    let cases = [
        ("file.js", Some(JavaScript)),
        ("file.mjs", Some(JavaScript)),
        ("file.cjs", Some(JavaScript)),
        ("file.jsx", Some(JavaScript)),
        ("file.ts", Some(TypeScript)),
        ("file.mts", Some(TypeScript)),
        ("file.cts", Some(TypeScript)),
        ("file.tsx", Some(Tsx)),
        ("file.TsX", Some(Tsx)),
        ("file.d.ts", Some(TypeScript)),
        ("file.tsx.js", Some(JavaScript)),
        ("parent.tsx/file.ts", Some(TypeScript)),
        ("parent.tsx/file", None),
        ("file.js.map", None),
        ("file.ts.bak", None),
        (".tsx", None),
        ("file.", None),
    ];
    for file_type in ["javascript", "typescript"] {
        for (path, expected) in cases {
            let mut machine = CodeMachine::for_source(
                file_type,
                Some(Path::new(path)),
                LINE_WINDOW_BYTES,
                DialectSink::default(),
            )
            .expect("JavaScript-family counter");
            assert_eq!(machine.sink.announcements, [expected], "{file_type}: {path}");
            machine.push(b"");
            machine.finish_unterminated();
            assert_eq!(machine.sink.announcements, [expected], "empty input: {path}");
            assert_eq!(machine.metrics, MetricValues::default());
        }
    }
}

#[test]
fn type_only_and_other_language_constructors_do_not_invent_a_dialect() {
    for file_type in ["javascript", "typescript"] {
        let machine = CodeMachine::new(file_type, 1, DialectSink::default())
            .expect("legacy JavaScript-family constructor");
        assert_eq!(machine.sink.announcements, [None]);
    }
    for file_type in LANGUAGES {
        if matches!(file_type, "javascript" | "typescript") {
            continue;
        }
        let machine = CodeMachine::for_source(
            file_type,
            Some(Path::new("misleading.tsx")),
            1,
            DialectSink::default(),
        )
        .expect("supported non-JavaScript language");
        assert!(machine.sink.announcements.is_empty(), "{file_type}");
    }
    assert!(
        CodeMachine::for_source(
            "unknown",
            Some(Path::new("misleading.tsx")),
            1,
            DialectSink::default(),
        )
        .is_none()
    );
}

#[test]
fn source_dialect_preserves_metrics_and_fragments_at_every_byte_split() {
    let source = "\u{feff}// 🦀\r\nconst f = <T,>(x: T) => x;\rconst r = /[/*]/;\nconst n = 8 / 2;\nconst t = `a\n// b`; const jsx = <p>text</p>;".as_bytes();
    let cases = [
        ("javascript", "source.js"),
        ("javascript", "source.mjs"),
        ("javascript", "source.cjs"),
        ("javascript", "source.jsx"),
        ("typescript", "source.ts"),
        ("typescript", "source.mts"),
        ("typescript", "source.cts"),
        ("typescript", "source.tsx"),
    ];
    for (file_type, path) in cases {
        let baseline = whole_by_line(file_type, source);
        let (_, expected) = recorded_by_line(file_type, LINE_WINDOW_BYTES, &[source]);
        for split in 0..=source.len() {
            let chunks = [&source[..split], &source[split..]];
            for window in [1, 3, LINE_WINDOW_BYTES] {
                let mut machine = CodeMachine::for_source(
                    file_type,
                    Some(Path::new(path)),
                    window,
                    DialectSink::default(),
                )
                .expect("source-aware counter");
                for chunk in chunks {
                    machine.push(chunk);
                }
                machine.finish_unterminated();
                let label = format!("{path}: split {split}, window {window}");
                assert_same_lines(&machine.by_line, &baseline, &label);
                assert_eq!(
                    machine.metrics,
                    baseline.last().copied().unwrap_or_default(),
                    "{label}"
                );
                assert_eq!(machine.sink.recording, expected, "{label}");
                assert_eq!(machine.sink.announcements.len(), 1, "{label}");
                let (empty, _) = streaming_by_line(file_type, window, &chunks);
                assert_same_lines(&empty, &machine.by_line, &label);
            }
        }
        let mut legacy = CodeAccumulator::for_type(file_type).expect("legacy public constructor");
        let mut source_aware = CodeAccumulator::for_source(file_type, Path::new(path))
            .expect("content-pass constructor");
        legacy.push(source);
        source_aware.push(source);
        assert_eq!(legacy.finish(), source_aware.finish(), "{path}");
    }
}

#[test]
fn disabled_observers_receive_no_dialect_or_fragment_callbacks() {
    struct DisabledSink;
    impl ClassifierSink for DisabledSink {
        const ENABLED: bool = false;

        fn fragment(&mut self, _: LexicalContext, _: &[u8]) {
            panic!("disabled fragment callback");
        }

        fn javascript_dialect(&mut self, _: Option<javascript::Dialect>) {
            panic!("disabled dialect callback");
        }

        fn context_lost(&mut self) {
            panic!("disabled loss callback");
        }
    }
    let mut machine =
        CodeMachine::for_source("typescript", Some(Path::new("source.tsx")), 1, DisabledSink)
            .expect("disabled observing counter");
    machine.push(b"const value = 1;\n");
    machine.finish_unterminated();
    assert_eq!(machine.metrics.code_lines, 1);
}
