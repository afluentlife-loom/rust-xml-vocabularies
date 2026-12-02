//! cl plan-0433 (H3): how today's remote XPath path is secured. Host XPath
//! compiles whatever text it is handed — no signature, no provenance, no
//! step, time or memory limit — and what protects the device is what it
//! lacks: no document source (fn:doc, fn:unparsed-text reach nothing) and no
//! write surface — except the parser (an external entity). Each cell prints its row (`cargo test -- --nocapture');
//! the assertions are what the record measured at ba07b4f, the gap S1
//! found (an external entity reads a host file) among them. Parked behind
//! `xquf' (ADMISSION.md): it is the plan's measurement, not a green tier's.

use std::time::Instant;
use xpath_ffi::{Document, Item, StaticContext, XPath, XPathError};

fn run(text: &str) -> Result<Vec<Item>, XPathError> {
    XPath::compile(text.into(), StaticContext::new())?.evaluate(None, Vec::new())
}

/// The cell's row: its label, its outcome (a value's debug form, cut, or the
/// error's code and kind) and its wall time.
fn cell(label: &str, text: &str) -> Result<Vec<Item>, XPathError> {
    let t = Instant::now();
    let r = run(text);
    let shown = match &r {
        Ok(v) => format!("value {:.80}", format!("{v:?}")),
        Err(e) => format!("error {} {:.120}", e.code(), format!("{e:?}")),
    };
    println!("H3 {label}\t{shown}\t{} ms", t.elapsed().as_millis());
    r
}

#[test]
fn no_document_source_reaches_the_host() {
    assert_eq!(cell("doc", "doc('file:///etc/hosts')").unwrap_err().code(), "FODC0002");
    assert_eq!(cell("unparsed-text", "unparsed-text('file:///etc/hosts')").unwrap_err().code(), "FOUT1170");
    assert!(matches!(cell("doc-available", "doc-available('file:///etc/hosts')").unwrap().as_slice(), [Item::Boolean { value: false }]));
    // collection(): whatever it answers, it is no host file
    let _ = cell("collection", "collection('file:///etc/')");
    // fn:put is the XQuery Update Facility's: no write surface
    let put = cell("put", "put((), 'file:///tmp/plan-0433-put.xml')");
    assert!(put.is_err());
    assert!(!std::path::Path::new("/tmp/plan-0433-put.xml").exists());
}

#[test]
fn a_document_handed_in_reads_the_host_through_an_external_entity() {
    // THE GAP (cl plan-0433 S1, H3 refuted on this cell): an external entity
    // naming a host file was resolved from the file system (xdm's
    // dtd::read_external, std::fs::read_to_string) — a document handed to
    // host XPath read the host. CLOSED by cl plan-0442 (decision 716): a
    // SYSTEM identifier the host did not supply is refused by name,
    // FODC0016, and expansion past the budget too.
    let xxe = r#"<!DOCTYPE a [<!ENTITY x SYSTEM "file:///etc/hosts">]><a>&x;</a>"#;
    // and an external subset by its system identifier
    let sub = Document::parse(r#"<!DOCTYPE a SYSTEM "file:///etc/hosts"><a/>"#.into());
    println!("H3 external-subset\t{:.160}", format!("{:?}", sub.as_ref().map(|_| "parsed").map_err(|e| (e.code(), format!("{e:?}")))));
    let t = Instant::now();
    let r = Document::parse(xxe.into());
    println!("H3 xxe\t{:.160}\t{} ms", format!("{:?}", r.as_ref().map(|_| "parsed")), t.elapsed().as_millis());
    assert_eq!(r.as_ref().map(|_| ()).map_err(|e| e.code().to_string()), Err("FODC0016".to_string()));
    assert_eq!(sub.as_ref().map(|_| ()).map_err(|e| e.code().to_string()), Err("FODC0016".to_string()));
    // internal entities nested six deep, ten each: 10^6 expansions
    let mut dtd = String::from("<!ENTITY l0 \"lol\">");
    for i in 1..=6 {
        dtd.push_str(&format!("<!ENTITY l{i} \"{}\">", format!("&l{};", i - 1).repeat(10)));
    }
    let lol = format!("<!DOCTYPE a [{dtd}]><a>&l6;</a>");
    let t = Instant::now();
    let r = Document::parse(lol);
    let len = r.as_ref().ok().map(|doc| XPath::compile("string-length(/a)".into(), StaticContext::new()).unwrap().evaluate_document(doc.clone(), Vec::new()).unwrap());
    println!("H3 entity-expansion-10^6\t{:.120}\t{len:?}\t{} ms", format!("{:?}", r.as_ref().map(|_| "parsed").map_err(|e| e.code().to_string())), t.elapsed().as_millis());
    assert_eq!(r.as_ref().map(|_| ()).map_err(|e| e.code().to_string()), Err("FODC0002".to_string()));
}

#[test]
fn nothing_limits_work_but_the_parser_depth() {
    let deep = format!("{}1{}", "(".repeat(1001), ")".repeat(1001));
    let r = cell("depth-1001", &deep);
    assert!(matches!(r, Err(XPathError::Static { .. })), "{r:?}");
    let ok = format!("{}1{}", "(".repeat(900), ")".repeat(900));
    assert!(cell("depth-900", &ok).is_ok());
    // one range is capped (funcs.rs RANGE_LIMIT, 10^7: XPDY0130) — a limit
    // on one allocation, not on work
    assert_eq!(cell("range-10^8", "count(1 to 100000000)").unwrap_err().code(), "XPDY0130");
    // 10^7 trivial steps (10^8 in a release build: PLAN_0433_STEPS), as
    // nested ranges each under the cap
    let n: u64 = std::env::var("PLAN_0433_STEPS").ok().and_then(|s| s.parse().ok()).unwrap_or(10_000_000);
    let k = (n as f64).sqrt() as u64;
    let r = cell(&format!("steps-{}", k * k), &format!("count(for $i in 1 to {k}, $j in 1 to {k} return $j[. mod 2 = 0])"));
    assert!(matches!(r.unwrap().as_slice(), [Item::Integer { .. }]));
    // a string of n characters, built and measured
    let r = cell(&format!("string-{n}"), &format!("string-length(string-join((1 to {}) ! 'xxxxxxxxxx'))", n / 10));
    assert!(matches!(r.unwrap().as_slice(), [Item::Integer { .. }]));
}
