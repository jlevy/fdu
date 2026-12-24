//! Fused streaming admission, line, word, paragraph, and logical-word statistics.

use super::MetricValues;

/// SWAR 8-byte-at-a-time NUL scan (zero dependencies, safe Rust).
#[inline]
pub(crate) fn has_nul_byte(bytes: &[u8]) -> bool {
    const LO: u64 = 0x0101_0101_0101_0101;
    const HI: u64 = 0x8080_8080_8080_8080;
    let (chunks, remainder) = bytes.as_chunks::<8>();
    for &chunk in chunks {
        let word = u64::from_ne_bytes(chunk);
        if (word.wrapping_sub(LO) & !word & HI) != 0 {
            return true;
        }
    }
    remainder.contains(&0)
}

/// Outcome of the basic text-admission pass.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TextAdmission {
    /// Valid UTF-8 without a NUL byte.
    Accepted(MetricValues),
    /// A NUL byte appeared anywhere in the stream.
    Binary,
    /// The byte stream was not valid UTF-8.
    InvalidUtf8,
}

/// Stateful fused counter that accepts arbitrary byte chunks.
#[derive(Debug, Default)]
#[allow(clippy::struct_excessive_bools)]
pub struct BasicAccumulator {
    metrics: MetricValues,
    utf8_carry: Vec<u8>,
    collect_logical: bool,
    binary: bool,
    invalid_utf8: bool,
    first_character: bool,
    current_line_exists: bool,
    current_line_nonblank: bool,
    previous_cr: bool,
    raw_word_open: bool,
    nonwide_word_open: bool,
    paragraph_open: bool,
}

impl BasicAccumulator {
    /// Create an empty streaming counter.
    pub fn new() -> Self {
        Self::with_logical_metrics(false)
    }

    /// Select the optional logical-word and paragraph collectors.
    pub(crate) fn with_logical_metrics(collect_logical: bool) -> Self {
        Self { collect_logical, first_character: true, ..Self::default() }
    }

    /// Whether admission has already failed (binary NUL byte or invalid UTF-8).
    #[inline]
    pub(crate) const fn is_rejected(&self) -> bool {
        self.binary || self.invalid_utf8
    }

    /// Consume another byte chunk.
    pub fn push(&mut self, chunk: &[u8]) {
        if self.binary || self.invalid_utf8 {
            return;
        }
        if has_nul_byte(chunk) {
            self.binary = true;
            self.utf8_carry.clear();
            return;
        }
        if self.utf8_carry.is_empty() {
            self.push_utf8(chunk);
            return;
        }

        let mut joined = Vec::with_capacity(self.utf8_carry.len() + chunk.len());
        joined.extend_from_slice(&self.utf8_carry);
        joined.extend_from_slice(chunk);
        self.utf8_carry.clear();
        self.push_utf8(&joined);
    }

    /// Consume text already proven to be valid NUL-free UTF-8 (for example, events from a
    /// Markdown parser running over an admitted UTF-8 document).
    #[inline]
    pub(crate) fn push_admitted_str(&mut self, text: &str) {
        debug_assert!(self.utf8_carry.is_empty() && !self.binary && !self.invalid_utf8);
        debug_assert!(!has_nul_byte(text.as_bytes()));
        self.push_text(text);
    }

    fn push_utf8(&mut self, bytes: &[u8]) {
        match std::str::from_utf8(bytes) {
            Ok(text) => self.push_text(text),
            Err(error) => {
                let valid = error.valid_up_to();
                if let Ok(text) = std::str::from_utf8(&bytes[..valid]) {
                    self.push_text(text);
                }
                if error.error_len().is_some() {
                    self.invalid_utf8 = true;
                } else {
                    self.utf8_carry.extend_from_slice(&bytes[valid..]);
                }
            }
        }
    }

    /// Finish the stream, accounting for an unterminated final line and word.
    pub fn finish(mut self) -> TextAdmission {
        if self.binary {
            return TextAdmission::Binary;
        }
        if self.invalid_utf8 || !self.utf8_carry.is_empty() {
            return TextAdmission::InvalidUtf8;
        }
        if self.current_line_exists {
            self.finish_line();
        }
        if self.raw_word_open {
            self.metrics.raw_words = self.metrics.raw_words.saturating_add(1);
        }
        TextAdmission::Accepted(self.metrics)
    }

    fn push_text(&mut self, text: &str) {
        if text.is_empty() {
            return;
        }
        if self.collect_logical {
            self.push_text_inner::<true>(text);
        } else {
            self.push_text_inner::<false>(text);
        }
    }

    fn push_text_inner<const LOGICAL: bool>(&mut self, mut text: &str) {
        if self.first_character {
            self.first_character = false;
            if let Some(rest) = text.strip_prefix('\u{feff}') {
                text = rest;
                if text.is_empty() {
                    return;
                }
            }
        }

        let bytes = text.as_bytes();
        let mut i = 0usize;
        if self.previous_cr {
            self.previous_cr = false;
            if bytes[0] == b'\n' {
                i = 1;
            }
        }

        let mut physical_lines = self.metrics.physical_lines;
        let mut nonblank_lines = self.metrics.nonblank_lines;
        let mut blank_lines = self.metrics.blank_lines;
        let mut raw_words = self.metrics.raw_words;
        let mut paragraphs = self.metrics.paragraphs;
        let mut wide_chars = self.metrics.logical_word_stats.wide_chars;
        let mut nonwide_chars = self.metrics.logical_word_stats.nonwide_chars;
        let mut nonwide_tokens = self.metrics.logical_word_stats.nonwide_tokens;

        let mut current_line_exists = self.current_line_exists;
        let mut current_line_nonblank = self.current_line_nonblank;
        let mut raw_word_open = self.raw_word_open;
        let mut nonwide_word_open = self.nonwide_word_open;
        let mut paragraph_open = self.paragraph_open;
        let mut previous_cr = false;

        let len = bytes.len();
        while i < len {
            let b = bytes[i];
            if b < 0x80 {
                if b == b'\n' {
                    if raw_word_open {
                        raw_words = raw_words.saturating_add(1);
                        raw_word_open = false;
                    }
                    physical_lines = physical_lines.saturating_add(1);
                    if current_line_nonblank {
                        nonblank_lines = nonblank_lines.saturating_add(1);
                        if LOGICAL && !paragraph_open {
                            paragraphs = paragraphs.saturating_add(1);
                            paragraph_open = true;
                        }
                    } else {
                        blank_lines = blank_lines.saturating_add(1);
                        if LOGICAL {
                            paragraph_open = false;
                        }
                    }
                    current_line_exists = false;
                    current_line_nonblank = false;
                    nonwide_word_open = false;
                    i += 1;
                } else if b == b'\r' {
                    if raw_word_open {
                        raw_words = raw_words.saturating_add(1);
                        raw_word_open = false;
                    }
                    physical_lines = physical_lines.saturating_add(1);
                    if current_line_nonblank {
                        nonblank_lines = nonblank_lines.saturating_add(1);
                        if LOGICAL && !paragraph_open {
                            paragraphs = paragraphs.saturating_add(1);
                            paragraph_open = true;
                        }
                    } else {
                        blank_lines = blank_lines.saturating_add(1);
                        if LOGICAL {
                            paragraph_open = false;
                        }
                    }
                    current_line_exists = false;
                    current_line_nonblank = false;
                    nonwide_word_open = false;
                    i += 1;
                    if i < len {
                        if bytes[i] == b'\n' {
                            i += 1;
                        }
                    } else {
                        previous_cr = true;
                    }
                } else if b == b' ' || b == b'\t' || b == 0x0b || b == 0x0c {
                    current_line_exists = true;
                    if raw_word_open {
                        raw_words = raw_words.saturating_add(1);
                        raw_word_open = false;
                    }
                    nonwide_word_open = false;
                    i += 1;
                    while i < len {
                        let next = bytes[i];
                        if next == b' ' || next == b'\t' || next == 0x0b || next == 0x0c {
                            i += 1;
                        } else {
                            break;
                        }
                    }
                } else {
                    // Contiguous non-whitespace ASCII run: never wide (< 0x1100), never whitespace.
                    let start = i;
                    i += 1;
                    while i < len {
                        let next = bytes[i];
                        if (next > b' ' && next < 0x80)
                            || (next < b' ' && !(0x09..=0x0d).contains(&next))
                        {
                            i += 1;
                        } else {
                            break;
                        }
                    }
                    current_line_exists = true;
                    current_line_nonblank = true;
                    raw_word_open = true;
                    if LOGICAL {
                        let run = u64::try_from(i - start).unwrap_or(u64::MAX);
                        nonwide_chars = nonwide_chars.saturating_add(run);
                        if !nonwide_word_open {
                            nonwide_tokens = nonwide_tokens.saturating_add(1);
                            nonwide_word_open = true;
                        }
                    }
                }
            } else {
                let character = text[i..].chars().next().expect("valid UTF-8 slice");
                i += character.len_utf8();
                current_line_exists = true;
                if is_content_whitespace(character) {
                    if raw_word_open {
                        raw_words = raw_words.saturating_add(1);
                        raw_word_open = false;
                    }
                    nonwide_word_open = false;
                } else {
                    current_line_nonblank = true;
                    raw_word_open = true;
                    if LOGICAL {
                        if is_wide(character) {
                            wide_chars = wide_chars.saturating_add(1);
                            nonwide_word_open = false;
                        } else {
                            nonwide_chars = nonwide_chars.saturating_add(1);
                            if !nonwide_word_open {
                                nonwide_tokens = nonwide_tokens.saturating_add(1);
                                nonwide_word_open = true;
                            }
                        }
                    }
                }
            }
        }

        self.metrics.physical_lines = physical_lines;
        self.metrics.nonblank_lines = nonblank_lines;
        self.metrics.blank_lines = blank_lines;
        self.metrics.raw_words = raw_words;
        self.metrics.paragraphs = paragraphs;
        self.metrics.logical_word_stats.wide_chars = wide_chars;
        self.metrics.logical_word_stats.nonwide_chars = nonwide_chars;
        self.metrics.logical_word_stats.nonwide_tokens = nonwide_tokens;
        self.current_line_exists = current_line_exists;
        self.current_line_nonblank = current_line_nonblank;
        self.raw_word_open = raw_word_open;
        self.nonwide_word_open = nonwide_word_open;
        self.paragraph_open = paragraph_open;
        self.previous_cr = previous_cr;
    }

    fn finish_line(&mut self) {
        if self.raw_word_open {
            self.metrics.raw_words = self.metrics.raw_words.saturating_add(1);
            self.raw_word_open = false;
        }
        self.metrics.physical_lines = self.metrics.physical_lines.saturating_add(1);
        if self.current_line_nonblank {
            self.metrics.nonblank_lines = self.metrics.nonblank_lines.saturating_add(1);
            if self.collect_logical && !self.paragraph_open {
                self.metrics.paragraphs = self.metrics.paragraphs.saturating_add(1);
                self.paragraph_open = true;
            }
        } else {
            self.metrics.blank_lines = self.metrics.blank_lines.saturating_add(1);
            if self.collect_logical {
                self.paragraph_open = false;
            }
        }
        self.current_line_exists = false;
        self.current_line_nonblank = false;
        self.nonwide_word_open = false;
    }
}

pub(super) fn is_content_whitespace(character: char) -> bool {
    matches!(
        character,
        '\u{0009}'..='\u{000d}'
            | '\u{0020}'
            | '\u{0085}'
            | '\u{00a0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200a}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202f}'
            | '\u{205f}'
            | '\u{3000}'
    )
}

fn is_wide(character: char) -> bool {
    matches!(
        character as u32,
        0x1100..=0x115f
            | 0x2329..=0x232a
            | 0x2e80..=0xa4cf
            | 0xac00..=0xd7a3
            | 0xf900..=0xfaff
            | 0xfe10..=0xfe19
            | 0xfe30..=0xfe6f
            | 0xff00..=0xff60
            | 0xffe0..=0xffe6
            | 0x1f300..=0x1faff
            | 0x20000..=0x3fffd
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn accepted(chunks: &[&[u8]]) -> MetricValues {
        let mut accumulator = BasicAccumulator::with_logical_metrics(true);
        for chunk in chunks {
            accumulator.push(chunk);
        }
        match accumulator.finish() {
            TextAdmission::Accepted(metrics) => metrics,
            other => panic!("expected accepted text, got {other:?}"),
        }
    }

    #[test]
    fn line_endings_and_terminal_boundaries_have_one_contract() {
        for input in ["a\nb\n", "a\r\nb\r\n", "a\rb\r", "a\r\nb\rc\n"] {
            let metrics = accepted(&[input.as_bytes()]);
            let expected = if input.contains('c') { 3 } else { 2 };
            assert_eq!(metrics.physical_lines, expected, "{input:?}");
            assert_eq!(metrics.nonblank_lines, expected, "{input:?}");
            assert_eq!(metrics.blank_lines, 0, "{input:?}");
        }
        assert_eq!(accepted(&[b""]).physical_lines, 0);
        assert_eq!(accepted(&[b"one line"]).physical_lines, 1);
        assert_eq!(accepted(&[b"one line\n"]).physical_lines, 1);
        assert_eq!(accepted(&[b"\n"]).blank_lines, 1);
        assert_eq!(accepted(&["\u{feff}".as_bytes()]).physical_lines, 0);
        assert_eq!(accepted(&["\u{feff}\n".as_bytes()]).blank_lines, 1);
    }

    #[test]
    fn every_chunk_boundary_matches_the_one_chunk_result() {
        let input = "\u{feff}alpha\r\n\u{3000}\r中文 beta\nlast".as_bytes();
        let expected = accepted(&[input]);
        for split in 0..=input.len() {
            assert_eq!(accepted(&[&input[..split], &input[split..]]), expected, "split {split}");
        }
        for first in 0..=input.len() {
            for second in first..=input.len() {
                assert_eq!(
                    accepted(&[&input[..first], &input[first..second], &input[second..]]),
                    expected,
                    "splits {first}, {second}"
                );
            }
        }
    }

    #[test]
    fn unicode_whitespace_words_paragraphs_and_logical_stats_are_additive() {
        let metrics = accepted(&["one two\n\n中文\u{3000}longtoken\n".as_bytes()]);
        assert_eq!(metrics.physical_lines, 3);
        assert_eq!(metrics.blank_lines, 1);
        assert_eq!(metrics.nonblank_lines, 2);
        assert_eq!(metrics.raw_words, 4);
        assert_eq!(metrics.paragraphs, 2);
        assert_eq!(
            metrics.logical_word_stats,
            super::super::LogicalWordStats { wide_chars: 2, nonwide_tokens: 3, nonwide_chars: 15 }
        );
    }

    #[test]
    fn analyzer_v1_pins_the_unicode_white_space_table() {
        let white_space = [
            '\u{0009}', '\u{000a}', '\u{000b}', '\u{000c}', '\u{000d}', '\u{0020}', '\u{0085}',
            '\u{00a0}', '\u{1680}', '\u{2000}', '\u{2001}', '\u{2002}', '\u{2003}', '\u{2004}',
            '\u{2005}', '\u{2006}', '\u{2007}', '\u{2008}', '\u{2009}', '\u{200a}', '\u{2028}',
            '\u{2029}', '\u{202f}', '\u{205f}', '\u{3000}',
        ];
        assert!(white_space.into_iter().all(is_content_whitespace));
        for non_whitespace in ['\u{0008}', '\u{200b}', '\u{2060}', '\u{feff}'] {
            assert!(!is_content_whitespace(non_whitespace), "{non_whitespace:?}");
        }
    }

    #[test]
    fn early_or_late_nul_and_invalid_utf8_discard_provisional_metrics() {
        let mut early = BasicAccumulator::new();
        early.push(b"\0text");
        assert_eq!(early.finish(), TextAdmission::Binary);

        let mut late = BasicAccumulator::new();
        late.push(b"valid\nlines\n");
        late.push(b"late\0binary");
        assert_eq!(late.finish(), TextAdmission::Binary);

        let mut invalid = BasicAccumulator::new();
        invalid.push(&[b'a', 0xff]);
        assert_eq!(invalid.finish(), TextAdmission::InvalidUtf8);
    }

    #[test]
    fn basic_mode_keeps_raw_words_but_omits_deeper_document_metrics() {
        let mut accumulator = BasicAccumulator::new();
        accumulator.push(b"one two\n\nthree\n");
        let TextAdmission::Accepted(metrics) = accumulator.finish() else {
            panic!("expected accepted text");
        };
        assert_eq!(metrics.raw_words, 3);
        assert_eq!(metrics.paragraphs, 0);
        assert_eq!(metrics.logical_word_stats, super::super::LogicalWordStats::default());
    }

    #[test]
    fn swar_nul_scan_and_byte_fast_path_match_char_reference_across_chunk_splits() {
        // Reference char-by-char implementation matching the original BasicAccumulator logic.
        fn reference(chunks: &[&[u8]], collect_logical: bool) -> TextAdmission {
            let mut joined = Vec::new();
            for c in chunks {
                joined.extend_from_slice(c);
            }
            if joined.contains(&0) {
                return TextAdmission::Binary;
            }
            let Ok(text) = std::str::from_utf8(&joined) else {
                return TextAdmission::InvalidUtf8;
            };
            let mut metrics = MetricValues::default();
            let (mut first, mut prev_cr, mut line_exists, mut line_nonblank) =
                (true, false, false, false);
            let (mut raw_open, mut nonwide_open, mut para_open) = (false, false, false);
            let finish_line = |metrics: &mut MetricValues,
                               raw_open: &mut bool,
                               line_exists: &mut bool,
                               line_nonblank: &mut bool,
                               nonwide_open: &mut bool,
                               para_open: &mut bool| {
                if *raw_open {
                    metrics.raw_words += 1;
                    *raw_open = false;
                }
                metrics.physical_lines += 1;
                if *line_nonblank {
                    metrics.nonblank_lines += 1;
                    if collect_logical && !*para_open {
                        metrics.paragraphs += 1;
                        *para_open = true;
                    }
                } else {
                    metrics.blank_lines += 1;
                    if collect_logical {
                        *para_open = false;
                    }
                }
                *line_exists = false;
                *line_nonblank = false;
                *nonwide_open = false;
            };
            for ch in text.chars() {
                if first {
                    first = false;
                    if ch == '\u{feff}' {
                        continue;
                    }
                }
                if prev_cr {
                    prev_cr = false;
                    if ch == '\n' {
                        continue;
                    }
                }
                match ch {
                    '\r' => {
                        line_exists = true;
                        finish_line(
                            &mut metrics,
                            &mut raw_open,
                            &mut line_exists,
                            &mut line_nonblank,
                            &mut nonwide_open,
                            &mut para_open,
                        );
                        prev_cr = true;
                    }
                    '\n' => {
                        line_exists = true;
                        finish_line(
                            &mut metrics,
                            &mut raw_open,
                            &mut line_exists,
                            &mut line_nonblank,
                            &mut nonwide_open,
                            &mut para_open,
                        );
                    }
                    _ => {
                        line_exists = true;
                        if is_content_whitespace(ch) {
                            if raw_open {
                                metrics.raw_words += 1;
                                raw_open = false;
                            }
                            nonwide_open = false;
                        } else {
                            line_nonblank = true;
                            raw_open = true;
                            if collect_logical {
                                if is_wide(ch) {
                                    metrics.logical_word_stats.wide_chars += 1;
                                    nonwide_open = false;
                                } else {
                                    metrics.logical_word_stats.nonwide_chars += 1;
                                    if !nonwide_open {
                                        metrics.logical_word_stats.nonwide_tokens += 1;
                                        nonwide_open = true;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            if line_exists {
                finish_line(
                    &mut metrics,
                    &mut raw_open,
                    &mut line_exists,
                    &mut line_nonblank,
                    &mut nonwide_open,
                    &mut para_open,
                );
            }
            if raw_open {
                metrics.raw_words += 1;
            }
            TextAdmission::Accepted(metrics)
        }

        for len in 0..=32 {
            let mut buf = vec![0x81_u8; len];
            assert!(!has_nul_byte(&buf));
            for pos in 0..len {
                buf[pos] = 0;
                assert!(has_nul_byte(&buf), "len={len} pos={pos}");
                buf[pos] = 0x01;
                assert!(!has_nul_byte(&buf), "len={len} pos={pos}");
            }
        }

        let samples = [
            "\u{feff}hello  world\r\n\r\n\tfoo\x0bbar\x0cbaz\rqux\n中文\u{3000}café\u{00a0}end",
            "\u{feff}\n",
            "\r\n\r\n\r",
            "   \t  \n\u{2028}word\u{0085}two\x01ctrl",
        ];
        for sample in samples {
            let bytes = sample.as_bytes();
            for step in [1, 2, 3, 5, 11, bytes.len().max(1)] {
                let chunks: Vec<&[u8]> = bytes.chunks(step).collect();
                for logical in [false, true] {
                    let mut acc = BasicAccumulator::with_logical_metrics(logical);
                    for c in &chunks {
                        acc.push(c);
                    }
                    assert_eq!(
                        acc.finish(),
                        reference(&chunks, logical),
                        "mismatch for step={step} logical={logical} sample={sample:?}"
                    );
                }
            }
        }
    }
}
