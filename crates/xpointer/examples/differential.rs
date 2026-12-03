//! cl plan-0709: the differential against the CL module (the oracle).
//!
//!     cargo run -p weft-xpointer --example differential -- ORACLE.tsv [CL-ROOT]
//!
//! ORACLE is the CL oracle's answer file (the CL tree's
//! docs/investigations/plan-0709/instruments/oracle.lisp): CELL and PROBE
//! lines (label, pointer, document text, CL's answer) and ROW lines (key,
//! hash, form, the spec copy's path under CL-ROOT, pointer, CL's answer),
//! each row's xpointer() form followed by a TEXT line: the addressed
//! element's string value, white space collapsed, compared here too.
//! Each pointer is resolved here and its answer written in the oracle's
//! notation; a line per pointer, SAME or DIFFER, then the totals by kind.
//! The spec copies stay in the CL tree (they are W3C documents, not this
//! port's): without CL-ROOT the ROW lines are skipped, by count.
//! Exit 1 on any DIFFER.

use std::collections::HashMap;
use std::rc::Rc;
use weft_xpointer::{oracle_notation, resolve_str};
use xdm::rt::Item;
use xdm::Document;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let oracle = std::fs::read_to_string(&args[0]).expect("the oracle's answer file");
    let root = args.get(1);
    let mut docs: HashMap<String, Rc<Document>> = HashMap::new();
    let mut totals: Vec<(String, usize, usize)> = Vec::new();
    let mut skipped = 0;
    // the last ROW's xpointer() form: its pointer and document, for TEXT
    let mut last: Option<(String, Rc<Document>)> = None;
    for line in oracle.lines().filter(|l| !l.is_empty()) {
        let f: Vec<&str> = line.split('\t').collect();
        let (kind, label, pointer, want, got) = match f[0] {
            "CELL" | "PROBE" => {
                let doc = Document::parse(f[3]).expect("a cell's document");
                (f[0].to_string(), f[1].to_string(), f[2], f[4], oracle_notation(&resolve_str(f[2], &doc)))
            }
            "ROW" => {
                let Some(root) = root else {
                    skipped += 1;
                    continue;
                };
                let copy = f[4];
                let doc = docs
                    .entry(copy.to_string())
                    .or_insert_with(|| {
                        let path = format!("{root}/{copy}");
                        let text = std::fs::read_to_string(&path).expect("a spec copy");
                        Document::parse_at(&text, &format!("file://{path}")).expect("a spec copy that parses")
                    })
                    .clone();
                if f[3] == "xpointer" {
                    last = Some((f[5].to_string(), doc.clone()));
                }
                (format!("ROW {}", f[3]), format!("{} {}", f[1], f[2]), f[5], f[6], oracle_notation(&resolve_str(f[5], &doc)))
            }
            "TEXT" => {
                let Some((pointer, doc)) = last.take() else {
                    skipped += 1;
                    continue;
                };
                let got = match resolve_str(&pointer, &doc) {
                    Ok(items) if items.len() == 1 && matches!(items[0], Item::Node(_)) => (if let Item::Node(n) = &items[0] { n.string_value() } else { unreachable!() }).split([' ', '\t', '\n', '\r', '\u{a0}']).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" "),
                    _ => "<none>".to_string(),
                };
                ("TEXT".to_string(), format!("{} {}", f[1], f[2]), "(the string value)", f[3], got)
            }
            other => panic!("an oracle line of kind {other}"),
        };
        let same = got == want;
        println!("{}\t{kind}\t{label}\t{pointer}\tcl={want}\trust={got}", if same { "SAME" } else { "DIFFER" });
        match totals.iter_mut().find(|t| t.0 == kind) {
            Some(t) => {
                t.1 += same as usize;
                t.2 += !same as usize;
            }
            None => totals.push((kind, same as usize, !same as usize)),
        }
    }
    let differ: usize = totals.iter().map(|t| t.2).sum();
    for (k, s, d) in &totals {
        println!("TOTAL\t{k}\tsame {s}\tdiffer {d}");
    }
    if skipped > 0 {
        println!("SKIPPED\t{skipped} ROW and TEXT lines (no CL-ROOT)");
    }
    println!("{}", if differ == 0 { "DIFFERENTIAL SAME" } else { "DIFFERENTIAL DIFFERS" });
    std::process::exit(if differ == 0 { 0 } else { 1 });
}
