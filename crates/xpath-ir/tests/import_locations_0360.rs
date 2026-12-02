//! cl plan-0360 (604; cl plan-0358, decision 587): a library module's
//! relative location hint is resolved against the library's own location,
//! the URI it was read from (XQ::MODULE-LOCATION-HINT; spec:xquery-31#id-base-uri-decl
//! “Base URI Declaration”, XQuery 3.1 §4.5), and a main module's against the
//! query's static base. Every library below is handed to the door under a
//! target namespace no import names, so only a hint reaches one; the query
//! is file:///pins/query.xq, a decoy rel.xq beside it. Each cell's answer is
//! the CL engine's (cl plan-0360's lcells.lisp at cl 1434a90d, the same
//! tree on disk). Until cl plan-0360 every import cell was XQST0059 here
//! (no hint read; the door's own files not handed to its imports) and the
//! fn:load-xquery-module cell FOQM0003.

use weft_xpath_ir::xquery::evaluate_text_message_with;

/// (path under file:///pins/, text); `{ROOT}' is file:///pins/.
const FILES: &[(&str, &str)] = &[
    ("d/lib.xq", "module namespace lib = 'urn:p360:lib'; import module namespace rel = 'urn:p360:rel' at 'rel.xq'; declare function lib:f() { 'lib+' || rel:g() };"),
    ("d/rel.xq", "module namespace rel = 'urn:p360:rel'; declare function rel:g() { 'rel' };"),
    ("rel.xq", "module namespace rel = 'urn:p360:rel'; declare function rel:g() { 'decoy' };"),
    ("d/lib1.xq", "module namespace lib1 = 'urn:p360:lib1'; import module namespace rel1 = 'urn:p360:rel1' at 'rel1.xq'; declare function lib1:f() { 'lib1+' || rel1:g() };"),
    ("d/rel1.xq", "module namespace rel1 = 'urn:p360:rel1'; declare function rel1:g() { 'rel1' };"),
    ("d/nest.xq", "module namespace nest = 'urn:p360:nest'; import module namespace deep = 'urn:p360:deep' at 'e/deep.xq'; declare function nest:f() { 'nest+' || deep:g() };"),
    ("d/e/deep.xq", "module namespace deep = 'urn:p360:deep'; import module namespace sib = 'urn:p360:sib' at '../sib.xq'; declare function deep:g() { 'deep+' || sib:g() };"),
    ("d/sib.xq", "module namespace sib = 'urn:p360:sib'; declare function sib:g() { 'sib' };"),
    ("d/cyc1.xq", "module namespace cyc1 = 'urn:p360:cyc1'; import module namespace cyc2 = 'urn:p360:cyc2' at 'cyc2.xq'; declare function cyc1:f() { 'cyc1+' || cyc2:g() }; declare function cyc1:h() { 'h1' };"),
    ("d/cyc2.xq", "module namespace cyc2 = 'urn:p360:cyc2'; import module namespace cyc1 = 'urn:p360:cyc1' at 'cyc1.xq'; declare function cyc2:g() { 'cyc2+' || cyc1:h() };"),
    ("d/libabs.xq", "module namespace libabs = 'urn:p360:libabs'; import module namespace rel = 'urn:p360:rel' at '{ROOT}d/rel.xq'; declare function libabs:f() { 'libabs+' || rel:g() };"),
    ("nest7.xq", "module namespace nest7 = 'urn:p360:nest7'; import module namespace deep7 = 'urn:p360:deep7' at 'e/deep7.xq'; declare function nest7:f() { 'nest7+' || deep7:g() };"),
    ("e/deep7.xq", "module namespace deep7 = 'urn:p360:deep7'; import module namespace sib7 = 'urn:p360:sib7' at '../sib7.xq'; declare function deep7:g() { 'deep7+' || sib7:g() };"),
    ("sib7.xq", "module namespace sib7 = 'urn:p360:sib7'; declare function sib7:g() { 'sib7' };"),
    ("lib3.xq", "module namespace lib3 = 'urn:p360:lib3'; import module namespace rel3 = 'urn:p360:rel3' at 'rel3.xq'; declare function lib3:f() { 'lib3+' || rel3:g() };"),
    ("rel3.xq", "module namespace rel3 = 'urn:p360:rel3'; declare function rel3:g() { 'rel3' };"),
];

/// (cell, query, the engine's answer).
const CELLS: &[(&str, &str, &str)] = &[
    ("L1", "import module namespace lib1 = 'urn:p360:lib1' at '{ROOT}d/lib1.xq'; lib1:f()", "lib1+rel1"),
    ("L2", "import module namespace nest = 'urn:p360:nest' at '{ROOT}d/nest.xq'; nest:f()", "nest+deep+sib"),
    ("L3", "import module namespace cyc1 = 'urn:p360:cyc1' at '{ROOT}d/cyc1.xq'; cyc1:f()", "cyc1+cyc2+h1"),
    ("L4", "import module namespace lib = 'urn:p360:lib' at '{ROOT}d/lib.xq'; lib:f()", "lib+rel"),
    ("L5", "load-xquery-module('urn:p360:lib', map{'location-hints': '{ROOT}d/lib.xq', 'trusted': true()})?functions(QName('urn:p360:lib', 'f'))(0)()", "lib+rel"),
    ("L7", "import module namespace nest7 = 'urn:p360:nest7' at 'nest7.xq'; nest7:f()", "nest7+deep7+sib7"),
    ("K1", "import module namespace libabs = 'urn:p360:libabs' at '{ROOT}d/libabs.xq'; libabs:f()", "libabs+rel"),
    ("K2", "import module namespace rel = 'urn:p360:rel' at 'd/rel.xq'; rel:g()", "rel"),
    ("K2b", "import module namespace rel = 'urn:p360:rel' at 'rel.xq'; rel:g()", "decoy"),
    ("K3", "import module namespace lib3 = 'urn:p360:lib3' at 'lib3.xq'; lib3:f()", "lib3+rel3"),
];

#[test]
fn a_librarys_relative_hint_is_resolved_against_the_library_and_a_main_modules_against_the_query() {
    let fill = |t: &str| t.replace("{ROOT}", "file:///pins/");
    let texts: Vec<(String, String)> = FILES.iter().map(|(p, t)| (p.to_string(), fill(t))).collect();
    let modules: Vec<(&str, &str, &str)> = texts.iter().map(|(p, t)| ("urn:p360:none", p.as_str(), t.as_str())).collect();
    let mut bad = Vec::new();
    for (cell, query, want) in CELLS {
        let got = evaluate_text_message_with(&fill(query), &modules, false).unwrap_or_else(|e| format!("! {e}"));
        if got != *want {
            bad.push(format!("{cell}: {got} (the engine {want})"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
