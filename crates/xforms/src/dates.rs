//! The date, time and duration arithmetic of XForms 1.1 §7.9, as
//! form-functions.lisp's helpers do it (PARSE-DATE-PARTS, DAYS-FROM-CIVIL,
//! CIVIL-FROM-DAYS, FORMAT-DATE-TIME, PARSE-DURATION).

pub struct DateParts {
    pub y: i64,
    pub mo: i64,
    pub d: i64,
    pub h: i64,
    pub mi: i64,
    pub s: f64,
    pub tz: Option<i64>,
}

fn digits(s: &str) -> bool {
    !s.is_empty() && s.chars().all(|c| c.is_ascii_digit())
}

fn leap(y: i64) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}

fn days_in_month(y: i64, m: i64) -> i64 {
    if m == 2 {
        if leap(y) {
            29
        } else {
            28
        }
    } else {
        [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][(m - 1) as usize]
    }
}

fn tz_minutes(tz: &str) -> Option<i64> {
    if tz == "Z" {
        return Some(0);
    }
    let sign = match tz.chars().next()? {
        '+' => 1,
        '-' => -1,
        _ => return None,
    };
    let (h, m) = (&tz[1..3], &tz[4..6]);
    Some(sign * (60 * h.parse::<i64>().ok()? + m.parse::<i64>().ok()?))
}

/// S as a lexical xsd:date (TIME false) or xsd:dateTime (TIME true).
pub fn parse_date_parts(s: &str, time: bool) -> Option<DateParts> {
    let neg = s.starts_with('-');
    let body = if neg { &s[1..] } else { s };
    let dash = body.find('-')?;
    let ys = &body[..dash];
    if ys.len() < 4 || !digits(ys) {
        return None;
    }
    let rest = &body[dash + 1..];
    if rest.len() < 5 || !digits(&rest[0..2]) || &rest[2..3] != "-" || !digits(&rest[3..5]) {
        return None;
    }
    let (mo, d) = (rest[0..2].parse::<i64>().ok()?, rest[3..5].parse::<i64>().ok()?);
    let mut tail = &rest[5..];
    let (mut h, mut mi, mut sec) = (0, 0, 0.0);
    if time {
        if !tail.starts_with('T') || tail.len() < 9 {
            return None;
        }
        let t = &tail[1..];
        if !digits(&t[0..2]) || &t[2..3] != ":" || !digits(&t[3..5]) || &t[5..6] != ":" || !digits(&t[6..8]) {
            return None;
        }
        h = t[0..2].parse().ok()?;
        mi = t[3..5].parse().ok()?;
        let mut end = 8;
        if t[8..].starts_with('.') {
            let frac: usize = t[9..].chars().take_while(|c| c.is_ascii_digit()).count();
            if frac == 0 {
                return None;
            }
            end = 9 + frac;
        }
        sec = t[6..end].parse().ok()?;
        tail = &t[end..];
    }
    let tz = if tail.is_empty() {
        None
    } else if tail == "Z" || (tail.len() == 6 && (tail.starts_with('+') || tail.starts_with('-')) && digits(&tail[1..3]) && &tail[3..4] == ":" && digits(&tail[4..6])) {
        Some(tz_minutes(tail)?)
    } else {
        return None;
    };
    let y = ys.parse::<i64>().ok()? * if neg { -1 } else { 1 };
    if !((1..=12).contains(&mo) && 1 <= d && d <= days_in_month(y, mo)) {
        return None;
    }
    if !((h < 24 && mi < 60 && sec < 60.0) || (h == 24 && mi == 0 && sec == 0.0)) {
        return None;
    }
    Some(DateParts { y, mo, d, h, mi, s: sec, tz })
}

/// Days from 1970-01-01 to the proleptic Gregorian date Y-M-D.
pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2).div_euclid(5) + d - 1;
    let doe = yoe * 365 + yoe.div_euclid(4) - yoe.div_euclid(100) + doy;
    era * 146097 + doe - 719468
}

pub fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe.div_euclid(1460) + doe.div_euclid(36524) - doe.div_euclid(146096)).div_euclid(365);
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe.div_euclid(4) - yoe.div_euclid(100));
    let mp = (5 * doy + 2).div_euclid(153);
    let d = doy - (153 * mp + 2).div_euclid(5) + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Seconds from the epoch, normalized to UTC (no timezone: UTC).
pub fn date_time_seconds(p: &DateParts) -> f64 {
    (86400 * days_from_civil(p.y, p.mo, p.d) + 3600 * p.h + 60 * p.mi) as f64 + p.s - (60 * p.tz.unwrap_or(0)) as f64
}

/// SECONDS from the epoch as a lexical xsd:dateTime in timezone TZ minutes.
pub fn format_date_time(seconds: f64, tz: i64) -> String {
    let total = seconds + (60 * tz) as f64;
    let days = (total / 86400.0).floor();
    let rem = total - days * 86400.0;
    let (y, m, d) = civil_from_days(days as i64);
    let h = (rem / 3600.0).floor();
    let r = rem - h * 3600.0;
    let mi = (r / 60.0).floor();
    let s = (r - mi * 60.0).floor();
    let zone = if tz == 0 { "Z".to_string() } else { format!("{}{:02}:{:02}", if tz < 0 { "-" } else { "+" }, tz.abs() / 60, tz.abs() % 60) };
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}{zone}", h as i64, mi as i64, s as i64)
}

pub struct Duration {
    pub sign: f64,
    pub y: f64,
    pub mo: f64,
    pub d: f64,
    pub h: f64,
    pub mi: f64,
    pub s: f64,
}

/// S as a lexical xsd:duration.
pub fn parse_duration(s: &str) -> Option<Duration> {
    if s == "P" || s == "-P" || s.ends_with('T') {
        return None;
    }
    let (sign, body) = match s.strip_prefix('-') {
        Some(b) => (-1.0, b),
        None => (1.0, s),
    };
    let body = body.strip_prefix('P')?;
    let (date, time) = match body.split_once('T') {
        Some((a, b)) => (a, Some(b)),
        None => (body, None),
    };
    let mut out = Duration { sign, y: 0.0, mo: 0.0, d: 0.0, h: 0.0, mi: 0.0, s: 0.0 };
    fn fields(text: &str, designators: &[char], decimal_last: bool, out: &mut [f64]) -> Option<()> {
        let mut rest = text;
        let mut at = 0;
        while !rest.is_empty() {
            let end = rest.find(|c: char| !c.is_ascii_digit() && c != '.')?;
            let (num, des) = (&rest[..end], rest[end..].chars().next()?);
            let k = designators.iter().position(|d| *d == des)?;
            if k < at || num.is_empty() {
                return None;
            }
            if num.contains('.') && !(decimal_last && k == designators.len() - 1) {
                return None;
            }
            out[k] = num.parse().ok()?;
            at = k + 1;
            rest = &rest[end + 1..];
        }
        Some(())
    }
    let mut dv = [0.0; 3];
    fields(date, &['Y', 'M', 'D'], false, &mut dv)?;
    let mut tv = [0.0; 3];
    if let Some(t) = time {
        fields(t, &['H', 'M', 'S'], true, &mut tv)?;
    }
    (out.y, out.mo, out.d) = (dv[0], dv[1], dv[2]);
    (out.h, out.mi, out.s) = (tv[0], tv[1], tv[2]);
    Some(out)
}

/// Now, as seconds from the epoch: the kernel's clock (fn:current-dateTime's).
pub fn now_seconds() -> f64 {
    let v = xdm::rt::fn_current_datetime();
    match v.first() {
        Some(xdm::rt::Item::Atomic(xdm::AtomicValue::DateTime(d))) => d.timeline_seconds(true),
        _ => 0.0,
    }
}
