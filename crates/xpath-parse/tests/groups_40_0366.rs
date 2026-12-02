//! cl plan-0366 (decision 609): the 4.0 productions this reader refused
//! on cl plan-0351's census extension (cl plan-0364's 26 cells), one group a
//! repair, in the decision's order. Each cell's 4.0 wire is src/parser's
//! (census-extension.json's "parser", re-exported at cl 0f253a78); under
//! 3.1 each stays the XPST0003 it was.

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

/// `otherwise' (spec:xpath-40#id-otherwise “Otherwise Expressions”): OtherwiseExpr ::=
/// StringConcatExpr ("otherwise" StringConcatExpr)*, between the
/// comparisons and `||', as the let and the conditional it is
/// (PARSER:OTHERWISE-EXPRESSION).
#[test]
fn an_otherwise_expression_is_read_under_4_0() {
    check(&[
        // delim-007
        (r#"1 otherwise 2"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"let","a":[[{"h":"binding","a":["Q{urn:cl-xml-vocabularies:implicit}value",{"h":"integer","a":[1]}]}],{"h":"if","a":[{"h":"call","ns":"","uri":"http://www.w3.org/2005/xpath-functions","name":"exists","a":[{"h":"variable","a":["Q{urn:cl-xml-vocabularies:implicit}value"]}]},{"h":"variable","a":["Q{urn:cl-xml-vocabularies:implicit}value"]},{"h":"integer","a":[2]}]}]}"#),
        // delim-008
        (r#"(1)otherwise(2)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"let","a":[[{"h":"binding","a":["Q{urn:cl-xml-vocabularies:implicit}value",{"h":"integer","a":[1]}]}],{"h":"if","a":[{"h":"call","ns":"","uri":"http://www.w3.org/2005/xpath-functions","name":"exists","a":[{"h":"variable","a":["Q{urn:cl-xml-vocabularies:implicit}value"]}]},{"h":"variable","a":["Q{urn:cl-xml-vocabularies:implicit}value"]},{"h":"integer","a":[2]}]}]}"#),
    ]);
}

/// `follows', `precedes' and `is-not' (spec:xpath-40#id-node-comparisons “GNode Comparisons”):
/// `precedes' and `follows' synonyms of `<<' and `>>', `is-not' a terminal
/// of its own (+OPERATOR-KEYWORDS-40+).
#[test]
fn the_4_0_node_comparison_keywords_are_read_under_4_0() {
    check(&[
        // delim-012
        (r#"$a follows $b"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"follows","a":[{"h":"variable","a":["a"]},{"h":"variable","a":["b"]}]}"#),
        // delim-013
        (r#"$a precedes $b"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"precedes","a":[{"h":"variable","a":["a"]},{"h":"variable","a":["b"]}]}"#),
        // delim-014
        (r#"$a is-not $b"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"is-not","a":[{"h":"variable","a":["a"]},{"h":"variable","a":["b"]}]}"#),
        // delim-015
        (r#"$a is-not$b"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"is-not","a":[{"h":"variable","a":["a"]},{"h":"variable","a":["b"]}]}"#),
    ]);
}

/// a cast to a choice of atomic types (spec:xpath-40#id-cast “Cast”,
/// CastTarget's ChoiceItemType; spec:xpath-40#id-choice-item-types “Choice Item Types”).
#[test]
fn a_cast_to_a_choice_type_is_read_under_4_0() {
    check(&[
        // choice-004
        (r#"$x cast as (xs:integer | xs:string)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"cast","a":[{"h":"variable","a":["x"]},{"h":"single-type","a":[{"h":"choice-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["string"]}],"uri":"http://www.w3.org/2001/XMLSchema"}]}]}]}"#),
    ]);
}

/// a type declaration on a let or for binding (spec:xpath-40#id-for-expressions
/// “For Expressions”, spec:xpath-40#id-let-expressions “Let Expressions”: VarNameAndType), written as
/// src/parser's wire writes a plain binding: the type is not on it.
#[test]
fn a_typed_let_or_for_binding_is_read_under_4_0() {
    check(&[
        // typedlet-001
        (r#"let $x as xs:integer := 1 return $x"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"let","a":[[{"h":"binding","a":["x",{"h":"integer","a":[1]}]}],{"h":"variable","a":["x"]}]}"#),
        // typedlet-002
        (r#"for $x as xs:integer in 1 return $x"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"integer","a":[1]}]}],{"h":"variable","a":["x"]}]}"#),
        // typedlet-003
        (r#"let $x as xs:integer* := (1, 2) return $x"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"let","a":[[{"h":"binding","a":["x",{"h":"sequence","a":[{"h":"integer","a":[1]},{"h":"integer","a":[2]}]}]}],{"h":"variable","a":["x"]}]}"#),
    ]);
}

/// a destructuring let (spec:xpath-40#id-let-expressions “Let Expressions”:
/// LetSequenceBinding, LetArrayBinding, LetMapBinding) as the implicit
/// variable and one binding a variable (PARSER:LET-DESTRUCTURING).
#[test]
fn a_destructuring_let_is_read_under_4_0() {
    check(&[
        // destr-001
        (r#"let $( $a, $b ) := (1, 2) return $a"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"let","a":[[{"h":"binding","a":["Q{urn:cl-xml-vocabularies:implicit}value",{"h":"sequence","a":[{"h":"integer","a":[1]},{"h":"integer","a":[2]}]}]},{"h":"binding","a":["a",{"h":"call","ns":"","uri":"http://www.w3.org/2005/xpath-functions","name":"items-at","a":[{"h":"variable","a":["Q{urn:cl-xml-vocabularies:implicit}value"]},{"h":"integer","a":[1]}]}]},{"h":"binding","a":["b",{"h":"call","ns":"","uri":"http://www.w3.org/2005/xpath-functions","name":"subsequence","a":[{"h":"variable","a":["Q{urn:cl-xml-vocabularies:implicit}value"]},{"h":"integer","a":[2]}]}]}],{"h":"variable","a":["a"]}]}"#),
        // destr-002
        (r#"let ${ $a, $b } := {'a': 1} return $a"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"let","a":[[{"h":"binding","a":["Q{urn:cl-xml-vocabularies:implicit}value",{"h":"map-ctor","a":[{"h":"map-entry","a":[{"h":"literal","a":["a"]},{"h":"integer","a":[1]}]}]}]},{"h":"binding","a":["a",{"h":"filter","a":[{"h":"variable","a":["Q{urn:cl-xml-vocabularies:implicit}value"]},{"h":"lookup-op","a":[{"h":"literal","a":["a"]}]}]}]},{"h":"binding","a":["b",{"h":"filter","a":[{"h":"variable","a":["Q{urn:cl-xml-vocabularies:implicit}value"]},{"h":"lookup-op","a":[{"h":"literal","a":["b"]}]}]}]}],{"h":"variable","a":["a"]}]}"#),
        // destr-003
        (r#"let $[ $a, $b ] := [1, 2] return $a"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"let","a":[[{"h":"binding","a":["Q{urn:cl-xml-vocabularies:implicit}value",{"h":"square-array","a":[{"h":"integer","a":[1]},{"h":"integer","a":[2]}]}]},{"h":"binding","a":["a",{"h":"call","ns":"","uri":"http://www.w3.org/2005/xpath-functions/array","name":"get","a":[{"h":"variable","a":["Q{urn:cl-xml-vocabularies:implicit}value"]},{"h":"integer","a":[1]}]}]},{"h":"binding","a":["b",{"h":"call","ns":"","uri":"http://www.w3.org/2005/xpath-functions/array","name":"get","a":[{"h":"variable","a":["Q{urn:cl-xml-vocabularies:implicit}value"]},{"h":"integer","a":[2]}]}]}],{"h":"variable","a":["a"]}]}"#),
    ]);
}

/// `×' (spec:xpath-40#id-arithmetic “Arithmetic Expressions”: `The operator
/// symbol × is a synonym of *').
#[test]
fn the_multiplication_sign_is_read_under_4_0() {
    check(&[
        // times-001
        (r#"2 × 3"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"*","a":[{"h":"integer","a":[2]},{"h":"integer","a":[3]}]}"#),
        // times-002
        (r#"2×3"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"*","a":[{"h":"integer","a":[2]},{"h":"integer","a":[3]}]}"#),
        // times-003
        (r#"$x × $y"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"*","a":[{"h":"variable","a":["x"]},{"h":"variable","a":["y"]}]}"#),
    ]);
}

/// document-node(NAME) (spec:xpath-40#node-types “Node Types”, the
/// DocumentNodeType production: a NameTestUnion inside it the element's).
#[test]
fn a_document_node_test_naming_its_element_is_read_under_4_0() {
    check(&[
        // docnode-001
        (r#"$x instance of document-node(a)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"document-node","a":[]}],"inner":{"h":"kind-test","a":[{"h":"element","a":[]}],"name":{"h":"qname","a":["","a"],"uri":""}}}]}]}"#),
        // docnode-002
        (r#"$x instance of document-node(*)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"document-node","a":[]}],"inner":{"h":"kind-test","a":[{"h":"element","a":[]}],"name":"*"}}]}]}"#),
    ]);
}

/// a string template (spec:xpath-40#id-string-templates “String Templates”) as the
/// concatenation of its fixed parts and each enclosed expression's
/// string-join with a space (PARSER:STRING-TEMPLATE).
#[test]
fn a_string_template_is_read_under_4_0() {
    check(&[
        // template-001
        (r#"`a{1}b`"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"string-concat","a":[{"h":"string-concat","a":[{"h":"literal","a":["a"]},{"h":"call","ns":"","uri":"http://www.w3.org/2005/xpath-functions","name":"string-join","a":[{"h":"integer","a":[1]},{"h":"literal","a":[" "]}]}]},{"h":"literal","a":["b"]}]}"#),
        // template-002
        (r#"`{1}`"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"call","ns":"","uri":"http://www.w3.org/2005/xpath-functions","name":"string-join","a":[{"h":"integer","a":[1]},{"h":"literal","a":[" "]}]}"#),
        // template-003
        (r#"``"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"literal","a":[""]}"#),
        // template-004
        (r#"`a{{b`"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"literal","a":["a{b"]}"#),
    ]);
}

/// `but with' (spec:xpath-40#id-with-expression, ButWithExpr): (:but-with RECORD CHANGES)
/// (PARSER:BUT-WITH-EXPRESSION).
#[test]
fn but_with_is_read_under_4_0() {
    check(&[
        // delim-002
        (r#"$a but with $b"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"but-with","a":[{"h":"variable","a":["a"]},{"h":"variable","a":["b"]}]}"#),
        // delim-003
        (r#"$a but with$b"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"but-with","a":[{"h":"variable","a":["a"]},{"h":"variable","a":["b"]}]}"#),
        // ctx334-006
        (r#"1 + ($a but with $b)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"+","a":[{"h":"integer","a":[1]},{"h":"but-with","a":[{"h":"variable","a":["a"]},{"h":"variable","a":["b"]}]}]}"#),
        // ctx334-007
        (r#"f($a but with $b)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"f","a":[{"h":"but-with","a":[{"h":"variable","a":["a"]},{"h":"variable","a":["b"]}]}]}"#),
    ]);
}
