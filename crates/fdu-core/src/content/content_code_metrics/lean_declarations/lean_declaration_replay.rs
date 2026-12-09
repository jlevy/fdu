use super::{DeclarationSink, Event, Kind, LINE_TOKENS, NAME_BYTES, SCOPES, Stop};
use crate::content::content_code_metrics::{
    ClassifierSink, CodeMachine, EmptySink, LINE_WINDOW_BYTES, LexicalContext,
};

const BASIC: &[u8] =
    include_bytes!("../../../../../../explorations/code-structure/fixtures/expectations/Lean.lean");
const HAZARDS: &[u8] = include_bytes!(
    "../../../../../../explorations/code-structure/fixtures/expectations/LeanHazards.lean"
);

const DECLARATIONS: &str = include_str!(
    "../../../../../../explorations/code-structure/fixtures/lean-native/declaration-names.tsv"
);

fn expected(case: &str, source: &[u8]) -> Vec<Event> {
    DECLARATIONS
        .lines()
        .filter_map(|row| {
            let fields: Vec<_> = row.split('\t').collect();
            let [fixture, kind, spelling, start, end] = fields.as_slice() else {
                panic!("invalid native Lean declaration row");
            };
            if *fixture != case {
                return None;
            }
            let kind = match *kind {
                "definition" => Kind::Definition,
                "theorem" => Kind::Theorem,
                "axiom" => Kind::Axiom,
                _ => panic!("unknown native Lean declaration kind"),
            };
            let name = start.parse().expect("name start")..end.parse().expect("name end");
            assert_eq!(&source[name.clone()], spelling.as_bytes());
            Some(Event::Declaration { kind, name })
        })
        .collect()
}

fn replay(chunks: &[&[u8]], window: usize) -> (Vec<Event>, bool) {
    let mut events = Vec::new();
    let complete = {
        let mut observed =
            CodeMachine::new("lean", window, DeclarationSink::new(|event| events.push(event)))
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

#[test]
fn native_fixture_declarations_survive_every_byte_split_and_window() {
    for (case, source, expected_complete) in
        [("Lean.lean", BASIC, true), ("LeanHazards.lean", HAZARDS, false)]
    {
        let mut expected = expected(case, source);
        if !expected_complete {
            let notation = source
                .windows(b"notation ".len())
                .position(|part| part == b"notation ")
                .expect("local notation");
            expected.push(Event::Stopped { offset: notation, reason: Stop::UnsupportedCommand });
        }
        for split in 0..=source.len() {
            for window in [1, 3, LINE_WINDOW_BYTES] {
                let (events, complete) = replay(&[&source[..split], &source[split..]], window);
                assert_eq!(
                    complete, expected_complete,
                    "split {split}, window {window}: {events:?}"
                );
                assert_eq!(events, expected, "split {split}, window {window}");
            }
        }
    }
}

#[test]
fn command_ambiguity_never_recovers_into_tactic_or_macro_lookalikes() {
    let prefix = b"axiom Good : Type\n";
    for unsupported in [
        b"theorem hidden : Good := by\n".as_slice(),
        b"def hidden : Good := do\n",
        b"def hidden : Good := calc\n",
        b"def hidden : Good := `(\n",
        b"macro \"hidden\" : command => `(\n",
        b"syntax \"hidden\" : command\n",
        b"  def hidden : Good := 1\n",
        b"axiom Bad\t: Type\n",
        b"axiom forall : Type\n",
        b"axiom Bad : forall\n",
        b"axiom Bad : nomatch\n",
        b"def hidden\n",
        "def «hidden» : Good := 1\n".as_bytes(),
    ] {
        let source = [prefix.as_slice(), unsupported, b"def Fake : Good := 1\n"].concat();
        for window in [1, 3, LINE_WINDOW_BYTES] {
            let chunks: Vec<_> = source.chunks(1).collect();
            let (events, complete) = replay(&chunks, window);
            assert!(!complete);
            assert_eq!(events.len(), 2, "{events:?}");
            assert_eq!(events[0], Event::Declaration { kind: Kind::Axiom, name: 6..10 });
            assert!(matches!(events[1], Event::Stopped { .. }));
        }
    }
}

#[test]
fn terminal_literals_need_a_classifier_transition_before_confirmation() {
    let first = b"def text : String := \"closed\"\n";
    let (events, complete) = replay(&[first], 1);
    assert!(!complete);
    assert!(matches!(events.as_slice(), [Event::Stopped { reason: Stop::Unfinished, .. }]));

    let source = [first.as_slice(), b"-- outside the literal\n"].concat();
    let (events, complete) = replay(&[&source], 1);
    assert!(complete);
    assert_eq!(events, [Event::Declaration { kind: Kind::Definition, name: 4..8 }]);

    let source = b"def text : String := \"open\ndef Fake : Good := 1\n\"\naxiom Later : Type\n";
    let (events, complete) = replay(&[source], 1);
    assert!(!complete);
    assert!(matches!(events.as_slice(), [Event::Stopped { reason: Stop::MultilineLiteral, .. }]));
}

#[test]
fn fixed_bounds_and_explicit_context_loss_keep_only_the_confirmed_prefix() {
    let prefix = b"axiom Good : Type\n";
    let cases = [
        ([b"axiom ".as_slice(), &[b'a'; NAME_BYTES + 1], b" : Type\n"].concat(), Stop::NameLimit),
        ([b"def ".as_slice(), &b"a ".repeat(LINE_TOKENS + 1)].concat(), Stop::TokenLimit),
        (b"section\n".repeat(SCOPES + 1), Stop::ScopeLimit),
    ];
    for (body, reason) in cases {
        let source = [prefix.as_slice(), &body, b"\naxiom Later : Type\n"].concat();
        let (events, complete) = replay(&[&source], 1);
        assert!(!complete);
        assert_eq!(events.len(), 2, "{events:?}");
        assert_eq!(events[0], Event::Declaration { kind: Kind::Axiom, name: 6..10 });
        assert!(matches!(events[1], Event::Stopped { reason: actual, .. } if actual == reason));
    }

    let mut events = Vec::new();
    let complete = {
        let mut sink = DeclarationSink::new(|event| events.push(event));
        sink.fragment(LexicalContext::Code, b"axiom Good : Type");
        sink.fragment(LexicalContext::LineEnding, b"\n");
        sink.context_lost();
        sink.fragment(LexicalContext::Code, b"axiom Later : Type");
        sink.context_lost();
        sink.finish()
    };
    assert!(!complete);
    assert_eq!(events.len(), 2);
    assert!(matches!(events[1], Event::Stopped { reason: Stop::ContextLost, .. }));
}

#[test]
#[ignore = "requires the validated Lean body corpus"]
fn lean_body_observer_corpus() {
    use std::path::PathBuf;

    let root = PathBuf::from(std::env::var_os("FDU_LEAN_BODY_ROOT").expect("source root"));
    let manifest = std::env::var("FDU_LEAN_BODY_FILES").expect("validated file inventory");
    for file in manifest.lines() {
        let raw = std::fs::read(root.join(file)).expect("read Lean source");
        let (events, complete) = replay(&[&raw], LINE_WINDOW_BYTES);
        let chunks: Vec<_> = raw.chunks(127).collect();
        assert_eq!(replay(&chunks, 257), (events.clone(), complete), "{file}");
        println!("lean-body\tfile\t{file}\t{}\t{complete}", raw.len());
        for event in events {
            match event {
                Event::Declaration { kind, name } => {
                    println!("lean-body\tdeclaration\t{kind:?}\t{}\t{}", name.start, name.end);
                }
                Event::Stopped { offset, reason } => {
                    println!("lean-body\tstop\t{offset}\t{reason:?}");
                }
                Event::Import { .. } => panic!("body observer unexpectedly emitted an import"),
            }
        }
    }
}
