//! cl plan-0603 (decision 1019; cl plan-0573's R2 and R3), each cell CL's
//! answer from a cold image of cl 71f66a69.
//!
//! R2: a constructed element's own name binds its prefix over an inherited
//! default (XDM 3.1 §6.2; XQuery 3.1 §3.9.1.3 places a nested constructor
//! with its own in-scope namespaces): fn:in-scope-prefixes and
//! fn:namespace-uri-for-prefix read the binding the name decides, as
//! fn:serialize already wrote it.
//!
//! R3: XQUF 3.0 §2.3.2 Testing for an Updating Function — while the
//! facility is on every function test carries what its updating function
//! assertion admits (`:updating-admits', CL's ANNOTATED-FUNCTION-TEST), and
//! the matcher, function coercion and the subtype relation between two
//! marked tests ask it (CL's FUNCTION-TEST-ADMITS-ITEM-P,
//! FUNCTION-COERCION-APPLIES-P, FUNCTION-TEST-SUBTYPE-P). No row of the
//! update export decides it, so each case is an update row here: read by
//! the port's own reader with the facility on, evaluated with a list in
//! force.

use weft_xpath_ir::export::Export;
use weft_xpath_ir::json::Json;
use weft_xpath_ir::judge::Verdict;
use weft_xpath_ir::xquery::{run_row, XqSuite};

fn value(text: &str) -> String {
    weft_xpath_ir::xquery::evaluate_text_message(text, false).unwrap_or_else(|e| e.split(' ').next().unwrap_or("").to_string())
}

#[test]
fn a_constructed_elements_name_binds_its_prefix() {
    let mut wrong = Vec::new();
    for (text, cl) in [
        (r#"namespace-uri-for-prefix('', <x xmlns='a'>{<y xmlns='b'/>}</x>/*)"#, "b"),
        (r#"namespace-uri-for-prefix('', <x xmlns='a'><y xmlns='b'/></x>/*)"#, "b"),
        (r#"string-join(in-scope-prefixes(<x xmlns='a'>{<y xmlns='b'/>}</x>/*), ',')"#, ",xml"),
        (r#"namespace-uri-for-prefix('p', <x xmlns:p='a'>{<p:y xmlns:p='b'/>}</x>/*)"#, "b"),
        (r#"serialize(<x xmlns='a'>{<y xmlns='b'/>}</x>)"#, r#"<x xmlns="a"><y xmlns="b"/></x>"#),
        (r#"string-join(in-scope-prefixes(<x xmlns='a'>{<y xmlns=''/>}</x>/*), ',')"#, "xml"),
        (r#"let $y := <y xmlns='b'/> return namespace-uri-for-prefix('', <x xmlns='a'>{$y}</x>/*)"#, "b"),
        (r#"namespace-uri-for-prefix('', <x xmlns='a'>{element {QName('b', 'y')} {}}</x>/*)"#, "b"),
        // an ancestor's name binds the prefix for the elements below it
        (r#"namespace-uri-for-prefix('', <x xmlns='a'>{<y xmlns='b'><p:z xmlns:p='c'/></y>}</x>/*/*)"#, "b"),
        (r#"namespace-uri-for-prefix('', <x xmlns='a'>{element {QName('b', 'y')} {element {QName('c', 'p:z')} {}}}</x>/*/*)"#, "a"),
        // an unprefixed name in no namespace: no default in scope
        (r#"string-join(in-scope-prefixes(<x xmlns='a'>{element {QName('', 'w')} {}}</x>/*), ',')"#, "xml"),
        // a computed namespace node for the default namespace (its carrier
        // named in it: QT3 nscons-003)
        (r#"string(namespace {''} {'http://saxon.sf.net/'})"#, "http://saxon.sf.net/"),
        (r#"string-join(for $n in in-scope-prefixes(<t:e xmlns:t='x'>{namespace {''} {'s'}}</t:e>) order by $n return $n, ',')"#, ",t,xml"),
    ] {
        let got = value(text);
        if got != cl {
            wrong.push(format!("{text}: {got:?}, CL {cl:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// One row of the update export's form (cl plan-0490's runner cells).
fn row(name: &str, expr: &str, expect: Json) -> Json {
    Json::Obj(vec![
        ("name".into(), Json::Str(name.into())),
        ("set".into(), Json::Str("upd/plan-0603".into())),
        ("expr".into(), Json::Str(expr.into())),
        ("env".into(), Json::Null),
        ("base".into(), Json::Str("file:///qt4tests/upd/pin.xml".into())),
        ("xpath10".into(), Json::Bool(false)),
        ("default-collation".into(), Json::Null),
        ("ir".into(), Json::Null),
        ("expect".into(), expect),
        ("verdict".into(), Json::Str("pass".into())),
        ("updates".into(), Json::Arr(vec![])),
        ("after".into(), Json::Arr(vec![])),
    ])
}

fn kind(k: &str) -> Json {
    Json::Obj(vec![("kind".into(), Json::Str(k.into()))])
}

fn error(code: &str) -> Json {
    Json::Obj(vec![("kind".into(), Json::Str("error".into())), ("value".into(), Json::Str(code.into()))])
}

fn verdicts(rows: &[Json]) -> Vec<Verdict> {
    let cases: Vec<String> = rows.iter().map(Json::to_text).collect();
    let text = format!("{{\"format\":\"xquf-cases\",\n\"version\":4,\n\"subset\":\"xquf\",\n\"pul-format\":{{\"format\":\"xquf-pul\",\"version\":3}},\n\"corpus\":\"qt4tests-pin\",\n\"virtual-root\":\"file:///qt4tests/\",\n\"documents\":{{\n}},\n\"environments\":{{\n}},\n\"cases\":[\n{}\n],\n\"pin-cells\":[\n]}}\n", cases.join(",\n"));
    weft_xpath_ir::parse::on_stack(weft_xpath_ir::parse::STACK, || {
        let export = Export::parse(&text).expect("the update export's header is admitted");
        let xs = XqSuite::of(&export).expect("its suite decodes");
        export.cases.iter().map(|c| run_row(&xs, c).0).collect()
    })
    .unwrap()
}

/// Each (TEXT, CL's answer) as an update row; every one passes.
fn all_pass(cells: &[(&str, Json)]) {
    let rows: Vec<Json> = cells.iter().enumerate().map(|(i, (t, e))| row(&format!("c{i}"), t, e.clone())).collect();
    let wrong: Vec<String> = cells.iter().zip(verdicts(&rows)).filter(|(_, v)| !matches!(v, Verdict::Pass)).map(|((text, _), v)| format!("{text}: {v:?}")).collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn the_matcher_asks_what_a_function_test_admits() {
    all_pass(&[
        ("fn:put#2 instance of function(*)", kind("false")),
        ("fn:put#2 instance of %updating function(*)", kind("true")),
        ("map{} instance of %updating('required') function(*)", kind("false")),
        ("map{} instance of function(*)", kind("true")),
        ("%updating function($n) { delete node $n } instance of %updating('required') function(*)", kind("true")),
        ("function($n) { 1 } instance of %updating('required') function(*)", kind("false")),
        ("%updating function($n) { delete node $n } instance of %updating('prohibited') function(*)", kind("false")),
    ]);
}

#[test]
fn coercion_refuses_a_function_the_test_does_not_admit() {
    all_pass(&[
        ("declare function local:g($f as function(*)) { 1 }; local:g(%updating function($n) { delete node $n })", error("XPTY0004")),
        ("declare function local:g($f as %updating function(*)) { 1 }; local:g(%updating function($n) { delete node $n }) eq 1", kind("true")),
    ]);
}

#[test]
fn two_marked_tests_compare_by_what_they_admit() {
    // a parameter's type is contravariant (XPath 3.1 §2.5.6.2): the test's
    // parameter must be a subtype of the function's — `function(*)' (simple
    // only) inside `%updating function(*)' (both), not the other way
    all_pass(&[
        ("function($f as function(*)) { () } instance of function(%updating function(*)) as item()*", kind("false")),
        ("function($f as %updating function(*)) { () } instance of function(function(*)) as item()*", kind("true")),
    ]);
}

#[test]
fn a_hosts_update_is_read_with_the_facility_on() {
    // the two calls (weft_xpath_ir::update::XQueryUpdate) read a host's text as
    // an update export's: its function tests marked, so an updating
    // function is not coerced to `function(*)'
    let text = "declare function local:g($f as function(*)) { 1 }; local:g(%updating function($n) { delete node $n })";
    let code = match weft_xpath_ir::update::XQueryUpdate::new(text, &[]) {
        Err(e) => e.code.to_string(),
        Ok(u) => u.evaluate(&[], None, &[]).err().map(|e| e.code.to_string()).unwrap_or_default(),
    };
    assert_eq!(code, "XPTY0004");
}
