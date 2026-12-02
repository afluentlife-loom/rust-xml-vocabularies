//! Regenerate src/grammar31.rs from grammar/xquery-grammar-31.json
//! (plan-0030 S1), src/grammar40.rs from grammar/xquery-grammar-40.json
//! keyed against it (cl plan-0353), and src/grammar_xpath40.rs from
//! grammar/xquery-grammar-xpath-31.json and -xpath-40.json keyed against
//! both (cl plan-0360); the XQuery grammars each with
//! grammar/xquery-update-grammar.json merged into it (gen::merge_extension,
//! cl plan-0490): the 3.1 table its derived productions and the update
//! facility's own, the 4.0 table its derived productions (4.0 reads a name
//! it does not adopt from 3.1):
//!
//!   cargo run -p weft-xquery-parser --example gen-grammar
//!
//! The output is committed; tests/grammar.rs fails when it is stale.

fn main() {
    let dir = env!("CARGO_MANIFEST_DIR");
    let read = |name: &str| std::fs::read_to_string(format!("{dir}/grammar/{name}")).unwrap_or_else(|_| panic!("the grammar JSON {name}"));
    let ext = read("xquery-update-grammar.json");
    let json = weft_xquery_parser::gen::merge_extension(&read("xquery-grammar-31.json"), &ext, true).expect("the update grammar merged into 3.1");
    let text = weft_xquery_parser::gen::generate(&json).expect("a grammar the generator reads");
    std::fs::write(format!("{dir}/src/grammar31.rs"), text).expect("written");
    let json40 = weft_xquery_parser::gen::merge_extension(&read("xquery-grammar-40.json"), &ext, false).expect("the update grammar merged into 4.0");
    let text40 = weft_xquery_parser::gen::generate_40(&json40, &json).expect("a 4.0 grammar the generator reads");
    std::fs::write(format!("{dir}/src/grammar40.rs"), text40).expect("written");
    let xp = weft_xquery_parser::gen::generate_xpath_40(&read("xquery-grammar-xpath-31.json"), &read("xquery-grammar-xpath-40.json"), &json, &json40).expect("the XPath grammars the generator reads");
    std::fs::write(format!("{dir}/src/grammar_xpath40.rs"), xp).expect("written");
}
