//! `xsl:sequence` and `xsl:copy-of` (XSLT 3.0 §5.7.1, §5.7.2, §11.9.1).
//! Every expectation is the ENGINE's answer and SaxonJ-HE 13.0's,
//! byte-identical, over `<r xmlns:z="urn:z"><a k="1">t</a><a k="2">u</a></r>`,
//! measured 2026-09-19:
//!
//! | into content                                         | engine = Saxon HE 13.0 |
//! |------------------------------------------------------|------------------------|
//! | `<c1>` sequence `1`, sequence `2`                    | `1 2`                  |
//! | `<c2>` sequence `1`, text `x`, sequence `2`          | `1x2`                  |
//! | `<c3>` copy-of `1, 2`, sequence `3`                  | `1 2 3`                |
//! | `<c4>` sequence `/r/a[1]`                            | `<a xmlns:z="urn:z" k="1">t</a>` |
//!
//! and in a variable `as="item()*"` over `sequence /r/a; sequence 1, 'x'; <n/>`:
//! nine items with the template's, `$v[1] is /r/a[1]` true, `name($v[1]/..)`
//! `r` — the source's nodes by identity, the atomics as atomics.

use weft_xdm::arena::TreeArena;
use weft_xdm::builder::Builder;
use weft_xdm::rt::{self, Item};
use weft_xdm::serialize::{Method, serialize_xml, SerializationParams};
use weft_xdm::tree::QName;
use weft_xdm::value::AtomicValue;
use weft_xdm::{Document, NodeKind, NodeRef};

const SOURCE: &str = "<r xmlns:z=\"urn:z\"><a k=\"1\">t</a><a k=\"2\">u</a></r>";

fn int(i: i64) -> Item<'static> {
    Item::Atomic(AtomicValue::Integer(i.into()))
}

fn a_elements(doc: &Document) -> Vec<NodeRef<'_>> {
    let r = doc.root_ref().children().next().expect("the document element");
    r.children().filter(|n| n.kind() == NodeKind::Element).collect()
}

fn element(name: &str, fill: impl FnOnce(&mut Builder)) -> String {
    let mut out = Builder::new();
    out.start_element(QName::new(None, None, name));
    fill(&mut out);
    out.end_element();
    serialize_xml(&out.finish().root(), &SerializationParams { omit_xml_declaration: true, indent: false, method: Method::Xml, ..SerializationParams::default() })
}

#[test]
fn adjacent_atomics_in_content_join_with_one_space_across_instructions() {
    assert_eq!(
        element("c1", |o| {
            rt::sequence(o, &[int(1)]);
            rt::sequence(o, &[int(2)]);
        }),
        "<c1>1 2</c1>"
    );
    assert_eq!(
        element("c2", |o| {
            rt::sequence(o, &[int(1)]);
            o.text("x");
            rt::sequence(o, &[int(2)]);
        }),
        "<c2>1x2</c2>"
    );
    assert_eq!(
        element("c3", |o| {
            rt::copy_of(o, &[int(1), int(2)]);
            rt::sequence(o, &[int(3)]);
        }),
        "<c3>1 2 3</c3>"
    );
}

#[test]
fn a_node_in_content_is_copied_with_every_namespace_in_scope() {
    let doc = Document::parse(SOURCE).unwrap();
    let a1 = a_elements(&doc)[0];
    let expected = "<c4><a xmlns:z=\"urn:z\" k=\"1\">t</a></c4>";
    assert_eq!(element("c4", |o| rt::sequence(o, &[Item::Node(a1)])), expected);
    assert_eq!(element("c4", |o| rt::copy_of(o, &[Item::Node(a1)])), expected);
}

#[test]
fn a_sequence_keeps_existing_nodes_by_identity_and_atomics_as_atomics() {
    let doc = Document::parse(SOURCE).unwrap();
    let arena = TreeArena::new();
    let aa = a_elements(&doc);
    let mut tree = Builder::new();
    tree.set_sequence_mode(true);
    rt::sequence(&mut tree, &aa.iter().map(|n| Item::Node(*n)).collect::<Vec<_>>());
    rt::sequence(&mut tree, &[int(1), Item::Atomic(AtomicValue::String("x".into(), weft_xdm::value::StrType::Str))]);
    tree.start_element(QName::new(None, None, "n"));
    tree.end_element();
    let items = tree.finish_items(&arena, Some(&doc)).unwrap();
    assert_eq!(items.len(), 5);
    let first = items[0].as_node().expect("a node");
    assert!(first.is_same(&aa[0]), "$v[1] is /r/a[1]");
    assert_eq!(first.parent().and_then(|p| p.name().map(|n| n.local.to_string())), Some("r".to_string()));
    assert!(matches!(items[2], Item::Atomic(AtomicValue::Integer(weft_xdm::value::Int::Small(1)))), "an atomic stays atomic");
    assert!(matches!(&items[3], Item::Atomic(AtomicValue::String(s, _)) if s.as_ref() == "x"));
    assert_eq!(items[4].as_node().and_then(|n| n.name().map(|q| q.local.to_string())), Some("n".to_string()));
}

#[test]
fn copy_of_in_a_sequence_makes_new_nodes() {
    let doc = Document::parse(SOURCE).unwrap();
    let arena = TreeArena::new();
    let a1 = a_elements(&doc)[0];
    let mut tree = Builder::new();
    tree.set_sequence_mode(true);
    rt::copy_of(&mut tree, &[Item::Node(a1), int(7)]);
    let items = tree.finish_items(&arena, Some(&doc)).unwrap();
    assert_eq!(items.len(), 2);
    assert!(!items[0].as_node().unwrap().is_same(&a1), "a copy is a new node");
    assert!(matches!(items[1], Item::Atomic(AtomicValue::Integer(weft_xdm::value::Int::Small(7)))));
}

#[test]
fn an_existing_node_from_a_document_the_transform_does_not_hold_is_refused() {
    let doc = Document::parse(SOURCE).unwrap();
    let elsewhere = Document::parse("<q/>").unwrap();
    let arena = TreeArena::new();
    let mut tree = Builder::new();
    tree.set_sequence_mode(true);
    rt::sequence(&mut tree, &[Item::Node(elsewhere.root_ref())]);
    assert!(tree.finish_items(&arena, Some(&doc)).is_err());
}

#[test]
fn a_document_node_copied_into_a_sequence_is_a_new_document_node() {
    // copy-4303: `<xsl:copy-of select="$doc"/>` under as="document-node()*"
    // is one document node per copy, not the document's children.
    let doc = Document::parse(SOURCE).unwrap();
    let arena = TreeArena::new();
    let mut tree = Builder::new();
    tree.set_sequence_mode(true);
    rt::copy_of(&mut tree, &[Item::Node(doc.root_ref()), Item::Node(doc.root_ref())]);
    let items = tree.finish_items(&arena, Some(&doc)).unwrap();
    assert_eq!(items.len(), 2);
    for item in &items {
        let d = item.as_node().expect("a node");
        assert_eq!(d.kind(), NodeKind::Document);
        assert!(!d.is_same(&doc.root_ref()), "a copy is a new document");
        assert_eq!(d.children().count(), 1, "holding the copied element");
    }
    // In content it is the children, as before.
    assert_eq!(
        element("c", |o| rt::copy_of(o, &[Item::Node(doc.root_ref())])),
        "<c><r xmlns:z=\"urn:z\"><a k=\"1\">t</a><a k=\"2\">u</a></r></c>"
    );
}

#[test]
fn a_node_made_at_a_sequences_top_level_is_parentless() {
    // error-1270b/c: `<xsl:variable as="element()"><e/>` binds an element
    // with no document node above it; key() over it is XTDE1270.
    let doc = Document::parse(SOURCE).unwrap();
    let arena = TreeArena::new();
    let mut tree = Builder::new();
    tree.set_sequence_mode(true);
    tree.start_element(QName::new(None, None, "e"));
    tree.start_element(QName::new(None, None, "f"));
    tree.end_element();
    tree.end_element();
    let items = tree.finish_items(&arena, Some(&doc)).unwrap();
    let e = items[0].as_node().unwrap();
    assert!(e.parent().is_none(), "$e/.. is empty");
    let f = e.children().next().expect("f");
    assert!(f.parent().map(|p| p.is_same(&e)).unwrap_or(false), "its content still has it as parent");
}
