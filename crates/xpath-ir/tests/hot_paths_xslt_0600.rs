//! cl plan-0600 (decision 1013; cl plan-0592 R3): THE ALLOCATION RATCHET
//! over the run-time compiler's pathological paths (behind `xslt', in every
//! green tier's `--features xslt' set since cl plan-0601; by name, `cargo
//! test -p weft-xpath-ir --features xslt --test hot_paths_xslt_0600'). Each cell's transform is measured at N and 2N by
//! the counting allocator on this thread (xdm::metered::allocated) and the
//! kernel's count of key comparisons (xdm::metered::comparisons: a search
//! that allocates nothing still compares), never by its time: its bytes,
//! allocations and comparisons may grow at most [`GROWTH`] times as N
//! doubles — each cell grew about four times in one of them at cl
//! plan-0600's base — and its allocations at 2N stay under its CEILING,
//! recorded at the repair with a quarter's headroom (M 6,419, X 7,277, G
//! 11,470 on aarch64-apple-darwin) — C's with a tenth (3,636), a vector a
//! comparison being 600 more.
//!
//! The cells (plan-0600's s1-sites.txt):
//!   M `match="row[id='k']"' over N rows — a step's predicates matched by
//!     evaluating the whole step from the candidate's parent, every sibling
//!     with the predicate (XT-Speedo's xsltmark-dbonerow, 103 GB);
//!   X xsl:map over N distinct keys — each key's duplicate check a linear
//!     search whose op:same-key copied both keys and both strings
//!     (map-wordmap1-1);
//!   G xsl:for-each-group group-by over N distinct keys — each key compared
//!     with every group so far (map-wordmap1-1);
//!   C N general comparisons in a stylesheet — the statically known
//!     namespaces collected into a vector for each (xsltmark-dbonerow, 28%
//!     of its bytes), which only the ceiling sees: it grows linearly;
//!   L (cl plan-0615, decision 1037) an xsl:map of N distinct keys made by
//!     xsl:for-each-group, then each key looked up by `$m(.)' — XMap's
//!     search linear over its entries, N²/2 comparisons (XT-Speedo's
//!     map-wordmap4-1, 5.27x CL), held by growth and by its COMPARES at 2N:
//!     with XMap's index a lookup one key hashed and one comparison, an
//!     entry indexed one hash (1,800 at 2N; allocations 22,943), each
//!     ceiling a quarter over;
//!   R (cl plan-0615) twenty rounds of map:contains then map:remove over an
//!     xsl:map of N keys — the index kept as an entry leaves it, never every
//!     key hashed again at the next lookup (map-wordmap5-0, 1.5x slower
//!     when the index was dropped): a removal copies the map (persistent),
//!     so its bytes grow with N either way and only COMPARES (a key's class
//!     hashed counts as one) sees twenty rebuilds (700 at 2N; allocations
//!     21,488; each ceiling a quarter over).
#![cfg(feature = "xslt")]

use xdm::arena::TreeArena;
use xdm::metered::Counting;
use xdm::rt::Item;
use xdm::Document;
use weft_xpath_ir::ctx::Dyn;
use weft_xpath_ir::xslt::transform::{run, Invocation};
use weft_xpath_ir::xslt::{compile_text, Resources};

#[global_allocator]
static METER: Counting = Counting;

/// The most a cell's bytes or allocations may grow when N doubles.
const GROWTH: f64 = 2.5;

struct None_;
impl Resources for None_ {
    fn read(&self, _uri: &str) -> Option<Vec<u8>> {
        None
    }
}

struct Cell {
    name: &'static str,
    sheet: &'static str,
    source: fn(usize) -> String,
    n: usize,
    /// The most allocations the transform at 2N may make.
    ceiling: u64,
    /// The most key comparisons it may make at 2N (0: growth alone).
    compares: u64,
}

const XSL: &str = "http://www.w3.org/1999/XSL/Transform";

fn rows(n: usize) -> String {
    let mut s = String::from("<table>");
    for i in 0..n {
        s.push_str(&format!("<row><id>{i:04}</id><name>n{i}</name></row>"));
    }
    s.push_str("</table>");
    s
}

fn words(n: usize) -> String {
    let mut s = String::from("<words>");
    for i in 0..n {
        s.push_str(&format!("<w>w{i}</w>"));
    }
    s.push_str("</words>");
    s
}

const CELLS: &[Cell] = &[
    Cell {
        name: "M",
        sheet: r#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="1.0">
  <xsl:template match="row[id='0042']"><hit><xsl:value-of select="name"/></hit></xsl:template>
  <xsl:template match="text()"/>
</xsl:stylesheet>"#,
        source: rows,
        n: 200,
        ceiling: 8_000,
        compares: 0,
    },
    Cell {
        name: "X",
        sheet: r#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="3.0" xmlns:map="http://www.w3.org/2005/xpath-functions/map">
  <xsl:template match="/">
    <xsl:variable name="m" as="map(*)"><xsl:map><xsl:for-each select="//w"><xsl:map-entry key="string(.)" select="1"/></xsl:for-each></xsl:map></xsl:variable>
    <out><xsl:value-of select="map:size($m)"/></out>
  </xsl:template>
</xsl:stylesheet>"#,
        source: words,
        n: 300,
        ceiling: 9_100,
        compares: 0,
    },
    Cell {
        name: "C",
        sheet: r#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="2.0">
  <xsl:template match="/"><out><xsl:value-of select="count(//w[. = 'w1'])"/></out></xsl:template>
</xsl:stylesheet>"#,
        source: words,
        n: 300,
        ceiling: 4_000,
        compares: 0,
    },
    Cell {
        name: "G",
        sheet: r#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="2.0">
  <xsl:template match="/">
    <out><xsl:for-each-group select="//w" group-by="string(.)"><g/></xsl:for-each-group></out>
  </xsl:template>
</xsl:stylesheet>"#,
        source: words,
        n: 300,
        ceiling: 14_300,
        compares: 0,
    },
    Cell {
        name: "L",
        sheet: r#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="3.0" xmlns:xs="http://www.w3.org/2001/XMLSchema">
  <xsl:template match="/">
    <xsl:variable name="m" as="map(xs:string, element()*)"><xsl:map><xsl:for-each-group select="//w" group-by="string(.)"><xsl:map-entry key="current-grouping-key()" select="current-group()"/></xsl:for-each-group></xsl:map></xsl:variable>
    <out><xsl:value-of select="sum(//w/count($m(string(.))))"/></out>
  </xsl:template>
</xsl:stylesheet>"#,
        source: words,
        n: 300,
        ceiling: 28_700,
        compares: 2_250,
    },
    Cell {
        name: "R",
        sheet: r#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="3.0" xmlns:map="http://www.w3.org/2005/xpath-functions/map">
  <xsl:template match="/">
    <xsl:variable name="m" as="map(*)"><xsl:map><xsl:for-each select="//w"><xsl:map-entry key="string(.)" select="1"/></xsl:for-each></xsl:map></xsl:variable>
    <out><xsl:iterate select="(//w)[position() le 20]"><xsl:param name="m" select="$m" as="map(*)"/><xsl:on-completion><n><xsl:value-of select="map:size($m)"/></n></xsl:on-completion><xsl:next-iteration><xsl:with-param name="m" select="if (map:contains($m, string(.))) then map:remove($m, string(.)) else $m"/></xsl:next-iteration></xsl:iterate></out>
  </xsl:template>
</xsl:stylesheet>"#,
        source: words,
        n: 300,
        ceiling: 26_900,
        compares: 875,
    },
];

/// CELL's transform over its source for N: (bytes, allocations, key
/// comparisons, the result's root's first element's child count).
fn measure(cell: &Cell, n: usize) -> (u64, u64, u64, usize) {
    assert!(cell.sheet.contains(XSL));
    let sheet = compile_text(cell.sheet, "file:///plan-0600.xsl", &None_).expect("the cell's stylesheet compiles");
    let arena = TreeArena::new();
    let mut d = Dyn::empty();
    d.arena = Some(&arena);
    let doc: &Document = arena.alloc(Document::parse_at(&(cell.source)(n), "file:///plan-0600.xml").expect("well-formed"));
    let source = Item::Node(weft_xpath_ir::xslt::transform::strip(&sheet, doc, &d).root_ref());
    let ((b0, a0), c0) = (xdm::metered::allocated(), xdm::metered::comparisons());
    let out = run(&sheet, &d, Invocation { source: Some(source), ..Invocation::default() }).expect("the cell transforms");
    let ((b1, a1), c1) = (xdm::metered::allocated(), xdm::metered::comparisons());
    let tree = out.tree.as_ref().expect("a tree");
    let kids = tree.root().children().first().map_or(0, |e| e.children().len());
    (b1 - b0, a1 - a0, c1 - c0, kids)
}

#[test]
fn each_cells_cost_grows_linearly_and_under_its_ceiling() {
    let mut failures = Vec::new();
    for cell in CELLS {
        let (b1, a1, c1, k1) = measure(cell, cell.n);
        let (b2, a2, c2, k2) = measure(cell, 2 * cell.n);
        let grew = |x: u64, y: u64| y as f64 / x.max(1) as f64;
        let (gb, ga, gc) = (grew(b1, b2), grew(a1, a2), grew(c1, c2));
        println!("RATCHET-0600 {} n={} bytes {b1} allocations {a1} comparisons {c1} ({k1}); n={} bytes {b2} allocations {a2} comparisons {c2} ({k2}); growth {gb:.2}x {ga:.2}x {gc:.2}x; ceiling {}", cell.name, cell.n, 2 * cell.n, cell.ceiling);
        if gb > GROWTH || ga > GROWTH || gc > GROWTH {
            failures.push(format!("{}: bytes grew {gb:.2}x, allocations {ga:.2}x, key comparisons {gc:.2}x as N doubled (at most {GROWTH}x)", cell.name));
        }
        if cell.ceiling > 0 && a2 > cell.ceiling {
            failures.push(format!("{}: {a2} allocations at n={}, over the ceiling {}", cell.name, 2 * cell.n, cell.ceiling));
        }
        if cell.compares > 0 && c2 > cell.compares {
            failures.push(format!("{}: {c2} key comparisons at n={}, over the ceiling {}", cell.name, 2 * cell.n, cell.compares));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("; "));
}
