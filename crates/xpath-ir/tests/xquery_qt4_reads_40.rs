//! cl plan-0346 (David's decision 565; cl plan-0341's R3): the XQuery run
//! reads a qt4tests case as XQuery 4.0, the language it is written in. The
//! suite's flag (Suite::xp40, the export header's corpus) reaches the three
//! places a 4.0 reading sets — the reader's v40 (its character rule), the
//! static context and the dynamic context — and an imported module's
//! reading; cleared (examples/xquery --as-31, the band qt4-as-31) the same
//! case is read as 3.1, as every qt4 case was before. A qt3tests export
//! never sets it. The expectations are the CL engine's own answers under
//! :4.0 and :3.1 (cl plan-0341/s1-engine.tsv, plan-0346 S1).
use weft_xpath_ir::export::Export;
use weft_xpath_ir::json::Json;
use weft_xpath_ir::judge::Verdict;
use weft_xpath_ir::xquery::{run_row, XqSuite};

/// A version-4 XQuery export from CORPUS with one row whose text is QUERY
/// and whose expectation is KIND (`true' or `false').
fn file(corpus: &str, query: &str, kind: &str) -> String {
    let row = Json::Obj(vec![
        ("name".into(), Json::Str("qt4-reads-40-pin".into())),
        ("set".into(), Json::Str("misc/plan-0346".into())),
        ("expr".into(), Json::Str(query.into())),
        ("env".into(), Json::Null),
        ("base".into(), Json::Str("file:///qt3tests/misc/plan-0346.xml".into())),
        ("xpath10".into(), Json::Bool(false)),
        ("default-collation".into(), Json::Null),
        ("ir".into(), Json::Null),
        ("expect".into(), Json::Obj(vec![("kind".into(), Json::Str(kind.into()))])),
    ]);
    let mut text = String::new();
    row.write(&mut text);
    format!("{{\"format\":\"qt3-xquery-cases\",\n\"version\":4,\n\"subset\":\"xquery\",\n\"corpus\":\"{corpus}\",\n\"virtual-root\":\"file:///qt3tests/\",\n\"grammars\":[\"xquery-grammar-31.json\",\"xquery-grammar-40.json\"],\n\"documents\":{{\n}},\n\"environments\":{{\n}},\n\"cases\":[\n{text}\n]}}\n")
}

/// The row's verdict, the suite's flag cleared when AS_31 (--as-31).
fn run(corpus: &str, query: &str, kind: &str, as_31: bool) -> &'static str {
    let text = file(corpus, query, kind);
    let v = weft_xpath_ir::parse::on_stack(weft_xpath_ir::parse::STACK, || {
        let export = Export::parse(&text).expect("the export decodes");
        let mut xs = XqSuite::of(&export).expect("its suite decodes");
        if as_31 {
            xs.suite.xp40 = false;
        }
        run_row(&xs, &export.cases[0]).0
    })
    .unwrap();
    match v {
        Verdict::Pass => "pass",
        Verdict::Fail(_) => "fail",
        Verdict::NotYet { .. } => "not-yet",
    }
}

/// Each cell: the query, its expectation, and the verdict read as 4.0 (a
/// qt4tests export), read as 3.1 (the same export --as-31) and from a
/// qt3tests export.
const CELLS: &[(&str, &str, &str, &str, &str)] = &[
    // the engine's 4.0 value comparison is exact (cl plan-0341's C): false
    // under :4.0, true under :3.1
    ("0.1e0 eq 0.1", "false", "pass", "fail", "fail"),
    // an F&O 4.0 function: is-NaN is in the 4.0 static context alone
    ("is-NaN(xs:double('NaN'))", "true", "pass", "fail", "fail"),
    // XQuery 4.0 takes XML 1.1's rules for raw characters: a raw C1
    // control is XPST0003 there (FN::QUERY-TEXT-CHAR-P), a value under 3.1
    ("string-length('a\u{80}b') eq 3", "true", "fail", "pass", "pass"),
    // what the two readings share
    ("1 + 1 eq 2", "true", "pass", "pass", "pass"),
];

#[test]
fn a_qt4tests_case_is_read_as_4_0_and_as_3_1_when_told() {
    let mut wrong = Vec::new();
    for &(query, kind, v40, as_31, qt3) in CELLS {
        let got = (run("qt4tests-pin", query, kind, false), run("qt4tests-pin", query, kind, true), run("qt3tests-pin", query, kind, false));
        if got != (v40, as_31, qt3) {
            wrong.push(format!("{query}: {got:?}, want {:?}", (v40, as_31, qt3)));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
