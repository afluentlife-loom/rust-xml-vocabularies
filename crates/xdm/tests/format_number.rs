//! fn:format-number (F&O 3.1 §4.7) over pictures analysed at compile time.
//! Each SubPicture is what the engine's %PARSE-SUB-PICTURE makes of the
//! picture named beside it; every expectation is the engine's answer and
//! SaxonJ-HE 13.0's, measured 2026-09-20 (probe fn/).

use weft_xdm::rt::{self, DecimalFormat, Item, Picture, SubPicture};
use weft_xdm::value::{AtomicValue, Decimal};

const fn pic(min_int: usize, min_frac: usize, max_frac: usize, int_groups: &'static [usize], regular: usize) -> SubPicture {
    SubPicture { prefix: "", suffix: "", min_int, min_frac, max_frac, int_groups, regular, multiplier: 1, exp_char: None, min_exp: 0, zero_digit: '0' }
}

fn d(x: f64) -> Vec<Item<'static>> {
    vec![Item::Atomic(AtomicValue::Double(x))]
}

fn fmt(v: &[Item<'_>], pos: SubPicture, neg: Option<SubPicture>) -> String {
    let pos = Picture::Valid(pos);
    let neg = neg.map(Picture::Valid);
    match rt::format_number(v, &pos, neg.as_ref(), &DecimalFormat::DEFAULT) {
        Ok(s) => s[0].string_value().unwrap(),
        Err(e) => e.code.to_string(),
    }
}

#[test]
fn grouping_rounding_and_the_minus_sign() {
    // '#,##0.00'
    let p = || pic(1, 2, 2, &[3], 3);
    assert_eq!(fmt(&d(1234.5), p(), None), "1,234.50");
    assert_eq!(fmt(&d(-1234.5), p(), None), "-1,234.50");
    // '###,##0,00' — irregular positions {2,5}
    assert_eq!(fmt(&[Item::Atomic(AtomicValue::Integer(987654321.into()))], pic(3, 0, 0, &[2, 5], 0), None), "9876,543,21");
    // '0': halves to even
    assert_eq!(fmt(&d(2.5), pic(1, 0, 0, &[], 0), None), "2");
    assert_eq!(fmt(&d(3.5), pic(1, 0, 0, &[], 0), None), "4");
    // '#' over 1e25: the shortest rendering's digits, not the binary value's
    assert_eq!(fmt(&d(1e25), pic(1, 0, 0, &[], 0), None), "10000000000000000000000000");
}

#[test]
fn exact_decimals_and_doubles_round_on_their_decimal_digits() {
    // '0.00'
    let dec = vec![Item::Atomic(AtomicValue::Decimal(Decimal::new(1005, 3)))];
    assert_eq!(fmt(&dec, pic(1, 2, 2, &[], 0), None), "1.00");
    assert_eq!(fmt(&d(1.015), pic(1, 2, 2, &[], 0), None), "1.02");
    // '#.#': no leading zero
    assert_eq!(fmt(&d(0.2), pic(0, 1, 1, &[], 0), None), ".2");
    assert_eq!(fmt(&d(0.0), pic(0, 1, 1, &[], 0), None), ".0");
}

#[test]
fn nan_infinity_negative_zero_and_the_negative_sub_picture() {
    assert_eq!(fmt(&[], pic(1, 0, 0, &[], 0), None), "NaN");
    assert_eq!(fmt(&d(f64::NAN), pic(1, 0, 0, &[], 0), None), "NaN");
    // '0;(0)'
    let neg = || SubPicture { prefix: "(", suffix: ")", ..pic(1, 0, 0, &[], 0) };
    assert_eq!(fmt(&[Item::Atomic(AtomicValue::Integer((-5).into()))], pic(1, 0, 0, &[], 0), Some(neg())), "(5)");
    assert_eq!(fmt(&d(f64::NEG_INFINITY), pic(1, 0, 0, &[], 0), Some(neg())), "(Infinity)");
    assert_eq!(fmt(&d(-0.0), pic(1, 0, 0, &[], 0), None), "-0", "negative zero is negative for xs:double");
}

#[test]
fn percent_exponent_and_an_invalid_picture() {
    // '###.###%'
    let pct = SubPicture { suffix: "%", multiplier: 100, ..pic(1, 0, 3, &[], 0) };
    assert_eq!(fmt(&d(0.4857), pct, None), "48.57%");
    // '0.0000e0' (the default exponent separator is `e')
    let e = SubPicture { exp_char: Some('e'), min_exp: 1, ..pic(1, 4, 4, &[], 0) };
    assert_eq!(fmt(&d(123.456), e, None), "1.2346e2");
    let bad = Picture::Invalid("`!' is not allowed between the digits of a picture");
    let err = rt::format_number(&d(1.0), &bad, None, &DecimalFormat::DEFAULT).unwrap_err();
    assert_eq!(err.code, "FODF1310");
    // a string is not numeric
    let s = vec![Item::Atomic(AtomicValue::String("12".into(), weft_xdm::value::StrType::Str))];
    assert_eq!(fmt(&s, pic(1, 0, 0, &[], 0), None), "XPTY0004");
}
