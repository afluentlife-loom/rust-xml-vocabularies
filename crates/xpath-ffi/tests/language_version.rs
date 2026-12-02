//! cl plan-0336 (decision 533, cl plan-0325's R2): a host asks for XPath
//! 4.0 on the static context ([`LanguageVersion`]), the default 3.1. The
//! choice is the parser's: under 4.0 a text reads as the engine's 4.0 does
//! (EVALUATE-XPATH under :LANGUAGE-VERSION :4.0, the values below the
//! engine's, plan-0336/s1-engine.tsv); what xpath-ir's planner does not
//! evaluate of that reading is Unsupported, by name — since cl plan-0341
//! (decision 550) only its residue; cl plan-0325 R3's five productions are
//! read since then too; xpath-ir's own 4.0 (xp40) is set with it, and with
//! it the engine's 4.0 evaluation rules (cl plan-0341, decision 549).

use std::sync::Arc;
use xpath_ffi::{Item, LanguageVersion, StaticContext, XPath, XPathError};

fn context(version: Option<LanguageVersion>) -> Arc<StaticContext> {
    let c = StaticContext::new();
    if let Some(v) = version {
        c.set_language_version(v);
    }
    c
}

fn eval_in(text: &str, version: Option<LanguageVersion>) -> Result<Vec<Item>, XPathError> {
    XPath::compile(text.into(), context(version))?.evaluate(None, Vec::new())
}

fn forty(text: &str) -> Result<Vec<Item>, XPathError> {
    eval_in(text, Some(LanguageVersion::Xpath40))
}

/// The one item TEXT gives under 4.0, as its string.
fn one(text: &str) -> String {
    match forty(text) {
        Ok(v) => match v.as_slice() {
            [Item::Integer { value, .. }] => value.to_string(),
            [Item::String { value, .. }] => value.clone(),
            [Item::Boolean { value }] => value.to_string(),
            other => panic!("{text}: {other:?}"),
        },
        Err(e) => panic!("{text}: {e}"),
    }
}

fn code(r: Result<Vec<Item>, XPathError>) -> String {
    match r {
        Err(e) => e.code().to_string(),
        Ok(v) => panic!("{v:?}"),
    }
}

/// The 4.0 texts the parser reads and the planner evaluates, each with the
/// engine's 4.0 value.
const READ_40: &[(&str, &str)] = &[
    ("0x1F + 1", "32"),
    ("0b101 + 1", "6"),
    ("1_000_000", "1000000"),
    ("fn($x) { $x + 1 }(2)", "3"),
    ("1 => fn($x) { $x + 1 }()", "2"),
    ("Q{http://www.w3.org/2005/xpath-functions}fn:abs(-1)", "1"),
    ("string(element #a { 'x' })", "x"),
    ("count(element #r { element #a {}, element #b {} }/a/following-sibling-or-self::*)", "2"),
    ("string-join(element #r { element #a {}, element #b {}, element #c {} }/child::(a|c) ! name(), ' ')", "a c"),
    // the focus function's pipeline (cl plan-0341 G1)
    ("fn { . + 1 }(2)", "3"),
    ("function { . * 2 }(5)", "10"),
    ("'abc' => fn { string-length(.) }()", "3"),
    // keyword arguments (G2)
    ("string-join(('a', 'b'), separator := '-')", "a-b"),
    ("substring('abcde', start := 2, length := 2)", "bc"),
    // QName literals (G3)
    ("prefix-from-QName(#xs:integer)", "xs"),
    // a keyless map entry (G4)
    ("map { map { 'a': 1 } }?a", "1"),
    // enum and record types (G5)
    ("'a' instance of enum('a', 'b')", "true"),
    ("map {'x': 1} instance of record(x)", "true"),
];

#[test]
fn the_default_is_xpath_3_1() {
    for (text, _) in READ_40 {
        assert_eq!(code(eval_in(text, None)), "XPST0003", "{text}, the default");
        assert_eq!(code(eval_in(text, Some(LanguageVersion::Xpath31))), "XPST0003", "{text}, 3.1 asked for");
    }
    assert_eq!(LanguageVersion::default(), LanguageVersion::Xpath31);
}

#[test]
fn xpath_4_0_asked_for_reads_as_the_engine_does() {
    for (text, value) in READ_40 {
        assert_eq!(one(text), *value, "{text}");
    }
    // the engine's static errors under 4.0: a keyless entry that is an
    // atomic literal (KEYLESS-MAP-ENTRY), an item() map key (TYPED-MAP-TYPE)
    assert_eq!(code(forty("map { 1 }")), "XPTY0004");
    assert_eq!(code(forty("map {} instance of map(item(), item())")), "XPST0152");
    // and a computed constructor named by a bare name, which the engine's
    // XPath 4.0 does not read either (a QName literal or an expression)
    assert_eq!(code(forty("element a { 'x' }")), "XPST0003");
    // 3.1 text reads as under 3.1
    assert_eq!(one("string-join(('x', 'y'), '-')"), "x-y");
}

/// What the parser reads under 4.0 and xpath-ir's planner does not yet
/// evaluate: Unsupported, naming the head it lacks (the engine's 4.0 value
/// beside each).
#[test]
fn what_the_planner_lacks_is_unsupported_by_name() {
    for (text, lacks, engine) in [
        // what remains (cl plan-0341's residue): a kernel body F&O 4.0
        // declares and this port has not, and keyword placeholders out of
        // their parameters' order
        // (fn:round#3 until cl plan-0353 G1 gave it a body)
        ("op(operator := '+')(1, 2)", "missing function: fn:op#1", "3"),
        ("substring(length := ?, start := ?, value := 'abcde')(2, 3)", "missing head: keyword placeholders out of their parameters' order", "cd"),
    ] {
        match forty(text) {
            Err(XPathError::Unsupported { message }) => assert_eq!(message, lacks, "{text} (the engine's 4.0: {engine})"),
            other => panic!("{text}: {other:?}"),
        }
        let default = code(eval_in(text, None));
        assert!(default == "XPST0003" || (default == "XPST0017" && lacks.starts_with("missing function")), "{text}, the default: {default}");
    }
}

/// cl plan-0325 R3's five productions, read under 4.0 since cl plan-0341
/// (decision 550) and evaluated as the engine evaluates them; XPST0003
/// under the default.
#[test]
fn the_five_productions_are_read_under_4_0() {
    for (text, value) in [("{ 'a': 1 }?a", "1"), ("string-join((1, 2) =!> string(), ',')", "1,2"), ("map {16: 'x'}?0x10", "x"), ("1 instance of (xs:string | xs:integer)", "true"), ("'abc' -> string-length(.)", "3")] {
        assert_eq!(one(text), value, "{text}");
        assert_eq!(code(eval_in(text, None)), "XPST0003", "{text}, the default");
    }
}

/// The engine's three 4.0 evaluation rules (CK:*IMPLEMENTED-40-RULES*),
/// each xpath-ir's under xp40 and 3.1's under the default: the implicit
/// casting table (1.5, XPTY0004 under 3.1), and since cl plan-0341
/// (decision 549, plan-0336 R2) the two comparison rules — a decimal
/// against a double compared exactly, an untypedAtomic against a numeric
/// cast to its primitive type — false under 4.0, as the engine's 4.0 says,
/// and true under 3.1.
#[test]
fn the_engines_4_0_rules_are_read_under_4_0() {
    let casting = "function($x as xs:decimal) { $x }(1.5e0)";
    assert!(matches!(forty(casting).unwrap().as_slice(), [Item::Decimal { lexical }] if lexical == "1.5"));
    assert_eq!(code(eval_in(casting, None)), "XPTY0004");
    for text in ["0.1e0 eq 0.1", "xs:untypedAtomic('1.00000000000000000001') = 1"] {
        assert_eq!(one(text), "false", "{text}");
        assert!(matches!(eval_in(text, None).unwrap().as_slice(), [Item::Boolean { value: true }]), "{text}, the default");
    }
}

/// The version is read when an expression is compiled: a handle keeps the
/// reading it was compiled with.
#[test]
fn the_version_is_read_at_compile() {
    let c = context(Some(LanguageVersion::Xpath40));
    let x = XPath::compile("0x1F".into(), Arc::clone(&c)).unwrap();
    c.set_language_version(LanguageVersion::Xpath31);
    assert!(matches!(x.evaluate(None, Vec::new()).unwrap().as_slice(), [Item::Integer { value: 31, .. }]));
    assert!(matches!(XPath::compile("0x1F".into(), c), Err(XPathError::Static { code, .. }) if code == "XPST0003"));
}

#[test]
fn a_raw_non_char_is_refused_under_either_version_and_a_c0_control_under_3_1() {
    // cl plan-0338 (decision 540): compile reads by xpath-parse, which asks
    // FN::REFUSE-RAW-XPATH-NON-CHAR's question first; 4.0's Char is XML
    // 1.1's, so a C0 control stands there, and a C1 control under both
    let code = |text: &str, v: LanguageVersion| XPath::compile(text.into(), context(Some(v))).err().map(|e| e.code().to_string());
    for v in [LanguageVersion::Xpath31, LanguageVersion::Xpath40] {
        assert_eq!(code("'a\u{0}b'", v), Some("XPST0003".into()), "{v:?}");
        assert_eq!(code("'a\u{FFFE}b'", v), Some("XPST0003".into()), "{v:?}");
        assert_eq!(code("'a\u{80}b'", v), None, "{v:?}");
    }
    assert_eq!(code("'a\u{1}b'", LanguageVersion::Xpath31), Some("XPST0003".into()));
    assert_eq!(code("'a\u{1}b'", LanguageVersion::Xpath40), None);
}
