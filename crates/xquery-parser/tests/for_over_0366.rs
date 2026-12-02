//! cl plan-0366 (decision 606): the writer keeps a for member / key / value
//! binding's :over (and its :value) beside "a", as the CL exporter's
//! :binding clause writes it since cl plan-0366 — each cell's wire is the
//! IR of the qt4tests case of that text in the re-exported
//! qt4-universe.json. A binding with no :over is written as before.

use weft_xquery_parser::json::Json;
use weft_xquery_parser::peg::Mode;
use weft_xquery_parser::write::{Statics, IMPLICIT_NAMESPACES, XQUERY_PREDECLARED};
use weft_xquery_parser::{read, ReadOptions};

const CELLS: &[(&str, &str)] = &[
    // for-member-001
    (
        r#"for member $a in ["test", "test1", "test2"] return ($a || '+')"#,
        r#"{"h":"for","a":[[{"h":"binding","a":["a",{"h":"square-array","a":[{"h":"literal","a":["test"]},{"h":"literal","a":["test1"]},{"h":"literal","a":["test2"]}]}],"over":"members"}],{"h":"string-concat","a":[{"h":"variable","a":["a"]},{"h":"literal","a":["+"]}]}]}"#,
    ),
    // for-map-key-value-001
    (
        "for key $k value $v in map { }\n         return ($k, $v)",
        r#"{"h":"for","a":[[{"h":"binding","a":["k",{"h":"map-ctor","a":[]}],"over":"entries","value":"v"}],{"h":"sequence","a":[{"h":"variable","a":["k"]},{"h":"variable","a":["v"]}]}]}"#,
    ),
    // for-map-key-009
    (
        "for $k in 1 to 2, key $k in map { $k + 1: '' }\n         return $k",
        r#"{"h":"for","a":[[{"h":"binding","a":["k",{"h":"to","a":[{"h":"integer","a":[1]},{"h":"integer","a":[2]}]}]},{"h":"binding","a":["k",{"h":"map-ctor","a":[{"h":"map-entry","a":[{"h":"+","a":[{"h":"variable","a":["k"]},{"h":"integer","a":[1]}]},{"h":"literal","a":[""]}]}]}],"over":"keys"}],{"h":"variable","a":["k"]}]}"#,
    ),
    // a plain binding, as before
    ("for $x in 1 return $x", r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"integer","a":[1]}]}],{"h":"variable","a":["x"]}]}"#),
];

fn wire(text: &str, v40: bool) -> String {
    match read(text, ReadOptions { mode: Mode::XQuery, xml11: false, v40, update: false }) {
        Err(e) => e.code,
        Ok((ir, bindings)) => {
            let mut ns = bindings.to_vec();
            ns.extend(XQUERY_PREDECLARED.iter().chain(IMPLICIT_NAMESPACES).map(|(p, u)| (p.to_string(), u.to_string())));
            Statics { namespaces: ns, default_element_namespace: String::new() }.module_json(&ir).unwrap().body.unwrap_or(Json::Null).to_text()
        }
    }
}

#[test]
fn a_member_or_entry_binding_keeps_what_it_is_over_on_the_wire() {
    for (text, want) in CELLS {
        assert_eq!(wire(text, true), *want, "{text}");
    }
    assert_eq!(wire(CELLS[0].0, false), "XPST0003");
}
