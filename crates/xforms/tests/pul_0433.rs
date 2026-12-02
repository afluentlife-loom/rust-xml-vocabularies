//! cl plan-0433 S2 (H1): a pending update list the CL engine computed,
//! exported by cl tools/pul-wire.lisp (tests/data/pul_0433.json, copied from
//! cl docs/investigations/plan-0433/spike.json), judged here as a device
//! would receive it: the file re-encodes byte for byte; each case's list
//! decodes and re-encodes byte for byte; the device's OWN parse of the
//! input, in the canonical form, has the digest the list names (CL and this
//! port agree on the form); the list applied to it gives the engine's
//! result tree; and the two refusals — a base altered, a second rename of
//! one target — are refused before any edit, the base unchanged. In every
//! tier since cl plan-0457 (ADMISSION.md: the receiver un-parked).

use weft_xforms::hash;
use xpath_ir::json::{self, Json};
use xpath_ir::pul::{apply, canonical_text, Pul, PulError, XNode};

const EXPORT: &str = include_str!("data/pul_0433.json");

fn sha256(bytes: &[u8]) -> String {
    hash::digest("SHA-256", bytes).unwrap().iter().map(|b| format!("{b:02x}")).collect()
}

/// The device's own base: INPUT parsed by this port, in the canonical form
/// (an element base is the document's element, parentless).
fn base(input: &str, kind: &str) -> XNode {
    let doc = xdm::Document::parse(input).expect("the input parses");
    let root = XNode::of_xdm(&doc.root());
    match (kind, root) {
        ("element", XNode::Document { children }) => children.into_iter().find(|c| matches!(c, XNode::Element { .. })).unwrap(),
        (_, root) => root,
    }
}

fn bases(case: &Json, pul: &Pul) -> Vec<XNode> {
    let input = case.get("input").and_then(Json::as_str).unwrap();
    pul.bases.iter().map(|b| base(input, &b.kind)).collect()
}

fn export() -> Json {
    json::parse(EXPORT.trim_end()).expect("the export is JSON")
}

#[test]
fn the_export_and_each_list_re_encode() {
    assert_eq!(export().to_text(), EXPORT.trim_end());
    for case in export().get("cases").and_then(Json::as_arr).unwrap() {
        let list = case.get("list").unwrap();
        assert_eq!(Pul::decode(list).unwrap().encode().to_text(), list.to_text());
    }
}

#[test]
fn each_case_gives_the_engines_tree() {
    for case in export().get("cases").and_then(Json::as_arr).unwrap() {
        let name = case.get("name").and_then(Json::as_str).unwrap();
        let pul = Pul::decode(case.get("list").unwrap()).unwrap();
        let mut roots = bases(case, &pul);
        // the device's own canonical base is the state the list names
        for (b, r) in pul.bases.iter().zip(&roots) {
            assert_eq!(sha256(canonical_text(r).as_bytes()), b.sha256, "{name}: base {}: {}", b.id, canonical_text(r));
        }
        apply(&pul, &mut roots, &sha256).unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let got = Json::Arr(roots.iter().map(XNode::encode).collect()).to_text();
        let want = case.get("result").unwrap().to_text();
        println!("PUL {name}\t{}", if got == want { "the engine's tree" } else { "DIFFERS" });
        assert_eq!(got, want, "{name}");
    }
}

#[test]
fn each_refusal_is_refused_before_any_edit() {
    for r in export().get("refusals").and_then(Json::as_arr).unwrap() {
        let name = r.get("name").and_then(Json::as_str).unwrap();
        let pul = Pul::decode(r.get("list").unwrap()).unwrap();
        let mut roots = bases(r, &pul);
        let before: Vec<String> = roots.iter().map(canonical_text).collect();
        let got = apply(&pul, &mut roots, &sha256);
        println!("PUL {name}\t{got:?}");
        match r.get("expect").and_then(Json::as_str).unwrap() {
            "base" => assert_eq!(got, Err(PulError::Base(0)), "{name}"),
            code => assert!(matches!(&got, Err(PulError::Code(c, _)) if c == &code), "{name}: {got:?}"),
        }
        assert_eq!(roots.iter().map(canonical_text).collect::<Vec<_>>(), before, "{name}: the base was edited");
    }
}
