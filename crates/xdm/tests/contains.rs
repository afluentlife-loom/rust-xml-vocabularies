//! fn:contains (F&O 3.1 §5.5.1) under the codepoint collation, with its
//! `xs:string?` arguments converted by the function conversion rules
//! (XPath 3.1 §3.1.5.2). Every expectation is the ENGINE's answer and
//! SaxonJ-HE 13.0's, measured 2026-09-20 over `<doc><a>xa</a><a>yb</a></doc>`.

use weft_xdm::rt::{self, Item};
use weft_xdm::value::AtomicValue;
use weft_xdm::Document;

fn s(v: &str) -> Vec<Item<'static>> {
    vec![Item::Atomic(AtomicValue::String(v.into(), weft_xdm::value::StrType::Str))]
}

fn answer(r: weft_xdm::XdmResult<rt::Seq<'_>>) -> String {
    match r {
        Ok(seq) => seq.iter().map(|i| i.string_value().unwrap()).collect::<Vec<_>>().join(" "),
        Err(e) => e.code.to_string(),
    }
}

#[test]
fn empty_strings_and_empty_sequences() {
    assert_eq!(answer(rt::fn_contains(&s("abc"), &s("b"), false)), "true");
    assert_eq!(answer(rt::fn_contains(&s("abc"), &s(""), false)), "true");
    assert_eq!(answer(rt::fn_contains(&s(""), &s(""), false)), "true");
    assert_eq!(answer(rt::fn_contains(&[], &s("a"), false)), "false");
    assert_eq!(answer(rt::fn_contains(&s("abc"), &[], false)), "true");
    assert_eq!(answer(rt::fn_contains(&s("abc"), &s("B"), false)), "false", "codepoints");
}

#[test]
fn a_non_string_or_a_plural_argument_is_xpty0004() {
    let one = vec![Item::Atomic(AtomicValue::Integer(1.into()))];
    assert_eq!(answer(rt::fn_contains(&one, &s("1"), false)), "XPTY0004");
    let two = vec![Item::Atomic(AtomicValue::String("a".into(), weft_xdm::value::StrType::Str)), Item::Atomic(AtomicValue::String("b".into(), weft_xdm::value::StrType::Str))];
    assert_eq!(answer(rt::fn_contains(&two, &s("a"), false)), "XPTY0004");
}

#[test]
fn an_untyped_node_is_its_string_and_compat_takes_the_first_item_as_a_string() {
    let doc = Document::parse("<doc><a>xa</a><a>yb</a></doc>").unwrap();
    let r = doc.root_ref().children().next().unwrap();
    let aa: Vec<Item> = r.children().map(Item::Node).collect();
    assert_eq!(answer(rt::fn_contains(&aa[..1], &s("x"), false)), "true");
    assert_eq!(answer(rt::fn_contains(&aa, &s("y"), true)), "false", "1.0: only the first a");
    let n123 = vec![Item::Atomic(AtomicValue::Integer(123.into()))];
    let n2 = vec![Item::Atomic(AtomicValue::Integer(2.into()))];
    assert_eq!(answer(rt::fn_contains(&n123, &n2, true)), "true", "1.0: numbers through fn:string");
}
