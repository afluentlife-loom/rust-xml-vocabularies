//! The item axis, the prefixed URIQualifiedName and the productions XPath
//! 4.0's keywords open before `(' — `fn(', `enum(', `record(', `jnode(',
//! `xnode(' — in this parser (cl plan-0321, decision 514): under XPath 4.0
//! the engine's src/parser reads them, and under 3.1 nothing changed. Each
//! cell is one of cl plan-0230's census or of cl plan-0321's probes, with
//! the engine's own wire under each generation (PARSE-XPATH and the
//! exporter's IR->JSON at cl 7a9f949f, XPath's static context), one test a
//! repair. cl plan-0321/s1-cells.txt has the census: 46 of these cells
//! parted under 4.0 at 569d20c, 0 after.

use weft_xpath_parse::{statics, wire_in, Generation};

fn check(cells: &[(&str, &str, &str)]) {
    let st = statics(&[], "");
    for (text, v31, v40) in cells {
        for (gen, engine) in [(Generation::Xpath31, v31), (Generation::Xpath40, v40)] {
            let ours = wire_in(text, &st, gen).unwrap_or_else(|u| panic!("{text} ({gen:?}): untranslatable {u:?}"));
            let theirs = xpath_ir::json::parse(engine).unwrap();
            assert_eq!(ours.to_text(), theirs.to_text(), "{text} ({gen:?})");
        }
    }
}

/// I: under 4.0 `item' before `::' is an axis name (AXIS-NAME-40-P), the
/// step (:item TEST PREDICATE…); under 3.1 it is a CL-qualified name, as
/// before.
#[test]
fn item_is_an_axis_under_4_0() {
    check(&[
        (r#"item::a"#, r#"{"h":"child","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["item"]},{"h":"literal","a":["a"]}]}]}"#, r#"{"h":"item","a":[{"h":"literal","a":["a"]}]}"#),
        (r#"1 + item::a"#, r#"{"h":"+","a":[{"h":"integer","a":[1]},{"h":"child","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["item"]},{"h":"literal","a":["a"]}]}]}]}"#, r#"{"h":"+","a":[{"h":"integer","a":[1]},{"h":"item","a":[{"h":"literal","a":["a"]}]}]}"#),
        (r#"a/item::a"#, r#"{"h":"path","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"child","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["item"]},{"h":"literal","a":["a"]}]}]}]}"#, r#"{"h":"path","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"item","a":[{"h":"literal","a":["a"]}]}]}"#),
        (r#"//item::a"#, r#"{"h":"path","a":[{"h":"root","a":[{"h":"node","a":[]}]},{"h":"descendant-or-self","a":[{"h":"node","a":[]}]},{"h":"child","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["item"]},{"h":"literal","a":["a"]}]}]}]}"#, r#"{"h":"path","a":[{"h":"root","a":[{"h":"node","a":[]}]},{"h":"descendant-or-self","a":[{"h":"node","a":[]}]},{"h":"item","a":[{"h":"literal","a":["a"]}]}]}"#),
        (r#"f(item::a)"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"f","a":[{"h":"child","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["item"]},{"h":"literal","a":["a"]}]}]}]}"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"f","a":[{"h":"item","a":[{"h":"literal","a":["a"]}]}]}"#),
        (r#"@item::a"#, r#"{"h":"attribute","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["item"]},{"h":"literal","a":["a"]}]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"child::item::a"#, r#"{"h":"child","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["item"]},{"h":"literal","a":["a"]}]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"$x/item::a[1]"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"child","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["item"]},{"h":"literal","a":["a"]}]},{"h":"integer","a":[1]}]}]}"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"item","a":[{"h":"literal","a":["a"]},{"h":"integer","a":[1]}]}]}"#),
        (r#"$x/item::a[1][2]"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"child","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["item"]},{"h":"literal","a":["a"]}]},{"h":"integer","a":[1]},{"h":"integer","a":[2]}]}]}"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"item","a":[{"h":"literal","a":["a"]},{"h":"integer","a":[1]},{"h":"integer","a":[2]}]}]}"#),
        (r#"item::*"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"item","a":[{"h":"wildcard","a":[]}]}"#),
        (r#"item::node()"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"item","a":[{"h":"kind-test","a":[{"h":"node","a":[]}]}]}"#),
        (r#"item::text()"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"item","a":[{"h":"kind-test","a":[{"h":"text","a":[]}]}]}"#),
        (r#"item::p:a"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"item","a":[{"h":"qname","a":["p","a"],"unbound":true,"prefix":"p"}]}"#),
        (r#"item::Q{u}a"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"item","a":[{"h":"qname","a":["","a"],"uri":"u"}]}"#),
        (r#"item::*:a"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"item","a":[{"h":"wildcard-local","a":[{"h":"literal","a":["a"]}]}]}"#),
        (r#"item::p:*"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"item","a":[{"h":"namespace","a":[{"h":"name","a":["p"],"uri":""}]}]}"#),
        (r#"item::a/b"#, r#"{"h":"path","a":[{"h":"child","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["item"]},{"h":"literal","a":["a"]}]}]},{"h":"child","a":[{"h":"name","a":["b"],"uri":""}]}]}"#, r#"{"h":"path","a":[{"h":"item","a":[{"h":"literal","a":["a"]}]},{"h":"child","a":[{"h":"name","a":["b"],"uri":""}]}]}"#),
        (r#"a//item::b"#, r#"{"h":"path","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"descendant-or-self","a":[{"h":"node","a":[]}]},{"h":"child","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["item"]},{"h":"literal","a":["b"]}]}]}]}"#, r#"{"h":"path","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"descendant-or-self","a":[{"h":"node","a":[]}]},{"h":"item","a":[{"h":"literal","a":["b"]}]}]}"#),
        (r#"item::item::a"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"item::a::b"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"item","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["a"]},{"h":"literal","a":["b"]}]}]}"#),
        (r#"item :: a"#, r#"{"h":"child","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["item"]},{"h":"literal","a":["a"]}]}]}"#, r#"{"h":"item","a":[{"h":"literal","a":["a"]}]}"#),
        (r#"item::div"#, r#"{"h":"child","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["item"]},{"h":"literal","a":["div"]}]}]}"#, r#"{"h":"item","a":[{"h":"literal","a":["div"]}]}"#),
        (r#"ITEM::a"#, r#"{"h":"child","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["ITEM"]},{"h":"literal","a":["a"]}]}]}"#, r#"{"h":"child","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["ITEM"]},{"h":"literal","a":["a"]}]}]}"#),
        (r#"item::"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"$m?item::a"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"self::item"#, r#"{"h":"self","a":[{"h":"name","a":["item"],"uri":""}]}"#, r#"{"h":"self","a":[{"h":"name","a":["item"],"uri":""}]}"#),
        (r#"item"#, r#"{"h":"child","a":[{"h":"name","a":["item"],"uri":""}]}"#, r#"{"h":"child","a":[{"h":"name","a":["item"],"uri":""}]}"#),
    ]);
}

/// Q: under 4.0 a URIQualifiedName may have a prefix, `Q{U}P:L', dropped
/// where the engine drops it, and `Q{}P:L' is XPST0154
/// (URI-QUALIFIED-NAME-PREFIX); under 3.1 XPST0003.
#[test]
fn a_uri_qualified_name_has_a_prefix_under_4_0() {
    check(&[
        (r#"Q{u}a:a"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"child","a":[{"h":"qname","a":["","a"],"uri":"u"}]}"#),
        (r#"1 + Q{u}a:a"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"+","a":[{"h":"integer","a":[1]},{"h":"child","a":[{"h":"qname","a":["","a"],"uri":"u"}]}]}"#),
        (r#"child::Q{u}a:a"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"child","a":[{"h":"qname","a":["","a"],"uri":"u"}]}"#),
        (r#"$x instance of Q{u}a:a"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":[""]},{"h":"literal","a":["a"]}],"uri":"u"}]}]}"#),
        (r#"Q{u}p:a"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"child","a":[{"h":"qname","a":["","a"],"uri":"u"}]}"#),
        (r#"Q{}p:a"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0154"]}"#),
        (r#"Q{ u }p:a"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"child","a":[{"h":"qname","a":["","a"],"uri":"u"}]}"#),
        (r#"Q{u}p:a[1]"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"child","a":[{"h":"qname","a":["","a"],"uri":"u"},{"h":"integer","a":[1]}]}"#),
        (r#"@Q{u}p:a"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"attribute","a":[{"h":"qname","a":["","a"],"uri":"u"}]}"#),
        (r#"a/Q{u}p:b"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"path","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"child","a":[{"h":"qname","a":["","b"],"uri":"u"}]}]}"#),
        (r#"Q{u}p:f(1)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"call","ns":"","uri":"u","name":"f","a":[{"h":"integer","a":[1]}]}"#),
        (r#"Q{u}p:f#1"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"named-fn-ref","a":[{"h":"qfunc","a":[{"h":"uri","a":[{"h":"literal","a":["u"]}]},{"h":"literal","a":["f"]}]},{"h":"integer","a":[1]}],"name":"f","uri":"u"}"#),
        (r#"$Q{u}p:v"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"variable","a":["Q{u}v"]}"#),
        (r#"let $Q{u}p:v := 1 return $Q{u}p:v"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"let","a":[[{"h":"binding","a":["Q{u}v",{"h":"integer","a":[1]}]}],{"h":"variable","a":["Q{u}v"]}]}"#),
        (r#"$x instance of Q{u}p:t"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":[""]},{"h":"literal","a":["t"]}],"uri":"u"}]}]}"#),
        (r#"$x cast as Q{u}p:t"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"cast","a":[{"h":"variable","a":["x"]},{"h":"single-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":[""]},{"h":"literal","a":["t"]}],"uri":"u"}]}]}"#),
        (r#"$x castable as Q{u}p:t?"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"castable","a":[{"h":"variable","a":["x"]},{"h":"single-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":[""]},{"h":"literal","a":["t"]}],"uri":"u"},{"h":"optional","a":[]}]}]}"#),
        (r#"element(Q{u}p:a)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"child","a":[{"h":"kind-test","a":[{"h":"element","a":[]}],"name":{"h":"qname","a":["","a"],"uri":"u"}}]}"#),
        (r#"attribute(Q{u}p:a, Q{u}p:t)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"attribute","a":[{"h":"kind-test","a":[{"h":"attribute","a":[]}],"name":{"h":"qname","a":["","a"],"uri":"u"},"type":{"h":"qname","a":["","t"],"uri":"u"}}]}"#),
        (r#"schema-element(Q{u}p:a)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"child","a":[{"h":"kind-test","a":[{"h":"schema-element","a":[]}],"name":{"h":"qname","a":["","a"],"uri":"u"}}]}"#),
        (r#"1 => Q{u}p:f()"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"call","ns":"","uri":"u","name":"f","a":[{"h":"integer","a":[1]}]}"#),
        (r#"Q{u}p:a div 2"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"div","a":[{"h":"child","a":[{"h":"qname","a":["","a"],"uri":"u"}]},{"h":"integer","a":[2]}]}"#),
        (r#"function($Q{u}p:x) {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"inline-fn","a":[[{"h":"fn-param","a":["Q{u}x",{"h":"empty-sequence","a":[]}]}],{"h":"empty-sequence","a":[]},{"h":"integer","a":[1]}]}"#),
        (r#"Q{u}p:*"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"Q{u}p:a:b"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"Q{u}p:"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"Q{u}a"#, r#"{"h":"child","a":[{"h":"qname","a":["","a"],"uri":"u"}]}"#, r#"{"h":"child","a":[{"h":"qname","a":["","a"],"uri":"u"}]}"#),
        (r#"Q{}a"#, r#"{"h":"child","a":[{"h":"qname","a":["","a"],"uri":""}]}"#, r#"{"h":"child","a":[{"h":"qname","a":["","a"],"uri":""}]}"#),
    ]);
}

/// K, `fn': under 4.0 `fn' before `(' is the inline function's keyword, so
/// `fn(' opens an inline function or a function test and is no call; under
/// 3.1 a call of a function named fn.
#[test]
fn fn_is_the_function_keyword_under_4_0() {
    check(&[
        (r#"fn($x) {$x}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"inline-fn","a":[[{"h":"fn-param","a":["x",{"h":"empty-sequence","a":[]}]}],{"h":"empty-sequence","a":[]},{"h":"variable","a":["x"]}]}"#),
        (r#"fn() {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"inline-fn","a":[{"h":"empty-sequence","a":[]},{"h":"empty-sequence","a":[]},{"h":"integer","a":[1]}]}"#),
        (r#"fn($x as xs:integer) as xs:integer {$x + 1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"inline-fn","a":[[{"h":"fn-param","a":["x",{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"}]}]}],{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"}]},{"h":"+","a":[{"h":"variable","a":["x"]},{"h":"integer","a":[1]}]}]}"#),
        (r#"$x instance of fn(*)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"function-test","a":[{"h":"wildcard","a":[]}]}]}]}"#),
        (r#"$x instance of fn(xs:integer) as xs:integer"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"function-test","a":[[{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"}]}],{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"}]}]}]}]}"#),
        (r#"(fn($a) {$a})(1)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"filter","a":[{"h":"inline-fn","a":[[{"h":"fn-param","a":["a",{"h":"empty-sequence","a":[]}]}],{"h":"empty-sequence","a":[]},{"h":"variable","a":["a"]}]},{"h":"dynamic-call","a":[{"h":"integer","a":[1]}]}]}"#),
        (r#"map {'a': fn($x) {$x}}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"map-ctor","a":[{"h":"map-entry","a":[{"h":"literal","a":["a"]},{"h":"inline-fn","a":[[{"h":"fn-param","a":["x",{"h":"empty-sequence","a":[]}]}],{"h":"empty-sequence","a":[]},{"h":"variable","a":["x"]}]}]}]}"#),
        (r#"fn($x) {$x}(1)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"filter","a":[{"h":"inline-fn","a":[[{"h":"fn-param","a":["x",{"h":"empty-sequence","a":[]}]}],{"h":"empty-sequence","a":[]},{"h":"variable","a":["x"]}]},{"h":"dynamic-call","a":[{"h":"integer","a":[1]}]}]}"#),
        (r#"fn(1)"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"fn","a":[{"h":"integer","a":[1]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"fn()"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"fn","a":[]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"fn (1)"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"fn","a":[{"h":"integer","a":[1]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"1 + fn(1)"#, r#"{"h":"+","a":[{"h":"integer","a":[1]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"fn","a":[{"h":"integer","a":[1]}]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"fn#1"#, r#"{"h":"named-fn-ref","a":[{"h":"literal","a":["fn"]},{"h":"integer","a":[1]}],"name":"fn","uri":"http://www.w3.org/2005/xpath-functions"}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"a/fn(1)"#, r#"{"h":"path","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"fn","a":[{"h":"integer","a":[1]}]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"fn:fn(1)"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"fn","a":[{"h":"integer","a":[1]}]}"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"fn","a":[{"h":"integer","a":[1]}]}"#),
        (r#"$m?fn(1)"#, r#"{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"literal","a":["fn"]}]},{"h":"dynamic-call","a":[{"h":"integer","a":[1]}]}]}"#, r#"{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"literal","a":["fn"]}]},{"h":"dynamic-call","a":[{"h":"integer","a":[1]}]}]}"#),
    ]);
}

/// K, `enum': under 4.0 `enum(' opens the enumeration type
/// (ENUMERATION-TYPE), an item type and a cast target; under 3.1 a call.
#[test]
fn enum_opens_the_enumeration_type_under_4_0() {
    check(&[
        (r#"$x instance of enum('a')"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"enum-type","a":[{"h":"literal","a":["a"]}]}]}]}"#),
        (r#"$x instance of enum('a', 'b')"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"enum-type","a":[{"h":"literal","a":["a"]},{"h":"literal","a":["b"]}]}]}]}"#),
        (r#"$x instance of enum()"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"$x cast as enum('a')"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"cast","a":[{"h":"variable","a":["x"]},{"h":"single-type","a":[{"h":"enum-type","a":[{"h":"literal","a":["a"]}]}]}]}"#),
        (r#"$x castable as enum('a', "b")"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"castable","a":[{"h":"variable","a":["x"]},{"h":"single-type","a":[{"h":"enum-type","a":[{"h":"literal","a":["a"]},{"h":"literal","a":["b"]}]}]}]}"#),
        (r#"enum('a')"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"enum","a":[{"h":"literal","a":["a"]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"enum(1)"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"enum","a":[{"h":"integer","a":[1]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"$x instance of enum(a)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"$x instance of enum('a')*"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"enum-type","a":[{"h":"literal","a":["a"]}]},{"h":"*","a":[]}]}]}"#),
        (r#"function($a as enum('x')) {$a}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"inline-fn","a":[[{"h":"fn-param","a":["a",{"h":"seq-type","a":[{"h":"enum-type","a":[{"h":"literal","a":["x"]}]}]}]}],{"h":"empty-sequence","a":[]},{"h":"variable","a":["a"]}]}"#),
        (r#"$m?enum('a')"#, r#"{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"literal","a":["enum"]}]},{"h":"dynamic-call","a":[{"h":"literal","a":["a"]}]}]}"#, r#"{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"literal","a":["enum"]}]},{"h":"dynamic-call","a":[{"h":"literal","a":["a"]}]}]}"#),
    ]);
}

/// K, `record': under 4.0 `record(' opens the record type (RECORD-TYPE),
/// item()* for a field with no type, XPST0021 for a name declared twice;
/// under 3.1 a call.
#[test]
fn record_opens_the_record_type_under_4_0() {
    check(&[
        (r#"$x instance of record(a)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"record-type","a":[{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"a","a":[{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"*","a":[]}]}]}]}]}]}"#),
        (r#"$x instance of record(a, b)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"record-type","a":[{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"a","a":[{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"*","a":[]}]}]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"b","a":[{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"*","a":[]}]}]}]}]}]}"#),
        (r#"$x instance of record()"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"record-type","a":[]}]}]}"#),
        (r#"$x instance of record(*)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"record-type","a":[{"h":"wildcard","a":[]}]}]}]}"#),
        (r#"$x instance of record(a as xs:integer)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"record-type","a":[{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"a","a":[{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"}]}]}]}]}]}"#),
        (r#"$x instance of record('a b' as xs:string, c)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"record-type","a":[{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"a b","a":[{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["string"]}],"uri":"http://www.w3.org/2001/XMLSchema"}]}]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"c","a":[{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"*","a":[]}]}]}]}]}]}"#),
        (r#"$x instance of record(a, a)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0021"]}"#),
        (r#"$x instance of record(a?)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"$x instance of record(a, *)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"$x instance of record(a as record(b))"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"record-type","a":[{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"a","a":[{"h":"seq-type","a":[{"h":"record-type","a":[{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"b","a":[{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"*","a":[]}]}]}]}]}]}]}]}]}"#),
        (r#"$x instance of record(a)?"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"record-type","a":[{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"a","a":[{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"*","a":[]}]}]}]},{"h":"?","a":[]}]}]}"#),
        (r#"$x cast as record(a)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"cast","a":[{"h":"variable","a":["x"]},{"h":"single-type","a":[{"h":"record-type","a":[{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"a","a":[{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"*","a":[]}]}]}]}]}]}"#),
        (r#"$x instance of record(a as empty-sequence())"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"record-type","a":[{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"a","a":[{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"empty-sequence","a":[]}]}]}]}]}]}]}"#),
        (r#"$x instance of record(text, if as item())"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"record-type","a":[{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"text","a":[{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"*","a":[]}]}]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"if","a":[{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]}]}]}]}]}]}"#),
        (r#"record(a)"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"record","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"record(1)"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"record","a":[{"h":"integer","a":[1]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"$m?record(1)"#, r#"{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"literal","a":["record"]}]},{"h":"dynamic-call","a":[{"h":"integer","a":[1]}]}]}"#, r#"{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"literal","a":["record"]}]},{"h":"dynamic-call","a":[{"h":"integer","a":[1]}]}]}"#),
        (r#"$array/record(min, max)"#, r#"{"h":"path","a":[{"h":"variable","a":["array"]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"record","a":[{"h":"child","a":[{"h":"name","a":["min"],"uri":""}]},{"h":"child","a":[{"h":"name","a":["max"],"uri":""}]}]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
    ]);
}

/// K, `jnode': under 4.0 `jnode(' opens the JNode type (JNODE-TYPE,
/// JNODE-TYPE-KEY), a node test and an item type; under 3.1 a call. The
/// last cell is QT4 fo-test-fn-distinct-ordered-nodes-002's shape.
#[test]
fn jnode_opens_the_jnode_type_under_4_0() {
    check(&[
        (r#"$x/jnode(*, xs:integer)"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"jnode","a":[{"h":"child","a":[{"h":"wildcard","a":[]}]},{"h":"child","a":[{"h":"qname","a":["xs","integer"],"uri":"http://www.w3.org/2001/XMLSchema"}]}]}]}"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"child","a":[{"h":"jnode-type","a":[{"h":"*","a":[]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"}]}]}]}]}"#),
        (r#"$x/jnode()"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"jnode","a":[]}]}"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"child","a":[{"h":"jnode-type","a":[{"h":"*","a":[]},{"h":"empty-sequence","a":[]}]}]}]}"#),
        (r#"$x/jnode(*)"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"jnode","a":[{"h":"child","a":[{"h":"wildcard","a":[]}]}]}]}"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"child","a":[{"h":"jnode-type","a":[{"h":"*","a":[]},{"h":"empty-sequence","a":[]}]}]}]}"#),
        (r#"$x/jnode(())"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"jnode","a":[{"h":"sequence","a":[]}]}]}"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"child","a":[{"h":"jnode-type","a":[{"h":"root","a":[]},{"h":"empty-sequence","a":[]}]}]}]}"#),
        (r#"$x/jnode(a)"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"jnode","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]}]}]}"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"child","a":[{"h":"jnode-type","a":[{"h":"key","a":[{"h":"literal","a":["a"]}]},{"h":"empty-sequence","a":[]}]}]}]}"#),
        (r#"$x/jnode('a b')"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"jnode","a":[{"h":"literal","a":["a b"]}]}]}"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"child","a":[{"h":"jnode-type","a":[{"h":"key","a":[{"h":"literal","a":["a b"]}]},{"h":"empty-sequence","a":[]}]}]}]}"#),
        (r#"$x/jnode(1)"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"jnode","a":[{"h":"integer","a":[1]}]}]}"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"child","a":[{"h":"jnode-type","a":[{"h":"key","a":[{"h":"integer","a":[1]}]},{"h":"empty-sequence","a":[]}]}]}]}"#),
        (r#"$x/jnode(-1)"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"jnode","a":[{"h":"neg","a":[{"h":"integer","a":[1]}]}]}]}"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"child","a":[{"h":"jnode-type","a":[{"h":"key","a":[{"h":"integer","a":[-1]}]},{"h":"empty-sequence","a":[]}]}]}]}"#),
        (r#"$x/jnode(1.5)"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"jnode","a":[{"h":"decimal","a":["1.5"]}]}]}"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"child","a":[{"h":"jnode-type","a":[{"h":"key","a":[{"h":"decimal","a":["1.5"]}]},{"h":"empty-sequence","a":[]}]}]}]}"#),
        (r#"$x/jnode(1e0)"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"jnode","a":[{"h":"number","a":[1.0]}]}]}"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"child","a":[{"h":"jnode-type","a":[{"h":"key","a":[{"h":"number","a":[1.0]}]},{"h":"empty-sequence","a":[]}]}]}]}"#),
        (r#"$x/jnode(-1.5)"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"jnode","a":[{"h":"neg","a":[{"h":"decimal","a":["1.5"]}]}]}]}"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"child","a":[{"h":"jnode-type","a":[{"h":"key","a":[{"h":"decimal","a":["-1.5"]}]},{"h":"empty-sequence","a":[]}]}]}]}"#),
        (r#"$x/jnode(.5)"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"jnode","a":[{"h":"decimal","a":["0.5"]}]}]}"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"child","a":[{"h":"jnode-type","a":[{"h":"key","a":[{"h":"decimal","a":["0.5"]}]},{"h":"empty-sequence","a":[]}]}]}]}"#),
        (r#"$x/jnode(-0)"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"jnode","a":[{"h":"neg","a":[{"h":"integer","a":[0]}]}]}]}"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"child","a":[{"h":"jnode-type","a":[{"h":"key","a":[{"h":"integer","a":[0]}]},{"h":"empty-sequence","a":[]}]}]}]}"#),
        (r#"$x/jnode(true())"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"jnode","a":[{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"true","a":[]}]}]}"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"child","a":[{"h":"jnode-type","a":[{"h":"key","a":[{"h":"true","a":[]}]},{"h":"empty-sequence","a":[]}]}]}]}"#),
        (r#"$x/jnode(false())"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"jnode","a":[{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"false","a":[]}]}]}"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"child","a":[{"h":"jnode-type","a":[{"h":"key","a":[{"h":"false","a":[]}]},{"h":"empty-sequence","a":[]}]}]}]}"#),
        (r#"$x/jnode(foo())"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"jnode","a":[{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"foo","a":[]}]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"$x/jnode(#a)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"$x/jnode(a, xs:string+)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"child","a":[{"h":"jnode-type","a":[{"h":"key","a":[{"h":"literal","a":["a"]}]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["string"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"+","a":[]}]}]}]}]}"#),
        (r#"$x/child::jnode(a)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"child","a":[{"h":"jnode-type","a":[{"h":"key","a":[{"h":"literal","a":["a"]}]},{"h":"empty-sequence","a":[]}]}]}]}"#),
        (r#"$x/@jnode(a)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"attribute","a":[{"h":"jnode-type","a":[{"h":"key","a":[{"h":"literal","a":["a"]}]},{"h":"empty-sequence","a":[]}]}]}]}"#),
        (r#"jnode(a)"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"jnode","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]}]}"#, r#"{"h":"child","a":[{"h":"jnode-type","a":[{"h":"key","a":[{"h":"literal","a":["a"]}]},{"h":"empty-sequence","a":[]}]}]}"#),
        (r#"$x//jnode(*)"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"descendant-or-self","a":[{"h":"node","a":[]}]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"jnode","a":[{"h":"child","a":[{"h":"wildcard","a":[]}]}]}]}"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"descendant-or-self","a":[{"h":"node","a":[]}]},{"h":"child","a":[{"h":"jnode-type","a":[{"h":"*","a":[]},{"h":"empty-sequence","a":[]}]}]}]}"#),
        (r#"$x/jnode(*)[1]"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"filter","a":[{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"jnode","a":[{"h":"child","a":[{"h":"wildcard","a":[]}]}]},{"h":"integer","a":[1]}]}]}"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"child","a":[{"h":"jnode-type","a":[{"h":"*","a":[]},{"h":"empty-sequence","a":[]}]},{"h":"integer","a":[1]}]}]}"#),
        (r#"$x instance of jnode()"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"jnode-type","a":[{"h":"*","a":[]},{"h":"empty-sequence","a":[]}]}]}]}"#),
        (r#"$x instance of jnode(*, item()*)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"jnode-type","a":[{"h":"*","a":[]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"*","a":[]}]}]}]}]}"#),
        (r#"$x instance of jnode(a)*"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"jnode-type","a":[{"h":"key","a":[{"h":"literal","a":["a"]}]},{"h":"empty-sequence","a":[]}]},{"h":"*","a":[]}]}]}"#),
        (r#"$m?jnode(1)"#, r#"{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"literal","a":["jnode"]}]},{"h":"dynamic-call","a":[{"h":"integer","a":[1]}]}]}"#, r#"{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"literal","a":["jnode"]}]},{"h":"dynamic-call","a":[{"h":"integer","a":[1]}]}]}"#),
        (r#"jnode#1"#, r#"{"h":"named-fn-ref","a":[{"h":"literal","a":["jnode"]},{"h":"integer","a":[1]}],"name":"jnode","uri":"http://www.w3.org/2005/xpath-functions"}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"let $x := jtree([ 1, "a", true() ]) return count(distinct-ordered-nodes(($x/jnode(*, xs:integer), $x/jnode(*, xs:string))))"#, r#"{"h":"let","a":[[{"h":"binding","a":["x",{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"jtree","a":[{"h":"square-array","a":[{"h":"integer","a":[1]},{"h":"literal","a":["a"]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"true","a":[]}]}]}]}],{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"count","a":[{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"distinct-ordered-nodes","a":[{"h":"sequence","a":[{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"jnode","a":[{"h":"child","a":[{"h":"wildcard","a":[]}]},{"h":"child","a":[{"h":"qname","a":["xs","integer"],"uri":"http://www.w3.org/2001/XMLSchema"}]}]}]},{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"jnode","a":[{"h":"child","a":[{"h":"wildcard","a":[]}]},{"h":"child","a":[{"h":"qname","a":["xs","string"],"uri":"http://www.w3.org/2001/XMLSchema"}]}]}]}]}]}]}]}"#, r#"{"h":"let","a":[[{"h":"binding","a":["x",{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"jtree","a":[{"h":"square-array","a":[{"h":"integer","a":[1]},{"h":"literal","a":["a"]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"true","a":[]}]}]}]}],{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"count","a":[{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"distinct-ordered-nodes","a":[{"h":"sequence","a":[{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"child","a":[{"h":"jnode-type","a":[{"h":"*","a":[]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"}]}]}]}]},{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"child","a":[{"h":"jnode-type","a":[{"h":"*","a":[]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["string"]}],"uri":"http://www.w3.org/2001/XMLSchema"}]}]}]}]}]}]}]}]}"#),
    ]);
}

/// K, `xnode': under 4.0 `xnode()' is the XNode type (XNODE-TYPE), a node
/// test and an item type; under 3.1 a call.
#[test]
fn xnode_opens_the_xnode_type_under_4_0() {
    check(&[
        (r#"$x/xnode()"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"xnode","a":[]}]}"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"child","a":[{"h":"kind-test","a":[{"h":"xnode","a":[]}]}]}]}"#),
        (r#"xnode()"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"xnode","a":[]}"#, r#"{"h":"child","a":[{"h":"kind-test","a":[{"h":"xnode","a":[]}]}]}"#),
        (r#"$x instance of xnode()"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"xnode","a":[]}]}]}]}"#),
        (r#"$x instance of xnode()+"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"xnode","a":[]}]},{"h":"+","a":[]}]}]}"#),
        (r#"$x/child::xnode()"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"child","a":[{"h":"kind-test","a":[{"h":"xnode","a":[]}]}]}]}"#),
        (r#"$x/@xnode()"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"attribute","a":[{"h":"kind-test","a":[{"h":"xnode","a":[]}]}]}]}"#),
        (r#"$x/xnode(a)"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"xnode","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]}]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"xnode#0"#, r#"{"h":"named-fn-ref","a":[{"h":"literal","a":["xnode"]},{"h":"integer","a":[0]}],"name":"xnode","uri":"http://www.w3.org/2005/xpath-functions"}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"$m?xnode()"#, r#"{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"literal","a":["xnode"]}]},{"h":"dynamic-call","a":[]}]}"#, r#"{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"literal","a":["xnode"]}]},{"h":"dynamic-call","a":[]}]}"#),
        (r#"a/xnode()[1]"#, r#"{"h":"path","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"filter","a":[{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"xnode","a":[]},{"h":"integer","a":[1]}]}]}"#, r#"{"h":"path","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"child","a":[{"h":"kind-test","a":[{"h":"xnode","a":[]}]},{"h":"integer","a":[1]}]}]}"#),
        (r#"$x treat as xnode()"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"treat","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"xnode","a":[]}]}]}]}"#),
    ]);
}
