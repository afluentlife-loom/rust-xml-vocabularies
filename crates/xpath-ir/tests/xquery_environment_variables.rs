//! cl plan-0320 (David's decision 513; cl plan-0307's R4): the version-4
//! XQuery export (qt3-xquery-cases.json) carries the header's
//! "environment-variables" since cl plan-0307 (decision 475: the constant
//! the CL driver binds as FN::*ENVIRONMENT-VARIABLES* for every case, by the
//! one writer the version-3 files use). Export::parse passes a header member
//! it does not know by in a version-4 file as in a version-3 one (cl
//! plan-0234), and the XQuery run reads the variables through the suite it
//! shares with the XPath run (cl plan-0249): a row's dynamic context holds
//! them in its main module, a declared function's body and a global
//! variable's initializer. fn-available-environment-variables-009, the
//! file's one row calling either function, is written to pass with no
//! variable, so these cells are the read's only witness.
use weft_xpath_ir::export::Export;
use weft_xpath_ir::json::Json;
use weft_xpath_ir::judge::Verdict;
use weft_xpath_ir::xquery::{run_row, XqSuite};

const VARIABLES: &str = "\"environment-variables\":{\"QTTEST\":\"42\",\"QTTEST2\":\"other\",\"QTTESTEMPTY\":\"\"},\n";
const PLANTED: &str = "\"plan-0320-planted\":{\"a\":[1,null]},\n";

/// A version-4 XQuery export as EXPORT-XQUERY-CASES writes its header, with
/// HEADER after "grammars", and one row whose text is QUERY.
fn file(header: &str, query: &str) -> String {
    let row = Json::Obj(vec![
        ("name".into(), Json::Str("xquery-environment-variable-pin".into())),
        ("set".into(), Json::Str("fn/environment-variable".into())),
        ("expr".into(), Json::Str(query.into())),
        ("env".into(), Json::Null),
        ("base".into(), Json::Str("file:///qt3tests/fn/environment-variable.xml".into())),
        ("xpath10".into(), Json::Bool(false)),
        ("default-collation".into(), Json::Null),
        ("ir".into(), Json::Null),
        ("expect".into(), Json::Obj(vec![("kind".into(), Json::Str("true".into()))])),
    ]);
    let mut text = String::new();
    row.write(&mut text);
    format!("{{\"format\":\"qt3-xquery-cases\",\n\"version\":4,\n\"subset\":\"xquery\",\n\"corpus\":\"qt3tests-pin\",\n\"virtual-root\":\"file:///qt3tests/\",\n\"grammars\":[\"xquery-grammar-31.json\",\"xquery-grammar-40.json\"],\n{header}\"documents\":{{\n}},\n\"environments\":{{\n}},\n\"cases\":[\n{text}\n]}}\n")
}

/// The file's one row run by the XQuery harness, on the parser's stack
/// (the kernel's one door: on wasm32-wasip1, which has no thread, the
/// caller's).
fn run(text: &str) -> Verdict {
    weft_xpath_ir::parse::on_stack(weft_xpath_ir::parse::STACK, || {
        let export = Export::parse(text).expect("the export decodes");
        let xs = XqSuite::of(&export).expect("its suite decodes");
        run_row(&xs, &export.cases[0]).0
    })
    .unwrap()
}

/// QUERY's string value is WANT: the query wrapped in a comparison, its
/// expectation `true'.
fn holds(header: &str, query: &str, want: &str) -> bool {
    let prolog_end = query.rfind("; ").map(|i| i + 2).unwrap_or(0);
    let wrapped = format!("{}string({}) eq '{}'", &query[..prolog_end], &query[prolog_end..], want);
    match run(&file(header, &wrapped)) {
        Verdict::Pass => true,
        Verdict::Fail(_) => false,
        other => panic!("{query}: {other:?}"),
    }
}

const CELLS: &[(&str, &str, &str)] = &[
    ("string-join(available-environment-variables(), ' ')", "QTTEST QTTEST2 QTTESTEMPTY", ""),
    ("concat('[', environment-variable('QTTEST'), ']')", "[42]", "[]"),
    ("concat('[', environment-variable('QTTESTEMPTY'), ']', exists(environment-variable('QTTESTEMPTY')))", "[]true", "[]false"),
    ("concat('[', function-lookup(QName('http://www.w3.org/2005/xpath-functions', 'environment-variable'), 1)('QTTEST2'), ']')", "[other]", "[]"),
    // the XQuery-only places a call is evaluated: a declared function's
    // body and a global variable's initializer
    ("declare function local:f() as xs:string? { environment-variable('QTTEST') }; concat('[', local:f(), ']')", "[42]", "[]"),
    ("declare variable $v := environment-variable('QTTEST2'); concat('[', $v, ']')", "[other]", "[]"),
];

#[test]
fn an_unknown_member_of_the_version_four_header_is_passed_by() {
    let planted = Export::parse(&file(&format!("{VARIABLES}{PLANTED}"), "1")).expect("a version-4 header with a member this reader does not know decodes");
    let plain = Export::parse(&file(VARIABLES, "1")).unwrap();
    assert_eq!(planted.version, 4);
    assert!(planted.header.iter().any(|(k, _)| k == "plan-0320-planted"));
    assert_eq!(planted.header.iter().filter(|(k, _)| k != "plan-0320-planted").cloned().collect::<Vec<_>>(), plain.header);
    assert_eq!(planted.cases, plain.cases);
    let suite = XqSuite::of(&planted).expect("the XQuery suite reads it").suite;
    assert_eq!(suite.environment_variables, XqSuite::of(&plain).unwrap().suite.environment_variables);
    assert!(holds(&format!("{VARIABLES}{PLANTED}"), CELLS[1].0, CELLS[1].1));
}

#[test]
fn the_xquery_header_member_is_read_in_its_order() {
    let suite = XqSuite::of(&Export::parse(&file(VARIABLES, "1")).unwrap()).unwrap().suite;
    assert_eq!(suite.environment_variables, [("QTTEST", "42"), ("QTTEST2", "other"), ("QTTESTEMPTY", "")].map(|(n, v)| (n.to_string(), v.to_string())));
    assert!(XqSuite::of(&Export::parse(&file("", "1")).unwrap()).unwrap().suite.environment_variables.is_empty());
}

#[test]
fn every_xquery_cell_answers_the_header_and_none_without_it() {
    for (query, right, empty) in CELLS {
        assert!(holds(VARIABLES, query, right), "{query}: not {right:?} with the header's variables");
        assert!(holds("", query, empty), "{query}: not {empty:?} without them");
    }
}
