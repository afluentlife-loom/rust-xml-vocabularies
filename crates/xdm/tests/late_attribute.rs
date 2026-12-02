//! XSLT 3.0 §5.7.1 [ERR XTDE0410]: an attribute or namespace node added to
//! an element after its content has begun. The engine's answers and
//! SaxonJ-HE 13.0's (2026-09-19): an element, an atomic value's text, a
//! comment before the attribute — XTDE0410; a ZERO-LENGTH text node before
//! it — none (§5.7.1 removes it first); attributes before content, and a
//! sequence's top-level attribute item — none.

use weft_xdm::arena::TreeArena;
use weft_xdm::builder::Builder;
use weft_xdm::rt::{self, Item};
use weft_xdm::tree::QName;
use weft_xdm::value::AtomicValue;

fn q(local: &str) -> QName {
    QName::new(None, None, local)
}

fn code(b: &Builder) -> Option<String> {
    b.check().err().map(|e| e.code)
}

#[test]
fn an_attribute_after_content_is_xtde0410() {
    let mut b = Builder::new();
    b.start_element(q("e")).start_element(q("c")).end_element().attribute(q("a"), "1");
    assert_eq!(code(&b).as_deref(), Some("XTDE0410"));

    let mut b = Builder::new();
    b.start_element(q("e"));
    rt::sequence(&mut b, &[Item::Atomic(AtomicValue::String("x".into(), weft_xdm::value::StrType::Str))]);
    b.attribute(q("a"), "1");
    assert_eq!(code(&b).as_deref(), Some("XTDE0410"), "after an atomic value's text");

    let mut b = Builder::new();
    b.start_element(q("e")).comment("c").attribute(q("a"), "1");
    assert_eq!(code(&b).as_deref(), Some("XTDE0410"), "after a comment");

    let mut b = Builder::new();
    b.start_element(q("e")).start_element(q("c")).end_element().namespace("p", "urn:p");
    assert_eq!(code(&b).as_deref(), Some("XTDE0410"), "a namespace node after an element");
}

#[test]
fn no_error_before_content_or_after_a_zero_length_text_node() {
    let mut b = Builder::new();
    b.start_element(q("e")).attribute(q("a"), "1").attribute(q("a"), "2").start_element(q("c"));
    assert_eq!(code(&b), None, "attributes first; the later same-named one wins");

    let mut b = Builder::new();
    b.start_element(q("e")).text("").attribute(q("a"), "1");
    assert_eq!(code(&b), None, "a zero-length text node is removed before the check");

    // At a sequence's top level an attribute is an ITEM, not content.
    let arena = TreeArena::new();
    let mut b = Builder::new();
    b.set_sequence_mode(true);
    b.start_element(q("c")).end_element().attribute(q("a"), "1");
    assert_eq!(b.finish_items(&arena, None).map(|v| v.len()).ok(), Some(2));
}

#[test]
fn the_error_reaches_whoever_finishes_the_build() {
    let arena = TreeArena::new();
    let mut b = Builder::new();
    b.set_sequence_mode(true);
    b.start_element(q("e")).text("x").attribute(q("a"), "1").end_element();
    assert_eq!(b.finish_items(&arena, None).err().map(|e| e.code).as_deref(), Some("XTDE0410"));
}
