//! String policies shared by the JSON and YAML sinks.

use std::fmt;

/// Case-insensitive check for YAML 1.1 reserved booleans, null, and float words without
/// allocating a lowercased `String` on every emitted scalar.
fn is_yaml11_reserved(value: &str) -> bool {
    if value.len() > 5 {
        return false;
    }
    value.eq_ignore_ascii_case("true")
        || value.eq_ignore_ascii_case("false")
        || value.eq_ignore_ascii_case("null")
        || value.eq_ignore_ascii_case("yes")
        || value.eq_ignore_ascii_case("no")
        || value.eq_ignore_ascii_case("on")
        || value.eq_ignore_ascii_case("off")
        || value.eq_ignore_ascii_case("y")
        || value.eq_ignore_ascii_case("n")
        || value == "~"
        || value.eq_ignore_ascii_case(".inf")
        || value.eq_ignore_ascii_case(".nan")
}

/// Whether YAML 1.1 and 1.2 both resolve `value` as the same string.
pub(crate) fn is_plain_safe(value: &str) -> bool {
    let bytes = value.as_bytes();
    let Some(&first) = bytes.first() else {
        return false;
    };
    if first.is_ascii_digit() || matches!(first, b'-' | b'+') {
        return false;
    }
    if first == b'.'
        && !value.starts_with("./")
        && !value.starts_with("../")
        && !bytes.get(1).is_some_and(u8::is_ascii_alphabetic)
    {
        return false;
    }
    bytes
        .iter()
        .all(|&b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'/' | b'-' | b'+'))
        && !is_yaml11_reserved(value)
        && !is_yaml11_exponent_float(value)
}

/// Whether YAML 1.1 reads `value` as an exponent float.
///
/// This is the YAML 1.1 float form `[-+]?([0-9][0-9_]*)?(\.[0-9_]*)?[eE][-+]?[0-9]+`,
/// which needs no digit before the exponent: `e3`, `E+3` and `.e3` are numbers to a 1.1
/// parser and strings to a 1.2 one, so a file named `e3` must be quoted to mean the same
/// thing in both.
fn is_yaml11_exponent_float(value: &str) -> bool {
    let Some(marker) = value.rfind(['e', 'E']) else {
        return false;
    };
    let exponent = &value[marker + 1..];
    let exponent = exponent.strip_prefix(['+', '-']).unwrap_or(exponent);
    if exponent.is_empty() || !exponent.bytes().all(|byte| byte.is_ascii_digit()) {
        return false;
    }
    let mantissa = &value[..marker];
    let mantissa = mantissa.strip_prefix(['+', '-']).unwrap_or(mantissa);
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    let digits_or_underscores =
        |text: &str| text.bytes().all(|byte| byte.is_ascii_digit() || byte == b'_');
    (whole.is_empty() || whole.starts_with(|ch: char| ch.is_ascii_digit()))
        && digits_or_underscores(whole)
        && digits_or_underscores(fraction)
}

/// Write `depth * 2` indentation spaces in chunks rather than two bytes per loop.
pub(crate) fn write_indent(out: &mut impl fmt::Write, depth: usize) {
    const SPACES: &str = "                                ";
    let mut remaining = depth.saturating_mul(2);
    while remaining > 0 {
        let take = remaining.min(SPACES.len());
        let _ = out.write_str(&SPACES[..take]);
        remaining -= take;
    }
}

/// Format an unsigned 64-bit integer into a stack buffer and emit it in one write.
pub(crate) fn write_u64(out: &mut impl fmt::Write, mut value: u64) {
    let mut buf = [0u8; 20];
    let mut pos = buf.len();
    loop {
        pos -= 1;
        buf[pos] = b'0' + (value % 10) as u8;
        value /= 10;
        if value == 0 {
            break;
        }
    }
    if let Ok(text) = std::str::from_utf8(&buf[pos..]) {
        let _ = out.write_str(text);
    }
}

/// Format a signed 64-bit integer into a stack buffer and emit it in one write.
pub(crate) fn write_i64(out: &mut impl fmt::Write, value: i64) {
    let mut buf = [0u8; 21];
    let mut pos = buf.len();
    let mut abs = value.unsigned_abs();
    loop {
        pos -= 1;
        buf[pos] = b'0' + (abs % 10) as u8;
        abs /= 10;
        if abs == 0 {
            break;
        }
    }
    if value < 0 {
        pos -= 1;
        buf[pos] = b'-';
    }
    if let Ok(text) = std::str::from_utf8(&buf[pos..]) {
        let _ = out.write_str(text);
    }
}

/// Format a signed 128-bit integer into a stack buffer and emit it in one write.
pub(crate) fn write_i128(out: &mut impl fmt::Write, value: i128) {
    let mut buf = [0u8; 40];
    let mut pos = buf.len();
    let mut abs = value.unsigned_abs();
    loop {
        pos -= 1;
        buf[pos] = b'0' + (abs % 10) as u8;
        abs /= 10;
        if abs == 0 {
            break;
        }
    }
    if value < 0 {
        pos -= 1;
        buf[pos] = b'-';
    }
    if let Ok(text) = std::str::from_utf8(&buf[pos..]) {
        let _ = out.write_str(text);
    }
}

/// Append one JSON string, escaping the YAML-forbidden characters too, while flushing
/// clean runs in bulk rather than calling `write_char` per character.
pub(crate) fn write_json_string(out: &mut impl fmt::Write, text: &str) {
    let _ = out.write_str("\"");
    let bytes = text.as_bytes();
    let mut start = 0;
    let mut i = 0;
    while i < bytes.len() {
        let byte = bytes[i];
        if byte < 0x80 {
            let escaped = match byte {
                b'"' => Some("\\\""),
                b'\\' => Some("\\\\"),
                0x08 => Some("\\b"),
                0x0c => Some("\\f"),
                b'\n' => Some("\\n"),
                b'\r' => Some("\\r"),
                b'\t' => Some("\\t"),
                0x00..=0x1f | 0x7f => {
                    if start < i {
                        let _ = out.write_str(&text[start..i]);
                    }
                    let _ = write!(out, "\\u{byte:04x}");
                    i += 1;
                    start = i;
                    continue;
                }
                _ => None,
            };
            if let Some(replacement) = escaped {
                if start < i {
                    let _ = out.write_str(&text[start..i]);
                }
                let _ = out.write_str(replacement);
                i += 1;
                start = i;
            } else {
                i += 1;
            }
        } else {
            let Some(ch) = text[i..].chars().next() else {
                break;
            };
            let len = ch.len_utf8();
            if ('\u{7f}'..='\u{9f}').contains(&ch)
                || matches!(ch, '\u{2028}' | '\u{2029}' | '\u{feff}' | '\u{fffe}' | '\u{ffff}')
            {
                if start < i {
                    let _ = out.write_str(&text[start..i]);
                }
                let _ = write!(out, "\\u{:04x}", ch as u32);
                i += len;
                start = i;
            } else {
                i += len;
            }
        }
    }
    if start < bytes.len() {
        let _ = out.write_str(&text[start..]);
    }
    let _ = out.write_str("\"");
}

/// Append one scalar that round-trips as a string in strict YAML 1.1 and 1.2.
pub(crate) fn write_yaml_scalar(out: &mut impl fmt::Write, text: &str) {
    if is_plain_safe(text) {
        let _ = out.write_str(text);
    } else {
        write_json_string(out, text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::emit::{Event, Scalar, Shape, Sink, YamlSink};

    #[test]
    fn json_escapes_every_character_yaml_forbids() {
        let mut out = String::new();
        write_json_string(&mut out, "a\u{0}\u{7f}\u{85}\u{2028}\u{2029}\u{feff}\u{fffe}\u{ffff}z");
        assert_eq!(out, "\"a\\u0000\\u007f\\u0085\\u2028\\u2029\\ufeff\\ufffe\\uffffz\"");
    }

    #[test]
    fn strict_plain_policy_quotes_yaml_implicit_types() {
        for value in [
            "",
            "0",
            "+1",
            "-1",
            "0x10",
            "1_000",
            "0b101",
            "0o17",
            ".inf",
            ".NaN",
            "true",
            "Y",
            "n",
            "yes",
            "OFF",
            "null",
            "~",
            "has space",
            "2024-01-01",
            // YAML 1.1 floats need no digit before the exponent.
            "e3",
            "E10",
            "e+5",
            "e-1",
            "E+3",
            ".e3",
            ".E-1",
        ] {
            assert!(!is_plain_safe(value), "{value:?} must be quoted");
        }
        for value in [
            "./src",
            "../src",
            "src",
            "main.rs",
            ".hidden",
            "a-b_c/d.e",
            "e",
            "E",
            "e+",
            "e3.txt",
            "e3x",
            "ex3",
            "E_3",
            ".env",
            ".e",
            "e1_0",
        ] {
            assert!(is_plain_safe(value), "{value:?} may stay plain");
        }
        for value in [".", ".1", "._1", "..", "..."] {
            assert!(!is_plain_safe(value), "{value:?} is conservatively quoted");
        }
    }

    #[test]
    fn conformance_corpus_uses_only_plain_safe_or_escaped_scalars() {
        const CORPUS: &[&str] = &[
            "0x10",
            "1_000",
            "0b101",
            "0o17",
            "012",
            ".inf",
            "-.inf",
            ".NaN",
            "1e3",
            "y",
            "n",
            "Y",
            "yes",
            "on",
            "off",
            "~",
            "null",
            "true",
            "2024-01-01",
            "12:30:00",
            "",
            " lead",
            "trail ",
            "a: b",
            "#hash",
            "- dash",
            "?q",
            "*star",
            "&amp",
            "!bang",
            "%pct",
            "@at",
            "`tick",
            "'quote",
            "\"dq",
            "multi\nline",
            "tab\tx",
            "del\u{7f}name",
            "nel\u{85}name",
            "c1\u{9b}name",
            "ls\u{2028}name",
            "bom\u{feff}",
            "nonchar\u{fffe}",
            "é unicode",
            "emoji 🙂",
            "plain-name.txt",
            ".",
            ".hidden",
            "src/main.rs",
            "._1",
            "._",
            ".1_0",
            ".5",
            "1.",
            "+1",
            "0",
            "-1",
            "1:30",
            "190:20:30",
            "0755",
            "1e+3",
            "1E3",
            "6.8523015e+5",
            "0.1.0",
            "True",
            "TRUE",
            "No",
            "NO",
            "Off",
            "N",
            "Null",
            "NULL",
            "=",
            "<<",
            "inf",
            "nan",
            "Infinity",
            "2001-12-14t21:59:43.10-05:00",
            "2002-12-14",
            "...",
            "---",
            "-",
            "?",
            ":",
            "!",
            "|",
            ">",
            "{a}",
            "[a]",
            "a,b",
            "a #b",
            "a:b",
            "key:",
            "a\\b",
            "back\\n",
            "%",
            "\ttab-lead",
            "trail\t",
            "x\r\ny",
            "cr\rx",
            "multi\nline\n",
            "a\n\nb",
            "\nlead-nl",
            "trail \nx",
            "  \n  ",
            " ",
            "\u{a0}nbsp",
            "ps\u{2029}name",
            "vt\u{b}x",
            "nul\0x",
            "esc\u{1b}x",
            "\u{feff}lead-bom",
            "nonchar\u{ffff}",
            "astral 𝔘",
            "combining e\u{301}",
            "rtl \u{202e}",
            "zwsp\u{200b}",
            "é",
            "ñ",
            "long path long path long path long path long path long path long path long path long path long path long path long path ",
            "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx",
            "e3",
            "E+3",
            "e-1",
            ".e3",
        ];
        assert_eq!(CORPUS.len(), 125);
        for value in CORPUS {
            let mut rendered = String::new();
            write_yaml_scalar(&mut rendered, value);
            if is_plain_safe(value) {
                assert_eq!(rendered, *value, "plain scalar changed {value:?}");
            } else {
                assert!(rendered.starts_with('"') && rendered.ends_with('"'), "{value:?}");
            }
            assert!(
                !rendered.chars().any(|ch| ('\u{7f}'..='\u{9f}').contains(&ch)
                    || matches!(
                        ch,
                        '\u{2028}' | '\u{2029}' | '\u{feff}' | '\u{fffe}' | '\u{ffff}'
                    )),
                "forbidden YAML character survived in {value:?}"
            );
        }

        let mut sink = YamlSink::new();
        sink.event(Event::BeginSeq(Shape::Block));
        for value in CORPUS {
            sink.event(Event::Scalar(Scalar::Str(value)));
        }
        sink.event(Event::EndSeq);
        let yaml = sink.finish();
        assert_eq!(yaml, include_str!("../testdata/yaml-scalar-corpus.yaml"));
    }

    #[test]
    fn stack_integer_and_indent_helpers_match_display_across_extremes() {
        for value in [0u64, 1, 9, 10, 999, u64::MAX] {
            let mut out = String::new();
            write_u64(&mut out, value);
            assert_eq!(out, value.to_string());
        }
        for value in [i64::MIN, -1, 0, 1, i64::MAX] {
            let mut out = String::new();
            write_i64(&mut out, value);
            assert_eq!(out, value.to_string());
        }
        for value in [i128::MIN, -1, 0, 1, i128::MAX] {
            let mut out = String::new();
            write_i128(&mut out, value);
            assert_eq!(out, value.to_string());
        }
        for depth in [0usize, 1, 16, 17, 40] {
            let mut out = String::new();
            write_indent(&mut out, depth);
            assert_eq!(out, "  ".repeat(depth));
        }
    }
}
