//! cl plan-0360 (589, group C): `cast as' and `castable as' an array, map,
//! record or choice type, as the CL engine's EVAL::CAST-TO-ITEM-TYPE casts
//! (spec:xpath-40#casting-to-array “Casting to an Array Type”,
//! spec:xpath-40#casting-to-map “Casting to a Map Type”,
//! spec:xpath-40#casting-to-record “Casting to a Record Type”,
//! spec:xpath-40#casting-to-atomic “Casting to a Generalized Atomic Type”).
//! Each row is a cell of cl plan-0360's cells-c.txt with the engine's answer
//! under 4.0 (EVALUATE-XPATH at cl 1434a90d): a value as plan-0356's
//! renderer joins it, or an error code. Until 3b8f821 every non-control row
//! was `not yet: missing head: cast to …'; under 3.1 every row is XPST0003.

use weft_xpath_ir::xquery::evaluate_text_message;

/// (text, the engine's answer: `= VALUE' or `! CODE').
const CELLS: &[(&str, &str)] = &[
    ("let $a := ([1, 2] cast as array(*)) return (array:size($a), $a?2)", "= 2 ; 2"),
    ("let $a := ([['1'], ['2']] cast as array(xs:integer)) return ($a?1 instance of xs:integer, $a?2 + 1)", "= true ; 3"),
    ("([1] cast as array(xs:string))?1 instance of xs:string", "= true"),
    ("1 cast as array(*)", "! XPTY0004"),
    ("count(() cast as array(*)?)", "= 0"),
    ("() cast as array(*)", "! XPTY0004"),
    ("([1, 2], [3]) cast as array(*)", "! XPTY0004"),
    ("[(1, 2)] cast as array(xs:integer)", "! XPTY0004"),
    ("count(([()] cast as array(xs:integer?))?1)", "= 0"),
    ("['a'] cast as array(empty-sequence())", "! XPTY0004"),
    ("([1, 'x'] cast as array(xs:integer))", "! FORG0001"),
    ("([['1', '2']] cast as array(xs:integer+))?1", "! XPTY0004"),
    ("let $m := (map{'1': 'a', '2': 'b'} cast as map(xs:integer, xs:string)) return (sort(map:keys($m)) ! (. instance of xs:integer), $m(2))", "= true ; true ; b"),
    ("map{'1': 'a', '01': 'b'} cast as map(xs:integer, xs:string)", "! XQDY0137"),
    ("map:size(map{} cast as map(*))", "= 0"),
    ("[] cast as map(*)", "! XPTY0004"),
    ("(map{'a': '1'} cast as map(xs:string, xs:integer))?a instance of xs:integer", "= true"),
    ("map{'a': 'x'} cast as map(xs:string, xs:integer)", "! FORG0001"),
    ("(map{'k': [1]} cast as map(xs:string, array(xs:string)))?k?1 instance of xs:string", "= true"),
    ("let $r := (map{'x': '1', 'y': '2', 'z': 3} cast as record(x as xs:integer, y as xs:double)) return (map:keys($r), $r?x instance of xs:integer, $r?y instance of xs:double)", "= x ; y ; true ; true"),
    ("map{'x': 1} cast as record(x as xs:integer, y as xs:integer)", "! XPTY0004"),
    ("map:keys(map{'x': 1} cast as record(x as xs:integer, y as xs:integer?))", "= x ; y"),
    ("map{'x': 1} cast as record(*)", "! XPTY0004"),
    ("1 cast as record(x as xs:integer)", "! XPTY0004"),
    ("count(() cast as record(x as xs:integer)?)", "= 0"),
    ("map:keys(map{'b': 2, 'a': 1} cast as record(a as xs:integer, b as xs:integer))", "= b ; a"),
    ("[1] castable as array(*)", "= true"),
    ("1 castable as map(*)", "= false"),
    ("map{'a': 1} castable as record(a as xs:string)", "= true"),
    ("map{'a': 'x'} castable as map(xs:string, xs:integer)", "= false"),
    ("[1] castable as array(xs:string)", "= true"),
    ("map{'x': 1} castable as record(x as xs:integer, y as xs:integer)", "= false"),
    ("'1' cast as xs:integer", "= 1"),
    ("'1' cast as (xs:integer | xs:string)", "= 1"),
    ("'a' castable as xs:integer", "= false"),
];

fn wrapped(text: &str) -> String {
    format!("string-join(({text}) ! (if (. instance of map(*)) then '<map>' else if (. instance of array(*)) then '<array>' else if (. instance of function(*)) then '<function>' else string(.)), ' ; ')")
}

#[test]
fn casts_to_array_map_record_and_choice_types_are_the_engines() {
    let mut bad = Vec::new();
    for (text, want) in CELLS {
        let got = match evaluate_text_message(&wrapped(text), true) {
            Ok(v) => format!("= {v}"),
            Err(e) => format!("! {}", e.split(' ').next().unwrap_or("")),
        };
        if got.trim_end() != want.trim_end() {
            bad.push(format!("{text}: {got} (the engine {want})"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn under_3_1_a_cast_target_that_is_no_type_name_stays_refused() {
    for (text, _) in CELLS.iter().filter(|(t, _)| !t.ends_with("cast as xs:integer") && !t.ends_with("castable as xs:integer")) {
        assert_eq!(evaluate_text_message(&wrapped(text), false).err().as_deref().map(|e| e.split(' ').next().unwrap_or("")), Some("XPST0003"), "{text}");
    }
}

