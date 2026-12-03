//! DTD attribute defaults (XML 1.0 §3.3.2): an attribute declared with a
//! default — `#FIXED "v"` or a plain literal — is present on every element
//! of that type that does not carry one, and the XDM tree shows it like
//! any other attribute. XSLT30TS attribute-0501 copies a #FIXED attribute
//! and expects it in the result; the engine and SaxonJ-HE 13.0 agree
//! (2026-09-22). #REQUIRED and #IMPLIED supply nothing.

use weft_xdm::{Document, NodeKind};

fn attrs(xml: &str) -> Vec<(String, String)> {
    let doc = Document::parse(xml).unwrap();
    let root = doc.root_ref().children().find(|n| n.kind() == NodeKind::Element).expect("an element");
    root.attributes()
        .map(|a| (a.name().unwrap().lexical(), a.value().unwrap_or("").to_string()))
        .collect()
}

#[test]
fn a_fixed_default_is_present_and_an_implied_one_is_not() {
    let xml = "<?xml version=\"1.0\"?>\n<!DOCTYPE page [\n<!ELEMENT page (#PCDATA)>\n<!ATTLIST page attfixed CDATA #FIXED \"default\">\n<!ATTLIST page attimplied CDATA #IMPLIED>\n]>\n<page>source</page>";
    assert_eq!(attrs(xml), vec![("attfixed".to_string(), "default".to_string())]);
}

#[test]
fn an_attribute_the_element_carries_wins_and_a_plain_default_applies() {
    let xml = "<!DOCTYPE e [<!ATTLIST e a CDATA \"dflt\" b CDATA #REQUIRED c (x|y) \"y\">]><e a=\"own\"/>";
    let got = attrs(xml);
    assert!(got.contains(&("a".to_string(), "own".to_string())), "the element's own value: {got:?}");
    assert!(got.contains(&("c".to_string(), "y".to_string())), "an enumerated type's default: {got:?}");
    assert!(!got.iter().any(|(n, _)| n == "b"), "#REQUIRED supplies nothing: {got:?}");
}

#[test]
fn a_document_with_no_doctype_is_unchanged() {
    assert_eq!(attrs("<e a=\"1\"/>"), vec![("a".to_string(), "1".to_string())]);
}
