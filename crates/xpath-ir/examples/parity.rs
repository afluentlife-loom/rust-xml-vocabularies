//! plan-0030's parity run: every expression of an export read by the
//! generated parser, written by the ported IR->JSON, and compared with the
//! IR the export carries, node by node.
//!
//!   cargo run --release -p weft-xpath-ir --example parity -- xquery qt3-xquery-cases.json [--rows OUT.tsv]
//!   cargo run --release -p weft-xpath-ir --example parity -- xpath qt3-universe.json [--rows OUT.tsv]
//!   cargo run --release -p weft-xpath-ir --example parity -- time qt3-universe.json
//!   cargo run --release -p weft-xpath-ir --example parity -- decode qt3-xquery-cases.json
//!
//! `time' reads every universe expression (bodies, operands, selects) in
//! XPath mode to IR and nothing else, and prints the wall time (H3).
//!
//! A row is "same" when every member compared is the same JSON; else it is
//! written to OUT.tsv with the first path that differs and both sides there.

use weft_xpath_ir::json::{self, Json};
use weft_xpath_ir::parse::parity::{xpath_rows, xquery_rows, Outcome};

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let (lang, path) = (args[1].as_str(), &args[2]);
    let out = args.iter().position(|a| a == "--rows").map(|i| args[i + 1].clone());
    let text = std::fs::read_to_string(path).expect("the export");
    let t0 = std::time::Instant::now();
    let doc = json::parse(&text).expect("JSON");
    eprintln!("read in {:.2}s", t0.elapsed().as_secs_f64());
    if lang == "decode" {
        // P2's first question: which XQuery rows' IR crates/xpath-ir's
        // decoder (Ir::decode, closed heads) reads today, and by which head not
        let mut ok = 0;
        let mut heads: std::collections::BTreeMap<String, usize> = std::collections::BTreeMap::new();
        let cases = doc.get("cases").and_then(Json::as_arr).unwrap();
        for c in cases {
            match c.get("ir") {
                Some(Json::Null) | None => {}
                Some(ir) => match weft_xpath_ir::ir::Ir::decode(ir) {
                    Ok(_) => ok += 1,
                    Err(e) => *heads.entry(format!("{e:?}")).or_default() += 1,
                },
            }
        }
        println!("decode: {ok} of {} rows' IR decode; refused by:", cases.len());
        for (h, n) in heads {
            println!("  {n:5} {h}");
        }
        return;
    }
    if lang == "time" {
        let texts = weft_xpath_ir::parse::parity::universe_texts(&doc);
        let t = std::time::Instant::now();
        let refused = weft_xpath_ir::parse::parity::read_all_xpath(&texts);
        println!("time: {} expressions parsed to IR in {:.3}s ({} refused)", texts.len(), t.elapsed().as_secs_f64(), refused);
        return;
    }
    let t1 = std::time::Instant::now();
    let rows = match lang {
        "xquery" => xquery_rows(&doc),
        "xpath" => xpath_rows(&doc),
        _ => panic!("xquery or xpath"),
    };
    let elapsed = t1.elapsed().as_secs_f64();
    let mut counts = std::collections::BTreeMap::new();
    let mut tsv = String::new();
    for r in &rows {
        *counts.entry((r.kind.clone(), r.outcome.label())).or_insert(0usize) += 1;
        if !matches!(r.outcome, Outcome::Same) {
            tsv.push_str(&format!("{}\t{}\t{}\t{}\t{}\n", r.outcome.label(), r.kind, r.set, r.name, r.outcome.detail().replace(['\t', '\n'], " ")));
        }
    }
    let total = rows.len();
    let same = rows.iter().filter(|r| matches!(r.outcome, Outcome::Same)).count();
    println!("{lang}: {total} expressions read and written in {elapsed:.2}s; same {same} ({:.2}%)", 100.0 * same as f64 / total.max(1) as f64);
    for ((k, o), n) in &counts {
        println!("  {k:10} {o:24} {n}");
    }
    if let Some(o) = out {
        std::fs::write(o, tsv).expect("written");
    }
    let _ = Json::Null;
}
