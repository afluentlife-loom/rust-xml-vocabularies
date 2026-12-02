//! xs:decimal construction and fn:sum over decimals (F&O 3.1 §19.1.2.2,
//! §14.4.5). si-group-006 sums `xs:decimal(@value)` over 1.5, 2.25, 3.52:
//! the engine and SaxonJ-HE 13.0 both answer `7.27` — exact, where a
//! double sum reads `7.2700000000000005`.

use weft_xdm::rt::{self, AsItem, Item};
use weft_xdm::value::{AtomicValue, Decimal};

fn untyped(s: &str) -> Vec<Item<'static>> {
    vec![Item::Atomic(AtomicValue::UntypedAtomic(s.into()))]
}

fn string_of(seq: &[Item<'_>]) -> String {
    seq.iter().map(|i| i.string_value().unwrap()).collect::<Vec<_>>().join(" ")
}

#[test]
fn a_decimal_constructor_is_exact_and_a_sum_of_decimals_stays_a_decimal() {
    let mut all = Vec::new();
    for s in ["1.5", "2.25", "3.52"] {
        let v = rt::cast(untyped(s), AsItem::Decimal).unwrap();
        assert!(matches!(v[0], Item::Atomic(AtomicValue::Decimal(_))), "{s} is an xs:decimal");
        all.extend(v);
    }
    let sum = rt::fn_sum(&all).unwrap();
    assert!(matches!(sum[0], Item::Atomic(AtomicValue::Decimal(_))));
    assert_eq!(string_of(&sum), "7.27");
}

#[test]
fn the_decimal_lexical_space_has_no_exponent_and_no_specials() {
    for bad in ["1e2", "INF", "NaN", "abc"] {
        let e = rt::cast(untyped(bad), AsItem::Decimal).unwrap_err();
        assert_eq!(e.code, "FORG0001", "{bad}");
    }
    let from_integer = rt::cast(vec![Item::Atomic(AtomicValue::Integer(3.into()))], AsItem::Decimal).unwrap();
    assert!(matches!(from_integer[0], Item::Atomic(AtomicValue::Decimal(Decimal { unscaled: weft_xdm::value::Int::Small(3), scale: 0 }))));
    let to_integer = rt::cast(rt::cast(untyped("-7.9"), AsItem::Decimal).unwrap(), AsItem::Integer).unwrap();
    assert!(matches!(to_integer[0], Item::Atomic(AtomicValue::Integer(weft_xdm::value::Int::Small(-7)))), "truncated toward zero");
}

#[test]
fn a_sum_with_a_double_is_a_double_and_of_integers_an_integer() {
    let ints = vec![Item::Atomic(AtomicValue::Integer(2.into())), Item::Atomic(AtomicValue::Integer(3.into()))];
    assert!(matches!(rt::fn_sum(&ints).unwrap()[0], Item::Atomic(AtomicValue::Integer(weft_xdm::value::Int::Small(5)))));
    assert!(matches!(rt::fn_sum(&[]).unwrap()[0], Item::Atomic(AtomicValue::Integer(weft_xdm::value::Int::Small(0)))));
    let mixed = vec![Item::Atomic(AtomicValue::Integer(2.into())), untyped("0.5").remove(0)];
    assert!(matches!(rt::fn_sum(&mixed).unwrap()[0], Item::Atomic(AtomicValue::Double(_))));
}
