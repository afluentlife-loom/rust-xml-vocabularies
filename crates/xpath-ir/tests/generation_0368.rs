//! cl plan-0368 (612; cl plan-0366 R2): a run's language generation is the
//! engine's — the host's, or 4.0 where the main module declares `xquery
//! version "4.0"' (Members::run_40; the engine's EVAL-LANGUAGE-VERSION over
//! MAIN-MODULE-LANGUAGE-STAMP). A declared "3.1" does not lower a 4.0 host
//! (DECLARED-LANGUAGE-VERSION: the host's flag and the declaration meet as an
//! OR). A library is run under its importer's generation, whatever it
//! declares. Each cell's answer is the CL engine's (cl plan-0366's
//! gcells.lisp, re-run at cl plan-0368's base: s1-cl-gcells.tsv), under a
//! 3.1 host and a 4.0 host: an xs:positiveInteger parameter given 3 is
//! coerced under 4.0 and refused (XPTY0004) under 3.1. Until cl plan-0368
//! the seven a main module declaring 4.0 answers under a 3.1 host were
//! XPTY0004 here.

use weft_xpath_ir::xquery::evaluate_text_message_with;

/// (path under file:///pins/, text).
const FILES: &[(&str, &str)] = &[
    ("a40.xq", "xquery version \"4.0\"; module namespace a=\"urn:a\"; declare function a:f($p as xs:positiveInteger) { $p }; declare function a:g() { function($p as xs:positiveInteger) { $p } };"),
    ("a31.xq", "xquery version \"3.1\"; module namespace a=\"urn:a\"; declare function a:f($p as xs:positiveInteger) { $p }; declare function a:g() { function($p as xs:positiveInteger) { $p } };"),
];

/// (cell, query, the engine's answer under a 3.1 host, under a 4.0 host);
/// `!' an error's code.
const CELLS: &[(&str, &str, &str, &str)] = &[
    ("L-a40-m3.1-import", "xquery version \"3.1\"; import module namespace a=\"urn:a\" at \"{ROOT}a40.xq\"; a:f(3)", "!XPTY0004", "3"),
    ("L-a40-m3.1-item", "xquery version \"3.1\"; import module namespace a=\"urn:a\" at \"{ROOT}a40.xq\"; a:g()(3)", "!XPTY0004", "3"),
    ("L-a40-m3.1-load", "xquery version \"3.1\"; load-xquery-module(\"urn:a\", map{\"location-hints\":\"{ROOT}a40.xq\"})?functions?(QName(\"urn:a\",\"f\"))?1(3)", "!XPTY0004", "3"),
    ("L-a40-m4.0-import", "xquery version \"4.0\"; import module namespace a=\"urn:a\" at \"{ROOT}a40.xq\"; a:f(3)", "3", "3"),
    ("L-a40-m4.0-item", "xquery version \"4.0\"; import module namespace a=\"urn:a\" at \"{ROOT}a40.xq\"; a:g()(3)", "3", "3"),
    ("L-a40-m4.0-load", "xquery version \"4.0\"; load-xquery-module(\"urn:a\", map{\"location-hints\":\"{ROOT}a40.xq\"})?functions?(QName(\"urn:a\",\"f\"))?1(3)", "3", "3"),
    ("L-a31-m3.1-import", "xquery version \"3.1\"; import module namespace a=\"urn:a\" at \"{ROOT}a31.xq\"; a:f(3)", "!XPTY0004", "3"),
    ("L-a31-m3.1-item", "xquery version \"3.1\"; import module namespace a=\"urn:a\" at \"{ROOT}a31.xq\"; a:g()(3)", "!XPTY0004", "3"),
    ("L-a31-m3.1-load", "xquery version \"3.1\"; load-xquery-module(\"urn:a\", map{\"location-hints\":\"{ROOT}a31.xq\"})?functions?(QName(\"urn:a\",\"f\"))?1(3)", "!XPTY0004", "3"),
    ("L-a31-m4.0-import", "xquery version \"4.0\"; import module namespace a=\"urn:a\" at \"{ROOT}a31.xq\"; a:f(3)", "3", "3"),
    ("L-a31-m4.0-item", "xquery version \"4.0\"; import module namespace a=\"urn:a\" at \"{ROOT}a31.xq\"; a:g()(3)", "3", "3"),
    ("L-a31-m4.0-load", "xquery version \"4.0\"; load-xquery-module(\"urn:a\", map{\"location-hints\":\"{ROOT}a31.xq\"})?functions?(QName(\"urn:a\",\"f\"))?1(3)", "3", "3"),
    ("G1-m4.0", "xquery version \"4.0\"; function($p as xs:positiveInteger) { $p }(3)", "3", "3"),
    ("G3-m3.1", "xquery version \"3.1\"; function($p as xs:positiveInteger) { $p }(3)", "!XPTY0004", "3"),
];

fn answer(query: &str, host_40: bool) -> String {
    let fill = |t: &str| t.replace("{ROOT}", "file:///pins/");
    let modules: Vec<(&str, &str, &str)> = FILES.iter().map(|(p, t)| ("urn:p368:none", *p, *t)).collect();
    match evaluate_text_message_with(&fill(query), &modules, host_40) {
        Ok(v) => v,
        Err(e) => format!("!{}", e.split(' ').next().unwrap_or("")),
    }
}

#[test]
fn a_main_module_declaring_4_0_runs_under_4_0_whatever_its_host() {
    let mut bad = Vec::new();
    for (cell, query, want31, want40) in CELLS {
        for (host_40, want) in [(false, want31), (true, want40)] {
            let got = answer(query, host_40);
            if got != *want {
                bad.push(format!("{cell} under a {} host: {got} (the engine {want})", if host_40 { "4.0" } else { "3.1" }));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

#[test]
fn the_declaration_alone_chooses_no_generation_but_4_0() {
    // a module with no declaration runs under its host's generation, as one
    // declaring 3.1 does under a 3.1 host
    let q = "function($p as xs:positiveInteger) { $p }(3)";
    assert_eq!(answer(q, false), "!XPTY0004");
    assert_eq!(answer(q, true), "3");
}
