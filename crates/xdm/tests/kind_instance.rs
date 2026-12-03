//! Kind tests as path steps (XPath 3.1 §3.3.2.1) and `instance of`
//! (XPath 3.1 §3.14.1). Every expectation is the engine's answer and SaxonJ-HE
//! 13.0's over `<r id="r1"><!--c1--><?x d1?><?y d2?>t1<a k="1">ta<!--c2--><b/></a><x/></r>`,
//! measured 2026-09-19 (probe ki/, 50 cells, identical).

use weft_xdm::rt::{self, AsCard, AsItem, Axis, Item, KindTest, NameTest};
use weft_xdm::value::AtomicValue;
use weft_xdm::{Document, NodeKind};

const SOURCE: &str = "<r id=\"r1\"><!--c1--><?x d1?><?y d2?>t1<a k=\"1\">ta<!--c2--><b/></a><x/></r>";

fn r(doc: &Document) -> Vec<Item<'_>> {
    vec![Item::Node(doc.root_ref().children().next().unwrap())]
}

#[test]
fn kind_steps_on_each_axis() {
    let doc = Document::parse(SOURCE).unwrap();
    let r = r(&doc);
    let n = |axis, test| rt::kind_step(&r, axis, test).unwrap().len();
    assert_eq!(n(Axis::Child, KindTest::Text), 1);
    assert_eq!(n(Axis::Child, KindTest::Comment), 1);
    assert_eq!(n(Axis::Child, KindTest::Pi(None)), 2);
    assert_eq!(n(Axis::Child, KindTest::Pi(Some("x"))), 1);
    assert_eq!(n(Axis::Attribute, KindTest::AnyNode), 1, "attribute::node()");
    assert_eq!(n(Axis::Child, KindTest::Attribute(None)), 0, "child::attribute()");
    assert_eq!(n(Axis::Descendant, KindTest::Comment), 2);
    assert_eq!(n(Axis::Descendant, KindTest::Text), 2);
    assert_eq!(n(Axis::DescendantOrSelf, KindTest::Comment), 2);
    assert_eq!(n(Axis::Child, KindTest::Element(None)), 2);
    assert_eq!(n(Axis::Child, KindTest::Element(Some(NameTest::Local("a")))), 1);
    assert_eq!(n(Axis::SelfAxis, KindTest::Text), 0, "self::text() of an element");
}

#[test]
fn instance_of_checks_cardinality_then_each_item() {
    let doc = Document::parse(SOURCE).unwrap();
    let int = |i: i64| Item::Atomic(AtomicValue::Integer(i.into()));
    assert!(rt::instance_of(&[int(5)], AsCard::ExactlyOne, |i| AsItem::Decimal.accepts(i)), "5 instance of xs:decimal");
    assert!(!rt::instance_of(&[int(1), int(2)], AsCard::ExactlyOne, |i| AsItem::Integer.accepts(i)));
    assert!(rt::instance_of(&[int(1), int(2)], AsCard::OneOrMore, |i| AsItem::Integer.accepts(i)));
    assert!(rt::instance_of(&[], AsCard::ZeroOrOne, |i| AsItem::Integer.accepts(i)));
    assert!(!rt::instance_of(&[], AsCard::ExactlyOne, |i| AsItem::Integer.accepts(i)));
    let s = Item::Atomic(AtomicValue::String("a".into(), weft_xdm::value::StrType::Str));
    assert!(!rt::instance_of(&[s.clone()], AsCard::ExactlyOne, |i| AsItem::UntypedAtomic.accepts(i)));
    assert!(rt::instance_of(&[s], AsCard::ExactlyOne, |i| AsItem::AnyAtomic.accepts(i)));
    let a = rt::kind_step(&r(&doc), Axis::Child, KindTest::Element(Some(NameTest::Local("a")))).unwrap();
    let untyped = Item::Atomic(a[0].atomize().unwrap());
    assert!(rt::instance_of(&[untyped], AsCard::ExactlyOne, |i| AsItem::UntypedAtomic.accepts(i)), "data(/r/a)");
    let is_a = |i: &Item<'_>| i.as_node().map(|n| KindTest::Element(Some(NameTest::Local("a"))).matches(n)).unwrap_or(false);
    assert!(rt::instance_of(&a, AsCard::ExactlyOne, is_a));
    assert_eq!(a[0].as_node().unwrap().kind(), NodeKind::Element);
}
