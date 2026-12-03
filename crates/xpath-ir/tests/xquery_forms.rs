//! plan-0032 S3: XQuery's forms pinned, each from its text with no
//! environment (xquery::evaluate_text), so they hold without the export.

use weft_xpath_ir::xquery::evaluate_text as q;

fn ok(text: &str, want: &str) {
    assert_eq!(q(text).as_deref(), Ok(want), "{text}");
}

fn err(text: &str, code: &str) {
    assert_eq!(q(text), Err(code.to_string()), "{text}");
}

#[test]
fn flwor_clauses() {
    ok("for $x at $i in ('a', 'b') return $i || $x", "1a 2b");
    ok("for $x allowing empty at $i in () return $i", "0");
    ok("for $x in 1 to 3, $y in 1 to $x where $y = 2 return $x * 10 + $y", "22 32");
    ok("for $x in (3, 1, 2) order by $x descending return $x", "3 2 1");
    ok("for $x in (<a>b</a>, <a/>, <a>a</a>) order by $x/text() empty greatest return string($x)", "a b ");
    ok("for $x in 1 to 6 let $k := $x mod 2 group by $k order by $k return $k || ':' || string-join($x ! string(), ',')", "0:2,4,6 1:1,3,5");
    ok("for $x in ('c', 'a', 'b') order by $x count $c return $c || $x", "1a 2b 3c");
    ok("for tumbling window $w in 1 to 7 start at $s when $s mod 3 = 1 return sum($w)", "6 15 7");
    ok("for sliding window $w in 1 to 4 start at $s when true() end at $e when $e - $s = 1 return string-join($w ! string(), '')", "12 23 34 4");
    ok("for tumbling window $w in 1 to 5 start at $s when true() only end at $e when $e - $s = 1 return sum($w)", "3 7");
    err("for $x as xs:string in (1, 2) return $x", "XPTY0004");
}

#[test]
fn constructors() {
    ok("<a b='1'>x{1, 2}y<c/></a>", "<a b=\"1\">x1 2y<c/></a>");
    ok("<a>{1}{2}</a>", "<a>12</a>");
    ok("element e { attribute x { 1 to 3 }, 'v' }", "<e x=\"1 2 3\">v</e>");
    ok("<a/> is <a/>", "false");
    ok("(<a><b/></a>/b)/..", "<a><b/></a>");
    ok("count(<a/>/..)", "0");
    ok("document { <r/> } instance of document-node(element(r))", "true");
    ok("text { 'x', 'y' }", "x y");
    ok("comment { 'c' }", "<!--c-->");
    ok("processing-instruction p { '  d' }", "<?p d?>");
    ok("<p:e xmlns:p='urn:p'/> ! namespace-uri()", "urn:p");
    ok("element { QName('urn:x', 'x:e') } { } ! namespace-uri()", "urn:x");
    ok("<e>{ namespace p { 'urn:p' } }</e> ! in-scope-prefixes(.) = 'p'", "true");
    err("<e>{ <x/>, attribute a { 1 } }</e>", "XQTY0024");
    err("<e a='1' a='2'/>", "XQST0040");
    err("comment { '--' }", "XQDY0072");
    err("<p:e/>", "XPST0081");
}

#[test]
fn prolog_and_functions() {
    ok("declare function local:f($n as xs:integer) as xs:integer { if ($n le 1) then 1 else $n * local:f($n - 1) }; local:f(5)", "120");
    ok("declare variable $x := 2; declare variable $y := $x * 3; $y", "6");
    ok("declare variable $e external := 7; $e", "7");
    ok("declare context item := 3; . + 1", "4");
    ok("declare function local:g($a, $b) { $a - $b }; let $f := local:g#2 return $f(5, 2)", "3");
    ok("declare function local:g($a, $b) { $a - $b }; local:g(?, 1)(5)", "4");
    ok("declare namespace p = 'urn:p'; declare function p:f() { 1 }; p:f()", "1");
    ok("declare default order empty greatest; for $x in (1, ()) order by $x return 'k'", "k");
    err("declare function local:f() { 1 }; declare function local:f() { 2 }; 1", "XQST0034");
    err("declare variable $x := 1; declare variable $x := 2; 1", "XQST0049");
    err("declare variable $e external; $e", "XPDY0002");
    err("declare function local:f($a as xs:integer) { $a }; local:f('x')", "XPTY0004");
}

#[test]
fn control() {
    ok("typeswitch (1) case $s as xs:string return 's' case $i as xs:integer return $i + 1 default return 'd'", "2");
    ok("typeswitch ('x') case xs:integer | xs:string return 'u' default return 'd'", "u");
    ok("switch (2) case 1 return 'a' case 2 case 3 return 'b' default return 'c'", "b");
    ok("switch (()) case () return 'e' default return 'd'", "e");
    ok("try { 1 div 0 } catch err:FOAR0001 { local-name-from-QName($err:code) }", "FOAR0001");
    ok("try { error(QName('urn:e', 'e:x'), 'm') } catch * { $err:description }", "m");
    ok("try { 1 } catch * { 2 }", "1");
    err("try { 1 div 0 } catch err:XPTY0004 { 2 }", "FOAR0001");
    ok("(# xs:x #) { 5 }", "5");
}

// ---------------------------------------------------------------------
// fn:load-xquery-module (plan-0034 S1), with library modules a case declares

const V: &str = "http://example.com/v";
const VALID: &str = r#"module namespace v = "http://example.com/v";
declare variable $v:one := "one";
declare %private variable $v:hidden := "hidden";
declare variable $v:ext as xs:integer external := 7;
declare function v:f() { "f" || $v:one };
declare function v:f($x) { "f" || $x || $v:ext };
declare %private function v:p() { 1 };
declare function v:g() { v:p() + $v:ext };"#;

fn m(text: &str, modules: &[(&str, &str, &str)], want: Result<&str, &str>) {
    let got = weft_xpath_ir::xquery::evaluate_text_with(text, modules);
    assert_eq!(got.as_deref().map_err(String::as_str), want, "{text}");
}

#[test]
fn load_xquery_module_result() {
    let mods = [(V, "v.xqm", VALID)];
    let lm = |q: &str| format!("let $m := load-xquery-module('{V}') return {q}");
    m(&lm("$m?variables?(QName($m?variables => map:keys() => head() => namespace-uri-from-QName(), 'one'))"), &mods, Ok("one"));
    m(&lm("map:size($m?variables)"), &mods, Ok("2"));
    m(&lm("map:size($m?functions)"), &mods, Ok("2"));
    m(&lm(&format!("$m?functions?(QName('{V}', 'f'))?0()")), &mods, Ok("fone"));
    m(&lm(&format!("$m?functions?(QName('{V}', 'f'))?1('x')")), &mods, Ok("fx7"));
    // a private function, called from a public one, in the module's context
    m(&lm(&format!("$m?functions?(QName('{V}', 'g'))?0()")), &mods, Ok("8"));
    m(&lm(&format!("function-name($m?functions?(QName('{V}', 'g'))?0) = QName('{V}', 'g')")), &mods, Ok("true"));
    // an external supplied, matched without conversion
    m(&format!("load-xquery-module('{V}', map {{ 'variables': map {{ QName('{V}', 'ext'): 1 }} }})?functions?(QName('{V}', 'g'))?0()"), &mods, Ok("2"));
    m(&format!("load-xquery-module('{V}', map {{ 'variables': map {{ QName('{V}', 'ext'): '1' }} }})"), &mods, Err("FOQM0005"));
}

#[test]
fn load_xquery_module_errors() {
    let mods = [(V, "v.xqm", VALID)];
    m("load-xquery-module('')", &mods, Err("FOQM0001"));
    m("load-xquery-module('http://example.com/none')", &mods, Err("FOQM0002"));
    m(&format!("load-xquery-module('{V}', map {{ 'xquery-version': 4.0 }})"), &mods, Err("FOQM0006"));
    m(&format!("load-xquery-module('{V}', map {{ 'xquery-version': '3.1' }})"), &mods, Err("XPTY0004"));
    m(&format!("load-xquery-module('{V}', map {{ 'variables': map {{ 'x': 1 }} }})"), &mods, Err("XPTY0004"));
    m(&format!("map:size(load-xquery-module('{V}', map {{ 'unknown-option': 1 }}))"), &mods, Ok("2"));
    m(&format!("load-xquery-module('{V}')"), &[(V, "v.xqm", "module namespace v = 'http://example.com/v'; v:junk/")], Err("FOQM0003"));
    m(&format!("load-xquery-module('{V}')"), &[(V, "v.xqm", "module namespace v = 'http://example.com/v'; declare variable $v:x := 1 div 0;")], Err("FOAR0001"));
    m(&format!("load-xquery-module('{V}')"), &[(V, "v.xqm", "module namespace v = 'http://example.com/v'; declare variable $v:x := .;")], Err("XPDY0002"));
}

#[test]
fn load_xquery_module_settings() {
    // the module's own prolog: its decimal format, by a name its code
    // writes as a string; its default order for empty keys
    let df = "module namespace local = 'http://example.com/d'; declare decimal-format local:de decimal-separator = ',' grouping-separator = '.'; declare function local:f($i) { format-number($i, '#.###,##', 'local:de') };";
    m("load-xquery-module('http://example.com/d')?functions?(QName('http://example.com/d', 'f'))?1(1234567.765)", &[("http://example.com/d", "d.xqm", df)], Ok("1.234.567,76"));
    let eg = "module namespace e = 'http://example.com/e'; declare default order empty greatest; declare function e:f() { for $i in 1 to 2 let $x := subsequence(1, $i, 1) order by $x return count($x) };";
    m("load-xquery-module('http://example.com/e')?functions?(QName('http://example.com/e', 'f'))?0()", &[("http://example.com/e", "e.xqm", eg)], Ok("1 0"));
}

// ---------------------------------------------------------------------
// the html and xhtml methods' version rules (plan-0034 S2)

fn ser(text: &str, want: &str) {
    assert_eq!(weft_xpath_ir::xquery::serialize_text(text).as_deref(), Ok(want), "{text}");
}

#[test]
fn html_versions() {
    let p = "declare namespace output = 'http://www.w3.org/2010/xslt-xquery-serialization'; declare option output:indent 'no';";
    // html: `version' is the HTML version when html-version is absent; 4.0
    // keeps the EMPTY content model (frame, isindex), 5.0 the void list and
    // the DOCTYPE
    ser(&format!("{p} declare option output:method 'html'; declare option output:version '4.0'; <html><frame/><wbr/></html>"), "<html><frame><wbr></wbr></html>");
    ser(&format!("{p} declare option output:method 'html'; declare option output:version '5.0'; <html><frame/><wbr/></html>"), "<!DOCTYPE html><html><frame></frame><wbr></html>");
    ser(&format!("{p} declare option output:method 'html'; declare option output:version '5.0'; declare option output:doctype-system 'about:legacy-compat'; <html/>"), "<!DOCTYPE html SYSTEM \"about:legacy-compat\"><html></html>");
    // xhtml at html-version 5.0: a no-namespace HTML5 element is an HTML
    // element (Serialization 3.1 §6)
    ser(&format!("{p} declare option output:method 'xhtml'; declare option output:omit-xml-declaration 'yes'; declare option output:html-version '5.0'; <html><br/><x/></html>"), "<!DOCTYPE html><html><br /><x></x></html>");
    ser(&format!("{p} declare option output:method 'xhtml'; declare option output:omit-xml-declaration 'yes'; <html><br/></html>"), "<html><br></br></html>");
    // a method written as an EQName in no namespace
    ser(&format!("{p} declare option output:method 'Q{{}}xml'; declare option output:omit-xml-declaration 'yes'; <a/>"), "<a/>");
}

// ---------------------------------------------------------------------
// static codes XQuery names its own way; $err:value; EQName constructor
// names (plan-0034 S2)

#[test]
fn xquery_codes_and_names() {
    // XQuery 3.1 §3.18.3: a cast target that is no atomic type is XQST0052
    // (XPath's XPST0051); xs:anySimpleType XPST0080
    err("'s' cast as xs:untyped", "XQST0052");
    err("3 cast as xs:doesNotExist", "XQST0052");
    err("'s' castable as xs:anySimpleType", "XPST0080");
    // XPath 3.1 §3.1.5.2: untypedAtomic to a namespace-sensitive type
    err("declare function local:f($q as xs:QName) { $q }; local:f(xs:untypedAtomic('xs:integer'))", "XPTY0117");
    // fn:error's value is the catch clause's $err:value
    ok("try { error(QName('http://www.w3.org/2005/xqt-errors', 'FOER0000'), 'd', (1, 2)) } catch * { $err:value[2] }", "2");
    ok("try { 1 div 0 } catch * { count($err:value) }", "0");
    // an EQName name, written or computed: its URI's whitespace collapsed,
    // a `{' in it XQDY0074
    ok("namespace-uri(attribute Q{z&#x20;z}x {})", "z z");
    ok("namespace-uri(attribute { ' Q{ _   _ }x ' } {}) || '|'", "_ _|");
    err("element { 'Q{{}x' } {}", "XQDY0074");
}

#[test]
fn kind_tests_and_scoped_namespaces() {
    // element(N, T): an unknown T is XPST0008, whichever key the writer
    // gave it; a PI target that is no NCName XPTY0004
    err("<e><b/></e>/element(foo, doesNotExist)", "XPST0008");
    err("<a><?b x?></a>/processing-instruction('1b')", "XPTY0004");
    ok("count(<a><?b x?></a>/processing-instruction(' b '))", "1");
    // a direct constructor's namespace declarations are in scope for a
    // lexical QName read at run time in its content
    ok("<e xmlns:p='http://example.com/'>{ namespace-uri-from-QName(xs:QName('p:x')) }</e>/string()", "http://example.com/");
    err("namespace-uri-from-QName(xs:QName('p:x'))", "FONS0004");
    // an untypedAtomic compared with a QName is cast in the prolog's
    // namespaces
    ok("declare namespace z = 'http://example.com/z'; xs:untypedAtomic('z:l') = QName('http://example.com/z', 'l')", "true");
}

#[test]
fn lookups_names_and_bounds() {
    // function-lookup finds the module's declared functions, %private too,
    // and is never folded into the plan
    ok("declare %private function local:sq($i) { $i * $i }; function-lookup(QName('http://www.w3.org/2005/xquery-local-functions', 'sq'), 1)(13)", "169");
    // an unprefixed attribute name in the xml namespace takes `xml'
    ok("prefix-from-QName(node-name(attribute { QName('http://www.w3.org/XML/1998/namespace', 'a') } {()}))", "xml");
    // a namespace node's name is its prefix, in no namespace
    ok("local-name-from-QName(node-name(namespace foo { 'http://example.com/' }))", "foo");
    // array:subarray's start outside 1 to size+1 is FOAY0001
    err("array:subarray([1, 2], 4)", "FOAY0001");
    // xmlns="" undeclares the default namespace a lexical QName takes
    ok("declare default element namespace 'http://example.com/'; <e xmlns=''>{ namespace-uri-from-QName(xs:QName('l')) }</e>/string() || '|'", "|");
}

#[test]
fn same_key_and_library_contexts() {
    // op:same-key: a Gregorian value with a timezone and one without are
    // two keys
    ok("map:size(map:merge((xs:gYear('2015Z'), xs:gYear('2015')) ! map:entry(., 1)))", "2");
    // a loaded module's own context item declaration is its own
    let cim = "module namespace c = 'http://example.com/c'; declare context item as element() external; declare variable $c:v := local-name(.);";
    m("load-xquery-module('http://example.com/c', map { 'context-item': <x/> })?variables?(QName('http://example.com/c', 'v'))", &[("http://example.com/c", "c.xqm", cim)], Ok("x"));
    m("load-xquery-module('http://example.com/c', map { 'context-item': 1 })", &[("http://example.com/c", "c.xqm", cim)], Err("FOQM0005"));
}

#[test]
fn adaptive_and_character_references() {
    let p = "declare namespace output = 'http://www.w3.org/2010/xslt-xquery-serialization';";
    ser(&format!("{p} declare option output:method 'adaptive'; (1e0, 1.5e3, xs:yearMonthDuration('P1Y'), fn:exists#1)"), "1.0e0\n1.5e3\nxs:duration(\"P1Y\")\nfn:exists#1");
    // CR, NEL and LSEP as character references, in text and attributes
    ser(&format!("{p} declare option output:omit-xml-declaration 'yes'; <a b='&#x85;'>&#xD;&#x2028;</a>"), "<a b=\"&#133;\">&#13;&#8232;</a>");
}

#[test]
fn serialization_parameter_rules() {
    let p = "declare namespace output = 'http://www.w3.org/2010/xslt-xquery-serialization';";
    assert_eq!(weft_xpath_ir::xquery::serialize_text(&format!("{p} declare option output:standalone 'yes'; (<a/>, <b/>)")).map_err(|e| e[..8].to_string()), Err("SEPM0004".into()));
    assert_eq!(weft_xpath_ir::xquery::serialize_text(&format!("{p} declare option output:standalone 'no'; declare option output:omit-xml-declaration 'yes'; <a/>")).map_err(|e| e[..8].to_string()), Err("SEPM0009".into()));
    ser(&format!("{p} declare option output:omit-xml-declaration 'yes'; declare option output:encoding 'us-ascii'; declare option output:cdata-section-elements 'b'; <b>x&#xa0;y</b>"), "<b><![CDATA[x]]>&#160;<![CDATA[y]]></b>");
    ser(&format!("{p} declare option output:method 'json'; declare option output:normalization-form 'NFC'; 'c&#807;'"), "\"\u{e7}\"");
    ser(&format!("{p} declare option output:method 'html'; declare option output:version '4.0'; <p a='&amp;{{{{x}}}} &lt;'><?pi d?></p>"), "<p a=\"&{x} <\"><?pi d></p>");
}

#[test]
fn prefix_undeclaration_is_xml_1_0s_error() {
    // XQuery 3.1 §3.9.1.2: xmlns:p="" is XQST0085 without XML Names 1.1
    // (pins run as XML 1.0)
    err("<a xmlns:foo='http://www.w3.org/'><b xmlns:foo=''/></a>", "XQST0085");
}
