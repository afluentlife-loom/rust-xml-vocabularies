//! cl plan-0603 (decision 1019, cl plan-0573's R2): an element's own name
//! binds its prefix over an inherited binding of that prefix (XDM 3.1 §6.2,
//! the rule xpath-ir's pul.rs element_scope applies) — on the namespace
//! axis (Document's NsTable) and in NodeRef::in_scope_namespaces alike. A
//! built tree, as a constructor or a copy builds one, writes no declaration
//! for a binding its element's name decides (cl plan-0536), so until this
//! plan an inherited default stood over the name's.

use weft_xdm::builder::Builder;
use weft_xdm::tree::{NodeRef, QName};

/// The namespace axis of E: (prefix, uri) for each namespace node.
fn axis(e: NodeRef<'_>) -> Vec<(String, String)> {
    e.namespaces().iter().map(|n| (n.name().map(|q| q.local.to_string()).unwrap_or_default(), n.value().unwrap_or("").to_string())).collect()
}

fn scope(e: NodeRef<'_>) -> Vec<(String, String)> {
    e.in_scope_namespaces().into_iter().map(|(p, u)| (p.to_string(), u.to_string())).collect()
}

fn bound<'a>(v: &'a [(String, String)], prefix: &str) -> Option<&'a str> {
    v.iter().find(|(p, _)| p == prefix).map(|(_, u)| u.as_str())
}

/// <x xmlns="a"> holding {b}y unprefixed, and {c}p:z under xmlns:p="d",
/// neither child declaring its own name's binding.
fn tree() -> std::rc::Rc<weft_xdm::tree::Document> {
    let mut b = Builder::new();
    b.start_element(QName::new(Some("a"), None, "x")).namespace("", "a").namespace("p", "d");
    b.start_element(QName::new(Some("b"), None, "y")).end_element();
    b.start_element(QName::new(Some("c"), Some("p"), "z")).end_element();
    b.start_element(QName::new(None, None, "w")).end_element();
    b.end_element();
    b.finish()
}

#[test]
fn an_elements_name_binds_its_prefix_on_the_axis() {
    let doc = tree();
    let x = doc.root_ref().children().next().unwrap();
    let kids: Vec<_> = x.children().collect();
    let (y, z, w) = (axis(kids[0]), axis(kids[1]), axis(kids[2]));
    assert_eq!(bound(&y, ""), Some("b"), "{y:?}");
    assert_eq!(bound(&z, "p"), Some("c"), "{z:?}");
    // an unprefixed name in no namespace: no default namespace in scope
    assert_eq!(bound(&w, ""), None, "{w:?}");
    // the parent's own unchanged, xml first
    assert_eq!(axis(x)[0].0, "xml");
    assert_eq!(bound(&axis(x), ""), Some("a"));
}

#[test]
fn an_elements_name_binds_its_prefix_in_scope() {
    let doc = tree();
    let x = doc.root_ref().children().next().unwrap();
    let kids: Vec<_> = x.children().collect();
    let (y, z, w) = (scope(kids[0]), scope(kids[1]), scope(kids[2]));
    assert_eq!(bound(&y, ""), Some("b"), "{y:?}");
    assert_eq!(bound(&z, "p"), Some("c"), "{z:?}");
    assert!(bound(&w, "").map_or(true, str::is_empty), "{w:?}");
    assert_eq!(bound(&scope(x), ""), Some("a"));
}

#[test]
fn an_ancestors_name_binds_its_prefix_below_it() {
    // <x xmlns="a"> holding {b}y holding {c}p:z, no declaration below x's
    let mut b = Builder::new();
    b.start_element(QName::new(Some("a"), None, "x")).namespace("", "a");
    b.start_element(QName::new(Some("b"), None, "y"));
    b.start_element(QName::new(Some("c"), Some("p"), "z")).end_element();
    b.end_element();
    b.end_element();
    let doc = b.finish();
    let z = doc.root_ref().children().next().unwrap().children().next().unwrap().children().next().unwrap();
    assert_eq!(bound(&axis(z), ""), Some("b"), "{:?}", axis(z));
    assert_eq!(bound(&axis(z), "p"), Some("c"));
    assert_eq!(bound(&scope(z), ""), Some("b"), "{:?}", scope(z));
}
