//! cl plan-0230's B7 and N1 in this parser (cl plan-0311, decision 440):
//! under XPath 4.0 the engine's src/parser reads the draft's reserved
//! function names before `#' and `(', a call of `empty-sequence', and the
//! computed text and comment constructors; under 3.1 nothing changed.
//! These are cells of cl plan-0230's census, each with the engine's own
//! wire under each generation (PARSE-XPATH and the exporter's IR->JSON at
//! cl 5d1f1a6c, XPath's static context), one test a repair and one for
//! what cl plan-0230 kept. cl plan-0311/s1-cells.txt has the census: 209
//! B7 and N1 cells parted under 4.0 at aa8dd24, 0 after.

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

/// The 4.0 list is the engine's +XPATH-40-RESERVED-FUNCTION-NAMES+ (the
/// draft's #id-reserved-fn-names, in its order): A.3's less
/// `empty-sequence', with xnode, enum, fn, jnode, record and type.
#[test]
fn the_4_0_list_is_the_engines() {
    use weft_xpath_parse::lex::reserved_function_names;
    let a4 = ["attribute", "comment", "document-node", "element", "namespace-node", "node", "processing-instruction", "schema-attribute", "schema-element", "text", "xnode", "array", "enum", "fn", "function", "if", "item", "jnode", "map", "record", "switch", "type", "typeswitch"];
    let a3 = ["array", "attribute", "comment", "document-node", "element", "empty-sequence", "function", "if", "item", "map", "namespace-node", "node", "processing-instruction", "schema-attribute", "schema-element", "switch", "text", "typeswitch"];
    assert_eq!(reserved_function_names(Generation::Xpath40), a4);
    assert_eq!(reserved_function_names(Generation::Xpath31), a3);
}

/// L, before `#': the reserved function names are the generation's
/// (XPATH-RESERVED-FUNCTION-NAMES) — under 4.0 `fn#N' and the five names
/// the draft adds are XPST0003 and `empty-sequence#N' a named-fn-ref; under
/// 3.1 as before.
#[test]
fn the_hash_rule_reads_the_generations_reserved_names() {
    check(&[
        (r#"fn#0"#, r#"{"h":"named-fn-ref","a":[{"h":"literal","a":["fn"]},{"h":"integer","a":[0]}],"name":"fn","uri":"http://www.w3.org/2005/xpath-functions"}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"fn#1"#, r#"{"h":"named-fn-ref","a":[{"h":"literal","a":["fn"]},{"h":"integer","a":[1]}],"name":"fn","uri":"http://www.w3.org/2005/xpath-functions"}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"1 + fn#0"#, r#"{"h":"+","a":[{"h":"integer","a":[1]},{"h":"named-fn-ref","a":[{"h":"literal","a":["fn"]},{"h":"integer","a":[0]}],"name":"fn","uri":"http://www.w3.org/2005/xpath-functions"}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"a[fn#1]"#, r#"{"h":"child","a":[{"h":"name","a":["a"],"uri":""},{"h":"named-fn-ref","a":[{"h":"literal","a":["fn"]},{"h":"integer","a":[1]}],"name":"fn","uri":"http://www.w3.org/2005/xpath-functions"}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"type#0"#, r#"{"h":"named-fn-ref","a":[{"h":"literal","a":["type"]},{"h":"integer","a":[0]}],"name":"type","uri":"http://www.w3.org/2005/xpath-functions"}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"enum#0"#, r#"{"h":"named-fn-ref","a":[{"h":"literal","a":["enum"]},{"h":"integer","a":[0]}],"name":"enum","uri":"http://www.w3.org/2005/xpath-functions"}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"record#0"#, r#"{"h":"named-fn-ref","a":[{"h":"literal","a":["record"]},{"h":"integer","a":[0]}],"name":"record","uri":"http://www.w3.org/2005/xpath-functions"}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"jnode#0"#, r#"{"h":"named-fn-ref","a":[{"h":"literal","a":["jnode"]},{"h":"integer","a":[0]}],"name":"jnode","uri":"http://www.w3.org/2005/xpath-functions"}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"xnode#0"#, r#"{"h":"named-fn-ref","a":[{"h":"literal","a":["xnode"]},{"h":"integer","a":[0]}],"name":"xnode","uri":"http://www.w3.org/2005/xpath-functions"}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"empty-sequence#0"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"named-fn-ref","a":[{"h":"literal","a":["empty-sequence"]},{"h":"integer","a":[0]}],"name":"empty-sequence","uri":"http://www.w3.org/2005/xpath-functions"}"#),
        (r#"empty-sequence#1"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"named-fn-ref","a":[{"h":"literal","a":["empty-sequence"]},{"h":"integer","a":[1]}],"name":"empty-sequence","uri":"http://www.w3.org/2005/xpath-functions"}"#),
        (r#"f(empty-sequence#1)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"f","a":[{"h":"named-fn-ref","a":[{"h":"literal","a":["empty-sequence"]},{"h":"integer","a":[1]}],"name":"empty-sequence","uri":"http://www.w3.org/2005/xpath-functions"}]}"#),
        (r#"fn:fn#0"#, r#"{"h":"named-fn-ref","a":[{"h":"qfunc","a":[{"h":"literal","a":["fn"]},{"h":"literal","a":["fn"]}]},{"h":"integer","a":[0]}],"name":"fn","uri":"http://www.w3.org/2005/xpath-functions"}"#, r#"{"h":"named-fn-ref","a":[{"h":"qfunc","a":[{"h":"literal","a":["fn"]},{"h":"literal","a":["fn"]}]},{"h":"integer","a":[0]}],"name":"fn","uri":"http://www.w3.org/2005/xpath-functions"}"#),
        (r#"Q{u}fn#0"#, r#"{"h":"named-fn-ref","a":[{"h":"qfunc","a":[{"h":"uri","a":[{"h":"literal","a":["u"]}]},{"h":"literal","a":["fn"]}]},{"h":"integer","a":[0]}],"name":"fn","uri":"u"}"#, r#"{"h":"named-fn-ref","a":[{"h":"qfunc","a":[{"h":"uri","a":[{"h":"literal","a":["u"]}]},{"h":"literal","a":["fn"]}]},{"h":"integer","a":[0]}],"name":"fn","uri":"u"}"#),
        (r#"item#0"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"if#0"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"map#0"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"function#0"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
    ]);
}

/// L, before `(': what the kind-test, constructor and keyword rules leave
/// of the generation's reserved names is no call — under 4.0 `type(',
/// `fn(', `enum(', `record(' as `switch(' (the engine refuses them by its
/// 4.0 keyword rules or its list); under 3.1 a call as before.
#[test]
fn the_paren_rule_reads_the_generations_reserved_names() {
    check(&[
        (r#"type(1)"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"type","a":[{"h":"integer","a":[1]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"type()"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"type","a":[]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"1 => type(1)"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"type","a":[{"h":"integer","a":[1]},{"h":"integer","a":[1]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"fn(1)"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"fn","a":[{"h":"integer","a":[1]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"fn()"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"fn","a":[]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"1 + fn (1)"#, r#"{"h":"+","a":[{"h":"integer","a":[1]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"fn","a":[{"h":"integer","a":[1]}]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"enum(1)"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"enum","a":[{"h":"integer","a":[1]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"record(1)"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"record","a":[{"h":"integer","a":[1]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"switch(1)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"typeswitch(1)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"a if(1)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
    ]);
}

/// C: the empty-sequence token in primary position is a static call
/// (EMPTY-SEQUENCE-CALL), refused but under 4.0; wherever a SequenceType
/// stands it is the type, under both.
#[test]
fn empty_sequence_names_a_call_under_4_0() {
    check(&[
        (r#"empty-sequence()"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"empty-sequence","a":[]}"#),
        (r#"empty-sequence(1)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"empty-sequence","a":[{"h":"integer","a":[1]}]}"#),
        (r#"empty-sequence (1)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"empty-sequence","a":[{"h":"integer","a":[1]}]}"#),
        (r#"1 + empty-sequence(1)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"+","a":[{"h":"integer","a":[1]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"empty-sequence","a":[{"h":"integer","a":[1]}]}]}"#),
        (r#"a/empty-sequence(1)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"path","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"empty-sequence","a":[{"h":"integer","a":[1]}]}]}"#),
        (r#"/empty-sequence()"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"path","a":[{"h":"root","a":[{"h":"node","a":[]}]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"empty-sequence","a":[]}]}"#),
        (r#"empty-sequence(1, 2)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"empty-sequence","a":[{"h":"integer","a":[1]},{"h":"integer","a":[2]}]}"#),
        (r#"empty-sequence(?)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"empty-sequence","a":[{"h":"placeholder","a":[]}]}"#),
        (r#"fn:empty-sequence(1)"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"empty-sequence","a":[{"h":"integer","a":[1]}]}"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"empty-sequence","a":[{"h":"integer","a":[1]}]}"#),
        (r#"$x instance of empty-sequence()"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"empty-sequence","a":[]}]}]}]}"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"empty-sequence","a":[]}]}]}]}"#),
        (r#"$x treat as empty-sequence()"#, r#"{"h":"treat","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"empty-sequence","a":[]}]}]}]}"#, r#"{"h":"treat","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"empty-sequence","a":[]}]}]}]}"#),
        (r#"$x instance of empty-sequence()+"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"function($a as empty-sequence()) as empty-sequence() {$a}"#, r#"{"h":"inline-fn","a":[[{"h":"fn-param","a":["a",{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"empty-sequence","a":[]}]}]}]}],{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"empty-sequence","a":[]}]}]},{"h":"variable","a":["a"]}]}"#, r#"{"h":"inline-fn","a":[[{"h":"fn-param","a":["a",{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"empty-sequence","a":[]}]}]}]}],{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"empty-sequence","a":[]}]}]},{"h":"variable","a":["a"]}]}"#),
        (r#"$x instance of map(xs:string, empty-sequence())"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"map-test","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["string"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"empty-sequence","a":[]}]}]}]}]}]}"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"map-test","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["string"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"empty-sequence","a":[]}]}]}]}]}]}"#),
        (r#"$x instance of array(empty-sequence())"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"array-test","a":[{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"empty-sequence","a":[]}]}]}]}]}]}"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"array-test","a":[{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"empty-sequence","a":[]}]}]}]}]}]}"#),
        (r#"$x instance of function(empty-sequence()) as empty-sequence()"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"function-test","a":[[{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"empty-sequence","a":[]}]}]}],{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"empty-sequence","a":[]}]}]}]}]}]}"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"function-test","a":[[{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"empty-sequence","a":[]}]}]}],{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"empty-sequence","a":[]}]}]}]}]}]}"#),
        (r#"$x castable as empty-sequence()"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"$m?empty-sequence()"#, r#"{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"literal","a":["empty-sequence"]}]},{"h":"dynamic-call","a":[]}]}"#, r#"{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"literal","a":["empty-sequence"]}]},{"h":"dynamic-call","a":[]}]}"#),
        (r#"empty-sequence"#, r#"{"h":"child","a":[{"h":"name","a":["empty-sequence"],"uri":""}]}"#, r#"{"h":"child","a":[{"h":"name","a":["empty-sequence"],"uri":""}]}"#),
        (r#"empty-sequence/a"#, r#"{"h":"path","a":[{"h":"child","a":[{"h":"name","a":["empty-sequence"],"uri":""}]},{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]}]}"#, r#"{"h":"path","a":[{"h":"child","a":[{"h":"name","a":["empty-sequence"],"uri":""}]},{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]}]}"#),
    ]);
}

/// N: `text' / `comment' before `{' where an operand starts are the
/// computed constructors (COMPUTED-NODE-CONSTRUCTOR), (:text E) / (:comment
/// E), refused but under 4.0; the kind tests and names beside them
/// unchanged.
#[test]
fn text_and_comment_construct_under_4_0() {
    check(&[
        (r#"text {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"text","a":[{"h":"integer","a":[1]}]}"#),
        (r#"text{}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"text","a":[{"h":"sequence","a":[]}]}"#),
        (r#"comment {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"comment","a":[{"h":"integer","a":[1]}]}"#),
        (r#"comment{}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"comment","a":[{"h":"sequence","a":[]}]}"#),
        (r#"a/text {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"path","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"text","a":[{"h":"integer","a":[1]}]}]}"#),
        (r#"1 + comment {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"+","a":[{"h":"integer","a":[1]},{"h":"comment","a":[{"h":"integer","a":[1]}]}]}"#),
        (r#"f(text{})"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"f","a":[{"h":"text","a":[{"h":"sequence","a":[]}]}]}"#),
        (r#"text {1, 2}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"text","a":[{"h":"sequence","a":[{"h":"integer","a":[1]},{"h":"integer","a":[2]}]}]}"#),
        (r#"comment {'x'}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"comment","a":[{"h":"literal","a":["x"]}]}"#),
        (r#"text {} || 'a'"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"string-concat","a":[{"h":"text","a":[{"h":"sequence","a":[]}]},{"h":"literal","a":["a"]}]}"#),
        (r#"(text {1}, comment {2})"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"sequence","a":[{"h":"text","a":[{"h":"integer","a":[1]}]},{"h":"comment","a":[{"h":"integer","a":[2]}]}]}"#),
        (r#"text { text {1} }"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"text","a":[{"h":"text","a":[{"h":"integer","a":[1]}]}]}"#),
        (r#"text {1}[1]"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"filter","a":[{"h":"text","a":[{"h":"integer","a":[1]}]},{"h":"integer","a":[1]}]}"#),
        (r#"a/comment {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"path","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"comment","a":[{"h":"integer","a":[1]}]}]}"#),
        (r#"text {1} instance of text()"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"instance-of","a":[{"h":"text","a":[{"h":"integer","a":[1]}]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"text","a":[]}]}]}]}"#),
        (r#"comment {1} ! string()"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"simple-map","a":[{"h":"comment","a":[{"h":"integer","a":[1]}]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"string","a":[]}]}"#),
        (r#"function($x) as text {1}"#, r#"{"h":"inline-fn","a":[[{"h":"fn-param","a":["x",{"h":"empty-sequence","a":[]}]}],{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":[""]},{"h":"literal","a":["text"]}],"uri":""}]},{"h":"integer","a":[1]}]}"#, r#"{"h":"inline-fn","a":[[{"h":"fn-param","a":["x",{"h":"empty-sequence","a":[]}]}],{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":[""]},{"h":"literal","a":["text"]}],"uri":""}]},{"h":"integer","a":[1]}]}"#),
        (r#"text()"#, r#"{"h":"child","a":[{"h":"kind-test","a":[{"h":"text","a":[]}]}]}"#, r#"{"h":"child","a":[{"h":"kind-test","a":[{"h":"text","a":[]}]}]}"#),
        (r#"comment()"#, r#"{"h":"child","a":[{"h":"kind-test","a":[{"h":"comment","a":[]}]}]}"#, r#"{"h":"child","a":[{"h":"kind-test","a":[{"h":"comment","a":[]}]}]}"#),
        (r#"a/text()"#, r#"{"h":"path","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"child","a":[{"h":"kind-test","a":[{"h":"text","a":[]}]}]}]}"#, r#"{"h":"path","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"child","a":[{"h":"kind-test","a":[{"h":"text","a":[]}]}]}]}"#),
        (r#"@text"#, r#"{"h":"attribute","a":[{"h":"name","a":["text"],"uri":""}]}"#, r#"{"h":"attribute","a":[{"h":"name","a":["text"],"uri":""}]}"#),
        (r#"child::text"#, r#"{"h":"child","a":[{"h":"name","a":["text"],"uri":""}]}"#, r#"{"h":"child","a":[{"h":"name","a":["text"],"uri":""}]}"#),
        (r#"a/text"#, r#"{"h":"path","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"child","a":[{"h":"name","a":["text"],"uri":""}]}]}"#, r#"{"h":"path","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"child","a":[{"h":"name","a":["text"],"uri":""}]}]}"#),
        (r#"text"#, r#"{"h":"child","a":[{"h":"name","a":["text"],"uri":""}]}"#, r#"{"h":"child","a":[{"h":"name","a":["text"],"uri":""}]}"#),
        (r#"comment"#, r#"{"h":"child","a":[{"h":"name","a":["comment"],"uri":""}]}"#, r#"{"h":"child","a":[{"h":"name","a":["comment"],"uri":""}]}"#),
        (r#"child::text {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"@text {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"$m?text {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"$x instance of text {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
    ]);
}

/// Unchanged by cl plan-0230, and so here until the engine changed them:
/// cl plan-0309 names an arrow's target as the generated grammar does
/// (under 3.1 any NCName before `(', under 4.0 any but the reserved
/// names) and reads the draft's other computed constructors under 4.0,
/// and cl plan-0325 re-pinned these cells to the engine's wire at cl
/// dc8f4c92 (tests/departures_0325.rs holds the rules).
#[test]
fn what_plan_0230_kept_is_kept() {
    check(&[
        (r#"1 => empty-sequence()"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"empty-sequence","a":[{"h":"integer","a":[1]}]}"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"empty-sequence","a":[{"h":"integer","a":[1]}]}"#),
        (r#"1 => empty-sequence(2)"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"empty-sequence","a":[{"h":"integer","a":[1]},{"h":"integer","a":[2]}]}"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"empty-sequence","a":[{"h":"integer","a":[1]},{"h":"integer","a":[2]}]}"#),
        (r#"1 => switch(1)"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"switch","a":[{"h":"integer","a":[1]},{"h":"integer","a":[1]}]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"document {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"document","a":[{"h":"content","a":[]},[{"h":"integer","a":[1]}]]}"#),
        (r#"element a {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"element {1}"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
    ]);
}
