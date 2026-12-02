//! What a pattern step may test: a name, a namespace wildcard, or a node
//! KIND, on the child or attribute axis. Every expectation is the ENGINE's
//! own PATTERN-MATCHES-P over `<r><a k="1">t<?p i?><!--c--><b/></a></r>`,
//! measured 2026-09-18:
//!
//! | pattern                      | matches                        |
//! |------------------------------|--------------------------------|
//! | `@k`, `attribute(k)`         | the attribute k                |
//! | `text()`                     | the text node                  |
//! | `comment()`                  | the comment                    |
//! | `processing-instruction()`   | the PI                         |
//! | `processing-instruction('p')`| the PI                         |
//! | `node()`                     | r, a, text, PI, comment, b —   |
//! |                              | NOT the document, NOT @k       |
//! | `element(a)`                 | a                              |
//! | `element()`                  | r, a, b                        |
//! | `*:b`                        | b                              |
//!
//! The ratchet cannot hold the attribute axis: with the axis check removed
//! its falsification stayed green, no compiled suite case telling `@a` from
//! a child step.

use weft_xdm::rt::{self, KindTest, NameTest, StepAxis, StepTest};
use weft_xdm::{Document, NodeKind, NodeRef};

const DOC: &str = "<r><a k=\"1\">t<?p i?><!--c--><b/></a></r>";

/// Every node in the document, attributes included, named for comparison.
fn nodes(doc: &Document) -> Vec<(String, NodeRef<'_>)> {
    let mut out = vec![("document".to_string(), doc.root_ref())];
    for n in doc.root_ref().descendants() {
        let label = match n.kind() {
            NodeKind::Element => format!("element:{}", n.name().unwrap().local),
            NodeKind::Text => "text".to_string(),
            NodeKind::Comment => "comment".to_string(),
            NodeKind::ProcessingInstruction => format!("pi:{}", n.name().unwrap().local),
            NodeKind::Attribute => format!("attribute:{}", n.name().unwrap().local),
            NodeKind::Document => "document".to_string(),
            NodeKind::Namespace => format!("namespace:{}", n.name().map(|q| q.local.to_string()).unwrap_or_default()),
        };
        out.push((label, n));
        if n.kind() == NodeKind::Element {
            for a in n.attributes() {
                out.push((format!("attribute:{}", a.name().unwrap().local), a));
            }
        }
    }
    out
}

fn matching(doc: &Document, axis: StepAxis, test: StepTest) -> Vec<String> {
    nodes(doc)
        .into_iter()
        .filter(|(_, n)| rt::matches_step(*n, axis, test))
        .map(|(l, _)| l)
        .collect()
}

#[test]
fn a_kind_test_matches_its_kind_only() {
    let doc = Document::parse(DOC).unwrap();
    let child = StepAxis::Child;
    assert_eq!(matching(&doc, child, StepTest::Kind(KindTest::Text)), vec!["text"]);
    assert_eq!(matching(&doc, child, StepTest::Kind(KindTest::Comment)), vec!["comment"]);
    assert_eq!(matching(&doc, child, StepTest::Kind(KindTest::Pi(None))), vec!["pi:p"]);
    assert_eq!(matching(&doc, child, StepTest::Kind(KindTest::Pi(Some("p")))), vec!["pi:p"]);
    assert!(matching(&doc, child, StepTest::Kind(KindTest::Pi(Some("q")))).is_empty());
    assert_eq!(
        matching(&doc, child, StepTest::Kind(KindTest::Element(None))),
        vec!["element:r", "element:a", "element:b"]
    );
    assert_eq!(
        matching(&doc, child, StepTest::Kind(KindTest::Element(Some(NameTest::Local("a"))))),
        vec!["element:a"]
    );
}

#[test]
fn node_on_the_child_axis_excludes_the_document_and_attributes() {
    let doc = Document::parse(DOC).unwrap();
    assert_eq!(
        matching(&doc, StepAxis::Child, StepTest::Kind(KindTest::AnyNode)),
        vec!["element:r", "element:a", "text", "pi:p", "comment", "element:b"]
    );
}

#[test]
fn the_attribute_axis_is_the_attributes() {
    let doc = Document::parse(DOC).unwrap();
    let attr = StepAxis::Attribute;
    assert_eq!(matching(&doc, attr, StepTest::Name(NameTest::Local("k"))), vec!["attribute:k"]);
    assert_eq!(
        matching(&doc, attr, StepTest::Kind(KindTest::Attribute(Some(NameTest::Local("k"))))),
        vec!["attribute:k"]
    );
    // The same NAME on the child axis matches nothing here: no element is `k`.
    assert!(matching(&doc, StepAxis::Child, StepTest::Name(NameTest::Local("k"))).is_empty());
    // And an attribute step never matches an element, whatever its name.
    assert!(matching(&doc, attr, StepTest::Name(NameTest::Local("b"))).is_empty());
}

#[test]
fn a_namespace_wildcard_matches_by_one_half_of_the_name() {
    let doc = Document::parse(DOC).unwrap();
    assert_eq!(
        matching(&doc, StepAxis::Child, StepTest::Name(NameTest::LocalAny("b"))),
        vec!["element:b"]
    );
    let ns = Document::parse("<r xmlns:p=\"urn:x\"><p:a/><q/></r>").unwrap();
    assert_eq!(
        matching(&ns, StepAxis::Child, StepTest::Name(NameTest::Namespace("urn:x"))),
        vec!["element:a"]
    );
}
