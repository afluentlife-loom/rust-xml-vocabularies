//! cl plan-0628 (decision 1062; cl plan-0609 R1): a duplicate key in a map
//! constructor read by host XPath raises XPath 3.1 §3.11.1.1's XQDY0137 —
//! the code XSLT 3.0 §21.4 replaces with XTDE3365 only in an XSLT 3.0
//! stylesheet (xpath-ir's tests/browser_gaps_0628.rs, piece g). The cells
//! table's g-xpath-host.

use xpath_ffi::{StaticContext, XPath};

#[test]
fn g_xpath_host_duplicate_key_is_xqdy0137() {
    let x = XPath::compile("map:size(map{'a': 1, 'a': 2})".into(), StaticContext::new()).expect("compiles");
    let e = x.evaluate(None, Vec::new()).expect_err("a duplicate key");
    assert_eq!(e.code(), "XQDY0137");
    let ok = XPath::compile("map:size(map{'a': 1, 'b': 2})".into(), StaticContext::new()).expect("compiles");
    assert_eq!(format!("{:?}", ok.evaluate(None, Vec::new()).expect("two keys")), r#"[Integer { value: 2, type_name: "xs:integer" }]"#);
}
