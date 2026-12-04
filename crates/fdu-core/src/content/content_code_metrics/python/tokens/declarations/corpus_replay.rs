//! Optional whole-file replay for an independently prepared Python corpus.

use std::env;
use std::fs;
use std::io::{self, BufWriter, Write};
use std::path::PathBuf;

use super::{Declaration, DeclarationKind, Limits, Proof, Stop, Token};
use crate::content::MetricValues;
use crate::content::content_code_metrics::python::tokens::TokenSink;
use crate::content::content_code_metrics::{CodeMachine, EmptySink, LINE_WINDOW_BYTES};

struct Outcome {
    declarations: Vec<Declaration>,
    stop: Option<(Stop, usize)>,
    observed: MetricValues,
    control: MetricValues,
}

fn replay(source: &[u8], chunk: usize, window: usize) -> Outcome {
    let mut proof = Proof::new(Limits::default());
    let mut stop_offset = None;
    let sink = TokenSink::with_layout(|token: Token<'_>| {
        let previous = proof.stop;
        proof.observe(&token);
        if previous.is_none() && proof.stop.is_some() {
            stop_offset = Some(token.span.start);
        }
    });
    let mut observed = CodeMachine::new("python", window, sink).expect("Python observer");
    let mut control = CodeMachine::new("python", window, EmptySink).expect("Python counter");
    for bytes in source.chunks(chunk) {
        observed.push(bytes);
        control.push(bytes);
    }
    observed.finish_unterminated();
    observed.sink.finish();
    control.finish_unterminated();
    let metrics = observed.metrics;
    drop(observed);
    let (declarations, stop) = proof.finish();
    Outcome {
        declarations,
        stop: stop.map(|reason| (reason, stop_offset.unwrap_or(source.len()))),
        observed: metrics,
        control: control.metrics,
    }
}

fn write_counts(output: &mut impl Write, metrics: MetricValues) -> io::Result<()> {
    write!(
        output,
        "\t{}\t{}\t{}\t{}",
        metrics.physical_lines, metrics.code_lines, metrics.comment_lines, metrics.code_blank_lines
    )
}

#[test]
#[ignore = "requires corpus input and output paths"]
fn python_declaration_corpus() -> io::Result<()> {
    let inputs = PathBuf::from(env::var_os("FDU_PYTHON_CORPUS_INPUT").expect("corpus path"));
    let results = env::var_os("FDU_PYTHON_CORPUS_OUTPUT").expect("corpus result path");
    let mut output = BufWriter::new(fs::File::create(results)?);
    for entry in fs::read_dir(inputs)? {
        let path = entry?.path();
        let index = path.file_stem().and_then(|name| name.to_str()).expect("decimal corpus path");
        assert!(index.bytes().all(|byte| byte.is_ascii_digit()));
        let source = fs::read(&path)?;
        for (schedule, (chunk, window)) in
            [(137, 1), (64 * 1024, LINE_WINDOW_BYTES)].into_iter().enumerate()
        {
            let outcome = replay(&source, chunk, window);
            let (reason, offset) = outcome.stop.map_or_else(
                || ("-".to_string(), source.len()),
                |(reason, offset)| (format!("{reason:?}"), offset),
            );
            write!(output, "F\t{index}\t{schedule}\t{}\t{reason}\t{offset}", source.len())?;
            write_counts(&mut output, outcome.observed)?;
            write_counts(&mut output, outcome.control)?;
            writeln!(output, "\t{}", outcome.observed == outcome.control)?;
            for declaration in outcome.declarations {
                let kind = match declaration.kind {
                    DeclarationKind::Class => "class",
                    DeclarationKind::Function => "function",
                    DeclarationKind::AsyncFunction => "async_function",
                };
                let parent =
                    declaration.parent.map_or_else(|| "-".to_string(), |id| id.to_string());
                writeln!(
                    output,
                    "D\t{index}\t{schedule}\t{kind}\t{}\t{parent}\t{}\t{}\t{}\t{}\t{}",
                    declaration.name,
                    declaration.span.start,
                    declaration.span.end,
                    declaration.name_span.start,
                    declaration.name_span.end,
                    declaration.header_end,
                )?;
            }
        }
    }
    output.flush()
}
