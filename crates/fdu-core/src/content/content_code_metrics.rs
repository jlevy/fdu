//! Streaming common-language source-line classification.

use std::path::Path;

use super::MetricValues;

mod javascript;
mod python;

/// Bytes of the current line the accumulator holds before it classifies them piecewise.
///
/// A line shorter than this is classified whole, as every line always was; a longer one
/// is classified in pieces as it arrives, so what a line costs is this window plus the
/// longest token a piece cannot yet decide, never the line (fdu-1zb6).
const LINE_WINDOW_BYTES: usize = 64 * 1024;

/// Streaming `code-sloc-v1` counter for a supported language (analyzer version 6).
///
/// The counter retains parser state, the per-line facts the classifier reads, and a
/// bounded window of the current line: a line is classified in pieces as it arrives,
/// and a one-line minified or generated source costs a worker the window, not the file.
/// Mixed code/comment lines are code, blank lines inside block comments are comments,
/// and multiline string lines are code. Line endings follow the same LF, CRLF, lone-CR,
/// and unterminated-final-line contract as the basic analyzer.
#[derive(Debug)]
pub struct CodeAccumulator {
    machine: CodeMachine<EmptySink>,
}

/// The classifier owns all lexical decisions; a sink only observes committed bytes.
///
/// This is a fragment seam, not a complete token API: identifiers and operators in
/// normal code are not tokenized, heredoc headers include their unscanned tail, and
/// fragments can be split by line windows. A consumer must not feed state back into
/// the classifier. Scanner-ready token boundaries are a separate change (fdu-xwit).
/// Each source byte is delivered once, in order, by the time the machine finishes;
/// undecided bytes remain buffered until their existing classifier decision commits.
trait ClassifierSink {
    /// Keep observation-only work out of the empty-sink instantiation.
    const ENABLED: bool;

    fn fragment(&mut self, context: LexicalContext, bytes: &[u8]);

    /// The source dialect for a JavaScript-family file, announced once before any
    /// bytes, including on empty input. `None` means its final extension is unknown
    /// or no source path was supplied; the file-type ID alone cannot select TSX.
    /// This identity does not promise dialect-aware tokenization: existing lexical
    /// decisions and metric semantics are unchanged by the announcement.
    fn javascript_dialect(&mut self, _dialect: Option<javascript::Dialect>) {}

    /// A Python transition at the next byte offset, after all earlier fragments. A
    /// nonempty delimiter is subsequently delivered by `fragment`, exactly once.
    /// Zero width marks a line or input boundary or a point where context becomes
    /// uncertain. After `QuoteContextLost`, fragments and transitions require
    /// independent recovery before they can confirm new literals.
    fn python_boundary(&mut self, _boundary: python::Boundary, _width: usize) {}

    /// A physical Python newline at the next byte offset, after its line body was
    /// classified and before line-end recovery changes the lexical mode. The original
    /// CR/LF fragments follow exactly once. A CRLF pair gets one announcement,
    /// and EOF leaves synthetic line closure to the consumer. After a reported
    /// loss, a consumer still needs to establish recovery independently.
    fn python_newline(&mut self, _mode: python::NewlineMode) {}

    /// Subsequent context is opaque; an observer may retain only independently
    /// confirmed prefix facts. Counts on malformed input remain best effort.
    fn context_lost(&mut self);
}

#[derive(Debug)]
struct EmptySink;

impl ClassifierSink for EmptySink {
    const ENABLED: bool = false;

    fn fragment(&mut self, _context: LexicalContext, _bytes: &[u8]) {}

    fn context_lost(&mut self) {}
}

/// Context assigned by an existing classifier decision, including its delimiters.
///
/// Adjacent fragments with the same context can be coalesced without changing their
/// meaning. Line-ending fragments preserve the original CR, LF, or CRLF bytes (a
/// CRLF may arrive as two fragments); they do not describe the surrounding state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LexicalContext {
    Code,
    Whitespace,
    Comment,
    String,
    EscapedIdentifier,
    Regex,
    HeredocHeader,
    HeredocBody,
    Bom,
    LineEnding,
    /// Protective or malformed-input recovery, never a trusted string or code span.
    Opaque,
}

impl LexicalContext {
    fn for_state(state: &State, language: Language, python: Option<&python::FString>) -> Self {
        match state {
            State::Normal => Self::Code,
            State::BlockComment { .. } | State::RubyBlock => Self::Comment,
            State::Delimited { .. } if language == Language::Lean => Self::EscapedIdentifier,
            State::Quoted { .. }
            | State::TripleQuoted { .. }
            | State::RustRaw { .. }
            | State::Delimited { .. }
            | State::RubyPercent { .. } => Self::String,
            State::Regex { .. } => Self::Regex,
            State::Heredoc { .. } => Self::HeredocBody,
            State::Python => python.expect("active python f-string").context(),
        }
    }
}

/// The private sink-hosting machine keeps the public counter concrete.
#[derive(Debug)]
struct CodeMachine<S> {
    sink: S,
    syntax: Syntax,
    state: State,
    /// Bytes of the current line not yet classified.
    window: Vec<u8>,
    /// Bytes of the current line already classified and dropped from the window.
    consumed: usize,
    /// The last byte dropped from the window, which the line's trailing backslash reads.
    last_dropped: Option<u8>,
    /// The window length at which the next piece is classified.
    next_scan_at: usize,
    /// How far the window grows between piece scans.
    window_bytes: usize,
    /// The largest window held, for the bound's own test.
    #[cfg(test)]
    peak_window: usize,
    /// The metrics after each line finished, for the oracle's line-by-line comparison.
    #[cfg(test)]
    by_line: Vec<MetricValues>,
    previous_cr: bool,
    line: LineScan,
    javascript: JavaScriptContext,
    shell: ShellContext,
    /// Persistent Python f-string state reused across top-level f-strings in the file.
    python: Option<Box<python::FString>>,
    metrics: MetricValues,
}

#[derive(Debug)]
struct JavaScriptContext {
    regex_allowed: bool,
    pending_control_paren: bool,
    paren_control: Vec<bool>,
    after_dot: bool,
}

#[derive(Debug, Default)]
struct ShellContext {
    // The number of unmatched parentheses in a shell arithmetic expression.
    // `<<` there is a shift operator, not a heredoc opener.
    arithmetic_parens: usize,
}

impl Default for JavaScriptContext {
    fn default() -> Self {
        Self {
            regex_allowed: true,
            pending_control_paren: false,
            paren_control: Vec::new(),
            after_dot: false,
        }
    }
}

/// What the classifier knows about the line in progress, carried across its pieces.
///
/// These were the locals of a classifier that saw each line whole. A piece scan reads
/// and leaves them exactly as the whole-line scan would have at that byte.
#[derive(Debug, Default)]
#[allow(clippy::struct_excessive_bools)]
struct LineScan {
    /// Whether the decisions made at the start of a line have been made.
    started: bool,
    /// The line began with a byte-order mark, which is skipped and not scanned.
    bom: bool,
    code: bool,
    comment: bool,
    whitespace_boundary: bool,
    /// The rest of the line is dropped unread: after a line comment or a heredoc
    /// opener, and for a line whose class its start decided.
    rest_ignored: bool,
    /// A C string opened in this line: its `multiline` is whether the line ends with a
    /// backslash, which the whole-line classifier read when the string opened and a
    /// piece scan can only read at the line's end.
    c_string_opened: bool,
    /// An odd run of backslashes protects the next byte in a Python triple-quoted
    /// literal. This survives compaction and resets at the next line.
    python_triple_escape: bool,
    /// The last character scanned in normal state was part of a Lean identifier, or a
    /// `.` that continues one, so a `'` here is a prime, as in `h'`, and an `r` cannot
    /// open a raw string. Only Lean's instance of the scan reads or writes it.
    identifier: bool,
    /// The terminator probe while the line is a heredoc body.
    heredoc: Option<HeredocProbe>,
}

/// Whether a heredoc body line is its terminator, decided as the line arrives.
///
/// The whole-line classifier compared the line, less its indentation, with the
/// terminator; a piece scan keeps the indentation count and at most the terminator's
/// length of what follows, and a line already longer than that can never match.
#[derive(Debug, Default)]
struct HeredocProbe {
    indent_done: bool,
    mismatch: bool,
    candidate: Vec<u8>,
}

#[derive(Clone, Copy, Debug)]
#[allow(clippy::struct_excessive_bools)]
struct Syntax {
    language: Language,
    line_comments: &'static [&'static [u8]],
    block: Option<BlockSyntax>,
    nested_blocks: bool,
    triple_quotes: bool,
    backtick_strings: bool,
    rust_raw_strings: bool,
    shell_hash_boundary: bool,
    ruby_blocks: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Language {
    Rust,
    JavaScript,
    C,
    Cpp,
    CSharp,
    Java,
    Kotlin,
    Swift,
    Go,
    Php,
    Python,
    Ruby,
    Shell,
    Sql,
    Lean,
}

impl Syntax {
    fn for_type(file_type: &str) -> Option<Self> {
        let c_like = Self {
            language: Language::C,
            line_comments: &[b"//"],
            block: Some(BlockSyntax { open: b"/*", close: b"*/" }),
            nested_blocks: false,
            triple_quotes: false,
            backtick_strings: false,
            rust_raw_strings: false,
            shell_hash_boundary: false,
            ruby_blocks: false,
        };
        match file_type {
            "rust" => Some(Self {
                language: Language::Rust,
                nested_blocks: true,
                rust_raw_strings: true,
                ..c_like
            }),
            "javascript" | "typescript" => {
                Some(Self { language: Language::JavaScript, backtick_strings: true, ..c_like })
            }
            "go" => Some(Self { language: Language::Go, backtick_strings: true, ..c_like }),
            "c" => Some(c_like),
            "cpp" => Some(Self { language: Language::Cpp, ..c_like }),
            "csharp" => Some(Self { language: Language::CSharp, ..c_like }),
            "java" => Some(Self { language: Language::Java, ..c_like }),
            "kotlin" => Some(Self {
                language: Language::Kotlin,
                nested_blocks: true,
                triple_quotes: true,
                ..c_like
            }),
            "swift" => Some(Self {
                language: Language::Swift,
                nested_blocks: true,
                triple_quotes: true,
                ..c_like
            }),
            "php" => {
                Some(Self { language: Language::Php, line_comments: &[b"//", b"#"], ..c_like })
            }
            "python" | "ruby" => Some(Self {
                language: if file_type == "ruby" { Language::Ruby } else { Language::Python },
                line_comments: &[b"#"],
                block: None,
                nested_blocks: false,
                triple_quotes: true,
                backtick_strings: false,
                rust_raw_strings: false,
                shell_hash_boundary: false,
                ruby_blocks: file_type == "ruby",
            }),
            "shell" => Some(Self {
                language: Language::Shell,
                line_comments: &[b"#"],
                block: None,
                nested_blocks: false,
                triple_quotes: false,
                backtick_strings: true,
                rust_raw_strings: false,
                shell_hash_boundary: true,
                ruby_blocks: false,
            }),
            "sql" => Some(Self {
                language: Language::Sql,
                line_comments: &[b"--"],
                block: Some(BlockSyntax { open: b"/*", close: b"*/" }),
                nested_blocks: false,
                triple_quotes: false,
                backtick_strings: true,
                rust_raw_strings: false,
                shell_hash_boundary: false,
                ruby_blocks: false,
            }),
            // Lean 4's tokenizer: nested `/- -/` comments, of which `/--` and `/-!` are
            // documentation; strings that may span lines; raw strings spelled as Rust
            // spells them; character literals; and `«»` identifiers, which may hold any
            // text. Lean-only sites in the scan read its `LEAN` parameter.
            "lean" => Some(Self {
                language: Language::Lean,
                line_comments: &[b"--"],
                block: Some(BlockSyntax { open: b"/-", close: b"-/" }),
                nested_blocks: true,
                rust_raw_strings: true,
                ..c_like
            }),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct BlockSyntax {
    open: &'static [u8],
    close: &'static [u8],
}

#[derive(Clone, Debug)]
enum State {
    Normal,
    BlockComment { depth: u16 },
    Quoted { quote: u8, escaped: bool, multiline: bool, doubled: bool },
    TripleQuoted { quote: u8, width: usize },
    RustRaw { hashes: u8 },
    Delimited { close: Vec<u8> },
    Heredoc { terminator: Vec<u8>, indent: bool, php: bool },
    RubyPercent { open: u8, close: u8, depth: usize },
    Regex { escaped: bool, in_class: bool },
    RubyBlock,
    Python,
}

/// SWAR 8-byte-at-a-time scan for the first `\n` (`0x0A`) or `\r` (`0x0D`) byte.
#[inline]
pub(crate) fn find_line_break(bytes: &[u8]) -> Option<usize> {
    const LO: u64 = 0x0101_0101_0101_0101;
    const HI: u64 = 0x8080_8080_8080_8080;
    const LF: u64 = 0x0a0a_0a0a_0a0a_0a0a;
    const CR: u64 = 0x0d0d_0d0d_0d0d_0d0d;

    let mut offset = 0usize;
    let (chunks, remainder) = bytes.as_chunks::<8>();
    for &chunk in chunks {
        let word = u64::from_le_bytes(chunk);
        let x_lf = word ^ LF;
        let x_cr = word ^ CR;
        let hits = (x_lf.wrapping_sub(LO) & !x_lf & HI) | (x_cr.wrapping_sub(LO) & !x_cr & HI);
        if hits != 0 {
            return Some(offset + (hits.trailing_zeros() as usize >> 3));
        }
        offset += 8;
    }
    for (idx, &b) in remainder.iter().enumerate() {
        if b == b'\n' || b == b'\r' {
            return Some(offset + idx);
        }
    }
    None
}

const UTF8_BOM: &[u8] = &[0xef, 0xbb, 0xbf];

impl CodeAccumulator {
    /// Create a counter for one stable file-type ID, or return `None` when
    /// `code-sloc-v1` does not claim that language.
    pub fn for_type(file_type: &str) -> Option<Self> {
        Some(Self { machine: CodeMachine::new(file_type, LINE_WINDOW_BYTES, EmptySink)? })
    }

    /// Keep the source path available to an observing machine without changing the
    /// public type-only counter. The empty sink neither inspects nor retains it.
    pub(crate) fn for_source(file_type: &str, source_path: &Path) -> Option<Self> {
        Some(Self {
            machine: CodeMachine::for_source(
                file_type,
                Some(source_path),
                LINE_WINDOW_BYTES,
                EmptySink,
            )?,
        })
    }

    /// Consume an arbitrary byte chunk.
    pub fn push(&mut self, chunk: &[u8]) {
        self.machine.push(chunk);
    }

    /// Finish an unterminated final line and return its additive metrics.
    pub fn finish(mut self) -> MetricValues {
        self.machine.finish_unterminated();
        self.machine.metrics
    }

    #[cfg(test)]
    fn with_window_bytes(file_type: &str, window_bytes: usize) -> Option<Self> {
        Some(Self { machine: CodeMachine::new(file_type, window_bytes, EmptySink)? })
    }

    #[cfg(test)]
    fn peak_window(&self) -> usize {
        self.machine.peak_window
    }

    #[cfg(test)]
    fn finish_by_line(mut self) -> (MetricValues, Vec<MetricValues>) {
        self.machine.finish_unterminated();
        (self.machine.metrics, self.machine.by_line)
    }
}

impl<S: ClassifierSink> CodeMachine<S> {
    fn new(file_type: &str, window_bytes: usize, sink: S) -> Option<Self> {
        Self::for_source(file_type, None, window_bytes, sink)
    }

    fn for_source(
        file_type: &str,
        source_path: Option<&Path>,
        window_bytes: usize,
        mut sink: S,
    ) -> Option<Self> {
        let syntax = Syntax::for_type(file_type)?;
        if S::ENABLED && syntax.language == Language::JavaScript {
            sink.javascript_dialect(source_path.and_then(javascript::Dialect::from_path));
        }
        let window_bytes = window_bytes.max(1);
        Some(Self {
            sink,
            syntax,
            state: State::Normal,
            window: Vec::new(),
            consumed: 0,
            last_dropped: None,
            next_scan_at: window_bytes,
            window_bytes,
            #[cfg(test)]
            peak_window: 0,
            #[cfg(test)]
            by_line: Vec::new(),
            previous_cr: false,
            line: LineScan::default(),
            javascript: JavaScriptContext::default(),
            shell: ShellContext::default(),
            python: None,
            metrics: MetricValues::default(),
        })
    }

    fn push(&mut self, mut chunk: &[u8]) {
        if chunk.is_empty() {
            return;
        }
        if self.previous_cr {
            self.previous_cr = false;
            if chunk[0] == b'\n' {
                self.fragment(LexicalContext::LineEnding, b"\n");
                chunk = &chunk[1..];
            }
        }
        while !chunk.is_empty() {
            if let Some(pos) = find_line_break(chunk) {
                let seg = &chunk[..pos];
                let nl = chunk[pos];
                if self.window.is_empty() && self.consumed == 0 && seg.len() < self.next_scan_at {
                    self.finish_borrowed_line(seg, true);
                } else {
                    self.push_line_bytes(seg);
                    self.finish_line(true);
                }
                if nl == b'\r' {
                    self.fragment(LexicalContext::LineEnding, b"\r");
                    if chunk.get(pos + 1) == Some(&b'\n') {
                        self.fragment(LexicalContext::LineEnding, b"\n");
                        chunk = &chunk[pos + 2..];
                    } else if pos + 1 == chunk.len() {
                        self.previous_cr = true;
                        break;
                    } else {
                        chunk = &chunk[pos + 1..];
                    }
                } else {
                    self.fragment(LexicalContext::LineEnding, b"\n");
                    chunk = &chunk[pos + 1..];
                }
            } else {
                self.push_line_bytes(chunk);
                break;
            }
        }
    }

    fn push_line_bytes(&mut self, mut bytes: &[u8]) {
        while !bytes.is_empty() {
            let room = self.next_scan_at.saturating_sub(self.window.len()).max(1);
            let take = bytes.len().min(room);
            self.window.extend_from_slice(&bytes[..take]);
            bytes = &bytes[take..];
            if self.window.len() >= self.next_scan_at {
                self.scan(false);
            }
        }
    }

    fn finish_unterminated(&mut self) {
        let bom_only = self.consumed == 0 && self.window == UTF8_BOM;
        if self.consumed + self.window.len() > 0 && !bom_only {
            self.finish_line(false);
        } else if bom_only && S::ENABLED {
            self.sink.fragment(LexicalContext::Bom, &self.window);
        }
        if matches!(self.state, State::Python)
            && self.python.as_deref_mut().expect("active python f-string").finish_input()
            && S::ENABLED
        {
            self.sink.context_lost();
        }
        if S::ENABLED
            && self.syntax.language == Language::Python
            && matches!(self.state, State::Quoted { .. } | State::TripleQuoted { .. })
        {
            self.sink.python_boundary(python::Boundary::QuoteContextLost, 0);
        }
    }

    fn fragment(&mut self, context: LexicalContext, bytes: &[u8]) {
        if S::ENABLED {
            self.sink.fragment(context, bytes);
        }
    }

    fn finish_borrowed_line(&mut self, line: &[u8], has_line_ending: bool) {
        self.scan_borrowed_final(line);
        let ends_with_backslash = line.last().copied().or(self.last_dropped) == Some(b'\\');
        self.complete_line_end(has_line_ending, ends_with_backslash);
    }

    fn finish_line(&mut self, has_line_ending: bool) {
        self.scan(true);
        let ends_with_backslash = self.window.last().copied().or(self.last_dropped) == Some(b'\\');
        self.complete_line_end(has_line_ending, ends_with_backslash);
    }

    fn complete_line_end(&mut self, has_line_ending: bool, ends_with_backslash: bool) {
        if S::ENABLED && has_line_ending && self.syntax.language == Language::Python {
            let mode = match &self.state {
                State::Normal => python::NewlineMode::Code,
                State::Quoted { .. } | State::TripleQuoted { .. } => {
                    python::NewlineMode::OrdinaryLiteral
                }
                State::Python => {
                    self.python.as_deref().expect("active python f-string").newline_mode()
                }
                _ => python::NewlineMode::Opaque,
            };
            self.sink.python_newline(mode);
        }
        if self.syntax.language == Language::C
            && self.line.c_string_opened
            && let State::Quoted { quote: b'"', multiline, .. } = &mut self.state
        {
            *multiline = ends_with_backslash;
        }
        match &mut self.state {
            State::Quoted { multiline: false, escaped: true, .. }
                if matches!(self.syntax.language, Language::C | Language::Cpp) =>
            {
                self.state =
                    State::Quoted { quote: b'"', escaped: false, multiline: false, doubled: false };
            }
            State::Quoted { multiline: false, escaped, .. }
                if self.syntax.language == Language::Python && has_line_ending && *escaped =>
            {
                // The backslash protects the physical newline. The next byte still
                // belongs to the literal, and it has no pending escape.
                *escaped = false;
            }
            State::Quoted { multiline: false, .. } | State::Regex { .. } => {
                #[cfg(test)]
                if S::ENABLED && self.syntax.language == Language::Rust {
                    // The counter recovers at the line boundary. A complete
                    // declaration observer cannot trust the recovered context.
                    self.sink.context_lost();
                }
                if S::ENABLED && self.syntax.language == Language::Python {
                    self.sink.python_boundary(python::Boundary::QuoteContextLost, 0);
                }
                self.state = State::Normal;
            }
            State::Quoted { multiline: true, escaped, .. } => *escaped = false,
            State::Python => {
                match self.python.as_deref_mut().expect("active python f-string").finish_line() {
                    python::LineEnd::LostContext if S::ENABLED => self.sink.context_lost(),
                    python::LineEnd::ResumeExpression if S::ENABLED && has_line_ending => {
                        self.sink.python_boundary(python::Boundary::FormatResume, 0);
                    }
                    _ => {}
                }
            }
            _ => {}
        }
        self.metrics.physical_lines = self.metrics.physical_lines.saturating_add(1);
        if self.line.code {
            self.metrics.code_lines = self.metrics.code_lines.saturating_add(1);
        } else if self.line.comment {
            self.metrics.comment_lines = self.metrics.comment_lines.saturating_add(1);
        } else {
            self.metrics.code_blank_lines = self.metrics.code_blank_lines.saturating_add(1);
        }
        #[cfg(test)]
        self.by_line.push(self.metrics);
        self.window.clear();
        self.consumed = 0;
        self.last_dropped = None;
        self.next_scan_at = self.window_bytes;
        self.line = LineScan::default();
    }

    /// Classify one complete fresh line directly from its borrowed slice without copying
    /// into `self.window`.
    fn scan_borrowed_final(&mut self, mut line: &[u8]) {
        self.line.started = true;
        self.line.whitespace_boundary = matches!(self.state, State::Normal);
        self.line.code = matches!(
            self.state,
            State::Quoted { .. }
                | State::TripleQuoted { .. }
                | State::RustRaw { .. }
                | State::Delimited { .. }
                | State::Heredoc { .. }
                | State::RubyPercent { .. }
                | State::Regex { .. }
        ) || (matches!(self.state, State::Python)
            && self.python.as_deref().expect("active python f-string").starts_code_line());
        self.line.comment = matches!(self.state, State::BlockComment { .. });
        if matches!(self.state, State::Heredoc { .. }) {
            self.line.heredoc = Some(HeredocProbe::default());
            self.probe_heredoc_slice(line, true);
            return;
        }
        if matches!(self.state, State::RubyBlock) {
            if line.starts_with(b"=end") {
                self.state = State::Normal;
            }
            self.line.comment = true;
            self.line.rest_ignored = true;
            if S::ENABLED {
                self.sink.fragment(LexicalContext::Comment, line);
            }
            return;
        }
        if self.syntax.ruby_blocks
            && matches!(self.state, State::Normal)
            && line.starts_with(b"=begin")
        {
            self.state = State::RubyBlock;
            self.line.comment = true;
            self.line.rest_ignored = true;
            if S::ENABLED {
                self.sink.fragment(LexicalContext::Comment, line);
            }
            return;
        }
        if let Some(rest) = line.strip_prefix(UTF8_BOM) {
            self.line.bom = true;
            self.fragment(LexicalContext::Bom, UTF8_BOM);
            self.last_dropped = Some(UTF8_BOM[UTF8_BOM.len() - 1]);
            self.consumed += UTF8_BOM.len();
            line = rest;
        }
        if line.is_empty() {
            return;
        }
        let piece = match self.syntax.language {
            Language::Lean => scan_piece::<true, false, S>(self, line, true),
            Language::Python => scan_piece::<false, true, S>(self, line, true),
            _ => scan_piece::<false, false, S>(self, line, true),
        };
        if piece.consumed > 0 {
            self.last_dropped = Some(line[piece.consumed - 1]);
            self.consumed += piece.consumed;
        }
        if piece.rest_ignored {
            self.line.rest_ignored = true;
        }
    }

    /// Classify what the window holds, as far as it can be decided.
    ///
    /// `final_piece` says the line ends here, so every site decides on what there is,
    /// as the whole-line classifier did; otherwise a site that would read past the
    /// window waits for more bytes.
    fn scan(&mut self, final_piece: bool) {
        #[cfg(test)]
        {
            self.peak_window = self.peak_window.max(self.window.len());
        }
        if !self.line.started && !self.start_line(final_piece) {
            self.next_scan_at = self.window.len().saturating_mul(2).max(self.window_bytes);
            return;
        }
        if self.line.rest_ignored {
            if S::ENABLED {
                let context = if matches!(self.state, State::Heredoc { .. }) {
                    LexicalContext::HeredocHeader
                } else {
                    LexicalContext::Comment
                };
                self.sink.fragment(context, &self.window);
            }
            self.drop_window();
        } else if self.line.heredoc.is_some() {
            self.probe_heredoc(final_piece);
        } else {
            // Lean and Python have specialized instances of the scan loop, so other
            // languages pay neither for Lean identifier tracking nor for Python f-string
            // prefix probing.
            let window = std::mem::take(&mut self.window);
            let piece = match self.syntax.language {
                Language::Lean => scan_piece::<true, false, S>(self, &window, final_piece),
                Language::Python => scan_piece::<false, true, S>(self, &window, final_piece),
                _ => scan_piece::<false, false, S>(self, &window, final_piece),
            };
            self.window = window;
            let stalled = piece.consumed == 0 && !final_piece;
            self.drop_consumed(piece.consumed);
            if piece.rest_ignored {
                self.line.rest_ignored = true;
                self.drop_window();
            }
            if stalled {
                // A token the window's edge cuts, such as a run of raw-string hashes:
                // rescan after the window has grown, not after every byte.
                self.next_scan_at = self.window.len().saturating_mul(2).max(self.window_bytes);
                return;
            }
        }
        self.next_scan_at = self.window.len().saturating_add(self.window_bytes);
    }

    /// The decisions the whole-line classifier made before scanning bytes: the line's
    /// flags, a heredoc body, a Ruby block line, and a leading byte-order mark.
    ///
    /// Returns `false` when they need more of the line than the window holds.
    fn start_line(&mut self, final_piece: bool) -> bool {
        // `=begin` is the longest of the line-start patterns.
        if !final_piece && self.window.len() < 6 {
            return false;
        }
        self.line.started = true;
        self.line.whitespace_boundary = matches!(self.state, State::Normal);
        self.line.code = matches!(
            self.state,
            State::Quoted { .. }
                | State::TripleQuoted { .. }
                | State::RustRaw { .. }
                | State::Delimited { .. }
                | State::Heredoc { .. }
                | State::RubyPercent { .. }
                | State::Regex { .. }
        ) || (matches!(self.state, State::Python)
            && self.python.as_deref().expect("active python f-string").starts_code_line());
        self.line.comment = matches!(self.state, State::BlockComment { .. });
        if matches!(self.state, State::Heredoc { .. }) {
            self.line.heredoc = Some(HeredocProbe::default());
            return true;
        }
        if matches!(self.state, State::RubyBlock) {
            if self.window.starts_with(b"=end") {
                self.state = State::Normal;
            }
            self.line.comment = true;
            self.line.rest_ignored = true;
            return true;
        }
        if self.syntax.ruby_blocks
            && matches!(self.state, State::Normal)
            && self.window.starts_with(b"=begin")
        {
            self.state = State::RubyBlock;
            self.line.comment = true;
            self.line.rest_ignored = true;
            return true;
        }
        if self.window.starts_with(UTF8_BOM) {
            self.line.bom = true;
            self.fragment(LexicalContext::Bom, UTF8_BOM);
            self.drop_consumed(UTF8_BOM.len());
        }
        true
    }

    /// Feed the window to the heredoc terminator probe and drop it.
    fn probe_heredoc(&mut self, final_piece: bool) {
        let window = std::mem::take(&mut self.window);
        self.probe_heredoc_slice(&window, final_piece);
        self.window = window;
        self.drop_window();
    }

    fn probe_heredoc_slice(&mut self, slice: &[u8], final_piece: bool) {
        let State::Heredoc { terminator, indent, php } = &self.state else {
            unreachable!("the probe runs in heredoc state only");
        };
        let (terminator, indent, php) = (terminator.clone(), *indent, *php);
        let shell = self.syntax.language == Language::Shell;
        let probe = self.line.heredoc.as_mut().expect("a heredoc line has its probe");
        let mut rest: &[u8] = slice;
        if indent && !probe.indent_done {
            let indentation = rest
                .iter()
                .take_while(|byte| if shell { **byte == b'\t' } else { byte.is_ascii_whitespace() })
                .count();
            rest = &rest[indentation..];
            if !rest.is_empty() || final_piece {
                probe.indent_done = true;
            }
        }
        let longest = terminator.len() + usize::from(php);
        if !probe.mismatch {
            if probe.candidate.len() + rest.len() > longest {
                probe.mismatch = true;
                probe.candidate = Vec::new();
            } else {
                probe.candidate.extend_from_slice(rest);
            }
        }
        if final_piece
            && !probe.mismatch
            && (probe.candidate == terminator
                || (php && probe.candidate.strip_suffix(b";") == Some(terminator.as_slice())))
        {
            self.state = State::Normal;
        }
        if S::ENABLED {
            self.sink.fragment(LexicalContext::HeredocBody, slice);
        }
    }

    fn drop_window(&mut self) {
        self.drop_consumed(self.window.len());
    }

    fn drop_consumed(&mut self, count: usize) {
        if count == 0 {
            return;
        }
        self.last_dropped = Some(self.window[count - 1]);
        self.consumed += count;
        self.window.drain(..count);
    }
}

/// What a piece scan came to.
struct PieceScan {
    /// Bytes of the window the scan decided; the rest wait for more bytes or the end.
    consumed: usize,
    /// The rest of the line is dropped unread: a line comment or a heredoc opener.
    rest_ignored: bool,
}

/// Whether `rest` is a proper prefix of `token`: more bytes could complete it.
fn prefix_of(rest: &[u8], token: &[u8]) -> bool {
    rest.len() < token.len() && token.starts_with(rest)
}

fn is_tag_byte(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

/// Whether `rest`, cut by the window's edge, could still become a C++ raw-string opener.
fn cpp_raw_could_continue(rest: &[u8]) -> bool {
    if prefix_of(rest, b"R\"") {
        return true;
    }
    let Some(delimiter) = rest.strip_prefix(b"R\"") else { return false };
    delimiter.len() <= 16
        && !delimiter.iter().any(|b| b.is_ascii_whitespace() || matches!(b, b'\\' | b'(' | b')'))
}

/// Whether `rest`, cut by the window's edge, could still become a SQL dollar-quote opener.
fn sql_dollar_could_continue(rest: &[u8]) -> bool {
    let Some(tag) = rest.strip_prefix(b"$") else { return false };
    tag.first().is_none_or(|first| first.is_ascii_alphabetic() || *first == b'_')
        && tag.iter().all(|byte| is_tag_byte(*byte))
}

/// Whether `rest`, cut by the window's edge, could still become a heredoc opener.
fn heredoc_could_continue(language: Language, rest: &[u8]) -> bool {
    let php = language == Language::Php;
    if !matches!(language, Language::Ruby | Language::Shell | Language::Php) {
        return false;
    }
    let opener: &[u8] = if php { b"<<<" } else { b"<<" };
    if prefix_of(rest, opener) {
        return true;
    }
    let Some(mut tail) = rest.strip_prefix(opener) else { return false };
    if !php && matches!(tail.first(), Some(b'-' | b'~')) {
        tail = &tail[1..];
    }
    if matches!(tail.first(), Some(b'\'' | b'"')) {
        tail = &tail[1..];
    }
    tail.iter().all(|byte| is_tag_byte(*byte))
}

/// Coalesces adjacent committed bytes sharing one [`LexicalContext`] before flushing to
/// the sink, and forces a flush before any sideband boundary or context-loss event so the
/// sink observes the exact byte offset of the event.
struct FragmentBatch<'a, S> {
    sink: &'a mut S,
    window: &'a [u8],
    start: usize,
    end: usize,
    context: LexicalContext,
}

impl<'a, S: ClassifierSink> FragmentBatch<'a, S> {
    fn new(sink: &'a mut S, window: &'a [u8]) -> Self {
        Self { sink, window, start: 0, end: 0, context: LexicalContext::Code }
    }

    /// Append bytes `self.end..index` tagged with `context`, flushing the pending span
    /// only when the context changes.
    #[inline]
    fn commit(&mut self, index: usize, context: LexicalContext) {
        if !S::ENABLED || index <= self.end {
            return;
        }
        if self.end == self.start {
            self.context = context;
        } else if context != self.context {
            self.sink.fragment(self.context, &self.window[self.start..self.end]);
            self.start = self.end;
            self.context = context;
        }
        self.end = index;
    }

    /// Emit any pending coalesced bytes up to `self.end`.
    #[inline]
    fn flush(&mut self) {
        if S::ENABLED && self.end > self.start {
            self.sink.fragment(self.context, &self.window[self.start..self.end]);
            self.start = self.end;
        }
    }

    /// Flush pending bytes so the sink is aligned at the current byte offset before
    /// receiving a boundary or context-loss notification.
    #[inline]
    fn sink_at_boundary(&mut self) -> &mut S {
        self.flush();
        self.sink
    }
}

/// Cheap guard before probing Python's full f-string opener: rejects identifier bodies
/// like `for`, `return`, and plain raw strings `r"..."` on `rest[1]` without calling
/// `previous_byte` or `python::formatted_open`.
#[inline]
fn maybe_python_formatted_open(byte: u8, rest: &[u8], final_piece: bool) -> bool {
    match rest.get(1) {
        Some(&next) => match byte {
            b'f' | b'F' => matches!(next, b'\'' | b'"' | b'r' | b'R'),
            b'r' | b'R' => matches!(next, b'f' | b'F'),
            _ => false,
        },
        None => !final_piece && matches!(byte, b'f' | b'F' | b'r' | b'R'),
    }
}

/// Classify the bytes `window` holds of the current line, from its start, as far as
/// they can be decided.
///
/// This is the whole-line classifier's loop, with one addition at every site that
/// looks ahead: when the bytes it would read end at the window's edge and the line goes
/// on (`final_piece` false), it stops and the scan resumes there with more bytes. At the
/// line's end every site decides on what there is, so the decisions are the ones the
/// whole line gives.
///
/// `LEAN` and `PYTHON` specialize the scan for Lean and Python so other languages pay for
/// neither Lean's identifier tracking nor Python's f-string prefix checks.
fn scan_piece<const LEAN: bool, const PYTHON: bool, S: ClassifierSink>(
    machine: &mut CodeMachine<S>,
    window: &[u8],
    final_piece: bool,
) -> PieceScan {
    let CodeMachine {
        syntax,
        state,
        javascript,
        shell,
        python,
        line,
        sink,
        last_dropped,
        consumed,
        ..
    } = machine;
    let syntax = *syntax;
    // Only the dispatch in `CodeMachine::scan` and `CodeMachine::scan_borrowed_final`
    // keeps these equal; a caller that paired them wrongly would run one language's
    // file through another's lexer.
    debug_assert_eq!(LEAN, syntax.language == Language::Lean);
    debug_assert_eq!(PYTHON, syntax.language == Language::Python);
    // Asked once per piece rather than at every code byte, where both heredoc helpers
    // answered "no" for every other language: 5.2M calls, and 9% of the instructions of
    // a cold code analysis of this repository's own source.
    let heredocs = matches!(syntax.language, Language::Ruby | Language::Shell | Language::Php);
    let mut index = 0;
    let mut rest_ignored = false;
    let mut fragments = FragmentBatch::new(sink, window);
    let mut context = LexicalContext::Code;
    // Whether a site needing `need` bytes must wait for them.
    let short = |index: usize, need: usize| !final_piece && window.len() - index < need;

    'scan: while index < window.len() {
        fragments.commit(index, context);
        if S::ENABLED {
            context = LexicalContext::for_state(state, syntax.language, python.as_deref());
        }
        let rest = &window[index..];
        if let State::Delimited { close } = state {
            line.code = true;
            if rest.starts_with(close) {
                index += close.len();
                *state = State::Normal;
            } else if !final_piece && prefix_of(rest, close) {
                break;
            } else {
                index += 1;
            }
            continue;
        }
        // The ordinary arms bind only `Copy` fields; Python borrows its owning state on
        // the machine. No byte clones a state or its buffers.
        match *state {
            State::BlockComment { mut depth } => {
                line.comment = true;
                let block = syntax.block.expect("block state requires block syntax");
                if syntax.nested_blocks && rest.starts_with(block.open) {
                    #[cfg(test)]
                    if S::ENABLED && LEAN && depth == u16::MAX {
                        // The counting depth saturates, so a later close cannot
                        // establish where this comment actually ends.
                        fragments.sink_at_boundary().context_lost();
                    }
                    depth = depth.saturating_add(1);
                    *state = State::BlockComment { depth };
                    index += block.open.len();
                } else if rest.starts_with(block.close) {
                    depth = depth.saturating_sub(1);
                    *state = if depth == 0 { State::Normal } else { State::BlockComment { depth } };
                    index += block.close.len();
                } else if !final_piece
                    && (prefix_of(rest, block.close)
                        || (syntax.nested_blocks && prefix_of(rest, block.open)))
                {
                    break;
                } else {
                    index += 1;
                }
            }
            State::Quoted { quote, mut escaped, multiline, doubled } => {
                line.code = true;
                let byte = rest[0];
                if escaped {
                    escaped = false;
                } else if byte == b'\\' {
                    escaped = true;
                } else if byte == quote {
                    if doubled {
                        if short(index, 2) {
                            break;
                        }
                        if rest.get(1) == Some(&quote) {
                            index += 2;
                            continue;
                        }
                    }
                    if S::ENABLED && PYTHON {
                        fragments
                            .sink_at_boundary()
                            .python_boundary(python::Boundary::LiteralEnd, 1);
                    }
                    *state = State::Normal;
                    if syntax.language == Language::JavaScript {
                        javascript.regex_allowed = false;
                    }
                    index += 1;
                    continue;
                }
                *state = State::Quoted { quote, escaped, multiline, doubled };
                index += 1;
            }
            State::TripleQuoted { quote, width } => {
                line.code = true;
                if PYTHON && (line.python_triple_escape || rest[0] == b'\\') {
                    line.python_triple_escape = !line.python_triple_escape;
                    index += 1;
                    continue;
                }
                if rest.len() >= width && rest[..width].iter().all(|b| *b == quote) {
                    if S::ENABLED && PYTHON {
                        fragments
                            .sink_at_boundary()
                            .python_boundary(python::Boundary::LiteralEnd, width);
                    }
                    *state = State::Normal;
                    if syntax.language == Language::JavaScript {
                        javascript.regex_allowed = false;
                    }
                    index += width;
                } else if !final_piece && rest.len() < width && rest.iter().all(|b| *b == quote) {
                    break;
                } else {
                    index += 1;
                }
            }
            State::RustRaw { hashes } => {
                line.code = true;
                if rust_raw_close(rest, hashes) {
                    *state = State::Normal;
                    index += usize::from(hashes) + 1;
                } else if !final_piece
                    && rest.len() < usize::from(hashes) + 1
                    && rest.first() == Some(&b'"')
                    && rest[1..].iter().all(|b| *b == b'#')
                {
                    break;
                } else {
                    index += 1;
                }
            }
            State::Delimited { .. } => {
                unreachable!("delimited strings are handled before matching")
            }
            State::RubyPercent { open, close, mut depth } => {
                line.code = true;
                match rest[0] {
                    b'\\' => {
                        if short(index, 2) {
                            break;
                        }
                        index += usize::min(2, rest.len());
                    }
                    byte if byte == open && open != close => {
                        depth += 1;
                        *state = State::RubyPercent { open, close, depth };
                        index += 1;
                    }
                    byte if byte == close => {
                        depth -= 1;
                        *state = if depth == 0 {
                            State::Normal
                        } else {
                            State::RubyPercent { open, close, depth }
                        };
                        index += 1;
                    }
                    _ => index += 1,
                }
            }
            State::Regex { mut escaped, mut in_class } => {
                line.code = true;
                let byte = rest[0];
                if escaped {
                    escaped = false;
                } else if byte == b'\\' {
                    escaped = true;
                } else if byte == b'[' {
                    in_class = true;
                } else if byte == b']' {
                    in_class = false;
                } else if byte == b'/' && !in_class {
                    *state = State::Normal;
                    index += 1;
                    javascript.regex_allowed = false;
                    continue;
                }
                *state = State::Regex { escaped, in_class };
                index += 1;
            }
            State::Heredoc { .. } => unreachable!("heredoc lines are probed, not scanned"),
            State::RubyBlock => unreachable!("Ruby block lines are decided at their start"),
            State::Python => {
                let python = python.as_deref_mut().expect("active python f-string");
                let previous = previous_byte(window, index, *last_dropped, *consumed, line.bom);
                let step = python.step(rest, previous, final_piece);
                if step.consumed == 0 {
                    break;
                }
                context = step.context;
                if context == LexicalContext::Comment {
                    line.comment = true;
                    rest_ignored = true;
                } else if context != LexicalContext::Whitespace {
                    line.code = true;
                }
                if S::ENABLED {
                    if let Some(boundary) = step.boundary {
                        fragments.sink_at_boundary().python_boundary(boundary, step.consumed);
                    }
                    if step.lost_context {
                        fragments.sink_at_boundary().context_lost();
                    }
                }
                if python.is_complete() {
                    *state = State::Normal;
                }
                index += step.consumed;
                if rest_ignored {
                    break;
                }
            }
            State::Normal => {
                let byte = rest[0];
                if byte.is_ascii_whitespace() {
                    context = LexicalContext::Whitespace;
                    line.whitespace_boundary = true;
                    if LEAN {
                        line.identifier = false;
                    }
                    index += 1;
                    continue;
                }
                let utf8_width = match byte {
                    0xc2..=0xdf => Some(2),
                    0xe0..=0xef => Some(3),
                    0xf0..=0xf4 => Some(4),
                    _ => None,
                };
                if let Some(width) = utf8_width {
                    if short(index, width) {
                        break;
                    }
                    if let Some((character, width)) = leading_utf8_character(rest)
                        && super::content_basic_metrics::is_content_whitespace(character)
                    {
                        context = LexicalContext::Whitespace;
                        line.whitespace_boundary = true;
                        if LEAN {
                            line.identifier = false;
                        }
                        index += width;
                        continue;
                    }
                }
                // Only a candidate prefix needs a boundary check. Looking behind in the
                // retained window (or its last dropped byte) avoids tracking every Python
                // identifier and still handles prefixes split between pieces.
                if PYTHON && maybe_python_formatted_open(byte, rest, final_piece) {
                    let previous = previous_byte(window, index, *last_dropped, *consumed, line.bom);
                    match python::formatted_open(rest, previous, final_piece) {
                        python::Probe::Wait => break,
                        python::Probe::Open(open) => {
                            if S::ENABLED {
                                fragments
                                    .sink_at_boundary()
                                    .python_boundary(open.boundary(), open.consumed);
                            }
                            context = LexicalContext::String;
                            line.code = true;
                            index += open.consumed;
                            if let Some(fstring) = python.as_deref_mut() {
                                fstring.reset(open);
                            } else {
                                *python = Some(Box::new(python::FString::new(open)));
                            }
                            *state = State::Python;
                            continue;
                        }
                        python::Probe::Other => {}
                    }
                }
                if LEAN {
                    if utf8_width.is_some() {
                        // The window holds the whole character, or the line ends here.
                        line.code = true;
                        if rest.starts_with(LEAN_ESCAPE_OPEN) {
                            line.identifier = false;
                            context = LexicalContext::EscapedIdentifier;
                            *state = State::Delimited { close: LEAN_ESCAPE_CLOSE.to_vec() };
                            index += LEAN_ESCAPE_OPEN.len();
                            continue;
                        }
                        let (identifier, width) = leading_utf8_character(rest).map_or(
                            (false, 1),
                            |(character, width)| {
                                (lean_identifier_character(character, line.identifier), width)
                            },
                        );
                        line.identifier = identifier;
                        index += width;
                        continue;
                    }
                    if byte == b'\'' {
                        if !line.identifier {
                            if short(index, LEAN_CHARACTER_LITERAL_BYTES) {
                                break;
                            }
                            if let Some(width) = lean_character_literal(rest) {
                                context = LexicalContext::String;
                                line.code = true;
                                index += width;
                                continue;
                            }
                            // Lean opens no literal at a quote another quote follows, and
                            // its token table takes `''`, Mathlib's image notation, as one
                            // token, so the next token starts past both quotes. The wait
                            // above holds the second.
                            if rest.get(1) == Some(&b'\'') {
                                line.code = true;
                                index += 2;
                                continue;
                            }
                        }
                        // A prime continues the identifier before it. Any other quote that
                        // opens no literal ends a symbol, such as `⁻¹'`, and the next
                        // character starts a token of its own.
                        line.code = true;
                        index += 1;
                        continue;
                    }
                }
                if syntax.language == Language::Shell {
                    if shell.arithmetic_parens == 0 {
                        if rest.starts_with(b"$((") {
                            shell.arithmetic_parens = 2;
                            line.code = true;
                            line.whitespace_boundary = false;
                            index += 3;
                            continue;
                        }
                        if !final_piece && prefix_of(rest, b"$((") {
                            break;
                        }
                    }
                    if shell.arithmetic_parens == 0 && line.whitespace_boundary {
                        if rest.starts_with(b"((") {
                            shell.arithmetic_parens = 2;
                            line.code = true;
                            line.whitespace_boundary = false;
                            index += 2;
                            continue;
                        }
                        if !final_piece && prefix_of(rest, b"((") {
                            break;
                        }
                    }
                    if shell.arithmetic_parens > 0 {
                        match byte {
                            b'(' => {
                                shell.arithmetic_parens = shell.arithmetic_parens.saturating_add(1);
                            }
                            b')' => shell.arithmetic_parens -= 1,
                            _ => {}
                        }
                    }
                }
                if syntax.language == Language::JavaScript
                    && byte == b'/'
                    && javascript.regex_allowed
                {
                    if short(index, 2) {
                        break;
                    }
                    if !rest.starts_with(b"//") && !rest.starts_with(b"/*") {
                        line.code = true;
                        line.whitespace_boundary = false;
                        context = LexicalContext::Regex;
                        *state = State::Regex { escaped: false, in_class: false };
                        index += 1;
                        continue;
                    }
                }
                let marker_admitted = !syntax.shell_hash_boundary || line.whitespace_boundary;
                if syntax
                    .line_comments
                    .iter()
                    .any(|marker| rest.starts_with(marker) && marker_admitted)
                {
                    context = LexicalContext::Comment;
                    line.comment = true;
                    rest_ignored = true;
                    index = window.len();
                    break 'scan;
                }
                if !final_piece
                    && syntax
                        .line_comments
                        .iter()
                        .any(|marker| prefix_of(rest, marker) && marker_admitted)
                {
                    break;
                }
                if let Some(block) = syntax.block {
                    if rest.starts_with(block.open) {
                        // Lean's `/--` and `/-!` are one token, so the dash after the
                        // opener cannot begin a close: `/--/` opens a comment. A plain
                        // `/-` steps over the character after it too, as Lean's
                        // `whitespace` starts `finishCommentBlock` past it, so in `/-/-`
                        // the second `/` opens no nested comment. Of the characters a
                        // plain opener could step over, only a `/` changes a count, and
                        // stepping over a line end would lose a line.
                        if LEAN && short(index, block.open.len() + 1) {
                            break;
                        }
                        let skipped =
                            LEAN && matches!(rest.get(block.open.len()), Some(b'-' | b'!' | b'/'));
                        line.comment = true;
                        line.whitespace_boundary = false;
                        if LEAN {
                            line.identifier = false;
                        }
                        context = LexicalContext::Comment;
                        *state = State::BlockComment { depth: 1 };
                        index += block.open.len() + usize::from(skipped);
                        continue;
                    }
                    if !final_piece && prefix_of(rest, block.open) {
                        break;
                    }
                }
                // Lean reads `r"` as a raw string only where a token starts; in `ctor"`
                // the identifier takes the `r` and an ordinary string follows.
                if syntax.rust_raw_strings && (!LEAN || !line.identifier) {
                    if let Some((hashes, consumed)) = rust_raw_open(rest) {
                        line.code = true;
                        line.whitespace_boundary = false;
                        context = LexicalContext::String;
                        *state = State::RustRaw { hashes };
                        index += consumed;
                        continue;
                    }
                    if !final_piece && byte == b'r' && rest[1..].iter().all(|b| *b == b'#') {
                        break;
                    }
                }
                if syntax.language == Language::Cpp {
                    if let Some((close, consumed)) = cpp_raw_open(rest) {
                        line.code = true;
                        context = LexicalContext::String;
                        *state = State::Delimited { close };
                        index += consumed;
                        continue;
                    }
                    if !final_piece && cpp_raw_could_continue(rest) {
                        break;
                    }
                }
                if syntax.language == Language::Sql {
                    if let Some((close, consumed)) = sql_dollar_open(rest) {
                        line.code = true;
                        context = LexicalContext::String;
                        *state = State::Delimited { close };
                        index += consumed;
                        continue;
                    }
                    if !final_piece && sql_dollar_could_continue(rest) {
                        break;
                    }
                }
                if syntax.language == Language::Ruby {
                    if let Some((open, close, consumed)) = ruby_percent_open(rest) {
                        line.code = true;
                        context = LexicalContext::String;
                        *state = State::RubyPercent { open, close, depth: 1 };
                        index += consumed;
                        continue;
                    }
                    if !final_piece && byte == b'%' && rest.len() < 3 {
                        break;
                    }
                }
                if heredocs && (syntax.language != Language::Shell || shell.arithmetic_parens == 0)
                {
                    // Before the opener is read: a tag the window's edge cuts would read
                    // as a shorter tag.
                    if !final_piece && heredoc_could_continue(syntax.language, rest) {
                        break;
                    }
                    if let Some((terminator, indent, php)) = heredoc_open(syntax.language, rest) {
                        line.code = true;
                        context = LexicalContext::HeredocHeader;
                        *state = State::Heredoc { terminator, indent, php };
                        rest_ignored = true;
                        index = window.len();
                        break 'scan;
                    }
                }
                if syntax.language == Language::CSharp {
                    if rest.starts_with(b"@\"") {
                        line.code = true;
                        context = LexicalContext::String;
                        *state = State::Quoted {
                            quote: b'"',
                            escaped: false,
                            multiline: true,
                            doubled: true,
                        };
                        index += 2;
                        continue;
                    }
                    if !final_piece && rest == b"@" {
                        break;
                    }
                }
                if matches!(syntax.language, Language::CSharp | Language::Java) && byte == b'"' {
                    if short(index, 3) {
                        break;
                    }
                    if rest.starts_with(b"\"\"\"") {
                        let run = rest.iter().take_while(|b| **b == b'"').count();
                        if syntax.language == Language::CSharp && !final_piece && run == rest.len()
                        {
                            break;
                        }
                        line.code = true;
                        let width = if syntax.language == Language::CSharp { run } else { 3 };
                        context = LexicalContext::String;
                        *state = State::TripleQuoted { quote: b'"', width };
                        index += width;
                        continue;
                    }
                }
                if syntax.triple_quotes && matches!(byte, b'\'' | b'"') {
                    if short(index, 3) {
                        break;
                    }
                    if rest.starts_with(&[byte, byte, byte]) {
                        if S::ENABLED && PYTHON {
                            fragments
                                .sink_at_boundary()
                                .python_boundary(python::Boundary::QuoteStart, 3);
                        }
                        line.code = true;
                        line.whitespace_boundary = false;
                        context = LexicalContext::String;
                        *state = State::TripleQuoted { quote: byte, width: 3 };
                        index += 3;
                        continue;
                    }
                }
                if matches!(byte, b'\'' | b'"') || (syntax.backtick_strings && byte == b'`') {
                    if syntax.language == Language::Rust && byte == b'\'' {
                        if short(index, 3) {
                            break;
                        }
                        if rust_lifetime(rest) {
                            line.code = true;
                            index += 1;
                            continue;
                        }
                    }
                    line.code = true;
                    line.whitespace_boundary = false;
                    if LEAN {
                        line.identifier = false;
                    }
                    // A C string's `multiline` is whether the line ends with a backslash,
                    // which the line's end supplies (`c_string_opened`).
                    let c_string = syntax.language == Language::C && byte == b'"';
                    line.c_string_opened |= c_string;
                    let multiline = byte == b'`'
                        || (byte == b'"' && (LEAN || syntax.language == Language::Rust))
                        || matches!(
                            syntax.language,
                            Language::Ruby | Language::Shell | Language::Sql
                        );
                    context = LexicalContext::String;
                    if S::ENABLED && PYTHON {
                        fragments
                            .sink_at_boundary()
                            .python_boundary(python::Boundary::QuoteStart, 1);
                    }
                    *state = State::Quoted {
                        quote: byte,
                        escaped: false,
                        multiline,
                        doubled: syntax.language == Language::Sql,
                    };
                    index += 1;
                    continue;
                }
                if syntax.language == Language::JavaScript {
                    if byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$') {
                        let run = rest
                            .iter()
                            .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'$'))
                            .count();
                        if !final_piece && run == rest.len() {
                            break;
                        }
                        let word = &rest[..run];
                        javascript.pending_control_paren = !javascript.after_dot
                            && matches!(word, b"if" | b"while" | b"for" | b"with");
                        javascript.after_dot = false;
                        javascript.regex_allowed = matches!(
                            word,
                            b"return"
                                | b"else"
                                | b"do"
                                | b"throw"
                                | b"case"
                                | b"delete"
                                | b"typeof"
                                | b"void"
                                | b"yield"
                                | b"await"
                                | b"instanceof"
                                | b"in"
                                | b"of"
                        );
                        line.code = true;
                        index += run;
                        continue;
                    }
                    if byte == b'(' {
                        javascript.paren_control.push(javascript.pending_control_paren);
                        javascript.pending_control_paren = false;
                        javascript.after_dot = false;
                        javascript.regex_allowed = true;
                        line.code = true;
                        index += 1;
                        continue;
                    }
                    if byte == b')' {
                        javascript.regex_allowed = javascript.paren_control.pop().unwrap_or(false);
                        javascript.pending_control_paren = false;
                        javascript.after_dot = false;
                        line.code = true;
                        index += 1;
                        continue;
                    }
                    javascript.pending_control_paren = false;
                    javascript.after_dot = byte == b'.';
                    javascript.regex_allowed = matches!(
                        byte,
                        b'=' | b'('
                            | b'['
                            | b'{'
                            | b':'
                            | b','
                            | b';'
                            | b'!'
                            | b'?'
                            | b'&'
                            | b'|'
                            | b'+'
                            | b'-'
                            | b'*'
                            | b'%'
                            | b'^'
                            | b'~'
                            | b'<'
                            | b'>'
                            | b'/'
                    );
                }
                if LEAN {
                    if byte == b'.' && line.identifier {
                        // A name continues through a `.` that a letter or `_` follows
                        // (Lean's `isIdCont`), so in `x.r"` the `r` is the name's and
                        // opens no raw string. Any other character after the `.` ends
                        // the name, as in `x.'a'`; one that is not ASCII and continues
                        // it, such as `α`, begins a name of its own anyway.
                        if short(index, 2) {
                            break;
                        }
                        line.identifier = rest
                            .get(1)
                            .is_some_and(|next| next.is_ascii_alphabetic() || *next == b'_');
                    } else {
                        line.identifier = lean_identifier_byte(byte, line.identifier);
                    }
                }
                line.code = true;
                line.whitespace_boundary = syntax.language == Language::Shell
                    && matches!(byte, b';' | b'&' | b'|' | b'(' | b')' | b'<' | b'>');
                index += 1;
            }
        }
    }

    fragments.commit(index, context);
    fragments.flush();
    PieceScan { consumed: index, rest_ignored }
}

/// The prefix boundary survives compaction, except for the skipped leading BOM.
fn previous_byte(
    window: &[u8],
    index: usize,
    last_dropped: Option<u8>,
    consumed: usize,
    bom: bool,
) -> Option<u8> {
    if bom && consumed + index == UTF8_BOM.len() {
        None
    } else if index > 0 {
        Some(window[index - 1])
    } else {
        last_dropped
    }
}

/// Lean's identifier escape, `«`, and its close, `»`: the text between is a name.
const LEAN_ESCAPE_OPEN: &[u8] = "«".as_bytes();
const LEAN_ESCAPE_CLOSE: &[u8] = "»".as_bytes();

/// The longest Lean character literal, `'α'`, and so the bytes that decide one.
const LEAN_CHARACTER_LITERAL_BYTES: usize = 8;

/// The width of the Lean character literal `input` starts with, if it starts one.
///
/// Lean reads `'` as a literal where a token starts and the next character is not a
/// second `'`, and then requires one character or escape and the closing `'`. A quote
/// with nothing of that shape after it is part of a symbol, such as `⁻¹'`, whose token
/// table this scan does not have.
fn lean_character_literal(input: &[u8]) -> Option<usize> {
    let body = input.strip_prefix(b"'")?;
    let width = match *body.first()? {
        b'\'' => return None,
        b'\\' => {
            let (width, hex_digits) = match *body.get(1)? {
                b'\\' | b'"' | b'\'' | b'r' | b'n' | b't' => (2, 0),
                b'x' => (4, 2),
                b'u' => (6, 4),
                _ => return None,
            };
            if !body.get(2..2 + hex_digits)?.iter().all(u8::is_ascii_hexdigit) {
                return None;
            }
            width
        }
        _ => leading_utf8_character(body)?.1,
    };
    (body.get(width) == Some(&b'\'')).then_some(width + 2)
}

/// Whether an ASCII byte continues a Lean identifier, or begins one when `continues` is
/// false: a letter or `_` begins one, and digits, `'`, `!`, and `?` only continue it.
fn lean_identifier_byte(byte: u8, continues: bool) -> bool {
    byte.is_ascii_alphabetic()
        || byte == b'_'
        || (continues && (byte.is_ascii_digit() || matches!(byte, b'\'' | b'!' | b'?')))
}

/// [`lean_identifier_byte`] for a character outside ASCII, by Lean's `isLetterLike`,
/// which begins or continues an identifier, and `isSubScriptAlnum`, which continues one.
fn lean_identifier_character(character: char, continues: bool) -> bool {
    let code = u32::from(character);
    if code < 0x80 {
        return u8::try_from(code).is_ok_and(|byte| lean_identifier_byte(byte, continues));
    }
    let letter_like = matches!(
        code,
        // Greek, less λ, Π, and Σ; Coptic; polytonic Greek
        0x391..=0x39f | 0x3a1..=0x3a2 | 0x3a4..=0x3a9 | 0x3b1..=0x3ba | 0x3bc..=0x3fb
            | 0x1f00..=0x1ffe
            // Letterlike symbols; mathematical script, double-struck, and fraktur
            | 0x2100..=0x214f
            | 0x1d49c..=0x1d59f
            // Latin-1 letters, less × and ÷; Latin Extended-A
            | 0xc0..=0xd6
            | 0xd8..=0xf6
            | 0xf8..=0x17f
    );
    let subscript = matches!(code, 0x2080..=0x2089 | 0x2090..=0x209c | 0x1d62..=0x1d6a | 0x2c7c);
    letter_like || (continues && subscript)
}

fn leading_utf8_character(input: &[u8]) -> Option<(char, usize)> {
    let width = match *input.first()? {
        0x00..=0x7f => 1,
        0xc2..=0xdf => 2,
        0xe0..=0xef => 3,
        0xf0..=0xf4 => 4,
        _ => return None,
    };
    let character = std::str::from_utf8(input.get(..width)?).ok()?.chars().next()?;
    Some((character, width))
}

fn rust_raw_open(input: &[u8]) -> Option<(u8, usize)> {
    if input.first() != Some(&b'r') {
        return None;
    }
    let hashes = input[1..].iter().take_while(|byte| **byte == b'#').count();
    if hashes > usize::from(u8::MAX) || input.get(hashes + 1) != Some(&b'"') {
        return None;
    }
    Some((u8::try_from(hashes).expect("bounded above"), hashes + 2))
}

fn rust_raw_close(input: &[u8], hashes: u8) -> bool {
    input.first() == Some(&b'"')
        && (hashes == 0
            || input
                .get(1..=usize::from(hashes))
                .is_some_and(|tail| tail.iter().all(|byte| *byte == b'#')))
}

fn rust_lifetime(input: &[u8]) -> bool {
    let Some(first) = input.get(1) else { return false };
    if !first.is_ascii_alphabetic() && *first != b'_' {
        return false;
    }
    let name_len =
        input[1..].iter().take_while(|byte| byte.is_ascii_alphanumeric() || **byte == b'_').count();
    !(name_len == 1 && input.get(2) == Some(&b'\''))
}

fn cpp_raw_open(input: &[u8]) -> Option<(Vec<u8>, usize)> {
    if !input.starts_with(b"R\"") {
        return None;
    }
    let end = input[2..].iter().position(|byte| *byte == b'(')? + 2;
    let delimiter = &input[2..end];
    if delimiter.len() > 16
        || delimiter.iter().any(|b| b.is_ascii_whitespace() || matches!(b, b'\\' | b'(' | b')'))
    {
        return None;
    }
    let mut close = Vec::with_capacity(delimiter.len() + 2);
    close.push(b')');
    close.extend_from_slice(delimiter);
    close.push(b'"');
    Some((close, end + 1))
}

fn sql_dollar_open(input: &[u8]) -> Option<(Vec<u8>, usize)> {
    if input.first() != Some(&b'$') {
        return None;
    }
    let end = input[1..].iter().position(|byte| *byte == b'$')? + 1;
    let tag = &input[1..end];
    if !tag.is_empty()
        && (!tag[0].is_ascii_alphabetic() && tag[0] != b'_'
            || tag.iter().any(|b| !b.is_ascii_alphanumeric() && *b != b'_'))
    {
        return None;
    }
    Some((input[..=end].to_vec(), end + 1))
}

fn ruby_percent_open(input: &[u8]) -> Option<(u8, u8, usize)> {
    if input.first() != Some(&b'%') {
        return None;
    }
    let delimiter_index = match input.get(1) {
        Some(b'q' | b'Q' | b'w' | b'W' | b'i' | b'I' | b'r' | b'x' | b's') => 2,
        Some(b'{' | b'[' | b'(' | b'<') => 1,
        _ => return None,
    };
    let open = *input.get(delimiter_index)?;
    let close = match open {
        b'{' => b'}',
        b'[' => b']',
        b'(' => b')',
        b'<' => b'>',
        b'/' | b'!' | b'|' => open,
        _ => return None,
    };
    Some((open, close, delimiter_index + 1))
}

fn heredoc_open(language: Language, input: &[u8]) -> Option<(Vec<u8>, bool, bool)> {
    let php = language == Language::Php;
    if !matches!(language, Language::Ruby | Language::Shell | Language::Php) {
        return None;
    }
    let mut tail = if php { input.strip_prefix(b"<<<")? } else { input.strip_prefix(b"<<")? };
    let indent = if !php && matches!(tail.first(), Some(b'-' | b'~')) {
        tail = &tail[1..];
        true
    } else {
        false
    };
    let quote = if matches!(tail.first(), Some(b'\'' | b'"')) {
        let quote = tail[0];
        tail = &tail[1..];
        Some(quote)
    } else {
        None
    };
    let width = tail.iter().take_while(|b| b.is_ascii_alphanumeric() || **b == b'_').count();
    if width == 0 || !tail[0].is_ascii_alphabetic() && tail[0] != b'_' {
        return None;
    }
    if let Some(quote) = quote
        && tail.get(width) != Some(&quote)
    {
        return None;
    }
    Some((tail[..width].to_vec(), indent, php))
}

#[cfg(test)]
mod tests {
    mod javascript_dialect;
    mod python_boundaries;

    use super::*;

    /// The whole-line classifier the streaming one replaced, verbatim, as the oracle
    /// every streaming answer is held to.
    ///
    /// Lean arrived after the streaming scan, so its sites are written here first, in
    /// the same whole-line form, and are marked `Lean`; the piece scan must match them.
    #[allow(dead_code, clippy::pedantic)]
    mod reference {
        use super::super::{
            JavaScriptContext, LEAN_ESCAPE_CLOSE, LEAN_ESCAPE_OPEN, Language, MetricValues,
            ShellContext, State, Syntax, cpp_raw_open, heredoc_open, leading_utf8_character,
            lean_character_literal, lean_identifier_byte, lean_identifier_character,
            ruby_percent_open, rust_lifetime, rust_raw_close, rust_raw_open, sql_dollar_open,
        };

        /// Streaming `code-sloc-v1` counter for a supported language (analyzer version 4).
        ///
        /// The counter retains the current logical line, its allocated capacity, and parser
        /// state. A one-line minified or generated source can therefore require file-sized
        /// memory per active worker. Mixed
        /// code/comment lines are code, blank lines inside block comments are comments, and
        /// multiline string lines are code. Line endings follow the same LF, CRLF, lone-CR,
        /// and unterminated-final-line contract as the basic analyzer.
        #[derive(Debug)]
        pub(super) struct WholeLineAccumulator {
            syntax: Syntax,
            state: State,
            line: Vec<u8>,
            previous_cr: bool,
            javascript: JavaScriptContext,
            shell: ShellContext,
            metrics: MetricValues,
        }

        impl WholeLineAccumulator {
            /// Create a counter for one stable file-type ID, or return `None` when
            /// `code-sloc-v1` does not claim that language.
            pub(super) fn for_type(file_type: &str) -> Option<Self> {
                let syntax = Syntax::for_type(file_type)?;
                Some(Self {
                    syntax,
                    state: State::Normal,
                    line: Vec::new(),
                    previous_cr: false,
                    javascript: JavaScriptContext::default(),
                    shell: ShellContext::default(),
                    metrics: MetricValues::default(),
                })
            }

            /// Consume an arbitrary byte chunk.
            pub(super) fn push(&mut self, chunk: &[u8]) {
                for &byte in chunk {
                    if self.previous_cr {
                        self.previous_cr = false;
                        if byte == b'\n' {
                            continue;
                        }
                    }
                    match byte {
                        b'\r' => {
                            self.finish_line();
                            self.previous_cr = true;
                        }
                        b'\n' => self.finish_line(),
                        _ => self.line.push(byte),
                    }
                }
            }

            /// Finish an unterminated final line and return its additive metrics.
            pub(super) fn finish(mut self) -> MetricValues {
                if !self.line.is_empty() && self.line.as_slice() != [0xef, 0xbb, 0xbf] {
                    self.finish_line();
                }
                self.metrics
            }

            fn finish_line(&mut self) {
                let class = classify_line(
                    self.syntax,
                    &mut self.state,
                    &mut self.javascript,
                    &mut self.shell,
                    &self.line,
                );
                self.metrics.physical_lines = self.metrics.physical_lines.saturating_add(1);
                match class {
                    LineClass::Code => {
                        self.metrics.code_lines = self.metrics.code_lines.saturating_add(1);
                    }
                    LineClass::Comment => {
                        self.metrics.comment_lines = self.metrics.comment_lines.saturating_add(1);
                    }
                    LineClass::Blank => {
                        self.metrics.code_blank_lines =
                            self.metrics.code_blank_lines.saturating_add(1);
                    }
                }
                self.line.clear();
            }
        }

        #[derive(Clone, Copy, Debug)]
        enum LineClass {
            Code,
            Comment,
            Blank,
        }

        fn classify_line(
            syntax: Syntax,
            state: &mut State,
            javascript: &mut JavaScriptContext,
            shell: &mut ShellContext,
            line: &[u8],
        ) -> LineClass {
            let mut index = usize::from(line.starts_with(&[0xef, 0xbb, 0xbf]));
            index = index.saturating_mul(3);
            let mut whitespace_boundary = matches!(state, State::Normal);
            let mut code = matches!(
                state,
                State::Quoted { .. }
                    | State::TripleQuoted { .. }
                    | State::RustRaw { .. }
                    | State::Delimited { .. }
                    | State::Heredoc { .. }
                    | State::RubyPercent { .. }
                    | State::Regex { .. }
            );
            let mut comment = matches!(state, State::BlockComment { .. });
            // Lean: the last character scanned in normal state was an identifier's.
            let mut identifier = false;

            if let State::Heredoc { terminator, indent, php } = state {
                let candidate = if *indent {
                    let indentation = line
                        .iter()
                        .take_while(|byte| {
                            if syntax.language == Language::Shell {
                                **byte == b'\t'
                            } else {
                                byte.is_ascii_whitespace()
                            }
                        })
                        .count();
                    &line[indentation..]
                } else {
                    line
                };
                if candidate == terminator
                    || (*php && candidate.strip_suffix(b";") == Some(terminator.as_slice()))
                {
                    *state = State::Normal;
                }
                return LineClass::Code;
            }

            if matches!(state, State::RubyBlock) {
                if line.starts_with(b"=end") {
                    *state = State::Normal;
                }
                return LineClass::Comment;
            }
            if syntax.ruby_blocks && matches!(state, State::Normal) && line.starts_with(b"=begin") {
                *state = State::RubyBlock;
                return LineClass::Comment;
            }

            while index < line.len() {
                if let State::Delimited { close } = state {
                    code = true;
                    if line[index..].starts_with(close) {
                        index += close.len();
                        *state = State::Normal;
                    } else {
                        index += 1;
                    }
                    continue;
                }
                match state.clone() {
                    State::BlockComment { mut depth } => {
                        comment = true;
                        let block = syntax.block.expect("block state requires block syntax");
                        if syntax.nested_blocks && line[index..].starts_with(block.open) {
                            depth = depth.saturating_add(1);
                            *state = State::BlockComment { depth };
                            index += block.open.len();
                        } else if line[index..].starts_with(block.close) {
                            depth = depth.saturating_sub(1);
                            *state = if depth == 0 {
                                State::Normal
                            } else {
                                State::BlockComment { depth }
                            };
                            index += block.close.len();
                        } else {
                            index += 1;
                        }
                    }
                    State::Quoted { quote, mut escaped, multiline, doubled } => {
                        code = true;
                        let byte = line[index];
                        if escaped {
                            escaped = false;
                        } else if byte == b'\\' {
                            escaped = true;
                        } else if byte == quote {
                            if doubled && line.get(index + 1) == Some(&quote) {
                                index += 2;
                                continue;
                            }
                            *state = State::Normal;
                            if syntax.language == Language::JavaScript {
                                javascript.regex_allowed = false;
                            }
                            index += 1;
                            continue;
                        }
                        *state = State::Quoted { quote, escaped, multiline, doubled };
                        index += 1;
                    }
                    State::TripleQuoted { quote, width } => {
                        code = true;
                        if line[index..].iter().take(width).all(|b| *b == quote)
                            && line.len() - index >= width
                        {
                            *state = State::Normal;
                            if syntax.language == Language::JavaScript {
                                javascript.regex_allowed = false;
                            }
                            index += width;
                        } else {
                            index += 1;
                        }
                    }
                    State::RustRaw { hashes } => {
                        code = true;
                        if rust_raw_close(&line[index..], hashes) {
                            *state = State::Normal;
                            index += usize::from(hashes) + 1;
                        } else {
                            index += 1;
                        }
                    }
                    State::Delimited { .. } => {
                        unreachable!("delimited strings are handled before matching")
                    }
                    State::RubyPercent { open, close, mut depth } => {
                        code = true;
                        match line[index] {
                            b'\\' => index += usize::min(2, line.len() - index),
                            byte if byte == open && open != close => {
                                depth += 1;
                                *state = State::RubyPercent { open, close, depth };
                                index += 1;
                            }
                            byte if byte == close => {
                                depth -= 1;
                                *state = if depth == 0 {
                                    State::Normal
                                } else {
                                    State::RubyPercent { open, close, depth }
                                };
                                index += 1;
                            }
                            _ => index += 1,
                        }
                    }
                    State::Regex { mut escaped, mut in_class } => {
                        code = true;
                        let byte = line[index];
                        if escaped {
                            escaped = false;
                        } else if byte == b'\\' {
                            escaped = true;
                        } else if byte == b'[' {
                            in_class = true;
                        } else if byte == b']' {
                            in_class = false;
                        } else if byte == b'/' && !in_class {
                            *state = State::Normal;
                            index += 1;
                            javascript.regex_allowed = false;
                            continue;
                        }
                        *state = State::Regex { escaped, in_class };
                        index += 1;
                    }
                    State::Heredoc { .. } => unreachable!("heredocs return before byte scanning"),
                    State::RubyBlock => unreachable!("Ruby blocks return before byte scanning"),
                    State::Python => unreachable!("the frozen oracle has no f-string modes"),
                    State::Normal => {
                        let byte = line[index];
                        if byte.is_ascii_whitespace() {
                            whitespace_boundary = true;
                            identifier = false;
                            index += 1;
                            continue;
                        }
                        if let Some((character, width)) = leading_utf8_character(&line[index..])
                            && crate::content::content_basic_metrics::is_content_whitespace(
                                character,
                            )
                        {
                            whitespace_boundary = true;
                            identifier = false;
                            index += width;
                            continue;
                        }
                        // Lean: a character outside ASCII is a name escape or one
                        // character of code; a quote is a literal, a prime, or a symbol.
                        if syntax.language == Language::Lean && byte >= 0x80 {
                            code = true;
                            if line[index..].starts_with(LEAN_ESCAPE_OPEN) {
                                identifier = false;
                                *state = State::Delimited { close: LEAN_ESCAPE_CLOSE.to_vec() };
                                index += LEAN_ESCAPE_OPEN.len();
                                continue;
                            }
                            match leading_utf8_character(&line[index..]) {
                                Some((character, width)) => {
                                    identifier = lean_identifier_character(character, identifier);
                                    index += width;
                                }
                                None => {
                                    identifier = false;
                                    index += 1;
                                }
                            }
                            continue;
                        }
                        if syntax.language == Language::Lean && byte == b'\'' {
                            code = true;
                            if !identifier
                                && let Some(width) = lean_character_literal(&line[index..])
                            {
                                index += width;
                            } else if !identifier && line.get(index + 1) == Some(&b'\'') {
                                // `''` is one token.
                                index += 2;
                            } else {
                                index += 1;
                            }
                            continue;
                        }
                        if syntax.language == Language::Shell {
                            if shell.arithmetic_parens == 0 && line[index..].starts_with(b"$((") {
                                shell.arithmetic_parens = 2;
                                code = true;
                                whitespace_boundary = false;
                                index += 3;
                                continue;
                            }
                            if shell.arithmetic_parens == 0
                                && whitespace_boundary
                                && line[index..].starts_with(b"((")
                            {
                                shell.arithmetic_parens = 2;
                                code = true;
                                whitespace_boundary = false;
                                index += 2;
                                continue;
                            }
                            if shell.arithmetic_parens > 0 {
                                match byte {
                                    b'(' => {
                                        shell.arithmetic_parens =
                                            shell.arithmetic_parens.saturating_add(1);
                                    }
                                    b')' => shell.arithmetic_parens -= 1,
                                    _ => {}
                                }
                            }
                        }
                        if syntax.language == Language::JavaScript
                            && byte == b'/'
                            && javascript.regex_allowed
                            && !line[index..].starts_with(b"//")
                            && !line[index..].starts_with(b"/*")
                        {
                            code = true;
                            whitespace_boundary = false;
                            *state = State::Regex { escaped: false, in_class: false };
                            index += 1;
                            continue;
                        }
                        if syntax.line_comments.iter().any(|marker| {
                            line[index..].starts_with(marker)
                                && (!syntax.shell_hash_boundary || whitespace_boundary)
                        }) {
                            comment = true;
                            break;
                        }
                        if let Some(block) = syntax.block
                            && line[index..].starts_with(block.open)
                        {
                            comment = true;
                            whitespace_boundary = false;
                            identifier = false;
                            *state = State::BlockComment { depth: 1 };
                            index += block.open.len();
                            // Lean: `/--` and `/-!` are one token, and a plain `/-`
                            // steps over the character after it.
                            if syntax.language == Language::Lean
                                && matches!(line.get(index), Some(b'-' | b'!' | b'/'))
                            {
                                index += 1;
                            }
                            continue;
                        }
                        // Lean: an identifier takes an `r`, so no raw string opens there.
                        if syntax.rust_raw_strings
                            && (syntax.language != Language::Lean || !identifier)
                            && let Some((hashes, consumed)) = rust_raw_open(&line[index..])
                        {
                            code = true;
                            whitespace_boundary = false;
                            identifier = false;
                            *state = State::RustRaw { hashes };
                            index += consumed;
                            continue;
                        }
                        if syntax.language == Language::Cpp
                            && let Some((close, consumed)) = cpp_raw_open(&line[index..])
                        {
                            code = true;
                            *state = State::Delimited { close };
                            index += consumed;
                            continue;
                        }
                        if syntax.language == Language::Sql
                            && let Some((close, consumed)) = sql_dollar_open(&line[index..])
                        {
                            code = true;
                            *state = State::Delimited { close };
                            index += consumed;
                            continue;
                        }
                        if syntax.language == Language::Ruby
                            && let Some((open, close, consumed)) = ruby_percent_open(&line[index..])
                        {
                            code = true;
                            *state = State::RubyPercent { open, close, depth: 1 };
                            index += consumed;
                            continue;
                        }
                        if let Some((terminator, indent, php)) =
                            (syntax.language != Language::Shell || shell.arithmetic_parens == 0)
                                .then(|| heredoc_open(syntax.language, &line[index..]))
                                .flatten()
                        {
                            code = true;
                            *state = State::Heredoc { terminator, indent, php };
                            break;
                        }
                        if syntax.language == Language::CSharp && line[index..].starts_with(b"@\"")
                        {
                            code = true;
                            *state = State::Quoted {
                                quote: b'"',
                                escaped: false,
                                multiline: true,
                                doubled: true,
                            };
                            index += 2;
                            continue;
                        }
                        if matches!(syntax.language, Language::CSharp | Language::Java)
                            && line[index..].starts_with(b"\"\"\"")
                        {
                            code = true;
                            let width = if syntax.language == Language::CSharp {
                                line[index..].iter().take_while(|b| **b == b'"').count()
                            } else {
                                3
                            };
                            *state = State::TripleQuoted { quote: b'"', width };
                            index += width;
                            continue;
                        }
                        if syntax.triple_quotes
                            && matches!(byte, b'\'' | b'"')
                            && line[index..].starts_with(&[byte, byte, byte])
                        {
                            code = true;
                            whitespace_boundary = false;
                            *state = State::TripleQuoted { quote: byte, width: 3 };
                            index += 3;
                            continue;
                        }
                        if matches!(byte, b'\'' | b'"') || (syntax.backtick_strings && byte == b'`')
                        {
                            if syntax.language == Language::Rust
                                && byte == b'\''
                                && rust_lifetime(&line[index..])
                            {
                                code = true;
                                index += 1;
                                continue;
                            }
                            code = true;
                            whitespace_boundary = false;
                            identifier = false;
                            let multiline = byte == b'`'
                                || (byte == b'"'
                                    && matches!(syntax.language, Language::Rust | Language::Lean))
                                || matches!(
                                    syntax.language,
                                    Language::Ruby | Language::Shell | Language::Sql
                                )
                                || (syntax.language == Language::C
                                    && byte == b'"'
                                    && line.ends_with(b"\\"));
                            *state = State::Quoted {
                                quote: byte,
                                escaped: false,
                                multiline,
                                doubled: syntax.language == Language::Sql,
                            };
                            index += 1;
                            continue;
                        }
                        if syntax.language == Language::JavaScript {
                            if byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$') {
                                let end = line[index..]
                                    .iter()
                                    .take_while(|b| {
                                        b.is_ascii_alphanumeric() || matches!(b, b'_' | b'$')
                                    })
                                    .count()
                                    + index;
                                let word = &line[index..end];
                                javascript.pending_control_paren = !javascript.after_dot
                                    && matches!(word, b"if" | b"while" | b"for" | b"with");
                                javascript.after_dot = false;
                                javascript.regex_allowed = matches!(
                                    word,
                                    b"return"
                                        | b"else"
                                        | b"do"
                                        | b"throw"
                                        | b"case"
                                        | b"delete"
                                        | b"typeof"
                                        | b"void"
                                        | b"yield"
                                        | b"await"
                                        | b"instanceof"
                                        | b"in"
                                        | b"of"
                                );
                                code = true;
                                index = end;
                                continue;
                            }
                            if byte == b'(' {
                                javascript.paren_control.push(javascript.pending_control_paren);
                                javascript.pending_control_paren = false;
                                javascript.after_dot = false;
                                javascript.regex_allowed = true;
                                code = true;
                                index += 1;
                                continue;
                            }
                            if byte == b')' {
                                javascript.regex_allowed =
                                    javascript.paren_control.pop().unwrap_or(false);
                                javascript.pending_control_paren = false;
                                javascript.after_dot = false;
                                code = true;
                                index += 1;
                                continue;
                            }
                            javascript.pending_control_paren = false;
                            javascript.after_dot = byte == b'.';
                            javascript.regex_allowed = matches!(
                                byte,
                                b'=' | b'('
                                    | b'['
                                    | b'{'
                                    | b':'
                                    | b','
                                    | b';'
                                    | b'!'
                                    | b'?'
                                    | b'&'
                                    | b'|'
                                    | b'+'
                                    | b'-'
                                    | b'*'
                                    | b'%'
                                    | b'^'
                                    | b'~'
                                    | b'<'
                                    | b'>'
                                    | b'/'
                            );
                        }
                        code = true;
                        whitespace_boundary = syntax.language == Language::Shell
                            && matches!(byte, b';' | b'&' | b'|' | b'(' | b')' | b'<' | b'>');
                        // Lean: a name continues through a `.` a letter or `_` follows.
                        identifier = if byte == b'.' && identifier {
                            line.get(index + 1)
                                .is_some_and(|next| next.is_ascii_alphabetic() || *next == b'_')
                        } else {
                            lean_identifier_byte(byte, identifier)
                        };
                        index += 1;
                    }
                }
            }

            match state {
                State::Quoted { multiline: false, escaped: true, .. }
                    if matches!(syntax.language, Language::C | Language::Cpp) =>
                {
                    *state = State::Quoted {
                        quote: b'"',
                        escaped: false,
                        multiline: false,
                        doubled: false,
                    };
                }
                State::Quoted { multiline: false, .. } | State::Regex { .. } => {
                    *state = State::Normal
                }
                State::Quoted { multiline: true, escaped, .. } => *escaped = false,
                _ => {}
            }
            if code {
                LineClass::Code
            } else if comment {
                LineClass::Comment
            } else {
                LineClass::Blank
            }
        }
    }

    fn whole(language: &str, chunks: &[&[u8]]) -> MetricValues {
        let mut counter =
            reference::WholeLineAccumulator::for_type(language).expect("supported language");
        for chunk in chunks {
            counter.push(chunk);
        }
        counter.finish()
    }

    /// The streaming scan's metrics after each line it finished, and its peak window.
    fn streaming_by_line(
        language: &str,
        window: usize,
        chunks: &[&[u8]],
    ) -> (Vec<MetricValues>, usize) {
        let mut counter =
            CodeAccumulator::with_window_bytes(language, window).expect("supported language");
        for chunk in chunks {
            counter.push(chunk);
        }
        let peak = counter.peak_window();
        let (total, by_line) = counter.finish_by_line();
        assert_eq!(by_line.last().copied().unwrap_or_default(), total, "{language}");
        (by_line, peak)
    }

    /// The reference's metrics after each line it finishes. The oracle stays verbatim, so
    /// it keeps no history: each entry is a fresh reference fed the source through that
    /// line's terminator, where the reference finishes a line (a CR, or an LF no CR
    /// precedes), and a last entry is its total when `finish` adds an unterminated line.
    fn whole_by_line(language: &str, source: &[u8]) -> Vec<MetricValues> {
        let mut by_line = Vec::new();
        for (at, &byte) in source.iter().enumerate() {
            if byte == b'\r' || (byte == b'\n' && (at == 0 || source[at - 1] != b'\r')) {
                by_line.push(whole(language, &[&source[..=at]]));
            }
        }
        let total = whole(language, &[source]);
        if total.physical_lines > by_line.last().map_or(0, |last| last.physical_lines) {
            by_line.push(total);
        }
        by_line
    }

    const MIXED_CONTINUED_QUOTE: &[u8] = b"const char *t = \"open\\\n\n";

    fn mixed_corpus_reference(language: &str, source: &[u8]) -> Vec<MetricValues> {
        let mut expected = whole_by_line(language, source);
        if language == "python"
            && let Some(at) = source
                .windows(MIXED_CONTINUED_QUOTE.len())
                .position(|bytes| bytes == MIXED_CONTINUED_QUOTE)
        {
            // The first terminator is escaped. The old reference counts the next
            // empty physical line as blank, but it begins inside the literal.
            // Its unescaped terminator loses context, so later line classes agree.
            let blank_start = at + MIXED_CONTINUED_QUOTE.len() - 1;
            let blank_index = whole_by_line(language, &source[..blank_start]).len();
            assert_eq!(
                expected[blank_index].code_blank_lines,
                expected[blank_index - 1].code_blank_lines + 1
            );
            for line in &mut expected[blank_index..] {
                line.code_blank_lines -= 1;
                line.code_lines += 1;
            }
        }
        expected
    }

    /// The streaming and the reference metrics agree after every line, not only in total:
    /// the metrics are cumulative, so a code line counted as a comment cannot be hidden by
    /// a comment line counted as code later. A disagreement names its first line.
    fn assert_same_lines(actual: &[MetricValues], expected: &[MetricValues], label: &str) {
        if let Some(line) = actual.iter().zip(expected).position(|(left, right)| left != right) {
            panic!(
                "{label}: line {} disagrees: streaming {:?}, whole-line {:?}",
                line + 1,
                actual[line],
                expected[line]
            );
        }
        assert_eq!(actual.len(), expected.len(), "{label}: lines finished");
    }

    const LANGUAGES: [&str; 16] = [
        "rust",
        "javascript",
        "typescript",
        "go",
        "c",
        "cpp",
        "csharp",
        "java",
        "kotlin",
        "swift",
        "php",
        "python",
        "ruby",
        "shell",
        "sql",
        "lean",
    ];

    /// An observing consumer assigns offsets by counting the original bytes, including
    /// BOMs and line endings, without the empty machine carrying an offset counter.
    #[derive(Debug, Default, PartialEq, Eq)]
    struct RecordingSink {
        source: Vec<u8>,
        fragments: Vec<(LexicalContext, std::ops::Range<usize>)>,
        python_boundaries: Vec<(python::Boundary, std::ops::Range<usize>)>,
        python_newlines: Vec<(python::NewlineMode, usize)>,
        lost_contexts: usize,
    }

    impl ClassifierSink for RecordingSink {
        const ENABLED: bool = true;

        fn fragment(&mut self, context: LexicalContext, bytes: &[u8]) {
            if bytes.is_empty() {
                return;
            }
            let start = self.source.len();
            self.source.extend_from_slice(bytes);
            let end = self.source.len();
            if let Some((previous, span)) = self.fragments.last_mut()
                && *previous == context
            {
                span.end = end;
            } else {
                self.fragments.push((context, start..end));
            }
        }

        fn context_lost(&mut self) {
            self.lost_contexts += 1;
        }

        fn python_boundary(&mut self, boundary: python::Boundary, width: usize) {
            let start = self.source.len();
            self.python_boundaries.push((boundary, start..start + width));
        }

        fn python_newline(&mut self, mode: python::NewlineMode) {
            self.python_newlines.push((mode, self.source.len()));
        }
    }

    fn recorded_by_line(
        language: &str,
        window: usize,
        chunks: &[&[u8]],
    ) -> (Vec<MetricValues>, RecordingSink) {
        let mut machine = CodeMachine::new(language, window, RecordingSink::default())
            .expect("supported language");
        for chunk in chunks {
            machine.push(chunk);
        }
        machine.finish_unterminated();
        assert_eq!(machine.by_line.last().copied().unwrap_or_default(), machine.metrics);
        (machine.by_line, machine.sink)
    }

    #[test]
    fn committed_fragments_keep_context_delimiters_and_original_byte_offsets() {
        use LexicalContext::{
            Bom, Code, Comment, EscapedIdentifier, HeredocBody, HeredocHeader, LineEnding, Regex,
            String, Whitespace,
        };
        assert_fragments(
            "rust",
            &[
                (Bom, UTF8_BOM),
                (Code, b"let"),
                (Whitespace, b" "),
                (Code, b"s="),
                (String, b"r#\"/* literal */\"#"),
                (Code, b";"),
                (Whitespace, b" "),
                (Comment, b"/* outer /* inner */ end */"),
                (LineEnding, b"\r\n"),
                (Comment, b"// tail"),
                (LineEnding, b"\r"),
                (Whitespace, "　".as_bytes()),
                (Code, b"x"),
            ],
        );
        assert_fragments(
            "javascript",
            &[
                (Code, b"return"),
                (Whitespace, b" "),
                (Regex, b"/[/*]/"),
                (Code, b";"),
                (LineEnding, b"\n"),
            ],
        );
        assert_fragments(
            "shell",
            &[
                (Code, b"cat"),
                (Whitespace, b" "),
                (HeredocHeader, b"<<-'END' # tail"),
                (LineEnding, b"\n"),
                (HeredocBody, b"\tbody"),
                (LineEnding, b"\r\n"),
                (HeredocBody, b"\tEND"),
                (LineEnding, b"\n"),
                (Comment, b"# end"),
            ],
        );
        assert_fragments(
            "lean",
            &[
                (Code, b"def"),
                (Whitespace, b" "),
                (EscapedIdentifier, "«a -- b»".as_bytes()),
                (Whitespace, b" "),
                (Code, b":="),
                (Whitespace, b" "),
                (String, "'α'".as_bytes()),
                (LineEnding, b"\n"),
            ],
        );
        assert_fragments(
            "ruby",
            &[
                (Comment, b"=begin"),
                (LineEnding, b"\n"),
                (Comment, b"body"),
                (LineEnding, b"\n"),
                (Comment, b"=end"),
                (LineEnding, b"\n"),
                (Code, b"x"),
            ],
        );
    }

    fn assert_fragments(language: &str, parts: &[(LexicalContext, &[u8])]) {
        let source: Vec<u8> = parts.iter().flat_map(|(_, bytes)| bytes.iter().copied()).collect();
        let baseline = whole_by_line(language, &source);
        assert_fragments_with_lines(language, parts, &baseline);
    }

    fn assert_fragments_with_lines(
        language: &str,
        parts: &[(LexicalContext, &[u8])],
        baseline: &[MetricValues],
    ) {
        let mut expected = RecordingSink::default();
        for &(context, bytes) in parts {
            expected.fragment(context, bytes);
        }
        for split in 0..=expected.source.len() {
            let chunks = [&expected.source[..split], &expected.source[split..]];
            for window in [1, 3, LINE_WINDOW_BYTES] {
                let (lines, actual) = recorded_by_line(language, window, &chunks);
                assert_same_lines(&lines, baseline, "hand-classified fragments");
                let label = format!("{language}: split {split}, window {window}");
                assert_eq!(actual.source, expected.source, "{label}");
                assert_eq!(actual.fragments, expected.fragments, "{label}");
                assert_eq!(actual.lost_contexts, expected.lost_contexts, "{label}");
            }
        }
    }

    /// Each built-in language uses its existing whole-line classifier as the count
    /// oracle. The observing and empty machines also agree after every line, and
    /// coalesced contexts and their source-byte offsets survive every two-way split.
    #[test]
    fn observing_and_empty_sinks_preserve_built_in_lexing_at_every_byte_split() {
        let cases: [(&str, &[u8]); 16] = [
            ("rust", b"/* a /* b */ c */ r##\"// raw\"##; 'a; '\\'';\n// end"),
            ("javascript", b"if (x) /[/*]/.test(x); x / y; `a\n// b`; // end\r\n"),
            ("typescript", b"return /\\/x[/*]/; x.foo / y; \"//\"; // end\n"),
            ("go", b"`raw\n// body` // end\n/* c */ 'x'\n"),
            ("c", b"\"splice\\\n// body\"; // end\n'\\'' /* c */\r"),
            ("cpp", b"R\"tag(// raw\n)tag\"; /* c */ '\\'' // end\n"),
            ("csharp", b"@\"a\"\"// body\n\"; \"\"\"\"raw\n// body\n\"\"\"\"; // end\n"),
            ("java", b"\"\"\"raw\n// body\n\"\"\"; '\\''; // end\n"),
            ("kotlin", b"/* a /* b */ c */ \"\"\"raw\n// body\"\"\"; // end\n"),
            ("swift", b"/* a /* b */ c */ \"\"\"raw\n// body\"\"\"; // end\n"),
            ("php", b"$s = <<<END // header\n// body\nEND;\n# end\n"),
            ("python", b"x = '''raw\n# body''' # end\r\n\"escaped\\\"\"\n"),
            ("ruby", b"=begin\nbody\n=end\nx=%q{a{b}#c}; x <<~END # header\n END\n"),
            ("shell", b"x=$((1<<2)); foo#bar;# end\ncat <<-'END' # header\n\tbody\n\tEND\n"),
            ("sql", b"$tag$-- body\n$tag$; 'it''s'; -- end\n"),
            ("lean", "def «a -- b» := 'α' ++ r#\"/- body\"# /- c /- d -/ -/\n-- end".as_bytes()),
        ];
        assert_eq!(cases.map(|(language, _)| language), LANGUAGES);
        for (language, source) in cases {
            let baseline = whole_by_line(language, source);
            let (_, expected) = recorded_by_line(language, LINE_WINDOW_BYTES, &[source]);
            assert_eq!(expected.source, source, "{language}: every source byte is delivered");
            for split in 0..=source.len() {
                let chunks = [&source[..split], &source[split..]];
                for window in [1, 3, LINE_WINDOW_BYTES] {
                    let label = format!("{language}: split {split}, window {window}");
                    let (empty, _) = streaming_by_line(language, window, &chunks);
                    let (observed, actual) = recorded_by_line(language, window, &chunks);
                    assert_same_lines(&empty, &baseline, &label);
                    assert_same_lines(&observed, &baseline, &label);
                    assert_eq!(actual, expected, "{label}");
                }
            }
        }
    }

    #[test]
    fn observing_sink_preserves_the_complete_counter_corpus_and_eof_bytes() {
        let sources = [everything(), long_tokens(), Vec::new(), UTF8_BOM.to_vec()];
        for language in LANGUAGES {
            for source in &sources {
                let baseline = mixed_corpus_reference(language, source);
                let (_, expected) = recorded_by_line(language, LINE_WINDOW_BYTES, &[source]);
                assert_eq!(expected.source, *source, "{language}: source bytes");
                for window in [1, 3, LINE_WINDOW_BYTES] {
                    let chunks: Vec<&[u8]> = source.chunks(17).collect();
                    let (observed, actual) = recorded_by_line(language, window, &chunks);
                    assert_same_lines(&observed, &baseline, language);
                    assert_eq!(actual, expected, "{language}: window {window}");
                }
            }
        }
    }

    /// Hand-classified physical lines: code, comment-only, and blank, respectively.
    fn line_classes(classes: &[u8]) -> Vec<MetricValues> {
        let mut total = MetricValues::default();
        classes
            .iter()
            .map(|class| {
                total.physical_lines += 1;
                match class {
                    b'c' => total.code_lines += 1,
                    b'#' => total.comment_lines += 1,
                    b'_' => total.code_blank_lines += 1,
                    _ => unreachable!("a fixture names each line's class"),
                }
                total
            })
            .collect()
    }

    fn assert_python_splits(source: &[u8], classes: &[u8]) {
        let expected_lines = line_classes(classes);
        let (_, expected_fragments) = recorded_by_line("python", LINE_WINDOW_BYTES, &[source]);
        assert_eq!(expected_fragments.source, source);
        assert_eq!(expected_fragments.lost_contexts, 0, "a valid fixture keeps its context");
        for split in 0..=source.len() {
            let chunks = [&source[..split], &source[split..]];
            for window in [1, 3, LINE_WINDOW_BYTES] {
                let label = format!("Python f-string: split {split}, window {window}");
                let (empty, _) = streaming_by_line("python", window, &chunks);
                let (observed, fragments) = recorded_by_line("python", window, &chunks);
                assert_same_lines(&empty, &expected_lines, &label);
                assert_same_lines(&observed, &expected_lines, &label);
                assert_eq!(fragments, expected_fragments, "{label}");
            }
        }
    }

    /// These sources were parsed and tokenized by `CPython` 3.12.13. Its `STRING` and
    /// `FSTRING_MIDDLE` spans contain the apparent comments. Its `COMMENT` tokens identify
    /// the genuine expression comments. The frozen version-4 oracle predates PEP 701
    /// handling, so these intentionally use hand-classified expectations (fdu-ti1n).
    #[test]
    fn python_formatted_strings_share_one_context_across_every_byte_split() {
        let cases: &[(&[u8], &[u8])] = &[
            (b"value = f\"\"\"{\"\"\"first\n# literal content\ndef apparent(): pass\n\"\"\"}\"\"\"\n", b"cccc"),
            (b"value = f\"{\n    # actual comment } \" \"\"\"\n    datum\n}\"\n# after\n", b"c#cc#"),
            (b"value = f\"\"\"{\n\n # actual\n 1\n}\"\"\"\n", b"c_#cc"),
            (b"value = f\"\"\"{f\"\"\"{\n# actual\n1\n}# literal\n\"\"\"}\"\"\"\n# after\n", b"c#ccc#"),
            (b"value = f\"{data[1:2][0]:#06x} {x != 0!s:>{width}}\"\n# after\n", b"c#"),
            (b"value = f\"{(lambda x: x)(3):#06x}\"\n# after\n", b"c#"),
            (b"value = f\"\"\"{n:\n# literal format\n{width}\n}\"\"\"\n# after\n", b"cccc#"),
            (b"value = f\"{n:\n# actual\n}\"\n# after\n", b"c#c#"),
            (b"value = f\"{n:\\\n# literal format\n}\"\n# after\n", b"ccc#"),
            (b"value = rf\"\\{name} {{text}}\"\n# after\n", b"c#"),
            (b"value = f\"\\N{LEFT CURLY BRACKET} {name}\"\n# after\n", b"c#"),
            (b"value = f\"{n:\\N{NUMBER SIGN}}\"\n# after\n", b"c#"),
            (b"value = f\"{b'\\N{'}\"\n# after\n", b"c#"),
            (b"value = f\"{rb'\\N{'}\"\n# after\n", b"c#"),
            (b"value = f\"{br'\\N{'}\"\n# after\n", b"c#"),
            (b"value = f\"\"\"{\"\"\"first\n# inside\n\"\"\"}\"\"\" \"\"\"adjacent\n# still literal\n\"\"\" # tail\n# after\n", b"ccccc#"),
        ];
        for &(source, classes) in cases {
            assert_python_splits(source, classes);
        }
    }

    #[test]
    fn python_fstring_fragments_distinguish_literals_expressions_and_format_text() {
        use LexicalContext::{Code, Comment, LineEnding, String, Whitespace};
        assert_fragments_with_lines(
            "python",
            &[
                (Code, b"value"),
                (Whitespace, b" "),
                (Code, b"="),
                (Whitespace, b" "),
                (String, b"f\"\"\""),
                (Code, b"{"),
                (String, b"\"\"\"first"),
                (LineEnding, b"\n"),
                (String, b"# literal content"),
                (LineEnding, b"\n"),
                (String, b"def apparent(): pass"),
                (LineEnding, b"\n"),
                (String, b"\"\"\""),
                (Code, b"}"),
                (String, b"\"\"\""),
                (LineEnding, b"\n"),
            ],
            &line_classes(b"cccc"),
        );
        assert_fragments_with_lines(
            "python",
            &[
                (String, b"rf\"\\"),
                (Code, b"{name}"),
                (String, b" {{text}} "),
                (Code, b"{n:"),
                (String, b"#06x"),
                (Code, b"}"),
                (String, b"\""),
                (LineEnding, b"\n"),
                (String, b"f\""),
                (Code, b"{"),
                (LineEnding, b"\n"),
                (Whitespace, b" "),
                (Comment, b"# actual } \""),
                (LineEnding, b"\n"),
                (Whitespace, b" "),
                (Code, b"1}"),
                (String, b"\""),
                (LineEnding, b"\n"),
            ],
            &line_classes(b"cc#c"),
        );
        assert_fragments_with_lines(
            "python",
            &[
                (String, b"f\"\\N{LEFT CURLY BRACKET} "),
                (Code, b"{name}"),
                (String, b"\""),
                (LineEnding, b"\n"),
            ],
            &line_classes(b"c"),
        );
    }

    #[test]
    fn python_prefix_case_bom_and_physical_line_endings_keep_the_same_modes() {
        let body = b"\"\"\"{\"\"\"first\n# literal content\ndef apparent(): pass\n\"\"\"}\"\"\"\n# after\n";
        for prefix in ["f", "F", "fr", "fR", "Fr", "FR", "rf", "rF", "Rf", "RF"] {
            for ending in ["\n", "\r", "\r\n"] {
                let mut source = UTF8_BOM.to_vec();
                source.extend_from_slice(prefix.as_bytes());
                for &byte in body {
                    if byte == b'\n' {
                        source.extend_from_slice(ending.as_bytes());
                    } else {
                        source.push(byte);
                    }
                }
                assert_python_splits(&source, b"cccc#");
            }
        }
        // Prefix-looking identifier suffixes must retain the ordinary string path,
        // including across compaction and a non-ASCII identifier boundary.
        for name in ["identifierf", "identifierRf", "αf"] {
            let source = format!("{name}\"\"\"{{\n# literal\n\"\"\"\n# after\n");
            assert_python_splits(source.as_bytes(), b"ccc#");
        }
    }

    #[test]
    fn python_fstrings_cover_the_cpython_nesting_envelope_and_report_context_loss() {
        // CPython's 150 mode slots include the initial regular mode. The global
        // grouping stack includes the replacement field's own brace.
        let nested = format!("{}1{}\n# after\n", "f\"{".repeat(149), "}\"".repeat(149));
        assert_python_splits(nested.as_bytes(), b"c#");
        let grouped = format!("f\"{{{}1{}}}\"\n# after\n", "(".repeat(199), ")".repeat(199));
        assert_python_splits(grouped.as_bytes(), b"c#");

        let over_modes =
            format!("{}1\n# apparent comment\ndef apparent(): pass\n", "f\"{".repeat(151));
        let over_groups =
            format!("f\"{{{}1\n# apparent comment\ndef apparent(): pass\n", "(".repeat(200));
        let malformed = b"f\"{(]}\"\n# apparent comment\ndef apparent(): pass\n";
        for source in [over_modes.as_bytes(), over_groups.as_bytes(), malformed] {
            for window in [1, 3, LINE_WINDOW_BYTES] {
                let (lines, sink) = recorded_by_line("python", window, &[source]);
                assert_eq!(sink.source, source);
                assert_eq!(sink.lost_contexts, 1);
                assert_same_lines(&lines, &line_classes(b"ccc"), "opaque malformed input");
                let opaque = sink
                    .fragments
                    .iter()
                    .position(|(context, _)| *context == LexicalContext::Opaque)
                    .expect("protective recovery reports an opaque fragment");
                assert!(sink.fragments[opaque..].iter().all(|(context, _)| {
                    matches!(context, LexicalContext::Opaque | LexicalContext::LineEnding)
                }));
            }
        }
        for source in [b"f\"unterminated\n".as_slice(), b"f\"\"\"unterminated", b"f\"{\n# actual\n"]
        {
            let (_, sink) = recorded_by_line("python", 1, &[source]);
            assert_eq!(sink.source, source);
            assert_eq!(sink.lost_contexts, 1, "EOF never silently certifies an unfinished context");
        }
    }

    /// Every construct the classifier knows, in one source fed to every language: what a
    /// construct means to a language the reference decides, and the streaming scan has
    /// to agree byte for byte. Line endings, splices, a byte-order mark on a later line,
    /// invalid UTF-8, Unicode whitespace, and no trailing newline are all in it.
    fn everything() -> Vec<u8> {
        let mut source = Vec::new();
        let lines: &[&[u8]] = &[
            b"// line comment\r\n",
            b"# hash comment\n",
            b"-- dash comment\r",
            b"code(); // trailing\n",
            b"/* block\n",
            b"still block */ code /* again */\n",
            b"/* outer /* inner */ still */ done\n",
            b"let s = \"quoted \\\" escape // not comment\"; // yes\n",
            b"let c = 'x'; let d = '\\''; /* tail\n",
            b"*/\n",
            b"SELECT 'it''s' -- doubled\n",
            b"x = \"\"\"triple\n",
            b"# inside\n",
            b"\"\"\" # after\n",
            b"y = '''one line''' # after\n",
            b"let r = r#\"raw \"# // not\"#; // comment\n",
            b"let r2 = r####\"deep\"### still\"####; // comment\n",
            b"auto s = R\"x(raw // not\n",
            b")x\"; // comment\n",
            b"auto t = R\"toolongdelimiterforcpp(nope)\"; // comment\n",
            b"SELECT $tag$dollar -- not\n",
            b"$tag$; -- comment\n",
            b"SELECT $$anon$$; -- comment\n",
            b"SELECT $bad-tag$; -- comment\n",
            b"s = %q{outer {inner} # not\n",
            b"} # comment\n",
            b"w = %w[a b] # comment\n",
            b"cat <<TEXT\n",
            b"# heredoc body\n",
            b"TEXT\n",
            b"cat <<-TEXT\n",
            b"\t# indented body\n",
            b"\tTEXT\n",
            b"cat <<~TEXT # ruby\n",
            b"  TEXT\n",
            b"cat <<'QUOTED' # x\n",
            b"QUOTED\n",
            b"$s = <<<PHP\n",
            b"// body\n",
            b"PHP;\n",
            b"x=$((1<<2)) # comment\n",
            b"((1<<3)) # comment\n",
            b"a=1;# comment after semicolon\n",
            b"printf foo#bar # comment\n",
            b"=begin\n",
            b"ruby block\n",
            b"=end\n",
            b"const re = /[/*]/; // comment\n",
            b"const q = total / count; /* comment */\n",
            b"if (ok) /[/*]/.test(v); next();\n",
            b"return /\\/\\* x [/] /; // c\n",
            b"var t = `tick // not\n",
            b"` // comment\n",
            b"var v = @\"verbatim \"\" // not\n",
            b"\"; // comment\n",
            b"var j = \"\"\"\n",
            b"// java text block\n",
            b"\"\"\"; // comment\n",
            b"var cs = \"\"\"\"\"\n",
            b"// five quotes\n",
            b"\"\"\"\"\"; // comment\n",
            b"fn f<'a>(x: &'a str) -> &'a str { x } // lifetime\n",
            b"let ch = 'a'; // char\n",
            b"const char *s = \"spliced \\\n",
            b"// continued\";\n",
            MIXED_CONTINUED_QUOTE,
            b"/-- doc -/ def h' (x'' : Nat) := '\"' -- c\n",
            b"/- outer /- inner -/ still -/ /--/ doc\n",
            b"-/ def s := s!\"{x} -- not\n",
            b"\" ++ r#\"raw \"# -- not\"# ++ ctor\"\\\" -- in\" ++ x'\"' -- in\n",
            b"-- text\" -- c\n",
            "def «a -- \" /- b» := f '' s ∪ f ⁻¹' t -- c\n".as_bytes(),
            "def «spans\n".as_bytes(),
            "-- lines» := ['α', '\\u03B1', '\\x41', '\\'', '\\\\'] ++ α'₁ -- c\n".as_bytes(),
            b"def z := f '' '\"' -- c\n",
            b"-- d\" -- e \"\n",
            b"\xef\xbb\xbfbom line // comment\n",
            b"\xef\xbb\xbf\n",
            b"\xff\xfe invalid utf8 // comment\n",
            b"\xe3\x80\x80// ideographic space then comment\n",
            b"\xe2\x80\x83code after em space\n",
            b"\xe3\x80\n",
            b"\r\n",
            b"\n",
            b"   \n",
            b"trailing backslash \\\n",
            b"last line without newline",
        ];
        for line in lines {
            source.extend_from_slice(line);
        }
        source
    }

    /// Tokens the window's edge can cut mid-way, each longer than any small window:
    /// raw-string hashes, a dollar-quote tag, a heredoc tag, a JavaScript identifier, a
    /// C# quote run, and a delimited closer the scan must wait for whole.
    fn long_tokens() -> Vec<u8> {
        let mut source = Vec::new();
        let hashes = "#".repeat(200);
        source.extend_from_slice(format!("let r = r{hashes}\"x // y\"{hashes}; // c\n").as_bytes());
        let tag = "t".repeat(300);
        source.extend_from_slice(format!("SELECT ${tag}$body -- not\n").as_bytes());
        source.extend_from_slice(format!("more ${tag}$; -- comment\n").as_bytes());
        source.extend_from_slice(format!("cat <<{tag}\n# body\n{tag}\n").as_bytes());
        source.extend_from_slice(format!("cat <<'{tag}'\n# body\n{tag}\n").as_bytes());
        let word = "w".repeat(400);
        source.extend_from_slice(format!("if ({word}) /[/*]/.test(v); // c\n").as_bytes());
        source.extend_from_slice(format!("{word}do /re/ // c\n").as_bytes());
        let quotes = "\"".repeat(40);
        source.extend_from_slice(format!("var s = {quotes}\n// text\n{quotes}; // c\n").as_bytes());
        source.extend_from_slice(b"auto s = R\"abcdefghijklmnop(raw)abcdefghijklmnop\"; // c\n");
        let name = "n".repeat(300);
        source.extend_from_slice(format!("def {name}'\"' -- in\n-- text\" -- c\n").as_bytes());
        source.extend_from_slice(format!("def «{name} -- \"» := '\\u0041' -- c\n").as_bytes());
        source.extend_from_slice(b"%q{ // tail\n");
        source
    }

    /// The streaming scan agrees with the whole-line classifier for every language, line
    /// by line: at nine window sizes, including a window of one byte, which puts a piece
    /// edge at every byte; and at windows of one and three bytes, with the source split
    /// in two at every seventh byte.
    #[test]
    fn piecewise_classification_agrees_with_the_whole_line_classifier_everywhere() {
        let mut both = everything();
        both.extend_from_slice(&long_tokens());
        let sources = [everything(), long_tokens(), both];
        for language in LANGUAGES {
            for source in &sources {
                let expected = mixed_corpus_reference(language, source);
                for window in [1, 2, 3, 5, 7, 16, 61, 4096, LINE_WINDOW_BYTES] {
                    let (actual, _) = streaming_by_line(language, window, &[source]);
                    assert_same_lines(&actual, &expected, &format!("{language}: window {window}"));
                }
                for split in (0..=source.len()).step_by(7) {
                    let chunks: [&[u8]; 2] = [&source[..split], &source[split..]];
                    for window in [1, 3] {
                        let (actual, _) = streaming_by_line(language, window, &chunks);
                        let label = format!("{language}: split {split}, window {window}");
                        assert_same_lines(&actual, &expected, &label);
                    }
                }
            }
        }
    }

    /// What the line-by-line comparison is for: a code line counted as a comment and a
    /// comment counted as code leave equal totals, and still disagree on the first line.
    #[test]
    #[should_panic(expected = "swapped: line 1 disagrees")]
    fn a_swap_that_leaves_equal_totals_still_disagrees_line_by_line() {
        let code = MetricValues { physical_lines: 1, code_lines: 1, ..MetricValues::default() };
        let comment =
            MetricValues { physical_lines: 1, comment_lines: 1, ..MetricValues::default() };
        let both = MetricValues {
            physical_lines: 2,
            code_lines: 1,
            comment_lines: 1,
            ..MetricValues::default()
        };
        assert_same_lines(&[code, both], &[comment, both], "swapped");
    }

    /// Every two- and three-way chunking of a small mixed source, at window 1, for every
    /// language, line by line.
    #[test]
    fn every_chunk_boundary_of_a_mixed_source_agrees() {
        let source = b"a = \"q\\\"\" /* c\n */ r#\"x\"# 'y' $t$z$t$ <<T\nT\n// d\n\xef\xbb\xbf%q{w}\r\n\xe3\x80\x80e h'\"' \xc2\xab-\xc2\xbb '\\x41' /--/";
        for language in LANGUAGES {
            let expected = whole_by_line(language, source);
            for first in 0..=source.len() {
                for second in first..=source.len() {
                    let chunks: [&[u8]; 3] =
                        [&source[..first], &source[first..second], &source[second..]];
                    let (actual, _) = streaming_by_line(language, 1, &chunks);
                    let label = format!("{language}: splits {first}, {second}");
                    assert_same_lines(&actual, &expected, &label);
                }
            }
        }
    }

    /// A long line is classified in pieces as it arrives, and the window never holds
    /// more than its bound plus what a piece cannot yet decide.
    #[test]
    fn a_long_line_costs_the_window_not_the_line() {
        let segment = everything();
        let mut line: Vec<u8> = Vec::new();
        while line.len() < 3 * LINE_WINDOW_BYTES {
            line.extend(
                segment.iter().map(
                    |byte| {
                        if matches!(*byte, b'\n' | b'\r') { b' ' } else { *byte }
                    },
                ),
            );
        }
        line.push(b'\n');
        for language in LANGUAGES {
            let expected = whole_by_line(language, &line);
            let (actual, peak) = streaming_by_line(language, LINE_WINDOW_BYTES, &[&line]);
            assert_same_lines(&actual, &expected, language);
            assert!(
                peak < 2 * LINE_WINDOW_BYTES,
                "{language}: the window held {peak} bytes of a {}-byte line",
                line.len()
            );
        }
    }

    /// The bound this exists for: a single 64 MiB line of code holds at most the window
    /// and one read chunk, not the line (fdu-1zb6).
    #[test]
    fn a_sixty_four_mebibyte_line_holds_at_most_the_window_and_a_chunk() {
        const CHUNK: usize = 64 * 1024;
        let piece: &[u8] = b"var a = 1; /* c */ b = \"s\"; ";
        let mut chunk = Vec::with_capacity(CHUNK + piece.len());
        while chunk.len() < CHUNK {
            chunk.extend_from_slice(piece);
        }
        chunk.truncate(CHUNK);
        let mut counter = CodeAccumulator::for_type("javascript").expect("javascript is supported");
        let chunks = (64 * 1024 * 1024) / CHUNK;
        for _ in 0..chunks {
            counter.push(&chunk);
        }
        counter.push(b"\n");
        let peak = counter.peak_window();
        let metrics = counter.finish();
        assert_eq!((metrics.physical_lines, metrics.code_lines), (1, 1));
        assert!(
            peak <= LINE_WINDOW_BYTES + CHUNK,
            "the window held {peak} bytes of a {} MiB line",
            chunks * CHUNK / (1024 * 1024)
        );
    }

    type PartitionCase<'a> = (&'a str, &'a [u8], (u64, u64, u64));
    /// A `PartitionCase` whose label and source are built at run time.
    type BuiltCase = (String, Vec<u8>, (u64, u64, u64));

    fn count(language: &str, chunks: &[&[u8]]) -> MetricValues {
        let mut counter = CodeAccumulator::for_type(language).expect("supported language");
        for chunk in chunks {
            counter.push(chunk);
        }
        counter.finish()
    }

    #[test]
    fn partitions_c_like_source_and_counts_mixed_lines_as_code() {
        let metrics = count(
            "javascript",
            &[b"// first\r\nlet url = \"https://example.test\"; // tail\r/* block\n\nend */\n`// text\nmore`;"],
        );
        assert_eq!(metrics.physical_lines, 7);
        assert_eq!(metrics.code_lines, 3);
        assert_eq!(metrics.comment_lines, 4);
        assert_eq!(metrics.code_blank_lines, 0);
    }

    #[test]
    fn rust_nested_comments_and_raw_strings_ignore_comment_markers() {
        let source =
            b"/* outer\n/* inner */\n*/\nlet raw = r##\"/* text */\n// still text\"##;\n\n";
        let expected = count("rust", &[source]);
        assert_eq!(expected.physical_lines, 6);
        assert_eq!(expected.code_lines, 2);
        assert_eq!(expected.comment_lines, 3);
        assert_eq!(expected.code_blank_lines, 1);
        for split in 0..=source.len() {
            assert_eq!(count("rust", &[&source[..split], &source[split..]]), expected);
        }
    }

    #[test]
    fn triple_quoted_docstrings_are_code_in_v1() {
        let metrics = count("python", &[b"\"\"\"docs\n# text\n\"\"\"\n# comment\npass\n"]);
        assert_eq!(metrics.physical_lines, 5);
        assert_eq!(metrics.code_lines, 4);
        assert_eq!(metrics.comment_lines, 1);
        assert_eq!(metrics.code_blank_lines, 0);
    }

    #[test]
    fn every_line_ending_convention_has_the_same_partition() {
        for source in [
            "// comment\nlet value = 1;\n\n",
            "// comment\r\nlet value = 1;\r\n\r\n",
            "// comment\rlet value = 1;\r\r",
            "// comment\r\nlet value = 1;\r\n",
        ] {
            let metrics = count("rust", &[source.as_bytes()]);
            let expected_lines = if source.ends_with("value = 1;\r\n") { 2 } else { 3 };
            assert_eq!(metrics.physical_lines, expected_lines, "{source:?}");
            assert_eq!(metrics.code_lines, 1, "{source:?}");
            assert_eq!(metrics.comment_lines, 1, "{source:?}");
            assert_eq!(metrics.code_blank_lines, expected_lines - 2, "{source:?}");
        }
    }

    #[test]
    fn a_leading_utf8_bom_is_not_an_invented_line() {
        let empty = count("rust", &[b"\xef\xbb\xbf"]);
        assert_eq!(empty.physical_lines, 0);

        let blank = count("rust", &[b"\xef\xbb\xbf\n"]);
        assert_eq!(blank.physical_lines, 1);
        assert_eq!(blank.code_blank_lines, 1);
    }

    #[test]
    fn unicode_whitespace_uses_the_basic_analyzers_pinned_table() {
        let metrics = count("rust", &["\u{3000}\n\u{2003}// comment\n".as_bytes()]);
        assert_eq!(metrics.physical_lines, 2);
        assert_eq!(metrics.code_blank_lines, 1);
        assert_eq!(metrics.comment_lines, 1);
        assert_eq!(metrics.code_lines, 0);

        let shell = count("shell", &["\u{3000}# comment\n".as_bytes()]);
        assert_eq!(shell.comment_lines, 1);
        assert_eq!(shell.code_lines, 0);
    }

    #[test]
    fn unsupported_languages_are_explicit() {
        assert!(CodeAccumulator::for_type("haskell").is_none());
    }

    #[test]
    fn rust_multiline_string_and_lifetime_preserve_following_comment_state() {
        let string = b"const S: &str = \"first\n// text\nlast\";\n";
        let lifetime = b"fn x<'a>() { /*\ncomment\n*/ }\n";
        for (source, code, comment) in [(string.as_slice(), 3, 0), (lifetime.as_slice(), 2, 1)] {
            for split in 0..=source.len() {
                let metrics = count("rust", &[&source[..split], &source[split..]]);
                assert_eq!(
                    (metrics.code_lines, metrics.comment_lines),
                    (code, comment),
                    "split {split}"
                );
            }
        }
    }

    #[test]
    fn multiline_literal_families_preserve_comment_markers() {
        let cases: &[PartitionCase<'_>] = &[
            ("cpp", b"const char *s = R\"tag(first\n// text\nlast)tag\";\n", (3, 0, 0)),
            ("c", b"const char *s = \"first\\\n// text\";\n", (2, 0, 0)),
            ("java", b"class C { String s = \"\"\"\n// text\nlast\n\"\"\"; }\n", (4, 0, 0)),
            ("csharp", b"class C { string s = @\"first\n// text\nlast\"; }\n", (3, 0, 0)),
            ("csharp", b"class C { string s = \"\"\"\n// text\nlast\n\"\"\"; }\n", (4, 0, 0)),
            ("ruby", b"s = %q{first\n# text\nlast}\n", (3, 0, 0)),
            ("ruby", b"s = <<~TEXT\n# text\nlast\nTEXT\n", (4, 0, 0)),
            ("ruby", b"s = \"first\n# text\nlast\"\n", (3, 0, 0)),
            ("shell", b"cat <<'TEXT'\n# text\nlast\nTEXT\n", (4, 0, 0)),
            ("shell", b"value='first\n# text\nlast'\n", (3, 0, 0)),
            ("sql", b"SELECT $tag$first\n-- text\nlast$tag$;\n", (3, 0, 0)),
            ("sql", b"SELECT 'first\n-- text\nlast';\n", (3, 0, 0)),
            ("php", b"<?php\n$s = <<<TEXT\n// text\nlast\nTEXT;\n", (5, 0, 0)),
        ];
        for (language, source, expected) in cases {
            for split in 0..=source.len() {
                let metrics = count(language, &[&source[..split], &source[split..]]);
                assert_eq!(
                    (metrics.code_lines, metrics.comment_lines, metrics.code_blank_lines),
                    *expected,
                    "{language} split {split}"
                );
            }
        }
    }

    #[test]
    fn multiline_delimiters_restore_comment_recognition_after_closing() {
        let cases: &[(&str, &[u8], (u64, u64))] = &[
            ("cpp", b"auto s = R\"x(/*\n// body\n)x\";\n// comment\n", (3, 1)),
            ("csharp", b"var s = @\"first \"\" quote\n// body\nlast\";\n// comment\n", (3, 1)),
            ("ruby", b"s = %q{outer {inner\n# body\n}}\n# comment\n", (3, 1)),
            ("ruby", b"s = <<~TEXT\n# body\n  TEXT\n# comment\n", (3, 1)),
            ("shell", b"cat <<'TEXT'\n# body\nTEXT\n# comment\n", (3, 1)),
            ("shell", b"cat <<-TEXT\n TEXT\n# body\nTEXT\n# comment\n", (4, 1)),
            ("shell", b"cat <<-TEXT\n\tTEXT\n# comment\n", (2, 1)),
            ("sql", b"SELECT $tag$first\n-- body\nlast$tag$;\n-- comment\n", (3, 1)),
            ("php", b"$s = <<<TEXT\n// body\nTEXT;\n// comment\n", (3, 1)),
        ];
        for (language, source, expected) in cases {
            let metrics = count(language, &[source]);
            assert_eq!((metrics.code_lines, metrics.comment_lines), *expected, "{language}");
        }
    }

    #[test]
    fn shell_comments_and_arithmetic_shifts_do_not_hold_lexer_state() {
        let cases: &[PartitionCase<'_>] = &[
            // A command separator starts a new shell word, so the unmatched quote is
            // comment text and cannot turn the next line into a multiline string.
            ("shell", b"true;# \"unterminated\n# following\nprintf ok\n", (2, 1, 0)),
            // In arithmetic expansion and arithmetic commands, `<<` shifts a value.
            // Neither spelling opens a heredoc that consumes the following comment.
            ("shell", b"N=2\nx=$((1<<N))\n# following\n", (2, 1, 0)),
            ("shell", b"N=2\n((1<<N))\n# following\n", (2, 1, 0)),
            // A hash within a shell word is literal, while a real heredoc body is code.
            ("shell", b"printf '%s' foo#bar\ncat <<TEXT\n# literal\nTEXT\n# comment\n", (4, 1, 0)),
        ];
        for (language, source, expected) in cases {
            for split in 0..=source.len() {
                let metrics = count(language, &[&source[..split], &source[split..]]);
                assert_eq!(
                    (metrics.code_lines, metrics.comment_lines, metrics.code_blank_lines),
                    *expected,
                    "source {source:?}, split {split}"
                );
            }
        }
    }

    /// Every Lean lexical hazard, classified by hand as (code, comment, blank), at every
    /// two-way chunk split and at windows of one and three bytes, so each construct is
    /// also cut by a chunk boundary and by a window edge at every byte (fdu-l3eo).
    ///
    /// Each case is built so the wrong reading changes the counts: a construct misread
    /// as a quote swallows the string or comment that follows it on the line.
    #[test]
    fn lean_constructs_partition_as_classified_by_hand() {
        let mut cases: Vec<BuiltCase> = Vec::new();
        // A prime after an identifier character ends the identifier, so the quote that
        // follows opens a string rather than closing a `'"'` character literal.
        for identifier in ["x", "x1", "f!", "g?", "_", "α", "x₁", "é", "Ā", "ℝ", "𝔽", "xⱼ"]
        {
            cases.push((
                format!("a prime after `{identifier}` ends the identifier"),
                format!("def y := {identifier}'\"'\n-- text\"\n").into_bytes(),
                (2, 0, 0),
            ));
        }
        // After a character that is not an identifier's, the same bytes are a literal: a
        // digit, `!`, or a subscript begins no identifier, and `λ`, `Σ`, and `×` are
        // notation, not letters.
        // Each of the last seven ends an identifier on its own: whitespace after a name,
        // an escape literal that a misread would leave open, a string or block comment
        // after a name, and a `.` that no name character follows.
        for prefix in [
            "",
            "(",
            " ",
            "1",
            "!",
            "₁",
            "¹",
            "→",
            "·",
            "λ",
            "Σ",
            "×",
            "«x»",
            "f ",
            "f\t",
            "'\\x22'",
            "'\\u0041'",
            "x\"a\"",
            "x/- c -/",
            "x.",
        ] {
            cases.push((
                format!("a quote after `{prefix}` opens a character literal"),
                format!("def y := {prefix}'\"'\n-- comment\n").into_bytes(),
                (1, 1, 0),
            ));
        }
        let fixed: &[PartitionCase<'_>] = &[
            (
                "line, doc, and module-doc comments",
                b"-- comment\n/-- doc -/\n/-! module doc -/\ndef x := 1\n",
                (1, 3, 0),
            ),
            ("nested block comments", b"/- outer /- inner -/\nstill -/\ndef x := 1\n", (1, 2, 0)),
            (
                "a blank line inside a module doc is a comment",
                b"/-!\n# Title\n\ntext\n-/\n\ndef x := 1\n",
                (1, 5, 1),
            ),
            (
                "a doc opener is one token, so `/--/` does not close",
                b"/--/ still doc\n-/\ndef x := 1\n",
                (1, 2, 0),
            ),
            (
                "a plain opener skips the byte after it, so `/-/-` opens one level",
                b"/-/- x -/\ndef y := 1\n",
                (1, 1, 0),
            ),
            ("`/-/-/` opens and closes a comment", b"/-/-/\ndef y := 1\n", (1, 1, 0)),
            (
                "code beside a block comment on one line",
                b"/- c -/ def x := 1\ndef y := 2 /- c -/\n",
                (2, 0, 0),
            ),
            (
                "comment markers inside the other kind of comment",
                b"/- -- -/ def x := 1\n-- -/ /-\ndef y := 2\n",
                (2, 1, 0),
            ),
            (
                "a string spans lines and hides comment markers",
                b"def s := \"first -- not\n/- text\nlast\"\n-- comment\n",
                (3, 1, 0),
            ),
            (
                "an escaped quote does not close a string",
                b"def s := \"a \\\" -- not\n-- text\"\n-- comment\n",
                (2, 1, 0),
            ),
            (
                "a string gap continues a string",
                b"def s := \"a \\\n  -- text\"\n-- comment\n",
                (2, 1, 0),
            ),
            (
                "an interpolated string is a string",
                b"def s := s!\"{x} -- not\n-- text\"\n-- comment\n",
                (2, 1, 0),
            ),
            (
                "a double-quote character literal opens no string",
                b"def q := '\"'\n-- comment\n",
                (1, 1, 0),
            ),
            (
                "escaped character literals",
                b"def e := ['\\'', '\\\\', '\\n', '\\x22', '\\u0022', '\"']\n-- comment\n",
                (1, 1, 0),
            ),
            (
                "a multibyte character literal",
                "def a := ['α', '\"'] -- c\n-- comment\n".as_bytes(),
                (1, 1, 0),
            ),
            (
                "an odd number of identifier primes opens no quote",
                b"theorem h' (x'' : Nat) : foo'.bar' = \"a\n-- text\n\" := rfl\n",
                (3, 0, 0),
            ),
            (
                "primes after Unicode identifier characters",
                "def α' := x₁' + ℝ' + é' + Ā' + \"a\n-- text\n\"\n".as_bytes(),
                (3, 0, 0),
            ),
            (
                "image and preimage notation are not quotes",
                "example : f '' s = f ⁻¹' t ∪ \"a\n-- text\n\" := rfl\n".as_bytes(),
                (3, 0, 0),
            ),
            (
                "`''` is one token, so a literal after it starts at its own quote",
                b"def y := f '' '\"'\n-- c\n",
                (1, 1, 0),
            ),
            (
                "`''` is one token, so its second quote opens no literal",
                b"def y := f ''\"'\n-- c\n\"\n",
                (3, 0, 0),
            ),
            (
                "a guillemet identifier hides string and comment markers",
                "def «weird \" -- /- name» := 1\n-- comment\n".as_bytes(),
                (1, 1, 0),
            ),
            (
                "a guillemet identifier may span lines",
                "def «a\n-- b» := 1\n-- comment\n".as_bytes(),
                (2, 1, 0),
            ),
            (
                "a raw string has no escapes",
                b"def r := r\"\\\" -- comment\n-- comment\n",
                (1, 1, 0),
            ),
            (
                "a hashed raw string spans lines",
                b"def r := r#\"a \" -- not\n-- text\n\"#\n-- comment\n",
                (3, 1, 0),
            ),
            (
                "`r` inside an identifier opens no raw string",
                b"def s := ctor\"\\\"\n-- text\n\"\n",
                (3, 0, 0),
            ),
            (
                "a name continues through `.`, so `x.r` opens no raw string",
                b"def s := x.r\"\\\" -- c\n-- d\"\n",
                (2, 0, 0),
            ),
            (
                "blank lines and a final line without a newline",
                b"def x := 1\n\n   \n-- end",
                (1, 1, 2),
            ),
        ];
        cases.extend(
            fixed
                .iter()
                .map(|(label, source, expected)| (label.to_string(), source.to_vec(), *expected)),
        );
        for (label, source, expected) in &cases {
            for split in 0..=source.len() {
                let chunks: [&[u8]; 2] = [&source[..split], &source[split..]];
                for window in [LINE_WINDOW_BYTES, 1, 3] {
                    let (by_line, _) = streaming_by_line("lean", window, &chunks);
                    let metrics = by_line.last().copied().unwrap_or_default();
                    assert_eq!(
                        (metrics.code_lines, metrics.comment_lines, metrics.code_blank_lines),
                        *expected,
                        "{label}: split {split}, window {window}"
                    );
                }
            }
        }
    }

    #[test]
    fn javascript_regex_and_division_leave_comment_state_correct() {
        let cases: &[PartitionCase<'_>] = &[
            ("javascript", b"const re = /[/*]/;\nconst answer = 42;\n", (2, 0, 0)),
            ("typescript", b"const re = /\\/\\* inside [/] /;\nconst n = 9;\n", (2, 0, 0)),
            ("javascript", b"const ratio = total / count;\n/* comment */\nconst re = /[//]/;\n", (2, 1, 0)),
            ("typescript", b"return /[/*]/.test(value);\n// comment\nnext();\n", (2, 1, 0)),
            ("javascript", b"const quotient = total\n / count; /* real comment */\nconst re = /[/*]/;\nnext();\n", (4, 0, 0)),
            ("javascript", b"const text = \"plain\" / count;\nconst re = /[/*]/;\nnext();\n", (3, 0, 0)),
            ("javascript", b"if (ok) /[/*]/.test(value);\nconst next = 1;\n", (2, 0, 0)),
            ("javascript", b"if (first) {}\nif (ok) /[/*]/.test(value);\nnext();\n", (3, 0, 0)),
            ("typescript", b"while (ready && check(x)) /[/*]/.test(value);\nnext();\n", (2, 0, 0)),
            ("javascript", b"if (ok &&\n check(x)) /[/*]/.test(value);\nnext();\n", (3, 0, 0)),
            ("javascript", b"if (ok) fn(value) / count;\n/* comment */\n", (1, 1, 0)),
            ("javascript", b"const ratio = object.if(value) / count;\n/* comment */\n", (1, 1, 0)),
            ("typescript", br"assert.match(text, /--notes`\s+replaces/i);
assert.match(text, /write messages with `tbd update item`/i);

it();
", (3, 0, 1)),
        ];
        for (language, source, expected) in cases {
            for split in 0..=source.len() {
                let metrics = count(language, &[&source[..split], &source[split..]]);
                assert_eq!(
                    (metrics.code_lines, metrics.comment_lines, metrics.code_blank_lines),
                    *expected,
                    "{language} split {split}"
                );
            }
        }
    }

    #[test]
    fn python_fstring_state_reuses_persistent_allocation_across_literals() {
        let mut machine =
            CodeMachine::new("python", LINE_WINDOW_BYTES, RecordingSink::default()).expect("py");
        machine.push(b"for item in range(3):\n    first = f\"{item:02d} {f'nested {item}'}\"\n");
        let first_ptr = machine
            .python
            .as_deref()
            .map(std::ptr::from_ref)
            .expect("first f-string allocates persistent state");
        assert!(matches!(machine.state, State::Normal));

        machine.push(b"    second = rf\"raw {item} # not comment\"\n");
        let second_ptr = machine
            .python
            .as_deref()
            .map(std::ptr::from_ref)
            .expect("second f-string reuses persistent state");
        assert_eq!(first_ptr, second_ptr, "CodeMachine should reuse Box<python::FString>");

        machine.push(b"    third = FR'''multi\n# inside\nline {item}'''\n");
        machine.finish_unterminated();
        let third_ptr = machine
            .python
            .as_deref()
            .map(std::ptr::from_ref)
            .expect("third f-string keeps same allocation");
        assert_eq!(first_ptr, third_ptr);
        assert_eq!(
            (
                machine.metrics.code_lines,
                machine.metrics.comment_lines,
                machine.metrics.code_blank_lines,
            ),
            (6, 0, 0)
        );
    }

    #[test]
    fn python_fstring_prefix_cheap_reject_matches_split_windows() {
        let source = b"from mod import func\nreturn r\"# raw\"\na = f'x'\nb = rf\"y\"\nc = Fr'''z'''\nd = RF'w'\nfoo = bar\n";
        let (baseline_lines, baseline_sink) =
            recorded_by_line("python", LINE_WINDOW_BYTES, &[source]);
        for window in [1, 2, 3] {
            for split in 0..=source.len() {
                let (lines, sink) =
                    recorded_by_line("python", window, &[&source[..split], &source[split..]]);
                assert_eq!(lines, baseline_lines, "window {window} split {split}");
                assert_eq!(sink, baseline_sink, "window {window} split {split}");
            }
        }
    }

    #[test]
    fn scan_piece_coalesces_adjacent_fragments_with_identical_context() {
        #[derive(Default)]
        struct CountingSink {
            calls: usize,
            recording: RecordingSink,
        }

        impl ClassifierSink for CountingSink {
            const ENABLED: bool = true;

            fn fragment(&mut self, context: LexicalContext, bytes: &[u8]) {
                self.calls += 1;
                self.recording.fragment(context, bytes);
            }

            fn context_lost(&mut self) {
                self.recording.context_lost();
            }

            fn python_boundary(&mut self, boundary: python::Boundary, width: usize) {
                self.recording.python_boundary(boundary, width);
            }

            fn python_newline(&mut self, mode: python::NewlineMode) {
                self.recording.python_newline(mode);
            }
        }

        let source = b"let alpha = \"hello world\"; // trailing comment\n";
        let mut machine =
            CodeMachine::new("rust", LINE_WINDOW_BYTES, CountingSink::default()).expect("rust");
        machine.push(source);
        machine.finish_unterminated();
        assert_eq!(machine.sink.recording.source, source);
        // Contiguous runs in this single line:
        // Code("let"), Ws(" "), Code("alpha"), Ws(" "), Code("="), Ws(" "),
        // String("\"hello world\""), Code(";"), Ws(" "), Comment("// trailing comment"),
        // LineEnding("\n") -> 11 calls rather than one per byte (47).
        assert_eq!(machine.sink.calls, 11, "fragments should flush only on context transitions");
        assert_eq!(machine.sink.recording.fragments.len(), 11);

        let py_source = b"value = f\"hello {name}\" # done\n";
        let mut py_machine =
            CodeMachine::new("python", LINE_WINDOW_BYTES, CountingSink::default()).expect("py");
        py_machine.push(py_source);
        py_machine.finish_unterminated();
        let (_, expected) = recorded_by_line("python", LINE_WINDOW_BYTES, &[py_source]);
        assert_eq!(py_machine.sink.recording, expected);
        assert!(
            py_machine.sink.calls < py_source.len() / 2,
            "python fragments should coalesce across runs (got {} calls for {} bytes)",
            py_machine.sink.calls,
            py_source.len()
        );
    }

    #[test]
    fn swar_find_line_break_matches_byte_scan_at_every_offset() {
        for len in 0..=32 {
            // Fill with bytes adjacent to 0x0a/0x0d and high-bit variants to catch SWAR borrows.
            let base: Vec<u8> =
                (0..len).map(|i| [0x09, 0x0b, 0x0c, 0x0e, 0x8a, 0x8d, 0x00, 0xff][i % 8]).collect();
            assert_eq!(find_line_break(&base), None, "false positive for len={len}");
            for pos in 0..len {
                for target in *b"\n\r" {
                    let mut buf = base.clone();
                    buf[pos] = target;
                    assert_eq!(
                        find_line_break(&buf),
                        Some(pos),
                        "len={len} pos={pos} target={target:#x}"
                    );
                }
            }
            // Multi-target same-lane pairs (CRLF, LFCR, and borrow-adjacent lanes).
            for pos in 0..len.saturating_sub(1) {
                for pair in [*b"\r\n", *b"\n\r", [0x0a, 0x0b], [0x0b, 0x0a], [0x0d, 0x0c]] {
                    let mut buf = base.clone();
                    buf[pos] = pair[0];
                    buf[pos + 1] = pair[1];
                    let expected = buf.iter().position(|b| matches!(b, b'\n' | b'\r'));
                    assert_eq!(
                        find_line_break(&buf),
                        expected,
                        "multi len={len} pos={pos} pair={pair:x?}"
                    );
                }
            }
        }
    }
}
