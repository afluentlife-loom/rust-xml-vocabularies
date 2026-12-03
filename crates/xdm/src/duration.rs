//! Durations, and the arithmetic of dates and times with them.
//!
//! xs:duration and its two totally ordered subtypes (XSD 1.1 Part 2
//! §3.3.6, XSD 1.1 Part 2 §3.4.26, §3.4.27): a value is a count of MONTHS and a count of
//! SECONDS, kept apart because a month has no fixed length. Seconds are
//! held as nanoseconds in an `i128` — exact to the ninth decimal place,
//! which is past what the QT3 corpus writes; the Lisp engine keeps a
//! rational, and a tenth place is where the two would part.
//!
//! The operators are F&O 3.1 §8 (durations) and §9.6-9.7 (dates and times
//! with durations), dispatched from `rt::arith` and `rt`'s comparison.

use crate::error::{XdmError, XdmResult};
use crate::value::{AtomicValue, DateTimeValue, Decimal};

pub const NANOS: i128 = 1_000_000_000;

/// Which of the three duration types a value is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DurKind {
    Duration,
    DayTime,
    YearMonth,
}

impl DurKind {
    pub fn type_name(self) -> &'static str {
        match self {
            DurKind::Duration => "xs:duration",
            DurKind::DayTime => "xs:dayTimeDuration",
            DurKind::YearMonth => "xs:yearMonthDuration",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DurationValue {
    pub months: i64,
    pub nanos: i128,
    pub kind: DurKind,
}

fn overflow(what: &str) -> XdmError {
    XdmError::new("FODT0002", format!("{what}: duration overflow"))
}

/// The largest month count and second count this kernel admits: seconds
/// within an i64, the limit QT3's cbcl-* cases are written around (two
/// dates 5×10^16 years apart differ by more: FODT0001; a constructed
/// P18446744073709551614D is past it: FODT0002, which those cases accept).
/// F&O 3.1 §10.1.1 leaves the limits to the implementation.
const MAX_MONTHS: i64 = i64::MAX / 2;
const MAX_NANOS: i128 = i64::MAX as i128 * NANOS;

impl DurationValue {
    pub fn new(months: i64, nanos: i128, kind: DurKind) -> XdmResult<DurationValue> {
        if months.abs() > MAX_MONTHS || nanos.abs() > MAX_NANOS {
            return Err(overflow("a duration"));
        }
        Ok(DurationValue { months, nanos, kind })
    }

    /// The lexical form PnYnMnDTnHnMnS (XSD 1.1 §3.3.6.2) as KIND: a
    /// dayTimeDuration admits no Y or M before T, a yearMonthDuration
    /// nothing after it. None outside the lexical space.
    pub fn parse(text: &str, kind: DurKind) -> Option<DurationValue> {
        let s = text.trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\r'));
        let (neg, body) = match s.strip_prefix('-') {
            Some(b) => (true, b),
            None => (false, s),
        };
        let body = body.strip_prefix('P')?;
        if body.is_empty() || body.ends_with('T') {
            return None;
        }
        let (date, time) = match body.split_once('T') {
            Some((d, t)) => (d, Some(t)),
            None => (body, None),
        };
        let mut months: i128 = 0;
        let mut nanos: i128 = 0;
        let mut any = false;
        let mut rest = date;
        for (unit, scale) in [('Y', 12i128), ('M', 1), ('D', 0)] {
            if let Some(i) = rest.find(unit) {
                let digits = &rest[..i];
                if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                // a value past range is still in the lexical space: saturate,
                // and `checked' answers FODT0002 (cbcl-cast-duration-001)
                let n: i128 = digits.parse().unwrap_or(i128::MAX);
                if unit == 'D' {
                    nanos = nanos.saturating_add(n.saturating_mul(86_400 * NANOS));
                } else {
                    months = months.saturating_add(n.saturating_mul(scale));
                }
                any = true;
                rest = &rest[i + 1..];
            }
        }
        if !rest.is_empty() {
            return None;
        }
        if let Some(t) = time {
            let mut rest = t;
            let mut any_time = false;
            for (unit, secs) in [('H', 3600i128), ('M', 60)] {
                if let Some(i) = rest.find(unit) {
                    let digits = &rest[..i];
                    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                        return None;
                    }
                    let n: i128 = digits.parse().unwrap_or(i128::MAX);
                    nanos = nanos.saturating_add(n.saturating_mul(secs * NANOS));
                    any_time = true;
                    rest = &rest[i + 1..];
                }
            }
            if let Some(num) = rest.strip_suffix('S') {
                let (whole, frac) = match num.split_once('.') {
                    Some((w, f)) => (w, f),
                    None => (num, ""),
                };
                if whole.is_empty() || !whole.bytes().all(|b| b.is_ascii_digit()) || !frac.bytes().all(|b| b.is_ascii_digit()) || (num.contains('.') && frac.is_empty()) {
                    return None;
                }
                let w: i128 = whole.parse().unwrap_or(i128::MAX);
                let mut f = frac.to_string();
                if f.len() > 9 {
                    // past the ninth place: refused rather than rounded
                    if f[9..].bytes().any(|b| b != b'0') {
                        return None;
                    }
                    f.truncate(9);
                }
                while f.len() < 9 {
                    f.push('0');
                }
                nanos = nanos.saturating_add(w.saturating_mul(NANOS)).saturating_add(f.parse::<i128>().ok()?);
                any_time = true;
                rest = "";
            }
            if !rest.is_empty() || !any_time {
                return None;
            }
            any = true;
        }
        if !any {
            return None;
        }
        match kind {
            DurKind::DayTime if months != 0 || date.contains('Y') || date.contains('M') => return None,
            DurKind::YearMonth if time.is_some() || date.contains('D') => return None,
            _ => {}
        }
        let months = i64::try_from(months).unwrap_or(i64::MAX);
        let sign = if neg { -1 } else { 1 };
        // unbounded here: the caller's `checked` says FODT0002 past the limits
        Some(DurationValue { months: sign * months, nanos: sign as i128 * nanos, kind })
    }

    /// The value, or FODT0002 when it is past this kernel's limits.
    pub fn checked(self) -> XdmResult<DurationValue> {
        DurationValue::new(self.months, self.nanos, self.kind)
    }

    /// The canonical lexical form (XSD 1.1 §3.3.6.2, F&O 3.1 §8.1): zero is
    /// `PT0S` (`P0M` for a yearMonthDuration); otherwise the nonzero
    /// components, seconds without trailing zeros.
    pub fn canonical(&self) -> String {
        let neg = self.months < 0 || self.nanos < 0;
        let m = self.months.unsigned_abs();
        let n = self.nanos.unsigned_abs();
        if m == 0 && n == 0 {
            return if self.kind == DurKind::YearMonth { "P0M".into() } else { "PT0S".into() };
        }
        let mut s = String::new();
        if neg {
            s.push('-');
        }
        s.push('P');
        let (y, mo) = (m / 12, m % 12);
        if y > 0 {
            s.push_str(&format!("{y}Y"));
        }
        if mo > 0 {
            s.push_str(&format!("{mo}M"));
        }
        let ns = NANOS as u128;
        let total_secs = n / ns;
        let frac = n % ns;
        let (d, h, mi, sec) = (total_secs / 86_400, (total_secs % 86_400) / 3600, (total_secs % 3600) / 60, total_secs % 60);
        if d > 0 {
            s.push_str(&format!("{d}D"));
        }
        if h > 0 || mi > 0 || sec > 0 || frac > 0 {
            s.push('T');
            if h > 0 {
                s.push_str(&format!("{h}H"));
            }
            if mi > 0 {
                s.push_str(&format!("{mi}M"));
            }
            if sec > 0 || frac > 0 {
                s.push_str(&sec.to_string());
                if frac > 0 {
                    let f = format!("{frac:09}");
                    s.push('.');
                    s.push_str(f.trim_end_matches('0'));
                }
                s.push('S');
            }
        }
        s
    }

    /// The value cast to KIND (F&O 3.1 §19.3.2): the other part dropped.
    pub fn as_kind(&self, kind: DurKind) -> DurationValue {
        match kind {
            DurKind::Duration => DurationValue { kind, ..*self },
            DurKind::DayTime => DurationValue { months: 0, nanos: self.nanos, kind },
            DurKind::YearMonth => DurationValue { months: self.months, nanos: 0, kind },
        }
    }

    /// Seconds as an xs:decimal.
    pub fn seconds_decimal(&self) -> Decimal {
        Decimal::new(self.nanos, 9).normalized()
    }
}


/// Equality (F&O 3.1 §8.2.1): months and seconds both equal, whatever the
/// subtypes.
pub fn duration_equal(a: &DurationValue, b: &DurationValue) -> bool {
    a.months == b.months && a.nanos == b.nanos
}

/// Order (F&O 3.1 §8.2.2-3): defined within a totally ordered subtype only.
pub fn duration_order(a: &DurationValue, b: &DurationValue) -> XdmResult<std::cmp::Ordering> {
    match (a.kind, b.kind) {
        (DurKind::DayTime, DurKind::DayTime) => Ok(a.nanos.cmp(&b.nanos)),
        (DurKind::YearMonth, DurKind::YearMonth) => Ok(a.months.cmp(&b.months)),
        _ => Err(XdmError::new("XPTY0004", format!("no order is defined between {} and {}", a.kind.type_name(), b.kind.type_name()))),
    }
}

// ---- the timeline -------------------------------------------------------

/// Nanoseconds from 1970-01-01T00:00:00Z of V, its timezone applied (the
/// implicit one, the host clock's pinned, when it has none; cl plan-0559);
/// a time is on 1972-12-31.
pub fn timeline_nanos(v: &DateTimeValue) -> i128 {
    let days = v.epoch_days();
    let secs = days * 86_400 + v.hour as i128 * 3600 + v.minute as i128 * 60 + v.second as i128 - v.tz.unwrap_or_else(crate::rt::implicit_timezone_minutes) as i128 * 60;
    secs * NANOS + fraction_nanos(v.fraction)
}

fn fraction_nanos(f: f64) -> i128 {
    (f * 1e9).round() as i128
}

/// V moved by NANOS on its own clock (its timezone kept).
fn add_nanos(v: &DateTimeValue, nanos: i128, what: &str) -> XdmResult<DateTimeValue> {
    let local = v.epoch_days() * 86_400 * NANOS
        + (v.hour as i128 * 3600 + v.minute as i128 * 60 + v.second as i128) * NANOS
        + fraction_nanos(v.fraction);
    let t = local.checked_add(nanos).ok_or_else(|| XdmError::new("FODT0001", format!("{what}: overflow")))?;
    let day_n = 86_400 * NANOS;
    let days = t.div_euclid(day_n);
    let rem = t.rem_euclid(day_n);
    let days = i64::try_from(days).map_err(|_| XdmError::new("FODT0001", format!("{what}: overflow")))?;
    if days.abs() > 365 * 1_000_000_000 {
        return Err(XdmError::new("FODT0001", format!("{what}: a year beyond this kernel's range")));
    }
    let (y, m, d) = crate::value::civil_from_days(days);
    let secs = rem / NANOS;
    Ok(DateTimeValue {
        year: y,
        month: m,
        day: d,
        hour: (secs / 3600) as u8,
        minute: ((secs % 3600) / 60) as u8,
        second: (secs % 60) as u8,
        fraction: (rem % NANOS) as f64 / 1e9,
        tz: v.tz,
    })
}

/// V plus MONTHS (F&O 3.1 §9.7.5, XSD Appendix E): the year and month
/// moved, the day pinned to the new month's last when past it.
fn add_months(v: &DateTimeValue, months: i64, what: &str) -> XdmResult<DateTimeValue> {
    let total = (v.year as i128) * 12 + (v.month as i128 - 1) + months as i128;
    let year = i64::try_from(total.div_euclid(12)).map_err(|_| XdmError::new("FODT0001", format!("{what}: overflow")))?;
    if year.abs() > 1_000_000_000 {
        return Err(XdmError::new("FODT0001", format!("{what}: a year beyond this kernel's range")));
    }
    let month = (total.rem_euclid(12) + 1) as u8;
    let day = v.day.min(crate::value::days_in_month(year, month));
    Ok(DateTimeValue { year, month, day, ..*v })
}

/// A date, time or dateTime plus (or minus) a duration.
pub fn shift(v: &DateTimeValue, d: &DurationValue, subtract: bool, is_time: bool, what: &str) -> XdmResult<DateTimeValue> {
    let (months, nanos) = if subtract { (-d.months, -d.nanos) } else { (d.months, d.nanos) };
    if is_time {
        // a time wraps around midnight on its own clock (F&O 3.1 §9.7.12)
        let mut r = add_nanos(v, nanos, what)?;
        r.year = 1972;
        r.month = 12;
        r.day = 31;
        return Ok(r);
    }
    let moved = add_months(v, months, what)?;
    add_nanos(&moved, nanos, what)
}

/// Two dates, times or dateTimes subtracted (F&O 3.1 §9.7.2-4): a
/// dayTimeDuration, each value's timezone (or the implicit one) applied.
pub fn difference(a: &DateTimeValue, b: &DateTimeValue) -> XdmResult<DurationValue> {
    DurationValue::new(0, timeline_nanos(a) - timeline_nanos(b), DurKind::DayTime)
        .map_err(|_| XdmError::new("FODT0001", "date/time subtraction: the difference overflows a dayTimeDuration"))
}

/// A duration times a number (F&O 3.1 §8.4.3): FOCA0005 for NaN, FODT0002
/// for an infinite or overflowing result; rounded half up at the
/// smallest unit (a month, a nanosecond).
pub fn multiply(d: &DurationValue, x: f64, what: &str) -> XdmResult<DurationValue> {
    if x.is_nan() {
        return Err(XdmError::new("FOCA0005", format!("{what}: NaN")));
    }
    if x.is_infinite() {
        return Err(overflow(what));
    }
    let round_half_up = |v: f64| (v + 0.5).floor();
    // an integral factor multiplies exactly
    if x.fract() == 0.0 && x.abs() < 9.0e15 {
        let k = x as i128;
        return match d.kind {
            DurKind::YearMonth => DurationValue::new(i64::try_from((d.months as i128).checked_mul(k).ok_or_else(|| overflow(what))?).map_err(|_| overflow(what))?, 0, d.kind),
            DurKind::DayTime => DurationValue::new(0, d.nanos.checked_mul(k).ok_or_else(|| overflow(what))?, d.kind),
            DurKind::Duration => Err(XdmError::new("XPTY0004", format!("{what}: arithmetic is not defined for xs:duration"))),
        };
    }
    match d.kind {
        DurKind::YearMonth => {
            let m = round_half_up(d.months as f64 * x);
            if !m.is_finite() || m.abs() > MAX_MONTHS as f64 {
                return Err(overflow(what));
            }
            DurationValue::new(m as i64, 0, d.kind)
        }
        DurKind::DayTime => {
            let n = round_half_up(d.nanos as f64 * x);
            if !n.is_finite() || n.abs() > MAX_NANOS as f64 {
                return Err(overflow(what));
            }
            DurationValue::new(0, n as i128, d.kind)
        }
        DurKind::Duration => Err(XdmError::new("XPTY0004", format!("{what}: arithmetic is not defined for xs:duration"))),
    }
}

/// A duration divided by a number (F&O 3.1 §8.4.4): FODT0002 when the
/// divisor is zero, FOCA0005 when it is NaN.
pub fn divide(d: &DurationValue, x: f64, what: &str) -> XdmResult<DurationValue> {
    if x == 0.0 {
        return Err(overflow(what));
    }
    if x.is_nan() {
        return Err(XdmError::new("FOCA0005", format!("{what}: NaN")));
    }
    // an integral divisor divides exactly, rounding half up
    if x.fract() == 0.0 && x.abs() < 9.0e15 && d.kind != DurKind::Duration {
        let k = x as i128;
        let n = if d.kind == DurKind::YearMonth { d.months as i128 } else { d.nanos };
        let (n, k) = if k < 0 { (-n, -k) } else { (n, k) };
        let q = (2 * n + k).div_euclid(2 * k);
        return if d.kind == DurKind::YearMonth {
            DurationValue::new(i64::try_from(q).map_err(|_| overflow(what))?, 0, d.kind)
        } else {
            DurationValue::new(0, q, d.kind)
        };
    }
    multiply(d, 1.0 / x, what)
}

/// A duration divided by another of its subtype (F&O 3.1 §8.4.5-6): an
/// xs:decimal, FOAR0001 when the divisor is zero.
pub fn ratio(a: &DurationValue, b: &DurationValue, what: &str) -> XdmResult<AtomicValue> {
    let (x, y) = match (a.kind, b.kind) {
        (DurKind::DayTime, DurKind::DayTime) => (a.nanos, b.nanos),
        (DurKind::YearMonth, DurKind::YearMonth) => (a.months as i128, b.months as i128),
        _ => return Err(XdmError::new("XPTY0004", format!("{what}: division is not defined between {} and {}", a.kind.type_name(), b.kind.type_name()))),
    };
    if y == 0 {
        return Err(XdmError::new("FOAR0001", format!("{what}: division by a zero duration")));
    }
    // exact when it terminates within 18 places, rounded there otherwise
    let scale = 18u32;
    let n = x.checked_mul(10i128.pow(scale)).ok_or_else(|| overflow(what))?;
    let (q, r) = (n / y, n % y);
    let q = if r.unsigned_abs() * 2 >= y.unsigned_abs() { if (n < 0) != (y < 0) { q - 1 } else { q + 1 } } else { q };
    Ok(AtomicValue::Decimal(Decimal::new(q, scale).normalized()))
}

/// Addition or subtraction of two durations of one totally ordered
/// subtype (F&O 3.1 §8.4.1-2); xs:duration itself has neither.
pub fn add(a: &DurationValue, b: &DurationValue, subtract: bool, what: &str) -> XdmResult<DurationValue> {
    let sign = if subtract { -1 } else { 1 };
    match (a.kind, b.kind) {
        (DurKind::DayTime, DurKind::DayTime) => DurationValue::new(0, a.nanos.checked_add(sign as i128 * b.nanos).ok_or_else(|| overflow(what))?, DurKind::DayTime),
        (DurKind::YearMonth, DurKind::YearMonth) => DurationValue::new(a.months.checked_add(sign * b.months).ok_or_else(|| overflow(what))?, 0, DurKind::YearMonth),
        _ => Err(XdmError::new("XPTY0004", format!("{what}: not defined between {} and {}", a.kind.type_name(), b.kind.type_name()))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lexical_and_canonical() {
        let d = DurationValue::parse("P1Y2M3DT4H5M6.5S", DurKind::Duration).unwrap();
        assert_eq!(d.canonical(), "P1Y2M3DT4H5M6.5S");
        assert_eq!(DurationValue::parse("PT36H", DurKind::DayTime).unwrap().canonical(), "P1DT12H");
        assert_eq!(DurationValue::parse("-P0Y", DurKind::YearMonth).unwrap().canonical(), "P0M");
        assert_eq!(DurationValue::parse("PT0S", DurKind::DayTime).unwrap().canonical(), "PT0S");
        for bad in ["P", "PT", "P1D2", "1D", "P1.5D", "PT1.S", "P-1D"] {
            assert_eq!(DurationValue::parse(bad, DurKind::Duration), None, "{bad}");
        }
        assert_eq!(DurationValue::parse("P1Y", DurKind::DayTime), None);
        assert_eq!(DurationValue::parse("P1D", DurKind::YearMonth), None);
    }
}
