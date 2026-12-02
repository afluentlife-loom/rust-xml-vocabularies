//! cl plan-0500 (decision 813; cl plan-0480 R2): the receiver's revalidation
//! modes, cell by cell, without the export. The CL engine applies a list in
//! strict, lax or skip mode (XQUF 3.0 §3.1) and writes the mode on the list;
//! the receiver is HANDED the mode the host was told (the export's) and
//! refuses a list whose own mode is not that one, or is none of the three,
//! before its first edit. A strict or lax list then applies as a skip list
//! does and is NOT revalidated — that stays on CL's side: the after-document
//! is the tree after the primitives and upd:removeType's annotations (XQUF
//! 3.0 §8.2.5), and `owed' names each base holding a node upd:removeType
//! marked for revalidation, for the host to have revalidated in that mode
//! (XQUF 3.0 §8.2.4). The device's apply_granted is handed skip. The export
//! (tests/pul_export_0443.rs) holds the modes list by list against the CL
//! engine; these cells hold each rule alone.

use weft_xforms::hash;
use xpath_ir::json::Json;
use xpath_ir::pul::{apply_granted, apply_in_mode, canonical_text, Address, Applied, Base, Primitive, Pul, PulError, XNode};

fn sha256(bytes: &[u8]) -> String {
    hash::digest("SHA-256", bytes).unwrap().iter().map(|b| format!("{b:02x}")).collect()
}

fn root() -> XNode {
    XNode::of_xdm_typed(&xdm::Document::parse("<a><b>t</b><c/></a>").expect("the input parses").root())
}

/// A version 2 list over ROOT, applied in MODE, of one primitive of KIND
/// on the node at PATH with CONTENT.
fn list(root: &XNode, mode: &str, kind: &str, path: &[usize], node_kind: &str, content: Vec<XNode>) -> Pul {
    Pul {
        version: 2,
        inherit_namespaces: true,
        revalidation: mode.into(),
        insert_into: Some("last".into()),
        bases: vec![Base { id: 0, kind: "document".into(), sha256: sha256(canonical_text(root).as_bytes()), source: Some(0), tree: None }],
        primitives: vec![Primitive {
            order: 0,
            kind: kind.into(),
            target: Address { base: 0, path: path.to_vec(), attribute: None, node_kind: node_kind.into() },
            content,
            value: Json::Null,
            params: Some(Json::Null),
        }],
    }
}

/// The delete of /a/b, applied in MODE.
fn delete_b(mode: &str) -> Pul {
    list(&root(), mode, "delete", &[0, 0], "element", vec![])
}

fn run(pul: &Pul, handed: &str) -> (Result<Applied, PulError>, XNode) {
    let mut roots = vec![root()];
    let got = apply_in_mode(pul, &mut roots, &sha256, None, None, handed);
    (got, roots.pop().unwrap())
}

#[test]
fn a_skip_list_owes_nothing() {
    let (got, after) = run(&delete_b("skip"), "skip");
    assert_eq!(got, Ok(Applied { puts: vec![], mode: "skip".into(), owed: vec![] }));
    assert_ne!(canonical_text(&after), canonical_text(&root()), "the delete applied");
}

#[test]
fn strict_and_lax_lists_apply_when_handed_their_mode_and_owe_revalidation() {
    let (_, skipped) = run(&delete_b("skip"), "skip");
    for mode in ["strict", "lax"] {
        let (got, after) = run(&delete_b(mode), mode);
        // the delete's removeType of /a marks the document, its topmost
        // ancestor (XQUF 3.0 §8.2.5): base 0 is owed revalidation in MODE
        assert_eq!(got, Ok(Applied { puts: vec![], mode: mode.into(), owed: vec![0] }), "{mode}");
        // not revalidated here: the after-document is the skip list's
        assert_eq!(canonical_text(&after), canonical_text(&skipped), "{mode}: the after-document is not revalidated");
    }
}

#[test]
fn a_list_whose_mode_is_not_the_one_handed_is_refused_before_any_edit() {
    for (mode, handed) in [("strict", "skip"), ("lax", "skip"), ("skip", "strict"), ("strict", "lax"), ("lax", "strict")] {
        let (got, after) = run(&delete_b(mode), handed);
        assert_eq!(got, Err(PulError::Revalidation(format!("{mode}, handed {handed}"))), "{mode} handed {handed}");
        assert_eq!(canonical_text(&after), canonical_text(&root()), "{mode} handed {handed}: nothing edited");
    }
    // a mode that is none of XQUF 3.0 §3.1's three, even handed itself
    let (got, after) = run(&delete_b("bogus"), "bogus");
    assert_eq!(got, Err(PulError::Revalidation("bogus, handed bogus".into())));
    assert_eq!(canonical_text(&after), canonical_text(&root()));
}

#[test]
fn the_device_is_handed_skip() {
    // apply_granted, the device's door, refuses a strict or lax list: the
    // device does not revalidate and has no channel to CL, so the list is
    // not received (cl plan-0529, decision 865; tests/pul_unreceived_0529.rs)
    for mode in ["strict", "lax"] {
        let mut roots = vec![root()];
        let got = apply_granted(&delete_b(mode), &mut roots, &sha256, None);
        assert_eq!(got, Err(PulError::NotReceived(format!("xquf-owed-unreceived: a {mode} list owes revalidation (XQUF 3.0 §8.2.4), and the device has no channel to CL"))));
        assert_eq!(canonical_text(&roots[0]), canonical_text(&root()));
    }
}

#[test]
fn a_list_with_no_remove_type_owes_nothing() {
    // a comment inserted into the document node: no element or attribute
    // has its type removed, so nothing is marked (XQUF 3.0 §8.1.3, §8.2.5)
    let pul = list(&root(), "strict", "insertIntoAsLast", &[], "document", vec![XNode::Comment("k".into())]);
    let (got, after) = run(&pul, "strict");
    assert_eq!(got, Ok(Applied { puts: vec![], mode: "strict".into(), owed: vec![] }));
    assert!(canonical_text(&after).contains("\"k\""), "the comment inserted: {}", canonical_text(&after));
}
