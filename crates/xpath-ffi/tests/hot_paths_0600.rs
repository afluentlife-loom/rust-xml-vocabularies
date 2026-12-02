//! cl plan-0600 (decision 1013; cl plan-0592 R3): THE ALLOCATION RATCHET
//! over host XPath's pathological paths — what each cell's evaluation
//! allocates, counted by the library's own allocator on the evaluating
//! thread (xdm::metered::allocated; the kernel's lock held, so the
//! evaluation runs on the caller's thread), never its time. Each cell is
//! measured at N and 2N: its bytes and allocations may grow at most
//! [`GROWTH`] times — a path that copies or walks its input once per item
//! grows four times, as F and P did at cl plan-0600's base — and at 2N its
//! allocations stay under the cell's CEILING and, on a 64-bit target, its
//! bytes under its BYTES (an item's size is the target's; a 32-bit target's
//! are fewer), each recorded at the repair on aarch64-apple-darwin with a
//! quarter's headroom (allocations F 6,037, P 638, D 30, Q 19, K 13,859;
//! bytes F 775,008, P 301,752, D 263,608, Q 65,440, K 1,409,212).
//!
//! The cells (plan-0600's s1-sites.txt, the base's sites):
//!   F `$x[$i]' in a loop — the filter's variable cloned whole for each
//!     item it keeps, and its focus-free predicate evaluated once an item
//!     (XT-Speedo's micro-subscripting, 51 GB at n=20,000);
//!   P `//item[//payment]' — the predicate's path collected in full for its
//!     effective boolean value (regex-tokenize2-1, 2.5 GB);
//!   D `count(//b)' — `//' every node's children rather than one
//!     descendant walk, and the descendants collected before the test;
//!   Q `(1 to $n)[$k]' — a predicate that reads no focus evaluated once an
//!     item rather than once (only the ceiling sees it: linear either way);
//!   K each of N string keys looked up in the map map:merge made of them —
//!     op:same-key copying both keys and both strings at each comparison;
//!     and, since cl plan-0615 (decision 1037), its key comparisons
//!     (xdm::metered::comparisons) held by the same growth and a ceiling at
//!     2N — XMap's search was linear, N²/2 comparisons, four times per
//!     doubling (180,300 at 2N), and is now within the key's class (1,800:
//!     a key's class hashed counts as one, an entry's as it is indexed and a
//!     lookup's, beside one comparison; the ceiling a quarter over;
//!     allocations 13,877 and bytes 1,480,828 with the index, under the
//!     ceilings plan-0600 set).

use std::sync::Arc;
use xpath_ffi::{Document, Item, StaticContext, Variable, XPath};

/// The most a cell's bytes or allocations may grow when N doubles.
const GROWTH: f64 = 2.5;

struct Cell {
    name: &'static str,
    /// The text, over $n (an xs:integer) and the context document, if any.
    text: &'static str,
    /// The context document for N, if the cell has one.
    doc: Option<fn(usize) -> String>,
    n: usize,
    /// The most allocations the evaluation at 2N may make.
    ceiling: u64,
    /// The most bytes it may allocate at 2N, on a 64-bit target.
    bytes: u64,
    /// The most key comparisons it may make at 2N (0: growth alone).
    compares: u64,
}

fn items(n: usize) -> String {
    let mut s = String::from("<site>");
    for i in 0..n {
        s.push_str(&format!("<item><name>i{i}</name><payment>Cash, Creditcard</payment></item><filler><a/><b/></filler>"));
    }
    s.push_str("</site>");
    s
}

fn nested(n: usize) -> String {
    let mut s = String::from("<r>");
    for _ in 0..n {
        s.push_str("<a><b/><c><b/></c></a>");
    }
    s.push_str("</r>");
    s
}

const CELLS: &[Cell] = &[
    Cell { name: "F", text: "let $x := (1 to $n) ! 1 return sum(for $i in 1 to $n return $x[$i][1])", doc: None, n: 500, ceiling: 7_500, bytes: 970_000, compares: 0 },
    Cell { name: "P", text: "count(//item[//payment])", doc: Some(items), n: 300, ceiling: 800, bytes: 380_000, compares: 0 },
    Cell { name: "D", text: "count(//b)", doc: Some(nested), n: 500, ceiling: 40, bytes: 330_000, compares: 0 },
    Cell { name: "Q", text: "let $k := 1 return count((1 to $n)[$k])", doc: None, n: 500, ceiling: 30, bytes: 82_000, compares: 0 },
    Cell { name: "K", text: "let $m := map:merge((1 to $n) ! map { string(.): . }) return sum((1 to $n) ! $m(string(.)))", doc: None, n: 300, ceiling: 17_400, bytes: 1_770_000, compares: 2_250 },
];

/// One evaluation of CELL at N: (bytes, allocations, key comparisons, the
/// answer).
fn measure(cell: &Cell, n: usize) -> (u64, u64, u64, String) {
    let sc = StaticContext::new();
    sc.declare_variable("n".into()).expect("$n");
    let xp = XPath::compile(cell.text.into(), sc).expect("the cell compiles");
    let vars = vec![Variable { name: "n".into(), value: vec![Item::Integer { value: n as i64, type_name: "xs:integer".into() }] }];
    let doc = cell.doc.map(|d| Document::parse(d(n)).expect("well-formed"));
    let ((b0, a0), c0) = (xdm::metered::allocated(), xdm::metered::comparisons());
    let r = match doc {
        Some(d) => xp.evaluate_document(Arc::clone(&d), vars),
        None => xp.evaluate(None, vars),
    }
    .expect("the cell evaluates");
    let ((b1, a1), c1) = (xdm::metered::allocated(), xdm::metered::comparisons());
    let answer = match r.first() {
        Some(Item::Integer { value, .. }) => value.to_string(),
        other => format!("{other:?}"),
    };
    (b1 - b0, a1 - a0, c1 - c0, answer)
}

#[test]
fn each_cells_cost_grows_linearly_and_under_its_ceiling() {
    // held: every compile, parse and evaluation on this thread
    let _held = xpath_ffi::kernel::lock();
    let mut failures = Vec::new();
    for cell in CELLS {
        let (b1, a1, c1, v1) = measure(cell, cell.n);
        let (b2, a2, c2, v2) = measure(cell, 2 * cell.n);
        let (gb, ga, gc) = (b2 as f64 / b1.max(1) as f64, a2 as f64 / a1.max(1) as f64, c2 as f64 / c1.max(1) as f64);
        println!("RATCHET-0600 {} n={} bytes {b1} allocations {a1} comparisons {c1} ({v1}); n={} bytes {b2} allocations {a2} comparisons {c2} ({v2}); growth {gb:.2}x {ga:.2}x {gc:.2}x; ceilings {} {} {}", cell.name, cell.n, 2 * cell.n, cell.ceiling, cell.bytes, cell.compares);
        if gb > GROWTH || ga > GROWTH || gc > GROWTH {
            failures.push(format!("{}: bytes grew {gb:.2}x, allocations {ga:.2}x, key comparisons {gc:.2}x as N doubled (at most {GROWTH}x)", cell.name));
        }
        if cell.compares > 0 && c2 > cell.compares {
            failures.push(format!("{}: {c2} key comparisons at n={}, over the ceiling {}", cell.name, 2 * cell.n, cell.compares));
        }
        if cell.ceiling > 0 && a2 > cell.ceiling {
            failures.push(format!("{}: {a2} allocations at n={}, over the ceiling {}", cell.name, 2 * cell.n, cell.ceiling));
        }
        if cfg!(target_pointer_width = "64") && cell.bytes > 0 && b2 > cell.bytes {
            failures.push(format!("{}: {b2} bytes at n={}, over the ceiling {}", cell.name, 2 * cell.n, cell.bytes));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("; "));
}
