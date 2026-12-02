//! The absent focus (XPath 3.1 §2.1.2): a stylesheet invoked by calling a
//! named template with no source runs with no context item (XSLT 3.0
//! §2.3.4), and reading `.`, the context node, `position()` or `last()` is
//! XPDY0002. No W3C suite case tells an absent focus from a document one —
//! the ratchet's falsification (no-source entries handed a document)
//! stayed green — so the contract is held here.

use weft_xdm::rt::{self, Focus};
use weft_xdm::Document;

fn code<T>(r: weft_xdm::XdmResult<T>) -> String {
    match r {
        Ok(_) => "ok".to_string(),
        Err(e) => e.code,
    }
}

#[test]
fn an_absent_focus_raises_xpdy0002() {
    let focus: Focus<'_> = Focus::absent();
    assert_eq!(code(focus.context()), "XPDY0002");
    assert_eq!(code(focus.node()), "XPDY0002");
    assert_eq!(code(rt::fn_position(&focus)), "XPDY0002");
    assert_eq!(code(rt::fn_last(&focus)), "XPDY0002");
}

#[test]
fn a_present_focus_does_not() {
    let doc = Document::empty();
    let focus = Focus::of_node(doc.root_ref());
    assert_eq!(code(focus.context()), "ok");
    assert_eq!(code(focus.node()), "ok");
    assert_eq!(code(rt::fn_position(&focus)), "ok");
    assert_eq!(code(rt::fn_last(&focus)), "ok");
}
