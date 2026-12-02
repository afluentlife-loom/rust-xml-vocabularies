//! cl plan-0336 (decision 533, cl plan-0325's R2): a host asks for XPath
//! 4.0 for a form's expressions ([`HostOptions`]'s language_version), the
//! default 3.1 — xpath-ffi's choice (its tests/language_version.rs), on the
//! form: every expression the FormModel reads (its binds, its actions, a
//! host's probe) is read under it. What the planner does not evaluate of a
//! 4.0 reading is the halt for a form the engine does not have.

use std::path::PathBuf;
use weft_xforms::eval::XItem;
use weft_xforms::model::HostOptions;
use weft_xforms::{FormModel, Generation, Halt};

fn make(language_version: Generation) -> FormModel {
    let read = |e: &str| xdm::host::read_text(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("../../corpus/xforms/cl/x-11-rebind-same-states.{e}"))).unwrap();
    FormModel::new_with(&read("form.xml"), &read("ir.xml"), HostOptions { language_version, ..HostOptions::default() }).unwrap_or_else(|(h, _)| panic!("{h:?}"))
}

fn string(fm: &FormModel, expr: &str) -> String {
    match fm.form_model_eval(expr) {
        Ok(v) => match v.as_slice() {
            [XItem::Atom(a)] => a.string_value(),
            other => panic!("{expr}: {other:?}"),
        },
        Err(h) => panic!("{expr}: {h:?}"),
    }
}

#[test]
fn the_default_is_xpath_3_1() {
    assert_eq!(HostOptions::default().language_version, Generation::Xpath31);
    let fm = make(Generation::Xpath31);
    for text in ["0x1F + 1", "fn($x) { $x + 1 }(2)", "string(element #a { 'x' })"] {
        assert!(matches!(fm.form_model_eval(text), Err(Halt::Probe { .. })), "{text}, unreadable under 3.1");
    }
    assert_eq!(string(&fm, "string(d:item[1]/@v)"), "a");
}

#[test]
fn xpath_4_0_asked_for_reads_the_forms_expressions_as_the_engine_does() {
    let fm = make(Generation::Xpath40);
    for (text, value) in [("0x1F + 1", "32"), ("fn($x) { $x + 1 }(2)", "3"), ("string(element #a { 'x' })", "x"), ("count(d:item[1]/following-sibling-or-self::*)", "2"), ("fn { . + 1 }(2)", "3"), ("substring('abcde', start := 2)", "bcde"), ("local-name-from-QName(#xs:integer)", "integer"), ("foot((1, 2, 3))", "3")] {
        assert_eq!(string(&fm, text), value, "{text}");
    }
    assert_eq!(string(&fm, "string(d:item[1]/@v)"), "a", "3.1 text as under 3.1");
    // xpath-ir's xp40 with it: the implicit casting table (XPTY0004 under 3.1)
    assert_eq!(string(&fm, "function($x as xs:decimal) { $x }(1.5e0)"), "1.5");
    // the XForms functions are claimed under 4.0 as under 3.1
    assert_eq!(string(&fm, "count-non-empty(d:item/@v) + 0x0"), string(&make(Generation::Xpath31), "count-non-empty(d:item/@v)"));
}

#[test]
fn what_the_planner_lacks_is_unsupported_by_name() {
    let fm = make(Generation::Xpath40);
    // F&O 4.0's fn:op has no kernel body yet (cl plan-0353's residue; the
    // engine's 4.0 value 3) — fn:round#3, the example until cl plan-0353
    // G1 gave it a body
    for (text, lacks) in [("op('+')(1, 2)", "missing function: fn:op#1")] {
        match fm.form_model_eval(text) {
            Err(Halt::Unsupported { detail, .. }) => assert!(detail.ends_with(lacks), "{text}: {detail}"),
            other => panic!("{text}: {:?}", other.map(|v| v.len())),
        }
    }
}
