//! The XHTML output method (Serialization 3.1 §6): the same rules the
//! engine's piece serializer and octet sink apply, measured against it
//! and against SaxonJ-HE 13.0 on 2026-09-22.
//!
//! Recognition is a NAMESPACE, not a spelling. The printer refuses the
//! `html-version` output parameter, so the only clause that can hold
//! here is the first: an element is an HTML element if it is in the
//! XHTML namespace. A no-namespace `br` is therefore an ordinary XML
//! element and closes `<br></br>`.
//!
//! And "expected to be empty" reads the EMPTY-content-model table, not
//! HTML5's void list: `basefont` is EMPTY but not void, `wbr` is void
//! but not EMPTY.

use weft_xdm::builder::Builder;
use weft_xdm::serialize::{serialize_xml, Method, SerializationParams};
use weft_xdm::tree::QName;

const XHTML: &str = "http://www.w3.org/1999/xhtml";

fn xh(name: &str) -> QName {
    QName::new(Some(XHTML), None, name)
}

fn plain(name: &str) -> QName {
    QName::new(None, None, name)
}

fn out(indent: bool, fill: impl FnOnce(&mut Builder)) -> String {
    let mut b = Builder::new();
    fill(&mut b);
    serialize_xml(
        &b.finish().root(),
        &SerializationParams { omit_xml_declaration: true, indent, method: Method::Xhtml, ..SerializationParams::default() },
    )
}

fn empty_children(root: QName, names: &[QName]) -> String {
    out(false, |o| {
        o.start_element(root);
        for n in names {
            o.start_element(n.clone());
            o.end_element();
        }
        o.end_element();
    })
}

#[test]
fn a_no_namespace_element_is_not_recognized() {
    assert_eq!(
        empty_children(plain("out"), &[plain("br"), plain("input")]),
        "<out><br></br><input></input></out>",
        "html-version absent: only the XHTML namespace is recognized"
    );
}

#[test]
fn the_xhtml_namespace_is_recognized_and_minimizes_with_a_space() {
    assert_eq!(
        empty_children(xh("out"), &[xh("br"), xh("input")]),
        format!("<out xmlns=\"{XHTML}\"><br /><input /></out>"),
        "the space before `/>' is the REC's HTML compatibility rule"
    );
}

#[test]
fn the_table_is_the_empty_content_model_not_the_void_list() {
    assert_eq!(
        empty_children(xh("out"), &[xh("basefont"), xh("isindex"), xh("frame")]),
        format!("<out xmlns=\"{XHTML}\"><basefont /><isindex /><frame /></out>"),
        "EMPTY in XHTML 1.0, absent from HTML5's void list"
    );
    assert_eq!(
        empty_children(xh("out"), &[xh("wbr"), xh("source"), xh("track")]),
        format!("<out xmlns=\"{XHTML}\"><wbr></wbr><source></source><track></track></out>"),
        "void in HTML5, not EMPTY in XHTML 1.0"
    );
}

#[test]
fn a_recognized_element_that_is_not_empty_expands() {
    assert_eq!(
        empty_children(xh("out"), &[xh("span"), xh("script"), xh("div")]),
        format!("<out xmlns=\"{XHTML}\"><span></span><script></script><div></div></out>"),
        "`<div/>' reads as an unclosed start tag to an HTML parser"
    );
}

#[test]
fn a_recognized_head_gets_the_content_type_meta_and_the_author_s_is_discarded() {
    let s = out(false, |o| {
        o.start_element(xh("html"));
        o.start_element(xh("head"));
        o.start_element(xh("meta"));
        o.attribute(plain("http-equiv"), " content-type ");
        o.attribute(plain("content"), "text/html; charset=iso-8859-1");
        o.end_element();
        o.start_element(xh("meta"));
        o.attribute(plain("http-equiv"), "refresh");
        o.attribute(plain("content"), "5");
        o.end_element();
        o.start_element(xh("title"));
        o.text("t");
        o.end_element();
        o.end_element();
        o.end_element();
    });
    assert_eq!(
        s,
        format!(
            "<html xmlns=\"{XHTML}\"><head>\
             <meta http-equiv=\"Content-Type\" content=\"text/html; charset=UTF-8\" />\
             <meta http-equiv=\"refresh\" content=\"5\" />\
             <title>t</title></head></html>"
        ),
        "the comparison is trimmed and without regard to case"
    );
}

#[test]
fn a_no_namespace_head_is_not_recognized_so_nothing_is_injected() {
    let s = out(false, |o| {
        o.start_element(plain("html"));
        o.start_element(plain("head"));
        o.start_element(plain("title"));
        o.text("t");
        o.end_element();
        o.end_element();
        o.end_element();
    });
    assert_eq!(s, "<html><head><title>t</title></head></html>");
}

#[test]
fn no_whitespace_is_added_beside_an_inline_element_or_inside_a_formatted_one() {
    // §6.1.4: `<p><a>t</a></p>' stays on one line; the block children of
    // body still indent, and nothing inside `pre' is touched.
    let s = out(true, |o| {
        o.start_element(xh("body"));
        o.start_element(xh("p"));
        o.start_element(xh("a"));
        o.text("t");
        o.end_element();
        o.end_element();
        o.start_element(xh("hr"));
        o.end_element();
        o.start_element(xh("pre"));
        o.start_element(xh("div"));
        o.start_element(xh("div"));
        o.text("x");
        o.end_element();
        o.end_element();
        o.end_element();
        o.end_element();
    });
    assert_eq!(
        s,
        format!(
            "<body xmlns=\"{XHTML}\">\n  <p><a>t</a></p>\n  <hr />\n  <pre><div><div>x</div></div></pre>\n</body>"
        )
    );
}

#[test]
fn a_uri_attribute_s_non_ascii_is_percent_encoded_and_its_ascii_is_not() {
    let s = out(false, |o| {
        o.start_element(xh("a"));
        o.attribute(plain("href"), "grün.html?a b&c");
        o.attribute(plain("title"), "grün");
        o.end_element();
    });
    assert_eq!(
        s,
        format!("<a xmlns=\"{XHTML}\" href=\"gr%C3%BCn.html?a b&amp;c\" title=\"grün\"></a>"),
        "§6.1.13 is confined to non-ASCII, and only in URI attributes"
    );
}

#[test]
fn escape_uri_attributes_no_leaves_the_value_alone() {
    let mut b = Builder::new();
    b.start_element(xh("a"));
    b.attribute(plain("href"), "grün.html");
    b.end_element();
    assert_eq!(
        serialize_xml(
            &b.finish().root(),
            &SerializationParams {
                omit_xml_declaration: true,
                indent: false,
                method: Method::Xhtml,
                escape_uri_attributes: false,
                ..SerializationParams::default()
            },
        ),
        format!("<a xmlns=\"{XHTML}\" href=\"grün.html\"></a>"),
        "output-0103: escape-uri-attributes=no"
    );
}
