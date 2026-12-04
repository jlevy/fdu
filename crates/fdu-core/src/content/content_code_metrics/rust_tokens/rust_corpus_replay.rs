//! Optional whole-file Rust function-name replay; inputs are exported by the QA driver.

use std::env;
use std::fs;
use std::io::{self, BufWriter, Write};
use std::path::PathBuf;

use super::{Event, TokenSink};
use crate::content::MetricValues;
use crate::content::content_code_metrics::{CodeMachine, EmptySink, LINE_WINDOW_BYTES};

#[derive(Debug, PartialEq, Eq)]
struct Outcome {
    events: Vec<Event>,
    complete: bool,
    metrics: MetricValues,
    by_line: Vec<MetricValues>,
}

fn replay(source: &[u8], chunk: usize, window: usize) -> Outcome {
    let mut events = Vec::new();
    let mut observed = CodeMachine::new("rust", window, TokenSink::new(|event| events.push(event)))
        .expect("Rust observer");
    let mut control = CodeMachine::new("rust", window, EmptySink).expect("Rust counter");
    for bytes in source.chunks(chunk) {
        observed.push(bytes);
        control.push(bytes);
    }
    observed.finish_unterminated();
    control.finish_unterminated();
    let complete = observed.sink.finish();
    assert_eq!(observed.metrics, control.metrics, "EmptySink metric parity");
    assert_eq!(observed.by_line, control.by_line, "EmptySink per-line parity");
    let metrics = observed.metrics;
    let by_line = std::mem::take(&mut observed.by_line);
    drop(observed);
    Outcome { events, complete, metrics, by_line }
}

#[test]
#[ignore = "requires explicit corpus inputs, count, and output from compare_rust_corpus.py"]
fn rust_function_name_corpus() -> io::Result<()> {
    let inputs = PathBuf::from(env::var_os("FDU_RUST_CORPUS_INPUT").expect("corpus path"));
    let count: usize = env::var("FDU_RUST_CORPUS_COUNT")
        .expect("corpus source count")
        .parse()
        .expect("decimal corpus source count");
    assert!(count > 0, "an empty corpus is not evidence");
    let results = env::var_os("FDU_RUST_CORPUS_OUTPUT").expect("corpus result path");
    let mut output = BufWriter::new(fs::File::create(results)?);
    for index in 0..count {
        let source = fs::read(inputs.join(format!("{index:05}.rs")))?;
        let baseline = replay(&source, source.len().max(1), LINE_WINDOW_BYTES);
        for chunk in [source.len().max(1), 7, 1] {
            for window in [LINE_WINDOW_BYTES, 3, 1] {
                assert_eq!(replay(&source, chunk, window), baseline, "file {index} parity");
            }
        }
        let metrics = baseline.metrics;
        writeln!(
            output,
            "F\t{index}\t{}\t{}\t{}\t{}\t{}\t{}",
            source.len(),
            baseline.complete,
            metrics.physical_lines,
            metrics.code_lines,
            metrics.comment_lines,
            metrics.code_blank_lines,
        )?;
        for event in baseline.events {
            match event {
                Event::Function { name, raw } => {
                    writeln!(output, "D\t{index}\t{}\t{}\t{raw}", name.start, name.end)?;
                }
                Event::Stopped { offset, reason } => {
                    writeln!(output, "S\t{index}\t{offset}\t{reason:?}")?;
                }
            }
        }
        writeln!(output, "P\t{index}\t9\ttrue")?;
    }
    output.flush()
}
