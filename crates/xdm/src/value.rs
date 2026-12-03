//! XDM items and atomic values — the first slice.
//!
//! Six atomic types are enough to bring the kernel, the emitter and the
//! first stylesheet up: string, untypedAtomic, boolean, integer,
//! decimal, double. The rest of the atomic-type spine (the dates and
//! durations, the derived integers, QName, anyURI, hex/base64) arrives
//! with the cast matrix the Lisp image emits, not by hand.
//!
//! Representation decisions the Lisp numeric tower left implicit are
//! made explicit here, on purpose (the differential will show where the
//! Lisp engine exceeds the spec by accident):
//! - `Integer` is [`Int`]: an `i64` when the value fits, an
//!   arbitrary-precision integer when it does not (crate::bigint;
//!   plan-0025 S1). xs:integer is unbounded in the spec, and so is this
//!   kernel's; until plan-0025 it was `i64`, with FOAR0002 at the
//!   overflow.
//! - `Decimal` is an `i128` unscaled value with a decimal scale —
//!   exact, bounded, and its own type rather than a rational.
//! - `Double` is `f64`; strings are `Rc<str>` so a value copies by
//!   pointer.

use std::rc::Rc;

use crate::tree::Node;
pub use crate::bigint::Int;

/// An exact decimal: `unscaled × 10^(−scale)`, of any size — the
/// unscaled value is an [`Int`] (plan-0025 S2: an i128 until then, and
/// QT3's same-key-008 needs the exact value of the double 1/3, 54
/// significant digits). Only division is bounded (rt's decimal quotient).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decimal {
    pub unscaled: Int,
    pub scale: u32,
}

impl Decimal {
    pub fn from_integer(i: i64) -> Self {
        Decimal { unscaled: i.into(), scale: 0 }
    }

    pub fn from_int(i: &Int) -> Self {
        Decimal { unscaled: i.clone(), scale: 0 }
    }

    /// The unscaled value and scale of an i128 decimal.
    pub fn new(unscaled: i128, scale: u32) -> Self {
        Decimal { unscaled: Int::from_i128(unscaled), scale }
    }

    /// The EXACT value of a finite double (F&O 3.1 §19.1.2.2 leaves the
    /// precision to the implementation; the CL engine's
    /// FLOAT-TO-EXACT-DECIMAL takes the binary value as it is): m × 2^e is
    /// m × 5^-e / 10^-e. None for NaN and the infinities.
    pub fn from_f64_exact(x: f64) -> Option<Self> {
        if !x.is_finite() {
            return None;
        }
        let bits = x.to_bits();
        let negative = bits >> 63 == 1;
        let exp = ((bits >> 52) & 0x7ff) as i32;
        let frac = bits & ((1u64 << 52) - 1);
        let (m, e) = if exp == 0 { (frac, -1074) } else { (frac | (1u64 << 52), exp - 1075) };
        let m = if negative { Int::from_i128(-(m as i128)) } else { Int::from_i128(m as i128) };
        let d = if e >= 0 {
            Decimal { unscaled: m.mul(&Int::from(2).pow(e as u32)), scale: 0 }
        } else {
            Decimal { unscaled: m.mul(&Int::from(5).pow((-e) as u32)), scale: (-e) as u32 }
        };
        Some(d.normalized())
    }

    /// The same value at its least scale: no trailing zero in the fraction.
    pub fn normalized(mut self) -> Self {
        let ten = Int::from(10);
        while self.scale > 0 {
            match self.unscaled.div_rem(&ten) {
                Some((q, r)) if r.is_zero() => {
                    self.unscaled = q;
                    self.scale -= 1;
                }
                _ => break,
            }
        }
        self
    }

    pub fn is_zero(&self) -> bool {
        self.unscaled.is_zero()
    }

    pub fn is_negative(&self) -> bool {
        self.unscaled.is_negative()
    }

    /// The integer part, truncated toward zero.
    pub fn trunc(&self) -> Int {
        self.unscaled.div_rem(&Int::pow10(self.scale)).expect("10^s > 0").0
    }

    /// The nearest double: exact operands and one IEEE division when both
    /// are exact doubles, else the correctly rounded parse of the digits.
    pub fn to_f64(&self) -> f64 {
        if let Some(u) = self.unscaled.to_i64() {
            if u.unsigned_abs() < 1 << 53 && self.scale <= 22 {
                return u as f64 / 10f64.powi(self.scale as i32);
            }
        }
        self.to_canonical_string().parse::<f64>().unwrap_or(f64::NAN)
    }

    /// The xs:decimal lexical space (XSD 1.1 §3.3.3): an optional sign,
    /// digits, an optional fraction, at least one digit, surrounding
    /// whitespace collapsed — no exponent, no INF or NaN. None when the
    /// form is outside it.
    pub fn parse(s: &str) -> Option<Self> {
        let t = s.trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\r'));
        let (negative, body) = match t.as_bytes().first() {
            Some(b'-') => (true, &t[1..]),
            Some(b'+') => (false, &t[1..]),
            _ => (false, t),
        };
        let (int_part, frac_part) = match body.find('.') {
            Some(i) => (&body[..i], &body[i + 1..]),
            None => (body, ""),
        };
        if int_part.is_empty() && frac_part.is_empty() {
            return None;
        }
        if !int_part.bytes().chain(frac_part.bytes()).all(|b| b.is_ascii_digit()) {
            return None;
        }
        let frac = frac_part.trim_end_matches('0');
        let digits = format!("{}{int_part}{frac}", if negative { "-" } else { "" });
        let digits = if int_part.is_empty() && frac.is_empty() { "0".to_string() } else { digits };
        Some(Decimal { unscaled: Int::parse(&digits)?, scale: frac.len() as u32 })
    }

    /// The canonical lexical form (F&O §17.1.4 / XSD canonical
    /// representation): no exponent, no trailing zeros in the fraction,
    /// no fraction at all when the value is integral, a leading zero
    /// before a bare fraction.
    pub fn to_canonical_string(&self) -> String {
        let negative = self.unscaled.is_negative();
        let digits = self.unscaled.abs().to_string();
        let scale = self.scale as usize;
        let (int_part, frac_part) = if scale == 0 {
            (digits.clone(), String::new())
        } else if digits.len() > scale {
            let split = digits.len() - scale;
            (digits[..split].to_string(), digits[split..].to_string())
        } else {
            let zeros = "0".repeat(scale - digits.len());
            ("0".to_string(), format!("{zeros}{digits}"))
        };
        let frac_trimmed = frac_part.trim_end_matches('0');
        let mut s = String::new();
        if negative && (int_part != "0" || !frac_trimmed.is_empty()) {
            s.push('-');
        }
        s.push_str(&int_part);
        if !frac_trimmed.is_empty() {
            s.push('.');
            s.push_str(frac_trimmed);
        }
        s
    }
}

/// A date, a time, or both, with an optional timezone in MINUTES east of
/// UTC. One representation for the three types (XSD 1.1 §3.3.7-9 share a
/// lexical and value space; F&O §8 compares them on one timeline), with
/// the type saying which parts are present.
///
/// A value with NO timezone is compared in the IMPLICIT timezone, which
/// this engine's is UTC — measured 2026-09-18: `xs:time('13:45:00') eq
/// xs:time('13:45:00Z')` is true, and adjusting to PT0S gives `13:45:00Z`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DateTimeValue {
    /// Proleptic Gregorian, astronomical numbering (1 BCE is year 0).
    pub year: i64,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
    /// Fractional seconds in [0, 1).
    pub fraction: f64,
    /// Minutes east of UTC, or None for "no timezone".
    pub tz: Option<i16>,
}

/// The xs:string family (XSD 1.1 Part 2 §3.4.1–§3.4.11), the annotation an
/// `AtomicValue::String` carries:
///
/// ```text
/// string ⊃ normalizedString ⊃ token ⊃ { language, NMTOKEN, Name ⊃ NCName ⊃ { ID, IDREF, ENTITY } }
/// ```
///
/// Every member compares, atomizes and is a string (XPath 3.1 §3.7.1
/// compares by the primitive type); only a type test and a cast read it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StrType {
    Str,
    NormalizedString,
    Token,
    Language,
    NmToken,
    Name,
    NcName,
    Id,
    IdRef,
    Entity,
}

impl StrType {
    pub fn name(self) -> &'static str {
        match self {
            StrType::Str => "xs:string",
            StrType::NormalizedString => "xs:normalizedString",
            StrType::Token => "xs:token",
            StrType::Language => "xs:language",
            StrType::NmToken => "xs:NMTOKEN",
            StrType::Name => "xs:Name",
            StrType::NcName => "xs:NCName",
            StrType::Id => "xs:ID",
            StrType::IdRef => "xs:IDREF",
            StrType::Entity => "xs:ENTITY",
        }
    }

    /// The type this one is derived from by restriction; None for xs:string.
    pub fn parent(self) -> Option<StrType> {
        match self {
            StrType::Str => None,
            StrType::NormalizedString => Some(StrType::Str),
            StrType::Token => Some(StrType::NormalizedString),
            StrType::Language | StrType::NmToken | StrType::Name => Some(StrType::Token),
            StrType::NcName => Some(StrType::Name),
            StrType::Id | StrType::IdRef | StrType::Entity => Some(StrType::NcName),
        }
    }

    /// Is a value of this type an instance of ANCESTOR (itself included)?
    pub fn derives_from(self, ancestor: StrType) -> bool {
        let mut t = Some(self);
        while let Some(x) = t {
            if x == ancestor {
                return true;
            }
            t = x.parent();
        }
        false
    }

    /// TEXT as a value of this type (F&O 3.1 §19.3.x, casting to a type
    /// derived from xs:string): the type's whiteSpace facet applied —
    /// `replace' for normalizedString (tab, newline and return become
    /// spaces), `collapse' below it — then its lexical pattern checked.
    /// None when the text is not in the lexical space (the caller's
    /// FORG0001).
    pub fn lexical(self, text: &str) -> Option<String> {
        let v = match self {
            StrType::Str => return Some(text.to_string()),
            StrType::NormalizedString => {
                return Some(text.chars().map(|c| if matches!(c, '\t' | '\n' | '\r') { ' ' } else { c }).collect())
            }
            _ => collapse_whitespace(text),
        };
        let ok = match self {
            StrType::Str | StrType::NormalizedString | StrType::Token => true,
            StrType::Language => is_language(&v),
            StrType::NmToken => !v.is_empty() && v.chars().all(is_name_char),
            StrType::Name => is_xml_name(&v),
            StrType::NcName | StrType::Id | StrType::IdRef | StrType::Entity => is_xml_ncname(&v),
        };
        ok.then_some(v)
    }
}

/// XSD's `collapse': every run of tab, newline, return and space becomes
/// one space, and leading and trailing spaces go.
pub fn collapse_whitespace(text: &str) -> String {
    text.split(|c| matches!(c, ' ' | '\t' | '\n' | '\r')).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// XML 1.0 (Fifth Edition) §2.3 [4] NameStartChar, without `:`.
pub fn is_name_start_char_nc(c: char) -> bool {
    matches!(c,
        'A'..='Z' | '_' | 'a'..='z'
        | '\u{C0}'..='\u{D6}' | '\u{D8}'..='\u{F6}' | '\u{F8}'..='\u{2FF}'
        | '\u{370}'..='\u{37D}' | '\u{37F}'..='\u{1FFF}' | '\u{200C}'..='\u{200D}'
        | '\u{2070}'..='\u{218F}' | '\u{2C00}'..='\u{2FEF}' | '\u{3001}'..='\u{D7FF}'
        | '\u{F900}'..='\u{FDCF}' | '\u{FDF0}'..='\u{FFFD}' | '\u{10000}'..='\u{EFFFF}')
}

/// XML 1.0 (Fifth Edition) §2.3 [4a] NameChar (`:` included).
pub fn is_name_char(c: char) -> bool {
    c == ':'
        || is_name_start_char_nc(c)
        || matches!(c, '-' | '.' | '0'..='9' | '\u{B7}' | '\u{300}'..='\u{36F}' | '\u{203F}'..='\u{2040}')
}

/// XML 1.0 §2.3 [5] Name.
pub fn is_xml_name(s: &str) -> bool {
    let mut cs = s.chars();
    matches!(cs.next(), Some(c) if c == ':' || is_name_start_char_nc(c)) && cs.all(is_name_char)
}

/// Namespaces in XML 1.0 §3 [4] NCName: a Name with no `:`.
pub fn is_xml_ncname(s: &str) -> bool {
    !s.contains(':') && is_xml_name(s)
}

/// xs:language's pattern (XSD 1.1 Part 2 §3.4.3):
/// `[a-zA-Z]{1,8}(-[a-zA-Z0-9]{1,8})*`.
fn is_language(s: &str) -> bool {
    let mut parts = s.split('-');
    let first = parts.next().unwrap_or("");
    (1..=8).contains(&first.len())
        && first.chars().all(|c| c.is_ascii_alphabetic())
        && parts.all(|p| (1..=8).contains(&p.len()) && p.chars().all(|c| c.is_ascii_alphanumeric()))
}

/// The built-in types derived from xs:integer (XSD 1.1 Part 2 §3.4.14-
/// XSD 1.1 Part 2 §3.4.25), the annotation an `AtomicValue::DerivedInteger` carries.
/// Their value space is xs:integer's, restricted; every operator and
/// function reads one as the integer it is (XPath 3.1 §B.1's subtype
/// substitution) — only a type test and a cast see the annotation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IntType {
    Long,
    Int,
    Short,
    Byte,
    NonNegativeInteger,
    PositiveInteger,
    NonPositiveInteger,
    NegativeInteger,
    UnsignedLong,
    UnsignedInt,
    UnsignedShort,
    UnsignedByte,
}

impl IntType {
    pub const ALL: [IntType; 12] = [
        IntType::Long,
        IntType::Int,
        IntType::Short,
        IntType::Byte,
        IntType::NonNegativeInteger,
        IntType::PositiveInteger,
        IntType::NonPositiveInteger,
        IntType::NegativeInteger,
        IntType::UnsignedLong,
        IntType::UnsignedInt,
        IntType::UnsignedShort,
        IntType::UnsignedByte,
    ];

    /// The xs: local name.
    pub fn local(self) -> &'static str {
        match self {
            IntType::Long => "long",
            IntType::Int => "int",
            IntType::Short => "short",
            IntType::Byte => "byte",
            IntType::NonNegativeInteger => "nonNegativeInteger",
            IntType::PositiveInteger => "positiveInteger",
            IntType::NonPositiveInteger => "nonPositiveInteger",
            IntType::NegativeInteger => "negativeInteger",
            IntType::UnsignedLong => "unsignedLong",
            IntType::UnsignedInt => "unsignedInt",
            IntType::UnsignedShort => "unsignedShort",
            IntType::UnsignedByte => "unsignedByte",
        }
    }

    pub fn from_local(local: &str) -> Option<IntType> {
        IntType::ALL.iter().copied().find(|t| t.local() == local)
    }

    /// Is I inside the type's minInclusive / maxInclusive facets? (None:
    /// no facet on that side.)
    pub fn admits(self, i: &Int) -> bool {
        let (lo, hi): (Option<i128>, Option<i128>) = match self {
            IntType::Long => (Some(i64::MIN as i128), Some(i64::MAX as i128)),
            IntType::Int => (Some(i32::MIN as i128), Some(i32::MAX as i128)),
            IntType::Short => (Some(i16::MIN as i128), Some(i16::MAX as i128)),
            IntType::Byte => (Some(i8::MIN as i128), Some(i8::MAX as i128)),
            IntType::NonNegativeInteger => (Some(0), None),
            IntType::PositiveInteger => (Some(1), None),
            IntType::NonPositiveInteger => (None, Some(0)),
            IntType::NegativeInteger => (None, Some(-1)),
            IntType::UnsignedLong => (Some(0), Some(u64::MAX as i128)),
            IntType::UnsignedInt => (Some(0), Some(u32::MAX as i128)),
            IntType::UnsignedShort => (Some(0), Some(u16::MAX as i128)),
            IntType::UnsignedByte => (Some(0), Some(u8::MAX as i128)),
        };
        lo.is_none_or(|lo| *i >= Int::from_i128(lo)) && hi.is_none_or(|hi| *i <= Int::from_i128(hi))
    }
}

/// An atomic value.
#[derive(Clone, Debug, PartialEq)]
pub enum AtomicValue {
    /// An xs:string, or a type derived from it by restriction (STRTYPE).
    String(Rc<str>, StrType),
    UntypedAtomic(Rc<str>),
    Boolean(bool),
    Integer(Int),
    Decimal(Decimal),
    Double(f64),
    Date(DateTimeValue),
    Time(DateTimeValue),
    DateTime(DateTimeValue),
    /// An expanded name with the prefix it was written with (XDM 3.1 §3.3.3).
    /// Its value is the expanded name; the prefix rides along for the
    /// lexical form, which is why two QNames with different prefixes and
    /// one expanded name are equal but print differently.
    QName(crate::tree::QName),
    /// xs:duration, xs:dayTimeDuration or xs:yearMonthDuration.
    Duration(crate::duration::DurationValue),
    /// An integer annotated with a type derived from xs:integer.
    DerivedInteger(Int, IntType),
    /// xs:float, IEEE single precision.
    Float(f32),
    /// xs:anyURI: a string to every operator (XPath 3.1 §B.1's URI
    /// promotion), its own type to a type test.
    AnyUri(Rc<str>),
    /// xs:hexBinary and xs:base64Binary: octets.
    HexBinary(Rc<[u8]>),
    Base64Binary(Rc<[u8]>),
    /// xs:gYear, xs:gYearMonth, xs:gMonth, xs:gMonthDay, xs:gDay.
    G(crate::gregorian::GKind, DateTimeValue),
}

impl AtomicValue {
    pub fn string(s: &str) -> Self {
        AtomicValue::String(Rc::from(s), StrType::Str)
    }

    pub fn untyped(s: &str) -> Self {
        AtomicValue::UntypedAtomic(Rc::from(s))
    }

    /// `fn:string` of the value (F&O 3.1 §2.3; the double form per §19.1.1
    /// with the XPath 3.1 abbreviations: integral values print without
    /// a fraction, magnitudes in [1e-6, 1e6) print plainly).
    pub fn string_value(&self) -> String {
        match self {
            AtomicValue::String(s, _) | AtomicValue::UntypedAtomic(s) => s.to_string(),
            AtomicValue::Boolean(b) => if *b { "true".into() } else { "false".into() },
            AtomicValue::Integer(i) => i.to_string(),
            AtomicValue::Decimal(d) => d.to_canonical_string(),
            AtomicValue::Double(x) => format_double(*x),
            AtomicValue::Date(v) => v.canonical(true, false),
            AtomicValue::Time(v) => v.canonical(false, true),
            AtomicValue::DateTime(v) => v.canonical(true, true),
            AtomicValue::QName(q) => q.lexical(),
            AtomicValue::Duration(d) => d.canonical(),
            AtomicValue::DerivedInteger(i, _) => i.to_string(),
            AtomicValue::Float(x) => format_float(*x),
            AtomicValue::AnyUri(s) => s.to_string(),
            AtomicValue::HexBinary(b) => b.iter().map(|o| format!("{o:02X}")).collect(),
            AtomicValue::Base64Binary(b) => base64_encode(b),
            AtomicValue::G(k, d) => crate::gregorian::canonical(d, *k),
        }
    }

    pub fn type_name(&self) -> &'static str {
        match self {
            AtomicValue::String(_, t) => t.name(),
            AtomicValue::UntypedAtomic(_) => "xs:untypedAtomic",
            AtomicValue::Boolean(_) => "xs:boolean",
            AtomicValue::Integer(_) => "xs:integer",
            AtomicValue::Decimal(_) => "xs:decimal",
            AtomicValue::Double(_) => "xs:double",
            AtomicValue::Date(_) => "xs:date",
            AtomicValue::Time(_) => "xs:time",
            AtomicValue::DateTime(_) => "xs:dateTime",
            AtomicValue::QName(_) => "xs:QName",
            AtomicValue::Duration(d) => d.kind.type_name(),
            AtomicValue::Float(_) => "xs:float",
            AtomicValue::AnyUri(_) => "xs:anyURI",
            AtomicValue::HexBinary(_) => "xs:hexBinary",
            AtomicValue::Base64Binary(_) => "xs:base64Binary",
            AtomicValue::G(k, _) => k.type_name(),
            AtomicValue::DerivedInteger(_, t) => match t {
                IntType::Long => "xs:long",
                IntType::Int => "xs:int",
                IntType::Short => "xs:short",
                IntType::Byte => "xs:byte",
                IntType::NonNegativeInteger => "xs:nonNegativeInteger",
                IntType::PositiveInteger => "xs:positiveInteger",
                IntType::NonPositiveInteger => "xs:nonPositiveInteger",
                IntType::NegativeInteger => "xs:negativeInteger",
                IntType::UnsignedLong => "xs:unsignedLong",
                IntType::UnsignedInt => "xs:unsignedInt",
                IntType::UnsignedShort => "xs:unsignedShort",
                IntType::UnsignedByte => "xs:unsignedByte",
            },
        }
    }

    /// The value with a derived integer's annotation dropped: what every
    /// operator and function reads (XPath 3.1 §B.1).
    pub fn primitive(self) -> AtomicValue {
        match self {
            AtomicValue::DerivedInteger(i, _) => AtomicValue::Integer(i),
            other => other,
        }
    }
}

const MONTH_DAYS: [u8; 12] = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];

fn is_leap(y: i64) -> bool {
    (y % 4 == 0 && y % 100 != 0) || y % 400 == 0
}

pub(crate) fn days_in_month(y: i64, m: u8) -> u8 {
    if m == 2 && is_leap(y) { 29 } else { MONTH_DAYS[(m - 1) as usize] }
}

impl DateTimeValue {
    /// Days from 1970-01-01 (proleptic Gregorian), for ordering.
    pub(crate) fn epoch_days(&self) -> i128 {
        // Howard Hinnant's days_from_civil, in i128: a year past 10^16
        // (QT3's cbcl-* cases) overflows i64 days.
        let (y, m, d) = (self.year as i128, self.month as i128, self.day as i128);
        let y = if m <= 2 { y - 1 } else { y };
        let era = if y >= 0 { y } else { y - 399 } / 400;
        let yoe = y - era * 400;
        let mp = (m + 9) % 12;
        let doy = (153 * mp + 2) / 5 + d - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        era * 146097 + doe - 719468
    }

    /// Seconds on one timeline, the timezone applied — and the IMPLICIT
    /// timezone (the host clock's, pinned; UTC from every host this crate
    /// gives, cl plan-0559) used when the value carries none, which is what
    /// makes `13:45:00` and `13:45:00Z` equal.
    pub fn timeline_seconds(&self, with_date: bool) -> f64 {
        let days = if with_date { self.epoch_days() } else { 0 };
        let secs = days as f64 * 86400.0
            + self.hour as f64 * 3600.0
            + self.minute as f64 * 60.0
            + self.second as f64
            + self.fraction;
        secs - self.tz.unwrap_or_else(crate::rt::implicit_timezone_minutes) as f64 * 60.0
    }

    /// The canonical lexical form (XSD 1.1 §3.3.7-9): a timezone printed
    /// as `Z` at zero, fractional seconds with no trailing zeros.
    pub fn canonical(&self, with_date: bool, with_time: bool) -> String {
        let mut s = String::new();
        if with_date {
            if self.year < 0 {
                s.push('-');
            }
            let y = self.year.abs();
            if y < 10000 {
                s.push_str(&format!("{y:04}"));
            } else {
                s.push_str(&y.to_string());
            }
            s.push_str(&format!("-{:02}-{:02}", self.month, self.day));
        }
        if with_date && with_time {
            s.push('T');
        }
        if with_time {
            s.push_str(&format!("{:02}:{:02}:{:02}", self.hour, self.minute, self.second));
            if self.fraction > 0.0 {
                let f = format!("{:.9}", self.fraction);
                s.push_str(f.trim_start_matches('0').trim_end_matches('0'));
            }
        }
        match self.tz {
            None => {}
            Some(0) => s.push('Z'),
            Some(t) => {
                let sign = if t < 0 { '-' } else { '+' };
                s.push_str(&format!("{sign}{:02}:{:02}", t.abs() / 60, t.abs() % 60));
            }
        }
        s
    }
}

/// Parse a lexical date / time / dateTime. None for any form the type does
/// not admit — a bad field, an impossible day (2026-02-29), a timezone
/// beyond ±14:00 — which the caller reports as FORG0001.
/// The largest year this kernel represents: its seconds since the epoch
/// fit an i64 (a later year is FODT0001, as the engine answers QT3's
/// cbcl-cast-date-001: `25252734927766555-07-29` cast as xs:date).
pub const MAX_YEAR: i64 = 292_277_024_626;

/// Is TEXT a date / dateTime whose year — plain digits, the rest of it
/// well formed — is past [`MAX_YEAR`]? The cast's FODT0001 rather than
/// FORG0001.
pub fn year_out_of_range(text: &str, with_time: bool) -> bool {
    let s = text.trim();
    let s = s.strip_prefix('-').unwrap_or(s);
    let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    let y = &s[..end];
    y.len() > 4 && !y.starts_with('0') && y.parse::<i64>().map_or(true, |v| v > MAX_YEAR) && parse_date_time(&format!("1972{}", &s[end..]), true, with_time).is_some()
}

pub fn parse_date_time(text: &str, with_date: bool, with_time: bool) -> Option<DateTimeValue> {
    let s = text.trim();
    let (body, tz) = split_timezone(s)?;
    let mut v = DateTimeValue { year: 1972, month: 12, day: 31, hour: 0, minute: 0, second: 0, fraction: 0.0, tz };
    let (date_part, time_part) = match (with_date, with_time) {
        (true, true) => {
            let (d, t) = body.split_once('T')?;
            (Some(d), Some(t))
        }
        (true, false) => (Some(body), None),
        (false, true) => (None, Some(body)),
        (false, false) => return None,
    };
    // every numeric field plain ASCII digits: `+2004`, `+1` are no fields
    // (QT3 K2-SeqExprCast-430..468), though Rust's parse admits a sign
    let digits = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
    if let Some(d) = date_part {
        let neg = d.starts_with('-');
        let d = if neg { &d[1..] } else { d };
        let mut it = d.splitn(3, '-');
        let ys = it.next()?;
        if !digits(ys) {
            return None;
        }
        let y: i64 = ys.parse().ok()?;
        if ys.len() < 4 || (ys.len() > 4 && ys.starts_with('0')) || y > MAX_YEAR {
            return None;
        }
        let m: u8 = it.next().filter(|p| p.len() == 2 && digits(p))?.parse().ok()?;
        let day: u8 = it.next().filter(|p| p.len() == 2 && digits(p))?.parse().ok()?;
        if m == 0 || m > 12 {
            return None;
        }
        let y = if neg { -y } else { y };
        if day == 0 || day > days_in_month(y, m) {
            return None;
        }
        v.year = y;
        v.month = m;
        v.day = day;
    }
    if let Some(t) = time_part {
        let mut it = t.splitn(3, ':');
        let h: u8 = it.next().filter(|p| p.len() == 2 && digits(p))?.parse().ok()?;
        let mi: u8 = it.next().filter(|p| p.len() == 2 && digits(p))?.parse().ok()?;
        let rest = it.next()?;
        let (sec_str, frac) = match rest.split_once('.') {
            Some((a, b)) => (a, format!("0.{b}").parse::<f64>().ok()?),
            None => (rest, 0.0),
        };
        if sec_str.len() != 2 || !digits(sec_str) || rest.split_once('.').is_some_and(|(_, f)| !digits(f)) {
            return None;
        }
        let sec: u8 = sec_str.parse().ok()?;
        if h > 24 || mi > 59 || sec > 59 || (h == 24 && (mi != 0 || sec != 0 || frac != 0.0)) {
            return None;
        }
        // 24:00:00 is the next day's midnight (XSD 1.1 Part 2 §3.3.8); for a time
        // alone the engine answers 00:00:00.
        if h == 24 {
            v.hour = 0;
            if with_date {
                let next = (v.epoch_days() + 1) as i64;
                let (y, m, d) = civil_from_days(next);
                v.year = y;
                v.month = m;
                v.day = d;
            }
        } else {
            v.hour = h;
        }
        v.minute = mi;
        v.second = sec;
        v.fraction = frac;
    }
    Some(v)
}

fn split_timezone(s: &str) -> Option<(&str, Option<i16>)> {
    if let Some(body) = s.strip_suffix('Z') {
        return Some((body, Some(0)));
    }
    // A trailing ±HH:MM, but not the '-' of a negative year.
    if s.len() >= 6 {
        let (body, tail) = s.split_at(s.len() - 6);
        let bytes = tail.as_bytes();
        if (bytes[0] == b'+' || bytes[0] == b'-') && bytes[3] == b':' && !body.is_empty() && [1, 2, 4, 5].iter().all(|i| bytes[*i].is_ascii_digit()) {
            let h: i16 = tail[1..3].parse().ok()?;
            let m: i16 = tail[4..6].parse().ok()?;
            if h > 14 || m > 59 || (h == 14 && m != 0) {
                return None;
            }
            let off = h * 60 + m;
            return Some((body, Some(if bytes[0] == b'-' { -off } else { off })));
        }
    }
    Some((s, None))
}

pub(crate) fn civil_from_days(z: i64) -> (i64, u8, u8) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m as u8, d as u8)
}

/// The XPath string form of a double (F&O 3.1 §19.1.1, as XPath 3.1's literals
/// abbreviates it): NaN, INF, -INF; integral values in the plain
/// range without a fraction; otherwise the shortest round-tripping
/// digits, in exponent form outside [1e-6, 1e6).
pub fn format_double(x: f64) -> String {
    if x.is_nan() {
        return "NaN".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "INF".into() } else { "-INF".into() };
    }
    if x == 0.0 {
        return if x.is_sign_negative() { "-0".into() } else { "0".into() };
    }
    let magnitude = x.abs();
    if (1e-6..1e6).contains(&magnitude) {
        if x.fract() == 0.0 {
            return format!("{}", x as i64);
        }
        // Shortest representation that round-trips, plain notation.
        return format!("{x}");
    }
    // Exponent form: mantissa with one leading digit, `E`, exponent
    // without a leading plus — the XSD canonical shape.
    let s = format!("{x:e}"); // e.g. "1.5e-7", "2e10"
    let (mantissa, exponent) = s.split_once('e').unwrap_or((&s, "0"));
    let mantissa = if mantissa.contains('.') {
        mantissa.to_string()
    } else {
        format!("{mantissa}.0")
    };
    format!("{mantissa}E{exponent}")
}

/// The XPath string form of a float (F&O 3.1 §19.1.2.2): as a double's,
/// from the shortest digits that round-trip at SINGLE precision —
/// xs:float(1.13) is "1.13", not the double expansion of its value.
pub fn format_float(x: f32) -> String {
    if x.is_nan() {
        return "NaN".into();
    }
    if x.is_infinite() {
        return if x > 0.0 { "INF".into() } else { "-INF".into() };
    }
    if x == 0.0 {
        return if x.is_sign_negative() { "-0".into() } else { "0".into() };
    }
    let magnitude = x.abs();
    if (1e-6..1e6).contains(&magnitude) {
        if x.fract() == 0.0 {
            return format!("{}", x as i64);
        }
        return format!("{x}");
    }
    let s = format!("{x:e}");
    let (mantissa, exponent) = s.split_once('e').unwrap_or((&s, "0"));
    let mantissa = if mantissa.contains('.') { mantissa.to_string() } else { format!("{mantissa}.0") };
    format!("{mantissa}E{exponent}")
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// The canonical base64 form (XSD 1.1 §3.3.16): padded, no line breaks.
pub fn base64_encode(b: &[u8]) -> String {
    let mut s = String::new();
    for chunk in b.chunks(3) {
        let n = chunk.iter().enumerate().fold(0u32, |acc, (i, o)| acc | (*o as u32) << (16 - 8 * i));
        for i in 0..4 {
            if i <= chunk.len() {
                s.push(B64[((n >> (18 - 6 * i)) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

/// xs:base64Binary's lexical space (XSD 1.1 §3.3.16), white space allowed
/// between characters; None outside it.
pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let chars: Vec<u8> = text.bytes().filter(|c| !matches!(c, b' ' | b'\t' | b'\n' | b'\r')).collect();
    if chars.len() % 4 != 0 {
        return None;
    }
    let mut out = Vec::new();
    for (q, quad) in chars.chunks(4).enumerate() {
        let last = q == chars.len() / 4 - 1;
        let pad = quad.iter().rev().take_while(|c| **c == b'=').count();
        if pad > 2 || (pad > 0 && !last) || quad[..4 - pad].contains(&b'=') {
            return None;
        }
        // XSD 1.1 §3.3.16's B04 / B16: before `==` only [AQgw], before
        // `=` only [AEIMQUYcgkosw048] — the unused bits zero (K-SeqExprCast-129)
        if (pad == 2 && !b"AQgw".contains(&quad[1])) || (pad == 1 && !b"AEIMQUYcgkosw048".contains(&quad[2])) {
            return None;
        }
        let mut n = 0u32;
        for (i, c) in quad.iter().enumerate() {
            let v = if *c == b'=' { 0 } else { B64.iter().position(|b| b == c)? as u32 };
            n |= v << (18 - 6 * i);
        }
        out.push((n >> 16) as u8);
        if pad < 2 {
            out.push((n >> 8) as u8);
        }
        if pad < 1 {
            out.push(n as u8);
        }
    }
    Some(out)
}

/// xs:hexBinary's lexical space: an even number of hex digits.
pub fn hex_decode(text: &str) -> Option<Vec<u8>> {
    let t = text.trim_matches(|c| matches!(c, ' ' | '\t' | '\n' | '\r'));
    if t.len() % 2 != 0 || !t.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..t.len()).step_by(2).map(|i| u8::from_str_radix(&t[i..i + 2], 16).ok()).collect()
}

/// An item of a sequence.
#[derive(Clone, Debug)]
pub enum Item {
    Atomic(AtomicValue),
    Node(Node),
}

impl Item {
    pub fn atomic(v: AtomicValue) -> Self {
        Item::Atomic(v)
    }

    /// `fn:string` of the item.
    pub fn string_value(&self) -> String {
        match self {
            Item::Atomic(a) => a.string_value(),
            Item::Node(n) => n.string_value(),
        }
    }

    pub fn is_node(&self) -> bool {
        matches!(self, Item::Node(_))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// plan-0025 S2: a double's exact value as an xs:decimal (the CL
    /// engine's FLOAT-TO-EXACT-DECIMAL), past i128's 38 digits.
    #[test]
    fn a_double_casts_to_its_exact_decimal() {
        let ex = |x: f64| Decimal::from_f64_exact(x).unwrap().to_canonical_string();
        assert_eq!(ex(1.0 / 3.0), "0.333333333333333314829616256247390992939472198486328125");
        assert_eq!(ex((1.0f32 / 3.0) as f64), "0.3333333432674407958984375");
        assert_eq!(ex(0.1), "0.1000000000000000055511151231257827021181583404541015625");
        assert_eq!(ex(-2.5), "-2.5");
        assert_eq!(ex(1e21), "1000000000000000000000");
        assert_eq!(ex(0.0), "0");
        assert_eq!(ex(f64::MAX).len(), 309);
        assert_eq!(ex(f64::MIN_POSITIVE * f64::EPSILON).len(), 2 + 1074, "the least subnormal, 2^-1074");
        assert_eq!(Decimal::from_f64_exact(f64::NAN), None);
        assert_eq!(Decimal::from_f64_exact(1.0 / 3.0).unwrap().to_f64(), 1.0 / 3.0, "and back");
    }

    #[test]
    fn decimals_past_i128_parse_and_print() {
        let long = "-123456789012345678901234567890123456789.000123456789012345678901234567890";
        let d = Decimal::parse(long).unwrap();
        assert_eq!(d.to_canonical_string(), long.trim_end_matches('0'));
        assert_eq!(d.scale, 32);
        assert_eq!(Decimal::parse("+.000"), Some(Decimal::new(0, 0)));
        assert_eq!(d.trunc().to_string(), "-123456789012345678901234567890123456789");
    }

    #[test]
    fn decimal_canonical_forms() {
        assert_eq!(Decimal::new(12345, 2).to_canonical_string(), "123.45");
        assert_eq!(Decimal::new(12300, 2).to_canonical_string(), "123");
        assert_eq!(Decimal::new(5, 3).to_canonical_string(), "0.005");
        assert_eq!(Decimal::new(-5, 1).to_canonical_string(), "-0.5");
        assert_eq!(Decimal::new(0, 4).to_canonical_string(), "0");
        assert_eq!(Decimal::parse(" 3.140 "), Some(Decimal::new(314, 2)));
        assert_eq!(Decimal::parse("-.5"), Some(Decimal::new(-5, 1)));
        assert_eq!(Decimal::parse("7."), Some(Decimal::new(7, 0)));
        for bad in ["", ".", "1e2", "INF", "NaN", "1.2.3", "--1", "1 2"] {
            assert_eq!(Decimal::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn double_forms() {
        assert_eq!(format_double(1.0), "1");
        assert_eq!(format_double(1.5), "1.5");
        assert_eq!(format_double(f64::NAN), "NaN");
        assert_eq!(format_double(f64::INFINITY), "INF");
        assert_eq!(format_double(1.0e7), "1.0E7");
        assert_eq!(format_double(1.5e-7), "1.5E-7");
    }
}

#[cfg(test)]
mod lexical_strictness {
    use super::*;

    #[test]
    fn date_time_fields_are_plain_digits() {
        assert!(parse_date_time("2004-08-01", true, false).is_some());
        assert!(parse_date_time("+2004-08-01", true, false).is_none());
        assert!(parse_date_time("1111-+1-11", true, false).is_none());
        assert!(parse_date_time("11:11:+1", false, true).is_none());
        assert!(parse_date_time("11:11:11++1:11", false, true).is_none());
        assert!(parse_date_time("25252734927766555-07-29", true, false).is_none());
        assert!(year_out_of_range("25252734927766555-07-29", false));
        assert!(!year_out_of_range("2525-07-29", false));
    }

    #[test]
    fn base64_padding_leaves_no_bits() {
        assert!(base64_decode("frfhforlksid745323==").is_none());
        assert_eq!(base64_decode("AQ==").unwrap(), vec![1]);
        assert!(base64_decode("AR==").is_none());
    }
}
