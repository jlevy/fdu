//! Standalone fixture probe, deliberately outside the fdu engine and Cargo workspace.
//!
//! Build with `rustc --edition=2024 -D warnings` and compare with
//! `node explorations/code-structure/test_typescript_scanner.mjs OXC_PACKAGE BINARY`.
//! The test runner also runs the original TypeScript oracle assertions.
//!
//! This is a bounded lexical experiment, not a TSX parser or a proposed token API.
//! It recognizes top-level named function signatures, implementations and generators, and single-name
//! const/let generic arrows with the unambiguous TSX prefix `<Name,>(...) =>`, with
//! optional named `export` (no `default`, `async` or ambient modifiers).
//! Overloads group only adjacent equal names, ending at an implementation or another
//! statement. Names are raw UTF-8 words with ASCII separators (no identifier escapes
//! or Unicode identifier/whitespace validation).
//! It emits regex, division, JSX-text and template-raw byte spans. JSX is limited to
//! flat, paired, attribute-free elements with text only; other JSX fails explicitly.
//! Slash context covers expression positions, ordinary/control parentheses and block
//! endings, not the full ECMAScript grammar (ASI and contextual keywords are missing).
//! Type syntax beyond the tested headers, nested declarations, destructuring, methods,
//! decorators, comments as docs and imports are not extracted. Success means the
//! bounded lexical probe finished, not that the source is valid TypeScript.
//! Function expressions and nested `function` declarations fail explicitly: their
//! body endings need a declaration-versus-expression distinction this probe lacks.
//! Keyword-like words after `.` and explicit object-literal keys followed by `:`
//! are names. Only keyword-like keys need lookahead, which skips ASCII whitespace/
//! comments within `MAX_LOOKAHEAD`; ordinary-key trivia remains streamed without it.
//! `function` in shorthand keys or object methods remains unsupported.
//!
//! Input and output stream. Retained state is a 4096-byte input buffer, bounded
//! lookahead/word buffers, one pending declaration and at most `MAX_NESTING` frames.
//! Text, comments, regex bodies and template quasis are never accumulated. On a cap,
//! unsupported JSX or lexical truncation, exit 2 without the terminal complete event.

use std::collections::VecDeque;
use std::fmt::Write as _;
use std::io::{self, BufReader, Read, Write};

const MAX_NESTING: usize = 32;
const MAX_WORD_BYTES: usize = 128;
const MAX_LOOKAHEAD: usize = MAX_WORD_BYTES + 4;
const MAX_HEADER_TOKENS: usize = 128;
const READ_BUFFER_BYTES: usize = 4096;

type Result<T> = std::result::Result<T, String>;

struct Input<R> {
    reader: R,
    ahead: VecDeque<u8>,
    offset: usize,
}

impl<R: Read> Input<R> {
    fn peek(&mut self, index: usize) -> Result<Option<u8>> {
        if index >= MAX_LOOKAHEAD {
            return Err("lookahead cap exceeded".into());
        }
        while self.ahead.len() <= index {
            let mut byte = [0];
            match self.reader.read(&mut byte) {
                Ok(0) => return Ok(None),
                Ok(_) => self.ahead.push_back(byte[0]),
                Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
                Err(error) => return Err(error.to_string()),
            }
        }
        Ok(self.ahead.get(index).copied())
    }

    fn take(&mut self) -> Result<Option<u8>> {
        self.peek(0)?;
        let byte = self.ahead.pop_front();
        if byte.is_some() {
            self.offset = self.offset.checked_add(1).ok_or("byte offset overflow")?;
        }
        Ok(byte)
    }

    fn required(&mut self, context: &str) -> Result<u8> {
        self.take()?.ok_or_else(|| format!("unterminated {context}"))
    }

    fn next_significant(&mut self) -> Result<Option<u8>> {
        let mut index = 0;
        loop {
            match self.peek(index)? {
                Some(byte) if byte.is_ascii_whitespace() => index += 1,
                Some(b'/') if self.peek(index + 1)? == Some(b'/') => {
                    index += 2;
                    while self.peek(index)?.is_some_and(|byte| !matches!(byte, b'\r' | b'\n')) {
                        index += 1;
                    }
                }
                Some(b'/') if self.peek(index + 1)? == Some(b'*') => {
                    index += 2;
                    loop {
                        match self.peek(index)? {
                            Some(b'*') if self.peek(index + 1)? == Some(b'/') => {
                                index += 2;
                                break;
                            }
                            Some(_) => index += 1,
                            None => {
                                return Err("unterminated block comment in key lookahead".into());
                            }
                        }
                    }
                }
                byte => return Ok(byte),
            }
        }
    }
}

#[derive(Clone, Debug)]
struct Token {
    text: String,
    start: usize,
    end: usize,
    depth: usize,
    word: bool,
}

#[derive(Clone, Copy)]
enum Frame {
    Parenthesis { control: bool },
    Bracket,
    Brace { block: bool },
    Template,
    Interpolation,
}

struct Probe<R, W> {
    input: Input<R>,
    output: W,
    frames: Vec<Frame>,
    expression: bool,
    control: bool,
    block_next: bool,
    previous: String,
    declarations: Declarations,
}

fn word_start(byte: u8) -> bool {
    byte.is_ascii_alphabetic() || byte == b'_' || byte == b'$' || byte >= 128
}

fn word_byte(byte: u8) -> bool {
    word_start(byte) || byte.is_ascii_digit()
}

fn json_string(value: &str) -> String {
    let mut result = String::from("\"");
    for character in value.chars() {
        match character {
            '"' => result.push_str("\\\""),
            '\\' => result.push_str("\\\\"),
            '\u{0}'..='\u{1f}' => {
                write!(result, "\\u{:04x}", u32::from(character))
                    .expect("String writes cannot fail");
            }
            character => result.push(character),
        }
    }
    result.push('"');
    result
}

fn span(output: &mut impl Write, kind: &str, start: usize, end: usize) -> Result<()> {
    writeln!(output, "{{\"kind\":\"{kind}\",\"start\":{start},\"end\":{end}}}")
        .map_err(|error| error.to_string())
}

impl<R: Read, W: Write> Probe<R, W> {
    fn push(&mut self, frame: Frame) -> Result<()> {
        if self.frames.len() == MAX_NESTING {
            return Err("nesting cap exceeded".into());
        }
        self.frames.push(frame);
        Ok(())
    }

    fn word(&mut self) -> Result<String> {
        let mut bytes = Vec::new();
        while self.input.peek(0)?.is_some_and(word_byte) {
            if bytes.len() == MAX_WORD_BYTES {
                return Err("word cap exceeded".into());
            }
            bytes.push(self.input.required("word")?);
        }
        String::from_utf8(bytes).map_err(|_| "invalid UTF-8 word".into())
    }

    fn quoted(&mut self, quote: u8) -> Result<()> {
        loop {
            match self.input.required("string")? {
                b'\\' => {
                    self.input.required("string escape")?;
                }
                byte if byte == quote => return Ok(()),
                b'\n' | b'\r' => return Err("newline in quoted string".into()),
                _ => {}
            }
        }
    }

    fn regex(&mut self, start: usize) -> Result<()> {
        let mut in_class = false;
        loop {
            match self.input.required("regex")? {
                b'\\' => {
                    self.input.required("regex escape")?;
                }
                b'[' => in_class = true,
                b']' => in_class = false,
                b'/' if !in_class => break,
                b'\n' | b'\r' => return Err("newline in regex".into()),
                _ => {}
            }
        }
        while self.input.peek(0)?.is_some_and(|byte| byte.is_ascii_alphabetic()) {
            self.input.take()?;
        }
        span(&mut self.output, "regex", start, self.input.offset)
    }

    // A trailing comma distinguishes this bounded TSX generic prefix from an element.
    fn generic_prefix(&mut self) -> Result<bool> {
        let mut index = 0;
        while self.input.peek(index)?.is_some_and(|byte| byte.is_ascii_whitespace()) {
            index += 1;
        }
        if !self.input.peek(index)?.is_some_and(word_start) {
            return Ok(false);
        }
        while self.input.peek(index)?.is_some_and(word_byte) {
            index += 1;
        }
        while self.input.peek(index)?.is_some_and(|byte| byte.is_ascii_whitespace()) {
            index += 1;
        }
        Ok(self.input.peek(index)? == Some(b','))
    }

    fn jsx(&mut self) -> Result<()> {
        let tag = self.word()?;
        if tag.is_empty() || self.input.required("JSX opening tag")? != b'>' {
            return Err("unsupported JSX: expected an attribute-free paired tag".into());
        }
        let start = self.input.offset;
        loop {
            match self.input.required("JSX text")? {
                b'{' => return Err("unsupported JSX: expression child".into()),
                b'<' => {
                    let end = self.input.offset - 1;
                    if self.input.required("JSX closing tag")? != b'/' {
                        return Err("unsupported JSX: nested element".into());
                    }
                    let closing = self.word()?;
                    if closing != tag || self.input.required("JSX closing tag")? != b'>' {
                        return Err("mismatched JSX closing tag".into());
                    }
                    if start < end {
                        span(&mut self.output, "jsx_text", start, end)?;
                    }
                    return Ok(());
                }
                _ => {}
            }
        }
    }

    fn template(&mut self) -> Result<()> {
        let start = self.input.offset;
        loop {
            match self.input.required("template")? {
                b'\\' => {
                    self.input.required("template escape")?;
                }
                b'`' => {
                    span(&mut self.output, "template_raw", start, self.input.offset - 1)?;
                    self.frames.pop();
                    self.expression = false;
                    return Ok(());
                }
                b'$' if self.input.peek(0)? == Some(b'{') => {
                    span(&mut self.output, "template_raw", start, self.input.offset - 1)?;
                    self.input.take()?;
                    self.push(Frame::Interpolation)?;
                    self.expression = true;
                    return Ok(());
                }
                _ => {}
            }
        }
    }

    fn token(&mut self, token: Token) -> Result<()> {
        self.declarations.accept(&token, &mut self.output)?;
        self.previous = token.text;
        Ok(())
    }

    #[expect(clippy::too_many_lines, reason = "Keep the bounded lexical transitions in one match")]
    fn code(&mut self) -> Result<bool> {
        let start = self.input.offset;
        let depth = self.frames.len();
        let Some(byte) = self.input.take()? else {
            return Ok(false);
        };
        if byte.is_ascii_whitespace() {
            return Ok(true);
        }
        if byte == b'/' && self.input.peek(0)? == Some(b'/') {
            while self.input.take()?.is_some_and(|byte| !matches!(byte, b'\r' | b'\n')) {}
            return Ok(true);
        }
        if byte == b'/' && self.input.peek(0)? == Some(b'*') {
            self.input.take()?;
            loop {
                if self.input.required("block comment")? == b'*'
                    && self.input.peek(0)? == Some(b'/')
                {
                    self.input.take()?;
                    break;
                }
            }
            return Ok(true);
        }
        // Whitespace/comments preserve a pending block; every significant token consumes it.
        let block_next = std::mem::take(&mut self.block_next);
        let text;
        let word = word_start(byte);
        if word || byte.is_ascii_digit() {
            // Put the first byte back so all words share the same bound and UTF-8 path.
            self.input.ahead.push_front(byte);
            self.input.offset -= 1;
            text = self.word()?;
            let control_keyword =
                matches!(text.as_str(), "if" | "while" | "for" | "switch" | "catch" | "with");
            let expression_keyword = matches!(
                text.as_str(),
                "return"
                    | "throw"
                    | "new"
                    | "delete"
                    | "void"
                    | "typeof"
                    | "in"
                    | "instanceof"
                    | "else"
            );
            let block_keyword = matches!(text.as_str(), "else" | "try" | "finally");
            let keyword_like =
                text == "function" || control_keyword || expression_keyword || block_keyword;
            let key_position = matches!(self.frames.last(), Some(Frame::Brace { block: false }))
                && matches!(self.previous.as_str(), "{" | ",");
            let property_name = self.previous == "."
                || (keyword_like && key_position && self.input.next_significant()? == Some(b':'));
            if text == "function" && !property_name && !self.declarations.supports_function(depth) {
                return Err(
                    "unsupported function syntax outside top-level named declaration".into()
                );
            }
            self.control = !property_name && control_keyword;
            self.expression = !property_name && (control_keyword || expression_keyword);
            self.block_next = !property_name && block_keyword;
        } else {
            match byte {
                b'\'' | b'"' => {
                    self.quoted(byte)?;
                    self.expression = false;
                    text = "literal".into();
                }
                b'`' => {
                    self.push(Frame::Template)?;
                    text = "literal".into();
                }
                b'/' if self.expression => {
                    self.regex(start)?;
                    self.expression = false;
                    text = "literal".into();
                }
                b'/' => {
                    if self.input.peek(0)? == Some(b'=') {
                        return Err("unsupported division assignment".into());
                    }
                    span(&mut self.output, "division", start, self.input.offset)?;
                    self.expression = true;
                    text = "/".into();
                }
                b'<' if self.expression && !self.generic_prefix()? => {
                    self.jsx()?;
                    self.expression = false;
                    text = "literal".into();
                }
                b'(' => {
                    self.push(Frame::Parenthesis { control: self.control })?;
                    self.control = false;
                    self.expression = true;
                    self.block_next = false;
                    text = "(".into();
                }
                b')' => {
                    let Some(Frame::Parenthesis { control }) = self.frames.pop() else {
                        return Err("unmatched parenthesis".into());
                    };
                    self.expression = control;
                    self.block_next = true;
                    text = ")".into();
                }
                b'[' => {
                    self.push(Frame::Bracket)?;
                    self.expression = true;
                    text = "[".into();
                }
                b']' => {
                    if !matches!(self.frames.pop(), Some(Frame::Bracket)) {
                        return Err("unmatched bracket".into());
                    }
                    self.expression = false;
                    text = "]".into();
                }
                b'{' => {
                    let block = block_next || !self.expression || self.previous == "=>";
                    self.push(Frame::Brace { block })?;
                    self.expression = true;
                    self.block_next = false;
                    text = "{".into();
                }
                b'}' => {
                    match self.frames.pop() {
                        Some(Frame::Brace { block }) => self.expression = block,
                        Some(Frame::Interpolation) => self.expression = false,
                        _ => return Err("unmatched brace".into()),
                    }
                    self.block_next = false;
                    text = "}".into();
                }
                b'=' if self.input.peek(0)? == Some(b'>') => {
                    self.input.take()?;
                    self.expression = true;
                    text = "=>".into();
                }
                b'.' if self.input.peek(0)? == Some(b'.') && self.input.peek(1)? == Some(b'.') => {
                    self.input.take()?;
                    self.input.take()?;
                    self.expression = true;
                    text = "...".into();
                }
                b'+' | b'-' if self.input.peek(0)? == Some(byte) => {
                    return Err("unsupported increment/decrement slash context".into());
                }
                b'\\' => return Err("unsupported identifier escape".into()),
                _ => {
                    self.expression = byte != b'.';
                    self.block_next = false;
                    text = char::from(byte).to_string();
                }
            }
        }
        self.token(Token { text, start, end: self.input.offset, depth, word })?;
        Ok(true)
    }

    fn run(&mut self) -> Result<()> {
        loop {
            if matches!(self.frames.last(), Some(Frame::Template)) {
                self.template()?;
            } else if !self.code()? {
                break;
            }
        }
        if !self.frames.is_empty() {
            return Err("unterminated nesting".into());
        }
        self.declarations.finish()?;
        writeln!(self.output, "{{\"kind\":\"complete\",\"bytes\":{}}}", self.input.offset)
            .map_err(|error| error.to_string())
    }
}

#[derive(Default)]
enum Statement {
    #[default]
    Start,
    Export,
    FunctionName,
    GeneratorName,
    GeneratorParameters(Token),
    FunctionHeader(Token, usize),
    VariableName,
    VariableEquals(Token),
    GenericArrow {
        name: Token,
        phase: usize,
        tokens: usize,
    },
    Ignore,
}

#[derive(Default)]
struct Declarations {
    statement: Statement,
    overload: Option<(String, usize)>,
}

impl Declarations {
    fn supports_function(&self, depth: usize) -> bool {
        depth == 0 && matches!(self.statement, Statement::Start | Statement::Export)
    }

    #[expect(clippy::too_many_lines, reason = "Keep the small declaration state machine together")]
    fn accept(&mut self, token: &Token, output: &mut impl Write) -> Result<()> {
        // Closing a top-level block starts a new statement. Nested tokens do not.
        if token.text == "}" && token.depth == 1 {
            self.statement = Statement::Start;
            return Ok(());
        }
        let old = std::mem::take(&mut self.statement);
        self.statement = match old {
            Statement::FunctionHeader(name, count) => {
                if count == MAX_HEADER_TOKENS {
                    return Err("declaration header cap exceeded".into());
                }
                if token.depth == 0 && matches!(token.text.as_str(), ";" | "{") {
                    let role = if token.text == ";" { "signature" } else { "implementation" };
                    let group = self
                        .overload
                        .as_ref()
                        .filter(|(previous, _)| previous == &name.text)
                        .map_or(name.start, |(_, start)| *start);
                    writeln!(output, "{{\"kind\":\"function\",\"name\":{},\"start\":{},\"end\":{},\"group\":{group},\"role\":\"{role}\"}}", json_string(&name.text), name.start, name.end)
                        .map_err(|error| error.to_string())?;
                    self.overload =
                        if role == "signature" { Some((name.text, group)) } else { None };
                    if token.text == ";" { Statement::Start } else { Statement::Ignore }
                } else {
                    Statement::FunctionHeader(name, count + 1)
                }
            }
            Statement::GenericArrow { name, phase, tokens } => {
                if tokens == MAX_HEADER_TOKENS {
                    return Err("arrow header cap exceeded".into());
                }
                let next = match (phase, token.text.as_str(), token.depth) {
                    (0, "<", 0) => Some(1),
                    (1, _, 0) if token.text.as_bytes().first().copied().is_some_and(word_start) => {
                        Some(2)
                    }
                    (2, ",", 0) => Some(3),
                    (3, ">", 0) => Some(4),
                    (4, "(", 0) => Some(5),
                    (5, ")", 1) => Some(6),
                    (5, _, depth) if depth > 0 => Some(5),
                    (6, "=>", 0) => {
                        writeln!(
                            output,
                            "{{\"kind\":\"generic_arrow\",\"name\":{},\"start\":{},\"end\":{}}}",
                            json_string(&name.text),
                            name.start,
                            name.end
                        )
                        .map_err(|error| error.to_string())?;
                        None
                    }
                    _ => None,
                };
                match next {
                    Some(phase) => Statement::GenericArrow { name, phase, tokens: tokens + 1 },
                    None => {
                        if token.text == ";" {
                            Statement::Start
                        } else {
                            Statement::Ignore
                        }
                    }
                }
            }
            other if token.depth > 0 => other,
            Statement::Start | Statement::Export => match token.text.as_str() {
                "export" => Statement::Export,
                "function" => Statement::FunctionName,
                "const" | "let" => {
                    self.overload = None;
                    Statement::VariableName
                }
                ";" => {
                    self.overload = None;
                    Statement::Start
                }
                _ => {
                    self.overload = None;
                    Statement::Ignore
                }
            },
            Statement::FunctionName if token.text == "*" => Statement::GeneratorName,
            Statement::FunctionName if token.word => Statement::FunctionHeader(token.clone(), 0),
            Statement::GeneratorName if token.word => Statement::GeneratorParameters(token.clone()),
            Statement::FunctionName | Statement::GeneratorName => {
                return Err("expected named function declaration".into());
            }
            Statement::GeneratorParameters(name) if token.text == "(" => {
                Statement::FunctionHeader(name, 1)
            }
            Statement::GeneratorParameters(_) => {
                return Err("expected generator parameter list".into());
            }
            Statement::VariableName => Statement::VariableEquals(token.clone()),
            Statement::VariableEquals(name) if token.text == "=" => {
                Statement::GenericArrow { name, phase: 0, tokens: 0 }
            }
            Statement::VariableEquals(_) | Statement::Ignore => {
                if token.text == ";" {
                    Statement::Start
                } else {
                    Statement::Ignore
                }
            }
        };
        Ok(())
    }

    fn finish(&self) -> Result<()> {
        if matches!(
            self.statement,
            Statement::FunctionName
                | Statement::GeneratorName
                | Statement::GeneratorParameters(_)
                | Statement::FunctionHeader(..)
                | Statement::VariableName
                | Statement::VariableEquals(_)
        ) {
            Err("unterminated declaration header".into())
        } else {
            Ok(())
        }
    }
}

fn scan(input: impl Read, output: impl Write) -> Result<()> {
    let mut probe = Probe {
        input: Input { reader: input, ahead: VecDeque::new(), offset: 0 },
        output,
        frames: Vec::new(),
        expression: true,
        control: false,
        block_next: true,
        previous: String::new(),
        declarations: Declarations::default(),
    };
    probe.run().map_err(|error| format!("at byte {}: {error}", probe.input.offset))
}

fn main() {
    let input = io::stdin();
    let output = io::stdout();
    if let Err(error) =
        scan(BufReader::with_capacity(READ_BUFFER_BYTES, input.lock()), output.lock())
    {
        eprintln!("TypeScript fixture probe: {error}");
        std::process::exit(2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Fragmented<'a>(&'a [u8]);
    impl Read for Fragmented<'_> {
        fn read(&mut self, target: &mut [u8]) -> io::Result<usize> {
            // Force every UTF-8, comment, JSX and interpolation delimiter across reads.
            let length = target.len().min(self.0.len()).min(1);
            target[..length].copy_from_slice(&self.0[..length]);
            self.0 = &self.0[length..];
            Ok(length)
        }
    }

    #[test]
    fn fixture_is_identical_across_one_byte_reads() {
        let source = include_bytes!("fixtures/oracle.tsx");
        let mut buffered = Vec::new();
        scan(&source[..], &mut buffered).expect("fixture scans");
        let mut fragmented = Vec::new();
        scan(Fragmented(source), &mut fragmented).expect("fragmented fixture scans");
        assert_eq!(buffered, fragmented);
        let output = String::from_utf8(buffered).expect("JSON UTF-8");
        assert_eq!(output.matches("\"kind\":\"function\"").count(), 3);
        assert_eq!(output.matches("\"kind\":\"generic_arrow\"").count(), 1);
        assert_eq!(output.matches("\"kind\":\"template_raw\"").count(), 4);
        assert!(output.lines().last().expect("terminal record").contains("complete"));
    }

    #[test]
    fn empty_jsx_element_has_no_text_event() {
        let source = b"const empty = <div></div>;";
        let mut output = Vec::new();
        scan(source.as_slice(), &mut output).expect("empty JSX scans");
        assert_eq!(
            String::from_utf8(output).expect("JSON UTF-8"),
            format!("{{\"kind\":\"complete\",\"bytes\":{}}}\n", source.len()),
        );
    }

    #[test]
    fn property_names_and_trivia_survive_one_byte_reads() {
        let source = b"const x = { function /*c*/ : 1, nested: { function //x\r : 2 } }; const divided = x. /*m*/ function() / 2;";
        let mut buffered = Vec::new();
        scan(source.as_slice(), &mut buffered).expect("property names scan");
        let mut fragmented = Vec::new();
        scan(Fragmented(source), &mut fragmented).expect("fragmented property names scan");
        assert_eq!(buffered, fragmented);
        let output = String::from_utf8(buffered).expect("JSON UTF-8");
        assert_eq!(output.lines().count(), 2);
        assert!(output.lines().next().expect("division event").contains("division"));
    }

    #[test]
    fn large_template_payload_streams_without_a_text_buffer_or_file_cap() {
        let prefix = b"const text = `";
        let payload_bytes = 1_000_000;
        let input =
            prefix.as_slice().chain(io::repeat(b'x').take(payload_bytes)).chain(b"`;".as_slice());
        let mut output = Vec::new();
        scan(input, &mut output).expect("large template scans");
        let start = prefix.len();
        let end = start + usize::try_from(payload_bytes).expect("small fixture length");
        assert_eq!(
            String::from_utf8(output).expect("JSON UTF-8"),
            format!(
                "{{\"kind\":\"template_raw\",\"start\":{start},\"end\":{end}}}\n{{\"kind\":\"complete\",\"bytes\":{}}}\n",
                end + 2
            ),
        );
    }

    #[test]
    fn lexical_failures_and_caps_do_not_emit_complete() {
        let failures = [
            "const x = <div>{x}</div>;".to_string(),
            "const x = <div><b>x</b></div>;".to_string(),
            "const x = <div id='x'>x</div>;".to_string(),
            "const x = <div>x</span>;".to_string(),
            "const x = `unterminated ${1".to_string(),
            "const x = /unterminated".to_string(),
            "/* unterminated".to_string(),
            "function unfinished(".to_string(),
            "const expression = function () {} / 2 / 3;".to_string(),
            "const expression = function named() {} / 2 / 3;".to_string(),
            "function outer() { function inner() {} }".to_string(),
            "const x = { function: function () {} };".to_string(),
            "const x = { ...function () {} };".to_string(),
            "const x = { function() {} };".to_string(),
            format!("const x = {{ function{}: 1 }};", " ".repeat(MAX_LOOKAHEAD)),
            format!("{}1{};", "(".repeat(MAX_NESTING + 1), ")".repeat(MAX_NESTING + 1)),
            format!("const arrow = <{}T,>(value: T) => value;", " ".repeat(MAX_LOOKAHEAD)),
            format!("const {} = 1;", "x".repeat(MAX_WORD_BYTES + 1)),
            format!("function f({}) {{}}", "x,".repeat(MAX_HEADER_TOKENS)),
        ];
        for source in failures {
            let mut output = Vec::new();
            assert!(scan(source.as_bytes(), &mut output).is_err(), "{source}");
            assert!(!String::from_utf8(output).expect("JSON UTF-8").contains("complete"));
        }
    }
}
