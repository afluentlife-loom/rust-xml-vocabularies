//! plan-0012 S4 (H3): the resolved plan against the raw-IR walk.
//!
//!   nice -n 10 cargo run --release -p weft-xpath-ir --example bench [ITEMS] [RUNS]
//!
//! Over one catalog document, each of the benchmark's expressions (the CL
//! engine's IR, tools/emit-rust-bench-ir.lisp) is measured four ways:
//! WALK-N, the raw IR evaluated N times; PLAN-N, compiled once and the plan
//! evaluated N times (the compile not timed); and one-shot, WALK-1 against
//! COMPILE+1, repeated. Each is RUNS runs; the table gives the median per
//! evaluation and the spread (max-min)/median of the runs.

use std::time::Instant;
use xdm::rt::Item;
use xdm::Document;
use weft_xpath_ir::bench_doc::catalog;
use weft_xpath_ir::ir::Ir;
use weft_xpath_ir::json;
use weft_xpath_ir::plan::{compile, StaticContext};
use weft_xpath_ir::raw;

const BENCH: &str = include_str!("../benches/data/bench-ir.json");

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[v.len() / 2]
}

fn spread(v: &[f64]) -> f64 {
    let mut s = v.to_vec();
    let m = median(&mut s);
    (s[s.len() - 1] - s[0]) / m * 100.0
}

/// Seconds per call of F, timed over N calls, RUNS times.
fn time<F: FnMut()>(n: usize, runs: usize, mut f: F) -> Vec<f64> {
    for _ in 0..n.min(3) {
        f();
    }
    (0..runs)
        .map(|_| {
            let t = Instant::now();
            for _ in 0..n {
                f();
            }
            t.elapsed().as_secs_f64() / n as f64
        })
        .collect()
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let items: usize = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(1000);
    let runs: usize = args.get(2).and_then(|s| s.parse().ok()).unwrap_or(9);
    let doc = Document::parse(&catalog(10, items / 10)).unwrap();
    let root = || Some(Item::Node(doc.root_ref()));
    let sc = StaticContext::default();
    let cases = json::parse(BENCH).unwrap();
    println!("document: {} items, {} nodes; {runs} runs per cell", items, doc.node_count());
    println!(
        "{:<20} {:>11} {:>7} {:>11} {:>7} {:>7} | {:>11} {:>11} {:>7}",
        "expression", "walk-N µs", "±%", "plan-N µs", "±%", "ratio", "walk-1 µs", "comp+1 µs", "ratio"
    );
    let (mut ratios_n, mut ratios_1) = (Vec::new(), Vec::new());
    for c in cases.as_arr().unwrap() {
        let name = c.get("name").unwrap().as_str().unwrap();
        let ir = Ir::decode(c.get("ir").unwrap()).unwrap();
        let plan = compile(&ir, &sc).unwrap();
        let n = 50;
        let walk = time(n, runs, || {
            std::hint::black_box(raw::evaluate(&ir, root()).unwrap());
        });
        let planned = time(n, runs, || {
            std::hint::black_box(plan.evaluate(root()).unwrap());
        });
        let walk1 = time(n, runs, || {
            std::hint::black_box(raw::evaluate(&ir, root()).unwrap());
        });
        let once = time(n, runs, || {
            let p = compile(&ir, &sc).unwrap();
            std::hint::black_box(p.evaluate(root()).unwrap());
        });
        let (mut w, mut p, mut w1, mut o) = (walk.clone(), planned.clone(), walk1.clone(), once.clone());
        let (mw, mp, mw1, mo) = (median(&mut w), median(&mut p), median(&mut w1), median(&mut o));
        ratios_n.push(mw / mp);
        ratios_1.push(mw1 / mo);
        println!(
            "{:<20} {:>11.1} {:>7.1} {:>11.1} {:>7.1} {:>7.3} | {:>11.1} {:>11.1} {:>7.3}",
            name,
            mw * 1e6,
            spread(&walk),
            mp * 1e6,
            spread(&planned),
            mw / mp,
            mw1 * 1e6,
            mo * 1e6,
            mw1 / mo
        );
    }
    // A FLOOR for count-books: the same answer by direct NodeRef iteration,
    // no sequences materialized — what neither evaluator's dispatch can
    // beat, so the gap to it is what a closure compiler could and could
    // not recover.
    let direct = || -> usize {
        doc.root_ref()
            .descendants()
            .into_iter()
            .filter(|n| n.name().is_some_and(|q| q.local.as_ref() == "item") && n.kind() == xdm::NodeKind::Element)
            .filter(|n| n.children().any(|c| c.name().is_some_and(|q| q.local.as_ref() == "category") && c.string_value() == "books"))
            .count()
    };
    let mut d = time(50, runs, || {
        std::hint::black_box(direct());
    });
    println!("floor: count-books by hand-written NodeRef iteration {:.1} µs (answer {})", median(&mut d) * 1e6, direct());
    let gm = |v: &[f64]| (v.iter().map(|x| x.ln()).sum::<f64>() / v.len() as f64).exp();
    println!("geometric mean walk/plan: evaluate-N {:.3}, one-shot {:.3}", gm(&ratios_n), gm(&ratios_1));
}
