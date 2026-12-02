//! `!` (XPath 3.1 §3.3.3), fn:data (F&O 3.1 §2.4) and fn:number (§4.5.1).
//!
//! Every expectation is the ENGINE's answer and SaxonJ-HE 13.0's, arbitrated
//! 2026-09-23 case by case (scratchpad/p35). fn:number parted from Saxon
//! twice, both engine bugs fixed the same day: `Infinity` is not an
//! xs:double lexical form (NaN, not INF), and `-0` keeps its sign.

use weft_xdm::rt::{self, Item};
use weft_xdm::value::AtomicValue;
use weft_xdm::Document;

fn s(v: &str) -> Vec<Item<'static>> {
    vec![Item::Atomic(AtomicValue::String(v.into(), weft_xdm::value::StrType::Str))]
}
fn u(v: &str) -> Vec<Item<'static>> {
    vec![Item::Atomic(AtomicValue::UntypedAtomic(v.into()))]
}
fn i(x: i64) -> Item<'static> {
    Item::Atomic(AtomicValue::Integer(x.into()))
}

fn answer(r: weft_xdm::XdmResult<rt::Seq<'_>>) -> String {
    match r {
        Ok(seq) => seq.iter().map(|i| i.string_value().unwrap()).collect::<Vec<_>>().join(" "),
        Err(e) => e.code.to_string(),
    }
}

fn num(v: Vec<Item<'static>>) -> String {
    answer(rt::fn_number(&v, false))
}

#[test]
fn number_reads_the_xs_double_lexical_space() {
    assert_eq!(num(s("12")), "12");
    assert_eq!(num(s(" 12 ")), "12");
    assert_eq!(num(s("1e2")), "100");
    assert_eq!(num(s("+12")), "12");
    assert_eq!(num(s(".5")), "0.5");
    assert_eq!(num(s("INF")), "INF");
    assert_eq!(num(s("+INF")), "INF");
    assert_eq!(num(s("-INF")), "-INF");
    assert_eq!(num(s("abc")), "NaN");
    assert_eq!(num(s("")), "NaN");
    assert_eq!(num(s("0x10")), "NaN");
    assert_eq!(num(s("inf")), "NaN", "Rust's own spelling is not XSD's");
}

/// The engine answered INF and 0 until 2026-09-23.
#[test]
fn number_infinity_is_nan_and_negative_zero_keeps_its_sign() {
    assert_eq!(num(s("Infinity")), "NaN");
    assert_eq!(num(u("-Infinity")), "NaN");
    assert_eq!(num(s("-0")), "-0");
    assert_eq!(num(u(" -0 ")), "-0");
}

/// …and the ARITHMETIC path the same, since the engine's shared reader
/// lost the alias too (2026-09-24): an untypedAtomic `Infinity` is a failed
/// cast, FORG0001 (SaxonJ-HE 13.0), and `-0` keeps its sign.
#[test]
fn the_arithmetic_path_reads_the_xsd_lexical_space() {
    let one = vec![i(1)];
    assert_eq!(answer(rt::arith(&u("Infinity"), &one, rt::Arith::Add, false)), "FORG0001");
    assert_eq!(answer(rt::arith(&u("INF"), &one, rt::Arith::Add, false)), "INF");
    assert_eq!(answer(rt::arith(&u("-0"), &one, rt::Arith::Mul, false)), "-0");
}

#[test]
fn number_argument_rules() {
    assert_eq!(num(vec![]), "NaN");
    assert_eq!(num(vec![Item::Atomic(AtomicValue::Boolean(true))]), "1");
    assert_eq!(num(vec![i(1), i(2)]), "XPTY0004");
    assert_eq!(answer(rt::fn_number(&[i(1), i(2)], true)), "1", "1.0: the first item");
}

#[test]
fn data_atomizes_every_item() {
    let doc = Document::parse("<doc><n>a</n><n>b</n></doc>").unwrap();
    let ns: Vec<Item> = doc.root_ref().children().next().unwrap().children().map(Item::Node).collect();
    let d = rt::fn_data(&ns).unwrap();
    assert_eq!(d.len(), 2);
    assert!(matches!(&d[0], Item::Atomic(AtomicValue::UntypedAtomic(v)) if v.as_ref() == "a"), "untyped, not string");
    assert_eq!(answer(rt::fn_data(&[i(1), Item::Atomic(AtomicValue::Boolean(true))])), "1 true");
    assert_eq!(rt::fn_data(&[]).unwrap().len(), 0);
}

#[test]
fn simple_map_keeps_order_and_duplicates_and_gives_each_item_a_focus() {
    let input = vec![i(3), i(1), i(3)];
    let r = rt::simple_map(input, |f| {
        Ok(vec![Item::Atomic(AtomicValue::Integer(((f.position * 10 + f.size) as i64).into()))])
    });
    assert_eq!(answer(r), "13 23 33", "position and size of each");
    let doc = Document::parse("<doc><n/><n/></doc>").unwrap();
    let ns: Vec<Item> = doc.root_ref().children().next().unwrap().children().map(Item::Node).collect();
    let root = doc.root_ref();
    let roots = rt::simple_map(ns, |_| Ok(vec![Item::Node(root)])).unwrap();
    assert_eq!(roots.len(), 2, "the same node twice: a simple map does not deduplicate");
}
