//! cl plan-0368 (602; cl plan-0363 R1): a module's `declare base-uri'
//! governs its relative location hints — absolute as written, or made
//! absolute against the base the module is read under (a library's file, a
//! main module's query base), and a library's declared base before its file
//! (hint_base, XQ::MODULE-HINT-BASE's order; spec:xquery-31#id-base-uri-decl
//! “Base URI Declaration”, XQuery 3.1 §4.5). cl plan-0363's D cells and its
//! controls under file:///pins/, the query file:///pins/query.xq (the
//! oracle's q/), a decoy rel.xq beside it; every answer the CL engine's
//! (cl plan-0368's cells611.lisp at cl 1b97ca94: s1-cl-cells611.txt), under
//! both generations. Until cl plan-0368 D1 and D3 read the decoy, D2, D4 and
//! D7 the file beside the library, D2b and D5 were XQST0059. cl plan-0360's
//! L and K cells (tests/import_locations_0360.rs) are the controls with no
//! declaration.

use weft_xpath_ir::xquery::evaluate_text_message_with;

/// (path under file:///pins/, text); `{ROOT}' is file:///pins/.
const FILES: &[(&str, &str)] = &[
    ("d/rel.xq", "module namespace rel = 'urn:rel'; declare function rel:g() { 'rel-in-d/' };"),
    ("d/e/rel.xq", "module namespace rel = 'urn:rel'; declare function rel:g() { 'rel-in-d/e/' };"),
    ("d/sub/x/rel.xq", "module namespace rel = 'urn:rel'; declare function rel:g() { 'rel-in-d/sub/x/' };"),
    ("d/sub/rel.xq", "module namespace rel = 'urn:rel'; declare function rel:g() { 'rel-in-d/sub/' };"),
    ("rel.xq", "module namespace rel = 'urn:rel'; declare function rel:g() { 'rel-in-q/ (DECOY at the query base)' };"),
    ("d/lib.xq", "module namespace lib = 'urn:lib'; import module namespace rel = 'urn:rel' at 'rel.xq'; declare function lib:f() { 'lib+' || rel:g() };"),
    ("d/declbase.xq", "module namespace db = 'urn:db'; declare base-uri '{ROOT}d/e/'; import module namespace rel = 'urn:rel' at 'rel.xq'; declare function db:f() { 'db+' || rel:g() };"),
    ("d/declbase2.xq", "module namespace db2 = 'urn:db2'; declare base-uri '{ROOT}d/e/'; import module namespace deep2 = 'urn:deep2' at 'deep2.xq'; declare function db2:f() { 'db2+' || deep2:g() };"),
    ("d/e/deep2.xq", "module namespace deep2 = 'urn:deep2'; declare function deep2:g() { 'deep2-in-d/e/' };"),
    ("d/declrel.xq", "module namespace dr = 'urn:dr'; declare base-uri 'e/'; import module namespace rel = 'urn:rel' at 'rel.xq'; declare function dr:f() { 'dr+' || rel:g() };"),
    ("d/outer.xq", "module namespace outer = 'urn:outer'; declare base-uri '{ROOT}d/sub/'; import module namespace inner = 'urn:inner' at 'x/inner.xq'; declare function outer:f() { 'outer+' || inner:f() };"),
    ("d/sub/x/inner.xq", "module namespace inner = 'urn:inner'; import module namespace rel = 'urn:rel' at 'rel.xq'; declare function inner:f() { 'inner+' || rel:g() };"),
    ("d/typeddecl.xq", "module namespace typed = 'urn:typed'; declare base-uri '{ROOT}d/e/'; import module namespace rt = 'urn:rt' at 'rt.xq'; declare function typed:mk($x as xs:double) as rt:pt { {'x': $x} };"),
    ("d/e/rt.xq", "module namespace rt = 'urn:rt'; declare record rt:pt(x as xs:double, y as xs:double := 7);"),
    ("d/rt.xq", "module namespace rt = 'urn:rt'; declare record rt:pt(x as xs:double, y as xs:double := 99);"),
    ("d/declabs.xq", "module namespace da = 'urn:da'; declare base-uri '{ROOT}d/e/'; import module namespace rel = 'urn:rel' at '{ROOT}d/rel.xq'; declare function da:f() { 'da+' || rel:g() };"),
];

/// (cell, query, the engine's answer).
const CELLS: &[(&str, &str, &str)] = &[
    ("D1", "declare base-uri '{ROOT}d/'; import module namespace rel = 'urn:rel' at 'rel.xq'; rel:g()", "rel-in-d/"),
    ("D2", "import module namespace db = 'urn:db' at '{ROOT}d/declbase.xq'; db:f()", "db+rel-in-d/e/"),
    ("D2b", "import module namespace db2 = 'urn:db2' at '{ROOT}d/declbase2.xq'; db2:f()", "db2+deep2-in-d/e/"),
    ("D3", "declare base-uri 'd/'; import module namespace rel = 'urn:rel' at 'rel.xq'; rel:g()", "rel-in-d/"),
    ("D4", "import module namespace dr = 'urn:dr' at '{ROOT}d/declrel.xq'; dr:f()", "dr+rel-in-d/e/"),
    ("D5", "import module namespace outer = 'urn:outer' at '{ROOT}d/outer.xq'; outer:f()", "outer+inner+rel-in-d/sub/x/"),
    ("D7", "load-xquery-module('urn:db', map {'location-hints': '{ROOT}d/declbase.xq', 'trusted': true()})?functions(QName('urn:db', 'f'))(0)()", "db+rel-in-d/e/"),
    ("D8", "import module namespace da = 'urn:da' at '{ROOT}d/declabs.xq'; da:f()", "da+rel-in-d/"),
    ("K1", "import module namespace lib = 'urn:lib' at '{ROOT}d/lib.xq'; lib:f()", "lib+rel-in-d/"),
    ("K2", "import module namespace rel = 'urn:rel' at 'rel.xq'; rel:g()", "rel-in-q/ (DECOY at the query base)"),
    ("K4", "declare base-uri '{ROOT}d/'; import module namespace rel = 'urn:rel' at '{ROOT}d/e/rel.xq'; rel:g()", "rel-in-d/e/"),
];

#[test]
fn a_declared_base_resolves_a_modules_relative_hints() {
    let fill = |t: &str| t.replace("{ROOT}", "file:///pins/");
    let texts: Vec<(String, String)> = FILES.iter().map(|(p, t)| (p.to_string(), fill(t))).collect();
    let modules: Vec<(&str, &str, &str)> = texts.iter().map(|(p, t)| ("urn:p368:none", p.as_str(), t.as_str())).collect();
    let mut bad = Vec::new();
    for (cell, query, want) in CELLS {
        for v40 in [false, true] {
            let got = evaluate_text_message_with(&fill(query), &modules, v40).unwrap_or_else(|e| format!("! {e}"));
            if got != *want {
                bad.push(format!("{cell} ({}): {got} (the engine {want})", if v40 { "4.0" } else { "3.1" }));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
