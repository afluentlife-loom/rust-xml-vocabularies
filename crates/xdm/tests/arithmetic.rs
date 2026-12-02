//! Arithmetic (XPath 3.1 §3.5, F&O 3.1 §4.2). Every expectation is the
//! engine's answer and SaxonJ-HE 13.0's, byte-identical (probes ar3 / ar1 /
//! dv of 2026-09-19): decimal division quantized at max(18, scale of the
//! dividend) with a tie toward zero; in XPath 1.0 compatibility every
//! operand a double.

use weft_xdm::rt::{self, Arith, Item};
use weft_xdm::value::AtomicValue;
use weft_xdm::Document;

fn int(i: i64) -> Vec<Item<'static>> {
    rt::integer(i)
}
fn dec(u: i128, s: u8) -> Vec<Item<'static>> {
    rt::decimal(u, s)
}
fn dbl(x: f64) -> Vec<Item<'static>> {
    rt::double(x)
}
fn show(r: weft_xdm::XdmResult<Vec<Item<'_>>>) -> String {
    match r {
        Ok(v) => v.iter().map(|i| i.string_value().unwrap()).collect::<Vec<_>>().join(" "),
        Err(e) => format!("ERR:{}", e.code),
    }
}
fn op(a: &[Item<'_>], b: &[Item<'_>], o: Arith) -> String {
    show(rt::arith(a, b, o, false))
}
fn bc(a: &[Item<'_>], b: &[Item<'_>], o: Arith) -> String {
    show(rt::arith(a, b, o, true))
}

#[test]
fn strict_integer_decimal_double() {
    assert_eq!(op(&int(7), &int(2), Arith::Div), "3.5");
    assert_eq!(op(&int(1), &int(3), Arith::Div), "0.333333333333333333");
    assert_eq!(op(&int(-7), &int(2), Arith::IDiv), "-3");
    assert_eq!(op(&int(-7), &int(3), Arith::Mod), "-1");
    assert_eq!(op(&int(7), &int(-3), Arith::Mod), "1");
    assert_eq!(op(&dec(75, 1), &int(2), Arith::Mod), "1.5");
    assert_eq!(op(&dec(1, 1), &dec(2, 1), Arith::Add), "0.3");
    assert_eq!(op(&dbl(1.0), &dbl(0.0), Arith::Div), "INF");
    assert_eq!(op(&dbl(0.0), &dbl(0.0), Arith::Div), "NaN");
    assert_eq!(op(&int(1), &int(0), Arith::Div), "ERR:FOAR0001");
    assert_eq!(op(&int(1), &int(0), Arith::IDiv), "ERR:FOAR0001");
    assert_eq!(op(&int(1), &int(0), Arith::Mod), "ERR:FOAR0001");
    assert_eq!(op(&dbl(3.0), &dbl(0.0), Arith::Mod), "NaN");
    assert_eq!(op(&dbl(1e308), &int(10), Arith::Mul), "INF");
    assert_eq!(op(&dec(25, 1), &int(1), Arith::IDiv), "2");
    assert_eq!(op(&dec(1, 1), &int(3), Arith::Mul), "0.3");
    assert_eq!(op(&[], &int(1), Arith::Add), "");
}

#[test]
fn decimal_division_is_quantized_half_down() {
    // (2 div 3) * 3 is NOT 2: the quotient is a decimal value.
    let q = rt::arith(&int(2), &int(3), Arith::Div, false).unwrap();
    assert_eq!(show(Ok(q.clone())), "0.666666666666666667");
    assert_eq!(op(&q, &int(3), Arith::Mul), "2.000000000000000001");
    assert_eq!(op(&int(3), &int(524288), Arith::Div), "0.000005722045898437");
    assert_eq!(op(&int(1), &int(524288), Arith::Div), "0.000001907348632812");
    assert_eq!(op(&dec(1234567890123456789, 19), &int(1), Arith::Div), "0.1234567890123456789");
    assert_eq!(op(&int(1), &dec(30000, 4), Arith::Div), "0.333333333333333333");
    assert_eq!(op(&int(1), &int(1024), Arith::Div), "0.0009765625");
}

#[test]
fn compat_doubles_every_operand() {
    assert_eq!(bc(&int(1), &int(3), Arith::Div), "0.3333333333333333");
    assert_eq!(bc(&int(1), &int(0), Arith::Div), "INF");
    assert_eq!(bc(&int(1), &int(0), Arith::Mod), "NaN");
    assert_eq!(bc(&dec(1, 1), &dec(2, 1), Arith::Add), "0.30000000000000004");
    assert_eq!(bc(&int(2147483647), &int(2147483647), Arith::Mul), "4.6116860141324206E18");
    assert_eq!(bc(&[], &int(1), Arith::Add), "NaN");
    assert_eq!(bc(&rt::boolean(true), &int(1), Arith::Add), "2");
    assert_eq!(show(rt::unary(&dec(0, 1), true, true)), "-0");
}

#[test]
fn operand_types() {
    let doc = Document::parse("<r><n>7</n><s>abc</s></r>").unwrap();
    let kids: Vec<Item<'_>> = doc.root_ref().descendants().into_iter().filter(|n| n.kind() == weft_xdm::NodeKind::Element).map(Item::Node).collect();
    let n = vec![kids[1].clone()];
    let s = vec![kids[2].clone()];
    assert_eq!(op(&n, &int(1), Arith::Add), "8");
    assert_eq!(op(&s, &int(1), Arith::Add), "ERR:FORG0001");
    assert_eq!(bc(&s, &int(1), Arith::Add), "NaN");
    assert_eq!(op(&[Item::Atomic(AtomicValue::string("5"))], &int(1), Arith::Add), "ERR:XPTY0004");
    assert_eq!(op(&rt::boolean(true), &int(1), Arith::Add), "ERR:XPTY0004");
    assert_eq!(op(&[kids[1].clone(), kids[1].clone()], &int(1), Arith::Add), "ERR:XPTY0004");
    assert_eq!(show(rt::unary(&n, true, false)), "-7");
}

#[test]
fn ranges() {
    assert_eq!(show(rt::range(&int(1), &int(3), false)), "1 2 3");
    assert_eq!(show(rt::range(&int(3), &int(1), false)), "");
    assert_eq!(show(rt::range(&dec(15, 1), &int(3), false)), "ERR:XPTY0004");
    assert_eq!(show(rt::range(&[], &int(3), false)), "");
    // 1.0 mode: the first item of each (backwards-042: `(1 to 5) to (3,4)`).
    let five = rt::range(&int(1), &int(5), false).unwrap();
    let three_four: Vec<Item<'_>> = int(3).into_iter().chain(int(4)).collect();
    assert_eq!(show(rt::range(&five, &three_four, true)), "1 2 3");
    assert_eq!(show(rt::range(&five, &three_four, false)), "ERR:XPTY0004");
}
