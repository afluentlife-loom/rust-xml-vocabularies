//! cl plan-0500 (decision 811; cl plan-0490 F3, R3): the XQuery run reads a
//! row in the order the CL driver's EVAL-QT3-XQUERY-CASE and Swift's harness
//! read it. A row's `unsupported' is read BEFORE its text: the export says
//! the row is not judged here, so neither a step nor `expr' is read. A
//! static error the reader wrote is judged BEFORE the row's environment is
//! loaded, as the CL driver parses each query before it binds the case's
//! schemas. Until then the reader's refusal of the text came before the
//! export's `unsupported' (4 rows, assert-deep-eq read as `copy modify'),
//! and a schema environment's not yet before a static error (36 rows of the
//! revalidation sets; revalidate-vallax-ins-003's XUST0026), and the two
//! ports differed on those 40 rows of the 1,510.

use weft_xpath_ir::export::Export;
use weft_xpath_ir::json::Json;
use weft_xpath_ir::judge::Verdict;
use weft_xpath_ir::xquery::{run_row, XqSuite};

/// One row of the update export's form: its STEPS, EXPR, EXPECT, ENV (a key
/// of the export's environments) and UNSUPPORTED.
fn row(name: &str, steps: &[&str], expr: &str, expect: Json, env: Option<&str>, unsupported: Option<&str>) -> Json {
    let mut m = vec![
        ("name".into(), Json::Str(name.into())),
        ("set".into(), Json::Str("upd/X".into())),
        ("expr".into(), Json::Str(expr.into())),
        ("env".into(), env.map_or(Json::Null, |e| Json::Str(e.into()))),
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
    if let Some(u) = unsupported {
        m.push(("unsupported".into(), Json::Str(u.into())));
    }
    Json::Obj(m)
}

fn kind(k: &str) -> Json {
    Json::Obj(vec![("kind".into(), Json::Str(k.into()))])
}

fn error(code: &str) -> Json {
    Json::Obj(vec![("kind".into(), Json::Str("error".into())), ("value".into(), Json::Str(code.into()))])
}

/// An environment the run cannot load: a schema (the revalidation sets'
/// books.xsd), as EXPORT-XQUF-CASES writes it.
const SCHEMA_ENV: &str = r#""schema":{"namespaces":[],"sources":[],"params":[],"context-item":null,"resources":[],"collections":[],"decimal-formats":[],"collations":[],"static-base-uri":null,"unmodelled":["schema"]}"#;

/// The update export (version 2, EXPORT-XQUF-CASES' layout) over ROWS.
fn verdicts(rows: &[Json]) -> Vec<Verdict> {
    let cases: Vec<String> = rows.iter().map(Json::to_text).collect();
    let text = format!("{{\"format\":\"xquf-cases\",\n\"version\":2,\n\"subset\":\"xquf\",\n\"pul-format\":{{\"format\":\"xquf-pul\",\"version\":2}},\n\"corpus\":\"qt4tests-pin\",\n\"virtual-root\":\"file:///qt4tests/\",\n\"documents\":{{\n}},\n\"environments\":{{\n{SCHEMA_ENV}\n}},\n\"cases\":[\n{}\n],\n\"pin-cells\":[\n]}}\n", cases.join(",\n"));
    weft_xpath_ir::parse::on_stack(weft_xpath_ir::parse::STACK, || {
        let export = Export::parse(&text).expect("the update export is admitted");
        let xs = XqSuite::of(&export).expect("its suite decodes");
        export.cases.iter().map(|c| run_row(&xs, c).0).collect()
    })
    .unwrap()
}

fn not_yet(v: &Verdict, bucket: &str, key: &str) -> bool {
    matches!(v, Verdict::NotYet { bucket: b, key: k } if b == bucket && k.starts_with(key))
}

#[test]
fn a_rows_unsupported_is_read_before_its_text() {
    let v = verdicts(&[
        // applyUpdates-030's shape: a copy modify the reader refuses by name,
        // an assertion the export does not carry
        row("unsupported-copy", &[], "copy $c := <a/> modify () return $c", kind("true"), None, Some("assert: assert-deep-eq")),
        // a step the reader refuses: not read either
        row("unsupported-step", &["insert node <new/> into <r/>"], "1 eq 1", kind("true"), None, Some("assert: assert-deep-eq")),
        // a text that would pass: still the export's not yet
        row("unsupported-plain", &[], "1 eq 1", kind("true"), None, Some("assert: assert-deep-eq")),
        // the control: no `unsupported', the text judged (cl plan-0573: the
        // rename the copy modify holds evaluated, refused by its name until)
        row("copy", &[], "copy $c := <a/> modify rename node $c as 'q' return $c instance of element(q)", kind("true"), None, None),
    ]);
    for w in &v[..3] {
        assert!(not_yet(w, "export", "assert: assert-deep-eq"), "{w:?}");
    }
    assert!(matches!(v[3], Verdict::Pass), "{:?}", v[3]);
}

#[test]
fn a_readers_static_error_is_judged_before_the_environment() {
    let v = verdicts(&[
        // revalidate-vallax-ins-003's shape: a static error the reader
        // writes, which the row admits, under an environment holding a
        // schema — XUST0003 (two declarations), the reader's XUST0026 retired
        // (cl plan-0520, decision 851)
        row("static-wanted", &[], "declare revalidation lax; declare revalidation lax; 1", error("XUST0003"), Some("schema"), None),
        // the same error in a step decides the row
        row("static-step", &["declare revalidation strict; declare revalidation strict; 1"], "1", error("XUST0003"), Some("schema"), None),
        // a static error the row does not want: a failure, not a not yet
        row("static-unwanted", &[], "declare revalidation strict; declare revalidation strict; 1", kind("true"), Some("schema"), None),
        // a syntax error likewise
        row("syntax", &[], "1 +", error("XPST0003"), Some("schema"), None),
        // the control: a text that reads, the environment's not yet
        row("reads", &[], "1 eq 1", kind("true"), Some("schema"), None),
    ]);
    assert!(matches!(v[0], Verdict::Pass), "{:?}", v[0]);
    assert!(matches!(v[1], Verdict::Pass), "{:?}", v[1]);
    assert!(matches!(&v[2], Verdict::Fail(m) if m.contains("XUST0003")), "{:?}", v[2]);
    assert!(matches!(v[3], Verdict::Pass), "{:?}", v[3]);
    assert!(not_yet(&v[4], "environment", "schema"), "{:?}", v[4]);
}
