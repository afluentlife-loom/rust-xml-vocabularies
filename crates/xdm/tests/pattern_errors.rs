//! XSLT 3.0 §5.5.4: an error while testing a pattern against an item makes
//! that item NOT MATCH — the transformation goes on. W3C import-1201's
//! imported `*[.=117]` casts the document element's whole text to
//! xs:double (FORG0001) and the engine and the suite's expected output
//! agree: no match. The one exception the engine keeps, a circularity
//! (XTDE0640), still raises.

use weft_xdm::rt::{self, Item, KindTest, StepAxis, StepTest};
use weft_xdm::{Document, NodeRef, XdmError, XdmResult};

fn matches<'d>(node: NodeRef<'d>, pred: &dyn Fn(&rt::Focus<'d>) -> XdmResult<rt::Seq<'d>>) -> XdmResult<bool> {
    rt::pattern_predicates_match(node, StepAxis::Child, StepTest::Kind(KindTest::Element(None)), &[pred])
}

#[test]
fn a_predicate_that_raises_is_false_for_that_node_only() {
    let doc = Document::parse("<r><a>1</a><a>x</a></r>").unwrap();
    let r = doc.root_ref().children().next().unwrap();
    let aa: Vec<_> = r.children().collect();
    // `[number(.) = 1]` with a strict cast: the second a raises.
    let pred = |f: &rt::Focus<'_>| {
        let text = f.item.as_ref().unwrap().string_value().unwrap();
        match text.parse::<i64>() {
            Ok(i) => Ok(rt::boolean(i == 1)),
            Err(_) => Err(XdmError::new("FORG0001", "cannot cast")),
        }
    };
    assert!(matches(aa[0], &pred).unwrap());
    assert!(!matches(aa[1], &pred).unwrap(), "no match, not an error");
}

#[test]
fn a_circularity_still_raises() {
    let doc = Document::parse("<r><a/></r>").unwrap();
    let a = doc.root_ref().children().next().unwrap().children().next().unwrap();
    let pred = |_: &rt::Focus<'_>| -> XdmResult<rt::Seq<'_>> { Err(XdmError::new("XTDE0640", "circular")) };
    let e = matches(a, &pred).unwrap_err();
    assert_eq!(e.code, "XTDE0640");
    let _ = Item::Node(a);
}

#[test]
fn a_leading_slash_in_a_parentless_tree_is_xpdy0050() {
    // XPath 3.1 §3.3.1 (XSLT30TS sequence-0135, SaxonJ-HE 13.0): `/` is
    // rooted at fn:root(.), and a root that is not a document node is an
    // error — a parentless element bound by as="element()" is one.
    let doc = Document::parse("<r><a/></r>").unwrap();
    let a = doc.root_ref().children().next().unwrap();
    let focus = rt::Focus::of_node(a);
    assert!(rt::root_node(&focus).is_ok(), "the source document's root is a document node");
    let arena = weft_xdm::arena::TreeArena::new();
    let mut tree = weft_xdm::builder::Builder::new();
    tree.set_sequence_mode(true);
    tree.start_element(weft_xdm::tree::QName::new(None, None, "foo"));
    tree.end_element();
    let items = tree.finish_items(&arena, Some(&doc)).unwrap();
    let parentless = items[0].as_node().expect("an element");
    assert!(parentless.parent().is_none());
    let e = rt::root_node(&rt::Focus::of_node(parentless)).unwrap_err();
    assert_eq!(e.code, "XPDY0050");
}
