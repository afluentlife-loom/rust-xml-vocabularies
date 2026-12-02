//! Dates and times — the Rust tier's step 46a. A child module of `rt`.
//!
//! The current instant (F&O 3.1 §9.7): one value per transformation, in the
//! implicit timezone. Both come from the host's clock (crate::host, cl
//! plan-0559) and are PINNED together at the first reading of either, so
//! fn:current-dateTime, fn:current-date, fn:current-time,
//! fn:implicit-timezone and every comparison that applies the implicit
//! timezone answer one instant and one timezone until the pin is reset
//! (F&O 3.1 §15.4); every host this crate gives answers UTC, as the engine
//! (*DEFAULT-IMPLICIT-TIMEZONE-MINUTES* 0). The instant's SOURCE is
//! implementation-defined: the XDM_CURRENT_DATETIME variable, through the
//! host's environment, when set — the ratchet sets it to the instant it gave
//! the engine, so the two sides compare equal — and the host's clock
//! otherwise.
//!
//! The component-extraction functions (F&O 3.1 §9.5) over the kernel's
//! date, time and dateTime values. Those that answer a duration
//! (timezone-from-*) wait for the kernel's durations.

use super::*;
use crate::rt::coerce;
use crate::value::DateTimeValue;
use std::cell::Cell;

thread_local! {
    static NOW: Cell<Option<DateTimeValue>> = const { Cell::new(None) };
    static IMPLICIT: Cell<Option<i16>> = const { Cell::new(None) };
}

/// Forget the pinned instant and implicit timezone: a new transformation
/// reads the clock (or the variable) afresh.
pub fn current_datetime_reset() {
    NOW.with(|n| n.set(None));
    IMPLICIT.with(|t| t.set(None));
}

thread_local! {
    /// The queries live on this thread ([`QueryClock`]).
    static QUERIES: Cell<usize> = const { Cell::new(0) };
}

/// One query's hold on the clock (cl plan-0536, decision 935; cl plan-0559
/// R1): the first live on its thread resets the pin, so each query reads a
/// new instant — on a host with no threads as natively — and one made while
/// another lives (a nested evaluation: fn:transform's, a compile-time fold)
/// keeps its query's. F&O 3.1 §15.4 asks stability within a query only.
pub struct QueryClock(());

impl QueryClock {
    pub fn enter() -> QueryClock {
        QUERIES.with(|q| {
            if q.get() == 0 {
                current_datetime_reset();
            }
            q.set(q.get() + 1);
        });
        QueryClock(())
    }
}

impl Drop for QueryClock {
    fn drop(&mut self) {
        let _ = QUERIES.try_with(|q| q.set(q.get().saturating_sub(1)));
    }
}

/// The implicit timezone in minutes east of UTC (F&O 3.1 §9.1.1's "the
/// implicit timezone"): the host clock's, pinned at the first reading.
pub fn implicit_timezone_minutes() -> i16 {
    IMPLICIT
        .try_with(|t| {
            if let Some(m) = t.get() {
                return m;
            }
            let m = crate::host::now().implicit_timezone;
            t.set(Some(m));
            m
        })
        .unwrap_or(0)
}

/// Days since 1970-01-01 → (year, month, day), proleptic Gregorian.
fn civil_from_days(z: i64) -> (i64, u8, u8) {
    let z = z + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u8;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u8;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// The host clock's instant, in the (pinned) implicit timezone.
fn now_from_clock() -> DateTimeValue {
    let tz = implicit_timezone_minutes();
    let secs = crate::host::now().unix_seconds + tz as i64 * 60;
    let (year, month, day) = civil_from_days(secs.div_euclid(86_400));
    let rem = secs.rem_euclid(86_400);
    DateTimeValue {
        year,
        month,
        day,
        hour: (rem / 3600) as u8,
        minute: ((rem % 3600) / 60) as u8,
        second: (rem % 60) as u8,
        fraction: 0.0,
        tz: Some(tz),
    }
}

/// The transformation's current instant, pinned on first use.
fn now() -> DateTimeValue {
    NOW.with(|n| {
        if let Some(v) = n.get() {
            return v;
        }
        let v = crate::host::var("XDM_CURRENT_DATETIME")
            .and_then(|s| crate::value::parse_date_time(&s, true, true))
            .unwrap_or_else(now_from_clock);
        n.set(Some(v));
        v
    })
}

/// fn:current-dateTime (F&O 3.1 §15.4.1).
pub fn fn_current_datetime<'d>() -> Seq<'d> {
    vec![Item::Atomic(AtomicValue::DateTime(now()))]
}

/// fn:current-date: the date part of the current instant, its timezone kept.
pub fn fn_current_date<'d>() -> Seq<'d> {
    let v = now();
    vec![Item::Atomic(AtomicValue::Date(DateTimeValue { hour: 0, minute: 0, second: 0, fraction: 0.0, ..v }))]
}

/// fn:current-time: the time part of the current instant, its timezone kept.
pub fn fn_current_time<'d>() -> Seq<'d> {
    let v = now();
    vec![Item::Atomic(AtomicValue::Time(DateTimeValue { year: 1972, month: 12, day: 31, ..v }))]
}

/// Which component a *-from-* function extracts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateField {
    Year,
    Month,
    Day,
    Hours,
    Minutes,
    Seconds,
}

/// Which type a *-from-* function takes: its argument must be that type
/// (an untypedAtomic is cast to it), or XPTY0004.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DateKind {
    Date,
    Time,
    DateTime,
}

/// fn:year-from-date, fn:hours-from-dateTime, … (F&O 3.1 §9.5): the
/// component FIELD of a KIND value, the empty sequence for the empty
/// sequence. Seconds are an xs:decimal (with the fraction); every other
/// component an xs:integer — the year as written, so a negative year
/// answers negative.
pub fn fn_date_component<'d>(seq: &[Item<'_>], kind: DateKind, field: DateField, what: &str) -> XdmResult<Seq<'d>> {
    let sig = match kind {
        DateKind::Date => crate::entry_signature!("fn:year-from-date#1"),
        DateKind::DateTime => crate::entry_signature!("fn:year-from-dateTime#1"),
        DateKind::Time => crate::entry_signature!("fn:hours-from-time#1"),
    };
    let seq = coerce::entry_arg(sig, 0, seq, false)?;
    fn_date_component_body(&seq, kind, field, what)
}

/// [`fn_date_component`]'s body: its arguments converted — the compiled tier's by [`fn_date_component`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_date_component_body<'d>(seq: &[Item<'_>], kind: DateKind, field: DateField, what: &str) -> XdmResult<Seq<'d>> {
    let v = match seq {
        [] => return Ok(Vec::new()),
        [one] => one.atomize()?,
        _ => return Err(XdmError::new("XPTY0004", format!("{what}: a sequence of more than one item"))),
    };
    let dt = match (kind, v) {
        (DateKind::Date, AtomicValue::Date(d)) | (DateKind::Time, AtomicValue::Time(d)) | (DateKind::DateTime, AtomicValue::DateTime(d)) => d,
        (_, AtomicValue::UntypedAtomic(s)) => {
            let (wd, wt) = match kind {
                DateKind::Date => (true, false),
                DateKind::Time => (false, true),
                DateKind::DateTime => (true, true),
            };
            crate::value::parse_date_time(&s, wd, wt)
                .ok_or_else(|| XdmError::new("FORG0001", format!("{what}: cannot cast \"{s}\"")))?
        }
        (_, other) => return Err(XdmError::new("XPTY0004", format!("{what}: an {} is not the type it takes", other.type_name()))),
    };
    Ok(match field {
        DateField::Year => integer(dt.year),
        DateField::Month => integer(dt.month as i64),
        DateField::Day => integer(dt.day as i64),
        DateField::Hours => integer(dt.hour as i64),
        DateField::Minutes => integer(dt.minute as i64),
        DateField::Seconds => {
            let text = if dt.fraction == 0.0 {
                format!("{}", dt.second)
            } else {
                let f = format!("{:.9}", dt.fraction);
                let f = f.trim_end_matches('0');
                format!("{}{}", dt.second, &f[1..])
            };
            match crate::value::Decimal::parse(&text) {
                Some(d) => vec![Item::Atomic(AtomicValue::Decimal(d))],
                None => integer(dt.second as i64),
            }
        }
    })
}

/// fn:dateTime($arg1 as xs:date?, $arg2 as xs:time?) (F&O 3.1 §9.3.1): the
/// empty sequence when either is; FORG0008 when both carry timezones that
/// differ; the one timezone otherwise.
pub fn fn_datetime<'d>(date: &[Item<'_>], time: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let sig = crate::entry_signature!("fn:dateTime#2");
    let date = coerce::entry_arg(sig, 0, date, false)?;
    let time = coerce::entry_arg(sig, 1, time, false)?;
    fn_datetime_body(&date, &time)
}

/// [`fn_datetime`]'s body: its arguments converted — the compiled tier's by [`fn_datetime`], the
/// interpreter's by its door, by its own version's row (plan-0134 S2).
pub fn fn_datetime_body<'d>(date: &[Item<'_>], time: &[Item<'_>]) -> XdmResult<Seq<'d>> {
    let d = match fn_date_arg(date, DateKind::Date)? {
        None => return Ok(Vec::new()),
        Some(d) => d,
    };
    let t = match fn_date_arg(time, DateKind::Time)? {
        None => return Ok(Vec::new()),
        Some(t) => t,
    };
    let tz = match (d.tz, t.tz) {
        (Some(a), Some(b)) if a != b => return Err(XdmError::new("FORG0008", "fn:dateTime: the date and the time have different timezones")),
        (Some(a), _) => Some(a),
        (None, b) => b,
    };
    Ok(vec![Item::Atomic(AtomicValue::DateTime(DateTimeValue {
        year: d.year,
        month: d.month,
        day: d.day,
        hour: t.hour,
        minute: t.minute,
        second: t.second,
        fraction: t.fraction,
        tz,
    }))])
}

fn fn_date_arg(seq: &[Item<'_>], kind: DateKind) -> XdmResult<Option<DateTimeValue>> {
    let v = match seq {
        [] => return Ok(None),
        [one] => one.atomize()?,
        _ => return Err(XdmError::new("XPTY0004", "fn:dateTime: a sequence of more than one item")),
    };
    match (kind, v) {
        (DateKind::Date, AtomicValue::Date(d)) | (DateKind::Time, AtomicValue::Time(d)) => Ok(Some(d)),
        (_, AtomicValue::UntypedAtomic(s)) => crate::value::parse_date_time(&s, kind == DateKind::Date, kind == DateKind::Time)
            .map(Some)
            .ok_or_else(|| XdmError::new("FORG0001", format!("fn:dateTime: cannot cast \"{s}\""))),
        (_, other) => Err(XdmError::new("XPTY0004", format!("fn:dateTime: an {} is not the type it takes", other.type_name()))),
    }
}
