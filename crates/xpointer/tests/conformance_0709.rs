//! cl plan-0709: the crate against the CL module, cell for cell. The
//! fixture tests/data/plan-0709/cl-cells.tsv is the CL oracle's answer file
//! (the CL tree's docs/investigations/plan-0709/instruments/oracle.lisp)
//! cut to its CELL lines — every cell of the CL gate's xpointer-conformance
//! label, each anchored there to a section of the XPointer Framework — and
//! its PROBE lines, the corners those cells do not reach. Each line is a
//! pointer, a document and CL's answer in the oracle's notation; the crate
//! must answer the same. The spec-link sample's ROW lines need the CL
//! tree's spec copies and run in examples/differential.rs.

use weft_xpointer::{oracle_notation, resolve_str};
use xdm::Document;

const CELLS: &str = include_str!("data/plan-0709/cl-cells.tsv");

fn lines(kind: &str) -> Vec<(String, String, String, String)> {
    CELLS
        .lines()
        .filter(|l| l.starts_with(kind) && l.split('\t').next() == Some(kind))
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            (f[1].to_string(), f[2].to_string(), f[3].to_string(), f[4].to_string())
        })
        .collect()
}

fn differ(kind: &str) -> Vec<String> {
    lines(kind)
        .into_iter()
        .filter_map(|(label, pointer, xml, want)| {
            let doc = Document::parse(&xml).expect("the cell's document");
            let got = oracle_notation(&resolve_str(&pointer, &doc));
            (got != want).then(|| format!("{label}: {pointer:?} CL {want}, here {got}"))
        })
        .collect()
}

#[test]
fn every_xpointer_conformance_cell_answers_as_cl() {
    assert_eq!(lines("CELL").len(), 14, "the CL label's 14 cells (13 before cl plan-0709 added §3.4's)");
    let bad = differ("CELL");
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn every_probe_answers_as_cl() {
    assert!(!lines("PROBE").is_empty());
    let bad = differ("PROBE");
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
