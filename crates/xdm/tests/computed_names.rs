//! A computed xsl:element / xsl:attribute name resolves its prefix against
//! the bindings the printer passes — the INSTRUCTION's in-scope namespaces
//! (XSLT 3.0 §11.2 / §11.3; Rust step 42, probe p44).

use weft_xdm::rt;

const INNER: &[(&str, &str)] = &[("my", "urn:inner")];

#[test]
fn element_names_resolve_against_the_given_bindings() {
    let q = rt::element_name("my:x", None, INNER, None).unwrap();
    assert_eq!(q.namespace.as_deref(), Some("urn:inner"));
    // unbound here: XTDE0830, whatever another part of the stylesheet binds
    assert_eq!(rt::element_name("only:y", None, INNER, None).unwrap_err().code, "XTDE0830");
    // xml is bound without a declaration (p44 c08)
    let x = rt::element_name("xml:x", None, &[], None).unwrap();
    assert_eq!(x.namespace.as_deref(), Some("http://www.w3.org/XML/1998/namespace"));
    // an explicit namespace wins; an unprefixed name takes the default
    assert_eq!(rt::element_name("my:x", Some("urn:ns"), INNER, None).unwrap().namespace.as_deref(), Some("urn:ns"));
    assert_eq!(rt::element_name("x", None, INNER, Some("urn:d")).unwrap().namespace.as_deref(), Some("urn:d"));
    // a prefix with no namespace is dropped (namespace-0802)
    let e = rt::element_name("my:e", Some(""), INNER, None).unwrap();
    assert_eq!((e.namespace.as_deref(), e.prefix.as_deref()), (None, None));
}

#[test]
fn attribute_names_resolve_against_the_given_bindings() {
    let q = rt::attribute_name("my:x", INNER).unwrap();
    assert_eq!(q.namespace.as_deref(), Some("urn:inner"));
    assert_eq!(rt::attribute_name("only:y", INNER).unwrap_err().code, "XTDE0860");
    let x = rt::attribute_name("xml:lang", &[]).unwrap();
    assert_eq!(x.namespace.as_deref(), Some("http://www.w3.org/XML/1998/namespace"));
}
