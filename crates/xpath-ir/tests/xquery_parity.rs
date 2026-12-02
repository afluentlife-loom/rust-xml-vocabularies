//! plan-0030 S3 (H1): the generated parser's XQuery reading against the CL
//! reader's IR, node by node.
//!
//! The committed sample (tests/data/xquery-parity-sample.json, made by
//! tools/xquery-parity-sample.py) holds a row for every IR head, module
//! member and static-error code of the export. The whole file (21 MB) is
//! not committed: set QT3_XQUERY_CASES to its path to run all of it.

use weft_xpath_ir::json::{self, Json};
use weft_xpath_ir::parse::parity::{xquery_rows, Outcome};

/// The rows of the version-4 export (plan-0027) with IR, every one of them
/// the same at plan-0030 S3. A ratchet: it may not fall.
// 7,888 of 7,890 since cl b256e6c4 (cl plan-0234): the six Lookup /
// UnaryLookup rows cl plan-0222 moved to the XPath universes, all the same
// here before; 7,887 at cl 798983a4 (cl plan-0320): the one BOOKED row;
// 7,888 again since cl plan-0335 unbooked it. 7,887 since cl plan-0361
// (decision 591; cl plan-0368, decision 614): K-SeqExprTreat-13, `(3 treat
// as xs:integer * * 3) eq 9', left the export — refused by src/parser
// until 591 gave its lexer the item type it has read, it is read there
// now, and the XQuery band runs a case only where the XPath route does not
// (EXPORT-XQUERY-CASES), so it is in qt3-universe.json, not here (7,890 →
// 7,889 rows, no other moved; cl plan-0366 S1). No row differs.
const SAME_FLOOR: usize = 7887;

/// The rows this reader is known to read otherwise than the CL reader, by
/// name, with why; each must still differ. cl plan-0320 S2 (the re-pin to
/// cl 798983a4): cl plan-0246 (decision 435) refuses a raw RestrictedChar
/// in XQuery text where XML 1.1's rules apply with XPST0003, and this
/// reader reads it as character data; the row's expectation is
/// any-of(XPST0003, `<foo>&#x7f;</foo>'), so its verdict does not move.
/// Booked until this reader took cl plan-0246's rule (cl plan-0320 R3), as
/// it has since cl plan-0335 (decision 532; tests/xquery_raw_controls.rs):
/// none booked.
const BOOKED: &[(&str, &str)] = &[];

fn sample() -> Json {
    json::parse(&xdm::host::read_text(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/xquery-parity-sample.json")).unwrap()).unwrap()
}

fn tally(doc: &Json) -> (usize, Vec<String>) {
    let rows = xquery_rows(doc);
    let same = rows.iter().filter(|r| matches!(r.outcome, Outcome::Same)).count();
    let other = rows.iter().filter(|r| !matches!(r.outcome, Outcome::Same | Outcome::NoOracle)).map(|r| format!("{} {}: {}", r.name, r.outcome.label(), r.outcome.detail())).collect();
    (same, other)
}

#[test]
fn every_sample_row_reads_to_the_cl_readers_ir() {
    let doc = sample();
    let n = doc.get("cases").and_then(Json::as_arr).unwrap().len();
    let (same, other) = tally(&doc);
    assert!(other.is_empty(), "{other:#?}");
    assert!(same >= 120 && same <= n, "{same} of {n}");
}

#[test]
fn the_comparison_is_not_vacuous() {
    // each row held to the NEXT row's IR: every row with IR must differ
    let Json::Obj(mut top) = sample() else { panic!() };
    for (k, v) in top.iter_mut() {
        if k == "cases" {
            let Json::Arr(cases) = v else { panic!() };
            let irs: Vec<Json> = cases.iter().map(|c| c.get("ir").cloned().unwrap_or(Json::Null)).collect();
            for (i, c) in cases.iter_mut().enumerate() {
                if let Json::Obj(m) = c {
                    for (mk, mv) in m.iter_mut() {
                        if mk == "ir" && *mv != Json::Null {
                            *mv = irs[(i + 1) % irs.len()].clone();
                        }
                    }
                }
            }
        }
    }
    let rows = xquery_rows(&Json::Obj(top));
    let same = rows.iter().filter(|r| matches!(r.outcome, Outcome::Same)).count();
    assert_eq!(same, 0, "a row matched another row's IR");
}

#[test]
fn the_whole_xquery_export_reads_to_the_cl_readers_ir() {
    let Ok(path) = std::env::var("QT3_XQUERY_CASES") else {
        eprintln!("SKIPPED: set QT3_XQUERY_CASES to the export's qt3-xquery-cases.json (plan-0027 S3) to run all 7,896 rows");
        return;
    };
    let doc = json::parse(&xdm::host::read_text(&path).expect("QT3_XQUERY_CASES names a readable file")).expect("JSON");
    let (same, other) = tally(&doc);
    for (name, why) in BOOKED {
        assert!(other.iter().any(|o| o.starts_with(&format!("{name} "))), "{name} is booked ({why}) but now reads as the CL reader: unbook it");
    }
    let other: Vec<&String> = other.iter().filter(|o| !BOOKED.iter().any(|(n, _)| o.starts_with(&format!("{n} ")))).collect();
    assert!(other.is_empty(), "{} rows differ: {:#?}", other.len(), &other[..other.len().min(20)]);
    assert!(same >= SAME_FLOOR, "{same} same, floor {SAME_FLOOR}");
}
