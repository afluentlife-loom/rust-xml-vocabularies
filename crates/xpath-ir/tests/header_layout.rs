//! plan-0070 S2: THE HEADER LAYOUT RULE (cl plan-0067; export::join_members)
//! over every JSON file this repository vendors from the CL export, and
//! planted breaks of it refused. tests/universe.rs and wire.rs re-encode the
//! two Export files whole; examples/round_trip.rs runs the same check over a
//! whole export directory.
use weft_xpath_ir::export::{join_members, split_members};
use weft_xpath_ir::json::{self, Json};

const VENDORED: [&str; 5] = [
    "crates/xpath-ir/tests/data/qt3-universe.json",
    "crates/xpath-ir/tests/data/qt3-xpath-oracle.json",
    "crates/xpath-ir/tests/data/qt3-cases.json",
    "crates/xquery-parser/grammar/xquery-grammar-31.json",
    "docs/export-manifest.json",
];

#[test]
fn every_vendored_export_file_keeps_the_rule() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../..");
    for path in VENDORED {
        let text = xdm::host::read_text(format!("{root}/{path}")).unwrap_or_else(|e| panic!("{path}: {e}"));
        let members = split_members(&text).unwrap_or_else(|e| panic!("{path} breaks the header layout rule: {e}"));
        assert_eq!(join_members(&members), text, "{path}: split and joined, the bytes differ");
        let Ok(Json::Obj(whole)) = json::parse(&text) else { panic!("{path}: not a JSON object") };
        let keys: Vec<String> = members.iter().map(|m| match json::parse(&format!("{{{m}}}")) {
            Ok(Json::Obj(one)) if one.len() == 1 => one[0].0.clone(),
            _ => panic!("{path}: a member that is not one key and its value"),
        }).collect();
        assert_eq!(keys, whole.iter().map(|(k, _)| k.clone()).collect::<Vec<_>>(), "{path}: members");
    }
}

#[test]
fn a_member_not_starting_its_line_is_refused() {
    assert_eq!(split_members("{\"a\":1,\n\"b\":[1,2],\n\"c\":{\"d\":\",\"}}\n").unwrap(), ["\"a\":1", "\"b\":[1,2]", "\"c\":{\"d\":\",\"}"]);
    assert_eq!(join_members(&["\"a\":1", "\"b\":2"]), "{\"a\":1,\n\"b\":2}\n");
    for planted in [
        "{\"format\":\"x\",\"version\":1}\n",
        "{\"format\":\"x\",\n \"version\":1}\n",
        "{\"format\":\"x\",\n\"version\":1}",
        "{\"format\":\"x\",\n\n\"version\":1}\n",
        " {\"format\":\"x\"}\n",
    ] {
        assert!(split_members(planted).is_err(), "accepted {planted:?}");
    }
}
