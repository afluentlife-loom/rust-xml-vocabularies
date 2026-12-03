//! Parse, then serialize: the kernel's first differential surface. The
//! same documents run through the Lisp engine's serializer from the
//! parent checkout (`tools/`, step 4 will automate the comparison).

use weft_xdm::serialize::{Method, serialize_xml, SerializationParams};
use weft_xdm::Document;

fn roundtrip(xml: &str) -> String {
    let doc = Document::parse(xml).expect("parses");
    serialize_xml(&doc.root(), &SerializationParams { omit_xml_declaration: true, indent: false, method: Method::Xml, ..SerializationParams::default() })
}

#[test]
fn identity_simple() {
    let xml = r#"<doc><a x="1">text &amp; more</a><b/><!--c--><?pi data?></doc>"#;
    assert_eq!(roundtrip(xml), xml);
}

#[test]
fn identity_namespaces() {
    let xml = r#"<r xmlns="urn:d" xmlns:p="urn:p"><p:e p:a="v">t</p:e><f/></r>"#;
    assert_eq!(roundtrip(xml), xml);
}

/// The engine's declaration rule, observed 2026-09-17 by running these
/// same inputs through `serialize-result`: the element's own namespace
/// first, the rest in source order, a redeclaration the scope already
/// binds identically dropped, an undeclaration kept.
#[test]
fn namespace_declaration_order_matches_the_engine() {
    assert_eq!(
        roundtrip(r#"<r xmlns:b="urn:b" xmlns:a="urn:a" xmlns="urn:d" z="1" y="2"/>"#),
        r#"<r xmlns="urn:d" xmlns:b="urn:b" xmlns:a="urn:a" z="1" y="2"/>"#
    );
    assert_eq!(
        roundtrip(r#"<m:r xmlns:xsi="urn:xsi" xmlns:m="urn:m" xsi:x="1"/>"#),
        r#"<m:r xmlns:m="urn:m" xmlns:xsi="urn:xsi" xsi:x="1"/>"#
    );
    assert_eq!(
        roundtrip(r#"<t:r xmlns:t="urn:t" xmlns:p="urn:p" xmlns="urn:d" xmlns:x="urn:x"/>"#),
        r#"<t:r xmlns:t="urn:t" xmlns:p="urn:p" xmlns="urn:d" xmlns:x="urn:x"/>"#
    );
    assert_eq!(
        roundtrip(r#"<r xmlns:p="urn:p"><p:e xmlns:q="urn:q"><q:f/></p:e><g xmlns:p="urn:p"/></r>"#),
        r#"<r xmlns:p="urn:p"><p:e xmlns:q="urn:q"><q:f/></p:e><g/></r>"#
    );
    assert_eq!(
        roundtrip(r#"<r xmlns="urn:d"><e xmlns="">x</e></r>"#),
        r#"<r xmlns="urn:d"><e xmlns="">x</e></r>"#
    );
    assert_eq!(
        roundtrip("<r><a b=\"&#10;&#9;&lt;&amp;&quot;\" c=\"'\">&gt;]]&gt;</a></r>"),
        "<r><a b=\"&#10;&#9;&lt;&amp;&quot;\" c=\"'\">&gt;]]&gt;</a></r>"
    );
}

/// XML 1.0 §3.3.3: a literal line break in an attribute value is a space; a
/// character reference to one survives (and serializes back as `&#10;`).
#[test]
fn attribute_values_normalize_whitespace() {
    assert_eq!(roundtrip("<a x=\"p\n\tq &#10;r\"/>"), r#"<a x="p  q &#10;r"/>"#);
}

#[test]
fn crlf_normalizes_to_lf() {
    assert_eq!(roundtrip("<a>\r\n  <b/>\r</a>"), "<a>\n  <b/>\n</a>");
}

#[test]
fn attribute_escaping() {
    let xml = r#"<a q="&quot;&lt;&amp;"/>"#;
    assert_eq!(roundtrip(xml), xml);
}

#[test]
fn declaration_by_default() {
    let doc = Document::parse("<a/>").unwrap();
    let s = serialize_xml(&doc.root(), &SerializationParams::default());
    assert_eq!(s, r#"<?xml version="1.0" encoding="UTF-8"?><a/>"#);
}
