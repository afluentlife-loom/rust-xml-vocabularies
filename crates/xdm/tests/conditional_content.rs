//! `xsl:on-empty` / `xsl:on-non-empty` (XSLT 3.0 §8.4): the vacuity test
//! of §8.4.2 and the interleaving of §8.4.4, which is the part a printer
//! cannot hoist — the pending instructions are flushed BEFORE the first
//! non-vacuous item of an ordinary instruction, not after it.
//!
//! The printed code keeps R, L and F as three locals and calls
//! `cc_ordinary` per ordinary instruction; these tests hold the two
//! kernel pieces to the REC's words.

use weft_xdm::rt::{self, Item, Seq};
use weft_xdm::value::AtomicValue;
use weft_xdm::Document;

fn s(text: &str) -> Item<'static> {
    Item::Atomic(AtomicValue::String(text.into(), weft_xdm::value::StrType::Str))
}

#[test]
fn vacuity_is_narrower_than_emptiness() {
    // The document is built once; its nodes are what §8.4.2 talks about.
    let doc = Document::parse(r#"<r><e/><t>x</t><empty></empty></r>"#).unwrap();
    let root = doc.root_ref();
    let r = root.children().next().unwrap();
    let kids: Vec<_> = r.children().collect();
    assert!(!rt::is_vacuous(&Item::Node(kids[0])), "an EMPTY ELEMENT is not vacuous");
    assert!(!rt::is_vacuous(&Item::Node(kids[1])), "an element with text is not vacuous");
    assert!(!rt::is_vacuous(&Item::Node(kids[2])), "nor is an element with no content");
    let text = kids[1].children().next().unwrap();
    assert!(!rt::is_vacuous(&Item::Node(text)), "a non-empty text node is not vacuous");
    assert!(rt::is_vacuous(&s("")), "a zero-length string IS");
    assert!(!rt::is_vacuous(&s("x")));
    assert!(!rt::is_vacuous(&Item::Atomic(AtomicValue::Integer(0.into()))), "`0' casts to \"0\"");
    assert!(
        !rt::is_vacuous(&Item::Node(root)),
        "a document node WITH children is not vacuous"
    );
    assert!(
        rt::is_vacuous(&Item::Node(Document::empty().root_ref())),
        "a document node with no children is"
    );
}

#[test]
fn the_pending_instructions_flush_before_the_first_non_vacuous_item() {
    let a = || -> weft_xdm::XdmResult<Seq<'static>> { Ok(vec![s("A")]) };
    let b = || -> weft_xdm::XdmResult<Seq<'static>> { Ok(vec![s("B")]) };
    let mut result: Seq<'static> = Vec::new();
    let mut pending: Vec<&dyn Fn() -> weft_xdm::XdmResult<Seq<'static>>> = vec![&a, &b];
    let mut flag = false;
    // one instruction producing a vacuous item, then a non-vacuous one:
    // the flush lands BETWEEN them, in L's order.
    rt::cc_ordinary(&mut result, &mut pending, &mut flag, vec![s(""), s("x")]).unwrap();
    let texts: Vec<String> = result.iter().map(|i| i.atomize().unwrap().string_value()).collect();
    assert_eq!(texts, ["", "A", "B", "x"]);
    assert!(flag, "F is set when the first non-vacuous item is appended");
    assert!(pending.is_empty(), "L is emptied by the flush");
}

#[test]
fn nothing_flushes_while_every_item_is_vacuous() {
    let a = || -> weft_xdm::XdmResult<Seq<'static>> { Ok(vec![s("A")]) };
    let mut result: Seq<'static> = Vec::new();
    let mut pending: Vec<&dyn Fn() -> weft_xdm::XdmResult<Seq<'static>>> = vec![&a];
    let mut flag = false;
    rt::cc_ordinary(&mut result, &mut pending, &mut flag, vec![s(""), s("")]).unwrap();
    assert_eq!(result.len(), 2, "the vacuous items are still appended to R");
    assert!(!flag);
    assert_eq!(pending.len(), 1, "L still holds the instruction — R may yet be discarded");
}

#[test]
fn with_f_already_true_nothing_pending_is_touched() {
    // The printed code never pushes while F is true — it evaluates the
    // instruction on the spot — so a pending entry must survive a later
    // ordinary instruction untouched rather than be flushed a second time.
    let never = || -> weft_xdm::XdmResult<Seq<'static>> { panic!("L must not be evaluated with F true") };
    let mut result: Seq<'static> = Vec::new();
    let mut pending: Vec<&dyn Fn() -> weft_xdm::XdmResult<Seq<'static>>> = Vec::new();
    let mut flag = false;
    rt::cc_ordinary(&mut result, &mut pending, &mut flag, vec![s("x")]).unwrap();
    assert!(flag);
    pending.push(&never);
    rt::cc_ordinary(&mut result, &mut pending, &mut flag, vec![s("y")]).unwrap();
    let texts: Vec<String> = result.iter().map(|i| i.atomize().unwrap().string_value()).collect();
    assert_eq!(texts, ["x", "y"]);
    assert_eq!(pending.len(), 1, "untouched");
}

#[test]
fn an_error_in_a_pending_instruction_is_the_instructions_error() {
    let boom = || -> weft_xdm::XdmResult<Seq<'static>> {
        Err(weft_xdm::error::XdmError::new("FORG0001", "boom"))
    };
    let mut result: Seq<'static> = Vec::new();
    let mut pending: Vec<&dyn Fn() -> weft_xdm::XdmResult<Seq<'static>>> = vec![&boom];
    let mut flag = false;
    let e = rt::cc_ordinary(&mut result, &mut pending, &mut flag, vec![s("x")]).unwrap_err();
    assert_eq!(e.code, "FORG0001");
}
