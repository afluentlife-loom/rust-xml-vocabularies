//! The productions the census still parted on after cl plan-0321, and its
//! nine out-of-census probes, in this parser (cl plan-0325, decision 514):
//! focus functions, a keyless map entry, keyword arguments, the computed
//! constructors, QName literals, the -or-self axes, union and dynamic node
//! tests, radix and underscored literals, an arrow to a function item and a
//! map type keyed by an item type under XPath 4.0, and an arrow's target
//! name under both generations. Each cell is one of cl plan-0230's census or
//! of cl plan-0321's and plan-0325's probes, with the engine's own wire under
//! each generation (PARSE-XPATH and the exporter's IR->JSON at cl dc8f4c92,
//! XPath's static context), one test a repair. cl plan-0325/s1-cells.txt has
//! the census: 3 cells parted under 3.1 and 99 under 4.0 at 77aef5c, 0 after.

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

/// A: after `=>' or `=!>' an NCName before `(' names the function the arrow
/// calls (cl plan-0309's rule): under 3.1 any name, under 4.0 any but the
/// draft's reserved names, which fall through to the rules after.
#[test]
fn an_arrow_names_its_target_function() {
    check(&[
        (r#"1 => empty-sequence()"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"empty-sequence","a":[{"h":"integer","a":[1]}]}"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"empty-sequence","a":[{"h":"integer","a":[1]}]}"#),
        (r#"1 => switch(1)"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"switch","a":[{"h":"integer","a":[1]},{"h":"integer","a":[1]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"1 => empty-sequence(2)"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"empty-sequence","a":[{"h":"integer","a":[1]},{"h":"integer","a":[2]}]}"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"empty-sequence","a":[{"h":"integer","a":[1]},{"h":"integer","a":[2]}]}"#),
        (r#"1 => if(1)"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"if","a":[{"h":"integer","a":[1]},{"h":"integer","a":[1]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"1 => element()"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"element","a":[{"h":"integer","a":[1]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"1 => map(1)"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"map","a":[{"h":"integer","a":[1]},{"h":"integer","a":[1]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"1 => array(1)"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"array","a":[{"h":"integer","a":[1]},{"h":"integer","a":[1]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"1 => function(1)"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"function","a":[{"h":"integer","a":[1]},{"h":"integer","a":[1]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"1 => fn(1)"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"fn","a":[{"h":"integer","a":[1]},{"h":"integer","a":[1]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"1 => item()"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"item","a":[{"h":"integer","a":[1]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"1 => node()"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"node","a":[{"h":"integer","a":[1]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"1 => text()"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"text","a":[{"h":"integer","a":[1]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"1 => typeswitch()"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"typeswitch","a":[{"h":"integer","a":[1]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"1 => switch()"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"switch","a":[{"h":"integer","a":[1]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"1 => schema-element()"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"schema-element","a":[{"h":"integer","a":[1]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"1 => namespace-node()"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"namespace-node","a":[{"h":"integer","a":[1]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"1 => type(1)"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"type","a":[{"h":"integer","a":[1]},{"h":"integer","a":[1]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"1 => enum(1)"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"enum","a":[{"h":"integer","a":[1]},{"h":"integer","a":[1]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"1 => record(1)"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"record","a":[{"h":"integer","a":[1]},{"h":"integer","a":[1]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"1 => jnode(1)"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"jnode","a":[{"h":"integer","a":[1]},{"h":"integer","a":[1]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"1 => xnode()"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"xnode","a":[{"h":"integer","a":[1]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"1 => for(1)"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"for","a":[{"h":"integer","a":[1]},{"h":"integer","a":[1]}]}"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"for","a":[{"h":"integer","a":[1]},{"h":"integer","a":[1]}]}"#),
        (r#"1 => document(1)"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"document","a":[{"h":"integer","a":[1]},{"h":"integer","a":[1]}]}"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"document","a":[{"h":"integer","a":[1]},{"h":"integer","a":[1]}]}"#),
        (r#"1 => some(1)"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"some","a":[{"h":"integer","a":[1]},{"h":"integer","a":[1]}]}"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"some","a":[{"h":"integer","a":[1]},{"h":"integer","a":[1]}]}"#),
        (r#"1 => p:if(1)"#, r#"{"h":"call","ns":"p","unbound":true,"prefix":"p","name":"if","a":[{"h":"integer","a":[1]},{"h":"integer","a":[1]}]}"#, r#"{"h":"call","ns":"p","unbound":true,"prefix":"p","name":"if","a":[{"h":"integer","a":[1]},{"h":"integer","a":[1]}]}"#),
        (r#"1 =!> if(1)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"1 => element {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
    ]);
}

/// F: under 4.0 `fn { E }' and `function { E }' are the inline function
/// function($Z as item()*) as item()* { $Z -> (E) } (FOCUS-FUNCTION); under
/// 3.1 XPST0003.
#[test]
fn a_focus_function_under_4_0() {
    check(&[
        (r#"function {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"inline-fn","a":[[{"h":"fn-param","a":["Q{urn:cl-xml-vocabularies:implicit}value",{"h":"empty-sequence","a":[]}]}],{"h":"empty-sequence","a":[]},{"h":"pipeline","a":[{"h":"variable","a":["Q{urn:cl-xml-vocabularies:implicit}value"]},{"h":"integer","a":[1]}]}]}"#),
        (r#"fn {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"inline-fn","a":[[{"h":"fn-param","a":["Q{urn:cl-xml-vocabularies:implicit}value",{"h":"empty-sequence","a":[]}]}],{"h":"empty-sequence","a":[]},{"h":"pipeline","a":[{"h":"variable","a":["Q{urn:cl-xml-vocabularies:implicit}value"]},{"h":"integer","a":[1]}]}]}"#),
        (r#"function {}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"inline-fn","a":[[{"h":"fn-param","a":["Q{urn:cl-xml-vocabularies:implicit}value",{"h":"empty-sequence","a":[]}]}],{"h":"empty-sequence","a":[]},{"h":"pipeline","a":[{"h":"variable","a":["Q{urn:cl-xml-vocabularies:implicit}value"]},{"h":"sequence","a":[]}]}]}"#),
        (r#"fn {}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"inline-fn","a":[[{"h":"fn-param","a":["Q{urn:cl-xml-vocabularies:implicit}value",{"h":"empty-sequence","a":[]}]}],{"h":"empty-sequence","a":[]},{"h":"pipeline","a":[{"h":"variable","a":["Q{urn:cl-xml-vocabularies:implicit}value"]},{"h":"sequence","a":[]}]}]}"#),
        (r#"function{}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"inline-fn","a":[[{"h":"fn-param","a":["Q{urn:cl-xml-vocabularies:implicit}value",{"h":"empty-sequence","a":[]}]}],{"h":"empty-sequence","a":[]},{"h":"pipeline","a":[{"h":"variable","a":["Q{urn:cl-xml-vocabularies:implicit}value"]},{"h":"sequence","a":[]}]}]}"#),
        (r#"fn{}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"inline-fn","a":[[{"h":"fn-param","a":["Q{urn:cl-xml-vocabularies:implicit}value",{"h":"empty-sequence","a":[]}]}],{"h":"empty-sequence","a":[]},{"h":"pipeline","a":[{"h":"variable","a":["Q{urn:cl-xml-vocabularies:implicit}value"]},{"h":"sequence","a":[]}]}]}"#),
        (r#"function{.}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"inline-fn","a":[[{"h":"fn-param","a":["Q{urn:cl-xml-vocabularies:implicit}value",{"h":"empty-sequence","a":[]}]}],{"h":"empty-sequence","a":[]},{"h":"pipeline","a":[{"h":"variable","a":["Q{urn:cl-xml-vocabularies:implicit}value"]},{"h":"context-item","a":[]}]}]}"#),
        (r#"1 + fn {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"+","a":[{"h":"integer","a":[1]},{"h":"inline-fn","a":[[{"h":"fn-param","a":["Q{urn:cl-xml-vocabularies:implicit}value",{"h":"empty-sequence","a":[]}]}],{"h":"empty-sequence","a":[]},{"h":"pipeline","a":[{"h":"variable","a":["Q{urn:cl-xml-vocabularies:implicit}value"]},{"h":"integer","a":[1]}]}]}]}"#),
        (r#"a/fn {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"path","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"inline-fn","a":[[{"h":"fn-param","a":["Q{urn:cl-xml-vocabularies:implicit}value",{"h":"empty-sequence","a":[]}]}],{"h":"empty-sequence","a":[]},{"h":"pipeline","a":[{"h":"variable","a":["Q{urn:cl-xml-vocabularies:implicit}value"]},{"h":"integer","a":[1]}]}]}]}"#),
        (r#"fn {. + 1}(2)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"filter","a":[{"h":"inline-fn","a":[[{"h":"fn-param","a":["Q{urn:cl-xml-vocabularies:implicit}value",{"h":"empty-sequence","a":[]}]}],{"h":"empty-sequence","a":[]},{"h":"pipeline","a":[{"h":"variable","a":["Q{urn:cl-xml-vocabularies:implicit}value"]},{"h":"+","a":[{"h":"context-item","a":[]},{"h":"integer","a":[1]}]}]}]},{"h":"dynamic-call","a":[{"h":"integer","a":[2]}]}]}"#),
        (r#"(fn {.})(1)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"filter","a":[{"h":"inline-fn","a":[[{"h":"fn-param","a":["Q{urn:cl-xml-vocabularies:implicit}value",{"h":"empty-sequence","a":[]}]}],{"h":"empty-sequence","a":[]},{"h":"pipeline","a":[{"h":"variable","a":["Q{urn:cl-xml-vocabularies:implicit}value"]},{"h":"context-item","a":[]}]}]},{"h":"dynamic-call","a":[{"h":"integer","a":[1]}]}]}"#),
        (r#"map {'a': fn {1}}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"map-ctor","a":[{"h":"map-entry","a":[{"h":"literal","a":["a"]},{"h":"inline-fn","a":[[{"h":"fn-param","a":["Q{urn:cl-xml-vocabularies:implicit}value",{"h":"empty-sequence","a":[]}]}],{"h":"empty-sequence","a":[]},{"h":"pipeline","a":[{"h":"variable","a":["Q{urn:cl-xml-vocabularies:implicit}value"]},{"h":"integer","a":[1]}]}]}]}]}"#),
        (r#"function {1}(2)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"filter","a":[{"h":"inline-fn","a":[[{"h":"fn-param","a":["Q{urn:cl-xml-vocabularies:implicit}value",{"h":"empty-sequence","a":[]}]}],{"h":"empty-sequence","a":[]},{"h":"pipeline","a":[{"h":"variable","a":["Q{urn:cl-xml-vocabularies:implicit}value"]},{"h":"integer","a":[1]}]}]},{"h":"dynamic-call","a":[{"h":"integer","a":[2]}]}]}"#),
        (r#"fn { fn {.} }"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"inline-fn","a":[[{"h":"fn-param","a":["Q{urn:cl-xml-vocabularies:implicit}value",{"h":"empty-sequence","a":[]}]}],{"h":"empty-sequence","a":[]},{"h":"pipeline","a":[{"h":"variable","a":["Q{urn:cl-xml-vocabularies:implicit}value"]},{"h":"inline-fn","a":[[{"h":"fn-param","a":["Q{urn:cl-xml-vocabularies:implicit}value",{"h":"empty-sequence","a":[]}]}],{"h":"empty-sequence","a":[]},{"h":"pipeline","a":[{"h":"variable","a":["Q{urn:cl-xml-vocabularies:implicit}value"]},{"h":"context-item","a":[]}]}]}]}]}"#),
        (r#"fn {1, 2}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"inline-fn","a":[[{"h":"fn-param","a":["Q{urn:cl-xml-vocabularies:implicit}value",{"h":"empty-sequence","a":[]}]}],{"h":"empty-sequence","a":[]},{"h":"pipeline","a":[{"h":"variable","a":["Q{urn:cl-xml-vocabularies:implicit}value"]},{"h":"sequence","a":[{"h":"integer","a":[1]},{"h":"integer","a":[2]}]}]}]}"#),
        (r#"@function {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"function {1} instance of function(*)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"instance-of","a":[{"h":"inline-fn","a":[[{"h":"fn-param","a":["Q{urn:cl-xml-vocabularies:implicit}value",{"h":"empty-sequence","a":[]}]}],{"h":"empty-sequence","a":[]},{"h":"pipeline","a":[{"h":"variable","a":["Q{urn:cl-xml-vocabularies:implicit}value"]},{"h":"integer","a":[1]}]}]},{"h":"seq-type","a":[{"h":"function-test","a":[{"h":"wildcard","a":[]}]}]}]}"#),
        (r#"child::fn {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"fn {} ! 1"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"simple-map","a":[{"h":"inline-fn","a":[[{"h":"fn-param","a":["Q{urn:cl-xml-vocabularies:implicit}value",{"h":"empty-sequence","a":[]}]}],{"h":"empty-sequence","a":[]},{"h":"pipeline","a":[{"h":"variable","a":["Q{urn:cl-xml-vocabularies:implicit}value"]},{"h":"sequence","a":[]}]}]},{"h":"integer","a":[1]}]}"#),
        (r#"fn {map {1}}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPTY0004"]}"#),
    ]);
}

/// M: under 4.0 a map constructor entry with no key is (:entries . E)
/// (KEYLESS-MAP-ENTRY), an atomic literal XPTY0004 as the text is read;
/// under 3.1 XPST0003.
#[test]
fn a_keyless_map_entry_under_4_0() {
    check(&[
        (r#"map {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPTY0004"]}"#),
        (r#"1 + map {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPTY0004"]}"#),
        (r#"map {'a'}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPTY0004"]}"#),
        (r#"map {1.5}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPTY0004"]}"#),
        (r#"map {1e0}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPTY0004"]}"#),
        (r#"map {-1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPTY0004"]}"#),
        (r#"map {+1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPTY0004"]}"#),
        (r#"map {- -1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"map-ctor","a":[{"h":"map-entry","a":[{"h":"entries","a":[]},{"h":"neg","a":[{"h":"neg","a":[{"h":"integer","a":[1]}]}]}]}]}"#),
        (r#"map {-(1)}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPTY0004"]}"#),
        (r#"map {#a}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPTY0004"]}"#),
        (r#"map {$m}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"map-ctor","a":[{"h":"map-entry","a":[{"h":"entries","a":[]},{"h":"variable","a":["m"]}]}]}"#),
        (r#"map {$m, $n}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"map-ctor","a":[{"h":"map-entry","a":[{"h":"entries","a":[]},{"h":"variable","a":["m"]}]},{"h":"map-entry","a":[{"h":"entries","a":[]},{"h":"variable","a":["n"]}]}]}"#),
        (r#"map {$m, 'a': 1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"map-ctor","a":[{"h":"map-entry","a":[{"h":"entries","a":[]},{"h":"variable","a":["m"]}]},{"h":"map-entry","a":[{"h":"literal","a":["a"]},{"h":"integer","a":[1]}]}]}"#),
        (r#"map {'a': 1, $m}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"map-ctor","a":[{"h":"map-entry","a":[{"h":"literal","a":["a"]},{"h":"integer","a":[1]}]},{"h":"map-entry","a":[{"h":"entries","a":[]},{"h":"variable","a":["m"]}]}]}"#),
        (r#"map {()}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"map-ctor","a":[{"h":"map-entry","a":[{"h":"entries","a":[]},{"h":"sequence","a":[]}]}]}"#),
        (r#"map {(1)}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPTY0004"]}"#),
        (r#"map {1, 2}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPTY0004"]}"#),
        (r#"map {map {}}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"map-ctor","a":[{"h":"map-entry","a":[{"h":"entries","a":[]},{"h":"map-ctor","a":[]}]}]}"#),
        (r#"map {$m, 1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPTY0004"]}"#),
        (r#"map {1_0}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPTY0004"]}"#),
        (r#"map {0x10}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPTY0004"]}"#),
    ]);
}

/// C: under 4.0 the computed document, element, attribute, namespace and
/// processing-instruction constructors (COMPUTED-CONSTRUCTOR-KEYWORD,
/// COMPUTED-CONSTRUCTOR, COMPUTED-NODE-NAME); under 3.1 XPST0003.
#[test]
fn the_computed_constructors_under_4_0() {
    check(&[
        (r#"document {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"document","a":[{"h":"content","a":[]},[{"h":"integer","a":[1]}]]}"#),
        (r#"document {}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"document","a":[{"h":"content","a":[]},[{"h":"sequence","a":[]}]]}"#),
        (r#"document{1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"document","a":[{"h":"content","a":[]},[{"h":"integer","a":[1]}]]}"#),
        (r#"document {1}/a"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"path","a":[{"h":"document","a":[{"h":"content","a":[]},[{"h":"integer","a":[1]}]]},{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]}]}"#),
        (r#"a/document {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"path","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"document","a":[{"h":"content","a":[]},[{"h":"integer","a":[1]}]]}]}"#),
        (r#"1 + document {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"+","a":[{"h":"integer","a":[1]},{"h":"document","a":[{"h":"content","a":[]},[{"h":"integer","a":[1]}]]}]}"#),
        (r#"@document {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"document #a {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"element #a {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"element","a":[{"h":"name","a":[]},{"h":"literal","a":["a"]},{"h":"attrs","a":[]},{"h":"empty-sequence","a":[]},{"h":"content","a":[]},[{"h":"integer","a":[1]}]]}"#),
        (r#"element #p:a {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"element","a":[{"h":"name","a":[]},{"h":"literal","a":["p:a"]},{"h":"attrs","a":[]},{"h":"empty-sequence","a":[]},{"h":"content","a":[]},[{"h":"integer","a":[1]}]]}"#),
        (r#"element #Q{u}a {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"element","a":[{"h":"name","a":[]},{"h":"literal","a":["a"]},{"h":"namespace","a":[]},{"h":"literal","a":["u"]},{"h":"attrs","a":[]},{"h":"empty-sequence","a":[]},{"h":"content","a":[]},[{"h":"integer","a":[1]}]]}"#),
        (r#"element #Q{u}p:a {}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"element","a":[{"h":"name","a":[]},{"h":"literal","a":["a"]},{"h":"namespace","a":[]},{"h":"literal","a":["u"]},{"h":"attrs","a":[]},{"h":"empty-sequence","a":[]},{"h":"content","a":[]},{"h":"empty-sequence","a":[]}]}"#),
        (r#"element {'a'} {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"element","a":[{"h":"name","a":[]},{"h":"literal","a":["a"]},{"h":"attrs","a":[]},{"h":"empty-sequence","a":[]},{"h":"content","a":[]},[{"h":"integer","a":[1]}]]}"#),
        (r#"element {'a'} {}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"element","a":[{"h":"name","a":[]},{"h":"literal","a":["a"]},{"h":"attrs","a":[]},{"h":"empty-sequence","a":[]},{"h":"content","a":[]},{"h":"empty-sequence","a":[]}]}"#),
        (r#"element #a {}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"element","a":[{"h":"name","a":[]},{"h":"literal","a":["a"]},{"h":"attrs","a":[]},{"h":"empty-sequence","a":[]},{"h":"content","a":[]},{"h":"empty-sequence","a":[]}]}"#),
        (r#"attribute #a {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"attribute","a":[{"h":"name","a":[]},{"h":"literal","a":["a"]},{"h":"value","a":[]},{"h":"integer","a":[1]}]}"#),
        (r#"attribute {'a'} {}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"attribute","a":[{"h":"name","a":[]},{"h":"literal","a":["a"]},{"h":"value","a":[]},{"h":"sequence","a":[]}]}"#),
        (r#"attribute #Q{u}a {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"attribute","a":[{"h":"name","a":[]},{"h":"literal","a":["a"]},{"h":"namespace","a":[]},{"h":"literal","a":["u"]},{"h":"value","a":[]},{"h":"integer","a":[1]}]}"#),
        (r#"attribute #p:a {'v'}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"attribute","a":[{"h":"name","a":[]},{"h":"literal","a":["p:a"]},{"h":"value","a":[]},{"h":"literal","a":["v"]}]}"#),
        (r#"namespace #p {'u'}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"namespace","a":[{"h":"prefix","a":[]},{"h":"literal","a":["p"]},{"h":"uri","a":[]},{"h":"literal","a":["u"]}]}"#),
        (r#"namespace {'p'} {'u'}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"namespace","a":[{"h":"prefix-expr","a":[]},{"h":"literal","a":["p"]},{"h":"uri","a":[]},{"h":"literal","a":["u"]}]}"#),
        (r#"namespace #p:a {'u'}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"namespace #p {}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"namespace","a":[{"h":"prefix","a":[]},{"h":"literal","a":["p"]},{"h":"uri","a":[]},{"h":"sequence","a":[]}]}"#),
        (r#"processing-instruction #t {'d'}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"pi","a":[{"h":"target","a":[]},{"h":"literal","a":["t"]},{"h":"data","a":[]},{"h":"literal","a":["d"]}]}"#),
        (r#"processing-instruction #t {}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"pi","a":[{"h":"target","a":[]},{"h":"literal","a":["t"]},{"h":"data","a":[]},{"h":"sequence","a":[]}]}"#),
        (r#"processing-instruction #t {''}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"pi","a":[{"h":"target","a":[]},{"h":"literal","a":["t"]},{"h":"data","a":[]},{"h":"sequence","a":[]}]}"#),
        (r#"processing-instruction {'t'} {'d'}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"pi","a":[{"h":"target","a":[]},{"h":"literal","a":["t"]},{"h":"data","a":[]},{"h":"literal","a":["d"]}]}"#),
        (r#"processing-instruction #Q{u}t {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"text #a {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"comment #a {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"element a {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"$x/element #a {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"element","a":[{"h":"name","a":[]},{"h":"literal","a":["a"]},{"h":"attrs","a":[]},{"h":"empty-sequence","a":[]},{"h":"content","a":[]},[{"h":"integer","a":[1]}]]}]}"#),
        // cl plan-0649: the content's element constructor marked as an
        // enclosed expression's, CL's wire at be63b606 (cl plan-0631)
        (r#"element #a {element #b {}}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"element","a":[{"h":"name","a":[]},{"h":"literal","a":["a"]},{"h":"attrs","a":[]},{"h":"empty-sequence","a":[]},{"h":"content","a":[]},[{"h":"sequence","a":[{"h":"element","a":[{"h":"name","a":[]},{"h":"literal","a":["b"]},{"h":"attrs","a":[]},{"h":"empty-sequence","a":[]},{"h":"content","a":[]},{"h":"empty-sequence","a":[]}]}]}]]}"#),
        (r#"$x instance of element #a {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"element {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
    ]);
}

/// W: under 4.0 a static call's positional arguments may be followed by
/// keyword arguments, (:keyword-argument NAME E) (KEYWORD-ARGUMENT-40);
/// under 3.1 XPST0003.
#[test]
fn keyword_arguments_under_4_0() {
    check(&[
        (r#"empty-sequence(a := 1)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"empty-sequence","a":[{"h":"keyword-argument","a":[{"h":"literal","a":["a"]},{"h":"integer","a":[1]}]}]}"#),
        (r#"f(a := 1)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"f","a":[{"h":"keyword-argument","a":[{"h":"literal","a":["a"]},{"h":"integer","a":[1]}]}]}"#),
        (r#"f(1, a := 2)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"f","a":[{"h":"integer","a":[1]},{"h":"keyword-argument","a":[{"h":"literal","a":["a"]},{"h":"integer","a":[2]}]}]}"#),
        (r#"f(a := 1, b := 2)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"f","a":[{"h":"keyword-argument","a":[{"h":"literal","a":["a"]},{"h":"integer","a":[1]}]},{"h":"keyword-argument","a":[{"h":"literal","a":["b"]},{"h":"integer","a":[2]}]}]}"#),
        (r#"f(a := 1, 2)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"f(p:a := 1)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"f","a":[{"h":"keyword-argument","a":[{"h":"literal","a":["p:a"]},{"h":"integer","a":[1]}]}]}"#),
        (r#"f(Q{u}a := 1)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"f","a":[{"h":"keyword-argument","a":[{"h":"literal","a":["Q{u}a"]},{"h":"integer","a":[1]}]}]}"#),
        (r#"f(Q{ u }a := 1)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"f","a":[{"h":"keyword-argument","a":[{"h":"literal","a":["Q{u}a"]},{"h":"integer","a":[1]}]}]}"#),
        (r#"f(a := ?)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"f","a":[{"h":"keyword-argument","a":[{"h":"literal","a":["a"]},{"h":"placeholder","a":[]}]}]}"#),
        (r#"f(to := 1)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"f","a":[{"h":"keyword-argument","a":[{"h":"literal","a":["to"]},{"h":"integer","a":[1]}]}]}"#),
        (r#"f(key := 1)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"f","a":[{"h":"keyword-argument","a":[{"h":"literal","a":["key"]},{"h":"integer","a":[1]}]}]}"#),
        (r#"$f(a := 1)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"f(a:=1)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"f","a":[{"h":"keyword-argument","a":[{"h":"literal","a":["a"]},{"h":"integer","a":[1]}]}]}"#),
        (r#"f(a := 1,)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"fn:f(a := 1)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"f","a":[{"h":"keyword-argument","a":[{"h":"literal","a":["a"]},{"h":"integer","a":[1]}]}]}"#),
        (r#"f(a := b := 1)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"empty-sequence(1, a := 2)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"empty-sequence","a":[{"h":"integer","a":[1]},{"h":"keyword-argument","a":[{"h":"literal","a":["a"]},{"h":"integer","a":[2]}]}]}"#),
        (r#"(a := 1)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"1 => empty-sequence(a := 1)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"empty-sequence","a":[{"h":"integer","a":[1]},{"h":"keyword-argument","a":[{"h":"literal","a":["a"]},{"h":"integer","a":[1]}]}]}"#),
        (r#"1 => f(1, a := 2)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"f","a":[{"h":"integer","a":[1]},{"h":"integer","a":[1]},{"h":"keyword-argument","a":[{"h":"literal","a":["a"]},{"h":"integer","a":[2]}]}]}"#),
    ]);
}

/// L: under 4.0 `#name' is a QName literal, (:qname-literal QUALIFIER
/// LOCAL) (QNAME-LITERAL); under 3.1 XPST0003.
#[test]
fn a_qname_literal_under_4_0() {
    check(&[
        (r#"#a"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"qname-literal","a":[{"h":"empty-sequence","a":[]},{"h":"literal","a":["a"]}]}"#),
        (r#"#p:a"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"qname-literal","a":[{"h":"literal","a":["p"]},{"h":"literal","a":["a"]}]}"#),
        (r#"#Q{u}a"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"qname-literal","a":[{"h":"uri","a":[{"h":"literal","a":["u"]}]},{"h":"literal","a":["a"]}]}"#),
        (r#"#Q{}a"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"qname-literal","a":[{"h":"empty-sequence","a":[]},{"h":"literal","a":["a"]}]}"#),
        (r#"#Q{ u }a"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"qname-literal","a":[{"h":"uri","a":[{"h":"literal","a":["u"]}]},{"h":"literal","a":["a"]}]}"#),
        (r#"#Q{u}p:a"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"qname-literal","a":[{"h":"uri","a":[{"h":"literal","a":["u"]},{"h":"literal","a":["p"]}]},{"h":"literal","a":["a"]}]}"#),
        (r#"#a eq #b"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"eq","a":[{"h":"qname-literal","a":[{"h":"empty-sequence","a":[]},{"h":"literal","a":["a"]}]},{"h":"qname-literal","a":[{"h":"empty-sequence","a":[]},{"h":"literal","a":["b"]}]}]}"#),
        (r#"(#a, #b)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"sequence","a":[{"h":"qname-literal","a":[{"h":"empty-sequence","a":[]},{"h":"literal","a":["a"]}]},{"h":"qname-literal","a":[{"h":"empty-sequence","a":[]},{"h":"literal","a":["b"]}]}]}"#),
        (r#"#xs:integer"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"qname-literal","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}]}"#),
        (r#"#a[1]"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"filter","a":[{"h":"qname-literal","a":[{"h":"empty-sequence","a":[]},{"h":"literal","a":["a"]}]},{"h":"integer","a":[1]}]}"#),
        (r#"f(#a)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"f","a":[{"h":"qname-literal","a":[{"h":"empty-sequence","a":[]},{"h":"literal","a":["a"]}]}]}"#),
        (r#"#Q{}p:a"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0154"]}"#),
        (r#"# a"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"a#1"#, r#"{"h":"named-fn-ref","a":[{"h":"literal","a":["a"]},{"h":"integer","a":[1]}],"name":"a","uri":"http://www.w3.org/2005/xpath-functions"}"#, r#"{"h":"named-fn-ref","a":[{"h":"literal","a":["a"]},{"h":"integer","a":[1]}],"name":"a","uri":"http://www.w3.org/2005/xpath-functions"}"#),
        (r#"#a/b"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"path","a":[{"h":"qname-literal","a":[{"h":"empty-sequence","a":[]},{"h":"literal","a":["a"]}]},{"h":"child","a":[{"h":"name","a":["b"],"uri":""}]}]}"#),
        (r#"-#a"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"neg","a":[{"h":"qname-literal","a":[{"h":"empty-sequence","a":[]},{"h":"literal","a":["a"]}]}]}"#),
        (r#"#1"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"#Q{u}*"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"$x/jnode(#a)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
    ]);
}

/// X: under 4.0 the four -or-self axes are axis names (AXIS-NAME-40-P),
/// each step the union AXIS-STEP-FORM defines it as; under 3.1 a
/// CL-qualified name, as before.
#[test]
fn the_or_self_axes_under_4_0() {
    check(&[
        (r#"following-or-self::a"#, r#"{"h":"child","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["following-or-self"]},{"h":"literal","a":["a"]}]}]}"#, r#"{"h":"union","a":[{"h":"self","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"following","a":[{"h":"name","a":["a"],"uri":""}]}]}"#),
        (r#"preceding-or-self::a"#, r#"{"h":"child","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["preceding-or-self"]},{"h":"literal","a":["a"]}]}]}"#, r#"{"h":"union","a":[{"h":"self","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"preceding","a":[{"h":"name","a":["a"],"uri":""}]}]}"#),
        (r#"following-sibling-or-self::a"#, r#"{"h":"child","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["following-sibling-or-self"]},{"h":"literal","a":["a"]}]}]}"#, r#"{"h":"union","a":[{"h":"self","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"following-sibling","a":[{"h":"name","a":["a"],"uri":""}]}]}"#),
        (r#"preceding-sibling-or-self::a"#, r#"{"h":"child","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["preceding-sibling-or-self"]},{"h":"literal","a":["a"]}]}]}"#, r#"{"h":"union","a":[{"h":"self","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"preceding-sibling","a":[{"h":"name","a":["a"],"uri":""}]}]}"#),
        (r#"following-or-self::a[1]"#, r#"{"h":"child","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["following-or-self"]},{"h":"literal","a":["a"]}]},{"h":"integer","a":[1]}]}"#, r#"{"h":"filter","a":[{"h":"union","a":[{"h":"self","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"following","a":[{"h":"name","a":["a"],"uri":""}]}]},{"h":"integer","a":[1]}]}"#),
        (r#"preceding-or-self::a[1]"#, r#"{"h":"child","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["preceding-or-self"]},{"h":"literal","a":["a"]}]},{"h":"integer","a":[1]}]}"#, r#"{"h":"path","a":[{"h":"filter","a":[{"h":"call","ns":"","uri":"http://www.w3.org/2005/xpath-functions","name":"reverse","a":[{"h":"union","a":[{"h":"self","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"preceding","a":[{"h":"name","a":["a"],"uri":""}]}]}]},{"h":"integer","a":[1]}]},{"h":"context-item","a":[]}]}"#),
        (r#"preceding-sibling-or-self::a[1][2]"#, r#"{"h":"child","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["preceding-sibling-or-self"]},{"h":"literal","a":["a"]}]},{"h":"integer","a":[1]},{"h":"integer","a":[2]}]}"#, r#"{"h":"path","a":[{"h":"filter","a":[{"h":"call","ns":"","uri":"http://www.w3.org/2005/xpath-functions","name":"reverse","a":[{"h":"union","a":[{"h":"self","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"preceding-sibling","a":[{"h":"name","a":["a"],"uri":""}]}]}]},{"h":"integer","a":[1]},{"h":"integer","a":[2]}]},{"h":"context-item","a":[]}]}"#),
        (r#"following-or-self::node()"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"union","a":[{"h":"self","a":[{"h":"kind-test","a":[{"h":"node","a":[]}]}]},{"h":"following","a":[{"h":"kind-test","a":[{"h":"node","a":[]}]}]}]}"#),
        (r#"following-or-self::*"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"union","a":[{"h":"self","a":[{"h":"wildcard","a":[]}]},{"h":"following","a":[{"h":"wildcard","a":[]}]}]}"#),
        (r#"$x/preceding-or-self::a"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"child","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["preceding-or-self"]},{"h":"literal","a":["a"]}]}]}]}"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"union","a":[{"h":"self","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"preceding","a":[{"h":"name","a":["a"],"uri":""}]}]}]}"#),
        (r#"following-or-self::item"#, r#"{"h":"child","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["following-or-self"]},{"h":"literal","a":["item"]}]}]}"#, r#"{"h":"union","a":[{"h":"self","a":[{"h":"name","a":["item"],"uri":""}]},{"h":"following","a":[{"h":"name","a":["item"],"uri":""}]}]}"#),
        (r#"following-or-self"#, r#"{"h":"child","a":[{"h":"name","a":["following-or-self"],"uri":""}]}"#, r#"{"h":"child","a":[{"h":"name","a":["following-or-self"],"uri":""}]}"#),
        (r#"a/following-or-self::b/c"#, r#"{"h":"path","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"child","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["following-or-self"]},{"h":"literal","a":["b"]}]}]},{"h":"child","a":[{"h":"name","a":["c"],"uri":""}]}]}"#, r#"{"h":"path","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"union","a":[{"h":"self","a":[{"h":"name","a":["b"],"uri":""}]},{"h":"following","a":[{"h":"name","a":["b"],"uri":""}]}]},{"h":"child","a":[{"h":"name","a":["c"],"uri":""}]}]}"#),
        (r#"following-or-self::"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
    ]);
}

/// X': an -or-self axis name in another case is no axis under either
/// generation (cl plan-0351's class B, repaired in the engine at 788b7e94;
/// cl plan-0364): spec:xpath-40#id-terminology “Terminology”, `XPath 4.0 is a case-sensitive
/// language. Keywords in XPath 4.0 use lower-case characters', so the name
/// before `::' is src/parser's CL-qualified name, as `ITEM::a' is.
#[test]
fn an_or_self_axis_in_another_case_is_no_axis() {
    check(&[
        (r#"FOLLOWING-OR-SELF::a"#, r#"{"h":"child","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["FOLLOWING-OR-SELF"]},{"h":"literal","a":["a"]}]}]}"#, r#"{"h":"child","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["FOLLOWING-OR-SELF"]},{"h":"literal","a":["a"]}]}]}"#),
        (r#"Following-Or-Self::a"#, r#"{"h":"child","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["Following-Or-Self"]},{"h":"literal","a":["a"]}]}]}"#, r#"{"h":"child","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["Following-Or-Self"]},{"h":"literal","a":["a"]}]}]}"#),
        (r#"PRECEDING-SIBLING-OR-SELF::a"#, r#"{"h":"child","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["PRECEDING-SIBLING-OR-SELF"]},{"h":"literal","a":["a"]}]}]}"#, r#"{"h":"child","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["PRECEDING-SIBLING-OR-SELF"]},{"h":"literal","a":["a"]}]}]}"#),
        (r#"Preceding-Or-Self::a"#, r#"{"h":"child","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["Preceding-Or-Self"]},{"h":"literal","a":["a"]}]}]}"#, r#"{"h":"child","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["Preceding-Or-Self"]},{"h":"literal","a":["a"]}]}]}"#),
    ]);
}

/// U: under 4.0 after an axis or `@' a union node test `(T | …)', the union
/// of a step a member (AXIS-STEP-FORM); under 3.1 XPST0003.
#[test]
fn a_union_node_test_under_4_0() {
    check(&[
        (r#"child::(a|b)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"union","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"child","a":[{"h":"name","a":["b"],"uri":""}]}]}"#),
        (r#"child::(a)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]}"#),
        (r#"@(a|b)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"union","a":[{"h":"attribute","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"attribute","a":[{"h":"name","a":["b"],"uri":""}]}]}"#),
        (r#"ancestor::(a|b)[1]"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"path","a":[{"h":"filter","a":[{"h":"call","ns":"","uri":"http://www.w3.org/2005/xpath-functions","name":"reverse","a":[{"h":"union","a":[{"h":"ancestor","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"ancestor","a":[{"h":"name","a":["b"],"uri":""}]}]}]},{"h":"integer","a":[1]}]},{"h":"context-item","a":[]}]}"#),
        (r#"child::(a|b)[1]"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"filter","a":[{"h":"union","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"child","a":[{"h":"name","a":["b"],"uri":""}]}]},{"h":"integer","a":[1]}]}"#),
        (r#"descendant::(a|text())"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"union","a":[{"h":"descendant","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"descendant","a":[{"h":"kind-test","a":[{"h":"text","a":[]}]}]}]}"#),
        (r#"child::(a|*)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"union","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"child","a":[{"h":"wildcard","a":[]}]}]}"#),
        (r#"child::(a|p:b|Q{u}c)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"union","a":[{"h":"union","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"child","a":[{"h":"qname","a":["p","b"],"unbound":true,"prefix":"p"}]}]},{"h":"child","a":[{"h":"qname","a":["","c"],"uri":"u"}]}]}"#),
        (r#"self::(a|b)/c"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"path","a":[{"h":"union","a":[{"h":"self","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"self","a":[{"h":"name","a":["b"],"uri":""}]}]},{"h":"child","a":[{"h":"name","a":["c"],"uri":""}]}]}"#),
        (r#"child::(a|b|c)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"union","a":[{"h":"union","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"child","a":[{"h":"name","a":["b"],"uri":""}]}]},{"h":"child","a":[{"h":"name","a":["c"],"uri":""}]}]}"#),
        (r#"child::()"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"child::(1)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"@(a|b)[1]"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"filter","a":[{"h":"union","a":[{"h":"attribute","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"attribute","a":[{"h":"name","a":["b"],"uri":""}]}]},{"h":"integer","a":[1]}]}"#),
        (r#"child::(a|jnode())"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"union","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"child","a":[{"h":"jnode-type","a":[{"h":"*","a":[]},{"h":"empty-sequence","a":[]}]}]}]}"#),
        (r#"(a|b)"#, r#"{"h":"union","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"child","a":[{"h":"name","a":["b"],"uri":""}]}]}"#, r#"{"h":"union","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"child","a":[{"h":"name","a":["b"],"uri":""}]}]}"#),
        (r#"ancestor::(a)[1]"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"ancestor","a":[{"h":"name","a":["a"],"uri":""},{"h":"integer","a":[1]}]}"#),
        (r#"parent::(a|b)[2]"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"path","a":[{"h":"filter","a":[{"h":"call","ns":"","uri":"http://www.w3.org/2005/xpath-functions","name":"reverse","a":[{"h":"union","a":[{"h":"parent","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"parent","a":[{"h":"name","a":["b"],"uri":""}]}]}]},{"h":"integer","a":[2]}]},{"h":"context-item","a":[]}]}"#),
        (r#"item::(a|b)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"union","a":[{"h":"item","a":[{"h":"literal","a":["a"]}]},{"h":"item","a":[{"h":"literal","a":["b"]}]}]}"#),
        (r#"following-or-self::(a|b)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"union","a":[{"h":"union","a":[{"h":"union","a":[{"h":"self","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"following","a":[{"h":"name","a":["a"],"uri":""}]}]},{"h":"self","a":[{"h":"name","a":["b"],"uri":""}]}]},{"h":"following","a":[{"h":"name","a":["b"],"uri":""}]}]}"#),
    ]);
}

/// D: under 4.0 after an axis or `@' a dynamic node test `{E}'
/// (DYNAMIC-NODE-TEST); under 3.1 XPST0003.
#[test]
fn a_dynamic_node_test_under_4_0() {
    check(&[
        (r#"child::{1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"child","a":[{"h":"dynamic-node-test","a":[{"h":"integer","a":[1]}]}]}"#),
        (r#"child::{}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"child","a":[{"h":"dynamic-node-test","a":[{"h":"sequence","a":[]}]}]}"#),
        (r#"@{'a'}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"attribute","a":[{"h":"dynamic-node-test","a":[{"h":"literal","a":["a"]}]}]}"#),
        (r#"@{}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"attribute","a":[{"h":"dynamic-node-test","a":[{"h":"sequence","a":[]}]}]}"#),
        (r#"$x/child::{'a', 'b'}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"child","a":[{"h":"dynamic-node-test","a":[{"h":"sequence","a":[{"h":"literal","a":["a"]},{"h":"literal","a":["b"]}]}]}]}]}"#),
        (r#"child::{1}[1]"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"child","a":[{"h":"dynamic-node-test","a":[{"h":"integer","a":[1]}]},{"h":"integer","a":[1]}]}"#),
        (r#"ancestor::{1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"ancestor","a":[{"h":"dynamic-node-test","a":[{"h":"integer","a":[1]}]}]}"#),
        (r#"child::{1}/b"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"path","a":[{"h":"child","a":[{"h":"dynamic-node-test","a":[{"h":"integer","a":[1]}]}]},{"h":"child","a":[{"h":"name","a":["b"],"uri":""}]}]}"#),
        (r#"item::{}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"item","a":[{"h":"dynamic-node-test","a":[{"h":"sequence","a":[]}]}]}"#),
        (r#"item::{1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"item","a":[{"h":"dynamic-node-test","a":[{"h":"integer","a":[1]}]}]}"#),
        (r#"self::{1 + 1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"self","a":[{"h":"dynamic-node-test","a":[{"h":"+","a":[{"h":"integer","a":[1]},{"h":"integer","a":[1]}]}]}]}"#),
        (r#"following-or-self::{1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"union","a":[{"h":"self","a":[{"h":"dynamic-node-test","a":[{"h":"integer","a":[1]}]}]},{"h":"following","a":[{"h":"dynamic-node-test","a":[{"h":"integer","a":[1]}]}]}]}"#),
    ]);
}

/// N: under 4.0 hexadecimal and binary integer literals
/// (RADIX-INTEGER-LITERAL-VALUE) and underscores in a numeric literal
/// (NUMERIC-LITERAL-DIGITS); under 3.1 XPST0003.
#[test]
fn radix_and_underscored_literals_under_4_0() {
    check(&[
        (r#"0x10"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"integer","a":[16]}"#),
        (r#"0xFF_FF"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"integer","a":[65535]}"#),
        (r#"0b101"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"integer","a":[5]}"#),
        (r#"0b1_0"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"integer","a":[2]}"#),
        (r#"0x"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"0x1g"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"0xg"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"1_000"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"integer","a":[1000]}"#),
        (r#"1_000.5"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"decimal","a":["1000.5"]}"#),
        (r#"1_0e1_0"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"number","a":[1.0e11]}"#),
        (r#".5_5"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"decimal","a":["0.55"]}"#),
        (r#"1__0"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"integer","a":[10]}"#),
        (r#"1_"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"-0x10"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"neg","a":[{"h":"integer","a":[16]}]}"#),
        (r#"0x10 + 1"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"+","a":[{"h":"integer","a":[16]},{"h":"integer","a":[1]}]}"#),
        (r#"f#0x0"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"0x1_"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"0xffffffffffffffffffffffff"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"integer","a":[79228162514264337593543950335]}"#),
        (r#"1_000 idiv 1"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"idiv","a":[{"h":"integer","a":[1000]},{"h":"integer","a":[1]}]}"#),
        (r#"0b2"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"0B1"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"$x/jnode(0x10)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"child","a":[{"h":"jnode-type","a":[{"h":"key","a":[{"h":"integer","a":[16]}]},{"h":"empty-sequence","a":[]}]}]}]}"#),
        (r#"$x/jnode(1_000)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"child","a":[{"h":"jnode-type","a":[{"h":"key","a":[{"h":"integer","a":[1000]}]},{"h":"empty-sequence","a":[]}]}]}]}"#),
        (r#"$x/jnode(-0x10)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"child","a":[{"h":"jnode-type","a":[{"h":"key","a":[{"h":"integer","a":[-16]}]},{"h":"empty-sequence","a":[]}]}]}]}"#),
        (r#"$x/jnode(-1_0)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"path","a":[{"h":"variable","a":["x"]},{"h":"child","a":[{"h":"jnode-type","a":[{"h":"key","a":[{"h":"integer","a":[-10]}]},{"h":"empty-sequence","a":[]}]}]}]}"#),
        (r#"/0x10"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"path","a":[{"h":"root","a":[{"h":"node","a":[]}]},{"h":"integer","a":[16]}]}"#),
    ]);
}

/// T: under 4.0 an arrow's target may be a named function reference, an
/// inline function, a map or an array constructor, called dynamically
/// (arrow-function-item); under 3.1 XPST0003.
#[test]
fn an_arrow_to_a_function_item_under_4_0() {
    check(&[
        (r#"1 => fn($a) {$a}()"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"filter","a":[{"h":"inline-fn","a":[[{"h":"fn-param","a":["a",{"h":"empty-sequence","a":[]}]}],{"h":"empty-sequence","a":[]},{"h":"variable","a":["a"]}]},{"h":"dynamic-call","a":[{"h":"integer","a":[1]}]}]}"#),
        (r#"1 => f#1()"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"filter","a":[{"h":"named-fn-ref","a":[{"h":"literal","a":["f"]},{"h":"integer","a":[1]}],"name":"f","uri":"http://www.w3.org/2005/xpath-functions"},{"h":"dynamic-call","a":[{"h":"integer","a":[1]}]}]}"#),
        (r#"1 => function($a) {$a}()"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"filter","a":[{"h":"inline-fn","a":[[{"h":"fn-param","a":["a",{"h":"empty-sequence","a":[]}]}],{"h":"empty-sequence","a":[]},{"h":"variable","a":["a"]}]},{"h":"dynamic-call","a":[{"h":"integer","a":[1]}]}]}"#),
        (r#"1 => fn {.}()"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"filter","a":[{"h":"inline-fn","a":[[{"h":"fn-param","a":["Q{urn:cl-xml-vocabularies:implicit}value",{"h":"empty-sequence","a":[]}]}],{"h":"empty-sequence","a":[]},{"h":"pipeline","a":[{"h":"variable","a":["Q{urn:cl-xml-vocabularies:implicit}value"]},{"h":"context-item","a":[]}]}]},{"h":"dynamic-call","a":[{"h":"integer","a":[1]}]}]}"#),
        (r#"1 => map {1: 2}(1)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"filter","a":[{"h":"map-ctor","a":[{"h":"map-entry","a":[{"h":"integer","a":[1]},{"h":"integer","a":[2]}]}]},{"h":"dynamic-call","a":[{"h":"integer","a":[1]},{"h":"integer","a":[1]}]}]}"#),
        (r#"1 => [1, 2](1)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"filter","a":[{"h":"square-array","a":[{"h":"integer","a":[1]},{"h":"integer","a":[2]}]},{"h":"dynamic-call","a":[{"h":"integer","a":[1]},{"h":"integer","a":[1]}]}]}"#),
        (r#"1 => array {1}(1)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"filter","a":[{"h":"curly-array","a":[{"h":"integer","a":[1]}]},{"h":"dynamic-call","a":[{"h":"integer","a":[1]},{"h":"integer","a":[1]}]}]}"#),
        (r#"1 => f#1(?)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"filter","a":[{"h":"named-fn-ref","a":[{"h":"literal","a":["f"]},{"h":"integer","a":[1]}],"name":"f","uri":"http://www.w3.org/2005/xpath-functions"},{"h":"dynamic-call","a":[{"h":"integer","a":[1]},{"h":"placeholder","a":[]}]}]}"#),
        (r#"1 => fn($a) {$a}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
    ]);
}

/// K: under 4.0 a map type's key may be written as an ItemType, XPST0152
/// unless it is a generalized atomic type (TYPED-MAP-TYPE); under 3.1
/// XPST0003.
#[test]
fn a_map_type_keyed_by_an_item_type_under_4_0() {
    check(&[
        (r#"$x instance of map(enum('a'), item())"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"map-test","a":[{"h":"enum-type","a":[{"h":"literal","a":["a"]}]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]}]}]}]}]}"#),
        (r#"$x instance of map((xs:string), item())"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"map-test","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["string"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]}]}]}]}]}"#),
        (r#"$x instance of map(item(), item())"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0152"]}"#),
        (r#"$x instance of map(enum('a', 'b'), xs:integer)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"map-test","a":[{"h":"enum-type","a":[{"h":"literal","a":["a"]},{"h":"literal","a":["b"]}]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"}]}]}]}]}"#),
        (r#"$x instance of map(node(), item())"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0152"]}"#),
        (r#"$x instance of map(record(a), item())"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0152"]}"#),
        (r#"$x instance of map(enum('a'), item())*"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"map-test","a":[{"h":"enum-type","a":[{"h":"literal","a":["a"]}]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]}]}]},{"h":"*","a":[]}]}]}"#),
        (r#"$x instance of map((enum('a')), item())"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"map-test","a":[{"h":"enum-type","a":[{"h":"literal","a":["a"]}]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]}]}]}]}]}"#),
    ]);
}
