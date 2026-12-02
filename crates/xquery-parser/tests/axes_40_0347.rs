//! cl plan-0347 (decision 572): under 4.0 this reader reads the draft's
//! Axis (spec:xpath-40#axes “Axes”) — the four -or-self axes and `item' in
//! both modes, and in XQuery the namespace axis too (spec:xquery-40#axes,
//! `XQuery supports the namespace axis'), with the abbreviated
//! `namespace-node()' step defaulting to it (spec:xquery-40#abbrev) — where
//! 4.0 is a host's v40 or an XQuery module that declares version "4.0".
//! Until cl plan-0347 every such cell was XPST0003 here (cl plan-0345 R3).
//! Each cell's wire is the CL reader's, in XPath's static context
//! (plan-0347/s1-oracle.tsv); under 3.1 each stays refused.

use weft_xquery_parser::json::Json;
use weft_xquery_parser::peg::Mode;
use weft_xquery_parser::write::{Statics, IMPLICIT_NAMESPACES, XQUERY_PREDECLARED};
use weft_xquery_parser::{read, ReadOptions};

const CELLS: &[(&str, &str)] = &[
    (
        "following-or-self::a[1]",
        r#"{"h":"filter","a":[{"h":"union","a":[{"h":"self","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"following","a":[{"h":"name","a":["a"],"uri":""}]}]},{"h":"integer","a":[1]}]}"#,
    ),
    (
        "preceding-sibling-or-self::a[1]",
        r#"{"h":"path","a":[{"h":"filter","a":[{"h":"call","ns":"","uri":"http://www.w3.org/2005/xpath-functions","name":"reverse","a":[{"h":"union","a":[{"h":"self","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"preceding-sibling","a":[{"h":"name","a":["a"],"uri":""}]}]}]},{"h":"integer","a":[1]}]},{"h":"context-item","a":[]}]}"#,
    ),
    ("item::a", r#"{"h":"item","a":[{"h":"literal","a":["a"]}]}"#),
    ("item :: a", r#"{"h":"item","a":[{"h":"literal","a":["a"]}]}"#),
    ("namespace::a", r#"{"h":"namespace","a":[{"h":"name","a":["a"],"uri":""}]}"#),
    ("namespace-node()", r#"{"h":"namespace","a":[{"h":"kind-test","a":[{"h":"namespace-node","a":[]}]}]}"#),
];

fn statics(extra: &[(String, String)], xq: bool) -> Statics {
    let mut ns = extra.to_vec();
    if xq {
        ns.extend(XQUERY_PREDECLARED.iter().map(|(p, u)| (p.to_string(), u.to_string())));
    }
    ns.extend(IMPLICIT_NAMESPACES.iter().map(|(p, u)| (p.to_string(), u.to_string())));
    Statics { namespaces: ns, default_element_namespace: String::new() }
}

/// TEXT's wire as the exports write it, or the reader's error code.
fn wire(text: &str, mode: Mode, v40: bool) -> String {
    match read(text, ReadOptions { mode, xml11: false, v40, update: false }) {
        Err(e) => e.code,
        Ok((ir, bindings)) if mode == Mode::XQuery => {
            statics(&bindings, true).module_json(&ir).unwrap().body.unwrap_or(Json::Null).to_text()
        }
        Ok((ir, _)) => statics(&[], false).ir(&ir).unwrap().to_text(),
    }
}

#[test]
fn the_4_0_axes_are_read_under_4_0() {
    for (text, want) in CELLS {
        // namespace:: and namespace-node() are XPath 3.1's already
        assert_eq!(wire(text, Mode::XPath, true), *want, "{text} (XPath, v40)");
        assert_eq!(wire(text, Mode::XQuery, true), *want, "{text} (XQuery, v40)");
        let declared = format!("xquery version \"4.0\"; {text}");
        assert_eq!(wire(&declared, Mode::XQuery, false), *want, "{declared}");
    }
}

#[test]
fn under_3_1_they_stay_refused() {
    for (text, _) in CELLS {
        let want = if *text == "namespace-node()" { "XQST0134" } else { "XPST0003" };
        assert_eq!(wire(text, Mode::XQuery, false), want, "{text} (XQuery 3.1)");
        let declared = format!("xquery version \"3.1\"; {text}");
        assert_eq!(wire(&declared, Mode::XQuery, false), want, "{declared}");
        if !text.starts_with("namespace") {
            assert_eq!(wire(text, Mode::XPath, false), "XPST0003", "{text} (XPath 3.1)");
        }
    }
    let e = read("following-or-self : : a", ReadOptions { mode: Mode::XQuery, xml11: false, v40: true, update: false }).unwrap_err();
    assert_eq!(e.code, "XPST0003");
}
