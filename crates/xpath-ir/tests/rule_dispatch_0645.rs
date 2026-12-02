//! cl plan-0645 (decision 1087; cl plan-0630 F5 and R3): template-rule
//! dispatch (behind `xslt'; by name, `cargo test -p weft-xpath-ir --features
//! xslt --test rule_dispatch_0645').
//!
//! THE RATCHET (the match patterns a transform tries,
//! xdm::metered::tries, never its time): D, a source of rows, their
//! children, text and attributes and a processing instruction, every node
//! and attribute offered to a mode whose rules are one for `row', one for
//! `text()', one for `@*' and K that name other elements, attributes and processing
//! instructions (each row met twice: in //node() and under the built-in
//! rule for `table') — at cl plan-0645's base every node tried every rule ranked
//! above its own, so the tries grew with K (8,131 at K = 12, 14,755 at 24);
//! held to 1.05x as K doubles, and under a ceiling at 2K (500: the index's
//! 401, a quarter over). D2, the same transform's allocations: a vector
//! for the one context of each child or attribute step tried (752 at the
//! base), held under 440 (352 without it, a quarter over).
//!
//! THE CELLS (tests/data/plan_0645_cells.tsv, piece d): each a stylesheet
//! over a small source, its expectation the CL engine's answer — kinds,
//! names, namespaces, unions, priorities, import precedence, modes,
//! next-match, apply-imports and on-multiple-match (XSLT 3.0 §6.4, §6.5,
//! §6.6, §6.8; §5.5's patterns).
#![cfg(feature = "xslt")]

mod support_0645;

use support_0645::{cells, hold, Ratchet};
use xdm::metered::Counting;

#[global_allocator]
static METER: Counting = Counting;

fn source(_: usize) -> String {
    let mut s = String::from("<table>");
    for i in 0..50 {
        s.push_str(&format!("<row id=\"r{i}\"><id>{i:04}</id><?x0 p?><firstname a0=\"1\">n{i}</firstname></row>"));
    }
    s.push_str("</table>");
    s
}

fn sheet(k: usize) -> String {
    let mut s = String::from(r#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="3.0">
  <xsl:output method="text"/>
  <xsl:template match="/"><xsl:apply-templates select="//node() | //@*"/></xsl:template>
  <xsl:template match="row">r</xsl:template>
  <xsl:template match="text()"/>
  <xsl:template match="@*" priority="-9"/>
"#);
    for i in 0..k {
        match i % 3 {
            0 => s.push_str(&format!("  <xsl:template match=\"e{i}\">e</xsl:template>\n")),
            1 => s.push_str(&format!("  <xsl:template match=\"@a{i}\">a</xsl:template>\n")),
            _ => s.push_str(&format!("  <xsl:template match=\"processing-instruction('x{i}')\">x</xsl:template>\n")),
        }
    }
    s.push_str("</xsl:stylesheet>");
    s
}

const RATCHETS: &[Ratchet] = &[
    Ratchet { name: "D", sheet, source, n: 12, what: "tries", growth: 1.05, ceiling: 500, answer: |_| "r".repeat(100) },
    Ratchet { name: "D2", sheet, source, n: 12, what: "allocations", growth: 1.05, ceiling: 440, answer: |_| "r".repeat(100) },
];

#[test]
fn the_rules_tried_do_not_grow_with_the_rules_of_other_names() {
    let failures = hold(RATCHETS);
    assert!(failures.is_empty(), "{}", failures.join("; "));
}

#[test]
fn each_dispatch_cell_is_the_engines_answer() {
    let (n, failures) = cells("d");
    println!("{} of {n} cells CL's answer", n - failures.len());
    assert!(failures.is_empty(), "{} of {n} cells RED: {}", failures.len(), failures.join("; "));
}
