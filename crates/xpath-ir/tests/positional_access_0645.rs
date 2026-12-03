//! cl plan-0645 (decisions 1094, 1114): positional access — a variable's
//! subscript, fn:sum over integers, and a positional predicate's walk
//! (behind `xslt'; by name, `cargo test -p weft-xpath-ir --features xslt
//! --test positional_access_0645').
//!
//! THE RATCHET (the counting allocator on this thread,
//! xdm::metered::allocated, never the time), each cell at N and 2N:
//!   S `count(for $i in 1 to $n return $x[$i][1])', $x declared
//!     xs:integer* — XT-Speedo's micro-subscripting without its sum: six
//!     allocations an iteration at cl plan-0645's base (24,069 at 2N), none
//!     after (71: the subscript read in place, the for's one binding, the
//!     for's body — a constant, the subscript's one item — appended to its
//!     result without a sequence of its own; each an allocation an
//!     iteration), held under 100 (H2 registered four an iteration,
//!     16,200);
//!   U `sum($x)' over N integers — an allocation an item at the base (each
//!     addition a sequence; 4,043 at 2N), 43 after, held under 100;
//!   T `count(//row/preceding-sibling::row[position() < 4])' —
//!     xsltmark-trend's step: the whole sibling axis collected for each row
//!     at the base (bytes 3.97x as N doubles), 2.00x after, held to 2.5x.
//!
//! THE CELLS (tests/data/plan_0645_cells.tsv, piece a): each a stylesheet
//! over a small source, its expectation the CL engine's answer (XPath 3.1
//! §3.3.3's positions, F&O 3.1 §14.4.5's fn:sum).
#![cfg(feature = "xslt")]

mod support_0645;

use support_0645::{cells, hold, Ratchet};
use xdm::metered::Counting;

#[global_allocator]
static METER: Counting = Counting;

fn n(n: usize) -> String {
    format!("<n>{n}</n>")
}

fn rows(n: usize) -> String {
    let mut s = String::from("<table>");
    for i in 0..n {
        s.push_str(&format!("<row>{i}</row>"));
    }
    s.push_str("</table>");
    s
}

const SHEET_S: &str = r#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xmlns:xs="http://www.w3.org/2001/XMLSchema" version="3.0">
  <xsl:output method="text"/>
  <xsl:template match="/">
    <xsl:variable name="n" as="xs:integer" select="xs:integer(*)"/>
    <xsl:variable name="x" as="xs:integer*" select="for $i in 1 to $n return 1"/>
    <xsl:value-of select="count(for $i in 1 to $n return $x[$i][1])"/>
  </xsl:template>
</xsl:stylesheet>"#;

const SHEET_U: &str = r#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xmlns:xs="http://www.w3.org/2001/XMLSchema" version="3.0">
  <xsl:output method="text"/>
  <xsl:template match="/">
    <xsl:variable name="x" as="xs:integer*" select="1 to xs:integer(*)"/>
    <xsl:value-of select="sum($x)"/>
  </xsl:template>
</xsl:stylesheet>"#;

const SHEET_T: &str = r#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="1.0">
  <xsl:output method="text"/>
  <xsl:template match="/"><xsl:value-of select="count(//row/preceding-sibling::row[position() &lt; 4])"/></xsl:template>
</xsl:stylesheet>"#;

const RATCHETS: &[Ratchet] = &[
    Ratchet { name: "S", sheet: |_| SHEET_S.to_string(), source: n, n: 2_000, what: "allocations", growth: 2.5, ceiling: 100, answer: |n| n.to_string() },
    Ratchet { name: "U", sheet: |_| SHEET_U.to_string(), source: n, n: 2_000, what: "allocations", growth: 2.5, ceiling: 100, answer: |n| (n * (n + 1) / 2).to_string() },
    Ratchet { name: "T", sheet: |_| SHEET_T.to_string(), source: rows, n: 200, what: "bytes and allocations", growth: 2.5, ceiling: 0, answer: |n| (n - 1).to_string() },
];

#[test]
fn each_access_cells_cost_grows_linearly_and_under_its_ceiling() {
    let failures = hold(RATCHETS);
    assert!(failures.is_empty(), "{}", failures.join("; "));
}

#[test]
fn each_access_cell_is_the_engines_answer() {
    let (n, failures) = cells("a");
    println!("{} of {n} cells CL's answer", n - failures.len());
    assert!(failures.is_empty(), "{} of {n} cells RED: {}", failures.len(), failures.join("; "));
}
