//! cl plan-0234 (David's decision 373): a member of the export this port
//! does not know — a case's or the header's — is passed by, never a decode
//! error, and kept in its place so the file re-encodes byte for byte. Until
//! then the case decoder was a closed set (ir.rs's V2_HEAD and the optional
//! keys) and the header refused a member after `documents': cl plan-0220's
//! "static-namespaces" made 374 rows of the cl b256e6c4 export undecodable.
use weft_xpath_ir::export::Export;
use weft_xpath_ir::ir::Case;
use weft_xpath_ir::json::{self, Json};

const ROW: &str = r#"{"name":"c","set":"s","expr":"local:f(1)","env":null,"base":"file:///qt3tests/s.xml","xpath10":false,"default-collation":null,"dependencies":{"xml-version":"1.0","default-language":"fr-CA"},"static-namespaces":[["xsi","http://www.w3.org/2001/XMLSchema-instance"],["local","http://www.w3.org/2005/xquery-local-functions"]],"a-case-member-from-later":{"x":[1,2]},"ir":{"h":"integer","a":[1]},"expect":{"kind":"true"},"a-last-member":true}"#;

fn file(row: &str) -> String {
    format!("{{\"format\":\"qt3-ir-cases\",\n\"version\":3,\n\"subset\":\"pin\",\n\"a-header-member-from-later\":[1],\n\"documents\":{{\n}},\n\"environments\":{{\n}},\n\"after-environments\":\"x\",\n\"cases\":[\n{row}\n],\n\"after-cases\":{{\"y\":null}}}}\n")
}

#[test]
fn an_unknown_case_member_is_kept_in_its_place() {
    let j = json::parse(ROW).unwrap();
    let case = Case::decode(&j).expect("a row with members this reader does not know decodes");
    let v = case.v2.as_ref().unwrap();
    assert_eq!(v.default_language(), Some("fr-CA"));
    assert_eq!(v.static_namespaces.as_ref().map(|p| p.iter().map(|(p, _)| p.as_str()).collect::<Vec<_>>()), Some(vec!["xsi", "local"]));
    assert_eq!(v.other.iter().map(|(i, k, _)| (*i, k.as_str())).collect::<Vec<_>>(), [(9, "a-case-member-from-later"), (12, "a-last-member")]);
    let mut out = String::new();
    case.encode().write(&mut out);
    assert_eq!(out, ROW, "the row re-encodes byte for byte");
}

#[test]
fn a_known_member_out_of_its_place_is_still_refused() {
    // what the reader knows it still holds to the exporter's order
    let swapped = ROW.replace(r#""env":null,"base":"file:///qt3tests/s.xml""#, r#""base":"file:///qt3tests/s.xml","env":null"#);
    assert!(Case::decode(&json::parse(&swapped).unwrap()).is_err());
}

#[test]
fn an_unknown_header_member_is_kept_in_its_place() {
    let text = file(ROW);
    let export = Export::parse(&text).expect("a header with members this reader does not know decodes");
    assert_eq!(export.version, 3);
    assert_eq!(export.cases.len(), 1);
    assert!(export.header.iter().any(|(k, _)| k == "a-header-member-from-later"));
    assert_eq!(export.after.iter().map(|(n, k, _)| (*n, k.as_str())).collect::<Vec<_>>(), [(2, "after-environments"), (3, "after-cases")]);
    let cases: Vec<Json> = export.cases.iter().map(|c| Case::decode(c).unwrap().encode()).collect();
    assert_eq!(export.encode(&cases), text, "the file re-encodes byte for byte");
}
