//! fn:format-integer (F&O 3.1 §4.6.1) and fn:format-date / -time /
//! -dateTime (§9.8.4), ported from the CL engine (src/fn/format-integer.lisp,
//! src/fn/format-datetime.lisp): the picture grammars and their errors
//! (FODF1310 for an integer picture, FOFD1340 / FOFD1350 for a date one),
//! digit families, grouping templates, English words, the numbering
//! sequences the engine supports, the ISO week, the timezone forms and the
//! IANA places it recognizes. Words in another language are CLDR's rule
//! sets on the CL side; here they are not yet, by name.

use crate::plan::not_yet_error;
use std::cell::RefCell;
use xdm::{AtomicValue, XdmError, XdmResult};

thread_local! {
    static ND: RefCell<Option<std::rc::Rc<xdm::regex::Compiled>>> = const { RefCell::new(None) };
}

/// Is C in Unicode category Nd?
pub fn is_nd(c: char) -> bool {
    if c.is_ascii_digit() {
        return true;
    }
    if c.is_ascii() {
        return false;
    }
    ND.with(|nd| {
        let mut nd = nd.borrow_mut();
        let re = nd.get_or_insert_with(|| xdm::regex::compile(r"^\p{Nd}$", "").expect("a category class"));
        re.is_match(c.encode_utf8(&mut [0; 4])).unwrap_or(false)
    })
}

/// The zero of C's decimal digit family: the start of its run of Nd
/// characters, counted in tens.
pub fn family_zero(c: char) -> Option<char> {
    if !is_nd(c) {
        return None;
    }
    let mut start = c as u32;
    while start > 0 && char::from_u32(start - 1).is_some_and(is_nd) {
        start -= 1;
    }
    let v = (c as u32 - start) % 10;
    char::from_u32(c as u32 - v)
}

fn digit_value(c: char) -> u32 {
    family_zero(c).map(|z| c as u32 - z as u32).unwrap_or(0)
}

fn in_family(ascii: &str, zero: char) -> String {
    ascii.chars().map(|c| char::from_u32(zero as u32 + (c as u32 - '0' as u32)).unwrap_or(c)).collect()
}

fn fodf(picture: &str, why: &str) -> XdmError {
    XdmError::new("FODF1310", format!("fn:format-integer: invalid picture \"{picture}\": {why}"))
}

/// Grouping separator: a character whose category is none of Nd, Nl, No,
/// Lu, Ll, Lt, Lm, Lo.
fn grouping_sign(c: char) -> bool {
    !(c.is_numeric() || c.is_alphabetic())
}

#[derive(Clone, Copy, PartialEq)]
enum Variant {
    None,
    Ordinal,
    Cardinal,
}

fn parse_modifier(picture: &str, m: &str) -> XdmResult<(Variant, Option<String>)> {
    let c: Vec<char> = m.chars().collect();
    let variant = match c.first() {
        Some('o') => Variant::Ordinal,
        Some('c') => Variant::Cardinal,
        _ => Variant::None,
    };
    let mut i = if variant == Variant::None { 0 } else { 1 };
    let mut detail = None;
    if variant != Variant::None && c.get(i) == Some(&'(') {
        let close = c.iter().rposition(|x| *x == ')');
        match close {
            Some(cl) if cl > i + 1 => {
                detail = Some(c[i + 1..cl].iter().collect());
                i = cl + 1;
            }
            _ => return Err(fodf(picture, "the format modifier's parentheses must enclose at least one character")),
        }
    }
    if matches!(c.get(i), Some('a' | 't')) {
        i += 1;
    }
    if i != c.len() {
        return Err(fodf(picture, "the format modifier must match ^([co](\\(.+\\))?)?[at]?$"));
    }
    Ok((variant, detail))
}

fn check_digit_pattern(picture: &str, token: &[char]) -> XdmResult<char> {
    let (mut zero, mut seen_mandatory, mut previous_sign) = (None, false, false);
    for (i, &c) in token.iter().enumerate() {
        if is_nd(c) {
            let z = family_zero(c).expect("Nd");
            if zero.is_some_and(|zz| zz != z) {
                return Err(fodf(picture, "its digits are from more than one digit family"));
            }
            zero = Some(z);
            seen_mandatory = true;
            previous_sign = false;
        } else if c == '#' {
            if seen_mandatory {
                return Err(fodf(picture, "an optional-digit-sign follows a mandatory-digit-sign"));
            }
            previous_sign = false;
        } else if grouping_sign(c) {
            if i == 0 || i == token.len() - 1 || previous_sign {
                return Err(fodf(picture, "a grouping separator is at an end, or next to another"));
            }
            previous_sign = true;
        } else {
            return Err(fodf(picture, "it contains a digit but does not match ^((\\p{Nd}|#|[^\\p{N}\\p{L}])+?)$"));
        }
    }
    Ok(zero.unwrap_or('0'))
}

/// (separators as (position, char), regular).
fn grouping_template(token: &[char]) -> (Vec<(usize, char)>, bool) {
    let mut pairs = Vec::new();
    let mut slots = 0;
    for &c in token.iter().rev() {
        if is_nd(c) || c == '#' {
            slots += 1;
        } else {
            pairs.push((slots, c));
        }
    }
    pairs.reverse();
    let Some(g) = pairs.iter().map(|p| p.0).min() else { return (pairs, false) };
    let ch = pairs[0].1;
    let regular = g > 0 && pairs.iter().all(|(p, c)| *c == ch && p % g == 0) && (g..slots).step_by(g).all(|m| pairs.iter().any(|(p, _)| *p == m));
    if regular {
        (vec![(g, ch)], true)
    } else {
        (pairs, false)
    }
}

fn fmt_digit_pattern(n: u128, picture: &str, token: &[char]) -> XdmResult<String> {
    let zero = check_digit_pattern(picture, token)?;
    let width = token.iter().filter(|c| is_nd(**c)).count();
    let digits = n.to_string();
    let s: Vec<char> = in_family(&format!("{}{digits}", "0".repeat(width.saturating_sub(digits.len()))), zero).chars().collect();
    let (pairs, regular) = grouping_template(token);
    let mut out = String::new();
    for (i, c) in s.iter().enumerate() {
        let from_right = s.len() - i;
        let sep = if regular {
            (from_right < s.len() && i > 0 && from_right % pairs[0].0 == 0).then_some(pairs[0].1)
        } else if i > 0 {
            pairs.iter().find(|(p, _)| *p == from_right).map(|(_, c)| *c)
        } else {
            None
        };
        if let Some(sep) = sep {
            out.push(sep);
        }
        out.push(*c);
    }
    Ok(out)
}

fn alpha(mut n: u128, alphabet: &[char]) -> String {
    let k = alphabet.len() as u128;
    let mut out = Vec::new();
    while n > 0 {
        let r = (n - 1) % k;
        out.push(alphabet[r as usize]);
        n = (n - 1) / k;
    }
    out.iter().rev().collect()
}

fn roman(mut n: u128, upper: bool) -> String {
    if n == 0 {
        return "0".into();
    }
    let pairs = [(1000, "M"), (900, "CM"), (500, "D"), (400, "CD"), (100, "C"), (90, "XC"), (50, "L"), (40, "XL"), (10, "X"), (9, "IX"), (5, "V"), (4, "IV"), (1, "I")];
    let mut s = String::new();
    for (v, r) in pairs {
        while n >= v {
            s.push_str(r);
            n -= v;
        }
    }
    if upper {
        s
    } else {
        s.to_lowercase()
    }
}

const UNITS: [&str; 20] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen"];
const TENS: [&str; 10] = ["", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];
const ORD_UNITS: [&str; 20] = ["zeroth", "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth", "eleventh", "twelfth", "thirteenth", "fourteenth", "fifteenth", "sixteenth", "seventeenth", "eighteenth", "nineteenth"];

/// English words for N, SaxonJ-HE 13.0's shape (the engine's %INT-WORDS):
/// a scale then " and " when the rest is under a hundred.
fn words(n: u128, ord: bool) -> String {
    fn scale(n: u128, unit: u128, name: &str, ord: bool) -> String {
        let (q, r) = (n / unit, n % unit);
        let head = format!("{} {name}", words(q, false));
        if r == 0 {
            if ord {
                format!("{head}th")
            } else {
                head
            }
        } else {
            format!("{head}{}{}", if r < 100 { " and " } else { " " }, words(r, ord))
        }
    }
    if n < 20 {
        return (if ord { ORD_UNITS } else { UNITS })[n as usize].to_string();
    }
    if n < 100 {
        let tw = TENS[(n / 10) as usize];
        return if n % 10 == 0 {
            if ord {
                format!("{}ieth", &tw[..tw.len() - 1])
            } else {
                tw.to_string()
            }
        } else {
            format!("{tw}-{}", words(n % 10, ord))
        };
    }
    if n < 1000 {
        return scale(n, 100, "hundred", ord);
    }
    if n < 1_000_000 {
        return scale(n, 1000, "thousand", ord);
    }
    if n < 1_000_000_000 {
        return scale(n, 1_000_000, "million", ord);
    }
    scale(n, 1_000_000_000, "billion", ord)
}

fn words_cased(n: u128, token: &str, ord: bool) -> String {
    let w = words(n, ord);
    match token {
        "w" => w,
        "W" => w.to_uppercase(),
        _ => {
            let mut out = String::new();
            for (i, part) in w.split_inclusive([' ', '-']).enumerate() {
                let _ = i;
                let (word, sep) = match part.char_indices().last() {
                    Some((j, c)) if c == ' ' || c == '-' => (&part[..j], &part[j..]),
                    _ => (part, ""),
                };
                if word == "and" || word.is_empty() {
                    out.push_str(word);
                } else {
                    let mut cs = word.chars();
                    out.extend(cs.next().map(|c| c.to_ascii_uppercase()));
                    out.push_str(cs.as_str());
                }
                out.push_str(sep);
            }
            out
        }
    }
}

fn ordinal_suffix(n: u128) -> &'static str {
    match (n % 100, n % 10) {
        (11..=13, _) => "th",
        (_, 1) => "st",
        (_, 2) => "nd",
        (_, 3) => "rd",
        _ => "th",
    }
}

/// The numbering sequences beyond the five the section lists that the
/// engine supports: circled digits (0-50), parenthesised and full-stop
/// digits (1-20), the Greek alphabets, Japanese numerals (1-9999).
fn sequence(n: u128, token: &[char]) -> Option<String> {
    let [t] = token else { return None };
    let ranged = |ranges: &[(u128, u32, u128)]| ranges.iter().find(|(first, _, count)| n >= *first && n < first + count).and_then(|(first, start, _)| char::from_u32(start + (n - first) as u32)).map(String::from);
    match *t as u32 {
        0x2460 => {
            if n == 0 {
                Some("\u{24EA}".into())
            } else {
                ranged(&[(1, 0x2460, 20), (21, 0x3251, 15), (36, 0x32B1, 15)])
            }
        }
        0x2474 if n > 0 => ranged(&[(1, 0x2474, 20)]),
        0x2488 if n > 0 => ranged(&[(1, 0x2488, 20)]),
        0x0391 if n > 0 => Some(alpha(n, &(0x391..=0x3A9u32).filter(|c| *c != 0x3A2).filter_map(char::from_u32).collect::<Vec<_>>())),
        0x03B1 if n > 0 => Some(alpha(n, &(0x3B1..=0x3C9u32).filter(|c| *c != 0x3C2).filter_map(char::from_u32).collect::<Vec<_>>())),
        0x4E00 if n > 0 && n < 10000 => {
            let digits: Vec<char> = "〇一二三四五六七八九".chars().collect();
            let mut out = String::new();
            let mut m = n;
            for (unit, mark) in [(1000, '千'), (100, '百'), (10, '十')] {
                let q = m / unit;
                if q > 0 {
                    if q > 1 {
                        out.push(digits[q as usize]);
                    }
                    out.push(mark);
                }
                m %= unit;
            }
            if m > 0 {
                out.push(digits[m as usize]);
            }
            Some(out)
        }
        _ => None,
    }
}

fn fmt_token(n: u128, token: &[char], picture: &str, variant: Variant, detail: Option<&str>, language: Option<&str>) -> XdmResult<String> {
    let t: String = token.iter().collect();
    let decimal = |s: String| if variant == Variant::Ordinal { format!("{s}{}", ordinal_suffix(n)) } else { s };
    if token.iter().any(|c| is_nd(*c)) {
        return Ok(decimal(fmt_digit_pattern(n, picture, token)?));
    }
    let latin: Vec<char> = ('a'..='z').collect();
    Ok(match t.as_str() {
        "a" => {
            if n == 0 {
                "0".into()
            } else {
                alpha(n, &latin)
            }
        }
        "A" => {
            if n == 0 {
                "0".into()
            } else {
                alpha(n, &latin).to_uppercase()
            }
        }
        "i" => roman(n, false),
        "I" => roman(n, true),
        "w" | "W" | "Ww" => {
            // a language CLDR has rule-based number formats for is spelled
            // by those rules (xdm::rbnf over the generated CLDR table, the
            // engine's INT-WORDS-IN-LANGUAGE): the ordinal's o(…) string or
            // the cardinal's c(…); English without a `-x-' code, and any
            // language without rules, is the English hand table
            if let (Some(l), Ok(m)) = (language, i128::try_from(n)) {
                let ordinal = (variant == Variant::Ordinal).then(|| detail.unwrap_or(""));
                let cardinal_detail = if variant == Variant::Cardinal { detail } else { None };
                match xdm::rbnf::words_in_language(m, &t, l, ordinal, cardinal_detail) {
                    Some(Ok(w)) => return Ok(w),
                    // a rule set CLDR leaves without a rule for N (the
                    // engine signals it as an error too)
                    Some(Err(e)) => return Err(not_yet_error("kernel refusal", format!("CLDR number words in {l}: {}", e.0))),
                    None => {}
                }
            }
            words_cased(n, &t, variant == Variant::Ordinal)
        }
        _ => match sequence(n, token) {
            Some(s) => s,
            None => decimal(n.to_string()),
        },
    })
}

/// fn:format-integer(N, PICTURE, LANGUAGE).
pub fn format_integer(n: &xdm::value::Int, picture: &str, language: Option<&str>) -> XdmResult<String> {
    // the tokens format a magnitude up to u128; past i128 is the kernel's limit
    let Some(n) = n.to_i128() else {
        return Err(crate::plan::limit_error("FOAR0002", "fn:format-integer of an integer beyond the kernel's i128"));
    };
    let (token, modifier) = match picture.rfind(';') {
        Some(p) => (&picture[..p], &picture[p + 1..]),
        None => (picture, ""),
    };
    if token.is_empty() {
        return Err(fodf(picture, "the primary format token must not be zero-length"));
    }
    let (variant, detail) = parse_modifier(picture, modifier)?;
    let token: Vec<char> = token.chars().collect();
    let s = fmt_token(n.unsigned_abs(), &token, picture, variant, detail.as_deref(), language)?;
    Ok(if n < 0 { format!("-{s}") } else { s })
}

// ---- format-date / -time / -dateTime ----------------------------------

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    Date,
    Time,
    DateTime,
}

#[derive(Default, Clone, Debug)]
struct Comps {
    year: Option<i64>,
    month: Option<i64>,
    day: Option<i64>,
    hour: Option<i64>,
    minute: Option<i64>,
    second: Option<i64>,
    fraction: Option<String>,
    tz: Option<i64>,
}

/// The components sliced from the value's canonical rendering, as the
/// engine's %DT-COMPONENTS reads them.
fn components(v: &AtomicValue) -> Comps {
    let mut s = v.string_value();
    let mut c = Comps::default();
    if s.ends_with('Z') {
        s.pop();
        c.tz = Some(0);
    } else if s.len() >= 6 {
        let b = s.as_bytes();
        let n = b.len();
        if (b[n - 6] == b'+' || b[n - 6] == b'-') && b[n - 3] == b':' {
            let sign = if b[n - 6] == b'-' { -1 } else { 1 };
            let h: i64 = s[n - 5..n - 3].parse().unwrap_or(0);
            let m: i64 = s[n - 2..].parse().unwrap_or(0);
            c.tz = Some(sign * (h * 60 + m));
            s.truncate(n - 6);
        }
    }
    let (date, time) = match s.find('T') {
        Some(t) => (Some(s[..t].to_string()), Some(s[t + 1..].to_string())),
        None if s.contains(':') => (None, Some(s.clone())),
        None => (Some(s.clone()), None),
    };
    if let Some(d) = date {
        let n = d.len();
        c.day = d[n - 2..].parse().ok();
        c.month = d[n - 5..n - 3].parse().ok();
        c.year = d[..n - 6].parse().ok();
    }
    if let Some(t) = time {
        c.hour = t[..2].parse().ok();
        c.minute = t[3..5].parse().ok();
        let sec = &t[6..];
        match sec.split_once('.') {
            Some((a, b)) => {
                c.second = a.parse().ok();
                c.fraction = Some(b.to_string());
            }
            None => c.second = sec.parse().ok(),
        }
    }
    c
}

/// Days since 1970-01-01.
fn day_number(y: i64, m: i64, d: i64) -> i64 {
    // days from civil (proleptic Gregorian)
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn day_of_week(y: i64, m: i64, d: i64) -> i64 {
    (day_number(y, m, d) + 3).rem_euclid(7) + 1
}

fn day_of_year(y: i64, m: i64, d: i64) -> i64 {
    day_number(y, m, d) - day_number(y, 1, 1) + 1
}

fn iso_week(y: i64, m: i64, d: i64) -> i64 {
    let thursday = day_number(y, m, d) + 4 - day_of_week(y, m, d);
    let wy = if thursday < day_number(y, 1, 1) {
        y - 1
    } else if thursday >= day_number(y + 1, 1, 1) {
        y + 1
    } else {
        y
    };
    (thursday - day_number(wy, 1, 1)).div_euclid(7) + 1
}

fn iso_week_of_month(y: i64, m: i64, d: i64) -> i64 {
    let thursday = day_number(y, m, d) + 4 - day_of_week(y, m, d);
    let first = day_number(y, m, 1);
    let first_thursday = first + (4 - day_of_week(y, m, 1)).rem_euclid(7);
    if thursday < first_thursday {
        let (py, pm) = if m == 1 { (y - 1, 12) } else { (y, m - 1) };
        let last = day_number(if pm == 12 { py + 1 } else { py }, if pm == 12 { 1 } else { pm + 1 }, 1) - day_number(py, pm, 1);
        return iso_week_of_month(py, pm, last);
    }
    (thursday - first_thursday).div_euclid(7) + 1
}

fn fofd(msg: impl Into<String>) -> XdmError {
    XdmError::new("FOFD1340", format!("invalid picture: {}", msg.into()))
}

fn parse_width(w: &str) -> XdmResult<(Option<usize>, Option<usize>)> {
    let (lo, hi) = match w.split_once('-') {
        Some((a, b)) => (a, Some(b)),
        None => (w, None),
    };
    let num = |s: &str| -> XdmResult<Option<usize>> {
        if s == "*" {
            return Ok(None);
        }
        if !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()) {
            let n: usize = s.parse().map_err(|_| fofd(format!("malformed width modifier {w}")))?;
            if n == 0 {
                return Err(fofd(format!("a width must be at least 1: {w}")));
            }
            return Ok(Some(n));
        }
        Err(fofd(format!("malformed width modifier {w}")))
    };
    let wmin = num(lo)?;
    let wmax = match hi {
        Some(h) => num(h)?,
        None => None,
    };
    if let (Some(a), Some(b)) = (wmin, wmax) {
        if b < a {
            return Err(fofd(format!("maximum width {b} is below minimum {a}")));
        }
    }
    Ok((wmin, wmax))
}

struct Marker {
    component: char,
    first: String,
    second: Option<char>,
    wmin: Option<usize>,
    wmax: Option<usize>,
}

fn parse_marker(m: &str) -> XdmResult<Marker> {
    if m.is_empty() {
        return Err(fofd("an empty variable marker"));
    }
    let (body, width) = match m.rfind(',') {
        Some(c) => (&m[..c], Some(&m[c + 1..])),
        None => (m, None),
    };
    let mut chars = body.chars();
    let component = chars.next().expect("non-empty");
    let mods: Vec<char> = chars.collect();
    let second = (mods.len() > 1).then(|| *mods.last().expect("non-empty")).filter(|c| "atco".contains(*c));
    let first: String = if second.is_some() { mods[..mods.len() - 1].iter().collect() } else { mods.iter().collect() };
    let (wmin, wmax) = match width {
        Some(w) => parse_width(w)?,
        None => (None, None),
    };
    Ok(Marker { component, first, second, wmin, wmax })
}

/// fn:format-integer of N with TOKEN as the whole primary token, its
/// FODF1310 re-raised as FOFD1340.
fn fi(n: i64, token: &str, ordinal: bool) -> XdmResult<String> {
    format_integer(&n.into(), &format!("{token};{}", if ordinal { "o" } else { "" }), None).map_err(|e| if e.code == "FODF1310" { fofd(e.message) } else { e })
}

fn decimal_pattern(t: &str) -> bool {
    t.chars().any(is_nd)
}

fn digit_signs(t: &str) -> usize {
    t.chars().filter(|c| is_nd(*c) || *c == '#').count()
}

fn widen(token: &str, wmin: usize, from_left: bool) -> String {
    let zero = token.chars().find(|c| is_nd(*c)).and_then(family_zero).unwrap_or('0');
    let mut chars: Vec<char> = token.chars().collect();
    let mut count = chars.iter().filter(|c| is_nd(**c)).count();
    let mut hashes: Vec<usize> = (0..chars.len()).filter(|i| chars[*i] == '#').collect();
    if !from_left {
        hashes.reverse();
    }
    for i in hashes {
        if count < wmin {
            chars[i] = zero;
            count += 1;
        }
    }
    let extra = std::iter::repeat_n(zero, wmin.saturating_sub(count));
    if from_left {
        chars.into_iter().chain(extra).collect()
    } else {
        extra.chain(chars).collect()
    }
}

fn present_int(n: i64, first: &str, second: Option<char>, wmin: Option<usize>) -> XdmResult<String> {
    let token = if first.is_empty() { "1" } else { first };
    let ordinal = second == Some('o');
    if decimal_pattern(token) {
        return fi(n, &match wmin {
            Some(w) => widen(token, w, false),
            None => token.to_string(),
        }, ordinal);
    }
    let s = fi(n, token, ordinal)?;
    Ok(match wmin {
        Some(w) if s.chars().count() < w => format!("{s}{}", " ".repeat(w - s.chars().count())),
        _ => s,
    })
}

fn present_name(name: &str, presentation: &str, wmax: Option<usize>) -> String {
    let s = match presentation {
        "N" => name.to_uppercase(),
        "n" => name.to_lowercase(),
        _ => name.to_string(),
    };
    match wmax {
        Some(w) if s.chars().count() > w => s.chars().take(w).collect(),
        _ => s,
    }
}

fn name_width(wmin: Option<usize>, wmax: Option<usize>) -> Option<usize> {
    match (wmin, wmax) {
        (Some(a), Some(b)) => Some(b.min(a.max(3))),
        (Some(_), None) => None,
        (None, b) => b,
    }
}

fn numeric_tz(minutes: i64, token: &str, second: Option<char>) -> String {
    if second == Some('t') && minutes == 0 {
        return "Z".into();
    }
    let chars: Vec<char> = token.chars().collect();
    let sep = chars.iter().position(|c| !(is_nd(*c) || *c == '#'));
    let digits = digit_signs(token);
    let zero = chars.iter().find(|c| is_nd(**c)).and_then(|c| family_zero(*c)).unwrap_or('0');
    let (h, m) = (minutes.abs() / 60, minutes.abs() % 60);
    let d = |n: i64, w: usize| in_family(&format!("{n:0w$}"), zero);
    let sign = if minutes < 0 { "-" } else { "+" };
    let body = match sep {
        Some(p) => format!("{}{}{}", d(h, digit_signs(&chars[..p].iter().collect::<String>())), chars[p], d(m, 2)),
        None if digits <= 2 => format!("{}{}", d(h, digits.max(1)), if m == 0 { String::new() } else { format!(":{}", d(m, 2)) }),
        None => format!("{}{}", d(h, digits - 2), d(m, 2)),
    };
    format!("{sign}{body}")
}

fn military_tz(minutes: i64) -> String {
    let (h, m) = (minutes / 60, minutes % 60);
    if m != 0 {
        return numeric_tz(minutes, "01:01", None);
    }
    match h {
        0 => "Z".into(),
        1..=12 => "ABCDEFGHIKLM".chars().nth((h - 1) as usize).expect("letter").to_string(),
        -12..=-1 => "NOPQRSTUVWXY".chars().nth((-h - 1) as usize).expect("letter").to_string(),
        _ => numeric_tz(minutes, "01:01", None),
    }
}

fn format_tz(tz: Option<i64>, mk: &Marker, gmt: bool, namer: &dyn Fn(i64) -> Option<String>) -> String {
    let first = (!mk.first.is_empty()).then_some(mk.first.as_str());
    let Some(minutes) = tz else {
        return if first == Some("Z") { "J".into() } else { String::new() };
    };
    let name = if matches!(first, Some("N" | "n" | "Nn")) { namer(minutes) } else { None };
    let s = match (&name, first) {
        (Some(n), _) => n.clone(),
        (None, Some("Z")) => military_tz(minutes),
        (None, Some(f)) if decimal_pattern(f) => numeric_tz(minutes, f, mk.second),
        (None, None) if mk.wmax.is_some_and(|w| w < 5) => numeric_tz(minutes, "00", mk.second),
        _ => numeric_tz(minutes, "01:01", mk.second),
    };
    if gmt && name.is_none() && first != Some("Z") {
        format!("GMT{s}")
    } else {
        s
    }
}

fn format_year(y: i64, mk: &Marker, era: bool) -> XdmResult<String> {
    let token = if mk.first.is_empty() { "1" } else { mk.first.as_str() };
    let w = decimal_pattern(token).then(|| digit_signs(token));
    let n = mk.wmax.or(w.filter(|w| *w >= 2));
    let v = match n {
        Some(n) if n < 19 => y.abs() % 10i64.pow(n as u32),
        _ => y.abs(),
    };
    let s = present_int(v, &mk.first, mk.second, mk.wmin)?;
    Ok(if y < 0 && !era { format!("-{s}") } else { s })
}

fn truncate_digits(s: &str, limit: usize) -> String {
    let mut chars: Vec<char> = s.chars().collect();
    while chars.iter().filter(|c| is_nd(**c)).count() > limit {
        chars.pop();
        if chars.last().is_some_and(|c| !is_nd(*c)) {
            chars.pop();
        }
    }
    chars.into_iter().collect()
}

fn trim_optional_zeros(s: &str, mandatory: usize) -> String {
    let mut chars: Vec<char> = s.chars().collect();
    while !chars.is_empty() && chars.iter().filter(|c| is_nd(**c)).count() > mandatory && chars.last().is_some_and(|c| is_nd(*c) && digit_value(*c) == 0) {
        chars.pop();
        if chars.last().is_some_and(|c| !is_nd(*c)) {
            chars.pop();
        }
    }
    chars.into_iter().collect()
}

fn format_fraction(digits: &str, mk: &Marker) -> XdmResult<String> {
    let mut p = if mk.first.is_empty() { "1".to_string() } else { mk.first.clone() };
    if !decimal_pattern(&p) {
        return Ok(digits.to_string());
    }
    if mk.wmax.is_none() && p.chars().count() == 1 {
        p.push_str(&"#".repeat(digits.len().saturating_sub(1)));
    }
    if let Some(w) = mk.wmin {
        if w > p.chars().filter(|c| is_nd(*c)).count() {
            p = widen(&p, w, true);
        }
    }
    if let Some(w) = mk.wmax {
        let ds = digit_signs(&p);
        if ds < w {
            p.push_str(&"#".repeat(w - ds));
        }
    }
    let rev: String = digits.chars().rev().collect();
    let rev = rev.trim_start_matches('0');
    let value: i64 = if rev.is_empty() { 0 } else { rev.chars().take(18).collect::<String>().parse().unwrap_or(0) };
    let rp: String = p.chars().rev().collect();
    let s: String = fi(value, &rp, false)?.chars().rev().collect();
    let s = truncate_digits(&s, digit_signs(&p));
    Ok(trim_optional_zeros(&s, p.chars().filter(|c| is_nd(*c)).count()))
}

const MONTHS: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const DAYS: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
const MONTHS_DE: [&str; 12] = ["Januar", "Februar", "März", "April", "Mai", "Juni", "Juli", "August", "September", "Oktober", "November", "Dezember"];
const DAYS_DE: [&str; 7] = ["Montag", "Dienstag", "Mittwoch", "Donnerstag", "Freitag", "Samstag", "Sonntag"];

const DESIGNATORS: [&str; 28] = ["AD", "AH", "AME", "AM", "AP", "AS", "BE", "CB", "CE", "CL", "CS", "EE", "FE", "ISO", "JE", "KE", "KY", "ME", "MS", "NS", "OS", "RS", "SE", "SH", "SS", "TE", "VE", "VS"];

#[derive(Clone, Copy, PartialEq)]
enum Lang {
    En,
    De,
    Fallback,
}

fn unavailable(kind: Kind, what: char) -> XdmError {
    XdmError::new("FOFD1350", format!("format-{kind:?}: component [{what}] not available in this value"))
}

fn picture_out(c: &Comps, picture: &str, kind: Kind, lang: Lang, namer: &dyn Fn(i64) -> Option<String>) -> XdmResult<String> {
    let era = picture.contains("[E");
    let p: Vec<char> = picture.chars().collect();
    let mut out = String::new();
    let mut i = 0;
    while i < p.len() {
        let ch = p[i];
        if ch == '[' && p.get(i + 1) == Some(&'[') {
            out.push('[');
            i += 2;
            continue;
        }
        if ch == ']' && p.get(i + 1) == Some(&']') {
            out.push(']');
            i += 2;
            continue;
        }
        if ch != '[' {
            out.push(ch);
            i += 1;
            continue;
        }
        let close = p[i..].iter().position(|c| *c == ']').map(|k| i + k).ok_or_else(|| fofd(format!("unclosed marker in {picture}")))?;
        let text: String = p[i + 1..close].iter().filter(|c| !matches!(c, ' ' | '\t' | '\n' | '\r')).collect();
        let mk = parse_marker(&text)?;
        let comp = mk.component;
        if !"YMDdFWwHhPmsfZzCE".contains(comp) {
            return Err(fofd(format!("[{comp}] is not a component specifier")));
        }
        if (kind == Kind::Date && "HhPmsf".contains(comp)) || (kind == Kind::Time && "YMDdFWwE".contains(comp)) {
            return Err(unavailable(kind, comp));
        }
        let get = |v: Option<i64>| v.ok_or_else(|| unavailable(kind, comp));
        let named = |default: &str| (if mk.first.is_empty() { default } else { mk.first.as_str() }).starts_with(['N', 'n']);
        let s = match comp {
            'Y' => format_year(get(c.year)?, &mk, era)?,
            'M' => {
                let m = get(c.month)?;
                if named("1") {
                    present_name((if lang == Lang::De { MONTHS_DE } else { MONTHS })[(m - 1) as usize], &mk.first, name_width(mk.wmin, mk.wmax))
                } else {
                    present_int(m, &mk.first, mk.second, mk.wmin)?
                }
            }
            'D' => present_int(get(c.day)?, &mk.first, mk.second, mk.wmin)?,
            'd' => present_int(day_of_year(get(c.year)?, get(c.month)?, get(c.day)?), &mk.first, mk.second, mk.wmin)?,
            'F' => {
                let dw = day_of_week(get(c.year)?, get(c.month)?, get(c.day)?);
                if named("n") {
                    let pres = if mk.first.is_empty() { "Nn" } else { mk.first.as_str() };
                    present_name((if lang == Lang::De { DAYS_DE } else { DAYS })[(dw - 1) as usize], pres, name_width(mk.wmin, mk.wmax))
                } else {
                    present_int(dw, &mk.first, mk.second, mk.wmin)?
                }
            }
            'W' => present_int(iso_week(get(c.year)?, get(c.month)?, get(c.day)?), &mk.first, mk.second, mk.wmin)?,
            'w' => present_int(iso_week_of_month(get(c.year)?, get(c.month)?, get(c.day)?), &mk.first, mk.second, mk.wmin)?,
            'H' => present_int(get(c.hour)?, &mk.first, mk.second, mk.wmin)?,
            'h' => {
                let h = get(c.hour)? % 12;
                present_int(if h == 0 { 12 } else { h }, &mk.first, mk.second, mk.wmin)?
            }
            'P' => {
                let s = if get(c.hour)? < 12 { "am" } else { "pm" };
                let s = match mk.first.as_str() {
                    "N" => s.to_uppercase(),
                    "Nn" => format!("{}{}", s[..1].to_uppercase(), &s[1..]),
                    _ => s.to_string(),
                };
                match mk.wmax {
                    Some(w) if w < s.len() => s[..w].to_string(),
                    _ => s,
                }
            }
            'm' => present_int(get(c.minute)?, if mk.first.is_empty() { "01" } else { &mk.first }, mk.second, mk.wmin)?,
            's' => present_int(get(c.second)?, if mk.first.is_empty() { "01" } else { &mk.first }, mk.second, mk.wmin)?,
            'f' => format_fraction(c.fraction.as_deref().unwrap_or(""), &mk)?,
            'Z' | 'z' => format_tz(c.tz, &mk, comp == 'z', namer),
            'C' => "AD".into(),
            _ => (if c.year.unwrap_or(1) < 0 { "BC" } else { "AD" }).into(),
        };
        out.push_str(&s);
        i = close + 1;
    }
    Ok(out)
}

fn check_calendar(cal: &str) -> XdmResult<bool> {
    let bad = || fofd(format!("calendar \"{cal}\" is not an EQName"));
    let (uri, local) = if let Some(rest) = cal.strip_prefix("Q{") {
        let (u, l) = rest.split_once('}').ok_or_else(bad)?;
        (u.to_string(), l)
    } else if let Some((p, l)) = cal.split_once(':') {
        if !xdm::rt::is_ncname(p) {
            return Err(bad());
        }
        ("prefixed".to_string(), l)
    } else {
        (String::new(), cal)
    };
    if !xdm::rt::is_ncname(local) {
        return Err(bad());
    }
    if !uri.is_empty() {
        return Ok(false);
    }
    if !DESIGNATORS.contains(&local) {
        return Err(fofd(format!("calendar \"{cal}\" is not one of the designators")));
    }
    Ok(matches!(local, "AD" | "ISO" | "CE"))
}

// the places recognized (the engine's +PLACE-ZONES+)
const PLACES: &[(&str, i64, &str, Option<(i64, &str)>, u8)] = &[
    ("America/New_York", -300, "EST", Some((-240, "EDT")), 1),
    ("America/Chicago", -360, "CST", Some((-300, "CDT")), 1),
    ("America/Denver", -420, "MST", Some((-360, "MDT")), 1),
    ("America/Phoenix", -420, "MST", None, 0),
    ("America/Los_Angeles", -480, "PST", Some((-420, "PDT")), 1),
    ("America/Anchorage", -540, "AKST", Some((-480, "AKDT")), 1),
    ("Pacific/Honolulu", -600, "HST", None, 0),
    ("Europe/London", 0, "GMT", Some((60, "BST")), 2),
    ("Europe/Paris", 60, "CET", Some((120, "CEST")), 2),
    ("Europe/Berlin", 60, "CET", Some((120, "CEST")), 2),
    ("Europe/Rome", 60, "CET", Some((120, "CEST")), 2),
    ("Europe/Madrid", 60, "CET", Some((120, "CEST")), 2),
    ("Europe/Amsterdam", 60, "CET", Some((120, "CEST")), 2),
    ("Europe/Helsinki", 120, "EET", Some((180, "EEST")), 2),
    ("Asia/Kolkata", 330, "IST", None, 0),
    ("Asia/Tokyo", 540, "JST", None, 0),
    ("UTC", 0, "UTC", None, 0),
];

fn utc_minutes(y: i64, m: i64, d: i64, h: i64, mi: i64) -> i64 {
    1440 * day_number(y, m, d) + 60 * h + mi
}

fn nth_sunday(y: i64, m: i64, n: i64) -> i64 {
    let first = 7 - (day_of_week(y, m, 1) - 1).rem_euclid(7);
    let days = if m == 2 { 28 } else if [4, 6, 9, 11].contains(&m) { 30 } else { 31 };
    if n < 0 {
        let mut d = first + 28;
        while d > days {
            d -= 7;
        }
        d
    } else {
        first + 7 * (n - 1)
    }
}

fn daylight(rule: u8, t: i64, y: i64, standard: i64, dst: i64) -> bool {
    match rule {
        1 => y >= 2007 && utc_minutes(y, 3, nth_sunday(y, 3, 2), 2, 0) - standard <= t && t < utc_minutes(y, 11, nth_sunday(y, 11, 1), 2, 0) - dst,
        2 => y >= 1996 && utc_minutes(y, 3, nth_sunday(y, 3, -1), 1, 0) <= t && t < utc_minutes(y, 10, nth_sunday(y, 10, -1), 1, 0),
        _ => false,
    }
}

fn value_utc(c: &Comps) -> Option<i64> {
    Some(utc_minutes(c.year?, c.month?, c.day?, c.hour.unwrap_or(0), c.minute.unwrap_or(0)) - c.tz.unwrap_or_else(|| xdm::rt::implicit_timezone_minutes() as i64))
}

/// fn:format-date / -time / -dateTime of V.
pub fn format_dt(v: &AtomicValue, picture: &str, kind: Kind, language: Option<&str>, calendar: Option<&str>, place: Option<&str>) -> XdmResult<String> {
    let lang = match language {
        None | Some("") => Lang::En,
        Some(l) if l.get(..2).is_some_and(|p| p.eq_ignore_ascii_case("en")) || l.eq_ignore_ascii_case("en") => Lang::En,
        Some(l) if l.get(..2).is_some_and(|p| p.eq_ignore_ascii_case("de")) || l.eq_ignore_ascii_case("de") => Lang::De,
        Some(_) => Lang::Fallback,
    };
    let cal_supported = match calendar.filter(|c| !c.is_empty()) {
        Some(c) => check_calendar(c)?,
        None => true,
    };
    let place = place.filter(|p| !p.is_empty());
    let zone = place.and_then(|p| PLACES.iter().find(|z| z.0.eq_ignore_ascii_case(p)));
    let (value, namer): (AtomicValue, Box<dyn Fn(i64) -> Option<String>>) = match zone {
        Some(&(_, standard, sname, dst, rule)) => {
            let c = components(v);
            let offset = match (value_utc(&c), dst) {
                (Some(t), Some((d, _))) if daylight(rule, t, c.year.unwrap_or(0), standard, d) => d,
                _ => standard,
            };
            let adjusted = crate::funcs::adjust_to(v, offset)?;
            (adjusted, Box::new(move |m| if m == standard { Some(sname.to_string()) } else { dst.filter(|(d, _)| *d == m).map(|(_, n)| n.to_string()) }))
        }
        None => {
            let c = components(v);
            let season_daylight = value_utc(&c).is_some_and(|t| daylight(1, t, c.year.unwrap_or(0), -300, -240));
            let table: &[(i64, &str)] = if season_daylight {
                &[(-600, "HST"), (-480, "AKDT"), (-420, "PDT"), (-360, "MDT"), (-300, "CDT"), (-240, "EDT")]
            } else {
                &[(-600, "HST"), (-540, "AKST"), (-480, "PST"), (-420, "MST"), (-360, "CST"), (-300, "EST")]
            };
            (v.clone(), Box::new(move |m| table.iter().chain(&[(0, "GMT"), (330, "IST")]).find(|(o, _)| *o == m).map(|(_, n)| n.to_string())))
        }
    };
    let c = components(&value);
    let body = picture_out(&c, picture, kind, lang, &*namer)?;
    Ok(format!("{}{}{body}", if lang == Lang::Fallback { "[Language: en]" } else { "" }, if cal_supported { "" } else { "[Calendar: AD]" }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use xdm::value::Int;

    #[test]
    fn format_integer_pictures() {
        assert_eq!(format_integer(&Int::from(123), "0000", None).unwrap(), "0123");
        assert_eq!(format_integer(&Int::from(1234567), "#,##0", None).unwrap(), "1,234,567");
        assert_eq!(format_integer(&Int::from(28), "a", None).unwrap(), "ab");
        assert_eq!(format_integer(&Int::from(1999), "I", None).unwrap(), "MCMXCIX");
        assert_eq!(format_integer(&Int::from(101), "Ww", None).unwrap(), "One Hundred and One");
        assert_eq!(format_integer(&Int::from(21), "1;o", None).unwrap(), "21st");
        assert_eq!(format_integer(&Int::from(-5), "Ww;o", None).unwrap(), "-Fifth");
        assert_eq!(format_integer(&Int::from(1), "#0,", None).unwrap_err().code, "FODF1310");
        assert_eq!(format_integer(&Int::from(15), "\u{0661}\u{0660}", None).unwrap(), "\u{0661}\u{0665}");
    }

    #[test]
    fn iso_weeks_and_days() {
        assert_eq!(day_of_week(2002, 12, 31), 2);
        assert_eq!(iso_week(2005, 1, 1), 53);
        assert_eq!(iso_week(2008, 12, 29), 1);
        assert_eq!(day_of_year(2004, 3, 1), 61);
    }
}
