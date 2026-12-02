//! cl plan-0445 (decision 717(c); cl plan-0433 R4): the work a form's
//! expression and an update list may do on the device's host — the host's
//! HostOptions::limits and the list's size limit, each reached XPDY0130
//! led by its name, none by default. The PINS run in every tier. The CELLS
//! are the record's measurements, each alone in a process of its own
//! (QUOTA_0445_CELL=Q5 or Q6, a release build); unset, they skip.
//!
//! This test's program does NOT install xdm's counting allocator, so a
//! memory ceiling is refused at creation (Q8).

use std::path::PathBuf;
use weft_xforms::model::HostOptions;
use weft_xforms::{FormModel, Halt};
use xpath_ir::ctx::Quota;

fn corpus() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/xforms")
}

/// tests/host.rs's form: any form serves, the expression is the host's.
fn make(options: HostOptions) -> FormModel {
    let read = |p: &str| xdm::host::read_text(corpus().join(p)).unwrap();
    let (source, ir) = (read("cl/x-11-rebind-same-states.form.xml"), read("cl/x-11-rebind-same-states.ir.xml"));
    FormModel::new_with(&source, &ir, options).unwrap_or_else(|(h, _)| panic!("{h:?}"))
}

/// Q5's work: 10^7 iterations of a trivial body.
const Q5: &str = "count(for $i in 1 to 3163, $j in 1 to 3163 return $j[. mod 2 = 0])";

mod list {
    use weft_xforms::hash;
    use xpath_ir::json::Json;
    use xpath_ir::pul::{canonical_text, Address, Base, Primitive, Pul, XNode};

    pub fn sha256(bytes: &[u8]) -> String {
        hash::digest("SHA-256", bytes).unwrap().iter().map(|b| format!("{b:02x}")).collect()
    }

    pub fn parse(text: &str) -> XNode {
        XNode::of_xdm_typed(&xdm::Document::parse(text).expect("the input parses").root())
    }

    /// A version 2 list over ROOT (a source) of N insertIntoAsLast
    /// primitives on its element, one element each.
    pub fn inserts(root: &XNode, n: usize) -> Pul {
        let item = match parse("<i/>") {
            XNode::Document { children } => children.into_iter().next().unwrap(),
            x => x,
        };
        let primitives = (0..n)
            .map(|i| Primitive {
                order: i,
                kind: "insertIntoAsLast".into(),
                target: Address { base: 0, path: vec![0], attribute: None, node_kind: "element".into() },
                content: vec![item.clone()],
                value: Json::Null,
                params: Some(Json::Null),
            })
            .collect();
        Pul {
            version: 2,
            inherit_namespaces: true,
            revalidation: "skip".into(),
            insert_into: Some("last".into()),
            bases: vec![Base { id: 0, kind: "document".into(), sha256: sha256(canonical_text(root).as_bytes()), source: Some(0), tree: None }],
            primitives,
        }
    }
}

/// A form under LIMITS.
fn limited(limits: Quota) -> FormModel {
    make(HostOptions { limits, ..HostOptions::default() })
}

#[test]
fn a_forms_expressions_are_unlimited_unless_the_host_limits_them() {
    let small = "count(for $i in 1 to 100, $j in 1 to 100 return $j[. mod 2 = 0])";
    assert_eq!(make(HostOptions::default()).form_model_string(small).unwrap(), "5000");
    let fm = limited(Quota { steps: Some(1_000), ..Quota::default() });
    let r = fm.form_model_string(small);
    let shown = format!("{r:?}");
    assert!(r.is_err() && shown.contains("XPDY0130") && shown.contains("quota-steps"), "{shown}");
}

#[test]
fn a_quota_is_never_a_failed_evaluation_the_form_reads_past() {
    use weft_xforms::eval::{Evald, OnError, Opts};
    let fm = limited(Quota { steps: Some(1_000), ..Quota::default() });
    let signal = || Opts { on_error: OnError::Signal, ..Opts::default() };
    // a dynamic error under Signal is the caller's failed evaluation
    assert!(matches!(fm.fm_eval("xs:integer('x')", None, signal()), Ok(Evald::Failed)));
    // a quota is not: the form's exception
    let r = fm.fm_eval("count(for $i in 1 to 100, $j in 1 to 100 return $j)", None, signal());
    assert!(r.is_err(), "{:?}", r.as_ref().map(|e| matches!(e, Evald::Failed)));
}

#[test]
fn a_memory_ceiling_without_the_counting_allocator_is_refused_at_creation() {
    let (source, ir) = {
        let read = |p: &str| xdm::host::read_text(corpus().join(p)).unwrap();
        (read("cl/x-11-rebind-same-states.form.xml"), read("cl/x-11-rebind-same-states.ir.xml"))
    };
    match FormModel::new_with(&source, &ir, HostOptions { limits: Quota { memory: Some(1 << 20), ..Quota::default() }, ..HostOptions::default() }) {
        Err((Halt::Unsupported { what, detail }, None)) => assert!(what == "a memory ceiling" && detail.starts_with("quota-memory"), "{detail}"),
        Err((h, _)) => panic!("{h:?}"),
        Ok(_) => panic!("a ceiling nothing enforces was accepted"),
    }
}

#[test]
fn an_update_list_past_the_hosts_limit_is_refused_before_any_edit() {
    use xpath_ir::pul::{apply_limited, canonical_text, list_size, PulError};
    let root = list::parse("<a/>");
    let pul = list::inserts(&root, 10);
    assert_eq!(list_size(&pul), 20);
    let mut roots = vec![root.clone()];
    let r = apply_limited(&pul, &mut roots, &list::sha256, None, Some(19));
    assert!(matches!(&r, Err(PulError::Code("XPDY0130", m)) if m.starts_with("quota-update-list:")), "{r:?}");
    assert_eq!(canonical_text(&roots[0]), canonical_text(&root));
    assert!(apply_limited(&pul, &mut roots, &list::sha256, None, Some(20)).is_ok());
    assert_ne!(canonical_text(&roots[0]), canonical_text(&root));
}

#[test]
fn cells() {
    let Ok(which) = std::env::var("QUOTA_0445_CELL") else {
        eprintln!("skipped: QUOTA_0445_CELL names the cell (cl plan-0445's measurements)");
        return;
    };
    let t = xdm::host::elapsed();
    match which.as_str() {
        "Q5" => {
            let fm = make(HostOptions::default());
            let r = fm.form_model_string(Q5);
            println!("Q Q5 form\t{:.160}\t{} ms", format!("{r:?}"), xdm::host::elapsed().since(t).as_millis());
            assert_eq!(r.unwrap(), "5000703");
        }
        "Q5L" => {
            let fm = limited(Quota { steps: Some(1_000_000), ..Quota::default() });
            let r = fm.form_model_string(Q5);
            println!("Q Q5L form, steps 10^6\t{:.240}\t{} ms", format!("{r:?}"), xdm::host::elapsed().since(t).as_millis());
            assert!(r.is_err());
        }
        "Q6L" => {
            let root = list::parse("<a/>");
            let pul = list::inserts(&root, 100_000);
            let mut roots = vec![root.clone()];
            let r = xpath_ir::pul::apply_limited(&pul, &mut roots, &list::sha256, None, Some(10_000));
            let same = xpath_ir::pul::canonical_text(&roots[0]) == xpath_ir::pul::canonical_text(&root);
            println!("Q Q6L list, limit 10,000\t{r:?}\troots unedited {same}\t{} ms", xdm::host::elapsed().since(t).as_millis());
            assert!(r.is_err() && same);
        }
        "Q6" => {
            let root = list::parse("<a/>");
            let pul = list::inserts(&root, 100_000);
            let mut roots = vec![root.clone()];
            let r = xpath_ir::pul::apply(&pul, &mut roots, &list::sha256);
            let size = xpath_ir::pul::canonical_text(&roots[0]).len();
            println!("Q Q6 list\t{r:?}\tafter {size} bytes\t{} ms", xdm::host::elapsed().since(t).as_millis());
            assert_eq!(r, Ok(()));
        }
        other => panic!("no cell {other}"),
    }
}
