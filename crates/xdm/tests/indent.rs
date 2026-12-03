//! `indent="yes"` (Serialization 3.1 §5.1.4): whitespace between the
//! children of an element that has NO text child — adding it around text
//! would change the data. Two spaces per level and a newline after the XML
//! declaration are the ENGINE's choices, measured 2026-09-20; SaxonJ-HE
//! 13.0 indents the same SHAPE with three spaces, which the spec leaves
//! implementation-defined.

use weft_xdm::builder::Builder;
use weft_xdm::serialize::{Method, serialize_xml, SerializationParams};
use weft_xdm::tree::QName;

fn el(name: &str) -> QName {
    QName::new(None, None, name)
}

fn indented(fill: impl FnOnce(&mut Builder)) -> String {
    let mut out = Builder::new();
    fill(&mut out);
    serialize_xml(&out.finish().root(), &SerializationParams { omit_xml_declaration: false, indent: true, method: Method::Xml, ..SerializationParams::default() })
}

#[test]
fn element_only_content_is_indented_two_spaces_per_level() {
    let s = indented(|o| {
        o.start_element(el("out"));
        o.start_element(el("a"));
        o.start_element(el("b"));
        o.end_element();
        o.end_element();
        o.end_element();
    });
    assert_eq!(s, "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<out>\n  <a>\n    <b/>\n  </a>\n</out>");
}

#[test]
fn mixed_content_is_left_alone_but_its_element_children_decide_for_themselves() {
    let s = indented(|o| {
        o.start_element(el("out"));
        o.text("text");
        o.start_element(el("a"));
        o.end_element();
        o.text("more");
        o.end_element();
    });
    assert_eq!(s, "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<out>text<a/>more</out>");
    // An element with a text child keeps its line; its sibling with only
    // element children is indented inside.
    let s = indented(|o| {
        o.start_element(el("out"));
        o.start_element(el("a"));
        o.text("leaf");
        o.end_element();
        o.start_element(el("b"));
        o.start_element(el("c"));
        o.end_element();
        o.end_element();
        o.end_element();
    });
    assert_eq!(s, "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<out>\n  <a>leaf</a>\n  <b>\n    <c/>\n  </b>\n</out>");
}

#[test]
fn an_empty_element_and_the_unindented_form() {
    assert_eq!(
        indented(|o| { o.start_element(el("out")); o.end_element(); }),
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<out/>"
    );
    let mut out = Builder::new();
    out.start_element(el("out"));
    out.start_element(el("a"));
    out.end_element();
    out.end_element();
    assert_eq!(
        serialize_xml(&out.finish().root(), &SerializationParams::default()),
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?><out><a/></out>",
        "no indent: the declaration runs into the element"
    );
}
