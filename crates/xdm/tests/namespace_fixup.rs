//! Namespace fixup (XSLT 3.0 §5.7.3) when an attribute's prefix is bound, on
//! the same element, to a DIFFERENT namespace: when the element closes the
//! attribute takes the first free PREFIX_n and that binding becomes one of
//! the element's namespace declarations — the engine's
//! %PB-FIXUP-ATTRIBUTE-NAMESPACES, rule for rule (Rust step 43, probe p45).

use weft_xdm::builder::Builder;
use weft_xdm::tree::QName;

fn element_of(b: Builder) -> (Vec<(String, String, String)>, Vec<(String, String)>) {
    let doc = b.finish();
    let e = doc.root_ref().children().next().expect("an element");
    let attrs = e
        .attributes()
        .map(|a| {
            let n = a.name().unwrap();
            (
                n.prefix.as_deref().unwrap_or("").to_string(),
                n.local.to_string(),
                n.namespace.as_deref().unwrap_or("").to_string(),
            )
        })
        .collect();
    let decls = e.namespace_declarations().iter().map(|(p, u)| (p.to_string(), u.to_string())).collect();
    (attrs, decls)
}

#[test]
fn a_prefix_the_element_binds_elsewhere_is_renamed() {
    let mut b = Builder::new();
    b.start_element(QName::new(Some("urn:my"), Some("my"), "x"))
        .attribute(QName::new(Some("urn:deeper"), Some("my"), "y"), "v")
        .end_element();
    let (attrs, decls) = element_of(b);
    assert_eq!(attrs, vec![("my_1".into(), "y".into(), "urn:deeper".into())]);
    assert_eq!(decls, vec![("my_1".into(), "urn:deeper".into())]);
}

#[test]
fn a_later_namespace_declaration_wins_over_an_attribute() {
    // p45 n02: the attribute arrives first, the namespace node after it.
    let mut b = Builder::new();
    b.start_element(QName::new(None, None, "e"))
        .attribute(QName::new(Some("urn:1"), Some("p"), "a"), "v")
        .namespace("p", "urn:2")
        .end_element();
    let (attrs, decls) = element_of(b);
    assert_eq!(attrs, vec![("p_1".into(), "a".into(), "urn:1".into())]);
    assert_eq!(decls, vec![("p".into(), "urn:2".into()), ("p_1".into(), "urn:1".into())]);
}

#[test]
fn two_attributes_one_prefix_two_namespaces() {
    let mut b = Builder::new();
    b.start_element(QName::new(None, None, "e"))
        .attribute(QName::new(Some("urn:1"), Some("p"), "a"), "1")
        .attribute(QName::new(Some("urn:2"), Some("p"), "b"), "2")
        .end_element();
    let (attrs, decls) = element_of(b);
    assert_eq!(attrs[1], ("p_1".into(), "b".into(), "urn:2".into()));
    assert_eq!(decls, vec![("p".into(), "urn:1".into()), ("p_1".into(), "urn:2".into())]);
}

#[test]
fn the_same_prefix_and_namespace_is_left_alone() {
    let mut b = Builder::new();
    b.start_element(QName::new(Some("urn:1"), Some("p"), "x"))
        .attribute(QName::new(Some("urn:1"), Some("p"), "y"), "v")
        .end_element();
    let (attrs, decls) = element_of(b);
    assert_eq!(attrs, vec![("p".into(), "y".into(), "urn:1".into())]);
    assert!(decls.is_empty());
}
