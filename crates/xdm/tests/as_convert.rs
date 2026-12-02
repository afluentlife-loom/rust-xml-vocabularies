//! The `as=` function conversion rules (XPath 3.1 §3.1.5.2 as XSLT 3.0
//! §9.3 applies them), each cell checked against the ENGINE's answer for
//! the same declaration over `<r><n>42</n><m>7</m></r>`:
//!
//! | as=          | select      | engine                |
//! |--------------|-------------|-----------------------|
//! | xs:integer   | /r/n        | 42                    |
//! | xs:integer   | '42'        | XTTE0570 (a string)   |
//! | xs:string    | /r/n        | "42"                  |
//! | xs:double    | /r/n        | 42                    |
//! | xs:integer   | /r/*        | XTTE0570 (two items)  |
//! | xs:integer?  | ()          | empty                 |
//! | xs:integer+  | ()          | XTTE0570              |
//! | xs:integer*  | /r/*        | 42 7                  |
//! | element()    | /r/n        | the element           |
//! | element()    | /r/n/text() | XTTE0570              |
//!
//! The ratchet cannot hold these: the suite cases the Rust tier compiles
//! do not discriminate the cardinality check or the untyped cast (both
//! falsifications stayed green), so they are held here.

use weft_xdm::rt::{self, AsCard, AsItem, Item};
use weft_xdm::value::AtomicValue;
use weft_xdm::{Document, NodeRef};

const CODE: &str = "XTTE0570";

fn doc() -> std::rc::Rc<Document> {
    Document::parse("<r><n>42</n><m>7</m></r>").unwrap()
}

fn elements<'d>(d: &'d Document) -> Vec<NodeRef<'d>> {
    d.root_ref()
        .descendants()
        .into_iter()
        .filter(|n| n.kind() == weft_xdm::NodeKind::Element && n.name().map(|q| &*q.local != "r").unwrap_or(false))
        .collect()
}

fn ok(seq: weft_xdm::XdmResult<Vec<Item<'_>>>) -> Vec<String> {
    seq.expect("converted").iter().map(|i| i.string_value().unwrap()).collect()
}

#[test]
fn an_untyped_value_is_cast_to_the_expected_type() {
    let d = doc();
    let n = vec![Item::Node(elements(&d)[0])];
    assert_eq!(ok(rt::as_convert(n.clone(), AsItem::Integer, AsCard::ExactlyOne, CODE)), vec!["42"]);
    assert_eq!(ok(rt::as_convert(n.clone(), AsItem::Str, AsCard::ExactlyOne, CODE)), vec!["42"]);
    assert_eq!(ok(rt::as_convert(n, AsItem::Double, AsCard::ExactlyOne, CODE)), vec!["42"]);
}

#[test]
fn a_string_is_not_cast_to_a_number() {
    let s = vec![Item::Atomic(AtomicValue::string("42"))];
    assert!(rt::as_convert(s, AsItem::Integer, AsCard::ExactlyOne, CODE).is_err());
}

#[test]
fn cardinality_is_checked() {
    let d = doc();
    let two: Vec<Item<'_>> = elements(&d).into_iter().map(Item::Node).collect();
    assert!(rt::as_convert(two.clone(), AsItem::Integer, AsCard::ExactlyOne, CODE).is_err());
    assert_eq!(ok(rt::as_convert(two, AsItem::Integer, AsCard::ZeroOrMore, CODE)), vec!["42", "7"]);
    assert!(rt::as_convert(Vec::new(), AsItem::Integer, AsCard::ZeroOrOne, CODE).is_ok());
    assert!(rt::as_convert(Vec::new(), AsItem::Integer, AsCard::OneOrMore, CODE).is_err());
}

#[test]
fn a_node_kind_is_checked_without_atomizing() {
    let d = doc();
    let n = elements(&d)[0];
    assert!(rt::as_convert(vec![Item::Node(n)], AsItem::Element, AsCard::ExactlyOne, CODE).is_ok());
    let text = n.children().next().expect("the text node");
    assert!(rt::as_convert(vec![Item::Node(text)], AsItem::Element, AsCard::ExactlyOne, CODE).is_err());
}
