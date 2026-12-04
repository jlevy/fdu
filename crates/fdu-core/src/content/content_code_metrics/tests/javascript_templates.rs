use std::ops::Range;

use super::{
    LINE_WINDOW_BYTES, LexicalContext, assert_same_lines, recorded_by_line, streaming_by_line,
};

fn native_facts() -> Vec<(&'static str, Range<usize>)> {
    include_str!("../../../../tests/fixtures/javascript-template-rejected.tsv")
        .lines()
        .map(|line| {
            let mut fields = line.split('\t');
            let kind = fields.next().expect("native fact kind");
            let start = fields.next().expect("start").parse().expect("byte offset");
            let end = fields.next().expect("end").parse().expect("byte offset");
            assert_eq!(fields.next(), None);
            (kind, start..end)
        })
        .collect()
}

/// Characterize the rejected starting point, not the desired template semantics.
/// Replacing this assertion requires native boundary replay and reviewed count changes.
#[test]
fn current_classifier_cannot_supply_native_template_facts() {
    let source = include_bytes!("../../../../tests/fixtures/javascript-template-rejected.js");
    let native = native_facts();
    let comment = &native.iter().find(|(kind, _)| *kind == "comment").expect("native comment").1;
    let inner_raw = &native
        .iter()
        .find(|(kind, span)| *kind == "template_raw" && source[span.clone()].starts_with(b"inner"))
        .expect("native inner-template raw text")
        .1;
    assert_eq!(&source[comment.clone()], b"/* field */");
    for language in ["javascript", "typescript"] {
        for split in 0..=source.len() {
            let chunks = [&source[..split], &source[split..]];
            for window in [1, 3, LINE_WINDOW_BYTES] {
                let label = format!("{language}: split {split}, window {window}");
                let (lines, observed) = recorded_by_line(language, window, &chunks);
                let (empty, _) = streaming_by_line(language, window, &chunks);
                assert_same_lines(&lines, &empty, &label);
                assert_eq!(observed.source, source, "{label}");
                // `${` never resumes normal code, so the real replacement comment
                // remains masked as string and its otherwise empty line counts as code.
                assert!(
                    comment.clone().all(|offset| observed.fragments.iter().any(
                        |(context, span)| {
                            *context == LexicalContext::String && span.contains(&offset)
                        }
                    )),
                    "{label}"
                );
                assert_eq!(lines[1].code_lines, lines[0].code_lines + 1, "{label}");
                assert_eq!(lines[1].comment_lines, lines[0].comment_lines, "{label}");
                // The inner backtick instead closes the outer quoted state, exposing
                // native raw template payload as normal code. An observer cannot fix it.
                assert!(
                    observed.fragments.iter().any(|(context, span)| {
                        *context == LexicalContext::Code
                            && span.start < inner_raw.end
                            && inner_raw.start < span.end
                    }),
                    "{label}"
                );
            }
        }
    }
}
