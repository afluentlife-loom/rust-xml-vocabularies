//! S1 (plan-0012 H1): the whole export decodes into IR structures and
//! re-encodes to the same text, and every case lands in exactly one bucket.
//! The export is version 3 since plan-0055 S2 (the hand list as EXPORT-ALL
//! writes it): the file re-encodes byte for byte through Export, header,
//! documents and environments included.

use std::collections::BTreeMap;
use weft_xpath_ir::export::Export;
use weft_xpath_ir::ir::{Case, DecodeError};
use weft_xpath_ir::json::{self, Json};

const EXPORT: &str = include_str!("data/qt3-cases.json");

#[derive(Default, Debug)]
struct Buckets {
    round_trip: usize,
    re_encoded_differently: Vec<String>,
    unsupported: BTreeMap<String, usize>,
    malformed: Vec<String>,
}

/// Each case into exactly one bucket; the re-encoded cases returned in order.
fn sort(cases: &[Json]) -> (Buckets, Vec<Json>) {
    let mut b = Buckets::default();
    let mut out = Vec::new();
    for j in cases {
        match Case::decode(j) {
            Ok(c) => {
                let back = c.encode();
                if back.to_text() == j.to_text() {
                    b.round_trip += 1;
                } else {
                    b.re_encoded_differently.push(c.name.clone());
                }
                out.push(back);
            }
            Err(DecodeError::UnsupportedHead(h)) => *b.unsupported.entry(h).or_default() += 1,
            Err(DecodeError::Malformed(m)) => b.malformed.push(m),
        }
    }
    (b, out)
}

fn total(b: &Buckets) -> usize {
    b.round_trip + b.re_encoded_differently.len() + b.unsupported.values().sum::<usize>() + b.malformed.len()
}

#[test]
fn every_case_decodes_and_round_trips() {
    let export = Export::parse(EXPORT).expect("the export is a version-3 export");
    assert_eq!(export.version, 3);
    let cases = &export.cases;
    let (b, back) = sort(cases);
    println!(
        "wire: {} cases; {} round-trip, {} re-encode differently, {} unsupported {:?}, {} malformed",
        cases.len(),
        b.round_trip,
        b.re_encoded_differently.len(),
        b.unsupported.values().sum::<usize>(),
        b.unsupported,
        b.malformed.len()
    );
    // PARITY: every case in exactly one bucket.
    assert_eq!(total(&b), cases.len(), "parity: a case fell through uncounted");
    assert!(b.re_encoded_differently.is_empty(), "re-encoded differently: {:?}", b.re_encoded_differently);
    assert!(b.unsupported.is_empty(), "unsupported heads: {:?}", b.unsupported);
    assert!(b.malformed.is_empty(), "malformed: {:?}", b.malformed);
    // The whole file, byte for byte.
    assert_eq!(export.encode(&back), EXPORT, "the re-encoded export differs from the file");
}

/// Falsification: a case with a head no list names is UNSUPPORTED with
/// that head, a case whose text was altered no longer round-trips, and
/// neither is lost from the count.
#[test]
fn the_buckets_see_a_mangled_case() {
    let export = Export::parse(EXPORT).unwrap();
    let mut cases: Vec<Json> = export.cases[..20].to_vec();
    let call = export.cases.iter().map(Json::to_text).find(|t| t.contains("\"h\":\"call\"")).unwrap();
    let bad_head = call.replacen("\"h\":\"call\"", "\"h\":\"no-such-head\"", 1);
    cases.push(json::parse(&bad_head).unwrap());
    // a number respelled: same value, different text
    let respelled = r#"{"name":"x","set":"s","expr":"1","ir":{"h":"number","a":[1.0e-9]},"expect":{"kind":"true"}}"#;
    let mut j = json::parse(respelled).unwrap();
    if let Json::Obj(m) = &mut j {
        m[3].1 = json::parse(r#"{"h":"number","a":[1e-9]}"#).unwrap();
    }
    // keys out of order are malformed, not silently accepted
    cases.push(json::parse(r#"{"set":"s","name":"x","expr":"1","ir":{"h":"integer","a":[1]},"expect":{"kind":"true"}}"#).unwrap());
    let (b, back) = sort(&cases);
    assert_eq!(total(&b), cases.len());
    assert_eq!(b.unsupported.get("no-such-head"), Some(&1));
    assert_eq!(b.malformed.len(), 1);
    assert_eq!(b.round_trip, 20);
    // and the re-encoding of an altered spelling is caught at the text level
    let c = Case::decode(&j).unwrap();
    assert_eq!(c.encode().to_text().contains("1e-9"), true);
    assert_ne!(c.encode().to_text(), json::parse(respelled).unwrap().to_text());
    assert_eq!(back.len(), 20);
}
