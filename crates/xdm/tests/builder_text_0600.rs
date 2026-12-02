//! cl plan-0600 (decision 1013; cl plan-0592 R3): THE ALLOCATION RATCHET
//! over the tree builder's text merge — XSLT 3.0 §5.7.1's adjacent text
//! merged into one node, which copied the node's whole text at every
//! append: N appends cost N²/2 bytes (XT-Speedo's regex-tokenize1-1, an
//! `xsl:value-of' and an `xsl:text' a line into one element, 22 GB). The
//! program's allocator is xdm's counting one; a cell's cost is what it
//! allocates on this thread (weft_xdm::metered::allocated), never its time.
//! At N and 2N appends the bytes may grow at most [`GROWTH`] times, and
//! the merged text is the appends' in order, whatever builds after it.

use weft_xdm::builder::Builder;
use weft_xdm::QName;

#[global_allocator]
static METER: weft_xdm::metered::Counting = weft_xdm::metered::Counting;

/// The most a cell's bytes or allocations may grow when N doubles.
const GROWTH: f64 = 2.5;

/// `<out>` with N appends of "ab" and a closing `<end/>`: (bytes,
/// allocations, the out element's first child's text length).
fn appends(n: usize) -> (u64, u64, usize) {
    let (b0, a0) = weft_xdm::metered::allocated();
    let mut b = Builder::new();
    b.start_element(QName::new(None, None, "out"));
    for _ in 0..n {
        b.text("ab");
    }
    b.start_element(QName::new(None, None, "end")).end_element().end_element();
    let doc = b.finish();
    let (b1, a1) = weft_xdm::metered::allocated();
    let out = &doc.root().children()[0];
    let len = out.children()[0].value().map_or(0, str::len);
    (b1 - b0, a1 - a0, len)
}

#[test]
fn appended_text_costs_its_length() {
    let n = 4000;
    let (b1, a1, l1) = appends(n);
    let (b2, a2, l2) = appends(2 * n);
    let (gb, ga) = (b2 as f64 / b1 as f64, a2 as f64 / a1 as f64);
    println!("RATCHET-0600 T n={n} bytes {b1} allocations {a1}; n={} bytes {b2} allocations {a2}; growth {gb:.2}x {ga:.2}x", 2 * n);
    assert_eq!((l1, l2), (2 * n, 4 * n), "the merged text is every append's");
    assert!(gb <= GROWTH && ga <= GROWTH, "T: the text's bytes grew {gb:.2}x, its allocations {ga:.2}x as the appends doubled (at most {GROWTH}x)");
}

#[test]
fn merged_text_reads_back_whatever_is_built_after_it() {
    let mut b = Builder::new();
    b.start_element(QName::new(None, None, "a")).text("x").text("y");
    b.start_element(QName::new(None, None, "b")).text("1").text("2").end_element();
    b.text("z").text("w").end_element();
    let doc = b.finish();
    let a = &doc.root().children()[0];
    let texts: Vec<String> = a.children().iter().map(|c| c.value().map_or_else(|| c.children()[0].value().unwrap_or("").to_string(), str::to_string)).collect();
    assert_eq!(texts, ["xy", "12", "zw"]);
}
