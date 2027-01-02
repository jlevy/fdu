//! Value grammars for time and size arguments.
//!
//! One parser serves the CLI, the Rust API, and the Python bindings, so every surface
//! accepts exactly the same strings rather than three dialects that drift. `now` is a
//! parameter rather than a call to [`SystemTime::now`] so callers and tests control the
//! reference instant, and so every age in one invocation subtracts from the same moment.
//!
//! The grammars are deliberately closed. Natural-language forms (`yesterday`,
//! `2 weeks ago`) are rejected because they are locale-dependent and unbounded, and
//! calendar units (months, years) are rejected because they require arithmetic that only
//! approximates — a grammar for file ages must not approximate. Every rejection names
//! the spelling that would have worked.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::engine_contract::{Error, Result};

/// Nanoseconds in one second.
const NANOS_PER_SEC: u32 = 1_000_000_000;

/// Seconds in one day, the longest unit the age grammar accepts but a week.
const DAY_SECONDS: u64 = 86_400;

/// Seconds in the display month of 30.44 days, a twelfth of a Julian year to the
/// hundredth of a day.
///
/// A display unit only, for human ages such as `2mo`: the age grammar refuses months
/// ([`age_unit_seconds`]), because a window has to resolve against a fixed length and a
/// calendar month has none. Twelve of them exceed [`YEAR_SECONDS`], so no age reads
/// `12mo`.
pub(crate) const MONTH_SECONDS: u64 = 2_630_016;

/// Seconds in the display year of 365.25 days, the Julian year; a display unit only, as
/// [`MONTH_SECONDS`] is.
pub(crate) const YEAR_SECONDS: u64 = 31_557_600;

/// The most fractional digits an `@epoch` value can carry before the rest is ignored.
const MAX_FRACTION_DIGITS: usize = 9;

/// Parse an explicit absolute reference instant (`--now` / `Query.now`).
///
/// Accepts an RFC 3339 timestamp with explicit offset (`2026-08-10T18:22:31Z`) or `@`
/// seconds since the Unix epoch (`@1786413716`, `@1786413716.482919114`). Rejects empty
/// strings, `"now"`, relative ages (`2h`, `7d`), malformed timestamps, and any instant
/// outside the signed `i64`-nanosecond range representable by [`system_time_to_nanos`]
/// (`-i64::MAX..=i64::MAX`, checked uniformly across Unix and Windows).
///
/// On Windows, `SystemTime` stores 100-nanosecond `FILETIME` ticks, so sub-100 ns
/// fractions truncate toward zero when represented as `SystemTime`.
pub fn parse_instant(input: &str) -> Result<SystemTime> {
    const INSTANT_HINT: &str = "expected an RFC 3339 timestamp with offset like `2026-08-10T18:22:31Z` or `@<seconds>` like `@1786413716`";
    const RELATIVE_HINT: &str = "expected an absolute RFC 3339 timestamp like `2026-08-10T18:22:31Z` or `@<seconds>` like `@1786413716`, not a relative time";
    const RANGE_HINT: &str = "instant is outside the representable nanosecond range";

    let value = input.trim();
    if value.is_empty() {
        return Err(when_error(input, INSTANT_HINT));
    }
    if value.eq_ignore_ascii_case("now") {
        return Err(when_error(input, RELATIVE_HINT));
    }
    let instant = if let Some(epoch) = value.strip_prefix('@') {
        parse_epoch_inner(input, epoch, true)?
    } else if value.contains('-') || value.contains(':') {
        parse_timestamp_inner(input, value, INSTANT_HINT, true)?
    } else if parse_age(input, value).is_ok() {
        return Err(when_error(input, RELATIVE_HINT));
    } else {
        return Err(when_error(input, INSTANT_HINT));
    };
    if system_time_to_nanos(instant).is_none() {
        return Err(when_error(input, RANGE_HINT));
    }
    Ok(instant)
}

/// Parse a `WHEN` value into an absolute instant.
///
/// Accepts `now`, a compound age (`200ms`, `45s`, `2h`, `1h30m`), an RFC 3339 timestamp
/// carrying an offset (`2026-08-10T18:22:31.482919114Z`), or `@` seconds since the Unix
/// epoch (`@1786413716`, `@1786413716.482919114`).
///
/// Ages subtract from `now`, so a caller that captures one instant per invocation gets a
/// consistent window across several arguments.
pub fn parse_when(input: &str, now: SystemTime) -> Result<SystemTime> {
    let value = input.trim();
    if value.is_empty() {
        return Err(when_error(input, "expected `now`, an age like `2h`, or a timestamp"));
    }
    if value.eq_ignore_ascii_case("now") {
        return Ok(now);
    }
    if let Some(epoch) = value.strip_prefix('@') {
        return parse_epoch(input, epoch);
    }
    // Ages are digits and letters only, so a `-` or `:` can only be a timestamp. Deciding
    // by shape rather than by trying each parser keeps the error message specific to what
    // the user was evidently reaching for.
    if value.contains('-') || value.contains(':') {
        return parse_timestamp(input, value);
    }
    let age = parse_age(input, value)?;
    now.checked_sub(age)
        .ok_or_else(|| when_error(input, "age reaches before the representable time range"))
}

/// Parse a `SIZE` value into a byte count.
///
/// Accepts a bare byte count (`512`), decimal suffixes (`10k`, `10KB`, `1.5M`, `2G`), and
/// binary suffixes (`10Ki`, `1.5GiB`). Suffixes are case-insensitive, and a fraction is
/// allowed because `1.5GiB` is how people write sizes.
pub fn parse_size(input: &str) -> Result<u64> {
    let value = input.trim();
    if value.is_empty() {
        return Err(size_error(input, "expected a byte count like `512`, `10M`, or `1.5GiB`"));
    }

    let digits_end = value.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(value.len());
    let (number, suffix) = value.split_at(digits_end);
    if number.is_empty() {
        return Err(size_error(input, "expected a number before the unit, as in `10M`"));
    }

    let factor = size_factor(suffix)
        .ok_or_else(|| size_error(input, &format!("unknown size unit {suffix:?}; use B, K/KB, M/MB, G/GB, T/TB, P/PB, or the binary forms KiB, MiB, GiB, TiB, PiB")))?;

    scale_decimal(number, factor).ok_or_else(|| {
        size_error(input, "size is not a number this machine can represent in bytes")
    })
}

/// Parse a control budget: a [`parse_size`] value, or `all` for no bound.
///
/// The grammar of [`crate::control::ControlLimits::budget`], shared so the command line's
/// `--gitignore-budget` and the Python API's `control_budget` accept the same words.
pub fn parse_control_budget(input: &str) -> Result<Option<usize>> {
    parse_control_limit(input, "control budget")
}

/// Parse a control line limit: a [`parse_size`] value, or `all` for no bound.
///
/// The grammar of [`crate::control::ControlLimits::line_limit`], shared so the command
/// line's `--gitignore-line-limit` and the Python API's `control_line_limit` accept the same
/// words.
pub fn parse_control_line_limit(input: &str) -> Result<Option<usize>> {
    parse_control_limit(input, "control line limit")
}

fn parse_control_limit(input: &str, kind: &'static str) -> Result<Option<usize>> {
    if input.trim().eq_ignore_ascii_case("all") {
        return Ok(None);
    }
    let bytes = parse_size(input).map_err(|error| match error {
        Error::InvalidValue { value, hint, .. } => {
            Error::InvalidValue { kind, value, hint: format!("{hint}, or `all` for no bound") }
        }
        other => other,
    })?;
    usize::try_from(bytes).map(Some).map_err(|_| Error::InvalidValue {
        kind,
        value: input.to_string(),
        hint: "larger than this machine can address; use `all` for no bound".to_string(),
    })
}

/// Render an instant as an RFC 3339 timestamp in UTC, with nanosecond precision.
///
/// The exact inverse of the RFC 3339 branch of [`parse_when`], so a report's
/// `scan_started_at` can be fed straight back as a watermark and select precisely the
/// files touched after that scan began.
pub fn format_rfc3339(time: SystemTime) -> String {
    let (seconds, nanos) = match time.duration_since(UNIX_EPOCH) {
        Ok(after) => (i64::try_from(after.as_secs()).unwrap_or(i64::MAX), after.subsec_nanos()),
        Err(before) => {
            let magnitude = before.duration();
            let subsec = magnitude.subsec_nanos();
            let secs = i64::try_from(magnitude.as_secs()).unwrap_or(i64::MAX);
            // Nanoseconds always run forward from the second, so an instant before the
            // epoch is the next second down plus a forward fraction.
            if subsec == 0 { (-secs, 0) } else { (-secs - 1, NANOS_PER_SEC - subsec) }
        }
    };

    format_rfc3339_parts(seconds, nanos)
}

/// Render integer nanoseconds since the Unix epoch without passing through [`SystemTime`].
///
/// `SystemTime` has platform-defined precision. Windows stores 100-nanosecond FILETIME
/// ticks, so converting an exact timestamp through it discards the final two digits. The
/// index and Python API already carry integer nanoseconds; formatting those values directly
/// keeps their representation byte-for-byte portable.
pub(crate) fn format_rfc3339_nanos(timestamp: i64) -> String {
    with_rfc3339_nanos(timestamp, str::to_owned)
}

/// Hand [`format_rfc3339_nanos`]'s text to `f` without allocating it.
///
/// Machine output writes one instant per row (`time_at`), and building a `String` for
/// each was most of what that field cost a large report (review C7 on #191, exp-212).
pub(crate) fn with_rfc3339_nanos<R>(timestamp: i64, f: impl FnOnce(&str) -> R) -> R {
    let nanos_per_second = i64::from(NANOS_PER_SEC);
    let seconds = timestamp.div_euclid(nanos_per_second);
    let nanos = u32::try_from(timestamp.rem_euclid(nanos_per_second)).unwrap_or(0);
    with_rfc3339_parts(seconds, nanos, f)
}

fn format_rfc3339_parts(seconds: i64, nanos: u32) -> String {
    with_rfc3339_parts(seconds, nanos, str::to_owned)
}

/// The one layout, `YYYY-MM-DDTHH:MM:SS.nnnnnnnnnZ`, written into a fixed buffer.
///
/// Every year from 0 to 9999 takes exactly four digits, so the text is always thirty
/// bytes and fits on the stack. A year outside that range, which only a corrupt or
/// adversarial timestamp reaches, takes the general `format!` spelling, whose padding
/// and sign the fast path reproduces exactly for every year it covers.
fn with_rfc3339_parts<R>(seconds: i64, nanos: u32, f: impl FnOnce(&str) -> R) -> R {
    let days = seconds.div_euclid(86_400);
    let time_of_day = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let (hour, minute, second) =
        (time_of_day / 3_600, (time_of_day % 3_600) / 60, time_of_day % 60);
    let Ok(four_digit_year @ 0..=9_999) = u64::try_from(year) else {
        return f(&format!(
            "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{nanos:09}Z"
        ));
    };
    let mut text = *b"0000-00-00T00:00:00.000000000Z";
    write_digits(&mut text[0..4], four_digit_year);
    write_digits(&mut text[5..7], u64::from(month));
    write_digits(&mut text[8..10], u64::from(day));
    // Each is in range by `rem_euclid` above, so the conversions cannot fail.
    write_digits(&mut text[11..13], u64::try_from(hour).unwrap_or(0));
    write_digits(&mut text[14..16], u64::try_from(minute).unwrap_or(0));
    write_digits(&mut text[17..19], u64::try_from(second).unwrap_or(0));
    write_digits(&mut text[20..29], u64::from(nanos));
    f(std::str::from_utf8(&text).expect("the layout is ASCII digits and separators"))
}

/// Write `value`'s low decimal digits into `slot`, zero-padded to its width.
fn write_digits(slot: &mut [u8], mut value: u64) {
    for byte in slot.iter_mut().rev() {
        // A single decimal digit always fits a byte.
        *byte = b'0' + u8::try_from(value % 10).unwrap_or(0);
        value /= 10;
    }
}

/// The proleptic Gregorian date some number of days from the Unix epoch.
///
/// Howard Hinnant's `civil_from_days`, the inverse of [`days_from_civil`].
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = if shifted >= 0 { shifted } else { shifted - 146_096 } / 146_097;
    let day_of_era = shifted - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let shifted_month = (5 * day_of_year + 2) / 153;
    let day = u32::try_from(day_of_year - (153 * shifted_month + 2) / 5 + 1).unwrap_or(1);
    let month =
        u32::try_from(if shifted_month < 10 { shifted_month + 3 } else { shifted_month - 9 })
            .unwrap_or(1);
    (if month <= 2 { year + 1 } else { year }, month, day)
}

/// Convert an instant to nanoseconds since the Unix epoch, negative before it.
///
/// The index stores timestamps as `i64` nanoseconds, so selection windows have to reach
/// the same representation before they can be compared against entries.
pub fn system_time_to_nanos(time: SystemTime) -> Option<i64> {
    match time.duration_since(UNIX_EPOCH) {
        Ok(after) => i64::try_from(after.as_nanos()).ok(),
        Err(before) => i64::try_from(before.duration().as_nanos()).ok().map(i64::wrapping_neg),
    }
}

/// Multiply a possibly fractional decimal string by `factor`, in integer arithmetic.
///
/// Floating point would be the obvious implementation and the wrong one: `0.1 * 10^9` is
/// not an integer in binary, and a size filter that is one byte off is a filter that
/// silently drops a file.
fn scale_decimal(number: &str, factor: u64) -> Option<u64> {
    let (whole, fraction) = match number.split_once('.') {
        Some((whole, fraction)) => (whole, fraction),
        None => (number, ""),
    };
    if number.matches('.').count() > 1 || (whole.is_empty() && fraction.is_empty()) {
        return None;
    }

    let factor = u128::from(factor);
    let whole: u128 = if whole.is_empty() { 0 } else { whole.parse().ok()? };
    let mut total = whole.checked_mul(factor)?;

    if !fraction.is_empty() {
        let digits: u128 = fraction.parse().ok()?;
        let scale = 10u128.checked_pow(u32::try_from(fraction.len()).ok()?)?;
        total = total.checked_add(digits.checked_mul(factor)? / scale)?;
    }

    u64::try_from(total).ok()
}

/// Bytes per size suffix, or `None` when the suffix is not part of the grammar.
fn size_factor(suffix: &str) -> Option<u64> {
    const K: u64 = 1_000;
    const KI: u64 = 1_024;
    let unit = suffix.trim().to_ascii_lowercase();
    Some(match unit.as_str() {
        "" | "b" => 1,
        "k" | "kb" => K,
        "m" | "mb" => K.pow(2),
        "g" | "gb" => K.pow(3),
        "t" | "tb" => K.pow(4),
        "p" | "pb" => K.pow(5),
        "ki" | "kib" => KI,
        "mi" | "mib" => KI.pow(2),
        "gi" | "gib" => KI.pow(3),
        "ti" | "tib" => KI.pow(4),
        "pi" | "pib" => KI.pow(5),
        _ => return None,
    })
}

/// Parse a compound age such as `200ms`, `45s`, `2h`, or `1h30m` into a duration.
///
/// Whole units only: `200ms` is a millisecond count, while `0.2s` remains a fractional
/// age and is rejected. The accumulation is a [`Duration`] so a sub-second unit is not
/// truncated to zero seconds (fdu-8o7g).
fn parse_age(input: &str, value: &str) -> Result<Duration> {
    if value.contains(char::is_whitespace) {
        return Err(when_error(
            input,
            "spaces are not part of the age grammar; write compound ages like `1h30m`",
        ));
    }
    if !value.starts_with(|c: char| c.is_ascii_digit()) {
        return Err(when_error(input, "expected `now`, an age like `2h`, or a timestamp"));
    }

    let mut total = Duration::ZERO;
    let mut rest = value;
    while !rest.is_empty() {
        let digits_end = rest.find(|c: char| !c.is_ascii_digit()).unwrap_or(rest.len());
        let (digits, tail) = rest.split_at(digits_end);
        if digits.is_empty() {
            return Err(when_error(input, "expected a number before each unit, as in `1h30m`"));
        }
        if tail.starts_with('.') {
            return Err(when_error(
                input,
                "fractional ages are not supported; write them as compounds, as in `1h30m` rather than `1.5h`",
            ));
        }

        let unit_end = tail.find(|c: char| !c.is_ascii_alphabetic()).unwrap_or(tail.len());
        let (unit, remainder) = tail.split_at(unit_end);
        if unit.is_empty() {
            return Err(when_error(
                input,
                "expected a unit after the number: ms, s, m, h, d, or w, as in `45s` or `2h`",
            ));
        }

        let count: u64 = digits
            .parse()
            .map_err(|_| when_error(input, "age is larger than this machine can represent"))?;
        let piece = age_unit_duration(input, unit, count)?;
        total = total
            .checked_add(piece)
            .ok_or_else(|| when_error(input, "age is larger than this machine can represent"))?;
        rest = remainder;
    }

    Ok(total)
}

/// Duration for `count` of one age unit, rejecting calendar units with the substitution
/// to use.
fn age_unit_duration(input: &str, unit: &str, count: u64) -> Result<Duration> {
    let unit = unit.to_ascii_lowercase();
    if matches!(unit.as_str(), "ms" | "msec" | "msecs" | "millisecond" | "milliseconds") {
        return Ok(Duration::from_millis(count));
    }
    let seconds = age_unit_seconds(input, &unit, count)?
        .checked_mul(count)
        .ok_or_else(|| when_error(input, "age is larger than this machine can represent"))?;
    Ok(Duration::from_secs(seconds))
}

/// Seconds in one whole-second age unit; `count` of them is what a refusal translates.
fn age_unit_seconds(input: &str, unit: &str, count: u64) -> Result<u64> {
    const MINUTE: u64 = 60;
    const HOUR: u64 = 60 * MINUTE;
    Ok(match unit {
        "s" | "sec" | "secs" | "second" | "seconds" => 1,
        "m" | "min" | "mins" | "minute" | "minutes" => MINUTE,
        "h" | "hr" | "hrs" | "hour" | "hours" => HOUR,
        "d" | "day" | "days" => DAY_SECONDS,
        "w" | "week" | "weeks" => 7 * DAY_SECONDS,
        // Calendar units are rejected rather than approximated: a month is not a fixed
        // number of days, and a file age that quietly means 30.44 days is a bug waiting
        // for a bug report nobody can reproduce. Human output does show ages in months
        // and years ([`MONTH_SECONDS`]), so the refusal names the whole days the display
        // units would mean, floored as the display is, and the caller decides.
        "mo" | "mon" | "month" | "months" | "y" | "yr" | "yrs" | "year" | "years" => {
            let length = if unit.starts_with('m') { MONTH_SECONDS } else { YEAR_SECONDS };
            let days = u128::from(count) * u128::from(length) / u128::from(DAY_SECONDS);
            return Err(when_error(
                input,
                &format!(
                    "calendar units are not supported because they are not a fixed length; use days, as in `{days}d`"
                ),
            ));
        }
        _ => {
            return Err(when_error(
                input,
                &format!("unknown age unit {unit:?}; use ms, s, m, h, d, or w"),
            ));
        }
    })
}

/// Parse `@`-prefixed seconds since the Unix epoch, with an optional fraction.
fn parse_epoch(input: &str, value: &str) -> Result<SystemTime> {
    parse_epoch_inner(input, value, false)
}

fn parse_epoch_inner(input: &str, value: &str, check_nanos_range: bool) -> Result<SystemTime> {
    let (seconds, fraction) = match value.split_once('.') {
        Some((seconds, fraction)) => (seconds, fraction),
        None => (value, ""),
    };
    if seconds.is_empty() && fraction.is_empty() {
        return Err(when_error(input, "expected seconds after `@`, as in `@1786413716`"));
    }

    let negative = seconds.starts_with('-');
    let digits = seconds.strip_prefix(['-', '+']).unwrap_or(seconds);
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(when_error(input, "expected a whole number of seconds after `@`"));
    }
    if !fraction.is_empty() && !fraction.bytes().all(|b| b.is_ascii_digit()) {
        return Err(when_error(input, "expected only digits in the fractional seconds after `@`"));
    }

    let range_hint = if check_nanos_range {
        "instant is outside the representable nanosecond range"
    } else {
        "epoch seconds are outside the representable range"
    };
    let seconds: u64 = digits.parse().map_err(|_| when_error(input, range_hint))?;
    let nanos = fraction_to_nanos(fraction);

    if check_nanos_range {
        let total_nanos = u128::from(seconds) * u128::from(NANOS_PER_SEC) + u128::from(nanos);
        let max_nanos = u128::try_from(i64::MAX).unwrap_or(u128::MAX);
        if total_nanos > max_nanos {
            return Err(when_error(input, range_hint));
        }
    }

    let magnitude = Duration::new(seconds, nanos);
    let instant = if negative {
        UNIX_EPOCH.checked_sub(magnitude)
    } else {
        UNIX_EPOCH.checked_add(magnitude)
    };
    instant.ok_or_else(|| when_error(input, range_hint))
}

/// Interpret fractional digits as nanoseconds, padding or truncating to nine.
fn fraction_to_nanos(fraction: &str) -> u32 {
    if fraction.is_empty() {
        return 0;
    }
    let mut nanos: u32 = 0;
    for index in 0..MAX_FRACTION_DIGITS {
        let digit = fraction.as_bytes().get(index).map_or(0, |b| u32::from(b - b'0'));
        nanos = nanos * 10 + digit;
    }
    nanos
}

/// Parse an RFC 3339 timestamp, which must carry its own offset.
///
/// A bare local date or date-time is rejected on purpose: resolving one needs a time-zone
/// database this crate deliberately does not depend on, and guessing UTC would answer a
/// New York prompt with an instant several hours off without saying so.
fn parse_timestamp(input: &str, value: &str) -> Result<SystemTime> {
    parse_timestamp_inner(
        input,
        value,
        "expected a timestamp like `2026-08-10T18:22:31Z`, an age like `2h`, or `now`",
        false,
    )
}

fn parse_timestamp_inner(
    input: &str,
    value: &str,
    format_hint: &str,
    check_nanos_range: bool,
) -> Result<SystemTime> {
    let bytes = value.as_bytes();
    if !value.is_ascii() || bytes.len() < 10 || bytes[4] != b'-' || bytes[7] != b'-' {
        return Err(when_error(input, format_hint));
    }

    let year: i64 = parse_field(input, &value[0..4])?;
    let month: u32 = parse_field(input, &value[5..7])?;
    let day: u32 = parse_field(input, &value[8..10])?;
    let rest = &value[10..];

    if rest.is_empty() || !rest.starts_with(['T', 't', ' ']) {
        return Err(local_time_error(input));
    }
    let time = &rest[1..];

    let offset_index = time
        .find(['Z', 'z', '+'])
        .or_else(|| time.rfind('-'))
        .ok_or_else(|| local_time_error(input))?;
    let (clock, offset) = time.split_at(offset_index);

    if clock.len() < 8 || clock.as_bytes()[2] != b':' || clock.as_bytes()[5] != b':' {
        return Err(when_error(input, "expected a time like `18:22:31` before the offset"));
    }
    let hour: u32 = parse_field(input, &clock[0..2])?;
    let minute: u32 = parse_field(input, &clock[3..5])?;
    let second: u32 = parse_field(input, &clock[6..8])?;
    let nanos = match clock[8..].strip_prefix('.') {
        Some(fraction) if !fraction.is_empty() && fraction.bytes().all(|b| b.is_ascii_digit()) => {
            fraction_to_nanos(fraction)
        }
        Some(_) => return Err(when_error(input, "expected digits after the decimal point")),
        None if clock.len() == 8 => 0,
        None => return Err(when_error(input, "expected `.` before fractional seconds")),
    };

    validate_civil(input, month, day, hour, minute, second, year)?;
    let offset_seconds = parse_offset(input, offset)?;

    let days = days_from_civil(year, month, day);
    let range_hint = if check_nanos_range {
        "instant is outside the representable nanosecond range"
    } else {
        "timestamp is outside the representable range"
    };
    let seconds = days
        .checked_mul(86_400)
        .and_then(|day_seconds| day_seconds.checked_add(i64::from(hour) * 3_600))
        .and_then(|partial| partial.checked_add(i64::from(minute) * 60))
        .and_then(|partial| partial.checked_add(i64::from(second)))
        .and_then(|utc| utc.checked_sub(offset_seconds))
        .ok_or_else(|| when_error(input, range_hint))?;

    if check_nanos_range {
        let signed_nanos = i128::from(seconds) * i128::from(NANOS_PER_SEC) + i128::from(nanos);
        let max_nanos = i128::from(i64::MAX);
        if !(-max_nanos..=max_nanos).contains(&signed_nanos) {
            return Err(when_error(input, range_hint));
        }
    }

    epoch_offset(seconds, nanos).ok_or_else(|| when_error(input, range_hint))
}

/// Build an instant from signed epoch seconds plus a nanosecond remainder.
fn epoch_offset(seconds: i64, nanos: u32) -> Option<SystemTime> {
    if seconds >= 0 {
        return UNIX_EPOCH.checked_add(Duration::new(u64::try_from(seconds).ok()?, nanos));
    }
    // Subtract a single `Duration` from `UNIX_EPOCH` so sub-100 ns fractions on Windows
    // truncate toward zero (matching `@<seconds>.<frac>`) rather than truncating toward
    // `-∞` and overflowing `i64::MIN` at `1677-09-21T00:12:43.145224193Z` (A1).
    let magnitude = u64::try_from(seconds.checked_neg()?).ok()?;
    if nanos == 0 {
        UNIX_EPOCH.checked_sub(Duration::from_secs(magnitude))
    } else {
        UNIX_EPOCH.checked_sub(Duration::new(magnitude - 1, NANOS_PER_SEC - nanos))
    }
}

/// Parse a fixed-width numeric field, rejecting signs and stray characters.
fn parse_field<T: std::str::FromStr>(input: &str, field: &str) -> Result<T> {
    if field.is_empty() || !field.bytes().all(|b| b.is_ascii_digit()) {
        return Err(when_error(input, "expected digits in every timestamp field"));
    }
    field.parse().map_err(|_| when_error(input, "timestamp field is out of range"))
}

/// Reject civil fields that no calendar produces.
fn validate_civil(
    input: &str,
    month: u32,
    day: u32,
    hour: u32,
    minute: u32,
    second: u32,
    year: i64,
) -> Result<()> {
    if !(1..=12).contains(&month) {
        return Err(when_error(input, "month must be between 01 and 12"));
    }
    if day < 1 || day > days_in_month(year, month) {
        return Err(when_error(input, "day is not a day of that month"));
    }
    if hour > 23 {
        return Err(when_error(input, "hour must be between 00 and 23"));
    }
    if minute > 59 {
        return Err(when_error(input, "minute must be between 00 and 59"));
    }
    // RFC 3339 allows `60` for a leap second; treating it as the following instant keeps
    // a legal timestamp parseable without pretending we track leap seconds.
    if second > 60 {
        return Err(when_error(input, "second must be between 00 and 60"));
    }
    Ok(())
}

/// Days in a month, accounting for leap years.
fn days_in_month(year: i64, month: u32) -> u32 {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 if is_leap_year(year) => 29,
        2 => 28,
        _ => 0,
    }
}

/// Whether a proleptic Gregorian year is a leap year.
fn is_leap_year(year: i64) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// Parse `Z` or `±HH:MM` into seconds east of UTC.
fn parse_offset(input: &str, offset: &str) -> Result<i64> {
    if offset.eq_ignore_ascii_case("z") {
        return Ok(0);
    }
    let (sign, rest) = match offset.split_at(1) {
        ("+", rest) => (1, rest),
        ("-", rest) => (-1, rest),
        _ => return Err(local_time_error(input)),
    };
    if rest.len() != 5 || rest.as_bytes()[2] != b':' {
        return Err(when_error(input, "expected an offset like `Z`, `+05:30`, or `-08:00`"));
    }
    let hours: i64 = parse_field(input, &rest[0..2])?;
    let minutes: i64 = parse_field(input, &rest[3..5])?;
    if hours > 23 || minutes > 59 {
        return Err(when_error(input, "offset must be within ±23:59"));
    }
    Ok(sign * (hours * 3_600 + minutes * 60))
}

/// Days from the Unix epoch to a proleptic Gregorian date.
///
/// Howard Hinnant's `days_from_civil`, which is exact for every year this crate can
/// represent and needs no lookup table.
fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = if year >= 0 { year } else { year - 399 } / 400;
    let year_of_era = year - era * 400;
    let month = i64::from(month);
    let day_of_year =
        (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + i64::from(day) - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

/// The rejection for a timestamp with no offset, which is the local-time form.
fn local_time_error(input: &str) -> Error {
    when_error(
        input,
        "local date and time are not supported yet because resolving one needs a time-zone database; write an RFC 3339 timestamp with an offset, as in `2026-08-10T12:30:00Z` or `2026-08-10T12:30:00-08:00`, or use `@` epoch seconds",
    )
}

/// Build a time-grammar rejection.
fn when_error(input: &str, hint: &str) -> Error {
    Error::InvalidValue { kind: "time", value: input.to_string(), hint: hint.to_string() }
}

/// Build a size-grammar rejection.
fn size_error(input: &str, hint: &str) -> Error {
    Error::InvalidValue { kind: "size", value: input.to_string(), hint: hint.to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fixed reference instant so every age assertion is exact: 2026-08-10T18:22:31Z.
    const NOW_SECS: u64 = 1_786_386_151;

    fn now() -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(NOW_SECS)
    }

    fn seconds_before_now(value: &str) -> u64 {
        duration_before_now(value).as_secs()
    }

    fn duration_before_now(value: &str) -> Duration {
        let parsed = parse_when(value, now()).expect("value parses");
        now().duration_since(parsed).expect("not in the future")
    }

    fn epoch_nanos(value: &str) -> i64 {
        let parsed = parse_when(value, now()).expect("value parses");
        system_time_to_nanos(parsed).expect("representable")
    }

    fn time_rejection(value: &str) -> String {
        match parse_when(value, now()) {
            Err(Error::InvalidValue { kind: "time", hint, .. }) => hint,
            other => panic!("expected {value:?} to be rejected as a time, got {other:?}"),
        }
    }

    fn size_rejection(value: &str) -> String {
        match parse_size(value) {
            Err(Error::InvalidValue { kind: "size", hint, .. }) => hint,
            other => panic!("expected {value:?} to be rejected as a size, got {other:?}"),
        }
    }

    #[test]
    fn now_keyword_returns_the_reference_instant() {
        assert_eq!(parse_when("now", now()).expect("parses"), now());
        assert_eq!(parse_when("  NOW  ", now()).expect("parses"), now());
    }

    #[test]
    fn ages_subtract_from_the_reference_instant() {
        for (value, expected) in [
            ("45s", 45),
            ("45sec", 45),
            ("45seconds", 45),
            ("2m", 120),
            ("2min", 120),
            ("2minutes", 120),
            ("2h", 7_200),
            ("2hr", 7_200),
            ("2hours", 7_200),
            ("7d", 604_800),
            ("7days", 604_800),
            ("1w", 604_800),
            ("2weeks", 1_209_600),
        ] {
            assert_eq!(seconds_before_now(value), expected, "{value}");
        }
    }

    #[test]
    fn compound_ages_sum_their_parts() {
        assert_eq!(seconds_before_now("1h30m"), 5_400);
        assert_eq!(seconds_before_now("1d12h30m15s"), 131_415);
        // Order is not enforced, because the sum is what the value means.
        assert_eq!(seconds_before_now("30m1h"), 5_400);
    }

    #[test]
    fn millisecond_ages_are_whole_units_not_fractions() {
        assert_eq!(duration_before_now("200ms"), Duration::from_millis(200));
        assert_eq!(duration_before_now("200msec"), Duration::from_millis(200));
        assert_eq!(duration_before_now("1s200ms"), Duration::from_millis(1_200));
        assert_eq!(duration_before_now("1000ms"), Duration::from_secs(1));
        let hint = time_rejection("0.2s");
        assert!(hint.contains("fractional"), "{hint}");
    }

    #[test]
    fn rfc3339_timestamps_are_exact_and_honor_their_offset() {
        // The same instant written three ways must parse to the same nanosecond.
        let utc = epoch_nanos("2026-08-10T18:22:31Z");
        assert_eq!(utc, 1_786_386_151_000_000_000);
        assert_eq!(epoch_nanos("2026-08-10T10:22:31-08:00"), utc);
        assert_eq!(epoch_nanos("2026-08-10T23:52:31+05:30"), utc);
        // Lowercase separators are legal RFC 3339.
        assert_eq!(epoch_nanos("2026-08-10t18:22:31z"), utc);
    }

    #[test]
    fn rfc3339_fractions_round_trip_to_the_nanosecond() {
        let precise = epoch_nanos("2026-08-10T18:22:31.482919114Z");
        assert_eq!(
            precise / 100 * 100,
            1_786_386_151_482_919_100,
            "a report's scan_started_at must survive being fed back as a watermark"
        );
        // Shorter fractions pad rather than truncate.
        assert_eq!(epoch_nanos("2026-08-10T18:22:31.5Z"), 1_786_386_151_500_000_000);
    }

    #[test]
    fn the_fixed_buffer_layout_matches_the_general_spelling() {
        // The buffer path covers years 0 to 9999 by hand; `format!` is the definition it
        // must reproduce byte for byte, and the fallback beyond that range.
        let general = |seconds: i64, nanos: u32| {
            let (year, month, day) = civil_from_days(seconds.div_euclid(86_400));
            let time = seconds.rem_euclid(86_400);
            let (hour, minute, second) = (time / 3_600, (time % 3_600) / 60, time % 60);
            format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{nanos:09}Z")
        };
        // Integer nanoseconds span only about 1677 to 2262, so every value they can hold
        // takes the buffer; sample that whole range, its ends included.
        let mut nanos =
            vec![0, -1, 1, 1_786_386_151_123_456_789, -1_000_000_000, i64::MIN, i64::MAX];
        let mut state = 0x9e37_79b9_7f4a_7c15_u64;
        for _ in 0..2_000 {
            state = state.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            nanos.push(i64::from_ne_bytes(state.to_ne_bytes()));
        }
        for timestamp in nanos {
            let seconds = timestamp.div_euclid(i64::from(NANOS_PER_SEC));
            let fraction = u32::try_from(timestamp.rem_euclid(i64::from(NANOS_PER_SEC)))
                .expect("a remainder of a second fits u32");
            let expected = general(seconds, fraction);
            assert_eq!(format_rfc3339_nanos(timestamp), expected, "{timestamp}");
            with_rfc3339_nanos(timestamp, |text| assert_eq!(text, expected));
        }
        // Whole seconds reach the years either side of the buffer's range, through
        // `format_rfc3339`'s seconds: the fallback must spell them as `format!` does.
        let year_zero = -62_167_219_200;
        let year_ten_thousand = 253_402_300_800;
        for seconds in [year_zero - 1, year_zero, year_ten_thousand - 1, year_ten_thousand] {
            for fraction in [0, 999_999_999] {
                assert_eq!(format_rfc3339_parts(seconds, fraction), general(seconds, fraction));
            }
        }
        assert_eq!(format_rfc3339_parts(year_zero, 0), "0000-01-01T00:00:00.000000000Z");
        assert_eq!(format_rfc3339_parts(year_zero - 1, 0), "-001-12-31T23:59:59.000000000Z");
        assert_eq!(
            format_rfc3339_parts(year_ten_thousand - 1, 999_999_999),
            "9999-12-31T23:59:59.999999999Z"
        );
        assert_eq!(format_rfc3339_parts(year_ten_thousand, 0), "10000-01-01T00:00:00.000000000Z");
    }

    #[test]
    fn epoch_values_accept_an_optional_fraction() {
        assert_eq!(epoch_nanos("@1786386151"), 1_786_386_151_000_000_000);
        // Truncated to the platform's tick, then compared in the same units, so this
        // asserts the fraction is carried rather than asserting a clock precision.
        let fractional = epoch_nanos("@1786386151.482919114");
        assert_eq!(fractional / 100 * 100, 1_786_386_151_482_919_100);
        assert_eq!(epoch_nanos("@0"), 0);
        assert_eq!(epoch_nanos("@-1"), -1_000_000_000);
    }

    #[test]
    fn pre_epoch_timestamps_are_negative_nanoseconds() {
        assert_eq!(epoch_nanos("1969-12-31T23:59:59Z"), -1_000_000_000);
        assert_eq!(epoch_nanos("1970-01-01T00:00:00Z"), 0);
    }

    #[test]
    fn leap_days_parse_only_in_leap_years() {
        assert!(parse_when("2024-02-29T00:00:00Z", now()).is_ok());
        assert_eq!(time_rejection("2026-02-29T00:00:00Z"), "day is not a day of that month");
    }

    /// Months and years are display units only: the grammar refuses them and names the
    /// whole days the display units stand for, floored as the display floors them.
    #[test]
    fn calendar_units_are_rejected_with_a_days_suggestion() {
        for (value, days) in
            [("2mo", 60), ("3months", 91), ("1y", 365), ("2years", 730), ("3yr", 1_095), ("0y", 0)]
        {
            let hint = time_rejection(value);
            assert!(hint.contains("not a fixed length"), "{value}: {hint}");
            assert!(hint.ends_with(&format!("use days, as in `{days}d`")), "{value}: {hint}");
        }
        assert_eq!(MONTH_SECONDS, 3_044 * DAY_SECONDS / 100);
        assert_eq!(YEAR_SECONDS, 36_525 * DAY_SECONDS / 100);
    }

    #[test]
    fn fractional_ages_are_rejected_with_a_compound_suggestion() {
        let hint = time_rejection("1.5h");
        assert!(hint.contains("1h30m"), "expected a compound suggestion, got {hint:?}");
    }

    #[test]
    fn natural_language_is_rejected() {
        assert!(time_rejection("yesterday").contains("expected `now`"));
        assert!(time_rejection("2 weeks ago").contains("spaces are not part"));
    }

    #[test]
    fn local_timestamps_are_rejected_rather_than_assumed_to_be_utc() {
        // Guessing UTC here would answer a New York prompt several hours off in silence,
        // which is exactly the failure the freshness rules exist to prevent.
        for value in ["2026-08-10", "2026-08-10 12:30", "2026-08-10T12:30:00"] {
            let hint = time_rejection(value);
            assert!(hint.contains("offset"), "{value} should ask for an offset, got {hint:?}");
        }
    }

    #[test]
    fn malformed_times_name_the_grammar() {
        assert!(time_rejection("").contains("expected `now`"));
        assert!(time_rejection("2h30").contains("expected a unit"));
        assert!(time_rejection("5x").contains("unknown age unit"));
        assert!(time_rejection("2026-13-01T00:00:00Z").contains("month must be"));
        assert!(time_rejection("2026-08-10T25:00:00Z").contains("hour must be"));
    }

    #[test]
    fn sizes_accept_decimal_and_binary_units() {
        for (value, expected) in [
            ("512", 512),
            ("512B", 512),
            ("10k", 10_000),
            ("10KB", 10_000),
            ("10M", 10_000_000),
            ("2G", 2_000_000_000),
            ("1T", 1_000_000_000_000),
            ("10Ki", 10_240),
            ("10KiB", 10_240),
            ("1Mi", 1_048_576),
            ("1GiB", 1_073_741_824),
        ] {
            assert_eq!(parse_size(value).expect("parses"), expected, "{value}");
        }
    }

    #[test]
    fn fractional_sizes_scale_exactly() {
        // Integer arithmetic, not floating point: 1.5 GiB is exactly 1610612736 bytes.
        assert_eq!(parse_size("1.5GiB").expect("parses"), 1_610_612_736);
        assert_eq!(parse_size("1.5M").expect("parses"), 1_500_000);
        assert_eq!(parse_size("0.5k").expect("parses"), 500);
        assert_eq!(parse_size("2.25M").expect("parses"), 2_250_000);
    }

    #[test]
    fn size_units_are_case_insensitive() {
        assert_eq!(parse_size("10mb").expect("parses"), parse_size("10MB").expect("parses"));
        assert_eq!(parse_size("1gib").expect("parses"), parse_size("1GiB").expect("parses"));
    }

    #[test]
    fn malformed_sizes_name_the_units() {
        assert!(size_rejection("").contains("expected a byte count"));
        assert!(size_rejection("M").contains("expected a number"));
        assert!(size_rejection("10X").contains("unknown size unit"));
        assert!(size_rejection("1.2.3M").contains("not a number"));
        // A size that cannot fit in a byte count is rejected, never wrapped.
        assert!(size_rejection("99999999P").contains("not a number"));
    }

    #[test]
    fn each_control_limit_is_a_size_or_all_and_names_itself_when_rejected() {
        assert_eq!(parse_control_budget("16M").expect("size"), Some(16_000_000));
        assert_eq!(parse_control_budget("4MiB").expect("size"), Some(4 * 1024 * 1024));
        assert_eq!(parse_control_budget(" ALL ").expect("all"), None);
        assert_eq!(parse_control_line_limit("64KiB").expect("size"), Some(64 * 1024));
        assert_eq!(parse_control_line_limit("all").expect("all"), None);
        for (parse, kind) in [
            (parse_control_budget as fn(&str) -> Result<Option<usize>>, "control budget"),
            (parse_control_line_limit, "control line limit"),
        ] {
            assert_eq!(
                parse("lots").expect_err("not a size").to_string(),
                format!(
                    "invalid {kind} \"lots\": expected a number before the unit, as in `10M`, \
                     or `all` for no bound"
                )
            );
        }
    }

    #[test]
    fn formatting_is_the_exact_inverse_of_parsing() {
        // The watermark contract is about instants, not strings: a rendered
        // scan_started_at must parse back to the instant it came from, or an incremental
        // follow-up query silently shifts its window.
        //
        // Asserted this way rather than as string equality because `SystemTime`
        // granularity is platform-defined — Windows keeps 100-nanosecond FILETIME ticks,
        // so a literal with finer digits cannot survive any round trip through it. What
        // must hold everywhere is that rendering an instant and parsing it back returns
        // that same instant.
        for value in [
            "2026-08-10T18:22:31.482919114Z",
            "1970-01-01T00:00:00.000000000Z",
            "1969-12-31T23:59:59.000000000Z",
            "2024-02-29T12:00:00.000000000Z",
            "1999-12-31T23:59:59.999999999Z",
            "2100-03-01T00:00:00.000000000Z",
        ] {
            let parsed = parse_when(value, now()).expect("parses");
            let rendered = format_rfc3339(parsed);
            let reparsed = parse_when(&rendered, now()).expect("re-parses");
            assert_eq!(parsed, reparsed, "instant round trip for {value} via {rendered}");
        }
    }

    #[test]
    fn whole_second_timestamps_render_byte_for_byte() {
        // Within every platform's precision, the text form is exact too — which is what
        // makes the goldens stable.
        for value in [
            "1970-01-01T00:00:00.000000000Z",
            "2026-08-10T18:22:31.000000000Z",
            "2024-02-29T12:00:00.000000000Z",
        ] {
            let parsed = parse_when(value, now()).expect("parses");
            assert_eq!(format_rfc3339(parsed), value);
        }
    }

    #[test]
    fn integer_nanoseconds_render_byte_for_byte_on_every_platform() {
        assert_eq!(
            format_rfc3339_nanos(1_786_386_151_123_456_789),
            "2026-08-10T18:22:31.123456789Z"
        );
        assert_eq!(format_rfc3339_nanos(-1), "1969-12-31T23:59:59.999999999Z");
    }

    #[test]
    fn formatting_covers_dates_across_leap_and_century_boundaries() {
        let at = |secs: i64| {
            if secs >= 0 {
                UNIX_EPOCH + Duration::from_secs(secs.unsigned_abs())
            } else {
                UNIX_EPOCH - Duration::from_secs(secs.unsigned_abs())
            }
        };
        assert_eq!(format_rfc3339(at(0)), "1970-01-01T00:00:00.000000000Z");
        assert_eq!(format_rfc3339(at(-86_400)), "1969-12-31T00:00:00.000000000Z");
        assert_eq!(format_rfc3339(at(951_782_400)), "2000-02-29T00:00:00.000000000Z");
    }

    #[test]
    fn nanosecond_conversion_survives_both_sides_of_the_epoch() {
        // A 100-nanosecond step, because that is the coarsest granularity any supported
        // platform's `SystemTime` keeps: finer offsets are rounded before this function
        // ever sees them, which would make the test about the clock rather than the
        // conversion.
        const TICK: u64 = 100;
        assert_eq!(system_time_to_nanos(UNIX_EPOCH), Some(0));
        assert_eq!(
            system_time_to_nanos(UNIX_EPOCH + Duration::from_nanos(TICK)),
            Some(i64::try_from(TICK).expect("fits"))
        );
        assert_eq!(
            system_time_to_nanos(UNIX_EPOCH - Duration::from_nanos(TICK)),
            Some(-i64::try_from(TICK).expect("fits"))
        );
    }

    #[test]
    fn parse_instant_accepts_rfc3339_offsets_and_fractional_epoch_and_rejects_relatives() {
        let utc = parse_instant("2026-08-10T18:22:31Z").expect("utc");
        let offset = parse_instant("2026-08-10T10:22:31-08:00").expect("offset");
        let epoch = parse_instant("@1786386151").expect("epoch");
        assert_eq!(utc, offset);
        assert_eq!(utc, epoch);
        assert!(system_time_to_nanos(utc).is_some());

        // Sub-100ns tick behavior (`@0.000000001`): accepted everywhere; Unix retains 1 ns,
        // Windows truncates sub-100ns FILETIME ticks toward 0.
        let tiny = parse_instant("@0.000000001").expect("sub-tick");
        let tiny_ns = system_time_to_nanos(tiny).expect("representable");
        #[cfg(not(windows))]
        assert_eq!(tiny_ns, 1);
        #[cfg(windows)]
        assert!(tiny_ns == 0 || tiny_ns == 1);

        // Relative times, "now", empty, and malformed inputs emit instant-specific hints
        // that never suggest relative ages (`2h`) or `now`.
        for bad in ["", "   ", "now", "NOW", "2h", "7d", "1h30m", "not-a-time", "2026-08-1é"] {
            let err = parse_instant(bad).expect_err(&format!("{bad:?} must fail"));
            let Error::InvalidValue { hint, .. } = err else {
                panic!("expected InvalidValue for {bad:?}, got {err:?}");
            };
            assert!(
                !hint.contains("2h") && !hint.contains("`now`"),
                "instant hint must not mention relative syntax for {bad:?}: {hint}"
            );
        }
    }

    #[test]
    fn parse_instant_enforces_uniform_i64_nanos_bounds_across_platforms() {
        // Signed `i64::MIN` (`@-9223372036.854775808`) is rejected cleanly so no explicit
        // pin can produce `system_time_to_nanos == None`.
        assert!(parse_instant("@-9223372036.854775808").is_err());
        assert!(parse_instant("1677-09-21T00:12:43.145224192Z").is_err());

        // Both signed endpoints within `-i64::MAX..=i64::MAX` survive conversion to nanos
        // in both `@epoch` and RFC 3339 spellings, and pre-epoch sub-100ns fractions agree
        // between RFC 3339 and `@epoch` on every platform (A1).
        let min_ok = parse_instant("@-9223372036.854775807").expect("min representable epoch");
        let min_rfc =
            parse_instant("1677-09-21T00:12:43.145224193Z").expect("min representable rfc3339");
        assert_eq!(min_ok, min_rfc);
        assert!(system_time_to_nanos(min_ok).is_some());
        let max_ok = parse_instant("@9223372036.854775807").expect("max representable epoch");
        let max_rfc =
            parse_instant("2262-04-11T23:47:16.854775807Z").expect("max representable rfc3339");
        assert_eq!(max_ok, max_rfc);
        assert!(system_time_to_nanos(max_ok).is_some());
        assert_eq!(
            parse_instant("1969-12-31T23:59:59.000000001Z").expect("pre-epoch rfc3339"),
            parse_instant("@-0.999999999").expect("pre-epoch epoch"),
            "RFC 3339 and @epoch must truncate pre-epoch sub-100ns ticks identically"
        );

        // Pre-1677, post-2262, and u64-overflowing `@epoch` inputs all emit the identical
        // nanosecond range error on Unix and Windows (A4).
        let low = parse_instant("1600-01-01T00:00:00Z").expect_err("pre-1677");
        let high = parse_instant("2300-01-01T00:00:00Z").expect_err("post-2262");
        let huge_epoch = parse_instant("@99999999999999999999").expect_err("u64 overflow");
        let (
            Error::InvalidValue { hint: low_hint, .. },
            Error::InvalidValue { hint: high_hint, .. },
            Error::InvalidValue { hint: huge_hint, .. },
        ) = (low, high, huge_epoch)
        else {
            panic!("expected InvalidValue range errors");
        };
        assert_eq!(low_hint, high_hint);
        assert_eq!(low_hint, huge_hint);
    }

    #[test]
    fn parse_timestamp_rejects_multibyte_utf8_without_panicking() {
        // Previously sliced `&value[8..10]` inside the two-byte `é` at bytes 9..11.
        assert!(parse_when("2026-08-1é", now()).is_err());
        assert!(parse_instant("2026-08-1é").is_err());
    }
}
