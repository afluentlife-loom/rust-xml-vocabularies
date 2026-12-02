//! cl plan-0368 (decision 613): every row of a qt4tests set under upd/ and
//! every call of fn:put had one cause, `xquf', in each runner (the XQuery
//! run's run_module, the differential's run_case_in) — whatever its text
//! would otherwise meet first (an updating expression XPST0003 in the
//! reader, fn:put XPST0017, as cl plan-0366 S1 found them). cl plan-0444
//! (decision 717(b)) makes that cause cl plan-0433 F1's three: the receiver
//! is built (src/pul.rs, behind `xquf'), no cause; an upd/ row is not yet
//! for the evaluator, `xquf-eval'; fn:put is refused, `xquf-put-ungranted',
//! where the host has granted no storage. The qt4tests export at cl
//! plan-0368's base holds no upd/ row (it is the XPath route's universe),
//! so no band moved; the rule names them when an export does. cl plan-0490
//! (decision 791) makes it a rule on the EXPRESSION: the reader reads the
//! facility's grammar and refuses each updating form by its name, and an
//! upd/ row holding none is judged (tests/xquf_runner_0490.rs).

use weft_xpath_ir::export::Export;
use weft_xpath_ir::json::Json;
use weft_xpath_ir::ir::Case;
use weft_xpath_ir::judge::{run_case, Verdict};
use weft_xpath_ir::xquery::{evaluate_text_message, run_row, XqSuite};

const EVAL: &str = "xquf-eval: the XQuery Update Facility's evaluator, which this port has not built (its receiver is: src/pul.rs; cl plan-0444)";
const PUT: &str = "xquf-put-ungranted: fn:put stores a document, and the host has granted no storage (cl plan-0433 F3, plan-0444)";

/// A version-4 XQuery export with one row of SET whose text is QUERY.
fn file(set: &str, query: &str) -> String {
    let row = Json::Obj(vec![
        ("name".into(), Json::Str("xquf-pin".into())),
        ("set".into(), Json::Str(set.into())),
        ("expr".into(), Json::Str(query.into())),
        ("env".into(), Json::Null),
        ("base".into(), Json::Str("file:///qt4tests/upd/pin.xml".into())),
        ("xpath10".into(), Json::Bool(false)),
        ("default-collation".into(), Json::Null),
        ("ir".into(), Json::Null),
        ("expect".into(), Json::Obj(vec![("kind".into(), Json::Str("true".into()))])),
    ]);
    let mut text = String::new();
    row.write(&mut text);
    format!("{{\"format\":\"qt3-xquery-cases\",\n\"version\":4,\n\"subset\":\"xquery\",\n\"corpus\":\"qt4tests-pin\",\n\"virtual-root\":\"file:///qt4tests/\",\n\"grammars\":[\"xquery-grammar-31.json\",\"xquery-grammar-40.json\"],\n\"documents\":{{\n}},\n\"environments\":{{\n}},\n\"cases\":[\n{text}\n]}}\n")
}

fn xquery_row(set: &str, query: &str) -> Verdict {
    let text = file(set, query);
    weft_xpath_ir::parse::on_stack(weft_xpath_ir::parse::STACK, || {
        let export = Export::parse(&text).expect("the export decodes");
        let xs = XqSuite::of(&export).expect("its suite decodes");
        run_row(&xs, &export.cases[0]).0
    })
    .unwrap()
}

/// Not yet `xquf-eval' for the form named FORM (cl plan-0490: the
/// expression rule; until then one key for every upd/ row, EVAL).
fn is_xquf(v: &Verdict, form: &str) -> bool {
    matches!(v, Verdict::NotYet { bucket, key } if bucket == "xquf-eval" && key.starts_with(form))
}

#[test]
fn an_upd_row_is_not_yet_for_the_evaluator() {
    // cl plan-0490 (decision 791): the rule is on the EXPRESSION, not the
    // set. An updating expression in an upd/ set is not yet by its form's
    // name; a non-updating one is judged; fn:put is refused ungranted.
    let v = xquery_row("upd/InsertExpressions", "insert node <a/> into <b/>");
    assert!(is_xquf(&v, "insert"), "{v:?}");
    assert!(matches!(xquery_row("upd/InsertExpressions", "1 eq 1"), Verdict::Pass));
    let v = xquery_row("upd/InsertExpressions", "fn:put(<a/>, 'x.xml')");
    assert!(matches!(&v, Verdict::NotYet { bucket, key } if format!("not yet: {bucket}: {key}") == format!("not yet: {PUT}")), "{v:?}");
    // the same text in another set: the same verdict
    assert!(matches!(xquery_row("misc/pin", "1 eq 1"), Verdict::Pass));
    assert!(is_xquf(&xquery_row("misc/pin", "delete node <a/>"), "delete"));
    // the differential's runner reads no set rule either: a case with no IR
    let case = Case { name: "xquf-pin".into(), set: "upd/applyUpdates".into(), expr: "1".into(), ir: None, expect: None, v2: None };
    assert!(!is_xquf(&run_case(&case), ""), "{:?}", run_case(&case));
    let _ = EVAL;
}

#[test]
fn fn_put_is_refused_ungranted() {
    for v40 in [false, true] {
        let got = evaluate_text_message("fn:put(<a/>, 'x.xml')", v40).unwrap_err();
        assert_eq!(got, format!("not yet: {PUT}"), "v40 {v40}");
        let got = evaluate_text_message("put(<a/>, 'x.xml', map{})", v40).unwrap_err();
        assert_eq!(got, format!("not yet: {PUT}"), "v40 {v40}");
    }
    // fn:put's name at another arity is no function
    assert!(evaluate_text_message("fn:put(<a/>)", true).unwrap_err().starts_with("XPST0017"));
}
