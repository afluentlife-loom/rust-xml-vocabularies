//! The HTML output method (Serialization 3.1 §7) and the serialization
//! parameters step 32 opened: standalone, include-content-type,
//! media-type.
//!
//! Every expectation is the ENGINE's own output for the same tree
//! (scratchpad/sp, 2026-09-23), which SaxonJ-HE 13.0 agrees with except
//! where noted: Saxon writes `<!DOCTYPE HTML>` because its requested
//! HTML version defaults to 5.0 and the document element is `html`;
//! this engine's DOCTYPE needs an explicit html-version, which the
//! printer refuses, so the compiled tier writes none either.

use weft_xdm::builder::Builder;
use weft_xdm::serialize::{serialize_xml, Method, SerializationParams};
use weft_xdm::tree::QName;

fn el(name: &str) -> QName {
    QName::new(None, None, name)
}

fn html(fill: impl FnOnce(&mut Builder)) -> String {
    let mut b = Builder::new();
    fill(&mut b);
    serialize_xml(
        &b.finish().root(),
        &SerializationParams { method: Method::Html, ..SerializationParams::default() },
    )
}

#[test]
fn the_html_method_writes_no_xml_declaration() {
    // §7.4.2 — and omit-xml-declaration does not enter into it.
    let s = html(|o| {
        o.start_element(el("p"));
        o.end_element();
    });
    assert_eq!(s, "<p></p>");
}

#[test]
fn a_void_element_closes_with_no_slash_and_the_rest_expand() {
    let s = html(|o| {
        o.start_element(el("body"));
        for n in ["br", "hr", "img", "wbr"] {
            o.start_element(el(n));
            o.end_element();
        }
        o.start_element(el("div"));
        o.end_element();
        o.end_element();
    });
    assert_eq!(s, "<body><br><hr><img><wbr><div></div></body>");
}

#[test]
fn a_boolean_attribute_is_minimized_by_element_and_name() {
    let s = html(|o| {
        o.start_element(el("input"));
        o.attribute(el("checked"), "checked");
        o.attribute(el("value"), "value");
        o.attribute(el("defer"), "defer");
        o.end_element();
    });
    assert_eq!(
        s, "<input checked value=\"value\" defer=\"defer\">",
        "`checked' is an input's; `defer' is a script's; `value' is nobody's"
    );
}

#[test]
fn the_value_must_equal_the_name_and_hidden_is_global() {
    let s = html(|o| {
        o.start_element(el("input"));
        o.attribute(el("checked"), "true");
        o.end_element();
        o.start_element(el("div"));
        o.attribute(el("hidden"), "HIDDEN");
        o.end_element();
    });
    assert_eq!(
        s, "<input checked=\"true\"><div hidden></div>",
        "`checked=\"true\"' keeps its value; `hidden' minimizes anywhere, without regard to case"
    );
}

#[test]
fn script_and_style_content_is_not_escaped() {
    // §7.3: a browser reads `if (a &lt; b)` literally.
    let s = html(|o| {
        o.start_element(el("head"));
        o.start_element(el("script"));
        o.text("if (a < b) c;");
        o.end_element();
        o.start_element(el("style"));
        o.text("a > b { }");
        o.end_element();
        o.start_element(el("title"));
        o.text("a < b");
        o.end_element();
        o.end_element();
    });
    assert!(s.contains("<script>if (a < b) c;</script>"), "{s}");
    assert!(s.contains("<style>a > b { }</style>"), "{s}");
    assert!(s.contains("<title>a &lt; b</title>"), "title is not raw text: {s}");
}

#[test]
fn the_injected_meta_closes_the_methods_own_way_and_carries_the_media_type() {
    let head = |params: SerializationParams| {
        let mut b = Builder::new();
        b.start_element(QName::new(
            if params.method == Method::Html { None } else { Some("http://www.w3.org/1999/xhtml") },
            None,
            "head",
        ));
        b.start_element(QName::new(
            if params.method == Method::Html { None } else { Some("http://www.w3.org/1999/xhtml") },
            None,
            "title",
        ));
        b.text("t");
        b.end_element();
        b.end_element();
        serialize_xml(&b.finish().root(), &params)
    };
    assert_eq!(
        head(SerializationParams { method: Method::Html, ..SerializationParams::default() }),
        "<head><meta http-equiv=\"Content-Type\" content=\"text/html; charset=UTF-8\"><title>t</title></head>",
        "html: no slash"
    );
    assert_eq!(
        head(SerializationParams {
            method: Method::Html,
            media_type: Some("application/xhtml+xml"),
            ..SerializationParams::default()
        }),
        "<head><meta http-equiv=\"Content-Type\" content=\"application/xhtml+xml; charset=UTF-8\"><title>t</title></head>"
    );
    assert_eq!(
        head(SerializationParams {
            method: Method::Html,
            include_content_type: false,
            ..SerializationParams::default()
        }),
        "<head><title>t</title></head>",
        "include-content-type=no injects nothing"
    );
    assert_eq!(
        head(SerializationParams {
            method: Method::Xhtml,
            omit_xml_declaration: true,
            ..SerializationParams::default()
        }),
        "<head xmlns=\"http://www.w3.org/1999/xhtml\"><meta http-equiv=\"Content-Type\" content=\"text/html; charset=UTF-8\" /><title>t</title></head>",
        "xhtml: with the space and the slash"
    );
}

#[test]
fn standalone_is_written_in_the_declaration_when_the_parameter_names_one() {
    let decl = |standalone| {
        let mut b = Builder::new();
        b.start_element(el("out"));
        b.end_element();
        serialize_xml(
            &b.finish().root(),
            &SerializationParams { standalone, ..SerializationParams::default() },
        )
    };
    assert_eq!(decl(Some(true)), "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?><out/>");
    assert_eq!(decl(Some(false)), "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"no\"?><out/>");
    assert_eq!(decl(None), "<?xml version=\"1.0\" encoding=\"UTF-8\"?><out/>");
}
