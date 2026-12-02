//! xs:date, xs:time and xs:dateTime: the lexical space, the canonical
//! form, and comparison on one timeline. Every expectation is the ENGINE's
//! answer for the same expression, measured 2026-09-18:
//!
//! | expression                                        | engine        |
//! |---------------------------------------------------|---------------|
//! | xs:date('2026-09-18+05:30')                       | 2026-09-18+05:30 |
//! | xs:date('2026-09-18Z')                            | 2026-09-18Z   |
//! | xs:time('13:45:00.500')                           | 13:45:00.5    |
//! | xs:time('13:45:00.000')                           | 13:45:00      |
//! | xs:time('24:00:00')                               | 00:00:00      |
//! | xs:date('-0045-03-15'), xs:date('12026-09-18')    | as written    |
//! | xs:date('2026-02-29')                             | FORG0001      |
//! | xs:time('13:45:00') eq xs:time('13:45:00Z')       | true          |
//! | xs:time('13:45:00') lt xs:time('13:45:00Z')       | false         |
//! | xs:date('2026-09-18') lt xs:time('13:45:00')      | XPTY0004      |
//!
//! The implicit timezone is UTC — that is what makes a value with no
//! timezone equal the same value in Z.

use weft_xdm::rt::{self, Cmp, Item};
use weft_xdm::value::{parse_date_time, AtomicValue};

fn date(s: &str) -> AtomicValue {
    AtomicValue::Date(parse_date_time(s, true, false).expect("a date"))
}

fn time(s: &str) -> AtomicValue {
    AtomicValue::Time(parse_date_time(s, false, true).expect("a time"))
}

fn one(v: AtomicValue) -> Vec<Item<'static>> {
    vec![Item::Atomic(v)]
}

#[test]
fn the_canonical_form_is_the_engines() {
    assert_eq!(date("2026-09-18").string_value(), "2026-09-18");
    assert_eq!(date("2026-09-18+05:30").string_value(), "2026-09-18+05:30");
    assert_eq!(date("2026-09-18Z").string_value(), "2026-09-18Z");
    // +00:00 is canonically Z.
    assert_eq!(date("2026-09-18+00:00").string_value(), "2026-09-18Z");
    assert_eq!(time("13:45:00").string_value(), "13:45:00");
    assert_eq!(time("13:45:00.500").string_value(), "13:45:00.5");
    assert_eq!(time("13:45:00.000").string_value(), "13:45:00");
    assert_eq!(time("24:00:00").string_value(), "00:00:00");
    assert_eq!(date("-0045-03-15").string_value(), "-0045-03-15");
    assert_eq!(date("12026-09-18").string_value(), "12026-09-18");
    let dt = parse_date_time("2026-09-18T13:45:00-04:00", true, true).expect("a dateTime");
    assert_eq!(AtomicValue::DateTime(dt).string_value(), "2026-09-18T13:45:00-04:00");
    // 24:00:00 is the next day's midnight in a dateTime (engine:
    // 2026-09-18T24:00:00 -> 2026-09-19T00:00:00).
    let roll = parse_date_time("2026-09-18T24:00:00", true, true).expect("a dateTime");
    assert_eq!(AtomicValue::DateTime(roll).string_value(), "2026-09-19T00:00:00");
}

#[test]
fn the_lexical_space_is_checked() {
    assert!(parse_date_time("2024-02-29", true, false).is_some(), "a leap day");
    assert!(parse_date_time("2026-02-29", true, false).is_none(), "not a leap year");
    assert!(parse_date_time("2026-13-01", true, false).is_none(), "month 13");
    assert!(parse_date_time("2026-9-18", true, false).is_none(), "an unpadded month");
    assert!(parse_date_time("26-09-18", true, false).is_none(), "a two-digit year");
    assert!(parse_date_time("13:45:00", true, false).is_none(), "a time is not a date");
    assert!(parse_date_time("25:00:00", false, true).is_none(), "hour 25");
    assert!(parse_date_time("13:45:00+15:00", false, true).is_none(), "a timezone beyond ±14:00");
    assert!(parse_date_time("2026-09-18T13:45:00", true, true).is_some());
}

#[test]
fn values_compare_on_one_timeline_in_the_implicit_timezone() {
    // Ordering.
    assert!(rt::general_compare(&one(date("2026-01-01")), &one(date("2026-09-18")), Cmp::Lt, &rt::NO_NAMESPACES).unwrap());
    // No timezone is UTC: equal to Z, and NOT less than it.
    assert!(rt::general_compare(&one(time("13:45:00")), &one(time("13:45:00Z")), Cmp::Eq, &rt::NO_NAMESPACES).unwrap());
    assert!(!rt::general_compare(&one(time("13:45:00")), &one(time("13:45:00Z")), Cmp::Lt, &rt::NO_NAMESPACES).unwrap());
    assert!(rt::general_compare(&one(date("2026-09-18")), &one(date("2026-09-18Z")), Cmp::Eq, &rt::NO_NAMESPACES).unwrap());
    // A timezone shifts the instant: 03:45 UTC is before 13:45 UTC.
    assert!(rt::general_compare(&one(time("03:45:00")), &one(time("13:45:00Z")), Cmp::Lt, &rt::NO_NAMESPACES).unwrap());
    // 2026-09-18+05:30 begins before 2026-09-18Z.
    assert!(rt::general_compare(&one(date("2026-09-18+05:30")), &one(date("2026-09-18Z")), Cmp::Lt, &rt::NO_NAMESPACES).unwrap());
    // Unlike types do not compare.
    assert!(rt::general_compare(&one(date("2026-09-18")), &one(time("13:45:00")), Cmp::Lt, &rt::NO_NAMESPACES).is_err());
}

#[test]
fn an_untyped_value_converts_to_a_date_or_time() {
    use weft_xdm::rt::{as_convert, AsCard, AsItem};
    let untyped = |s: &str| vec![Item::Atomic(AtomicValue::untyped(s))];
    let got = as_convert(untyped("2026-09-18"), AsItem::Date, AsCard::ExactlyOne, "XTTE0570").expect("cast");
    assert_eq!(got[0].string_value().unwrap(), "2026-09-18");
    let got = as_convert(untyped("13:45:00"), AsItem::Time, AsCard::ExactlyOne, "XTTE0570").expect("cast");
    assert_eq!(got[0].string_value().unwrap(), "13:45:00");
    assert!(as_convert(untyped("2026-02-29"), AsItem::Date, AsCard::ExactlyOne, "XTTE0570").is_err());
    assert!(as_convert(untyped("nonsense"), AsItem::Time, AsCard::ExactlyOne, "XTTE0570").is_err());
}

/// xs:QName: equality of the EXPANDED name, no order, and no conversion
/// from an untyped value under the function conversion rules (XPTY0117).
/// Engine, 2026-09-18: `xs:QName('foo') eq xs:QName('foo')` true;
/// `xs:QName('a') lt xs:QName('b')` XPTY0004.
#[test]
fn qnames_compare_by_expanded_name_and_do_not_order() {
    use weft_xdm::rt::{as_convert, AsCard, AsItem};
    use weft_xdm::tree::QName;
    let q = |ns: Option<&str>, p: Option<&str>, l: &str| AtomicValue::QName(QName::new(ns, p, l));
    let foo = one(q(None, None, "foo"));
    assert!(rt::general_compare(&foo, &one(q(None, None, "foo")), Cmp::Eq, &rt::NO_NAMESPACES).unwrap());
    // Same expanded name, different prefix: equal, and each prints as written.
    let pre = q(Some("urn:x"), Some("a"), "t");
    let other = q(Some("urn:x"), Some("b"), "t");
    assert!(rt::general_compare(&one(pre.clone()), &one(other.clone()), Cmp::Eq, &rt::NO_NAMESPACES).unwrap());
    assert_eq!(pre.string_value(), "a:t");
    assert_eq!(other.string_value(), "b:t");
    // Different namespace: not equal.
    assert!(!rt::general_compare(&one(q(Some("urn:x"), None, "t")), &one(q(Some("urn:y"), None, "t")), Cmp::Eq, &rt::NO_NAMESPACES).unwrap());
    // No order.
    assert!(rt::general_compare(&foo, &one(q(None, None, "goo")), Cmp::Lt, &rt::NO_NAMESPACES).is_err());
    // The function conversion rules do not cast an untyped value to a
    // QName: XPTY0117, not the conversion's own code (probe p43 f01).
    let untyped = vec![Item::Atomic(AtomicValue::untyped("foo"))];
    assert_eq!(as_convert(untyped, AsItem::QName, AsCard::ExactlyOne, "XTTE0570").unwrap_err().code, "XPTY0117");
    assert!(as_convert(one(q(None, None, "foo")), AsItem::QName, AsCard::ExactlyOne, "XTTE0570").is_ok());
}

/// General comparison casts an untyped operand to xs:QName in the
/// expression's STATIC namespace context (XPath 3.1 §3.7.2, F&O 3.1 §18.2):
/// XSLT30TS choose-0106 and probe p43, arbitrated against SaxonJ-HE 13.0.
#[test]
fn untyped_compares_with_a_qname_in_the_static_context() {
    use weft_xdm::rt::StaticNs;
    use weft_xdm::tree::QName;
    let q = |ns: Option<&str>, l: &str| one(AtomicValue::QName(QName::new(ns, None, l)));
    let u = |s: &str| vec![Item::Atomic(AtomicValue::untyped(s))];
    static ONE: StaticNs = StaticNs { bindings: &[("my", "http://uri.one/")], default_element: None };
    static THREE: StaticNs = StaticNs { bindings: &[("my", "http://uri.three/")], default_element: Some("urn:d") };
    let three = q(Some("http://uri.three/"), "problem");
    // choose-0106: the same comparison, three answers by context.
    assert!(!rt::general_compare(&u("my:problem"), &three, Cmp::Eq, &ONE).unwrap());
    assert!(rt::general_compare(&u("my:problem"), &three, Cmp::Eq, &THREE).unwrap());
    assert!(rt::general_compare(&three, &u(" my:problem "), Cmp::Eq, &THREE).unwrap());
    // No prefix: the default element/type namespace (K2-SeqExprCast-201).
    assert!(rt::general_compare(&u("b"), &q(Some("urn:d"), "b"), Cmp::Eq, &THREE).unwrap());
    assert!(rt::general_compare(&u("b"), &q(None, "b"), Cmp::Eq, &ONE).unwrap());
    // xml is always bound.
    assert!(rt::general_compare(&u("xml:lang"), &q(Some("http://www.w3.org/XML/1998/namespace"), "lang"), Cmp::Eq, &rt::NO_NAMESPACES).unwrap());
    let code = |r: Result<bool, weft_xdm::error::XdmError>| r.unwrap_err().code;
    assert_eq!(code(rt::general_compare(&u("zz:b"), &three, Cmp::Eq, &ONE)), "FONS0004");
    assert_eq!(code(rt::general_compare(&u("1x"), &three, Cmp::Eq, &ONE)), "FORG0001");
    assert_eq!(code(rt::general_compare(&u("Q{urn:e}b"), &three, Cmp::Eq, &ONE)), "FORG0001");
    assert_eq!(code(rt::general_compare(&u("my:problem"), &three, Cmp::Lt, &THREE)), "XPTY0004");
    // A STRING is not cast (only untypedAtomic is): XPTY0004 (p43 g23).
    let s = one(AtomicValue::string("my:problem"));
    assert_eq!(code(rt::general_compare(&s, &three, Cmp::Eq, &THREE)), "XPTY0004");
    // …nor is an untyped value compared by value comparison (p43 g14).
    assert!(rt::value_compare(&u("my:problem"), &three, Cmp::Eq).is_err());
}

/// An untyped operand against a date, time or dateTime casts to it (p43 d01–d06).
#[test]
fn untyped_compares_with_temporal_values() {
    let u = |s: &str| vec![Item::Atomic(AtomicValue::untyped(s))];
    assert!(rt::general_compare(&u("2020-01-02"), &one(date("2020-01-02")), Cmp::Eq, &rt::NO_NAMESPACES).unwrap());
    assert!(rt::general_compare(&one(date("2021-01-01")), &u("2020-01-02"), Cmp::Gt, &rt::NO_NAMESPACES).unwrap());
    assert!(rt::general_compare(&u("10:00:00"), &one(time("10:00:00")), Cmp::Eq, &rt::NO_NAMESPACES).unwrap());
    assert_eq!(rt::general_compare(&u("1x"), &one(date("2020-01-02")), Cmp::Eq, &rt::NO_NAMESPACES).unwrap_err().code, "FORG0001");
}

/// An untyped operand against a boolean casts by xs:boolean's lexical
/// rules, and a form outside them is FORG0001 (p43 g24–g26).
#[test]
fn untyped_compares_with_a_boolean_by_its_lexical_space() {
    let u = |s: &str| vec![Item::Atomic(AtomicValue::untyped(s))];
    let t = one(AtomicValue::Boolean(true));
    assert!(rt::general_compare(&u(" true "), &t, Cmp::Eq, &rt::NO_NAMESPACES).unwrap());
    assert!(rt::general_compare(&u("1"), &t, Cmp::Eq, &rt::NO_NAMESPACES).unwrap());
    assert!(!rt::general_compare(&t, &u("0"), Cmp::Eq, &rt::NO_NAMESPACES).unwrap());
    assert_eq!(rt::general_compare(&u("yes"), &t, Cmp::Eq, &rt::NO_NAMESPACES).unwrap_err().code, "FORG0001");
}
