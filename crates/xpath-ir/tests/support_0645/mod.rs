//! cl plan-0645: what its three test files share — a cell's transform
//! measured (bytes and allocations by the counting allocator on this
//! thread, xdm::metered::allocated; the match patterns tried,
//! xdm::metered::tries), and the correctness table
//! (tests/data/plan_0645_cells.tsv, cl plan-0645's instruments/cells.py and
//! table.py), each row's expectation the CL engine's answer or `!CODE', its
//! error.
#![allow(dead_code)]

use xdm::arena::TreeArena;
use xdm::rt::Item;
use xdm::Document;
use weft_xpath_ir::ctx::Dyn;
use weft_xpath_ir::xslt::transform::{run, strip, Invocation};
use weft_xpath_ir::xslt::{compile_text, Resources};

pub const TABLE: &str = include_str!("../data/plan_0645_cells.tsv");

/// A cell's one imported module, m.xsl beside it, or nothing.
pub struct Module<'a>(pub &'a str);
impl Resources for Module<'_> {
    fn read(&self, uri: &str) -> Option<Vec<u8>> {
        (uri.ends_with("/m.xsl") && !self.0.is_empty()).then(|| self.0.as_bytes().to_vec())
    }
}

/// The work one transform did.
#[derive(Clone, Copy, Debug)]
pub struct Work {
    pub bytes: u64,
    pub allocations: u64,
    pub tries: u64,
}

/// SHEET over SOURCE: the work of the transform alone (its compile and
/// the source's parse outside it) and the principal result serialized.
pub fn measure(sheet: &str, source: &str) -> (Work, String) {
    let sheet = compile_text(sheet, "file:///plan-0645/cell.xsl", &Module("")).expect("the cell's stylesheet compiles");
    let arena = TreeArena::new();
    let mut d = Dyn::empty();
    d.arena = Some(&arena);
    let doc: &Document = arena.alloc(Document::parse_at(source, "file:///plan-0645/source.xml").expect("well-formed"));
    let source = Item::Node(strip(&sheet, doc, &d).root_ref());
    let ((b0, a0), t0) = (xdm::metered::allocated(), xdm::metered::tries());
    let out = run(&sheet, &d, Invocation { source: Some(source), ..Invocation::default() }).expect("the cell transforms");
    let ((b1, a1), t1) = (xdm::metered::allocated(), xdm::metered::tries());
    let tree = out.tree.as_ref().expect("a tree");
    let text = weft_xpath_ir::serfn::serialize_document_checked(tree, &out.params).expect("serializes");
    (Work { bytes: b1 - b0, allocations: a1 - a0, tries: t1 - t0 }, text)
}

/// A ratchet cell: its stylesheet over its source at a size and twice it
/// (the size the source's, or the stylesheet's own: its rules), the work
/// of the second held to a growth over the first and to a ceiling.
pub struct Ratchet {
    pub name: &'static str,
    /// The stylesheet at a size.
    pub sheet: fn(usize) -> String,
    /// The source at a size.
    pub source: fn(usize) -> String,
    pub n: usize,
    /// What the cell holds: "allocations", "bytes and allocations" or
    /// "tries".
    pub what: &'static str,
    /// The most the held count may grow when the size doubles.
    pub growth: f64,
    /// The most the held count at 2N may be (0: growth alone).
    pub ceiling: u64,
    /// The result at a size.
    pub answer: fn(usize) -> String,
}

/// Each cell of CELLS measured; its RATCHET-0645 line printed; the
/// failures.
pub fn hold(cells: &[Ratchet]) -> Vec<String> {
    let mut failures = Vec::new();
    for c in cells {
        let (w1, r1) = measure(&(c.sheet)(c.n), &(c.source)(c.n));
        let (w2, r2) = measure(&(c.sheet)(2 * c.n), &(c.source)(2 * c.n));
        let grew = |x: u64, y: u64| y as f64 / x.max(1) as f64;
        let (gb, ga, gt) = (grew(w1.bytes, w2.bytes), grew(w1.allocations, w2.allocations), grew(w1.tries, w2.tries));
        println!(
            "RATCHET-0645 {} n={} bytes {} allocations {} tries {}; n={} bytes {} allocations {} tries {}; growth {gb:.2}x {ga:.2}x {gt:.2}x; holds {} to {:.2}x, ceiling {}",
            c.name, c.n, w1.bytes, w1.allocations, w1.tries, 2 * c.n, w2.bytes, w2.allocations, w2.tries, c.what, c.growth, c.ceiling
        );
        if r1 != (c.answer)(c.n) || r2 != (c.answer)(2 * c.n) {
            failures.push(format!("{}: {r1:?} and {r2:?}, not {:?} and {:?}", c.name, (c.answer)(c.n), (c.answer)(2 * c.n)));
        }
        let (g, at2) = match c.what {
            "tries" => (gt, w2.tries),
            "allocations" => (ga, w2.allocations),
            _ => (gb.max(ga), w2.allocations),
        };
        if g > c.growth {
            failures.push(format!("{}: its {} grew {g:.2}x as N doubled (at most {:.2}x)", c.name, c.what, c.growth));
        }
        if c.ceiling > 0 && at2 > c.ceiling {
            failures.push(format!("{}: {at2} {} at n={}, over the ceiling {}", c.name, if c.what == "tries" { "tries" } else { "allocations" }, 2 * c.n, c.ceiling));
        }
    }
    failures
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

/// Route A's answer to a cell: the principal result serialized, or
/// `!CODE', its error's code.
fn answer(id: &str, sheet: &str, source: &str, module: &str) -> String {
    let r = (|| {
        let sheet = compile_text(sheet, &format!("file:///cells/{id}/{id}.xsl"), &Module(module)).map_err(|e| e.code)?;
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

/// The table's rows of PIECE, each route A's answer against CL's: the
/// count and the failures.
pub fn cells(piece: &str) -> (usize, Vec<String>) {
    let mut failures = Vec::new();
    let mut n = 0;
    for line in TABLE.lines().filter(|l| !l.starts_with('#')) {
        let f: Vec<&str> = line.split('\t').collect();
        let [id, p, section, sheet, source, module, expected] = f[..] else { panic!("a row of seven fields: {line}") };
        if p != piece {
            continue;
        }
        n += 1;
        let got = answer(id, &unescape(sheet), &unescape(source), &unescape(module));
        if got != unescape(expected) {
            failures.push(format!("{id} ({section}): {got:?}, CL {:?}", unescape(expected)));
        }
    }
    (n, failures)
}
