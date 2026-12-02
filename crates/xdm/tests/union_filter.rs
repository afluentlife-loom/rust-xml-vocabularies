//! `A | B` over nodes (XPath 3.1 §3.4.2) and a filter over a whole
//! sequence (§3.3.3). The engine's answers and SaxonJ-HE 13.0's over
//! `<r><a id="a1" k="x">1</a><b id="b1">2</b><a id="a2">3</a><c><a id="a3">4</a></c></r>`,
//! 2026-09-19: `//b | //a` is a1 b1 a2 a3; `//a | //a` a1 a2 a3; `@k | //a`
//! puts a1 before its attribute; `1 | //a` is XPTY0004; `(1,2,3)[2.0]` 2,
//! `[1.5]` nothing, `('a','b')['x']` both.

use weft_xdm::rt::{self, Item};
use weft_xdm::value::AtomicValue;
use weft_xdm::{Document, NodeKind, NodeRef};

const SOURCE: &str = "<r><a id=\"a1\" k=\"x\">1</a><b id=\"b1\">2</b><a id=\"a2\">3</a><c><a id=\"a3\">4</a></c></r>";

fn named<'d>(doc: &'d Document, local: &str) -> Vec<Item<'d>> {
    doc.root_ref()
        .descendants()
        .into_iter()
        .filter(|n| n.kind() == NodeKind::Element && n.name().map(|q| q.local.as_ref() == local).unwrap_or(false))
        .map(Item::Node)
        .collect()
}

fn ids(seq: &[Item<'_>]) -> Vec<String> {
    seq.iter()
        .map(|i| {
            let n: NodeRef<'_> = i.as_node().unwrap();
            match n.kind() {
                NodeKind::Attribute => "@".to_string(),
                _ => n.attributes().find(|a| a.name().unwrap().local.as_ref() == "id").and_then(|a| a.value()).unwrap_or("").to_string(),
            }
        })
        .collect()
}

#[test]
fn union_is_document_order_without_duplicates() {
    let doc = Document::parse(SOURCE).unwrap();
    let (a, b) = (named(&doc, "a"), named(&doc, "b"));
    assert_eq!(ids(&rt::union(&b, &a).unwrap()), ["a1", "b1", "a2", "a3"]);
    assert_eq!(ids(&rt::union(&a, &a).unwrap()), ["a1", "a2", "a3"]);
    let k: Vec<Item<'_>> = a[0].as_node().unwrap().attributes().map(Item::Node).filter(|i| i.as_node().unwrap().name().unwrap().local.as_ref() == "k").collect();
    assert_eq!(ids(&rt::union(&k, &a).unwrap()), ["a1", "@", "a2", "a3"], "an element precedes its attributes");
    assert_eq!(ids(&rt::union(&[], &b).unwrap()), ["b1"]);
    let one = [Item::Atomic(AtomicValue::Integer(1.into()))];
    assert_eq!(rt::union(&one, &a).err().map(|e| e.code).as_deref(), Some("XPTY0004"));
}

#[test]
fn a_filter_selects_by_position_or_by_ebv() {
    let seq: Vec<Item<'static>> = (1..=3).map(|i| Item::Atomic(AtomicValue::Integer(i.into()))).collect();
    let pick = |v: Item<'static>| rt::filter(seq.clone(), move |_f: &rt::Focus<'static>| Ok(vec![v.clone()])).unwrap().len();
    assert_eq!(pick(Item::Atomic(AtomicValue::Double(2.0))), 1);
    assert_eq!(pick(Item::Atomic(AtomicValue::Double(1.5))), 0);
    assert_eq!(pick(Item::Atomic(AtomicValue::String("x".into(), weft_xdm::value::StrType::Str))), 3, "a non-empty string is true for every item");
    assert_eq!(pick(Item::Atomic(AtomicValue::String("".into(), weft_xdm::value::StrType::Str))), 0);
}
