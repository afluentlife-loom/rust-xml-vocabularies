//! cl plan-0529 (decision 865; cl plan-0522 R1): a strict or lax list is
//! NOT RECEIVED on the device, cell by cell. The device has no channel to
//! CL, so what such a list owes revalidation (XQUF 3.0 §8.2.4) cannot be
//! had done: its doors (apply, apply_granted, apply_limited) refuse a list
//! whose own mode is strict or lax by one name, `xquf-owed-unreceived',
//! before anything is edited, whatever they are handed — until the scene
//! runtime's sync carries owed_form and CL's answer. A skip list applies as
//! before, and a mode none of XQUF 3.0 §3.1's three keeps its refusal.
//! apply_in_mode is the door of a host holding a channel to CL — the
//! harness's round trip, the oracle path (tests/pul_owed_0522.rs,
//! tests/pul_export_0443.rs) — and still applies a strict list handed its
//! mode, owing its base.

use weft_xforms::hash;
use xpath_ir::json::Json;
use xpath_ir::pul::{apply, apply_granted, apply_in_mode, apply_limited, canonical_text, Address, Applied, Base, Primitive, Pul, PulError, XNode};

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

/// The refusal a device door gives a MODE list, by its Debug text.
fn unreceived(mode: &str) -> String {
    format!("Err(NotReceived(\"xquf-owed-unreceived: a {mode} list owes revalidation (XQUF 3.0 §8.2.4), and the device has no channel to CL\"))")
}

/// Each device door on LIST over a fresh root: its answer's Debug text and
/// whether the root was edited.
fn doors(list: &Pul) -> Vec<(&'static str, String, bool)> {
    let edited = |roots: &[XNode]| canonical_text(&roots[0]) != canonical_text(&root());
    let mut out = Vec::new();
    let mut roots = vec![root()];
    let got = apply(list, &mut roots, &sha256);
    out.push(("apply", format!("{got:?}"), edited(&roots)));
    let mut roots = vec![root()];
    let got = apply_granted(list, &mut roots, &sha256, Some(&|_: &str| true));
    out.push(("apply_granted", format!("{got:?}"), edited(&roots)));
    let mut roots = vec![root()];
    let got = apply_limited(list, &mut roots, &sha256, None, Some(10_000));
    out.push(("apply_limited", format!("{got:?}"), edited(&roots)));
    out
}

#[test]
fn a_strict_or_lax_list_is_not_received_on_the_device() {
    for mode in ["strict", "lax"] {
        for (door, got, edited) in doors(&delete_b(mode)) {
            assert_eq!(got, unreceived(mode), "{door}, a {mode} list");
            assert!(!edited, "{door}, a {mode} list: nothing edited");
        }
    }
}

#[test]
fn the_refusal_comes_before_the_digests_are_read() {
    // a strict list whose base is not the device's: not received, not
    // `base 0 is not the state the list was computed against'
    let mut stale = delete_b("strict");
    stale.bases[0].sha256 = "0".repeat(64);
    for (door, got, edited) in doors(&stale) {
        assert_eq!(got, unreceived("strict"), "{door}");
        assert!(!edited, "{door}");
    }
}

#[test]
fn the_hosts_quota_still_comes_first() {
    let mut roots = vec![root()];
    let got = apply_limited(&delete_b("lax"), &mut roots, &sha256, None, Some(0));
    assert!(matches!(&got, Err(PulError::Code("XPDY0130", m)) if m.starts_with("quota-update-list:")), "{got:?}");
}

#[test]
fn a_skip_list_applies_and_a_mode_none_of_the_three_is_refused_as_before() {
    for (door, got, edited) in doors(&delete_b("skip")) {
        assert!(got.starts_with("Ok("), "{door}: {got}");
        assert!(edited, "{door}: the delete applied");
    }
    for (door, got, edited) in doors(&delete_b("bogus")) {
        assert_eq!(got, format!("{:?}", Err::<(), _>(PulError::Revalidation("bogus, handed skip".into()))), "{door}");
        assert!(!edited, "{door}");
    }
}

#[test]
fn the_oracle_path_still_applies_a_strict_list_handed_its_mode() {
    // apply_in_mode, the door of a host with a channel to CL (the harness's
    // round trip): applied unrevalidated, base 0 owed
    for mode in ["strict", "lax"] {
        let mut roots = vec![root()];
        let got = apply_in_mode(&delete_b(mode), &mut roots, &sha256, None, None, mode);
        assert_eq!(got, Ok(Applied { puts: vec![], mode: mode.into(), owed: vec![0] }), "{mode}");
        assert_ne!(canonical_text(&roots[0]), canonical_text(&root()), "{mode}: the delete applied");
    }
}
