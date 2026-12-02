//! cl plan-0628 (decisions 1058, 1062, 1064's Rust part): route A's small
//! browser gaps, held by cells — cl docs/investigations/plan-0628/
//! instruments/cells.py's table (tests/data/browser_gaps_0628.tsv), each
//! cell's expectation CL's answer with the browser profile off and the
//! profile's (libxslt's, or the browsers') with it on (cl
//! plan-0628/s1-cells.txt says which, cell by cell). One test per piece:
//!
//!   a  document() of a missing, malformed or refused resource: FODC0002,
//!      and under the profile no node for it (XSLT 3.0 §20.1)
//!   b  exsl:node-set (EXSLT common; decision 1064)
//!   c  disable-output-escaping (XSLT 3.0 §26.2)
//!   d  §26's default output method with no xsl:output naming one
//!   e  html URI attributes under the profile escaped as libxslt escapes them
//!   f  xsl:sort's collation (XSLT 3.0 §13.1.3): case-order and lang; under
//!      the profile, the browsers' default
//!   g  a duplicate map key: XTDE3365 in an XSLT 3.0 stylesheet (XSLT 3.0
//!      §21.4), XQDY0137 in XQuery and a 4.0 stylesheet (host XPath's cell
//!      is xpath-ffi's tests/map_code_0628.rs)
//!
//! With CELLS_OUT set, `answers' writes every cell's answer there (the
//! cells table's route A column).
#![cfg(feature = "xslt")]

use std::collections::HashMap;
use xdm::arena::TreeArena;
use xdm::rt::Item;
use weft_xpath_ir::ctx::{DocSource, Dyn};
use weft_xpath_ir::xslt::transform::{run, strip, Invocation};
use weft_xpath_ir::xslt::{compile_text, Resources};

const TABLE: &str = include_str!("data/browser_gaps_0628.tsv");
const BASE: &str = "file:///cells/";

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

struct Cell {
    id: String,
    piece: String,
    profile: bool,
    kind: String,
    source: String,
    check: String,
    argument: String,
    text: String,
}

/// The table's files (by name) and cells.
fn table() -> (HashMap<String, Vec<u8>>, Vec<Cell>) {
    let mut files = HashMap::new();
    let mut cells = Vec::new();
    for line in TABLE.lines().filter(|l| !l.starts_with('#') && !l.is_empty()) {
        let f: Vec<&str> = line.split('\t').collect();
        if f[0] == "file" {
            files.insert(f[1].to_string(), unescape(f[2]).into_bytes());
            continue;
        }
        let c = Cell { id: f[0].into(), piece: f[1].into(), profile: f[2] == "on", kind: f[3].into(), source: f[4].into(), check: f[5].into(), argument: unescape(f[6]), text: unescape(f[7]) };
        files.insert(format!("{}.xsl", c.id), c.text.clone().into_bytes());
        cells.push(c);
    }
    (files, cells)
}

/// The cells' files at file:///cells/NAME; nothing else (a network URI, a
/// missing file: no document).
struct Files<'a>(&'a HashMap<String, Vec<u8>>);

impl DocSource for Files<'_> {
    fn path_of(&self, uri: &str) -> Option<String> {
        uri.strip_prefix(BASE).map(str::to_string)
    }
    fn bytes(&self, path: &str) -> Option<&[u8]> {
        self.0.get(path).map(Vec::as_slice)
    }
}

impl Resources for Files<'_> {
    fn read(&self, uri: &str) -> Option<Vec<u8>> {
        self.0.get(uri.strip_prefix(BASE)?).cloned()
    }
}

/// Route A's answer to C: the principal result serialized, or the error's code.
fn answer(c: &Cell, files: &HashMap<String, Vec<u8>>) -> Result<String, String> {
    if c.kind == "xquery" {
        return weft_xpath_ir::xquery::evaluate_text(&c.text).map_err(|e| e.split_whitespace().next().unwrap_or("").to_string());
    }
    let fs = Files(files);
    let sheet = compile_text(&c.text, &format!("{BASE}{}.xsl", c.id), &fs).map_err(|e| e.code)?;
    let arena = TreeArena::new();
    let mut d = Dyn::empty();
    d.arena = Some(&arena);
    d.docs = Some(&fs);
    d.xsl.browser_profile.set(c.profile);
    *d.xsl.sheet.borrow_mut() = Some(std::sync::Arc::clone(&sheet));
    let doc = d.document(&format!("{BASE}{}", c.source)).map_err(|e| e.code)?.expect("the cell's source");
    let source = Some(Item::Node(strip(&sheet, doc, &d).root_ref()));
    let out = run(&sheet, &d, Invocation { source, ..Invocation::default() }).map_err(|e| e.code)?;
    let tree = out.tree.expect("a tree");
    weft_xpath_ir::serfn::serialize_document_checked(&tree, &out.params).map_err(|e| e.code)
}

fn holds(c: &Cell, got: &Result<String, String>) -> bool {
    match (c.check.as_str(), got) {
        ("err", Err(code)) => *code == c.argument,
        ("eq", Ok(s)) => s.strip_suffix('\n').unwrap_or(s) == c.argument,
        ("has", Ok(s)) => s.contains(&c.argument),
        ("not", Ok(s)) => !s.contains(&c.argument),
        _ => false,
    }
}

/// Every cell of PIECE route A runs, each held to its expectation.
fn piece(p: &str) {
    let (files, cells) = table();
    let mut red = Vec::new();
    let mut n = 0;
    for c in cells.iter().filter(|c| c.piece == p && c.kind != "xpath") {
        n += 1;
        let got = answer(c, &files);
        if !holds(c, &got) {
            red.push(format!("{} ({} {:?}): {:?}", c.id, c.check, c.argument, got));
        }
    }
    assert!(n > 0, "no cells of {p}");
    assert!(red.is_empty(), "{} of {n} cells of {p} RED:\n  {}", red.len(), red.join("\n  "));
}

#[test]
fn a_document_recovery() {
    piece("a");
}

#[test]
fn b_exsl_node_set() {
    piece("b");
}

#[test]
fn c_disable_output_escaping() {
    piece("c");
}

#[test]
fn d_default_output_method() {
    piece("d");
}

#[test]
fn e_html_uri_escaping() {
    piece("e");
}

#[test]
fn f_sort_collation() {
    piece("f");
}

#[test]
fn g_map_duplicate_code() {
    piece("g");
}

#[test]
fn answers() {
    let Some(out) = xdm::host::var("CELLS_OUT") else { return };
    let (files, cells) = table();
    let mut rows = String::new();
    for c in cells.iter().filter(|c| c.kind != "xpath") {
        let got = answer(c, &files);
        let shown = match &got {
            Ok(s) => format!("ok\t{}", s.replace('\\', "\\\\").replace('\t', "\\t").replace('\n', "\\n")),
            Err(code) => format!("error\t{code}"),
        };
        rows.push_str(&format!("{}\t{}\t{shown}\n", c.id, if holds(c, &got) { "HOLDS" } else { "RED" }));
    }
    std::fs::write(out, rows).expect("CELLS_OUT written");
}
