//! The Gregorian fragments: xs:gYear, xs:gYearMonth, xs:gMonth,
//! xs:gMonthDay, xs:gDay (XSD 1.1 Part 2 §3.3.11-15). Each is a
//! [`DateTimeValue`] with only its own fields meaningful and an optional
//! timezone; equality is F&O 3.1 §9.4.10-14's (the starting instants of
//! the two values, in their timezones or the implicit one), and there is
//! no order.

use crate::value::DateTimeValue;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GKind {
    Year,
    YearMonth,
    Month,
    MonthDay,
    Day,
}

impl GKind {
    pub fn local(self) -> &'static str {
        match self {
            GKind::Year => "gYear",
            GKind::YearMonth => "gYearMonth",
            GKind::Month => "gMonth",
            GKind::MonthDay => "gMonthDay",
            GKind::Day => "gDay",
        }
    }

    pub fn type_name(self) -> &'static str {
        match self {
            GKind::Year => "xs:gYear",
            GKind::YearMonth => "xs:gYearMonth",
            GKind::Month => "xs:gMonth",
            GKind::MonthDay => "xs:gMonthDay",
            GKind::Day => "xs:gDay",
        }
    }

    pub fn from_local(local: &str) -> Option<GKind> {
        [GKind::Year, GKind::YearMonth, GKind::Month, GKind::MonthDay, GKind::Day].into_iter().find(|k| k.local() == local)
    }
}

/// The reference year F&O uses for the fragments without one: 1972, a
/// leap year, so --02-29 is a value.
const REF_YEAR: i64 = 1972;

fn timezone(s: &str) -> Option<(&str, Option<i16>)> {
    if let Some(b) = s.strip_suffix('Z') {
        return Some((b, Some(0)));
    }
    if s.len() >= 6 {
        let (b, t) = s.split_at(s.len() - 6);
        let tb = t.as_bytes();
        if (tb[0] == b'+' || tb[0] == b'-') && tb[3] == b':' && tb[1..3].iter().chain(&tb[4..6]).all(u8::is_ascii_digit) {
            let h: i16 = t[1..3].parse().ok()?;
            let m: i16 = t[4..6].parse().ok()?;
            if h > 14 || m > 59 || (h == 14 && m != 0) {
                return None;
            }
            let off = h * 60 + m;
            return Some((b, Some(if tb[0] == b'-' { -off } else { off })));
        }
    }
    Some((s, None))
}

fn two(s: &str) -> Option<u8> {
    (s.len() == 2 && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok()).flatten()
}

fn year(s: &str) -> Option<i64> {
    let (neg, d) = match s.strip_prefix('-') {
        Some(d) => (true, d),
        None => (false, s),
    };
    if d.len() < 4 || (d.len() > 4 && d.starts_with('0')) || !d.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let y: i64 = d.parse().ok()?;
    Some(if neg { -y } else { y })
}

fn days_in(y: i64, m: u8) -> u8 {
    match m {
        2 if (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

/// The lexical form of KIND; None outside it.
pub fn parse(text: &str, kind: GKind) -> Option<DateTimeValue> {
    let s = text.trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\r'));
    let (body, tz) = timezone(s)?;
    let mut v = DateTimeValue { year: REF_YEAR, month: 12, day: 31, hour: 0, minute: 0, second: 0, fraction: 0.0, tz };
    match kind {
        GKind::Year => v.year = year(body)?,
        GKind::YearMonth => {
            let (y, m) = body.rsplit_once('-')?;
            v.year = year(y)?;
            v.month = two(m)?;
            v.day = 1;
        }
        GKind::Month => {
            v.month = two(body.strip_prefix("--")?)?;
            v.day = 1;
        }
        GKind::MonthDay => {
            let (m, d) = body.strip_prefix("--")?.split_once('-')?;
            v.month = two(m)?;
            v.day = two(d)?;
        }
        GKind::Day => {
            v.month = 1;
            v.day = two(body.strip_prefix("---")?)?;
        }
    }
    if v.month == 0 || v.month > 12 || v.day == 0 || v.day > days_in(if matches!(kind, GKind::MonthDay) { REF_YEAR } else { v.year }, v.month) {
        return None;
    }
    if kind == GKind::Year {
        v.month = 1;
        v.day = 1;
    }
    Some(v)
}

/// Is TEXT a good KIND but for a year past this kernel's range (an i64)?
/// Such a value exists in XSD and not here: FODT0001 rather than the
/// FORG0001 of a malformed one (QT3 cbcl-cast-gYear-001; -002's bad month
/// stays FORG0001).
pub fn year_out_of_range(text: &str, kind: GKind) -> bool {
    let s = text.trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\r'));
    let (sign, s) = match s.strip_prefix('-') {
        Some(r) => ("-", r),
        None => ("", s),
    };
    let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    let digits = &s[..end];
    digits.len() > 4 && !digits.starts_with('0') && digits.parse::<i64>().is_err() && parse(&format!("{sign}1972{}", &s[end..]), kind).is_some()
}

/// A date or dateTime's fragment of KIND (F&O 3.1 §19.3.1), its timezone
/// kept.
pub fn from_date(d: &DateTimeValue, kind: GKind) -> DateTimeValue {
    let mut v = DateTimeValue { year: REF_YEAR, month: 1, day: 1, hour: 0, minute: 0, second: 0, fraction: 0.0, tz: d.tz };
    match kind {
        GKind::Year => v.year = d.year,
        GKind::YearMonth => {
            v.year = d.year;
            v.month = d.month;
        }
        GKind::Month => v.month = d.month,
        GKind::MonthDay => {
            v.month = d.month;
            v.day = d.day;
        }
        GKind::Day => v.day = d.day,
    }
    v
}

/// The canonical form: the fragment's fields, then the timezone (`Z` at
/// zero).
pub fn canonical(v: &DateTimeValue, kind: GKind) -> String {
    let y = || {
        let a = v.year.abs();
        let digits = if a < 10000 { format!("{a:04}") } else { a.to_string() };
        if v.year < 0 { format!("-{digits}") } else { digits }
    };
    let mut s = match kind {
        GKind::Year => y(),
        GKind::YearMonth => format!("{}-{:02}", y(), v.month),
        GKind::Month => format!("--{:02}", v.month),
        GKind::MonthDay => format!("--{:02}-{:02}", v.month, v.day),
        GKind::Day => format!("---{:02}", v.day),
    };
    match v.tz {
        None => {}
        Some(0) => s.push('Z'),
        Some(t) => s.push_str(&format!("{}{:02}:{:02}", if t < 0 { '-' } else { '+' }, t.abs() / 60, t.abs() % 60)),
    }
    s
}

/// op:gYear-equal and its kin (F&O 3.1 §9.4.10-14): the starting instants,
/// each in its timezone or the implicit one (UTC).
pub fn equal(a: &DateTimeValue, b: &DateTimeValue) -> bool {
    crate::duration::timeline_nanos(a) == crate::duration::timeline_nanos(b)
}
