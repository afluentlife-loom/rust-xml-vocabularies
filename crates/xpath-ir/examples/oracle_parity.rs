//! plan-0039 S0: the XPath mode's rows against both targets, by row:
//!   cargo run --release -p weft-xpath-ir --example oracle_parity
//! prints every row whose outcome differs between qt3-universe.json's IR
//! and qt3-xpath-oracle.json's, and each target's tally.
use weft_xpath_ir::json;
use weft_xpath_ir::parse::parity::{xpath_rows, xpath_rows_against};

fn main() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/");
    let u = json::parse(&std::fs::read_to_string(format!("{dir}qt3-universe.json")).unwrap()).unwrap();
    let o = json::parse(&std::fs::read_to_string(format!("{dir}qt3-xpath-oracle.json")).unwrap()).unwrap();
    let a = xpath_rows(&u);
    let b = xpath_rows_against(&u, &o);
    assert_eq!(a.len(), b.len());
    let tally = |rows: &[weft_xpath_ir::parse::parity::Row]| {
        let mut t = std::collections::BTreeMap::new();
        for r in rows {
            *t.entry(r.outcome.label()).or_insert(0usize) += 1;
        }
        t
    };
    println!("universe target: {:?}", tally(&a));
    println!("oracle target:   {:?}", tally(&b));
    for (x, y) in a.iter().zip(&b) {
        if x.outcome.label() != y.outcome.label() {
            println!("moved: {} {}/{}: {} -> {} {}", x.kind, x.set, x.name, x.outcome.label(), y.outcome.label(), y.outcome.detail());
        }
    }
}
