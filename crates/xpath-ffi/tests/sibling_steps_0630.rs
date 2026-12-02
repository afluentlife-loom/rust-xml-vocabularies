//! cl plan-0630 (decision 1060): THE ALLOCATION RATCHET over host XPath's
//! sibling steps with a constant positional predicate — cl plan-0600's
//! hot_paths_0600.rs, its measure: what each cell's evaluation allocates,
//! counted by the library's own allocator on the evaluating thread
//! (xdm::metered::allocated; the kernel's lock held), never its time,
//! measured at N and 2N rows; its bytes and allocations may grow at most
//! [`GROWTH`] times — at cl plan-0630's base each step collected the
//! parent's children, found the node among them and copied the rest, for
//! every node it was taken from, and grew four times — and at 2N its
//! allocations stay under the cell's CEILING, recorded at the repair with
//! a quarter's headroom (F 630, B 630 on aarch64-apple-darwin).
//!
//! The cells:
//!   F `count(//row/following-sibling::row[4])' (xsltmark patterns' second
//!     template's inner step, in an expression);
//!   B `count(//row[preceding-sibling::row[3]])' — the reverse axis, its
//!     third node nearest first, in a predicate.

use std::sync::Arc;
use xpath_ffi::{Document, Item, StaticContext, XPath};

/// The most a cell's bytes or allocations may grow when N doubles.
const GROWTH: f64 = 2.5;

struct Cell {
    name: &'static str,
    text: &'static str,
    n: usize,
    /// The most allocations the evaluation at 2N may make (0: growth alone).
    ceiling: u64,
    /// The cell's count at N.
    answer: fn(usize) -> i64,
}

fn rows(n: usize) -> String {
    let mut s = String::from("<table>");
    for i in 0..n {
        s.push_str(&format!("<row><id>{i:04}</id></row>"));
    }
    s.push_str("</table>");
    s
}

const CELLS: &[Cell] = &[
    Cell { name: "F", text: "count(//row/following-sibling::row[4])", n: 300, ceiling: 790, answer: |n| n as i64 - 4 },
    Cell { name: "B", text: "count(//row[preceding-sibling::row[3]])", n: 300, ceiling: 790, answer: |n| n as i64 - 3 },
];

/// One evaluation of CELL at N: (bytes, allocations, the count).
fn measure(cell: &Cell, n: usize) -> (u64, u64, i64) {
    let xp = XPath::compile(cell.text.into(), StaticContext::new()).expect("the cell compiles");
    let doc = Document::parse(rows(n)).expect("well-formed");
    let (b0, a0) = xdm::metered::allocated();
    let r = xp.evaluate_document(Arc::clone(&doc), Vec::new()).expect("the cell evaluates");
    let (b1, a1) = xdm::metered::allocated();
    let count = match r.first() {
        Some(Item::Integer { value, .. }) => *value,
        other => panic!("{}: {other:?}", cell.name),
    };
    (b1 - b0, a1 - a0, count)
}

#[test]
fn each_cells_cost_grows_linearly_and_under_its_ceiling() {
    // held: every compile, parse and evaluation on this thread
    let _held = xpath_ffi::kernel::lock();
    let mut failures = Vec::new();
    for cell in CELLS {
        let (b1, a1, v1) = measure(cell, cell.n);
        let (b2, a2, v2) = measure(cell, 2 * cell.n);
        let (gb, ga) = (b2 as f64 / b1.max(1) as f64, a2 as f64 / a1.max(1) as f64);
        println!("RATCHET-0630 {} n={} bytes {b1} allocations {a1} ({v1}); n={} bytes {b2} allocations {a2} ({v2}); growth {gb:.2}x {ga:.2}x; ceiling {}", cell.name, cell.n, 2 * cell.n, cell.ceiling);
        if v1 != (cell.answer)(cell.n) || v2 != (cell.answer)(2 * cell.n) {
            failures.push(format!("{}: {v1} and {v2}, not {} and {}", cell.name, (cell.answer)(cell.n), (cell.answer)(2 * cell.n)));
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
