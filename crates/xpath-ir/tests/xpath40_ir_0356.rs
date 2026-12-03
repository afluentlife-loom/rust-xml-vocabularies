//! cl plan-0356 (decision 580): xpath-ir's next XPath 4.0 gaps, the ones
//! cl plan-0347 R3 named, each group against the CL engine's own answer
//! (EVALUATE-XPATH under :4.0 and :3.1; cl plan-0356/s1-oracle.tsv) and
//! each pinned by its own test, so removing one group reddens one test.
//! Under 3.1 every answer is the one before the group.

use weft_xpath_ir::xquery::evaluate_text_message;

/// TEXT's answer read and evaluated as XQuery 4.0 (V40) or 3.1: its value,
/// or `error CODE message', as examples/xq.rs --batch writes it.
fn answer(text: &str, v40: bool) -> String {
    match evaluate_text_message(text, v40) {
        Ok(s) => s,
        Err(e) => format!("error {e}"),
    }
}

/// The error code of TEXT's answer, or `= VALUE'.
fn outcome(text: &str, v40: bool) -> String {
    let a = answer(text, v40);
    match a.strip_prefix("error ") {
        Some(e) if e.starts_with("not yet") || e.starts_with("NOTYET") => "NOTYET".to_string(),
        Some(e) => e.split_whitespace().next().unwrap_or("").to_string(),
        None => format!("= {a}"),
    }
}

/// Group X: a value that is no node where a node is required is XPTY0004
/// under 4.0 (spec:xpath-40#id-path-operator “Path Operator (/)” for E1 of a path, spec:xpath-40#id-axis-steps “Axis Steps” for an axis step's
/// context item, spec:xpath-40#id-absolute-path-expressions “Absolute Path Expressions” for `/'), XPath 3.1's XPTY0019 / XPTY0020 under 3.1;
/// a map or an array under 4.0 is a JNode, which this port has not.
#[test]
fn a_step_from_a_non_node_is_xpty0004_under_4_0() {
    for (text, code_31) in [
        ("(200)/child::*", "XPTY0019"),
        ("(200)/self::node()", "XPTY0019"),
        ("1/3", "XPTY0019"),
        ("(1 to 3)/string()", "XPTY0019"),
        ("(parse-xml('<a/>'), 1)/*", "XPTY0019"),
        ("('a')/..", "XPTY0019"),
        ("true#0/child::*", "XPTY0019"),
        ("1//a", "XPTY0019"),
        ("1 ! child::*", "XPTY0020"),
        ("1 ! ..", "XPTY0020"),
        ("true#0 ! child::*", "XPTY0020"),
        ("1 ! (/)", "XPTY0020"),
        ("1 ! (//a)", "XPTY0020"),
    ] {
        assert_eq!(outcome(text, true), "XPTY0004", "{text} under 4.0");
        assert_eq!(outcome(text, false), code_31, "{text} under 3.1");
    }
    // the four -or-self-1 cases (qt4 prod/AxisStep.*-or-self): 4.0 syntax
    for axis in ["following-or-self", "following-sibling-or-self", "preceding-or-self", "preceding-sibling-or-self"] {
        assert_eq!(outcome(&format!("(200)/{axis}::*"), true), "XPTY0004", "{axis}");
    }
    for text in ["{ 'a': 1 }/a", "[ 1 ] ! child::*", "{ 'a': 1 } ! (/)"] {
        assert_eq!(outcome(text, true), "NOTYET", "{text} under 4.0");
    }
    assert_eq!(outcome("parse-xml('<a><b/></a>')/a/b ! name()", true), "= b");
}

/// Group I: the item axis (spec:xpath-40#axes “Axes”) from an XNode is XPTY0004
/// (JAxes-394), from another non-node XPTY0004 under 4.0; from a map or an
/// array it is a JNode's, which this port has not. Under 3.1 `item::' is
/// no axis (XPST0003).
#[test]
fn the_item_axis_from_an_xnode_is_xpty0004() {
    for text in [
        "parse-xml('<a/>')/item::*",
        "parse-xml('<a/>')/a/item::node()",
        "count(parse-xml('<a><b/></a>')//item::*)",
        "parse-xml('<a/>') ! item::*",
        "parse-xml('<a b=\"1\"/>')/a/@b/item::*",
        "(1)/item::*",
        "1 ! item::*",
    ] {
        assert_eq!(outcome(text, true), "XPTY0004", "{text} under 4.0");
        assert_eq!(outcome(text, false), "XPST0003", "{text} under 3.1");
    }
    for text in ["{ 'a': 1 }/item::*", "[ 1 ] ! item::*"] {
        assert_eq!(outcome(text, true), "NOTYET", "{text} under 4.0");
    }
}

/// Group F: F&O 4.0's fn:siblings and fn:type-of with the engine's bodies
/// (FN:|siblings|, FN:|type-of|), and fn:jtree, whose value is a JNode this
/// port has not, the JNode not-yet by name. Under 3.1 none is in the static
/// context (XPST0017).
#[test]
fn fn_siblings_and_fn_type_of_are_the_engines() {
    for (text, want) in [
        ("type-of(())", "= empty-sequence()"),
        ("type-of((1, 2))", "= xs:integer+"),
        ("type-of((1, 'a', 2))", "= (xs:integer|xs:string)+"),
        ("type-of(xs:byte(1))", "= xs:byte"),
        ("type-of(xs:NCName('a'))", "= xs:NCName"),
        ("type-of(([], {}, true#0))", "= (array(*)|map(*)|fn(*))+"),
        ("type-of(parse-xml('<a xmlns:b=\"http://b/\"/>')/a/namespace::b)", "= namespace-node()"),
        ("type-of((parse-xml('<a/>'), 1, 2))", "= (document-node()|xs:integer)+"),
        ("string-join(siblings(parse-xml('<a><b/>t<c/></a>')//c) ! string(node-name()), ',')", "= b,,c"),
        ("count(siblings(parse-xml('<!--x--><a/>')/a))", "= 2"),
        ("siblings(parse-xml('<a b=\"1\" c=\"2\"/>')/a/@b) ! name()", "= b"),
        ("string(siblings(parse-xml('<a xmlns:b=\"http://b/\"/>')/a/namespace::b))", "= http://b/"),
        ("string-join(parse-xml('<a><b/><c/></a>')/a/b ! siblings() ! name(), ',')", "= b,c"),
        ("count(siblings(()))", "= 0"),
        ("siblings(1)", "XPTY0004"),
        ("1 ! siblings()", "XPTY0004"),
        ("siblings()", "XPDY0002"),
        ("jtree(1)", "NOTYET"),
    ] {
        assert_eq!(outcome(text, true), want, "{text} under 4.0");
    }
    for text in ["type-of(1)", "siblings(())", "jtree(1)"] {
        assert_eq!(outcome(text, false), "XPST0017", "{text} under 3.1");
    }
}
