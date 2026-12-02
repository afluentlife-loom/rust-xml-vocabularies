//! cl plan-0341 (decisions 549, 550; plan-0336 R2 and R3): what a host that
//! asks for XPath 4.0 gets evaluated, group by group — each cell the
//! engine's 4.0 outcome (EVALUATE-XPATH under :LANGUAGE-VERSION :4.0,
//! plan-0341/s1-engine.tsv), rendered as plan-0336's probes render it
//! (each item's string, `;'-joined, or the error's code).

use std::sync::Arc;
use xpath_ffi::{Item, LanguageVersion, StaticContext, XPath, XPathError};

fn eval_in(text: &str, version: LanguageVersion) -> Result<Vec<Item>, XPathError> {
    let c = StaticContext::new();
    c.set_language_version(version);
    XPath::compile(text.into(), Arc::clone(&c))?.evaluate(None, Vec::new())
}

fn render(i: &Item) -> String {
    match i {
        Item::Boolean { value } => value.to_string(),
        Item::Integer { value, .. } => value.to_string(),
        Item::Decimal { lexical } => lexical.clone(),
        Item::Double { value } => value.to_string(),
        Item::Float { value } => value.to_string(),
        Item::String { value, .. } | Item::UntypedAtomic { value } | Item::AnyUri { value } => value.clone(),
        Item::QName { name } => name.local.clone(),
        Item::Atomic { lexical, .. } => lexical.clone(),
        Item::Node { node } => node.string_value(),
        Item::Map { .. } => "<map>".into(),
        Item::Array { .. } => "<array>".into(),
        Item::Function { .. } => "<function>".into(),
    }
}

/// TEXT's outcome under VERSION: `= v ; w' or `! CODE' (`U message' for
/// Unsupported).
fn outcome(text: &str, version: LanguageVersion) -> String {
    match eval_in(text, version) {
        Ok(v) => format!("= {}", v.iter().map(render).collect::<Vec<_>>().join(" ; ")),
        Err(XPathError::Unsupported { message }) => format!("U {message}"),
        Err(e) => format!("! {}", e.code()),
    }
}

/// Each (text, the engine's 4.0, the engine's 3.1) as the port gives it
/// under Xpath40 and under the default.
fn cells(cells: &[(&str, &str, &str)]) {
    for (text, v40, v31) in cells {
        assert_eq!(outcome(text, LanguageVersion::Xpath40), *v40, "{text}, 4.0");
        assert_eq!(outcome(text, LanguageVersion::Xpath31), *v31, "{text}, 3.1");
    }
}

/// C (decision 549): a decimal or integer against a float or double is
/// compared exactly, and an untypedAtomic against a numeric is cast to the
/// numeric's primitive type, under 4.0; 3.1's widening under the default.
#[test]
fn c_the_comparison_rules() {
    cells(&[
        ("0.1e0 eq 0.1", "= false", "= true"),
        ("3.1 = 3.1e0", "= false", "= true"),
        ("0.1e0 gt 0.1", "= true", "= false"),
        ("0.1e0 lt 0.1", "= false", "= false"),
        ("xs:float(0.1) eq 0.1", "= false", "= true"),
        ("xs:float(0.5) eq 0.5", "= true", "= true"),
        ("(0.1e0, 2) = 0.1", "= false", "= true"),
        ("1 eq 1.0e0", "= true", "= true"),
        ("xs:double('NaN') eq 1.0", "= false", "= false"),
        ("xs:double('INF') gt 99999999999999999999.0", "= true", "= true"),
        ("xs:untypedAtomic('1.00000000000000000001') = 1", "= false", "= true"),
        ("xs:untypedAtomic('1.1') = 1.1", "= true", "= true"),
        ("xs:untypedAtomic('0.1') = xs:float(0.1)", "= true", "= false"),
        ("xs:untypedAtomic('1e0') = 1", "= true", "= true"),
        ("xs:untypedAtomic('abc') = 1", "! FORG0001", "! FORG0001"),
        ("xs:untypedAtomic('0.1') lt 0.1e0", "! XPTY0004", "! XPTY0004"),
    ]);
}

/// G1 (decision 550): a focus function, `fn { BODY }' — the engine's
/// (:inline-fn ((:fn-param Z)) NIL (:pipeline (:variable Z) BODY)) — its
/// body in the focus its argument provides, `.' the whole argument; the
/// focus's position and size 1: f() is f(.), position() and last() 1, an
/// axis step from each node of the value. An axis step from an atomic value
/// is XPTY0019 here (a path's step) and XPTY0004 in the engine's 4.0 (`1 !
/// a' too: a rule of the axis step's, not the pipeline's — plan-0341's
/// residue).
#[test]
fn g1_focus_functions() {
    cells(&[
        ("fn { . + 1 }(2)", "= 3", "! XPST0003"),
        ("fn { count(.) }((1, 2, 3))", "= 3", "! XPST0003"),
        ("fn { count(.) }(())", "= 0", "! XPST0003"),
        ("fn { sum(.) }(1 to 4)", "= 10", "! XPST0003"),
        ("fn { position() }(5)", "= 1", "! XPST0003"),
        ("fn { last() }(5)", "= 1", "! XPST0003"),
        ("fn { fn { . * 2 }(. + 1) }(3)", "= 8", "! XPST0003"),
        ("for-each((1, 2), fn { . * 10 })", "= 10 ; 20", "! XPST0003"),
        ("(1, 2, 3) ! fn { . * 10 }(.)", "= 10 ; 20 ; 30", "! XPST0003"),
        ("fn { . }(1, 2)", "! XPTY0004", "! XPST0003"),
        ("sort((3, 1, 2), (), fn { -. })", "= 3 ; 2 ; 1", "! XPST0003"),
        ("fn { .[2] }((7, 8, 9))", "= 8", "! XPST0003"),
        ("fn { $x }(1)", "! XPST0008", "! XPST0003"),
        // the engine at cl 92d3b7e6 says XPTY0004 (a step from a non-node
        // under 4.0; cl plan-0356 group X), where plan-0341's s1 said XPTY0019
        ("fn { a }(1)", "! XPTY0004", "! XPST0003"),
        ("fn { string-length() }('abc')", "= 3", "! XPST0003"),
        ("fn { name() }(())", "= ", "! XPST0003"),
        ("fn { string() }(('A', 'B'))", "! XPTY0004", "! XPST0003"),
        ("fn { count(@id) }(parse-xml(\"<a><b id='1'/><b id='2'/></a>\")//b)", "= 2", "! XPST0003"),
    ]);
}

/// G2: keyword arguments, matched to F&O 4.0's declared parameter names
/// (xdm-generated's FUNCTION_PARAMETERS_40, the engine's own table) by the
/// engine's rules; XPST0017 for a name no parameter has, one matched twice
/// or a required parameter left unmatched. One residue: keyword
/// placeholders out of their parameters' order are not yet bound in the
/// order written (fn:round#3, the other, has its body since cl plan-0353
/// G1).
#[test]
fn g2_keyword_arguments() {
    cells(&[
        ("substring('abcde', 2, length := 2)", "= bc", "! XPST0003"),
        ("substring('abcde', start := 2)", "= bcde", "! XPST0003"),
        ("substring('abcde', length := 2, start := 2)", "= bc", "! XPST0003"),
        ("substring(value := 'abcde', start := 4)", "= de", "! XPST0003"),
        ("string-join(('a', 'b'), sep := '-')", "! XPST0017", "! XPST0003"),
        ("substring('abc', start := 1, start := 2)", "! XPST0017", "! XPST0003"),
        ("substring(length := 1)", "! XPST0017", "! XPST0003"),
        ("index-of((1, 2, 1), search := 1)", "! XPST0017", "! XPST0003"),
        ("index-of((1, 2, 1), target := 1)", "= 1 ; 3", "! XPST0003"),
        ("string-join(?, separator := '-')(('a', 'b'))", "= a-b", "! XPST0003"),
        ("substring(?, start := ?)('abcde', 3)", "= cde", "! XPST0003"),
        ("round(2.567, precision := 2)", "= 2.57", "! XPST0003"),
        ("contains('abc', 'B', collation := 'http://www.w3.org/2005/xpath-functions/collation/html-ascii-case-insensitive')", "= true", "! XPST0003"),
        ("xs:integer(value := '12')", "= 12", "! XPST0003"),
        ("nosuch(a := 1)", "! XPST0017", "! XPST0003"),
        // the engine's 4.0 value since cl plan-0353 G1 gave fn:round#3 its body
        ("round(2.5, mode := 'half-to-even')", "= 2", "! XPST0003"),
        ("substring(length := ?, start := ?, value := 'abcde')(2, 3)", "U missing head: keyword placeholders out of their parameters' order", "! XPST0003"),
    ]);
}

/// G3: QName literals, xs:QName values — the prefix resolved as a node
/// test's (XPST0081 unbound) and kept, an unprefixed literal in no
/// namespace.
#[test]
fn g3_qname_literals() {
    cells(&[
        ("#a", "= a", "! XPST0003"),
        ("#p:a", "! XPST0081", "! XPST0003"),
        ("#fn:abs = xs:QName('fn:abs')", "= true", "! XPST0003"),
        ("local-name-from-QName(#xs:integer)", "= integer", "! XPST0003"),
        ("namespace-uri-from-QName(#xs:integer)", "= http://www.w3.org/2001/XMLSchema", "! XPST0003"),
        ("prefix-from-QName(#xs:integer)", "= xs", "! XPST0003"),
        ("#xs:integer instance of xs:QName", "= true", "! XPST0003"),
        ("namespace-uri-from-QName(#Q{urn:u}local)", "= urn:u", "! XPST0003"),
        ("namespace-uri-from-QName(#Q{}a)", "= ", "! XPST0003"),
        ("namespace-uri-from-QName(#a)", "= ", "! XPST0003"),
    ]);
}

/// G4: a map constructor's keyless entry — its value's maps merged in, in
/// order, a key met twice (keyed or not) XQDY0137; an atomic literal there
/// the engine's static XPTY0004.
#[test]
fn g4_keyless_map_entries() {
    cells(&[
        ("map:size(map { map { 'a': 1 }, map { 'b': 2 } })", "= 2", "! XPST0003"),
        ("map { map { 'a': 1 }, 'b': 2 }?b", "= 2", "! XPST0003"),
        ("map:size(map { () })", "= 0", "! XPST0003"),
        ("map:size(map { (map { 1: 1 }, map { 2: 2 }) })", "= 2", "! XPST0003"),
        ("map { map { 'a': 1 }, map { 'a': 2 } }?a", "! XQDY0137", "! XPST0003"),
        ("map { 'a': 1, map { 'a': 2 } }?a", "! XQDY0137", "! XPST0003"),
        ("map { 'x' }", "! XPTY0004", "! XPST0003"),
    ]);
}

/// G5: enumeration and record types. An enum matches an xs:string or a
/// type derived from it (xs:token, not xs:anyURI) with one of its values;
/// cast as one is xs:string's cast and then FORG0001 for any other value;
/// coercion casts an untypedAtomic to xs:string. A record matches a map
/// whose keys are exactly its fields, each value of its type; coercion
/// coerces each field's value and adds a field it lacks whose type admits
/// () as (). `record(*)' matches a labeled record only, which this port has
/// none of. The engine's grammar refuses `record(x?)' and `record(x, *)'.
#[test]
fn g5_enum_and_record_types() {
    cells(&[
        ("'c' instance of enum('a', 'b')", "= false", "! XPST0003"),
        ("1 instance of enum('a')", "= false", "! XPST0003"),
        ("xs:untypedAtomic('a') instance of enum('a')", "= false", "! XPST0003"),
        ("xs:token('a') instance of enum('a')", "= true", "! XPST0003"),
        ("xs:anyURI('a') instance of enum('a')", "= false", "! XPST0003"),
        ("('a', 'b') instance of enum('a', 'b')+", "= true", "! XPST0003"),
        ("'a' cast as enum('a', 'b')", "= a", "! XPST0003"),
        ("'c' cast as enum('a', 'b')", "! FORG0001", "! XPST0003"),
        ("'c' castable as enum('a', 'b')", "= false", "! XPST0003"),
        ("1 cast as enum('1')", "= 1", "! XPST0003"),
        ("() cast as enum('a')?", "= ", "! XPST0003"),
        ("() cast as enum('a')", "! XPTY0004", "! XPST0003"),
        ("'c' treat as enum('a')", "! XPDY0050", "! XPST0003"),
        ("function($e as enum('a')) { $e }(xs:untypedAtomic('a'))", "= a", "! XPST0003"),
        ("function($e as enum('a')) { $e }('b')", "! XPTY0004", "! XPST0003"),
        ("map {'x': 1, 'y': 2} instance of record(x)", "= false", "! XPST0003"),
        ("map {'x': 1, 'y': 2} instance of record(x, y)", "= true", "! XPST0003"),
        ("map {'x': 'a'} instance of record(x as xs:integer)", "= false", "! XPST0003"),
        ("map {'x': (1, 2)} instance of record(x as xs:integer+)", "= true", "! XPST0003"),
        ("map {} instance of record(x)", "= false", "! XPST0003"),
        ("map {} instance of record()", "= true", "! XPST0003"),
        ("map {'x': 1} instance of record(*)", "= false", "! XPST0003"),
        ("map {xs:untypedAtomic('x'): 1} instance of record(x)", "= true", "! XPST0003"),
        ("function($r as record(a)) { $r?a }(map {'a': 5})", "= 5", "! XPST0003"),
        ("function($r as record(a)) { $r?a }(map {'b': 5})", "! XPTY0004", "! XPST0003"),
        ("function($r as record(x as xs:double)) { $r?x instance of xs:double }(map {'x': 1})", "= true", "! XPST0003"),
        ("map {'x': 1, 'y': 2} instance of record(x, *)", "! XPST0003", "! XPST0003"),
        ("map {} instance of record(*)", "= false", "! XPST0003"),
        ("function($in as enum('a', 'b')) as xs:string { string($in) }(xs:anyURI('a'))", "= a", "! XPST0003"),
        ("map {'name': 'xyz'} instance of record(name as xs:string, value as item()?)", "= false", "! XPST0003"),
        ("function($x as record(a as xs:int, b as xs:int, c as xs:int?)) { count(map:keys($x)) }(map {'a': 0, 'b': 0})", "= 3", "! XPST0003"),
    ]);
}

/// G6: F&O 4.0's fn:characters, fn:foot and fn:is-NaN, each argument
/// converted by its declared 4.0 type (`is-NaN(())' that conversion's
/// XPTY0004); XPST0017 under 3.1, whose static context has none of them.
#[test]
fn g6_fo_40_bodies() {
    cells(&[
        ("characters('ab')", "= a ; b", "! XPST0017"),
        ("characters('')", "= ", "! XPST0017"),
        ("characters(())", "= ", "! XPST0017"),
        ("count(characters('héllo'))", "= 5", "! XPST0017"),
        ("foot((1, 2, 3))", "= 3", "! XPST0017"),
        ("foot(())", "= ", "! XPST0017"),
        ("is-NaN(1)", "= false", "! XPST0017"),
        ("is-NaN(xs:double('NaN'))", "= true", "! XPST0017"),
        ("is-NaN(xs:float('NaN'))", "= true", "! XPST0017"),
        ("is-NaN('NaN')", "= false", "! XPST0017"),
        ("is-NaN(())", "! XPTY0004", "! XPST0017"),
    ]);
}

/// G7: cl plan-0325 R3's five productions read by xpath-parse under 4.0 as
/// the engine reads them (tests/departures_0341.rs there) and evaluated: a
/// map constructor without `map', `=!>' (a `for' over the implicit
/// variable), a literal, radix, variable, `.' or QName-literal lookup key,
/// a choice item type, and `->' at the arrow's level (`1 -> . + 1' is
/// `(1 -> .) + 1'). XPST0003 under the default.
#[test]
fn g7_the_five_productions() {
    cells(&[
        ("{}", "= <map>", "! XPST0003"),
        ("map:size({1: 2, 3: 4})", "= 2", "! XPST0003"),
        ("{ 'a': { 'b': 2 } }?a?b", "= 2", "! XPST0003"),
        ("{ 1: 2 }(1)", "= 2", "! XPST0003"),
        ("string-join((1, 2, 3) =!> string(), ',')", "= 1,2,3", "! XPST0003"),
        ("('a', 'b') =!> upper-case()", "= A ; B", "! XPST0003"),
        ("() =!> string()", "= ", "! XPST0003"),
        ("(1, 2) =!> fn($x) { $x * 2 }()", "= 2 ; 4", "! XPST0003"),
        ("('abc', 'd') =!> substring(start := 2)", "= bc ; ", "! XPST0003"),
        ("1 =!> string() =!> string-length()", "= 1", "! XPST0003"),
        ("[10, 20, 30]?0x2", "= 20", "! XPST0003"),
        ("map {'a': 1}?'a'", "= 1", "! XPST0003"),
        ("let $k := 'a' return map {'a': 1}?$k", "= 1", "! XPST0003"),
        ("map {1.5: 'x'}?1.5", "= x", "! XPST0003"),
        ("map {#a: 1}?#a", "= 1", "! XPST0003"),
        ("1.5 instance of (xs:string | xs:integer)", "= false", "! XPST0003"),
        ("(1, 'x') instance of (xs:string | xs:integer)*", "= true", "! XPST0003"),
        ("1 instance of (xs:string | (xs:integer | xs:decimal))", "= true", "! XPST0003"),
        ("(1, 2, 3) -> count(.)", "= 3", "! XPST0003"),
        ("() -> count(.)", "= 0", "! XPST0003"),
        ("5 -> (. + 1) -> (. * 2)", "= 12", "! XPST0003"),
        ("1 -> . + 1", "= 2", "! XPST0003"),
        ("-1 -> abs(.)", "= 1", "! XPST0003"),
        // a cast to a choice type: refused here until cl plan-0366's group 3,
        // the engine's reading since (EVALUATE-XPATH at cl 0f253a78)
        ("'a' cast as (xs:string | xs:integer)", "= a", "! XPST0003"),
        ("'1' cast as (xs:integer | xs:string)", "= 1", "! XPST0003"),
        ("'a' castable as (xs:integer | xs:string)", "= true", "! XPST0003"),
        ("1 cast as (xs:integer | element(a))", "! XPST0080", "! XPST0003"),
    ]);
}

/// cl plan-0346 G1 (decision 564): F&O 4.0's fn:graphemes, UAX #29's
/// extended grapheme clusters by the engine's rules and Unicode 15.1.0
/// tables — CR LF, a combining mark, regional-indicator pairs, a ZWJ emoji
/// sequence, Hangul L V T and LV T, GB9c's Indic conjunct, Prepend,
/// SpacingMark, an emoji modifier (cl plan-0346/s2-groups.txt, the engine
/// at da90b0af).
#[test]
fn p346_g1_graphemes() {
    cells(&[
        ("graphemes('')", "= ", "! XPST0017"),
        ("count(graphemes(''))", "= 0", "! XPST0017"),
        ("graphemes(())", "= ", "! XPST0017"),
        ("string-join(graphemes('abc'), '|')", "= a|b|c", "! XPST0017"),
        ("count(graphemes(codepoints-to-string((13, 10))))", "= 1", "! XPST0017"),
        ("count(graphemes(codepoints-to-string((10, 13))))", "= 2", "! XPST0017"),
        ("count(graphemes(codepoints-to-string((101, 769))))", "= 1", "! XPST0017"),
        ("count(graphemes(codepoints-to-string((127462, 127482, 127462))))", "= 2", "! XPST0017"),
        ("count(graphemes(codepoints-to-string((127462, 127482, 127464, 127475))))", "= 2", "! XPST0017"),
        ("count(graphemes(codepoints-to-string((128104, 8205, 128105, 8205, 128103))))", "= 1", "! XPST0017"),
        ("count(graphemes(codepoints-to-string((4352, 4449, 4520))))", "= 1", "! XPST0017"),
        ("count(graphemes(codepoints-to-string((44032, 4520))))", "= 1", "! XPST0017"),
        ("count(graphemes(codepoints-to-string((2325, 2381, 2359))))", "= 1", "! XPST0017"),
        ("count(graphemes(codepoints-to-string((2325, 2381, 8205, 2359))))", "= 1", "! XPST0017"),
        ("count(graphemes(codepoints-to-string((1536, 1576))))", "= 1", "! XPST0017"),
        ("count(graphemes(codepoints-to-string((2325, 2366))))", "= 1", "! XPST0017"),
        ("count(graphemes(codepoints-to-string((97, 8205))))", "= 1", "! XPST0017"),
        ("count(graphemes(codepoints-to-string((9757, 127995))))", "= 1", "! XPST0017"),
        ("string-join(graphemes('a' || codepoints-to-string(769) || 'b') ! string-length(.), ',')", "= 2,1", "! XPST0017"),
        ("graphemes(value := 'xy')", "= x ; y", "! XPST0003"),
        ("graphemes#1('pq')", "= p ; q", "! XPST0017"),
        ("graphemes(1)", "! XPTY0004", "! XPST0017"),
        ("graphemes('a', 'b')", "! XPST0017", "! XPST0017"),
    ]);
}

/// cl plan-0346 G3 (decision 564): under 4.0 the permitted characters are
/// XML 1.1's whatever the XML binding (XDM 4.0, `XML and XSD Versions'; the
/// engine's PERMITTED-UNDER-40-P and PERMITTED-40-CHARACTER-P) — at
/// fn:codepoints-to-string and at fn:parse-json's escapes. The default
/// lines are the port's at c7c243f (the engine's 3.1 differs on the first
/// by its host's 1.1 binding, which this port's default has not).
#[test]
fn p346_g3_the_4_0_repertoire() {
    cells(&[
        ("string-join(string-to-codepoints(codepoints-to-string((1, 8, 11, 12, 14, 31))), ',')", "= 1,8,11,12,14,31", "! FOCH0001"),
        ("codepoints-to-string(0)", "! FOCH0001", "! FOCH0001"),
        ("codepoints-to-string(65534)", "! FOCH0001", "! FOCH0001"),
        ("codepoints-to-string(55296)", "! FOCH0001", "! FOCH0001"),
        ("string-length(codepoints-to-string((127, 133, 159)))", "= 3", "= 3"),
        ("string-join(string-to-codepoints(parse-json('\"\\u0001\"')), ',')", "= 1", "= 65533"),
        ("string-join(string-to-codepoints(parse-json('\"\\u0000\"')), ',')", "= 65533", "= 65533"),
        ("count(graphemes(codepoints-to-string((1, 769))))", "= 2", "! XPST0017"),
    ]);
}

/// cl plan-0346 G4 (decision 564): F&O 4.0's fn:char — a permitted code
/// point, the five backslash escapes, an HTML5 reference name (the engine's
/// WHATWG table, case-sensitive, a name standing for two code points);
/// anything else FOCH0005, a value of neither type XPTY0004.
#[test]
fn p346_g4_char() {
    cells(&[
        ("char('amp')", "= &", "! XPST0017"),
        ("char('AMP')", "= &", "! XPST0017"),
        ("char(65)", "= A", "! XPST0017"),
        ("string-to-codepoints(char('\\n'))", "= 10", "! XPST0017"),
        ("string-join(string-to-codepoints(char('NotEqualTilde')), ',')", "= 8770,824", "! XPST0017"),
        ("string-join(string-to-codepoints(char(1)), ',')", "= 1", "! XPST0017"),
        ("char('nosuch')", "! FOCH0005", "! XPST0017"),
        ("char('')", "! FOCH0005", "! XPST0017"),
        ("char(0)", "! FOCH0005", "! XPST0017"),
        ("char(-1)", "! FOCH0005", "! XPST0017"),
        ("char(55296)", "! FOCH0005", "! XPST0017"),
        ("char(1114112)", "! FOCH0005", "! XPST0017"),
        ("char(1.5)", "! XPTY0004", "! XPST0017"),
        ("char(())", "! XPTY0004", "! XPST0017"),
        ("char(value := 'lt')", "= <", "! XPST0003"),
    ]);
}


/// cl plan-0346 G5 (decision 564): F&O 4.0's subsequence family —
/// fn:items-at, fn:slice and array:slice (the engine's XPATH-SLICE),
/// fn:replicate, fn:starts-with-, ends-with- and contains-subsequence
/// (fn:deep-equal or $compare); each cell the engine's at da90b0af.
#[test]
fn p346_g5_the_subsequence_family() {
    cells(&[
        ("items-at(11 to 20, (7, 3))", "= 17 ; 13", "! XPST0017"),
        ("items-at(1 to 3, (0, 4, 2, 2))", "= 2 ; 2", "! XPST0017"),
        ("items-at((), 1)", "= ", "! XPST0017"),
        ("items-at(1 to 3, ())", "= ", "! XPST0017"),
        ("slice(1 to 10, 3, 5)", "= 3 ; 4 ; 5", "! XPST0017"),
        ("slice(1 to 10, -3)", "= 8 ; 9 ; 10", "! XPST0017"),
        ("slice(1 to 10, 1, 10, 3)", "= 1 ; 4 ; 7 ; 10", "! XPST0017"),
        ("slice(1 to 10, 10, 1, -3)", "= 10 ; 7 ; 4 ; 1", "! XPST0017"),
        ("slice(1 to 10, -1, -3)", "= 10 ; 9 ; 8", "! XPST0017"),
        ("slice(1 to 10, step := 2)", "= 1 ; 3 ; 5 ; 7 ; 9", "! XPST0003"),
        ("slice(1 to 10, 0, 0, 0)", "= 1 ; 2 ; 3 ; 4 ; 5 ; 6 ; 7 ; 8 ; 9 ; 10", "! XPST0017"),
        ("slice(1 to 10, (), 3)", "= 1 ; 2 ; 3", "! XPST0017"),
        ("slice((), 1, 2)", "= ", "! XPST0017"),
        ("slice(1 to 5, 4, 2)", "= 4 ; 3 ; 2", "! XPST0017"),
        ("slice(1 to 5, -2, -4, -1)", "= 4 ; 3 ; 2", "! XPST0017"),
        ("array:size(array:slice([1, 2, 3, 4], 2, 3))", "= 2", "! XPST0017"),
        ("string-join(array:slice([1, 2, 3, 4], 2, 3)?*, ',')", "= 2,3", "! XPST0017"),
        ("string-join(array:slice(['a', 'b', 'c'], step := -1)?*, ',')", "= c,b,a", "! XPST0003"),
        ("replicate((1, 2), 3)", "= 1 ; 2 ; 1 ; 2 ; 1 ; 2", "! XPST0017"),
        ("replicate('a', 0)", "= ", "! XPST0017"),
        ("replicate('a', -1)", "! XPTY0004", "! XPST0017"),
        ("replicate((), 5)", "= ", "! XPST0017"),
        ("starts-with-subsequence(1 to 5, (1, 2))", "= true", "! XPST0017"),
        ("starts-with-subsequence(1 to 5, ())", "= true", "! XPST0017"),
        ("starts-with-subsequence((), 1)", "= false", "! XPST0017"),
        ("starts-with-subsequence((1, 2), (1.0, 2.0))", "= true", "! XPST0017"),
        ("ends-with-subsequence(1 to 5, (4, 5))", "= true", "! XPST0017"),
        ("ends-with-subsequence(1 to 5, (5, 4))", "= false", "! XPST0017"),
        ("contains-subsequence(1 to 5, (2, 3))", "= true", "! XPST0017"),
        ("contains-subsequence(1 to 5, (3, 2))", "= false", "! XPST0017"),
        ("contains-subsequence((), ())", "= true", "! XPST0017"),
        ("contains-subsequence(('a', 'B'), ('A', 'b'), fn($a, $b) { lower-case($a) eq lower-case($b) })", "= true", "! XPST0003"),
        ("contains-subsequence(([1], [2]), [2])", "= true", "! XPST0017"),
        ("ends-with-subsequence((1, 2, 3), (2, 3), compare := fn($a, $b) { $a eq $b })", "= true", "! XPST0003"),
        ("starts-with-subsequence(1 to 5, (1, 2), ())", "= true", "! XPST0017"),
    ]);
}


/// cl plan-0346 G6 (decision 564): F&O 4.0's equality family — fn:all-equal,
/// fn:all-different and fn:duplicate-values over fn:distinct-values'
/// equality under 4.0 (a decimal against a double exactly) and its
/// collation (() the default), fn:atomic-equal the map's same-key
/// (xs:hexBinary and xs:base64Binary one key space); each cell the
/// engine's at da90b0af.
#[test]
fn p346_g6_the_equality_family() {
    cells(&[
        ("all-equal((1, 1.0, 1e0))", "= true", "! XPST0017"),
        ("all-equal(())", "= true", "! XPST0017"),
        ("all-equal((1, 2))", "= false", "! XPST0017"),
        ("all-equal(('a', 'A'))", "= false", "! XPST0017"),
        ("all-equal(('a', 'A'), 'http://www.w3.org/2005/xpath-functions/collation/html-ascii-case-insensitive')", "= true", "! XPST0017"),
        ("all-equal((xs:double('NaN'), xs:float('NaN')))", "= true", "! XPST0017"),
        ("all-different((1, 2, 3))", "= true", "! XPST0017"),
        ("all-different((1, 1))", "= false", "! XPST0017"),
        ("all-different(())", "= true", "! XPST0017"),
        ("all-different((xs:double('NaN'), xs:double('NaN')))", "= false", "! XPST0017"),
        ("all-different(('a', 'A'), 'http://www.w3.org/2005/xpath-functions/collation/html-ascii-case-insensitive')", "= false", "! XPST0017"),
        ("duplicate-values((1, 2, 1, 3, 1, 2))", "= 1 ; 2", "! XPST0017"),
        ("duplicate-values((1, 1.0, 'a', 'a'))", "= 1 ; a", "! XPST0017"),
        ("duplicate-values(())", "= ", "! XPST0017"),
        ("duplicate-values((xs:double('NaN'), xs:float('NaN')))", "= NaN", "! XPST0017"),
        ("duplicate-values(('a', 'A', 'b'), 'http://www.w3.org/2005/xpath-functions/collation/html-ascii-case-insensitive')", "= A", "! XPST0017"),
        ("duplicate-values(('x', 'y'), 'http://example.com/nosuch')", "! FOCH0002", "! XPST0017"),
        ("atomic-equal(1, 1.0)", "= true", "! XPST0017"),
        ("atomic-equal(1, '1')", "= false", "! XPST0017"),
        ("atomic-equal(xs:double('NaN'), xs:float('NaN'))", "= true", "! XPST0017"),
        ("atomic-equal('a', xs:untypedAtomic('a'))", "= true", "! XPST0017"),
        ("atomic-equal(xs:date('2001-01-01'), xs:date('2001-01-01Z'))", "= false", "! XPST0017"),
        ("atomic-equal((), 1)", "! XPTY0004", "! XPST0017"),
        ("atomic-equal(0.1, 0.1e0)", "= false", "! XPST0017"),
        ("all-different((xs:decimal('1.2'), xs:double('1.2')))", "= true", "! XPST0017"),
        ("all-equal((xs:decimal('1.2'), xs:double('1.2')))", "= false", "! XPST0017"),
        ("duplicate-values((1.1, 2.1, 1.1e0, 2.1e0))", "= ", "! XPST0017"),
        ("duplicate-values((1, 1e0, 1.0))", "= 1", "! XPST0017"),
        ("all-different(('A', 'B'), ())", "= true", "! XPST0017"),
        ("duplicate-values(('a', 'a'), ())", "= a", "! XPST0017"),
        ("atomic-equal(xs:hexBinary('ff'), xs:base64Binary(xs:hexBinary('ff')))", "= true", "! XPST0017"),
        ("atomic-equal(xs:hexBinary(''), xs:base64Binary(''))", "= true", "! XPST0017"),
        ("atomic-equal(xs:hexBinary('01'), xs:base64Binary(xs:hexBinary('02')))", "= false", "! XPST0017"),
    ]);
}

/// cl plan-0346 G7 (decision 564): F&O 4.0's string family —
/// fn:substring-before-last and fn:substring-after-last under a collation (()
/// the default), fn:trim-space and its one option, side (an undescribed
/// option XPTY0004); each cell the engine's at da90b0af.
#[test]
fn p346_g7_the_string_family() {
    cells(&[
        ("substring-before-last('a/b/c', '/')", "= a/b", "! XPST0017"),
        ("substring-after-last('a/b/c', '/')", "= c", "! XPST0017"),
        ("substring-before-last('abc', '')", "= abc", "! XPST0017"),
        ("substring-after-last('abc', '')", "= ", "! XPST0017"),
        ("substring-before-last('abc', 'x')", "= ", "! XPST0017"),
        ("substring-after-last('abc', 'x')", "= ", "! XPST0017"),
        ("substring-before-last((), 'a')", "= ", "! XPST0017"),
        ("substring-after-last('aXbxc', 'x', 'http://www.w3.org/2005/xpath-functions/collation/html-ascii-case-insensitive')", "= c", "! XPST0017"),
        ("substring-before-last('aXbxc', 'x', 'http://www.w3.org/2005/xpath-functions/collation/html-ascii-case-insensitive')", "= aXb", "! XPST0017"),
        ("concat('[', trim-space('  a b  '), ']')", "= [a b]", "! XPST0017"),
        ("concat('[', trim-space(()), ']')", "= []", "! XPST0017"),
        ("concat('[', trim-space(' a ', { 'side': 'start' }), ']')", "= [a ]", "! XPST0003"),
        ("concat('[', trim-space(' a ', { 'side': 'end' }), ']')", "= [ a]", "! XPST0003"),
        ("trim-space(' a ', { 'side': 'middle' })", "! XPTY0004", "! XPST0003"),
        ("concat('[', trim-space(codepoints-to-string((160, 97, 160))), ']')", "= [ a ]", "! XPST0017"),
        ("concat('[', trim-space(codepoints-to-string((9, 10, 13, 97, 32))), ']')", "= [a]", "! XPST0017"),
        ("' x ' ! concat('[', trim-space(), ']')", "= [x]", "! XPST0017"),
        ("trim-space(' a ', { 'other': 1 })", "! XPTY0004", "! XPST0003"),
        ("trim-space(' a ', { 'side': 'start', 'x': 1 })", "! XPTY0004", "! XPST0003"),
        ("concat('[', trim-space(' a ', { QName('urn:x', 'y'): 1 }), ']')", "= [a]", "! XPST0003"),
        ("concat('[', trim-space(' a ', ()), ']')", "= [a]", "! XPST0017"),
        ("concat('[', trim-space(' a ', { 'side': () }), ']')", "= [a]", "! XPST0003"),
        ("trim-space(' a ', { 'side': 1 })", "! XPTY0004", "! XPST0003"),
        ("concat('[', trim-space(12), ']')", "= [12]", "! XPST0017"),
        ("substring-before-last('a/b/c', '/', ())", "= a/b", "! XPST0017"),
        ("substring-after-last('abcabc', 'bc')", "= ", "! XPST0017"),
        ("substring-before-last('abcabc', 'bc')", "= abca", "! XPST0017"),
        ("substring-after-last((), ())", "= ", "! XPST0017"),
        ("substring-before-last('a-b', '-', 'http://example.com/nosuch')", "! FOCH0002", "! XPST0017"),
    ]);
}

/// cl plan-0353 G1: F&O 4.0's fn:round#3 — the nine rounding modes
/// (spec:fn-40#func-round “fn:round”), the engine's FN:|round| and
/// %ROUND-SCALED: each cell the engine's answer under 4.0 and 3.1
/// (cl plan-0353/s2-cells-g1.txt).
#[test]
fn p353_g1_round_mode() {
    cells(&[
        ("round(2.5, 0, 'floor')", "= 2", "! XPST0017"),
        ("round(-2.5, 0, 'floor')", "= -3", "! XPST0017"),
        ("round(-2.4, 0, 'ceiling')", "= -2", "! XPST0017"),
        ("round(-2.5, 0, 'toward-zero')", "= -2", "! XPST0017"),
        ("round(2.6, 0, 'away-from-zero')", "= 3", "! XPST0017"),
        ("round(-2.5, 0, 'half-to-floor')", "= -3", "! XPST0017"),
        ("round(2.5, 0, 'half-to-ceiling')", "= 3", "! XPST0017"),
        ("round(-2.5, 0, 'half-toward-zero')", "= -2", "! XPST0017"),
        ("round(-2.5, 0, 'half-away-from-zero')", "= -3", "! XPST0017"),
        ("round(2.5, 0, 'half-to-even')", "= 2", "! XPST0017"),
        ("round(-1.125, 2, 'floor')", "= -1.13", "! XPST0017"),
        ("round(-35, -1, 'half-to-even')", "= -40", "! XPST0017"),
        ("string(round(2.675e0, 2, 'half-to-even'))", "= 2.67", "! XPST0017"),
        ("string(round(35.425e0, 2, 'half-away-from-zero'))", "= 35.42", "! XPST0017"),
        ("string(round(-0.4e0, 0, 'ceiling'))", "= -0", "! XPST0017"),
        ("round(2.5, 0, ())", "= 3", "! XPST0017"),
        ("round(2.5, (), 'floor')", "= 2", "! XPST0017"),
        ("round((), 0, 'floor')", "= ", "! XPST0017"),
        ("round(2.5, 0, 'quarter-back')", "! XPTY0004", "! XPST0017"),
        ("round(2.5, 0, 1)", "! XPTY0004", "! XPST0017"),
        ("round(2.5, mode := 'half-to-even')", "= 2", "! XPST0003"),
        ("round#3(2.5, 0, 'floor')", "= 2", "! XPST0017"),
        ("round(1.5, 0, 'half-to-even') instance of xs:decimal", "= true", "! XPST0017"),
    ]);
}
