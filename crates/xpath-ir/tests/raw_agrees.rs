//! The raw-IR walk (src/raw.rs, S4's baseline) and the resolved plan give
//! the same answer — on the benchmark's expressions over its document,
//! and on every exported QT3 case the walk covers. A benchmark between two
//! evaluators that disagree would compare nothing.

use xdm::rt::Item;
use xdm::Document;
use weft_xpath_ir::bench_doc::catalog;
use weft_xpath_ir::export::Export;
use weft_xpath_ir::ir::{Case, Ir};
use weft_xpath_ir::json;
use weft_xpath_ir::plan::{compile, StaticContext};
use weft_xpath_ir::raw;

const BENCH: &str = include_str!("../benches/data/bench-ir.json");
const EXPORT: &str = include_str!("data/qt3-cases.json");

fn text(r: &Result<Vec<Item<'_>>, xdm::XdmError>) -> String {
    match r {
        Ok(v) => v.iter().map(|i| i.string_value().unwrap_or_else(|e| format!("<{}>", e.code))).collect::<Vec<_>>().join(" "),
        Err(e) => format!("ERROR {}", e.code),
    }
}

#[test]
fn the_walk_and_the_plan_agree_on_the_benchmark() {
    let doc = Document::parse(&catalog(10, 100)).unwrap();
    let cases = json::parse(BENCH).unwrap();
    for c in cases.as_arr().unwrap() {
        let name = c.get("name").unwrap().as_str().unwrap();
        let ir = Ir::decode(c.get("ir").unwrap()).unwrap();
        let plan = compile(&ir, &StaticContext::default()).unwrap();
        let p = plan.evaluate_on(&doc);
        let r = raw::evaluate(&ir, Some(Item::Node(doc.root_ref())));
        assert!(p.is_ok(), "{name}: {}", text(&p));
        assert!(!p.as_ref().unwrap().is_empty(), "{name}: an empty answer measures nothing");
        assert_eq!(text(&p), text(&r), "{name}");
    }
}

#[test]
fn the_walk_and_the_plan_agree_on_the_export() {
    // version 3 since plan-0055 S2. The walk and the plan both run with no
    // context, documents or variables — a case's environment is the
    // differential's — and are held to the same answer, as over version
    // 1, which had 411 of these cases with no environment named
    let export = Export::parse(EXPORT).unwrap();
    let (mut compared, mut skipped) = (0, 0);
    for j in &export.cases {
        let c = Case::decode(j).unwrap();
        let ir = c.ir.as_ref().expect("every case of the export carries IR");
        let r = raw::evaluate(ir, None);
        if matches!(&r, Err(e) if e.code == "NOTYET") {
            skipped += 1;
            continue;
        }
        let p = match compile(ir, &StaticContext::default()) {
            Ok(plan) => plan.evaluate(None),
            Err(weft_xpath_ir::plan::CompileError::Static(e)) => Err(e),
            Err(_) => {
                skipped += 1;
                continue;
            }
        };
        // current-dateTime and friends: two calls, two instants
        if c.expr.contains("current-") {
            continue;
        }
        assert_eq!(text(&p), text(&r), "{}: {}", c.name, c.expr);
        compared += 1;
    }
    println!("raw walk vs plan: {compared} cases compared, {skipped} outside the walk");
    assert!(compared > 2000, "the walk covers too little of the export to vouch for it: {compared}");
}
