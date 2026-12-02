//! cl plan-0360 (589): xpath-ir's 4.0 heads, one group at a time against
//! the CL oracle. Each row is a cell of cl plan-0360's cells-heads.txt with
//! the engine's answer (EVALUATE-XPATH at cl 2ceb1839, the cell wrapped as
//! plan-0356's renderer wraps it): `= VALUE' or `! CODE', under 4.0 and 3.1.
//! Before its group was built each 4.0 row of the group was `not yet:
//! missing head' or an undecodable head here.

use weft_xpath_ir::xquery::evaluate_text_message;

fn wrapped(text: &str) -> String {
    format!("string-join(({text}) ! (if (. instance of map(*)) then '<map>' else if (. instance of array(*)) then '<array>' else if (. instance of function(*)) then '<function>' else string(.)), ' ; ')")
}

fn answer(text: &str, v40: bool) -> String {
    match evaluate_text_message(&wrapped(text), v40) {
        Ok(v) => format!("= {v}"),
        Err(e) => format!("! {}", e.split(' ').next().unwrap_or("")),
    }
}

/// Every row's answer under 4.0 and 3.1 the engine's.
fn check(cells: &[(&str, &str, &str)]) {
    let mut bad = Vec::new();
    for (text, at40, at31) in cells {
        for (v40, want) in [(true, at40), (false, at31)] {
            let got = answer(text, v40);
            if got.trim_end() != want.trim_end() {
                bad.push(format!("{text} ({}): {got} (the engine {want})", if v40 { "4.0" } else { "3.1" }));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn group_i_is_not_is_the_engines_node_comparison() {
    check(&[
        ("count(() is-not ())", "= 0", "! XPST0003"),
        ("empty(1 is-not ())", "! XPTY0004", "! XPST0003"),
        ("1 is-not 1", "! XPTY0004", "! XPST0003"),
        ("let $d := parse-xml('<a><b/><c/></a>') return $d//b is-not $d//b", "= false", "! XPST0003"),
        ("let $d := parse-xml('<a><b/><c/></a>') return $d//b is-not $d//c", "= true", "! XPST0003"),
        ("let $d := parse-xml('<a><b/><c/></a>') return ($d//b, $d//c) is-not $d//c", "! XPTY0004", "! XPST0003"),
        ("let $d := parse-xml('<a><b/></a>') return $d//b is-not 'x'", "! XPTY0004", "! XPST0003"),
        ("let $d := parse-xml('<a><b/></a>') return 'x' is-not $d//b", "! XPTY0004", "! XPST0003"),
        ("let $d := parse-xml('<a><b/></a>') return not($d//b is-not $d/a/b)", "= true", "! XPST0003"),
        ("let $d := parse-xml('<a><b/></a>') return ($d//b is-not $d//b) lt ($d//b is $d//b)", "= true", "! XPST0003"),
        ("let $d := parse-xml('<a><b/></a>') return $d is-not $d/a", "= true", "! XPST0003"),
        ("count(() is-not 100)", "! XPTY0004", "! XPST0003"),
        ("let $d := parse-xml('<a><b/></a>') return $d//b is $d//b", "= true", "= true"),
    ]);
}

#[test]
fn group_k_coerce_as_converts_by_the_coercion_rules() {
    check(&[
        ("((1, 2) coerce as xs:double+) ! (. instance of xs:double)", "= true ; true", "! XPST0003"),
        ("(1.5 coerce as xs:float) instance of xs:float", "= true", "! XPST0003"),
        ("(3 coerce as xs:positiveInteger) instance of xs:positiveInteger", "= true", "! XPST0003"),
        ("-3 coerce as xs:positiveInteger", "! XPTY0004", "! XPST0003"),
        ("(parse-xml('<a>1</a>')/a coerce as xs:integer) instance of xs:integer", "= true", "! XPST0003"),
        ("(xs:untypedAtomic('1.5') coerce as xs:decimal?) instance of xs:decimal", "= true", "! XPST0003"),
        ("({ 'a': 1 } coerce as record(a as xs:double))?a instance of xs:double", "= true", "! XPST0003"),
        ("count(() coerce as empty-sequence())", "= 0", "! XPST0003"),
        ("{ 'b': 1 } coerce as record(a)", "! XPTY0004", "! XPST0003"),
        ("(1, 2) coerce as xs:integer", "! XPTY0004", "! XPST0003"),
        ("() coerce as xs:integer", "! XPTY0004", "! XPST0003"),
        ("'1' coerce as xs:integer", "! XPTY0004", "! XPST0003"),
        ("1 coerce as xs:string", "! XPTY0004", "! XPST0003"),
        ("(fn($x) { $x } coerce as fn(xs:integer) as item()*)(2)", "= 2", "! XPST0003"),
        ("1 coerce as xs:double instance of xs:double", "= true", "! XPST0003"),
        ("count((1, 'a') coerce as item()*)", "= 2", "! XPST0003"),
        ("(1 coerce as (xs:string | xs:double)) instance of xs:double", "= true", "! XPST0003"),
    ]);
}

#[test]
fn group_x_xnode_is_any_xnode() {
    check(&[
        ("parse-xml('<a/>') instance of xnode()", "= true", "! XPST0003"),
        ("1 instance of xnode()", "= false", "! XPST0003"),
        ("parse-xml('<a/>')/a instance of xnode()", "= true", "! XPST0003"),
        ("name#1 instance of function(xnode()?) as xs:string", "= true", "! XPST0003"),
        ("name#1 instance of fn(xnode()) as xs:string", "= true", "! XPST0003"),
        ("count(parse-xml('<a><b/>t</a>')/a/xnode())", "= 2", "! XPST0017"),
        ("count(parse-xml('<a><b/>t</a>')/a/child::xnode())", "= 2", "! XPST0003"),
        ("let $f := function($n as xnode()) { name($n) } return $f(parse-xml('<a/>')/a)", "= a", "! XPST0003"),
        ("[1] instance of xnode()", "= false", "! XPST0003"),
        ("count(parse-xml('<a><b/></a>')//b/self::xnode())", "= 1", "! XPST0003"),
    ]);
}
#[test]
fn group_d_a_dynamic_node_test_selects_xnodes_by_name() {
    check(&[
        ("count(parse-xml('<a><b/></a>')/*/child::{1})", "= 0", "! XPST0003"),
        ("count(parse-xml('<a><b/></a>')/*/child::{\"x y\"})", "= 0", "! XPST0003"),
        ("parse-xml('<a><b/><c/></a>')/*/child::{1, \"b\"} ! name()", "= b", "! XPST0003"),
        ("parse-xml('<a><b/><c/></a>')/*/child::{\"c\", \"b\"} ! name()", "= b ; c", "! XPST0003"),
        ("parse-xml('<a xmlns:p=\"u\"><p:b/><b/></a>')/*/child::{QName('u', 'p:b')} ! name()", "= p:b", "! XPST0003"),
        ("parse-xml('<a xmlns:p=\"u\"><p:b/><b/></a>')/*/child::{\"b\"} ! name()", "= p:b ; b", "! XPST0003"),
        ("parse-xml('<a b=\"1\" c=\"2\"/>')/*/attribute::{\"c\"} ! string()", "= 2", "! XPST0003"),
        ("parse-xml('<a><b name=\"b\"/></a>')/*/child::{@name}", "! XPDY0002", "! XPST0003"),
        ("count(parse-xml('<a><b/></a>')/descendant::{\"b\"})", "= 1", "! XPST0003"),
        ("parse-xml('<a><b/></a>')/*/child::{xs:untypedAtomic(\"b\")} ! name()", "= b", "! XPST0003"),
        ("count(parse-xml('<a><b/></a>')/*/child::{()})", "= 0", "! XPST0003"),
        ("parse-xml('<a><b/><c/></a>')/*/child::{position()}", "! XPDY0002", "! XPST0003"),
        ("parse-xml('<a><b/></a>')/*/child::b ! name()", "= b", "= b"),
    ]);
}
