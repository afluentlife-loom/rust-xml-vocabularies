//! cl plan-0630 (decision 1060; cl plan-0619 F6 and R6): positional match
//! patterns and positional axis steps (behind `xslt'; by name, `cargo test
//! -p weft-xpath-ir --features xslt --test positional_patterns_0630').
//!
//! THE ALLOCATION RATCHET (cl plan-0600's, hot_paths_xslt_0600.rs): each
//! cell's transform measured at N and 2N rows by the counting allocator on
//! this thread (xdm::metered::allocated), never by its time: its bytes and
//! allocations may grow at most [`GROWTH`] times as N doubles — each grew
//! about four times at cl plan-0630's base — and its allocations at 2N stay
//! under its CEILING, recorded at the repair with a quarter's headroom (P
//! 2,429, L 1,238, Q 4,441, S 1,238, E 440 on aarch64-apple-darwin). The
//! cells (cl plan-0630/s1-cells.txt):
//!   P `match="table/row[6]"' — a positional step matched by evaluating
//!     `child::row[6]' from the candidate's parent for every row tried, the
//!     parent's children collected each time (xsltmark patterns, 21 GB of
//!     its 26 over db10000.xml);
//!   L `match="row[last()]"' and Q `match="row[position() mod 50 = 1]"' —
//!     the same door for a predicate that reads the size or the position;
//!   S `match="row[following-sibling::row[4]]"' — a predicate that is not
//!     positional for its own step, whose inner step collected the parent's
//!     children (twice) before taking the fourth (xsltmark patterns' second
//!     template, 4.8 GB);
//!   E `count(//row/following-sibling::row[4])' — that inner step's door in
//!     an expression.
//!
//! THE CELLS (tests/data/positional_patterns_0630.tsv, cl plan-0630's
//! instruments/cells.py and table.py): each a stylesheet over a small
//! source, its expectation the CL engine's answer — p a positional match
//! pattern (XSLT 3.0 §5.5.3: positions counted as the equivalent expression
//! counts them), s an axis step with a positional predicate in an
//! expression (XPath 3.1 §3.3.3).
#![cfg(feature = "xslt")]

use xdm::arena::TreeArena;
use xdm::metered::Counting;
use xdm::rt::Item;
use xdm::Document;
use weft_xpath_ir::ctx::Dyn;
use weft_xpath_ir::xslt::transform::{run, strip, Invocation};
use weft_xpath_ir::xslt::{compile_text, Resources};

#[global_allocator]
static METER: Counting = Counting;

/// The most a cell's bytes or allocations may grow when N doubles.
const GROWTH: f64 = 2.5;

const TABLE: &str = include_str!("data/positional_patterns_0630.tsv");

struct None_;
impl Resources for None_ {
    fn read(&self, _uri: &str) -> Option<Vec<u8>> {
        None
    }
}

struct Ratchet {
    name: &'static str,
    sheet: &'static str,
    n: usize,
    /// The most allocations the transform at 2N may make (0: growth alone).
    ceiling: u64,
    /// The result's `out' children at N.
    answer: fn(usize) -> usize,
}

fn rows(n: usize) -> String {
    let mut s = String::from("<table>");
    for i in 0..n {
        s.push_str(&format!("<row><id>{i:04}</id><firstname>n{i}</firstname></row>"));
    }
    s.push_str("</table>");
    s
}

const RATCHETS: &[Ratchet] = &[
    Ratchet {
        name: "P",
        sheet: r#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="1.0">
  <xsl:template match="/"><out><xsl:apply-templates select="//row"/></out></xsl:template>
  <xsl:template match="table/row[6]"><hit/></xsl:template>
  <xsl:template match="row"/>
</xsl:stylesheet>"#,
        n: 200,
        ceiling: 3_040,
        answer: |_| 1,
    },
    Ratchet {
        name: "L",
        sheet: r#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="2.0">
  <xsl:template match="/"><out><xsl:apply-templates select="//row"/></out></xsl:template>
  <xsl:template match="row[last()]"><hit/></xsl:template>
  <xsl:template match="row"/>
</xsl:stylesheet>"#,
        n: 200,
        ceiling: 1_550,
        answer: |_| 1,
    },
    Ratchet {
        name: "Q",
        sheet: r#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="2.0">
  <xsl:template match="/"><out><xsl:apply-templates select="//row"/></out></xsl:template>
  <xsl:template match="row[position() mod 50 = 1]"><hit/></xsl:template>
  <xsl:template match="row"/>
</xsl:stylesheet>"#,
        n: 200,
        ceiling: 5_550,
        answer: |n| n / 50,
    },
    Ratchet {
        name: "S",
        sheet: r#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="1.0">
  <xsl:template match="/"><out><xsl:apply-templates select="//row"/></out></xsl:template>
  <xsl:template match="row[following-sibling::row[4]]"><hit/></xsl:template>
  <xsl:template match="row"/>
</xsl:stylesheet>"#,
        n: 200,
        ceiling: 1_550,
        answer: |n| n - 4,
    },
    Ratchet {
        name: "E",
        sheet: r#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="1.0">
  <xsl:template match="/"><out><xsl:value-of select="count(//row/following-sibling::row[4])"/></out></xsl:template>
</xsl:stylesheet>"#,
        n: 200,
        ceiling: 550,
        answer: |_| 1,
    },
];

/// CELL's transform over N rows: (bytes, allocations, the result's `out'
/// children).
fn measure(cell: &Ratchet, n: usize) -> (u64, u64, usize) {
    let sheet = compile_text(cell.sheet, "file:///plan-0630.xsl", &None_).expect("the cell's stylesheet compiles");
    let arena = TreeArena::new();
    let mut d = Dyn::empty();
    d.arena = Some(&arena);
    let doc: &Document = arena.alloc(Document::parse_at(&rows(n), "file:///plan-0630.xml").expect("well-formed"));
    let source = Item::Node(strip(&sheet, doc, &d).root_ref());
    let (b0, a0) = xdm::metered::allocated();
    let out = run(&sheet, &d, Invocation { source: Some(source), ..Invocation::default() }).expect("the cell transforms");
    let (b1, a1) = xdm::metered::allocated();
    let tree = out.tree.as_ref().expect("a tree");
    let kids = tree.root().children().first().map_or(0, |e| e.children().len());
    (b1 - b0, a1 - a0, kids)
}

#[test]
fn each_ratchet_cells_cost_grows_linearly_and_under_its_ceiling() {
    let mut failures = Vec::new();
    for cell in RATCHETS {
        let (b1, a1, k1) = measure(cell, cell.n);
        let (b2, a2, k2) = measure(cell, 2 * cell.n);
        let grew = |x: u64, y: u64| y as f64 / x.max(1) as f64;
        let (gb, ga) = (grew(b1, b2), grew(a1, a2));
        println!("RATCHET-0630 {} n={} bytes {b1} allocations {a1} ({k1}); n={} bytes {b2} allocations {a2} ({k2}); growth {gb:.2}x {ga:.2}x; ceiling {}", cell.name, cell.n, 2 * cell.n, cell.ceiling);
        if k1 != (cell.answer)(cell.n) || k2 != (cell.answer)(2 * cell.n) {
            failures.push(format!("{}: {k1} and {k2} results, not {} and {}", cell.name, (cell.answer)(cell.n), (cell.answer)(2 * cell.n)));
        }
        if gb > GROWTH || ga > GROWTH {
            failures.push(format!("{}: bytes grew {gb:.2}x, allocations {ga:.2}x as N doubled (at most {GROWTH}x)", cell.name));
        }
        if cell.ceiling > 0 && a2 > cell.ceiling {
            failures.push(format!("{}: {a2} allocations at n={}, over the ceiling {}", cell.name, 2 * cell.n, cell.ceiling));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("; "));
}

fn unescape(s: &str) -> String {
    let mut out = String::new();
    let mut cs = s.chars();
    while let Some(c) = cs.next() {
        if c == '\\' {
            match cs.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some(o) => out.push(o),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

/// Route A's answer to a cell: the principal result serialized, or the
/// error's code.
fn answer(id: &str, sheet: &str, source: &str) -> Result<String, String> {
    let sheet = compile_text(sheet, &format!("file:///cells/{id}.xsl"), &None_).map_err(|e| e.code)?;
    let arena = TreeArena::new();
    let mut d = Dyn::empty();
    d.arena = Some(&arena);
    let doc: &Document = arena.alloc(Document::parse_at(source, "file:///cells/source.xml").map_err(|e| e.code)?);
    let source = Some(Item::Node(strip(&sheet, doc, &d).root_ref()));
    let out = run(&sheet, &d, Invocation { source, ..Invocation::default() }).map_err(|e| e.code)?;
    let tree = out.tree.expect("a tree");
    weft_xpath_ir::serfn::serialize_document_checked(&tree, &out.params).map_err(|e| e.code)
}

#[test]
fn each_cell_is_the_engines_answer() {
    let mut failures = Vec::new();
    let mut n = 0;
    for line in TABLE.lines().filter(|l| !l.starts_with('#')) {
        let f: Vec<&str> = line.split('\t').collect();
        let [id, piece, section, sheet, source, expected] = f[..] else { panic!("a row of six fields: {line}") };
        n += 1;
        let got = answer(id, &unescape(sheet), &unescape(source));
        if got.as_deref() != Ok(unescape(expected).as_str()) {
            failures.push(format!("{id} ({piece}, {section}): {got:?}, CL {:?}", unescape(expected)));
        }
    }
    println!("{} of {n} cells CL's answer", n - failures.len());
    assert!(failures.is_empty(), "{} of {n} cells RED: {}", failures.len(), failures.join("; "));
}
