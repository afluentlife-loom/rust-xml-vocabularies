//! cl plan-0490 (decision 791): the XQuery run and the parity tool read
//! the update export under its own header (format `xquf-cases' version 1,
//! cl plan-0443), run EVERY step of a row before its `expr' (each its own
//! query; a step refused decides the row by its name, a step's error is
//! the row's, as the CL driver's EVAL-QT3-XQUERY-CASE runs them), and name
//! a row not yet by what its text holds, never by its set. Until then the
//! runner refused the header, read `expr' alone over sources no step had
//! touched (cl plan-0477: 13 false passes in Swift, the same rows here
//! once the set rule was lifted), and named every upd/ row `xquf-eval'.

use weft_xpath_ir::export::Export;
use weft_xpath_ir::ir::Case;
use weft_xpath_ir::json::{self, Json};
use weft_xpath_ir::judge::{decode_not_yet, Verdict};
use weft_xpath_ir::parse::parity::{xquery_rows, Outcome};
use weft_xpath_ir::xquery::{run_row, XqSuite};

/// One row of the update export's form: SET, its STEPS, its EXPR and EXPECT.
fn row(name: &str, set: &str, steps: &[&str], expr: &str, expect: Json) -> Json {
    let mut m = vec![
        ("name".into(), Json::Str(name.into())),
        ("set".into(), Json::Str(set.into())),
        ("expr".into(), Json::Str(expr.into())),
        ("env".into(), Json::Null),
        ("base".into(), Json::Str("file:///qt4tests/upd/pin.xml".into())),
        ("xpath10".into(), Json::Bool(false)),
        ("default-collation".into(), Json::Null),
        ("ir".into(), Json::Null),
        ("expect".into(), expect),
        ("verdict".into(), Json::Str("pass".into())),
    ];
    if !steps.is_empty() {
        m.push(("steps".into(), Json::Arr(steps.iter().map(|s| Json::Str(s.to_string())).collect())));
    }
    Json::Obj(m)
}

fn kind(k: &str) -> Json {
    Json::Obj(vec![("kind".into(), Json::Str(k.into()))])
}

fn error(code: &str) -> Json {
    Json::Obj(vec![("kind".into(), Json::Str("error".into())), ("value".into(), Json::Str(code.into()))])
}

/// The update export's header (EXPORT-XQUF-CASES' layout) over ROWS.
fn file(rows: &[Json]) -> String {
    let cases: Vec<String> = rows.iter().map(Json::to_text).collect();
    format!("{{\"format\":\"xquf-cases\",\n\"version\":1,\n\"subset\":\"xquf\",\n\"pul-format\":{{\"format\":\"xquf-pul\",\"version\":2}},\n\"corpus\":\"qt4tests-pin\",\n\"virtual-root\":\"file:///qt4tests/\",\n\"documents\":{{\n}},\n\"environments\":{{\n}},\n\"cases\":[\n{}\n],\n\"pin-cells\":[\n]}}\n", cases.join(",\n"))
}

fn verdicts(rows: &[Json]) -> Vec<Verdict> {
    let text = file(rows);
    weft_xpath_ir::parse::on_stack(weft_xpath_ir::parse::STACK, || {
        let export = Export::parse(&text).expect("the update export's header is admitted");
        assert_eq!(export.version, 4, "its rows are the XQuery form's version 4");
        let xs = XqSuite::of(&export).expect("its suite decodes");
        export.cases.iter().map(|c| run_row(&xs, c).0).collect()
    })
    .unwrap()
}

fn not_yet(v: &Verdict, bucket: &str, key: &str) -> bool {
    matches!(v, Verdict::NotYet { bucket: b, key: k } if b == bucket && k.starts_with(key))
}

#[test]
fn the_header_is_admitted() {
    let text = file(&[row("a", "upd/X", &[], "1 eq 1", kind("true"))]);
    let export = Export::parse(&text).unwrap();
    assert_eq!(export.version, 4);
    assert!(export.header.iter().any(|(k, v)| k == "format" && v.as_str() == Some("xquf-cases")), "its header kept as read");
    assert!(export.after.iter().any(|(_, k, _)| k == "pin-cells"), "pin-cells kept, passed by");
    // another format at version 1 is still refused
    assert!(Export::parse(&text.replacen("xquf-cases", "qt3-xquery-cases", 1)).is_err());
}

#[test]
fn every_step_runs_before_the_judged_query() {
    let v = verdicts(&[
        // the false pass plan-0477 found: an updating step, a read-back that
        // holds over the untouched source — the step evaluated (cl plan-0573:
        // refused by its name until): a constructed tree's edit, then the read
        row("updating-step", "upd/X", &["insert node <new/> into <r/>"], "1 eq 1", kind("true")),
        // a second step, the first having run: a parentless node's delete
        // is no primitive (XQUF 3.0 §5.2)
        row("second-step", "upd/X", &["1", "delete node <a/>"], "1 eq 1", kind("true")),
        // a step's error is the row's, judged against its expectation
        row("step-error", "upd/X", &["error(xs:QName('err:FOER0000'))"], "1 eq 1", error("FOER0000")),
        row("step-error-unwanted", "upd/X", &["error(xs:QName('err:FOER0000'))"], "1 eq 1", kind("true")),
        // a step that runs, then the judged query
        row("plain-step", "upd/X", &["1 + 1"], "1 eq 1", kind("true")),
    ]);
    assert!(matches!(v[0], Verdict::Pass), "{:?}", v[0]);
    assert!(matches!(v[1], Verdict::Pass), "{:?}", v[1]);
    assert!(matches!(v[2], Verdict::Pass), "{:?}", v[2]);
    assert!(matches!(v[3], Verdict::Fail(_)), "{:?}", v[3]);
    assert!(matches!(v[4], Verdict::Pass), "{:?}", v[4]);
}

#[test]
fn a_row_is_not_yet_by_its_expression_not_its_set() {
    let v = verdicts(&[
        row("plain", "upd/X", &[], "1 eq 1", kind("true")),
        // cl plan-0573: the rename a copy modify holds evaluated
        row("copy", "upd/X", &[], "copy $c := <a/> modify rename node $c as 'q' return $c instance of element(q)", kind("true")),
        row("put", "upd/X", &[], "fn:put(<a/>, 'x.xml')", kind("true")),
        row("elsewhere", "misc/X", &[], "rename node <a/> as 'b'", kind("true")),
    ]);
    assert!(matches!(v[0], Verdict::Pass), "{:?}", v[0]);
    assert!(matches!(v[1], Verdict::Pass), "{:?}", v[1]);
    // cl plan-0573: fn:put evaluated, and no writer granted here (a row of no
    // update export): refused by name as the device refuses it
    assert!(not_yet(&v[2], "xquf-put-ungranted", "xquf-put-ungranted"), "{:?}", v[2]);
    // a rename outside the facility's sets: evaluated as anywhere, the
    // target a parentless constructed element
    assert!(matches!(v[3], Verdict::Fail(_)), "{:?}", v[3]);
    // the IR route: an xquf- head the port does not know is not yet by that
    // head, not a bare decode (cl plan-0573: every head the reader writes is
    // known since; CL's own try-clause head, which no reader writes, is not)
    let j = json::parse(r#"{"name":"x","set":"upd/X","expr":"delete node .","ir":{"h":"xquf-try-clause","a":[]},"expect":{"kind":"true"}}"#).unwrap();
    let e = Case::decode(&j).unwrap_err();
    assert!(not_yet(&decode_not_yet(&e), "xquf-eval", "xquf-try-clause"), "{e:?}");
}

#[test]
fn the_parity_tool_reads_every_step() {
    let mut with_ir = row("read-back", "upd/X", &["insert node <new/> into <r/>"], "1", kind("true"));
    if let Json::Obj(m) = &mut with_ir {
        for (k, v) in m.iter_mut() {
            if k == "ir" {
                *v = json::parse(r#"{"h":"literal","a":[1]}"#).unwrap();
            }
        }
    }
    let mut refused = row("refused", "upd/X", &[], "rename node <a/> as 'b'", kind("true"));
    if let Json::Obj(m) = &mut refused {
        for (k, v) in m.iter_mut() {
            if k == "ir" {
                *v = json::parse(r#"{"h":"xquf-rename","a":[]}"#).unwrap();
            }
        }
    }
    let doc = json::parse(&file(&[with_ir, refused])).unwrap();
    let rows = xquery_rows(&doc);
    // cl plan-0573: every step read (an insert refused by its name until),
    // so the row's expression is compared; a rename's IR is CL's head with
    // its operands, which the hand-written oracle lacks
    assert!(!matches!(&rows[0].outcome, Outcome::Refused(_)), "{:?}", rows[0].outcome);
    assert!(matches!(&rows[1].outcome, Outcome::Differs(d) if d.contains("xquf-rename")), "{:?}", rows[1].outcome);
}

/// cl plan-0573: every query of an update row (one with `updates') is
/// evaluated with a pending update list in force, as the CL engine
/// evaluates each in a snapshot of its own while the facility is on —
/// a query the category walker calls simple among them: its dynamic call
/// of an updating inline function is XUDY0038 (XQUF 3.0 §7.11).
#[test]
fn an_update_rows_simple_query_has_a_list_in_force() {
    let mut r = row("simple", "upd/X", &[], "let $f := function ($n) { delete node $n } return $f(<a><b/></a>/b)", error("XUDY0038"));
    if let Json::Obj(m) = &mut r {
        m.push(("updates".into(), Json::Arr(vec![])));
        m.push(("after".into(), Json::Arr(vec![])));
    }
    let v = verdicts(&[r]);
    assert!(matches!(v[0], Verdict::Pass), "{:?}", v[0]);
}
