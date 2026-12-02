//! XSLT 3.0 §5.7.2 Constructing Simple Content: ADJACENT TEXT NODES are
//! merged before the sequence is atomized and joined, so a separator never
//! falls between them. Every expectation is the ENGINE's answer and
//! SaxonJ-HE 13.0's, byte-identical, over `<r><x>p</x><x>q</x></r>` with
//! `$t as="text()*"` built from `<xsl:text>a</xsl:text><xsl:text>b</xsl:text>`,
//! measured 2026-09-18:
//!
//! | value-of                              | engine = Saxon HE 13.0 |
//! |---------------------------------------|------------------------|
//! | `select="$t"`                         | `ab`                   |
//! | `select="$t" separator=","`           | `ab`                   |
//! | `select="('a','b')"`                  | `a b`                  |
//! | `select="/r/x"` (elements)            | `p q`                  |
//! | `select="$t, 'z', $t" separator=","`  | `ab,z,ab`              |
//!
//! A chip had read the first two as an engine bug; the spec and Saxon say
//! the kernel was the side that was wrong.

use weft_xdm::rt::{self, Item};
use weft_xdm::value::AtomicValue;
use weft_xdm::{Document, NodeKind, NodeRef};

fn texts(doc: &Document) -> Vec<NodeRef<'_>> {
    doc.root_ref().descendants().into_iter().filter(|n| n.kind() == NodeKind::Text).collect()
}

fn s(v: &str) -> Item<'static> {
    Item::Atomic(AtomicValue::String(v.into(), weft_xdm::value::StrType::Str))
}

#[test]
fn adjacent_text_nodes_merge_and_take_no_separator() {
    let doc = Document::parse("<r><x>a</x><x>b</x></r>").unwrap();
    let t = texts(&doc);
    let tt: Vec<Item<'_>> = t.iter().map(|n| Item::Node(*n)).collect();
    assert_eq!(rt::simple_content(&tt, " ").unwrap(), "ab");
    assert_eq!(rt::simple_content(&tt, ",").unwrap(), "ab");
    let mixed: Vec<Item<'_>> = tt.iter().cloned().chain([s("z")]).chain(tt.iter().cloned()).collect();
    assert_eq!(rt::simple_content(&mixed, ",").unwrap(), "ab,z,ab");
    // A value template is the same rule with a space.
    assert_eq!(rt::avt_string(&mixed).unwrap(), "ab z ab");
}

#[test]
fn atomics_and_other_nodes_are_separated() {
    assert_eq!(rt::simple_content(&[s("a"), s("b")], " ").unwrap(), "a b");
    assert_eq!(rt::simple_content(&[s("a"), s(""), s("b")], "|").unwrap(), "a||b");
    let doc = Document::parse("<r><x>p</x><x>q</x></r>").unwrap();
    let xs: Vec<Item<'_>> = doc
        .root_ref()
        .descendants()
        .into_iter()
        .filter(|n| n.kind() == NodeKind::Element && n.name().unwrap().local.as_ref() == "x")
        .map(Item::Node)
        .collect();
    assert_eq!(rt::simple_content(&xs, " ").unwrap(), "p q");
}
