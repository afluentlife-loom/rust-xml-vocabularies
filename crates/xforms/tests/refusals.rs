//! Stage 1's refusals, each by name (cl plan-0304, decision 462; the
//! port's QUESTIONS Q6 of cl plan-0240). What the CL oracle does and this
//! crate does not is REFUSED, loudly, never approximated:
//!
//! - at model creation, before any event — the XPath 1.0 compatibility
//!   profile (device engines have none), a model's XML Schema (inline or by
//!   the schema attribute; the oracle partially validates), an attribute
//!   value template (a host binding: stage 2): `unsupported WHAT';
//! - when used — submission (a send action, a submit control), as the
//!   oracle: `unsupported submission';
//! - an instance's src or resource: a link this FormModel has no base to
//!   traverse, xforms-link-exception, as the oracle's with no base.
//!
//! corpus/xforms/refusals/ holds the forms the first group refuses, with the
//! CL side's form text, IR and trace (tools/xforms-trace.sh cl): the CL
//! trace is the witness that the oracle runs them, so each refusal is a
//! stage-1 boundary, not a divergence the replay should hold. The others
//! are in the replay (scripts/xf1-04-link-exception, x-15-instance-resource,
//! x-16-submission), where both runtimes agree.

use std::path::PathBuf;
use weft_xforms::model::{HostOptions, Profile};
use weft_xforms::{FormModel, Halt};

fn corpus() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/xforms")
}

fn read(path: &str) -> String {
    xdm::host::read_text(corpus().join(path)).unwrap()
}

/// The refusal script NAME traced by this crate, with the CL witness's.
fn traces(name: &str) -> (String, String) {
    let ours = weft_xforms::trace::run_script(&read(&format!("refusals/cl/{name}.form.xml")), &read(&format!("refusals/cl/{name}.ir.xml")), &read(&format!("refusals/{name}.script")));
    (ours, read(&format!("refusals/cl/{name}.trace")))
}

/// NAME is refused at creation as `unsupported WHAT', before any event,
/// where the oracle constructs it.
fn refused_at_creation(name: &str, what: &str) {
    let (ours, cl) = traces(name);
    assert!(cl.starts_with("> init\n= ok\n"), "{name}: the oracle runs it (its trace's witness)");
    assert_eq!(ours, format!("> init\n= unsupported {what}\n"), "{name}: refused at creation, by name");
    match FormModel::new(&read(&format!("refusals/cl/{name}.form.xml")), &read(&format!("refusals/cl/{name}.ir.xml"))) {
        Err((Halt::Unsupported { what: w, .. }, None)) => assert_eq!(w, what),
        Err((h, Some(fm))) => panic!("{name}: {h:?} only after a model was made, its events {:?}", fm.st.borrow().trace),
        Err((h, None)) => panic!("{name}: refused otherwise: {h:?}"),
        Ok(_) => panic!("{name}: constructed"),
    }
}

#[test]
fn a_models_inline_schema_is_refused_at_creation() {
    refused_at_creation("r-schema-inline", "a model's XML Schema");
}

#[test]
fn a_models_schema_attribute_is_refused_at_creation() {
    refused_at_creation("r-schema-attribute", "a model's XML Schema");
}

#[test]
fn an_attribute_value_template_is_refused_at_creation() {
    refused_at_creation("r-avt", "attribute value templates");
}

#[test]
fn the_xpath_1_0_compatibility_profile_is_refused_at_creation() {
    let (source, ir) = (read("cl/xf3-01-one-batch.form.xml"), read("cl/xf3-01-one-batch.ir.xml"));
    match FormModel::new_with(&source, &ir, HostOptions { profile: Profile::XPath10Compat, ..HostOptions::default() }) {
        Err((Halt::Unsupported { what, .. }, None)) => assert_eq!(what, "the XPath 1.0 compatibility profile"),
        Err((h, _)) => panic!("refused otherwise: {h:?}"),
        Ok(_) => panic!("the XPath 1.0 compatibility profile was accepted"),
    }
    assert!(FormModel::new_with(&source, &ir, HostOptions { profile: Profile::XPath31, ..HostOptions::default() }).is_ok(), "XPath 3.1, the device engines' profile");
}

/// The refusals the replay holds, where both runtimes agree, named here so
/// each of stage 1's is pinned in one place.
#[test]
fn src_resource_and_submission_are_the_oracles() {
    for (script, line) in [("xf1-04-link-exception", "= fatal xforms-link-exception"), ("x-15-instance-resource", "= fatal xforms-link-exception"), ("x-16-submission", "= unsupported submission")] {
        let ours = weft_xforms::trace::run_script(&read(&format!("cl/{script}.form.xml")), &read(&format!("cl/{script}.ir.xml")), &read(&format!("scripts/{script}.script")));
        assert!(ours.lines().any(|l| l == line), "{script}: {line}");
        assert_eq!(ours, read(&format!("cl/{script}.trace")), "{script}: the oracle's trace");
    }
    let ours = weft_xforms::trace::run_script(&read("cl/x-16-submission.form.xml"), &read("cl/x-16-submission.ir.xml"), &read("scripts/x-16-submission.script"));
    assert_eq!(ours.lines().filter(|l| *l == "= unsupported submission").count(), 2, "a send action and a submit control");
}
