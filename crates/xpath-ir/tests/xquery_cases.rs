//! plan-0032: the QT3 XQuery cases (qt3-xquery-cases.json, version 4, the
//! 7,896 the CL engine passes in its XQuery band) read from their text by
//! the parser, evaluated and judged; every case in exactly one of pass,
//! fail, not yet. A RATCHET, as tests/universe.rs is one: PASS may not fall
//! below the floor, FAIL may not rise above the ceiling, both recorded at
//! the last drain.
//!
//! The export is not committed (21 MB): the test reads it from the path in
//! $QT3_XQUERY_CASES and skips with a message when it is absent.
//!
//!   QT3_XQUERY_CASES=…/qt3-xquery-cases.json cargo test --release -p weft-xpath-ir --test xquery_cases -- --nocapture
//!
//! examples/xquery.rs is the same run with the failures, the not-yet keys
//! and the verdicts by case id.

use weft_xpath_ir::export::Export;
use weft_xpath_ir::judge::Verdict;
use weft_xpath_ir::xquery::{run_all, XqSuite};

/// With the `xslt' feature the three fn:transform rows pass (plan-0039 S4).
/// Raised by five (Serialization-json-59..63) at the re-pin to cl 9ab8fc91,
/// whose file carries their reads (plan-0099 S1; plan-0093 R-1). Lowered by
/// six at cl b256e6c4 (cl plan-0234): Lookup-025, -046, -123, -146,
/// UnaryLookup-025 and -046, all passing here, left this file for the XPath
/// universes (cl plan-0222: src/parser reads `?()'). Raised by one at cl
/// plan-0666 over the pinned 3d090c35… (prod/DefaultCollationDecl
/// defaultcolldecl-4: a comparison under the declared default collation),
/// to the counts measured there (7,786 / 71 with `xslt', 7,783 / 71 without).
#[cfg(feature = "xslt")]
const PASS_FLOOR: usize = 7786;
#[cfg(not(feature = "xslt"))]
const PASS_FLOOR: usize = 7783;
/// The file's cases: 7,896 until cl b256e6c4, 7,890 since (the six above).
const CASES: usize = 7890;
const FAIL_CEILING: usize = 71;

#[test]
fn the_xquery_cases_hold_the_ratchet() {
    let Ok(path) = std::env::var("QT3_XQUERY_CASES") else {
        eprintln!("skipped: $QT3_XQUERY_CASES is not set (the XQuery export is not committed)");
        return;
    };
    let text = xdm::host::read_text(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let export = Export::parse(&text).unwrap();
    assert_eq!(export.version, 4);
    assert_eq!(export.cases.len(), CASES);
    let xs = XqSuite::of(&export).unwrap();
    std::panic::set_hook(Box::new(|_| {}));
    let rows = run_all(&xs, &export.cases, None);
    let _ = std::panic::take_hook();
    assert_eq!(rows.len(), CASES, "every case accounted for");
    let pass = rows.iter().filter(|r| r.verdict == Verdict::Pass).count();
    let fails: Vec<String> = rows.iter().filter_map(|r| if let Verdict::Fail(w) = &r.verdict { Some(format!("{}: {w}", r.name)) } else { None }).collect();
    let not_yet = rows.len() - pass - fails.len();
    println!("xquery: pass {pass}, fail {}, not yet {not_yet}", fails.len());
    assert!(pass >= PASS_FLOOR, "PASS {pass} fell below the floor {PASS_FLOOR}");
    assert!(fails.len() <= FAIL_CEILING, "FAIL {} rose above the ceiling {FAIL_CEILING}: {:?}", fails.len(), &fails[..fails.len().min(20)]);
}
