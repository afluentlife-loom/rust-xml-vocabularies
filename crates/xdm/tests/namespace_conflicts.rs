//! The kernel's namespace conflicts (plan-0055 S1; cl plan-0050 R2): each
//! W3C XSLT 3.0 case's shape rebuilt through Builder and rt alone — the calls
//! the generated xslt30 crate makes for it — and judged against the engine's
//! answer for that case (the XSLT run's answer directory, engine 80a8ffa3).
//!
//! D1: a namespace node whose prefix only the element's OWN NAME carries,
//! for another namespace, is no XTDE0430 (XSLT 3.0 §5.7.1 is about two
//! namespace NODES) but namespace fixup's (§5.7.3: "Namespace fixup may, if
//! necessary to resolve conflicts, change the namespace prefix contained in
//! the QName value that holds the name of an element"): the element is
//! renamed PREFIX_1. D2: the reserved xmlns namespace computed for
//! xsl:element is XTDE0835 (§11.2), for xsl:attribute XTDE0865 (§11.3).

use weft_xdm::arena::TreeArena;
use weft_xdm::builder::Builder;
use weft_xdm::rt::{self, Item};
use weft_xdm::serialize::{serialize_xml, SerializationParams};
use weft_xdm::tree::QName;

const XMLNS: &str = "http://www.w3.org/2000/xmlns/";
const XSL: &str = "http://www.w3.org/1999/XSL/Transform";

fn serialized(b: Builder) -> String {
    serialize_xml(&b.finish().root(), &SerializationParams::DEFAULT)
}

/// namespace-alias-1903: `<xsl:element name="ns:e" xmlns:ns="http://nsone.uri/">
/// <xsl:namespace name="ns">http://nstwo.uri/</xsl:namespace>` — the engine
/// answers the element renamed, the namespace node standing.
#[test]
fn namespace_alias_1903_renames_the_element() {
    const BINDINGS: &[(&str, &str)] = &[("ns", "http://nsone.uri/"), ("x", "http://temp/"), ("xsl", XSL)];
    let mut out = Builder::new();
    out.start_element(rt::element_name("ns:e", None, BINDINGS, Some(XSL)).unwrap());
    rt::xsl_namespace(&mut out, "ns", "http://nstwo.uri/").expect("§5.7.3 fixup, not XTDE0430");
    out.end_element();
    out.check().unwrap();
    assert_eq!(
        serialized(out),
        r#"<?xml version="1.0" encoding="UTF-8"?><ns_1:e xmlns:ns_1="http://nsone.uri/" xmlns:ns="http://nstwo.uri/"/>"#
    );
}

/// namespace-2614: the same conflict on a literal result element whose
/// prefix is excluded (`<p:item xmlns:p="http://p.uri/"
/// xsl:exclude-result-prefixes="p"><xsl:namespace name="p">http://q.uri/`).
#[test]
fn namespace_2614_renames_a_literal_result_element() {
    let mut out = Builder::new();
    out.start_element(QName::new(Some("http://p.uri/"), Some("p"), "item"));
    rt::xsl_namespace(&mut out, "p", "http://q.uri/").expect("§5.7.3 fixup, not XTDE0430");
    out.end_element();
    out.check().unwrap();
    assert_eq!(
        serialized(out),
        r#"<?xml version="1.0" encoding="UTF-8"?><p_1:item xmlns:p_1="http://p.uri/" xmlns:p="http://q.uri/"/>"#
    );
}

/// namespace-2615: the element built in `<xsl:variable name="e"
/// as="element()">`, then `<ok><xsl:value-of select="not(starts-with(name($e),
/// 'p:'))"/></ok>` — the engine answers `<ok>true</ok>`.
#[test]
fn namespace_2615_the_renamed_element_in_a_variable() {
    const BINDINGS: &[(&str, &str)] = &[("p", "http://p.uri/"), ("xsl", XSL)];
    let arena = TreeArena::new();
    let mut tree = Builder::new();
    tree.set_sequence_mode(true);
    tree.start_element(rt::element_name("p:item", None, BINDINGS, None).unwrap());
    rt::xsl_namespace(&mut tree, "p", "http://q.uri/").expect("§5.7.3 fixup, not XTDE0430");
    tree.end_element();
    let e = tree.finish_items(&arena, None).unwrap();
    let Item::Node(n) = &e[0] else { panic!("an element") };
    let name = n.name().unwrap();
    assert_eq!((name.prefix.as_deref(), name.namespace.as_deref(), &*name.local), (Some("p_1"), Some("http://p.uri/"), "item"));
    assert!(n.namespace_declarations().iter().any(|(p, u)| &**p == "p" && &**u == "http://q.uri/"));
    let mut out = Builder::new();
    out.start_element(QName::new(None, None, "ok"));
    let ok = rt::fn_not(&rt::fn_starts_with(&rt::fn_name(&e).unwrap(), &rt::string("p:"), false).unwrap()).unwrap();
    rt::value_of(&mut out, &ok, " ").unwrap();
    out.end_element();
    assert_eq!(serialized(out), r#"<?xml version="1.0" encoding="UTF-8"?><ok>true</ok>"#);
}

/// namespace-2621: `<xsl:element name="{$prefix}:foo"
/// namespace="{'http://www.w3.org'}/{1999+1}/{'xmlns'}/">` — XTDE0835, before
/// the name is looked at (the engine's order).
#[test]
fn namespace_2621_xsl_element_in_the_xmlns_namespace() {
    const BINDINGS: &[(&str, &str)] = &[("xsl", XSL)];
    assert_eq!(rt::element_name("a:foo", Some(XMLNS), BINDINGS, None).unwrap_err().code, "XTDE0835");
    assert_eq!(rt::element_name("not a name", Some(XMLNS), BINDINGS, None).unwrap_err().code, "XTDE0835");
    // the same name in any other namespace is built
    assert_eq!(rt::element_name("a:foo", Some("http://www.w3.org/2000/xmlns"), BINDINGS, None).unwrap().local.as_ref(), "foo");
}

/// namespace-2623: xsl:attribute with the same namespace — XTDE0865.
#[test]
fn namespace_2623_xsl_attribute_in_the_xmlns_namespace() {
    assert_eq!(rt::attribute_name_ns("a:foo", XMLNS).unwrap_err().code, "XTDE0865");
    assert_eq!(rt::attribute_name_ns("foo", XMLNS).unwrap_err().code, "XTDE0865");
    assert!(rt::attribute_name_ns("a:foo", "urn:a").is_ok());
}

/// What stays XTDE0430: two namespace NODES for one prefix (namespace-2618's
/// shape, ERR-SAME at the ratchet) — the rename is for the name's binding
/// only.
#[test]
fn two_namespace_nodes_for_one_prefix_are_still_xtde0430() {
    let mut out = Builder::new();
    out.start_element(QName::new(None, None, "e"));
    rt::xsl_namespace(&mut out, "p", "urn:1").unwrap();
    assert_eq!(rt::xsl_namespace(&mut out, "p", "urn:2").unwrap_err().code, "XTDE0430");
    // and on an element named with the prefix: the node conflicts with the
    // NODE, not the name
    let mut out = Builder::new();
    out.start_element(QName::new(Some("urn:1"), Some("p"), "e"));
    rt::xsl_namespace(&mut out, "p", "urn:1").unwrap();
    assert_eq!(rt::xsl_namespace(&mut out, "p", "urn:2").unwrap_err().code, "XTDE0430");
}

/// The rename takes the first PREFIX_n the element's declarations leave
/// free or bind to its own URI; the same URI renames nothing.
#[test]
fn the_renamed_prefix_skips_one_bound_elsewhere() {
    let mut out = Builder::new();
    out.start_element(QName::new(Some("urn:own"), Some("p"), "e"));
    rt::xsl_namespace(&mut out, "p_1", "urn:other").unwrap();
    rt::xsl_namespace(&mut out, "p", "urn:new").unwrap();
    out.end_element();
    assert_eq!(
        serialized(out),
        r#"<?xml version="1.0" encoding="UTF-8"?><p_2:e xmlns:p_2="urn:own" xmlns:p_1="urn:other" xmlns:p="urn:new"/>"#
    );
    let mut out = Builder::new();
    out.start_element(QName::new(Some("urn:own"), Some("p"), "e"));
    rt::xsl_namespace(&mut out, "p", "urn:own").unwrap();
    out.end_element();
    assert_eq!(serialized(out), r#"<?xml version="1.0" encoding="UTF-8"?><p:e xmlns:p="urn:own"/>"#);
}
