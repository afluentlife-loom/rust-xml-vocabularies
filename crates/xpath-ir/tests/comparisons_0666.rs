//! cl plan-0666: route A against the CL engine's answers
//! (tests/data/plan_0666_cells.tsv, cl plan-0666's instruments/cells.py and
//! table.py, CL's answers measured cold) — c: comparisons under a declared
//! default collation (XPath 3.1 §3.7.1, §3.7.2, strings compared in XPath 3.1 §2.1.1's
//! default collation; XQuery's default collation declaration, XSLT 3.0
//! §3.7.1's [xsl:]default-collation), and the functions, sorts and order-bys that
//! read it; k: the join conditions beside CL's (cl plan-0651 F4); d: cl
//! plan-0645's d13 restored, match="(a|b)[1]" (XSLT 3.0 §5.5.3); n: cl
//! plan-0668's n10 under xsl:next-match (XSLT 3.0 §6.5 splits a template
//! rule only for a top-level union). Each row's expectation is CL's answer
//! or `!CODE', its error.
//!
//! THE RATCHET (the counting allocator on this thread, never the time; cl
//! plan-0645's support), each cell at N and 2N:
//!   JC cl plan-0645's J — `count(//a[buyer/@person = current()/@id])' for
//!     each of N persons over N auctions, xmark q8's join — under a
//!     declared primary-strength UCA default collation, which the join
//!     index refused at cl plan-0666's base (every pair compared);
//!   KI `count(//row[xs:integer(@n) < xs:integer(current()/@n)])' for each
//!     of N rows: integer keys, which CL's sort-merge join takes (cl
//!     plan-0651 F4: one numeric kind, integer or double) and route A's
//!     sorted side, doubles only, refused at the base.
#![cfg(feature = "xslt")]

mod support_0645;

use support_0645::{hold, Ratchet};
use xdm::metered::Counting;

#[global_allocator]
static METER: Counting = Counting;

use weft_xpath_ir::ctx::Dyn;
use weft_xpath_ir::xslt::transform::{run, strip, Invocation};
use weft_xpath_ir::xslt::{compile_text, Resources};
use xdm::arena::TreeArena;
use xdm::rt::Item;
use xdm::Document;

const TABLE: &str = include_str!("data/plan_0666_cells.tsv");

struct NoModules;
impl Resources for NoModules {
    fn read(&self, _uri: &str) -> Option<Vec<u8>> {
        None
    }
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

/// The code of an error's text: its first code-shaped word.
fn code_of(text: &str) -> String {
    text.split(|c: char| !c.is_ascii_alphanumeric())
        .find(|w| w.len() == 8 && w[..4].chars().all(|c| c.is_ascii_uppercase()) && w[4..].chars().all(|c| c.is_ascii_digit()))
        .unwrap_or("?")
        .to_string()
}

/// Route A's answer to an XSLT cell: the principal result serialized, or
/// `!CODE'.
fn transform(id: &str, sheet: &str, source: &str) -> String {
    let r = (|| {
        let sheet = compile_text(sheet, &format!("file:///cells/{id}/{id}.xsl"), &NoModules).map_err(|e| e.code)?;
        let arena = TreeArena::new();
        let mut d = Dyn::empty();
        d.arena = Some(&arena);
        let doc: &Document = arena.alloc(Document::parse_at(source, &format!("file:///cells/{id}/source.xml")).map_err(|e| e.code)?);
        let source = Some(Item::Node(strip(&sheet, doc, &d).root_ref()));
        let out = run(&sheet, &d, Invocation { source, ..Invocation::default() }).map_err(|e| e.code)?;
        let tree = out.tree.expect("a tree");
        weft_xpath_ir::serfn::serialize_document_checked(&tree, &out.params).map_err(|e| e.code)
    })();
    r.unwrap_or_else(|code| format!("!{code}"))
}

/// Route A's answer to a query cell: its one string, or `!CODE'.
fn query(text: &str) -> String {
    match weft_xpath_ir::xquery::evaluate_text_message(text, false) {
        Ok(s) => s.strip_prefix('"').and_then(|s| s.strip_suffix('"')).map(|s| s.replace("\"\"", "\"")).unwrap_or(s),
        Err(e) => format!("!{}", code_of(&e)),
    }
}

/// The table's rows of PIECE, each route A's answer against CL's: the
/// count and the failures.
fn cells(piece: &str) -> (usize, Vec<String>) {
    let mut failures = Vec::new();
    let mut n = 0;
    for line in TABLE.lines().filter(|l| !l.starts_with('#')) {
        let f: Vec<&str> = line.split('\t').collect();
        let [id, p, section, kind, text, source, expected] = f[..] else { panic!("a row of seven fields: {line}") };
        if p != piece {
            continue;
        }
        n += 1;
        let got = if kind == "q" { query(&unescape(text)) } else { transform(id, &unescape(text), &unescape(source)) };
        let expected = unescape(expected);
        println!("CELL-0666 {id} {} route A {got:?} CL {expected:?}", if got == expected { "AGREE" } else { "DIFF" });
        if got != expected {
            failures.push(format!("{id} ({section}): {got:?}, CL {expected:?}"));
        }
    }
    (n, failures)
}

#[test]
fn default_collation_cells_at_cl() {
    let (n, failures) = cells("c");
    assert_eq!(n, 36);
    assert!(failures.is_empty(), "{} of {n}:\n{}", failures.len(), failures.join("\n"));
}

#[test]
fn join_condition_cells_at_cl() {
    let (n, failures) = cells("k");
    assert_eq!(n, 10);
    assert!(failures.is_empty(), "{} of {n}:\n{}", failures.len(), failures.join("\n"));
}

#[test]
fn union_pattern_cells_at_cl() {
    let (n, failures) = cells("d");
    assert_eq!(n, 1);
    assert!(failures.is_empty(), "{} of {n}:\n{}", failures.len(), failures.join("\n"));
}

/// n10 `(a|*)[@id]' under xsl:next-match: route A's pattern is one
/// Pattern::Generic, one rule (XSLT 3.0 §6.5: a template rule is split only
/// when its pattern is a top-level UnionExprP), so next-match from an `a'
/// goes on to the `*' rule below it — not, as CL's two rules make it, to the
/// same template again (cl plan-0668 F2; cl plan-0677 is CL's repair). The
/// control n11 `a[@id] | *[@id]', a top-level union, is two rules in both
/// engines and at CL's answer.
#[test]
fn next_match_over_a_filtered_union_is_one_rule() {
    let row = |id: &str| -> (String, String, String) {
        let line = TABLE.lines().find(|l| l.split('\t').next() == Some(id)).expect("the row");
        let f: Vec<&str> = line.split('\t').collect();
        (unescape(f[4]), unescape(f[5]), unescape(f[6]))
    };
    for (id, one_rule) in [
        ("n10-doc", ".[a1.][b1.][c1.][b2.][a2.]."),
        ("n10-r", "[r.][s1.][a3.][b3.][b4.][s2.][b5.][a4.][e2.][a5.][a6.][b6.][e3.][b7.]"),
    ] {
        let (sheet, source, cl) = row(id);
        let got = transform(id, &sheet, &source);
        println!("CELL-0666 {id} route A {got:?} CL {cl:?}");
        assert_eq!(got, one_rule, "{id}");
    }
    for id in ["n11-doc", "n11-r"] {
        let (sheet, source, cl) = row(id);
        assert_eq!(transform(id, &sheet, &source), cl, "{id}");
    }
}

fn site(n: usize) -> String {
    let mut s = String::from("<site><people>");
    for i in 0..n {
        s.push_str(&format!("<person id=\"p{i}\"/>"));
    }
    s.push_str("</people><auctions>");
    for i in 0..n {
        s.push_str(&format!("<a><buyer person=\"p{}\"/></a>", (i * 3) % n));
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

const SHEET_JC: &str = r#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" version="3.0" default-collation="http://www.w3.org/2013/collation/UCA?strength=primary">
  <xsl:output method="text"/>
  <xsl:template match="/"><xsl:for-each select="//person"><xsl:value-of select="count(//a[buyer/@person = current()/@id])"/>,</xsl:for-each></xsl:template>
</xsl:stylesheet>"#;

const SHEET_KI: &str = r#"<xsl:stylesheet xmlns:xsl="http://www.w3.org/1999/XSL/Transform" xmlns:xs="http://www.w3.org/2001/XMLSchema" version="3.0">
  <xsl:output method="text"/>
  <xsl:template match="/"><xsl:for-each select="//row"><xsl:value-of select="count(//row[xs:integer(@n) &lt; xs:integer(current()/@n)])"/>,</xsl:for-each></xsl:template>
</xsl:stylesheet>"#;

fn j_answer(n: usize) -> String {
    (0..n).map(|i| (0..n).filter(|j| (j * 3) % n == i).count().to_string() + ",").collect()
}

fn k_answer(n: usize) -> String {
    (0..n).map(|i| i.to_string() + ",").collect()
}

const RATCHETS: &[Ratchet] = &[
    Ratchet { name: "JC", sheet: |_| SHEET_JC.to_string(), source: site, n: 60, what: "allocations", growth: 2.5, ceiling: 0, answer: j_answer },
    Ratchet { name: "KI", sheet: |_| SHEET_KI.to_string(), source: rows, n: 60, what: "allocations", growth: 2.5, ceiling: 0, answer: k_answer },
];

#[test]
fn each_join_cells_cost_grows_as_held() {
    let failures = hold(RATCHETS);
    assert!(failures.is_empty(), "{}", failures.join("; "));
}
