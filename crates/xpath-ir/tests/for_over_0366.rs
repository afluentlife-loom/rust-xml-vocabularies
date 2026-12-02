//! cl plan-0366 (decision 606): a `for member' / `for key' / `for value'
//! binding keeps what it is over across the IR's wire. The exporter writes
//! (:binding V E :over O [:value V2] [:type T] [:value-type T2]) as
//! {"h":"binding","a":[V,E],"over":O,…} since cl plan-0366, and the port's
//! writer the same; until then both wrote V and E alone and a member binding
//! was read as an item binding (cl plan-0360's group O: 66 qt4 rows, 47
//! failing, 7 not yet, 12 passing by accident). Each component is bound as
//! the engine's EVAL::FOR-BINDING-COMPONENTS binds it
//! (spec:xpath-40#id-for-expressions “For Expressions”).

use xdm::rt::Item;
use weft_xpath_ir::ctx::Dyn;
use weft_xpath_ir::ir::Ir;
use weft_xpath_ir::json;
use weft_xpath_ir::plan::{compile, StaticContext};
use weft_xpath_ir::xquery::evaluate_text_40;

/// IR as the exporter writes it, evaluated in a dynamic context of the
/// generation XP40: its items' string values, or the error's code.
fn wire(ir: &str, xp40: bool) -> Result<Vec<String>, String> {
    let p = compile(&Ir::decode(&json::parse(ir).unwrap()).unwrap(), &StaticContext::default()).map_err(|e| format!("{e:?}"))?;
    let d = Dyn::empty();
    d.xp40.set(xp40);
    let v = p.evaluate_in(None, &d).map_err(|e| e.code)?;
    Ok(v.iter().map(|i: &Item<'_>| i.string_value().unwrap()).collect())
}

/// for-member-001's IR in the re-exported qt4-universe.json.
const MEMBER: &str = r#"{"h":"for","a":[[{"h":"binding","a":["a",{"h":"square-array","a":[{"h":"literal","a":["test"]},{"h":"literal","a":["test1"]},{"h":"literal","a":["test2"]}]}],"over":"members"}],{"h":"string-concat","a":[{"h":"variable","a":["a"]},{"h":"literal","a":["+"]}]}]}"#;

#[test]
fn a_member_binding_from_the_wire_binds_each_member() {
    assert_eq!(wire(MEMBER, true).unwrap(), ["test+", "test1+", "test2+"]);
    // the same IR with "over" struck is an item binding over one array,
    // which atomizes to three strings: the base's for-member-001
    let plain = MEMBER.replace(r#","over":"members""#, "");
    assert_eq!(wire(&plain, true), Err("XPTY0004".into()));
}

#[test]
fn an_entry_binding_from_the_wire_binds_key_and_value() {
    let ir = r#"{"h":"for","a":[[{"h":"binding","a":["k",{"h":"map-ctor","a":[{"h":"map-entry","a":[{"h":"literal","a":["a"]},{"h":"integer","a":[1]}]},{"h":"map-entry","a":[{"h":"literal","a":["b"]},{"h":"integer","a":[2]}]}]}],"over":"entries","value":"v"}],{"h":"string-concat","a":[{"h":"variable","a":["k"]},{"h":"variable","a":["v"]}]}]}"#;
    assert_eq!(wire(ir, true).unwrap(), ["a1", "b2"]);
    let keys = ir.replace(r#""over":"entries","value":"v""#, r#""over":"keys""#).replace(r#"{"h":"variable","a":["v"]}"#, r#"{"h":"literal","a":["."]}"#);
    assert_eq!(wire(&keys, true).unwrap(), ["a.", "b."]);
}

#[test]
fn a_typed_member_binding_from_the_wire_is_coerced_under_4_0() {
    // for member $x as xs:double in [1] return $x instance of xs:double
    let ir = r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"square-array","a":[{"h":"integer","a":[1]}]}],"over":"members","type":{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["double"]}],"uri":"http://www.w3.org/2001/XMLSchema"}]}}],{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["double"]}],"uri":"http://www.w3.org/2001/XMLSchema"}]}]}]}"#;
    assert_eq!(wire(ir, true).unwrap(), ["true"]);
    assert_eq!(wire(ir, false), Err("XPTY0004".into()));
}

#[test]
fn a_member_and_entry_clause_read_from_text() {
    for (q, want) in [
        ("for member $a in [(1, 2), 3] return count($a)", "2 1"),
        ("for member $m in ([1, 2], [3]) return $m", "1 2 3"),
        ("for key $k value $v in map { 'a': 1, 'b': 2 } return $k || $v", "a1 b2"),
        ("for value $v in map { 'a': 1, 'b': 2 } return $v", "1 2"),
        ("for $i in 1 to 2, key $k in map { $i: () } return $k", "1 2"),
        // a general FLWOR's clause: a positional variable and a typed one
        ("for member $m at $i in ([1], [2]) return $i", "1 2"),
        ("for member $x as xs:double in [1, 2] return $x instance of xs:double", "true true"),
        ("for key $k as xs:string value $v as xs:integer in map { 'a': 1 } return $k || $v * 2", "a2"),
    ] {
        assert_eq!(evaluate_text_40(q).unwrap(), want, "{q}");
    }
    for q in ["for member $m in 1 return $m", "for key $k in [] return $k", "for value $v as node() in map { 'a': 1 } return $v"] {
        assert_eq!(evaluate_text_40(q), Err("XPTY0004".into()), "{q}");
    }
}
