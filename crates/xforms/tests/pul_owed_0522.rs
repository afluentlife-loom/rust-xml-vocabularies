//! cl plan-0522 (decision 853; cl plan-0500 R3): what a strict or lax list
//! owes revalidation is HANDED to CL and CL's answer taken back, cell by
//! cell, without the export. The receiver still does not revalidate
//! (decision 861: the export carries no schema, the rows stay owed here):
//! `owed_form' writes the mode and each owed base's tree as the list left
//! it, `xquf-owed' version 1; CL revalidates those trees through the
//! engine's own upd:revalidate (XQUF 3.0 §8.2.4) and answers `xquf-revalidated'
//! version 1, the trees or the error; `receive_revalidated' takes the trees
//! into the owed bases, or on an error puts the roots back as they were
//! before the list (XQUF 3.0 §8.2.3) and raises the code. The export
//! (tests/pul_export_0443.rs) holds the 36 OWED lists to the engine's
//! after-documents through CL's answers; these cells hold each rule alone.

use weft_xforms::hash;
use xpath_ir::json::{self, Json};
use xpath_ir::pul::{apply_in_mode, canonical_text, owed_form, receive_revalidated, Address, Applied, Base, Primitive, Pul, PulError, XNode, OWED_FORMAT};

fn sha256(bytes: &[u8]) -> String {
    hash::digest("SHA-256", bytes).unwrap().iter().map(|b| format!("{b:02x}")).collect()
}

fn root() -> XNode {
    XNode::of_xdm_typed(&xdm::Document::parse("<a><b>t</b><c/></a>").expect("the input parses").root())
}

/// The delete of /a/b over ROOT, applied in MODE.
fn delete_b(mode: &str) -> Pul {
    Pul {
        version: 2,
        inherit_namespaces: true,
        revalidation: mode.into(),
        insert_into: Some("last".into()),
        bases: vec![Base { id: 0, kind: "document".into(), sha256: sha256(canonical_text(&root()).as_bytes()), source: Some(0), tree: None }],
        primitives: vec![Primitive {
            order: 0,
            kind: "delete".into(),
            target: Address { base: 0, path: vec![0, 0], attribute: None, node_kind: "element".into() },
            content: vec![],
            value: Json::Null,
            params: Some(Json::Null),
        }],
    }
}

/// The delete applied in MODE: what it handed back and the roots after.
fn applied(mode: &str) -> (Applied, Vec<XNode>) {
    let mut roots = vec![root()];
    let a = apply_in_mode(&delete_b(mode), &mut roots, &sha256, None, None, mode).expect("the list applies");
    (a, roots)
}

/// An answer as CL writes it: ERROR, else TREES by base id.
fn answer(error: Option<&str>, trees: &[(usize, &XNode)]) -> Json {
    let trees: Vec<String> = trees.iter().map(|(id, t)| format!("{{\"id\":{id},\"tree\":{}}}", t.encode().to_text())).collect();
    let error = error.map(|c| format!("\"{c}\"")).unwrap_or("null".into());
    json::parse(&format!("{{\"format\":\"xquf-revalidated\",\"version\":1,\"error\":{error},\"trees\":[{}]}}", trees.join(","))).expect("the answer is JSON")
}

#[test]
fn a_strict_list_hands_its_owed_base_and_mode() {
    let (a, roots) = applied("strict");
    let form = owed_form(&a, &roots).expect("a strict list's removeType owes its base");
    assert_eq!(form.get("format").and_then(Json::as_str), Some(OWED_FORMAT));
    assert_eq!(form.get("version").map(Json::to_text).as_deref(), Some("1"));
    assert_eq!(form.get("mode").and_then(Json::as_str), Some("strict"));
    let owed = form.get("owed").and_then(Json::as_arr).expect("owed");
    assert_eq!(owed.len(), 1);
    assert_eq!(owed[0].get("id").map(Json::to_text).as_deref(), Some("0"));
    // the tree as the list left it, upd:removeType's annotations included,
    // and it re-reads as that tree
    let tree = XNode::decode(owed[0].get("tree").unwrap()).expect("the tree decodes");
    assert_eq!(canonical_text(&tree), canonical_text(&roots[0]));
    // the form re-reads as its own text
    assert_eq!(json::parse(&form.to_text()).expect("JSON").to_text(), form.to_text());
}

#[test]
fn a_skip_list_hands_nothing() {
    let (a, roots) = applied("skip");
    assert_eq!(owed_form(&a, &roots), None);
}

#[test]
fn an_answers_trees_replace_the_owed_roots() {
    let (a, mut roots) = applied("lax");
    // CL's revalidated tree: here the input's own, which the list's after is not
    let revalidated = root();
    assert_ne!(canonical_text(&roots[0]), canonical_text(&revalidated));
    let before = vec![root()];
    assert_eq!(receive_revalidated(&answer(None, &[(0, &revalidated)]), &a, &mut roots, &before), Ok(()));
    assert_eq!(canonical_text(&roots[0]), canonical_text(&revalidated));
}

#[test]
fn an_answers_error_puts_the_roots_back_and_raises_its_code() {
    let (a, mut roots) = applied("strict");
    let before = vec![root()];
    let got = receive_revalidated(&answer(Some("XQDY0027"), &[]), &a, &mut roots, &before);
    assert!(matches!(got, Err(PulError::Code("XQDY0027", _))), "{got:?}");
    assert_eq!(canonical_text(&roots[0]), canonical_text(&root()), "the list undone (XQUF 3.0 §8.2.3)");
}

#[test]
fn an_answer_that_is_not_the_owed_bases_is_refused_the_roots_unchanged() {
    let (a, roots) = applied("strict");
    let before = vec![root()];
    let other = root();
    for (what, bad) in [
        ("an error no revalidation raises", answer(Some("XPTY0004"), &[])),
        ("a tree for a base not owed", answer(None, &[(1, &other)])),
        ("no tree for the owed base", answer(None, &[])),
        ("another form", json::parse("{\"format\":\"xquf-owed\",\"version\":1,\"error\":null,\"trees\":[]}").unwrap()),
    ] {
        let mut got_roots = roots.clone();
        let got = receive_revalidated(&bad, &a, &mut got_roots, &before);
        assert!(matches!(got, Err(PulError::Malformed(_))), "{what}: {got:?}");
        assert_eq!(canonical_text(&got_roots[0]), canonical_text(&roots[0]), "{what}: the roots unchanged");
    }
}
