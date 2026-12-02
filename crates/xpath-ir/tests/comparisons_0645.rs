//! cl plan-0645 (decisions 1094, 1097, 1116): general comparisons in a
//! filter — the XMark joins' shapes (behind `xslt'; by name, `cargo test -p
//! weft-xpath-ir --features xslt --test comparisons_0645').
//!
//! THE RATCHET (the counting allocator on this thread,
//! xdm::metered::allocated, never the time), each cell at N and 2N:
//!   H `count(//initial[current()/income > (5 * . + $z)])' for each of N
//!     persons over N auctions — xmark q11's predicate, whose
//!     focus-independent side was evaluated again for every initial at cl
//!     plan-0645's base, its per-item side reading a variable (so no join
//!     index is built over it: the hoisting's own cell) — 332,315
//!     allocations at 2N at the base, 133,973 after; the pairs are N², so
//!     its growth is held to 4.5x and its allocations at 2N under 167,000
//!     (a quarter over);
//!   O `count(//initial[current()/income > (5 * .)])', xmark q11's own
//!     predicate: an ordered comparison whose per-item values are doubles —
//!     quadratic at the base (303,506 allocations at 2N), its sorted index
//!     built once and probed per person after (4,449); held to 2.5x and
//!     under 5,600;
//!   Q `count(/site/auctions/a/initial[current()/income > (5 * .)])',
//!     xmark q11's own path: one initial an auction, so a filter for each
//!     auction's one child — no input a join index is built over unless
//!     the step's predicate is applied once over its whole result (the
//!     auctions being siblings in document order): 216,386 allocations at
//!     2N at the base, 20,049 after — each person's path still collects
//!     every auction's child list, as at the base, so its growth is held to
//!     4.5x and its allocations under 25,100 (a quarter over);
//!   X `$ys < //row/@n' once, N integers against N rows' attributes, no
//!     pair holding — every pair compared, each atomizing its attribute
//!     again, at the base (3.98x as N doubles; 321,267 allocations at 2N),
//!     the extremes compared after (1,283); held to 2.5x;
//!   J `count(//a[buyer/@person = current()/@id])' for each of N persons
//!     over N auctions — xmark q8's join, quadratic at the base (233,751
//!     allocations at 2N, 3.95x per doubling), its index built once and
//!     probed per person after (3,763, 2.05x); its allocations held to 2.5x
//!     and under 4,700 (its bytes stay quadratic: each person's `//a' is a
//!     vector of the N auctions).
//!
//! THE CELLS (tests/data/plan_0645_cells.tsv, piece j): each a stylesheet
//! over a small source, its expectation the CL engine's answer (XPath 3.1
//! §3.7.2: the existential comparison, its casts, its errors and the
//! default collation).
#![cfg(feature = "xslt")]

mod support_0645;

use support_0645::{cells, hold, Ratchet};
use xdm::metered::Counting;

#[global_allocator]
static METER: Counting = Counting;

fn site(n: usize) -> String {
    let mut s = String::from("<site><people>");
    for i in 0..n {
        s.push_str(&format!("<person id=\"p{i}\"><income>{}</income></person>", 1000 * (i % 7)));
    }
    s.push_str("</people><auctions>");
    for i in 0..n {
        s.push_str(&format!("<a><buyer person=\"p{}\"/><initial>{}</initial></a>", (i * 3) % n, i % 5));
    }
    s.push_str("</auctions></site>");
    s
}

fn rows(n: usize) -> String {
    let mut s = String::from("<table>");
    for i in 0..n {
        s.push_str(&format!("<row n=\"{i}\"/>"));
    }
    s.push_str("</table>");
    s
}

const SHEET_H: &str = r#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="1.0">
  <xsl:output method="text"/>
  <xsl:variable name="z" select="0"/>
  <xsl:template match="/"><xsl:for-each select="//person"><xsl:value-of select="count(//initial[current()/income &gt; (5 * . + $z)])"/>,</xsl:for-each></xsl:template>
</xsl:stylesheet>"#;

const SHEET_O: &str = r#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="1.0">
  <xsl:output method="text"/>
  <xsl:template match="/"><xsl:for-each select="//person"><xsl:value-of select="count(//initial[current()/income &gt; (5 * .)])"/>,</xsl:for-each></xsl:template>
</xsl:stylesheet>"#;

const SHEET_Q: &str = r#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="1.0">
  <xsl:output method="text"/>
  <xsl:template match="/"><xsl:for-each select="//person"><xsl:value-of select="count(/site/auctions/a/initial[current()/income &gt; (5 * .)])"/>,</xsl:for-each></xsl:template>
</xsl:stylesheet>"#;

const SHEET_X: &str = r#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="3.0">
  <xsl:output method="text"/>
  <xsl:template match="/"><xsl:variable name="ys" select="count(//row) to 2 * count(//row)"/><xsl:value-of select="$ys &lt; //row/@n"/></xsl:template>
</xsl:stylesheet>"#;

const SHEET_J: &str = r#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="1.0">
  <xsl:output method="text"/>
  <xsl:template match="/"><xsl:for-each select="//person"><xsl:value-of select="count(//a[buyer/@person = current()/@id])"/>,</xsl:for-each></xsl:template>
</xsl:stylesheet>"#;

fn h_answer(n: usize) -> String {
    (0..n).map(|i| (0..n).filter(|j| (1000 * (i % 7)) as f64 > 5.0 * (j % 5) as f64).count().to_string() + ",").collect()
}

fn j_answer(n: usize) -> String {
    (0..n).map(|i| (0..n).filter(|j| (j * 3) % n == i).count().to_string() + ",").collect()
}

const RATCHETS: &[Ratchet] = &[
    Ratchet { name: "H", sheet: |_| SHEET_H.to_string(), source: site, n: 60, what: "allocations", growth: 4.5, ceiling: 167_000, answer: h_answer },
    Ratchet { name: "O", sheet: |_| SHEET_O.to_string(), source: site, n: 60, what: "allocations", growth: 2.5, ceiling: 5_600, answer: h_answer },
    Ratchet { name: "Q", sheet: |_| SHEET_Q.to_string(), source: site, n: 60, what: "allocations", growth: 4.5, ceiling: 25_100, answer: h_answer },
    Ratchet { name: "X", sheet: |_| SHEET_X.to_string(), source: rows, n: 200, what: "bytes and allocations", growth: 2.5, ceiling: 0, answer: |_| "false".to_string() },
    Ratchet { name: "J", sheet: |_| SHEET_J.to_string(), source: site, n: 60, what: "allocations", growth: 2.5, ceiling: 4_700, answer: j_answer },
];

#[test]
fn each_comparison_cells_cost_grows_as_held_and_under_its_ceiling() {
    let failures = hold(RATCHETS);
    assert!(failures.is_empty(), "{}", failures.join("; "));
}

#[test]
fn each_comparison_cell_is_the_engines_answer() {
    let (n, failures) = cells("j");
    println!("{} of {n} cells CL's answer", n - failures.len());
    assert!(failures.is_empty(), "{} of {n} cells RED: {}", failures.len(), failures.join("; "));
}
