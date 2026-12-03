//! The string-function family (F&O 3.1 §5.4, §5.5) with its arguments
//! converted by the function conversion rules (XPath 3.1 §3.1.5.2).
//!
//! Every expectation is the ENGINE's answer, measured 2026-09-23 against
//! SaxonJ-HE 13.0 case by case. Where they part, the cell says which side
//! the spec takes: two of the five partings were engine bugs, fixed the same
//! day (substring's rounding, string-join under 1.0 compatibility); three are
//! Saxon's (named in each cell).

use weft_xdm::rt::{self, Item};
use weft_xdm::value::AtomicValue;

fn s(v: &str) -> Vec<Item<'static>> {
    vec![Item::Atomic(AtomicValue::String(v.into(), weft_xdm::value::StrType::Str))]
}
fn d(x: f64) -> Vec<Item<'static>> {
    vec![Item::Atomic(AtomicValue::Double(x))]
}
fn i(x: i64) -> Vec<Item<'static>> {
    vec![Item::Atomic(AtomicValue::Integer(x.into()))]
}

fn answer(r: weft_xdm::XdmResult<rt::Seq<'_>>) -> String {
    match r {
        Ok(seq) => seq.iter().map(|i| i.string_value().unwrap()).collect::<Vec<_>>().join(" "),
        Err(e) => e.code.to_string(),
    }
}

fn sub(src: &str, start: f64, len: Option<f64>) -> String {
    let l = len.map(d);
    answer(rt::fn_substring(&s(src), &d(start), l.as_deref(), false))
}

#[test]
fn substring_the_specs_own_examples() {
    assert_eq!(sub("motor car", 6.0, None), " car");
    assert_eq!(sub("metadata", 4.0, Some(3.0)), "ada");
    assert_eq!(sub("12345", 1.5, Some(2.6)), "234");
    assert_eq!(sub("12345", 0.0, Some(3.0)), "12");
    assert_eq!(sub("12345", 5.0, Some(-3.0)), "");
    assert_eq!(sub("12345", -3.0, Some(5.0)), "1");
    assert_eq!(sub("12345", f64::NAN, Some(3.0)), "");
    assert_eq!(sub("12345", 1.0, Some(f64::NAN)), "");
    assert_eq!(sub("12345", -42.0, Some(f64::INFINITY)), "12345");
    assert_eq!(sub("12345", f64::NEG_INFINITY, Some(f64::INFINITY)), "", "-INF + INF is NaN");
}

/// fn:round, not round-half-to-even: the ENGINE answered "2345" and "12"
/// here until 2026-09-23 (CL:ROUND); the spec and Saxon answer these.
#[test]
fn substring_rounds_half_toward_positive_infinity() {
    assert_eq!(sub("12345", 2.5, None), "345");
    assert_eq!(sub("12345", 1.0, Some(2.5)), "123");
    assert_eq!(sub("12345", -0.5, Some(2.0)), "1", "round(-0.5) is -0");
}

/// 2 + 1E300 is a double like any other. SaxonJ-HE 13.0 answers "" here —
/// Saxon's, not the spec's.
#[test]
fn substring_a_huge_length_is_still_a_number() {
    assert_eq!(sub("12345", 2.0, Some(1e300)), "2345");
}

#[test]
fn substring_counts_code_points() {
    assert_eq!(sub("a\u{1F600}b", 2.0, Some(1.0)), "\u{1F600}");
}

#[test]
fn substring_argument_conversion() {
    assert_eq!(answer(rt::fn_substring(&s("12345"), &[], None, false)), "XPTY0004", "xs:double is not optional");
    assert_eq!(answer(rt::fn_substring(&s("12345"), &s("2"), None, false)), "XPTY0004", "a string does not promote");
    assert_eq!(answer(rt::fn_substring(&i(12345), &i(2), None, false)), "XPTY0004", "nor does a number to xs:string");
    let u = vec![Item::Atomic(AtomicValue::UntypedAtomic("2".into()))];
    assert_eq!(answer(rt::fn_substring(&s("12345"), &u, None, false)), "2345", "untyped is cast");
    let ux = vec![Item::Atomic(AtomicValue::UntypedAtomic("x".into()))];
    assert_eq!(answer(rt::fn_substring(&s("12345"), &ux, None, false)), "FORG0001");
    assert_eq!(answer(rt::fn_substring(&i(12345), &s("2"), None, true)), "2345", "1.0: fn:string, fn:number");
    assert_eq!(answer(rt::fn_substring(&s("12345"), &[], None, true)), "", "1.0: number(()) is NaN");
}

#[test]
fn before_after_starts_ends() {
    assert_eq!(answer(rt::fn_substring_before(&s("tattoo"), &s("attoo"), false)), "t");
    assert_eq!(answer(rt::fn_substring_before(&s("tattoo"), &s("tatto"), false)), "");
    assert_eq!(answer(rt::fn_substring_before(&s("abc"), &s(""), false)), "");
    assert_eq!(answer(rt::fn_substring_after(&s("tattoo"), &s("tat"), false)), "too");
    assert_eq!(answer(rt::fn_substring_after(&s("abc"), &s(""), false)), "abc");
    assert_eq!(answer(rt::fn_substring_after(&s("abc"), &s("x"), false)), "");
    assert_eq!(answer(rt::fn_starts_with(&[], &[], false)), "true");
    assert_eq!(answer(rt::fn_starts_with(&s(""), &s("a"), false)), "false");
    assert_eq!(answer(rt::fn_ends_with(&s("tattoo"), &s("atto"), false)), "false");
    assert_eq!(answer(rt::fn_ends_with(&s("abc"), &s(""), false)), "true");
    assert_eq!(answer(rt::fn_starts_with(&i(123), &s("1"), false)), "XPTY0004");
    assert_eq!(answer(rt::fn_starts_with(&i(123), &i(1), true)), "true", "1.0: fn:string");
}

#[test]
fn translate_first_occurrence_decides() {
    let t = |a: &str, m: &str, r: &str| answer(rt::fn_translate(&s(a), &s(m), &s(r), false));
    assert_eq!(t("bar", "abc", "ABC"), "BAr");
    assert_eq!(t("--aaa--", "abc-", "ABC"), "AAA");
    assert_eq!(t("abcdabc", "abc", "AB"), "ABdAB");
    assert_eq!(t("aba", "aa", "xy"), "xbx", "the first a in the map wins");
    assert_eq!(t("a\u{1F600}b", "\u{1F600}", "X"), "aXb", "code points");
}

/// $mapString and $transString are `xs:string`, not `xs:string?`. Under
/// 1.0 compatibility V[1] of () is () and fn:string of that is "" — so the
/// call is legal there. SaxonJ-HE 13.0 refuses it statically; XPath 3.1 §3.1.5.2
/// does not.
#[test]
fn translate_required_strings() {
    assert_eq!(answer(rt::fn_translate(&s("abc"), &[], &s("b"), false)), "XPTY0004");
    assert_eq!(answer(rt::fn_translate(&s("abc"), &[], &s("b"), true)), "abc");
    assert_eq!(answer(rt::fn_translate(&[], &s("a"), &s("b"), false)), "");
}

#[test]
fn normalize_space_is_xmls_s_only() {
    assert_eq!(answer(rt::fn_normalize_space(&s("  a  b\t\nc  "), false)), "a b c");
    assert_eq!(answer(rt::fn_normalize_space(&s("a\u{A0}b "), false)), "a\u{A0}b", "no-break space stays");
    assert_eq!(answer(rt::fn_normalize_space(&[], false)), "");
}

/// $arg1 is `xs:anyAtomicType*` — a SEQUENCE, which 1.0 compatibility's
/// V[1] never reaches. The ENGINE took the first item here until
/// 2026-09-23; the spec and Saxon join them all.
#[test]
fn string_join_is_a_sequence_parameter() {
    let items = vec![
        Item::Atomic(AtomicValue::UntypedAtomic("a".into())),
        Item::Atomic(AtomicValue::UntypedAtomic("b".into())),
    ];
    assert_eq!(answer(rt::fn_string_join(&items, Some(&i(5)), true)), "a5b", "1.0: the separator through fn:string");
    assert_eq!(answer(rt::fn_string_join(&items, None, false)), "ab");
    assert_eq!(answer(rt::fn_string_join(&items, Some(&[]), false)), "XPTY0004", "the separator is xs:string");
    let mixed = vec![
        Item::Atomic(AtomicValue::Double(1.0)),
        Item::Atomic(AtomicValue::Boolean(true)),
    ];
    assert_eq!(answer(rt::fn_string_join(&mixed, Some(&s("|")), false)), "1|true");
}
