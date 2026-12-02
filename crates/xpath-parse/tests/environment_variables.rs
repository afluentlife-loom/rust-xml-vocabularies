//! cl plan-0249 (David's decision 409): the export header's
//! "environment-variables" (cl plan-0231, decision 375: the constant the CL
//! driver binds as FN::*ENVIRONMENT-VARIABLES* for every case) is read into
//! each case's dynamic context, so fn:environment-variable and
//! fn:available-environment-variables answer what the CL engine's run
//! answers. Until then the member was passed by (cl plan-0234, decision
//! 373) and both functions answered () — which no corpus verdict shows:
//! environment-variable-005..007 and the fn-available-environment-variables
//! cases are written to pass with no variable (`empty($all) or ...'), so
//! these cells are the read's only witness. A call with constant arguments
//! is not folded into the plan (FnSpec::is_dynamic): folded, it answered ()
//! whatever the header carried.
use xpath_ir::export::Export;
use xpath_ir::ir::Case;
use xpath_ir::json::Json;
use xpath_ir::judge::{run_case_in, Suite, Verdict};
use weft_xpath_parse::{statics, wire};

const VARIABLES: &str = r#""environment-variables":{"QTTEST":"42","QTTEST2":"other","QTTESTEMPTY":""},"#;

fn file(header: &str) -> String {
    format!("{{\"format\":\"qt3-ir-cases\",\n\"version\":3,\n\"subset\":\"pin\",\n\"corpus\":\"qt3tests-pin\",\n\"virtual-root\":\"file:///qt3tests/\",\n\"excluded\":[],\n{header}\n\"documents\":{{\n}},\n\"environments\":{{\n}},\n\"cases\":[\n]}}\n")
}

/// A case of `fn/environment-variable' whose body is TEXT read by this
/// crate, judged against the string VALUE in SUITE.
fn judged(suite: &Suite, text: &str, value: &str) -> Verdict {
    let ir = wire(text, &statics(&[], "")).unwrap_or_else(|u| panic!("untranslatable {}: {text}", u.0));
    let row = Json::Obj(vec![
        ("name".into(), Json::Str("environment-variable-pin".into())),
        ("set".into(), Json::Str("fn/environment-variable".into())),
        ("expr".into(), Json::Str(text.into())),
        ("env".into(), Json::Null),
        ("base".into(), Json::Str("file:///qt3tests/fn/environment-variable.xml".into())),
        ("xpath10".into(), Json::Bool(false)),
        ("default-collation".into(), Json::Null),
        ("ir".into(), ir),
        ("expect".into(), Json::Obj(vec![("kind".into(), Json::Str("string-value".into())), ("value".into(), Json::Str(value.into()))])),
    ]);
    run_case_in(suite, &Case::decode(&row).expect("the pin's row decodes"))
}

const CELLS: &[(&str, &str, &str)] = &[
    ("string-join(available-environment-variables(), ' ')", "QTTEST QTTEST2 QTTESTEMPTY", ""),
    ("concat('[', environment-variable('QTTEST'), ']')", "[42]", "[]"),
    ("concat('[', environment-variable('QTTESTEMPTY'), ']', exists(environment-variable('QTTESTEMPTY')))", "[]true", "[]false"),
    ("concat('[', environment-variable('PATH'), ']')", "[]", "[]"),
    ("concat('[', function-lookup(QName('http://www.w3.org/2005/xpath-functions', 'environment-variable'), 1)('QTTEST2'), ']')", "[other]", "[]"),
    // environment-variable-005's second arm, alone
    (r#"string(fn:available-environment-variables() = "QTTEST" and fn:environment-variable("QTTEST") eq "42")"#, "true", "false"),
];

#[test]
fn the_header_member_is_read_in_its_order() {
    let suite = Suite::of(&Export::parse(&file(VARIABLES)).unwrap()).unwrap();
    assert_eq!(suite.environment_variables, [("QTTEST", "42"), ("QTTEST2", "other"), ("QTTESTEMPTY", "")].map(|(n, v)| (n.to_string(), v.to_string())));
    assert!(Suite::of(&Export::parse(&file("")).unwrap()).unwrap().environment_variables.is_empty());
}

#[test]
fn a_case_answers_the_runs_variables_and_no_call_is_folded() {
    let suite = Suite::of(&Export::parse(&file(VARIABLES)).unwrap()).unwrap();
    for (text, right, _) in CELLS {
        assert_eq!(judged(&suite, text, right), Verdict::Pass, "{text} under the header's variables");
    }
}

#[test]
fn an_export_without_the_member_exposes_none() {
    let suite = Suite::of(&Export::parse(&file("")).unwrap()).unwrap();
    for (text, _, none) in CELLS {
        assert_eq!(judged(&suite, text, none), Verdict::Pass, "{text} with no variable");
    }
}

#[test]
fn the_carried_universe_carries_the_runs_variables() {
    let text = xquery_parser::host::read_text(concat!(env!("CARGO_MANIFEST_DIR"), "/../xpath-ir/tests/data/qt3-universe.json")).unwrap();
    assert!(text.contains(&format!("\n{VARIABLES}\n")), "the header line, cl plan-0231's");
}
