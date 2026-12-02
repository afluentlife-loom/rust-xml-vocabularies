//! cl plan-0360: the XPath mode reads XPath 4.0 by a table of its own
//! (grammar_xpath40.rs: the XPath 3.1 REC's and the XPath 4.0 draft's
//! grammars, composed by peg.lisp BASE-PRODUCTION's XPath arm). Each row of
//! tests/data/xpath-40-grammar-0360.json is a qt4 body this reader's XPath
//! mode refused under 4.0 at 6de9f13 (the first three of each construct
//! class: keyless maps, keyword arguments, `=!>', `->', string templates,
//! QName literals, for member / key / value, let destructuring, `×' `÷',
//! node comparisons, `but with', `coerce as', `otherwise', `fn(', a braced
//! `if', choice, enumeration and record types, …; and a namespace prolog and
//! a lookup key `a:true()' reads), with the CL reader's XPath 4.0 mode's IR
//! of it (qt4-xpath-oracle.json, XQ::PARSE-XPATH-40 at cl 1434a90d). Read as
//! 4.0, every row is that IR node by node; read as 3.1 every row stays
//! XPST0003.

use weft_xpath_ir::json::{self, Json};
use weft_xpath_ir::parse::parity::first_difference;
use weft_xpath_ir::parse::peg::Mode;
use weft_xpath_ir::parse::write::{Statics, IMPLICIT_NAMESPACES};
use weft_xpath_ir::parse::{read_here, ReadOptions};

fn doc() -> Json {
    json::parse(&xdm::host::read_text(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/data/xpath-40-grammar-0360.json")).unwrap()).unwrap()
}

fn s(j: &Json, k: &str) -> String {
    j.get(k).and_then(Json::as_str).unwrap_or("").to_string()
}

/// Each row's text read in XPath mode under V40 and written in its static
/// context: the IR, or the static error by code.
fn readings(v40: bool) -> Vec<(String, Json, Json)> {
    let d = doc();
    weft_xpath_ir::parse::on_stack(weft_xpath_ir::parse::STACK, move || {
        d.get("cases")
            .and_then(Json::as_arr)
            .unwrap()
            .iter()
            .map(|c| {
                let mut ns: Vec<(String, String)> = c
                    .get("namespaces")
                    .and_then(Json::as_arr)
                    .unwrap()
                    .iter()
                    .map(|p| {
                        let p = p.as_arr().unwrap();
                        (p[0].as_str().unwrap().to_string(), p[1].as_str().unwrap().to_string())
                    })
                    .collect();
                for (p, u) in IMPLICIT_NAMESPACES {
                    if !ns.iter().any(|(q, _)| q == p) {
                        ns.push((p.to_string(), u.to_string()));
                    }
                }
                let st = Statics { namespaces: ns, default_element_namespace: s(c, "default-element-namespace") };
                let ours = match read_here(&s(c, "expr"), ReadOptions { mode: Mode::XPath, xml11: false, v40, update: false }) {
                    Err(e) => Json::Obj(vec![("h".into(), Json::Str("static-error".into())), ("a".into(), Json::Arr(vec![Json::Str(e.code)]))]),
                    Ok((ir, _)) => st.ir(&ir).unwrap_or_else(|u| Json::Str(format!("untranslatable {}", u.0))),
                };
                (format!("{}/{}", s(c, "set"), s(c, "name")), ours, c.get("ir").cloned().unwrap_or(Json::Null))
            })
            .collect()
    })
    .unwrap()
}

#[test]
fn every_row_read_as_4_0_is_the_cl_xpath_40_modes_reading() {
    let rows = readings(true);
    assert!(rows.len() >= 50, "{} rows", rows.len());
    let bad: Vec<String> = rows.iter().filter_map(|(name, ours, theirs)| first_difference("ir", ours, theirs).map(|d| format!("{name}: {d}"))).collect();
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn read_as_3_1_the_4_0_syntax_stays_refused() {
    let bad: Vec<String> = readings(false)
        .into_iter()
        .filter(|(_, ours, _)| ours.get("h").and_then(Json::as_str) != Some("static-error") || ours.get("a").and_then(Json::as_arr).and_then(|a| a.first()).and_then(Json::as_str) != Some("XPST0003"))
        .map(|(name, ..)| name)
        .collect();
    assert!(bad.is_empty(), "read under 3.1: {bad:?}");
}
