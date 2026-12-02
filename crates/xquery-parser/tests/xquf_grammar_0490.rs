//! cl plan-0490 (decisions 791, 794): the XQuery Update Facility 3.0's
//! grammar (cl plan-0489's xquery-update-grammar.json) merged into the 3.1
//! and 4.0 tables by gen::merge_extension, and every updating form the
//! reader then reads refused BY ITS NAME (actions::XQUF_EVAL), where each
//! was the grammar's generic XPST0003 (cl plan-0477 S1). What is not an
//! updating form reads as it did.

use weft_xquery_parser::actions::XQUF_EVAL;
use weft_xquery_parser::gen::merge_extension;
use weft_xquery_parser::json::{self, Json};
use weft_xquery_parser::peg::Mode;
use weft_xquery_parser::{grammar31, grammar40, read, ReadOptions};

fn file(name: &str) -> String {
    xdm::host::read_text(format!("{}/grammar/{name}", env!("CARGO_MANIFEST_DIR"))).expect("the grammar JSON")
}

fn productions(text: &str) -> Vec<Json> {
    json::parse(text).unwrap().get("productions").and_then(Json::as_arr).unwrap().to_vec()
}

fn named<'a>(ps: &'a [Json], name: &str) -> Vec<&'a Json> {
    ps.iter().filter(|p| p.get("name").and_then(Json::as_str) == Some(name)).collect()
}

/// The merge: the base's productions with the derived ones in place (by
/// id), the extension's level and its twelve appended to 3.1; 4.0 takes its
/// own CastExpr and TransformWithExpr (adopted) and reads the rest from 3.1.
#[test]
fn the_update_grammar_merges_into_each_base() {
    let ext = file("xquery-update-grammar.json");
    let base31 = productions(&file("xquery-grammar-31.json"));
    let m31 = productions(&merge_extension(&file("xquery-grammar-31.json"), &ext, true).unwrap());
    assert_eq!(m31.len(), base31.len() + 13);
    let x = json::parse(&ext).unwrap();
    for d in x.get("derived-xquery-31").and_then(Json::as_arr).unwrap() {
        let name = d.get("name").and_then(Json::as_str).unwrap();
        let ours = named(&m31, name);
        assert_eq!(ours.len(), 1, "{name} once");
        assert_eq!(ours[0].get("term"), d.get("term"), "{name}");
    }
    for p in x.get("productions").and_then(Json::as_arr).unwrap() {
        assert_eq!(named(&m31, p.get("name").and_then(Json::as_str).unwrap()), vec![p]);
    }
    let m40 = json::parse(&merge_extension(&file("xquery-grammar-40.json"), &ext, false).unwrap()).unwrap();
    let p40 = m40.get("productions").and_then(Json::as_arr).unwrap();
    assert_eq!(p40.len(), productions(&file("xquery-grammar-40.json")).len() + 1, "TransformWithExpr alone");
    let adopted: Vec<&str> = m40.get("adopted").and_then(Json::as_arr).unwrap().iter().filter_map(Json::as_str).collect();
    assert!(adopted.contains(&"TransformWithExpr") && adopted.contains(&"CastExpr"));
    // a derived 4.0 production with a 3.1 id is 3.1's: the same production
    for d in x.get("derived-xquery-40").and_then(Json::as_arr).unwrap() {
        if d.get("id").and_then(Json::as_str).unwrap().starts_with("prod-xquery31-") {
            assert_eq!(named(&m31, d.get("name").and_then(Json::as_str).unwrap()), vec![d]);
        }
    }
    // the tables are the merge's
    assert_eq!(grammar31::PRODUCTIONS.len(), m31.len());
    assert!(grammar40::ADOPTED.contains(&"TransformWithExpr"));
}

/// A derived production the merge cannot place, and a file that is not an
/// extension, are refused, never merged half-read.
#[test]
fn the_merge_refuses_what_it_cannot_place() {
    let ext = file("xquery-update-grammar.json").replacen("\"id\":\"prod-xquery31-Setter\"", "\"id\":\"prod-xquery31-Settler\"", 1);
    let e = merge_extension(&file("xquery-grammar-31.json"), &ext, true).unwrap_err();
    assert!(e.contains("prod-xquery31-Settler"), "{e}");
    let e = merge_extension(&file("xquery-grammar-31.json"), &file("xquery-grammar-40.json"), true).unwrap_err();
    assert!(e.contains("not an xquery-grammar-extension"), "{e}");
}

fn reading(text: &str, v40: bool) -> Result<(), (String, String)> {
    read(text, ReadOptions { mode: Mode::XQuery, xml11: false, v40, update: false }).map(|_| ()).map_err(|e| (e.code, e.message))
}

/// Each updating form read, under 3.1 and 4.0 (cl plan-0573, decision 959:
/// until it each was refused by its name; plan-0517 read replace value of
/// node, plan-0534 copy modify and transform with).
#[test]
fn every_updating_form_is_read() {
    let cells = [
        ("insert node <a/> into <b/>", "insert"),
        ("insert nodes (<a/>, <c/>) as first into <b/>", "insert"),
        ("delete node /a", "delete"),
        ("replace node /a with <b/>", "replace node"),
        ("rename node /a as \"b\"", "rename"),
        // the forms a copy modify and a transform with hold
        ("copy $c := <a/> modify rename node $c as 'q' return $c", "rename"),
        ("<a/> transform with { insert node <b/> into . }", "insert"),
        ("invoke updating $f(1)", "invoke updating"),
        ("invoke updating local:f#0()", "invoke updating"),
        ("declare updating function local:f() {()}; 1", "declare updating"),
        ("declare %updating function local:f() {()}; 1", "%updating"),
        ("declare %simple function local:f() {()}; 1", "%simple"),
        ("%updating function () {()}", "%updating"),
        // cl plan-0520 (decision 851): every mode by its name
        ("declare revalidation skip; 1", "declare revalidation skip"),
        ("declare revalidation strict; 1", "declare revalidation strict"),
        ("declare revalidation lax; 1", "declare revalidation lax"),
    ];
    for v40 in [false, true] {
        for (q, name) in cells {
            assert_eq!(reading(q, v40), Ok(()), "{q} ({name}, 4.0 {v40})");
        }
        // cl plan-0517 (decision 849): replace value of node is read, as
        // CL's (:xquf-replace-value TARGET WITH)
        assert_eq!(reading("replace value of node /a with 1", v40), Ok(()), "4.0 {v40}");
    }
}

/// XQUF 3.0 §4.1, as the CL reader asks it: two revalidation declarations
/// XUST0003 before either's mode; a mode never XUST0026 (cl plan-0520,
/// decision 851: the CL reader retired it at cl plan-0480), each read (cl
/// plan-0573: until it refused by its name).
#[test]
fn a_revalidation_declaration_is_asked_as_the_cl_reader_asks() {
    for mode in ["skip", "strict", "lax"] {
        assert_eq!(reading(&format!("declare revalidation {mode}; 1"), false), Ok(()), "{mode}");
    }
    assert_eq!(reading("declare revalidation skip; declare revalidation skip; 1", false).unwrap_err().0, "XUST0003");
    assert_eq!(reading("declare revalidation strict; declare revalidation strict; 1", false).unwrap_err().0, "XUST0003");
}

/// What is not an updating form reads as before: the facility's keywords as
/// names, CastExpr through its new level, a syntax error still XPST0003.
#[test]
fn what_is_not_an_updating_form_reads_as_before() {
    for v40 in [false, true] {
        for q in [
            "let $insert := 1 return $insert",
            "insert/node",
            "copy, modify, rename, transform",
            // cl plan-0534: read
            "copy $c := <a/> modify () return $c",
            "<a/> transform with {}",
            "<a/> cast as xs:string",
            "1 cast as xs:double castable as xs:double",
            "declare function local:updating() {()}; local:updating()",
            "declare %private function local:f() {()}; 1",
        ] {
            assert_eq!(reading(q, v40), Ok(()), "{q} (4.0 {v40})");
        }
        for q in ["insert node", "copy $c := <a/> modify ()", "<a/> transform with"] {
            assert_eq!(reading(q, v40).unwrap_err().0, "XPST0003", "{q} (4.0 {v40})");
        }
    }
}
