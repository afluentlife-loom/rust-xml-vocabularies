//! cl plan-0353: the XQuery reader reads XQuery 4.0's grammar. Each row of
//! tests/data/xquery-40-grammar-0353.json is a qt4 case this reader refused
//! under 4.0 at 333809a (the first three of each construct class: keyless
//! maps, keyword arguments, `=!>', `->', string templates, QName literals,
//! for member / key / value, let destructuring, `×' `÷', node comparisons,
//! `but with', `coerce as', `otherwise', `fn(', choice, enumeration and
//! record types, union node tests, …) with the CL engine's own XQuery 4.0
//! reading of it (cl plan-0353's qt4xq.lisp, XQUERY-CASE-JSON under
//! CALL-WITH-QT4-CORPUS at cl 79219858). Read as 4.0, every row is the
//! engine's IR node by node; read as 3.1 the 4.0 syntax stays XPST0003.

use weft_xpath_ir::json::{self, Json};
use weft_xpath_ir::parse::parity::{first_difference, xquery_members_in};

const MODULE_MEMBERS: &[&str] = &["namespaces", "language", "settings", "library", "prolog", "externals", "ir"];

/// The rows whose text is read by the 3.1 grammar too (the base's
/// PORT-READS and DIFFERS rows the 4.0 reading mends).
const READ_UNDER_3_1: &[&str] = &["JAxes-901", "JAxes-902", "fo-test-fn-distinct-ordered-nodes-002"];

fn doc() -> Json {
    json::parse(&xdm::host::read_text(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/xquery-40-grammar-0353.json")).unwrap()).unwrap()
}

fn static_code(j: Option<&Json>) -> Option<String> {
    let j = j?;
    (j.get("h").and_then(Json::as_str) == Some("static-error")).then(|| j.get("a").and_then(Json::as_arr).and_then(|a| a.first()).and_then(Json::as_str).unwrap_or("").to_string())
}

fn readings(v40: bool) -> Vec<(String, Result<Vec<(String, Json)>, String>)> {
    let d = doc();
    weft_xpath_ir::parse::on_stack(weft_xpath_ir::parse::STACK, move || {
        d.get("cases").and_then(Json::as_arr).unwrap().iter().map(|c| (c.get("name").and_then(Json::as_str).unwrap().to_string(), xquery_members_in(&d, c, v40))).collect()
    })
    .unwrap()
}

#[test]
fn every_row_read_as_4_0_is_the_engines_reading() {
    let d = doc();
    let cases = d.get("cases").and_then(Json::as_arr).unwrap();
    assert!(cases.len() >= 50, "{} rows", cases.len());
    let mut bad = Vec::new();
    for ((name, ours), case) in readings(true).into_iter().zip(cases) {
        let ours = match ours {
            Ok(o) => o,
            Err(e) => {
                bad.push(format!("{name}: {e}"));
                continue;
            }
        };
        let theirs_static = static_code(case.get("ir")).is_some();
        for k in MODULE_MEMBERS {
            if theirs_static && *k != "ir" {
                continue;
            }
            let o = ours.iter().find(|(x, _)| x == k).map(|(_, v)| v);
            let t = case.get(k);
            if o.is_none() && t.is_none() {
                continue;
            }
            if let Some(diff) = first_difference(k, o.unwrap_or(&Json::Null), t.unwrap_or(&Json::Null)) {
                bad.push(format!("{name}: {diff}"));
                break;
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn read_as_3_1_the_4_0_syntax_stays_refused() {
    let mut bad = Vec::new();
    for (name, ours) in readings(false) {
        if READ_UNDER_3_1.contains(&name.as_str()) {
            continue;
        }
        let ir = ours.ok().and_then(|o| o.into_iter().find(|(k, _)| k == "ir").map(|(_, v)| v));
        if static_code(ir.as_ref()).as_deref() != Some("XPST0003") {
            bad.push(name);
        }
    }
    assert!(bad.is_empty(), "read under 3.1: {bad:?}");
}
