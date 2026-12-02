//! cl plan-0211 (decision 317) in this parser, mirrored by cl plan-0219:
//! after `{', `:=' and `:' a `*' is the wildcard. The QT3 corpus writes
//! none of these, so the parity tests could not see the rule; these are
//! the cells cl plan-0219 S1 measured, each with the engine's own IR
//! (PARSE-XPATH and the exporter's IR->JSON at cl 1e0ae908), the controls
//! (the multiplication kept; `a :*' and `{ * }' refused) beside them.

use weft_xpath_parse::{statics, wire};

const CELLS: &[(&str, &str)] = &[
    ("function($x) { * }", "{\"h\":\"inline-fn\",\"a\":[[{\"h\":\"fn-param\",\"a\":[\"x\",{\"h\":\"empty-sequence\",\"a\":[]}]}],{\"h\":\"empty-sequence\",\"a\":[]},{\"h\":\"child\",\"a\":[{\"h\":\"wildcard\",\"a\":[]}]}]}"),
    ("map { * : 1 }", "{\"h\":\"map-ctor\",\"a\":[{\"h\":\"map-entry\",\"a\":[{\"h\":\"child\",\"a\":[{\"h\":\"wildcard\",\"a\":[]}]},{\"h\":\"integer\",\"a\":[1]}]}]}"),
    ("array { * }", "{\"h\":\"curly-array\",\"a\":[{\"h\":\"child\",\"a\":[{\"h\":\"wildcard\",\"a\":[]}]}]}"),
    ("let $x := * return $x", "{\"h\":\"let\",\"a\":[[{\"h\":\"binding\",\"a\":[\"x\",{\"h\":\"child\",\"a\":[{\"h\":\"wildcard\",\"a\":[]}]}]}],{\"h\":\"variable\",\"a\":[\"x\"]}]}"),
    ("map { 'k' : * }", "{\"h\":\"map-ctor\",\"a\":[{\"h\":\"map-entry\",\"a\":[{\"h\":\"literal\",\"a\":[\"k\"]},{\"h\":\"child\",\"a\":[{\"h\":\"wildcard\",\"a\":[]}]}]}]}"),
    ("function() { */a }", "{\"h\":\"inline-fn\",\"a\":[{\"h\":\"empty-sequence\",\"a\":[]},{\"h\":\"empty-sequence\",\"a\":[]},{\"h\":\"path\",\"a\":[{\"h\":\"child\",\"a\":[{\"h\":\"wildcard\",\"a\":[]}]},{\"h\":\"child\",\"a\":[{\"h\":\"name\",\"a\":[\"a\"],\"uri\":\"\"}]}]}]}"),
    ("map { 'k' : *[1] }", "{\"h\":\"map-ctor\",\"a\":[{\"h\":\"map-entry\",\"a\":[{\"h\":\"literal\",\"a\":[\"k\"]},{\"h\":\"child\",\"a\":[{\"h\":\"wildcard\",\"a\":[]},{\"h\":\"integer\",\"a\":[1]}]}]}]}"),
    ("array { *, 1 }", "{\"h\":\"curly-array\",\"a\":[{\"h\":\"sequence\",\"a\":[{\"h\":\"child\",\"a\":[{\"h\":\"wildcard\",\"a\":[]}]},{\"h\":\"integer\",\"a\":[1]}]}]}"),
    ("for $x in 1 return let $y := * return $y", "{\"h\":\"for\",\"a\":[[{\"h\":\"binding\",\"a\":[\"x\",{\"h\":\"integer\",\"a\":[1]}]}],{\"h\":\"let\",\"a\":[[{\"h\":\"binding\",\"a\":[\"y\",{\"h\":\"child\",\"a\":[{\"h\":\"wildcard\",\"a\":[]}]}]}],{\"h\":\"variable\",\"a\":[\"y\"]}]}]}"),
    ("map { *:a : 1 }", "{\"h\":\"map-ctor\",\"a\":[{\"h\":\"map-entry\",\"a\":[{\"h\":\"child\",\"a\":[{\"h\":\"wildcard-local\",\"a\":[{\"h\":\"literal\",\"a\":[\"a\"]}]}]},{\"h\":\"integer\",\"a\":[1]}]}]}"),
    ("map { 'k' : *:a }", "{\"h\":\"map-ctor\",\"a\":[{\"h\":\"map-entry\",\"a\":[{\"h\":\"literal\",\"a\":[\"k\"]},{\"h\":\"child\",\"a\":[{\"h\":\"wildcard-local\",\"a\":[{\"h\":\"literal\",\"a\":[\"a\"]}]}]}]}]}"),
    ("map { 'k' : 2 * 3 }", "{\"h\":\"map-ctor\",\"a\":[{\"h\":\"map-entry\",\"a\":[{\"h\":\"literal\",\"a\":[\"k\"]},{\"h\":\"*\",\"a\":[{\"h\":\"integer\",\"a\":[2]},{\"h\":\"integer\",\"a\":[3]}]}]}]}"),
    ("array { 1 * 2 }", "{\"h\":\"curly-array\",\"a\":[{\"h\":\"*\",\"a\":[{\"h\":\"integer\",\"a\":[1]},{\"h\":\"integer\",\"a\":[2]}]}]}"),
    ("let $x := 2 * 3 return $x", "{\"h\":\"let\",\"a\":[[{\"h\":\"binding\",\"a\":[\"x\",{\"h\":\"*\",\"a\":[{\"h\":\"integer\",\"a\":[2]},{\"h\":\"integer\",\"a\":[3]}]}]}],{\"h\":\"variable\",\"a\":[\"x\"]}]}"),
    ("function($x) { $x * 2 }", "{\"h\":\"inline-fn\",\"a\":[[{\"h\":\"fn-param\",\"a\":[\"x\",{\"h\":\"empty-sequence\",\"a\":[]}]}],{\"h\":\"empty-sequence\",\"a\":[]},{\"h\":\"*\",\"a\":[{\"h\":\"variable\",\"a\":[\"x\"]},{\"h\":\"integer\",\"a\":[2]}]}]}"),
    ("a :*", "{\"h\":\"static-error\",\"a\":[\"XPST0003\"]}"),
    ("(1) * 2", "{\"h\":\"*\",\"a\":[{\"h\":\"integer\",\"a\":[1]},{\"h\":\"integer\",\"a\":[2]}]}"),
    ("*", "{\"h\":\"child\",\"a\":[{\"h\":\"wildcard\",\"a\":[]}]}"),
    ("a/*", "{\"h\":\"path\",\"a\":[{\"h\":\"child\",\"a\":[{\"h\":\"name\",\"a\":[\"a\"],\"uri\":\"\"}]},{\"h\":\"child\",\"a\":[{\"h\":\"wildcard\",\"a\":[]}]}]}"),
    ("{ * }", "{\"h\":\"static-error\",\"a\":[\"XPST0003\"]}"),
];

#[test]
fn a_star_after_a_brace_an_assignment_or_a_colon_is_the_wildcard() {
    let st = statics(&[], "");
    for (text, engine) in CELLS {
        let ours = wire(text, &st).unwrap_or_else(|u| panic!("{text}: untranslatable {u:?}"));
        let theirs = xpath_ir::json::parse(engine).unwrap();
        assert_eq!(ours.to_text(), theirs.to_text(), "{text}");
    }
}
