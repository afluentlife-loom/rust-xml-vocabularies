//! cl plan-0222's R1 in this parser (cl plan-0241, decision 408): the
//! engine's src/parser since cl plan-0222 reads a NamedFunctionRef's arity
//! as an IntegerLiteral and its fixup lexer decides six more keyword
//! classes from the context the grammar gives them (A, B1-B6). The QT3
//! corpus holds only B4's `?()' (parity.rs, from_text.rs); these are cells
//! of cl plan-0222's census, each with the engine's own wire (PARSE-XPATH
//! under 3.1 and the exporter's IR->JSON at cl 54f01817, XPath's static
//! context), one test a class, and the cells cl plan-0222 left as they
//! were. cl plan-0241/s1-cells.txt has the whole census: 1,205 cells
//! parted at 3e7f04f, 0 after.

use weft_xpath_parse::{statics, wire};

fn check(cells: &[(&str, &str)]) {
    let st = statics(&[], "");
    for (text, engine) in cells {
        let ours = wire(text, &st).unwrap_or_else(|u| panic!("{text}: untranslatable {u:?}"));
        let theirs = xpath_ir::json::parse(engine).unwrap();
        assert_eq!(ours.to_text(), theirs.to_text(), "{text}");
    }
}

/// A: a NamedFunctionRef's arity is an IntegerLiteral — a decimal or double
/// one XPST0003 (NAMED-FUNCTION-REF-ARITY), an integer one read as before,
/// a signed one refused as before.
#[test]
fn a_named_function_references_arity_is_an_integer_literal() {
    check(&[
        (r#"f#1.5"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"f#1e0"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"f#1.0"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"f#.5"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"fn:dateTime#1e22"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"Q{u}f#1.5"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"p:f#1e0"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        (r#"f#1"#, r#"{"h":"named-fn-ref","a":[{"h":"literal","a":["f"]},{"h":"integer","a":[1]}],"name":"f","uri":"http://www.w3.org/2005/xpath-functions"}"#),
        (r#"f#01"#, r#"{"h":"named-fn-ref","a":[{"h":"literal","a":["f"]},{"h":"integer","a":[1]}],"name":"f","uri":"http://www.w3.org/2005/xpath-functions"}"#),
        (r#"f#-1"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
    ]);
}

/// B1: `for', `let', `some', `every' a keyword only before `$', `if' only
/// before `(', never after `?' (CLAUSE-KEYWORD-OPENS-P); elsewhere a name —
/// a call, a reference, a NameTest.
#[test]
fn a_clause_keyword_opens_only_before_its_productions_next_token() {
    check(&[
        (r#"for()"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"for","a":[]}"#),
        (r#"let()"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"let","a":[]}"#),
        (r#"for(1)"#, r#"{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"for","a":[{"h":"integer","a":[1]}]}"#),
        (r#"for#0"#, r#"{"h":"named-fn-ref","a":[{"h":"literal","a":["for"]},{"h":"integer","a":[0]}],"name":"for","uri":"http://www.w3.org/2005/xpath-functions"}"#),
        (r#"let * 2"#, r#"{"h":"*","a":[{"h":"child","a":[{"h":"name","a":["let"],"uri":""}]},{"h":"integer","a":[2]}]}"#),
        (r#"if * 2"#, r#"{"h":"*","a":[{"h":"child","a":[{"h":"name","a":["if"],"uri":""}]},{"h":"integer","a":[2]}]}"#),
        (r#"some * 2"#, r#"{"h":"*","a":[{"h":"child","a":[{"h":"name","a":["some"],"uri":""}]},{"h":"integer","a":[2]}]}"#),
        (r#"let[1]"#, r#"{"h":"child","a":[{"h":"name","a":["let"],"uri":""},{"h":"integer","a":[1]}]}"#),
        (r#"for!a"#, r#"{"h":"simple-map","a":[{"h":"child","a":[{"h":"name","a":["for"],"uri":""}]},{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]}]}"#),
        (r#"1 + let()"#, r#"{"h":"+","a":[{"h":"integer","a":[1]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"let","a":[]}]}"#),
        (r#"$x instance of for?"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":[""]},{"h":"literal","a":["for"]}],"uri":""},{"h":"?","a":[]}]}]}"#),
        (r#"let $x := 1 return $x"#, r#"{"h":"let","a":[[{"h":"binding","a":["x",{"h":"integer","a":[1]}]}],{"h":"variable","a":["x"]}]}"#),
        (r#"for $x in 1 return $x"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"integer","a":[1]}]}],{"h":"variable","a":["x"]}]}"#),
        (r#"if (1) then 2 else 3"#, r#"{"h":"if","a":[{"h":"integer","a":[1]},{"h":"integer","a":[2]},{"h":"integer","a":[3]}]}"#),
        (r#"some $x in 1 satisfies $x"#, r#"{"h":"some","a":[[{"h":"binding","a":["x",{"h":"integer","a":[1]}]}],{"h":"variable","a":["x"]}]}"#),
    ]);
}

/// B2: no continuation keyword where a type's EQName must stand, after `as'
/// or `instance of'.
#[test]
fn no_continuation_keyword_where_a_type_name_stands() {
    check(&[
        (r#"$x instance of return?"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":[""]},{"h":"literal","a":["return"]}],"uri":""},{"h":"?","a":[]}]}]}"#),
        (r#"$x instance of return*"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":[""]},{"h":"literal","a":["return"]}],"uri":""},{"h":"*","a":[]}]}]}"#),
        (r#"$x cast as of?"#, r#"{"h":"cast","a":[{"h":"variable","a":["x"]},{"h":"single-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":[""]},{"h":"literal","a":["of"]}],"uri":""},{"h":"optional","a":[]}]}]}"#),
        (r#"$x treat as in"#, r#"{"h":"treat","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":[""]},{"h":"literal","a":["in"]}],"uri":""}]}]}"#),
        (r#"$x cast as in?"#, r#"{"h":"cast","a":[{"h":"variable","a":["x"]},{"h":"single-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":[""]},{"h":"literal","a":["in"]}],"uri":""},{"h":"optional","a":[]}]}]}"#),
    ]);
}

/// B3: after `+', `*' or `?' a continuation keyword only when that token is
/// an occurrence indicator; the residue (after `)' or a name), refused here
/// as by the engine until cl plan-0361's 591 there and cl plan-0368's 615
/// here, now read as src/parser reads it (its wire under :3.1 at cl
/// plan-0368's base): a call.
#[test]
fn after_an_operator_a_continuation_keyword_is_a_name() {
    check(&[
        (r#"1 + return()"#, r#"{"h":"+","a":[{"h":"integer","a":[1]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"return","a":[]}]}"#),
        (r#"1 * as()"#, r#"{"h":"*","a":[{"h":"integer","a":[1]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"as","a":[]}]}"#),
        (r#"1 + of/a"#, r#"{"h":"+","a":[{"h":"integer","a":[1]},{"h":"path","a":[{"h":"child","a":[{"h":"name","a":["of"],"uri":""}]},{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]}]}]}"#),
        (r#"$m?as()"#, r#"{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"literal","a":["as"]}]},{"h":"dynamic-call","a":[]}]}"#),
        (r#"$a[1] * of"#, r#"{"h":"*","a":[{"h":"filter","a":[{"h":"variable","a":["a"]},{"h":"integer","a":[1]}]},{"h":"child","a":[{"h":"name","a":["of"],"uri":""}]}]}"#),
        (r#"1 + then(1)"#, r#"{"h":"+","a":[{"h":"integer","a":[1]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"then","a":[{"h":"integer","a":[1]}]}]}"#),
        (r#"$m? return(1)"#, r#"{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"literal","a":["return"]}]},{"h":"dynamic-call","a":[{"h":"integer","a":[1]}]}]}"#),
        (r#"$m?* + return(1)"#, r#"{"h":"+","a":[{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"return","a":[{"h":"integer","a":[1]}]}]}"#),
        (r#"for $y in $z treat as a? return (1)"#, r#"{"h":"for","a":[[{"h":"binding","a":["y",{"h":"treat","a":[{"h":"variable","a":["z"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":[""]},{"h":"literal","a":["a"]}],"uri":""},{"h":"?","a":[]}]}]}]}],{"h":"integer","a":[1]}]}"#),
        (r#"for $y in $z treat as item()+ return (1)"#, r#"{"h":"for","a":[[{"h":"binding","a":["y",{"h":"treat","a":[{"h":"variable","a":["z"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"+","a":[]}]}]}]}],{"h":"integer","a":[1]}]}"#),
        (r#"some $x in $m?* satisfies $x"#, r#"{"h":"some","a":[[{"h":"binding","a":["x",{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]}]}],{"h":"variable","a":["x"]}]}"#),
        (r#"for $w in $j?* return $w"#, r#"{"h":"for","a":[[{"h":"binding","a":["w",{"h":"filter","a":[{"h":"variable","a":["j"]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]}]}],{"h":"variable","a":["w"]}]}"#),
        (r#"if ($z instance of xs:integer?) then 1 else 2"#, r#"{"h":"if","a":[{"h":"instance-of","a":[{"h":"variable","a":["z"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"?","a":[]}]}]},{"h":"integer","a":[1]},{"h":"integer","a":[2]}]}"#),
        (r#"a + return(1)"#, r#"{"h":"+","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"return","a":[{"h":"integer","a":[1]}]}]}"#),
        (r#"(1) + return(1)"#, r#"{"h":"+","a":[{"h":"integer","a":[1]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"return","a":[{"h":"integer","a":[1]}]}]}"#),
        (r#"(1)?return(1)"#, r#"{"h":"filter","a":[{"h":"integer","a":[1]},{"h":"lookup-op","a":[{"h":"literal","a":["return"]}]},{"h":"dynamic-call","a":[{"h":"integer","a":[1]}]}]}"#),
    ]);
}

/// B4: `?()', the lookup of the empty parenthesized expression, the IR of
/// `?(())'.
#[test]
fn the_empty_parenthesized_key_is_a_lookup() {
    check(&[
        (r#"?()"#, r#"{"h":"filter","a":[{"h":"context-item","a":[]},{"h":"lookup-op","a":[{"h":"paren","a":[{"h":"sequence","a":[]}]}]}]}"#),
        (r#"$m?()"#, r#"{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"paren","a":[{"h":"sequence","a":[]}]}]}]}"#),
        (r#"[1]?()"#, r#"{"h":"filter","a":[{"h":"square-array","a":[{"h":"integer","a":[1]}]},{"h":"lookup-op","a":[{"h":"paren","a":[{"h":"sequence","a":[]}]}]}]}"#),
        (r#"map{}?()"#, r#"{"h":"filter","a":[{"h":"map-ctor","a":[]},{"h":"lookup-op","a":[{"h":"paren","a":[{"h":"sequence","a":[]}]}]}]}"#),
        (r#"[]?()"#, r#"{"h":"filter","a":[{"h":"square-array","a":[]},{"h":"lookup-op","a":[{"h":"paren","a":[{"h":"sequence","a":[]}]}]}]}"#),
        (r#"$m?for?()"#, r#"{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"literal","a":["for"]}]},{"h":"lookup-op","a":[{"h":"paren","a":[{"h":"sequence","a":[]}]}]}]}"#),
        (r#"let $x := 1 return ?()"#, r#"{"h":"let","a":[[{"h":"binding","a":["x",{"h":"integer","a":[1]}]}],{"h":"filter","a":[{"h":"context-item","a":[]},{"h":"lookup-op","a":[{"h":"paren","a":[{"h":"sequence","a":[]}]}]}]}]}"#),
    ]);
}

/// B5: `Q{u}a' and `Q{u}*' end an operand, so an operator keyword after
/// them is the operator.
#[test]
fn a_uri_qualified_name_ends_an_operand() {
    check(&[
        (r#"Q{u}a div 2"#, r#"{"h":"div","a":[{"h":"child","a":[{"h":"qname","a":["","a"],"uri":"u"}]},{"h":"integer","a":[2]}]}"#),
        (r#"Q{u}* and 1"#, r#"{"h":"and","a":[{"h":"child","a":[{"h":"ns-wildcard","a":[""],"uri":"u"}]},{"h":"integer","a":[1]}]}"#),
        (r#"Q{u}a eq 1"#, r#"{"h":"eq","a":[{"h":"child","a":[{"h":"qname","a":["","a"],"uri":"u"}]},{"h":"integer","a":[1]}]}"#),
        (r#"Q{u}a union b"#, r#"{"h":"union","a":[{"h":"child","a":[{"h":"qname","a":["","a"],"uri":"u"}]},{"h":"child","a":[{"h":"name","a":["b"],"uri":""}]}]}"#),
        (r#"Q{u}a to 3"#, r#"{"h":"to","a":[{"h":"child","a":[{"h":"qname","a":["","a"],"uri":"u"}]},{"h":"integer","a":[3]}]}"#),
        (r#"Q{u}a[1] div 2"#, r#"{"h":"div","a":[{"h":"child","a":[{"h":"qname","a":["","a"],"uri":"u"},{"h":"integer","a":[1]}]},{"h":"integer","a":[2]}]}"#),
    ]);
}

/// B6: after `?' an NCName before `(' is a lookup key and a dynamic call,
/// before the kind-test, constructor and reserved-name rules.
#[test]
fn a_lookup_key_before_a_paren_is_a_key() {
    check(&[
        (r#"$m?element()"#, r#"{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"literal","a":["element"]}]},{"h":"dynamic-call","a":[]}]}"#),
        (r#"$m?map(1)"#, r#"{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"literal","a":["map"]}]},{"h":"dynamic-call","a":[{"h":"integer","a":[1]}]}]}"#),
        (r#"$m?switch()"#, r#"{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"literal","a":["switch"]}]},{"h":"dynamic-call","a":[]}]}"#),
        (r#"$m?empty-sequence()"#, r#"{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"literal","a":["empty-sequence"]}]},{"h":"dynamic-call","a":[]}]}"#),
        (r#"?element()"#, r#"{"h":"filter","a":[{"h":"context-item","a":[]},{"h":"lookup-op","a":[{"h":"literal","a":["element"]}]},{"h":"dynamic-call","a":[]}]}"#),
        (r#"?if(1)"#, r#"{"h":"filter","a":[{"h":"context-item","a":[]},{"h":"lookup-op","a":[{"h":"literal","a":["if"]}]},{"h":"dynamic-call","a":[{"h":"integer","a":[1]}]}]}"#),
        (r#"$m?if(1)"#, r#"{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"literal","a":["if"]}]},{"h":"dynamic-call","a":[{"h":"integer","a":[1]}]}]}"#),
        (r#"$m?for(1)"#, r#"{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"literal","a":["for"]}]},{"h":"dynamic-call","a":[{"h":"integer","a":[1]}]}]}"#),
    ]);
}

/// Unchanged by cl plan-0222, and so here: D, the CL `pkg::name' test,
/// read; B8, `?* div 2', refused until cl plan-0361's 591 in the engine and
/// cl plan-0368's 615 here, now src/parser's reading (the lookup's
/// wildcard ends the operand).
#[test]
fn what_plan_0222_kept_is_kept() {
    check(&[
        (r#"for::a"#, r#"{"h":"child","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["for"]},{"h":"literal","a":["a"]}]}]}"#),
        (r#"let::a"#, r#"{"h":"child","a":[{"h":"cl-qualified","a":[{"h":"literal","a":["let"]},{"h":"literal","a":["a"]}]}]}"#),
        (r#"?* div 2"#, r#"{"h":"div","a":[{"h":"filter","a":[{"h":"context-item","a":[]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]},{"h":"integer","a":[2]}]}"#),
    ]);
}
