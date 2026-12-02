// Casting matrix — which xs: types may cast to which.
//
// GENERATED — DO NOT EDIT.
//
// Emitted from cl-xml-vocabularies by tools/emit-rust.lisp
//   engine revision : da90b0af
//   emitter version : 6
//
// Both commands are run FROM THE PROJECT ROOT — the
// load is a relative pathname.
// Regenerate:  sbcl --non-interactive --eval '(load "tools/emit-rust.lisp")' --eval '(cl-xml-vocabularies/rust-emit:emit-all)'
// Verify:      sbcl --non-interactive --eval '(load "tools/emit-rust.lisp")' --eval '(cl-xml-vocabularies/rust-emit:check-drift)'

/// A cast family: the equivalence class the casting rules dispatch on, rather than the type itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CastFamily {
    /// `any-uri`
    AnyUri,
    /// `base64-binary`
    Base64Binary,
    /// `boolean`
    Boolean,
    /// `date`
    Date,
    /// `date-time`
    DateTime,
    /// `dt-duration`
    DtDuration,
    /// `duration`
    Duration,
    /// `g-day`
    GDay,
    /// `g-month`
    GMonth,
    /// `g-month-day`
    GMonthDay,
    /// `g-year`
    GYear,
    /// `g-year-month`
    GYearMonth,
    /// `hex-binary`
    HexBinary,
    /// `name-f`
    NameF,
    /// `numeric`
    Numeric,
    /// `other`
    Other,
    /// `qname`
    Qname,
    /// `string`
    String,
    /// `string-f`
    StringF,
    /// `time`
    Time,
    /// `ym-duration`
    YmDuration,
}

impl CastFamily {
    /// Every variant, in the engine's declared order.
    pub const ALL: &'static [CastFamily] = &[CastFamily::AnyUri, CastFamily::Base64Binary, CastFamily::Boolean, CastFamily::Date, CastFamily::DateTime, CastFamily::DtDuration, CastFamily::Duration, CastFamily::GDay, CastFamily::GMonth, CastFamily::GMonthDay, CastFamily::GYear, CastFamily::GYearMonth, CastFamily::HexBinary, CastFamily::NameF, CastFamily::Numeric, CastFamily::Other, CastFamily::Qname, CastFamily::String, CastFamily::StringF, CastFamily::Time, CastFamily::YmDuration];

    /// The engine's spelling of the variant.
    pub const fn as_str(self) -> &'static str {
        match self {
            CastFamily::AnyUri => "any-uri",
            CastFamily::Base64Binary => "base64-binary",
            CastFamily::Boolean => "boolean",
            CastFamily::Date => "date",
            CastFamily::DateTime => "date-time",
            CastFamily::DtDuration => "dt-duration",
            CastFamily::Duration => "duration",
            CastFamily::GDay => "g-day",
            CastFamily::GMonth => "g-month",
            CastFamily::GMonthDay => "g-month-day",
            CastFamily::GYear => "g-year",
            CastFamily::GYearMonth => "g-year-month",
            CastFamily::HexBinary => "hex-binary",
            CastFamily::NameF => "name-f",
            CastFamily::Numeric => "numeric",
            CastFamily::Other => "other",
            CastFamily::Qname => "qname",
            CastFamily::String => "string",
            CastFamily::StringF => "string-f",
            CastFamily::Time => "time",
            CastFamily::YmDuration => "ym-duration",
        }
    }

    /// The variant spelled S, if any.
    pub fn from_str(s: &str) -> Option<CastFamily> {
        Self::ALL.iter().copied().find(|v| v.as_str() == s)
    }
}

/// Target families reachable from each source family.
pub const CAST_ALLOWED: &[(CastFamily, &[CastFamily])] = &[
    (CastFamily::AnyUri, &[CastFamily::AnyUri, CastFamily::NameF, CastFamily::StringF]),
    (CastFamily::Base64Binary, &[CastFamily::Base64Binary, CastFamily::HexBinary, CastFamily::NameF, CastFamily::StringF]),
    (CastFamily::Boolean, &[CastFamily::Boolean, CastFamily::NameF, CastFamily::Numeric, CastFamily::StringF]),
    (CastFamily::Date, &[CastFamily::Date, CastFamily::DateTime, CastFamily::GDay, CastFamily::GMonth, CastFamily::GMonthDay, CastFamily::GYear, CastFamily::GYearMonth, CastFamily::NameF, CastFamily::StringF]),
    (CastFamily::DateTime, &[CastFamily::Date, CastFamily::DateTime, CastFamily::GDay, CastFamily::GMonth, CastFamily::GMonthDay, CastFamily::GYear, CastFamily::GYearMonth, CastFamily::NameF, CastFamily::StringF, CastFamily::Time]),
    (CastFamily::Duration, &[CastFamily::DtDuration, CastFamily::Duration, CastFamily::NameF, CastFamily::StringF, CastFamily::YmDuration]),
    (CastFamily::GDay, &[CastFamily::GDay, CastFamily::NameF, CastFamily::StringF]),
    (CastFamily::GMonth, &[CastFamily::GMonth, CastFamily::NameF, CastFamily::StringF]),
    (CastFamily::GMonthDay, &[CastFamily::GMonthDay, CastFamily::NameF, CastFamily::StringF]),
    (CastFamily::GYear, &[CastFamily::GYear, CastFamily::NameF, CastFamily::StringF]),
    (CastFamily::GYearMonth, &[CastFamily::GYearMonth, CastFamily::NameF, CastFamily::StringF]),
    (CastFamily::HexBinary, &[CastFamily::Base64Binary, CastFamily::HexBinary, CastFamily::NameF, CastFamily::StringF]),
    (CastFamily::Numeric, &[CastFamily::Boolean, CastFamily::NameF, CastFamily::Numeric, CastFamily::StringF]),
    (CastFamily::Other, &[CastFamily::AnyUri, CastFamily::Base64Binary, CastFamily::Boolean, CastFamily::Date, CastFamily::DateTime, CastFamily::DtDuration, CastFamily::Duration, CastFamily::GDay, CastFamily::GMonth, CastFamily::GMonthDay, CastFamily::GYear, CastFamily::GYearMonth, CastFamily::HexBinary, CastFamily::NameF, CastFamily::Numeric, CastFamily::Other, CastFamily::Qname, CastFamily::String, CastFamily::StringF, CastFamily::Time, CastFamily::YmDuration]),
    (CastFamily::Qname, &[CastFamily::NameF, CastFamily::Qname, CastFamily::StringF]),
    (CastFamily::String, &[CastFamily::AnyUri, CastFamily::Base64Binary, CastFamily::Boolean, CastFamily::Date, CastFamily::DateTime, CastFamily::DtDuration, CastFamily::Duration, CastFamily::GDay, CastFamily::GMonth, CastFamily::GMonthDay, CastFamily::GYear, CastFamily::GYearMonth, CastFamily::HexBinary, CastFamily::NameF, CastFamily::Numeric, CastFamily::Other, CastFamily::Qname, CastFamily::String, CastFamily::StringF, CastFamily::Time, CastFamily::YmDuration]),
    (CastFamily::Time, &[CastFamily::NameF, CastFamily::StringF, CastFamily::Time]),
];

/// May a value of family FROM cast to family TO?
pub fn is_cast_allowed(from: CastFamily, to: CastFamily) -> bool {
    CAST_ALLOWED
        .iter()
        .find(|(f, _)| *f == from)
        .map(|(_, targets)| targets.contains(&to))
        .unwrap_or(false)
}

/// xs: local name -> the family it casts as.
pub const FAMILY_BY_TYPE_NAME: &[(&str, CastFamily)] = &[
    ("ENTITY", CastFamily::NameF),
    ("ID", CastFamily::NameF),
    ("IDREF", CastFamily::NameF),
    ("NCName", CastFamily::NameF),
    ("NMTOKEN", CastFamily::NameF),
    ("Name", CastFamily::NameF),
    ("QName", CastFamily::Qname),
    ("anyURI", CastFamily::AnyUri),
    ("base64Binary", CastFamily::Base64Binary),
    ("boolean", CastFamily::Boolean),
    ("byte", CastFamily::Numeric),
    ("date", CastFamily::Date),
    ("dateTime", CastFamily::DateTime),
    ("dateTimeStamp", CastFamily::DateTime),
    ("dayTimeDuration", CastFamily::DtDuration),
    ("decimal", CastFamily::Numeric),
    ("double", CastFamily::Numeric),
    ("duration", CastFamily::Duration),
    ("float", CastFamily::Numeric),
    ("gDay", CastFamily::GDay),
    ("gMonth", CastFamily::GMonth),
    ("gMonthDay", CastFamily::GMonthDay),
    ("gYear", CastFamily::GYear),
    ("gYearMonth", CastFamily::GYearMonth),
    ("hexBinary", CastFamily::HexBinary),
    ("int", CastFamily::Numeric),
    ("integer", CastFamily::Numeric),
    ("language", CastFamily::NameF),
    ("long", CastFamily::Numeric),
    ("negativeInteger", CastFamily::Numeric),
    ("nonNegativeInteger", CastFamily::Numeric),
    ("nonPositiveInteger", CastFamily::Numeric),
    ("normalizedString", CastFamily::NameF),
    ("positiveInteger", CastFamily::Numeric),
    ("short", CastFamily::Numeric),
    ("string", CastFamily::StringF),
    ("time", CastFamily::Time),
    ("token", CastFamily::NameF),
    ("unsignedByte", CastFamily::Numeric),
    ("unsignedInt", CastFamily::Numeric),
    ("unsignedLong", CastFamily::Numeric),
    ("unsignedShort", CastFamily::Numeric),
    ("untypedAtomic", CastFamily::StringF),
    ("yearMonthDuration", CastFamily::YmDuration),
];

/// XSD whitespace facet (xs:whiteSpace).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum WhitespaceFacet {
    /// `preserve`
    Preserve,
    /// `replace`
    Replace,
}

impl WhitespaceFacet {
    /// Every variant, in the engine's declared order.
    pub const ALL: &'static [WhitespaceFacet] = &[WhitespaceFacet::Preserve, WhitespaceFacet::Replace];

    /// The engine's spelling of the variant.
    pub const fn as_str(self) -> &'static str {
        match self {
            WhitespaceFacet::Preserve => "preserve",
            WhitespaceFacet::Replace => "replace",
        }
    }

    /// The variant spelled S, if any.
    pub fn from_str(s: &str) -> Option<WhitespaceFacet> {
        Self::ALL.iter().copied().find(|v| v.as_str() == s)
    }
}

/// xs: local name -> whitespace facet applied before the lexical form is examined.
pub const WHITESPACE_FACET: &[(&str, WhitespaceFacet)] = &[
    ("normalizedString", WhitespaceFacet::Replace),
    ("string", WhitespaceFacet::Preserve),
    ("untypedAtomic", WhitespaceFacet::Preserve),
];
