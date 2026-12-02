//! cl plan-0368 (decision 615; cl plan-0361 R2, cl plan-0366 R3): the fixup
//! lexer keeps the item type it has read since `as' or `instance of'
//! (ItemTypeState, src/parser's ITEM-TYPE-STATE since cl plan-0361's 591),
//! and a `+', `*' or `?' is an occurrence indicator only where an ItemType
//! ended (XPath 4.0 A.1.2 xgc:occurrence-indicators). Every cell's wire is
//! src/parser's under that generation at cl plan-0368's base (its ext368.lisp,
//! QT4-ORACLE-PARSER-JSON under :3.1 and :4.0): cl plan-0351's classes D and
//! E (20 census-extension texts, refused here under both generations until
//! cl plan-0368) and cl plan-0361's 61 O cells — the occurrence-indicator
//! readings the state guards (`$y treat as item()+ return(1)', `cast as
//! xs:integer? * 2') and class F, an operator after an indicator — but
//! o-typed-07 under 4.0, `coerce as', a production this reader has not.

use weft_xpath_parse::{statics, wire_in, Generation};

fn check(cells: &[(&str, &str, &str)]) {
    let st = statics(&[], "");
    let mut bad = Vec::new();
    for (text, v31, v40) in cells {
        for (gen, engine) in [(Generation::Xpath31, v31), (Generation::Xpath40, v40)] {
            let ours = wire_in(text, &st, gen).unwrap_or_else(|u| panic!("{text} ({gen:?}): untranslatable {u:?}"));
            let theirs = xpath_ir::json::parse(engine).unwrap();
            if ours.to_text() != theirs.to_text() {
                bad.push(format!("{text} ({gen:?}): {}", ours.to_text()));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// Class D: a keyword's name after a binary `+' or `*' or a lookup's `?'
/// is a name — a function call (XPath 4.0 A.4 reserves none of them).
#[test]
fn a_keyword_name_after_an_operator_or_a_lookup_is_a_call() {
    check(&[
        // kwfn-001
        (r#"a + return(1)"#, r#"{"h":"+","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"return","a":[{"h":"integer","a":[1]}]}]}"#, r#"{"h":"+","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"return","a":[{"h":"integer","a":[1]}]}]}"#),
        // kwfn-002
        (r#"(1) + return(1)"#, r#"{"h":"+","a":[{"h":"integer","a":[1]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"return","a":[{"h":"integer","a":[1]}]}]}"#, r#"{"h":"+","a":[{"h":"integer","a":[1]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"return","a":[{"h":"integer","a":[1]}]}]}"#),
        // kwfn-003
        (r#"a * return(1)"#, r#"{"h":"*","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"return","a":[{"h":"integer","a":[1]}]}]}"#, r#"{"h":"*","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"return","a":[{"h":"integer","a":[1]}]}]}"#),
        // kwfn-004
        (r#"(1)?return(1)"#, r#"{"h":"filter","a":[{"h":"integer","a":[1]},{"h":"lookup-op","a":[{"h":"literal","a":["return"]}]},{"h":"dynamic-call","a":[{"h":"integer","a":[1]}]}]}"#, r#"{"h":"filter","a":[{"h":"integer","a":[1]},{"h":"lookup-op","a":[{"h":"literal","a":["return"]}]},{"h":"dynamic-call","a":[{"h":"integer","a":[1]}]}]}"#),
        // kwfn-015
        (r#"a + satisfies(1)"#, r#"{"h":"+","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"satisfies","a":[{"h":"integer","a":[1]}]}]}"#, r#"{"h":"+","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"satisfies","a":[{"h":"integer","a":[1]}]}]}"#),
        // kwfn-016
        (r#"a + then(1)"#, r#"{"h":"+","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"then","a":[{"h":"integer","a":[1]}]}]}"#, r#"{"h":"+","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"then","a":[{"h":"integer","a":[1]}]}]}"#),
        // kwfn-017
        (r#"a + in(1)"#, r#"{"h":"+","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"in","a":[{"h":"integer","a":[1]}]}]}"#, r#"{"h":"+","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"in","a":[{"h":"integer","a":[1]}]}]}"#),
        // kwfn-018
        (r#"a + else(1)"#, r#"{"h":"+","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"else","a":[{"h":"integer","a":[1]}]}]}"#, r#"{"h":"+","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"else","a":[{"h":"integer","a":[1]}]}]}"#),
        // kwfn-019
        (r#"a * of(1)"#, r#"{"h":"*","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"of","a":[{"h":"integer","a":[1]}]}]}"#, r#"{"h":"*","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"of","a":[{"h":"integer","a":[1]}]}]}"#),
        // kwfn-020
        (r#"a * as(1)"#, r#"{"h":"*","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"as","a":[{"h":"integer","a":[1]}]}]}"#, r#"{"h":"*","a":[{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"as","a":[{"h":"integer","a":[1]}]}]}"#),
    ]);
}

/// Class E: the `*' after a lookup's `?' is the wildcard KeySpecifier,
/// which ends the operand, so an operator follows it.
#[test]
fn the_star_after_a_lookups_question_mark_ends_the_operand() {
    check(&[
        // lookstar-001
        (r#"?* div 2"#, r#"{"h":"div","a":[{"h":"filter","a":[{"h":"context-item","a":[]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]},{"h":"integer","a":[2]}]}"#, r#"{"h":"div","a":[{"h":"filter","a":[{"h":"context-item","a":[]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]},{"h":"integer","a":[2]}]}"#),
        // lookstar-002
        (r#"?* mod 2"#, r#"{"h":"mod","a":[{"h":"filter","a":[{"h":"context-item","a":[]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]},{"h":"integer","a":[2]}]}"#, r#"{"h":"mod","a":[{"h":"filter","a":[{"h":"context-item","a":[]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]},{"h":"integer","a":[2]}]}"#),
        // lookstar-003
        (r#"?* idiv 2"#, r#"{"h":"idiv","a":[{"h":"filter","a":[{"h":"context-item","a":[]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]},{"h":"integer","a":[2]}]}"#, r#"{"h":"idiv","a":[{"h":"filter","a":[{"h":"context-item","a":[]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]},{"h":"integer","a":[2]}]}"#),
        // lookstar-004
        (r#"?* * 2"#, r#"{"h":"*","a":[{"h":"filter","a":[{"h":"context-item","a":[]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]},{"h":"integer","a":[2]}]}"#, r#"{"h":"*","a":[{"h":"filter","a":[{"h":"context-item","a":[]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]},{"h":"integer","a":[2]}]}"#),
        // lookstar-005
        (r#"?* and 1"#, r#"{"h":"and","a":[{"h":"filter","a":[{"h":"context-item","a":[]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]},{"h":"integer","a":[1]}]}"#, r#"{"h":"and","a":[{"h":"filter","a":[{"h":"context-item","a":[]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]},{"h":"integer","a":[1]}]}"#),
        // lookstar-007
        (r#"?* eq 1"#, r#"{"h":"eq","a":[{"h":"filter","a":[{"h":"context-item","a":[]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]},{"h":"integer","a":[1]}]}"#, r#"{"h":"eq","a":[{"h":"filter","a":[{"h":"context-item","a":[]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]},{"h":"integer","a":[1]}]}"#),
        // lookstar-008
        (r#"?* to 2"#, r#"{"h":"to","a":[{"h":"filter","a":[{"h":"context-item","a":[]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]},{"h":"integer","a":[2]}]}"#, r#"{"h":"to","a":[{"h":"filter","a":[{"h":"context-item","a":[]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]},{"h":"integer","a":[2]}]}"#),
        // lookstar-009
        (r#"?* union a"#, r#"{"h":"union","a":[{"h":"filter","a":[{"h":"context-item","a":[]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]},{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]}]}"#, r#"{"h":"union","a":[{"h":"filter","a":[{"h":"context-item","a":[]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]},{"h":"child","a":[{"h":"name","a":["a"],"uri":""}]}]}"#),
        // lookstar-010
        (r#"$m?* div 2"#, r#"{"h":"div","a":[{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]},{"h":"integer","a":[2]}]}"#, r#"{"h":"div","a":[{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]},{"h":"integer","a":[2]}]}"#),
        // lookstar-014
        (r#"?* div ?*"#, r#"{"h":"div","a":[{"h":"filter","a":[{"h":"context-item","a":[]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]},{"h":"filter","a":[{"h":"context-item","a":[]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]}]}"#, r#"{"h":"div","a":[{"h":"filter","a":[{"h":"context-item","a":[]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]},{"h":"filter","a":[{"h":"context-item","a":[]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]}]}"#),
    ]);
}

/// cl plan-0361's O cells: the readings the state guards, unchanged, and
/// class F, an operator after an occurrence indicator, read.
#[test]
fn the_occurrence_indicator_readings_are_src_parsers() {
    check(&[
        // o-treat-01
        (r#"for $x in $s treat as item()+ return $x"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"+","a":[]}]}]}]}],{"h":"variable","a":["x"]}]}"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"+","a":[]}]}]}]}],{"h":"variable","a":["x"]}]}"#),
        // o-treat-02
        (r#"for $x in $s treat as item()* return $x"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"*","a":[]}]}]}]}],{"h":"variable","a":["x"]}]}"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"*","a":[]}]}]}]}],{"h":"variable","a":["x"]}]}"#),
        // o-treat-03
        (r#"for $x in $s treat as item()? return $x"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"?","a":[]}]}]}]}],{"h":"variable","a":["x"]}]}"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"?","a":[]}]}]}]}],{"h":"variable","a":["x"]}]}"#),
        // o-treat-04
        (r#"for $x in $s treat as xs:integer+ return $x"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"+","a":[]}]}]}]}],{"h":"variable","a":["x"]}]}"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"+","a":[]}]}]}]}],{"h":"variable","a":["x"]}]}"#),
        // o-treat-05
        (r#"for $x in $s treat as xs:integer* return $x"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"*","a":[]}]}]}]}],{"h":"variable","a":["x"]}]}"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"*","a":[]}]}]}]}],{"h":"variable","a":["x"]}]}"#),
        // o-treat-06
        (r#"for $x in $s treat as xs:integer? return $x"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"?","a":[]}]}]}]}],{"h":"variable","a":["x"]}]}"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"?","a":[]}]}]}]}],{"h":"variable","a":["x"]}]}"#),
        // o-treat-07
        (r#"for $x in $s treat as item()+ return(1)"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"+","a":[]}]}]}]}],{"h":"integer","a":[1]}]}"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"+","a":[]}]}]}]}],{"h":"integer","a":[1]}]}"#),
        // o-treat-08
        (r#"for $x in $s treat as xs:integer+ return(1)"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"+","a":[]}]}]}]}],{"h":"integer","a":[1]}]}"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"+","a":[]}]}]}]}],{"h":"integer","a":[1]}]}"#),
        // o-treat-09
        (r#"for $x in $s treat as xs:integer? return(1)"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"?","a":[]}]}]}]}],{"h":"integer","a":[1]}]}"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"?","a":[]}]}]}]}],{"h":"integer","a":[1]}]}"#),
        // o-treat-10
        (r#"for $x in $s treat as a+ return (1)"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":[""]},{"h":"literal","a":["a"]}],"uri":""},{"h":"+","a":[]}]}]}]}],{"h":"integer","a":[1]}]}"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":[""]},{"h":"literal","a":["a"]}],"uri":""},{"h":"+","a":[]}]}]}]}],{"h":"integer","a":[1]}]}"#),
        // o-treat-11
        (r#"for $x in $s treat as empty-sequence() return $x"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"empty-sequence","a":[]}]}]}]}]}],{"h":"variable","a":["x"]}]}"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"empty-sequence","a":[]}]}]}]}]}],{"h":"variable","a":["x"]}]}"#),
        // o-instance-01
        (r#"some $x in $s instance of xs:integer* satisfies $x"#, r#"{"h":"some","a":[[{"h":"binding","a":["x",{"h":"instance-of","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"*","a":[]}]}]}]}],{"h":"variable","a":["x"]}]}"#, r#"{"h":"some","a":[[{"h":"binding","a":["x",{"h":"instance-of","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"*","a":[]}]}]}]}],{"h":"variable","a":["x"]}]}"#),
        // o-instance-02
        (r#"some $x in $s instance of item()+ satisfies(1)"#, r#"{"h":"some","a":[[{"h":"binding","a":["x",{"h":"instance-of","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"+","a":[]}]}]}]}],{"h":"integer","a":[1]}]}"#, r#"{"h":"some","a":[[{"h":"binding","a":["x",{"h":"instance-of","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"+","a":[]}]}]}]}],{"h":"integer","a":[1]}]}"#),
        // o-instance-03
        (r#"if (1) then $x instance of item()* else 2"#, r#"{"h":"if","a":[{"h":"integer","a":[1]},{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"*","a":[]}]}]},{"h":"integer","a":[2]}]}"#, r#"{"h":"if","a":[{"h":"integer","a":[1]},{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"*","a":[]}]}]},{"h":"integer","a":[2]}]}"#),
        // o-instance-04
        (r#"if (1) then $x treat as xs:integer+ else 2"#, r#"{"h":"if","a":[{"h":"integer","a":[1]},{"h":"treat","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"+","a":[]}]}]},{"h":"integer","a":[2]}]}"#, r#"{"h":"if","a":[{"h":"integer","a":[1]},{"h":"treat","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"+","a":[]}]}]},{"h":"integer","a":[2]}]}"#),
        // o-instance-05
        (r#"$x instance of xs:integer and ($y + return(1))"#, r#"{"h":"and","a":[{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"}]}]},{"h":"+","a":[{"h":"variable","a":["y"]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"return","a":[{"h":"integer","a":[1]}]}]}]}"#, r#"{"h":"and","a":[{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"}]}]},{"h":"+","a":[{"h":"variable","a":["y"]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"return","a":[{"h":"integer","a":[1]}]}]}]}"#),
        // o-instance-06
        (r#"$x instance of xs:integer+ and $y"#, r#"{"h":"and","a":[{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"+","a":[]}]}]},{"h":"variable","a":["y"]}]}"#, r#"{"h":"and","a":[{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"+","a":[]}]}]},{"h":"variable","a":["y"]}]}"#),
        // o-typed-01
        (r#"let $x as xs:integer* := (1, 2) return $x"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"let","a":[[{"h":"binding","a":["x",{"h":"sequence","a":[{"h":"integer","a":[1]},{"h":"integer","a":[2]}]}]}],{"h":"variable","a":["x"]}]}"#),
        // o-typed-02
        (r#"let $x as item()+ := 1 return $x"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"let","a":[[{"h":"binding","a":["x",{"h":"integer","a":[1]}]}],{"h":"variable","a":["x"]}]}"#),
        // o-typed-03
        (r#"for $x as xs:integer? in 1 return $x"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"integer","a":[1]}]}],{"h":"variable","a":["x"]}]}"#),
        // o-typed-04
        (r#"fn($x as xs:integer*) as xs:integer+ { $x }"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"inline-fn","a":[[{"h":"fn-param","a":["x",{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"*","a":[]}]}]}],{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"+","a":[]}]},{"h":"variable","a":["x"]}]}"#),
        // o-typed-05
        (r#"function($x as item()?) as item()* { $x }"#, r#"{"h":"inline-fn","a":[[{"h":"fn-param","a":["x",{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"?","a":[]}]}]}],{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"*","a":[]}]},{"h":"variable","a":["x"]}]}"#, r#"{"h":"inline-fn","a":[[{"h":"fn-param","a":["x",{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"?","a":[]}]}]}],{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"*","a":[]}]},{"h":"variable","a":["x"]}]}"#),
        // o-typed-06
        (r#"$f instance of function(xs:integer) as xs:string+"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["f"]},{"h":"seq-type","a":[{"h":"function-test","a":[[{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"}]}],{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["string"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"+","a":[]}]}]}]}]}"#, r#"{"h":"instance-of","a":[{"h":"variable","a":["f"]},{"h":"seq-type","a":[{"h":"function-test","a":[[{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"}]}],{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["string"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"+","a":[]}]}]}]}]}"#),
        // o-itemtypes-01
        (r#"for $x in $s treat as function(*)+ return $x"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"function-test","a":[{"h":"wildcard","a":[]}]},{"h":"+","a":[]}]}]}]}],{"h":"variable","a":["x"]}]}"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"function-test","a":[{"h":"wildcard","a":[]}]},{"h":"+","a":[]}]}]}]}],{"h":"variable","a":["x"]}]}"#),
        // o-itemtypes-02
        (r#"for $x in $s treat as function(item()+) as item()* return $x"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"function-test","a":[[{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"+","a":[]}]}],{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"*","a":[]}]}]}]}]}]}],{"h":"variable","a":["x"]}]}"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"function-test","a":[[{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"+","a":[]}]}],{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"*","a":[]}]}]}]}]}]}],{"h":"variable","a":["x"]}]}"#),
        // o-itemtypes-03
        (r#"for $x in $s treat as map(*)? return $x"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"map-test","a":[]},{"h":"?","a":[]}]}]}]}],{"h":"variable","a":["x"]}]}"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"map-test","a":[]},{"h":"?","a":[]}]}]}]}],{"h":"variable","a":["x"]}]}"#),
        // o-itemtypes-04
        (r#"for $x in $s treat as array(xs:integer+)* return $x"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"array-test","a":[{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"+","a":[]}]}]},{"h":"*","a":[]}]}]}]}],{"h":"variable","a":["x"]}]}"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"array-test","a":[{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"+","a":[]}]}]},{"h":"*","a":[]}]}]}]}],{"h":"variable","a":["x"]}]}"#),
        // o-itemtypes-05
        (r#"for $x in $s treat as (xs:integer | xs:string)+ return $x"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"choice-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["string"]}],"uri":"http://www.w3.org/2001/XMLSchema"}]},{"h":"+","a":[]}]}]}]}],{"h":"variable","a":["x"]}]}"#),
        // o-itemtypes-06
        (r#"for $x in $s treat as record(a as xs:integer+, b?)* return $x"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        // o-itemtypes-07
        (r#"for $x in $s treat as enum('a', 'b')+ return $x"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"enum-type","a":[{"h":"literal","a":["a"]},{"h":"literal","a":["b"]}]},{"h":"+","a":[]}]}]}]}],{"h":"variable","a":["x"]}]}"#),
        // o-itemtypes-08
        (r#"for $x in $s treat as element(a)+ return $x"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"element","a":[]}],"name":{"h":"qname","a":["","a"],"uri":""}},{"h":"+","a":[]}]}]}]}],{"h":"variable","a":["x"]}]}"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"element","a":[]}],"name":{"h":"qname","a":["","a"],"uri":""}},{"h":"+","a":[]}]}]}]}],{"h":"variable","a":["x"]}]}"#),
        // o-itemtypes-09
        (r#"for $x in $s treat as Q{u}a* return $x"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":[""]},{"h":"literal","a":["a"]}],"uri":"u"},{"h":"*","a":[]}]}]}]}],{"h":"variable","a":["x"]}]}"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"treat","a":[{"h":"variable","a":["s"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":[""]},{"h":"literal","a":["a"]}],"uri":"u"},{"h":"*","a":[]}]}]}]}],{"h":"variable","a":["x"]}]}"#),
        // o-times-01
        (r#"$x cast as xs:integer? * 2"#, r#"{"h":"*","a":[{"h":"cast","a":[{"h":"variable","a":["x"]},{"h":"single-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"optional","a":[]}]}]},{"h":"integer","a":[2]}]}"#, r#"{"h":"*","a":[{"h":"cast","a":[{"h":"variable","a":["x"]},{"h":"single-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"optional","a":[]}]}]},{"h":"integer","a":[2]}]}"#),
        // o-times-02
        (r#"$x castable as xs:integer? * 2"#, r#"{"h":"*","a":[{"h":"castable","a":[{"h":"variable","a":["x"]},{"h":"single-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"optional","a":[]}]}]},{"h":"integer","a":[2]}]}"#, r#"{"h":"*","a":[{"h":"castable","a":[{"h":"variable","a":["x"]},{"h":"single-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"optional","a":[]}]}]},{"h":"integer","a":[2]}]}"#),
        // o-times-03
        (r#"$x instance of xs:integer? * 2"#, r#"{"h":"*","a":[{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"?","a":[]}]}]},{"h":"integer","a":[2]}]}"#, r#"{"h":"*","a":[{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"?","a":[]}]}]},{"h":"integer","a":[2]}]}"#),
        // o-times-04
        (r#"$x treat as xs:integer? * 2"#, r#"{"h":"*","a":[{"h":"treat","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"?","a":[]}]}]},{"h":"integer","a":[2]}]}"#, r#"{"h":"*","a":[{"h":"treat","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"?","a":[]}]}]},{"h":"integer","a":[2]}]}"#),
        // o-times-05
        (r#"$x treat as xs:integer + 1"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        // o-times-06
        (r#"$x instance of item() * 2"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        // o-times-07
        (r#"$x treat as xs:integer * return(1)"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"static-error","a":["XPST0003"]}"#),
        // o-lookup-01
        (r#"some $x in $m?* satisfies $x"#, r#"{"h":"some","a":[[{"h":"binding","a":["x",{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]}]}],{"h":"variable","a":["x"]}]}"#, r#"{"h":"some","a":[[{"h":"binding","a":["x",{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]}]}],{"h":"variable","a":["x"]}]}"#),
        // o-lookup-02
        (r#"for $x in $m?* return $x"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]}]}],{"h":"variable","a":["x"]}]}"#, r#"{"h":"for","a":[[{"h":"binding","a":["x",{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]}]}],{"h":"variable","a":["x"]}]}"#),
        // o-lookup-03
        (r#"$m?* * 2"#, r#"{"h":"*","a":[{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]},{"h":"integer","a":[2]}]}"#, r#"{"h":"*","a":[{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]},{"h":"integer","a":[2]}]}"#),
        // o-lookup-04
        (r#"$m?*?a"#, r#"{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]},{"h":"lookup-op","a":[{"h":"literal","a":["a"]}]}]}"#, r#"{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]},{"h":"lookup-op","a":[{"h":"literal","a":["a"]}]}]}"#),
        // o-lookup-05
        (r#"$m?a + return(1)"#, r#"{"h":"+","a":[{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"literal","a":["a"]}]}]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"return","a":[{"h":"integer","a":[1]}]}]}"#, r#"{"h":"+","a":[{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"literal","a":["a"]}]}]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"return","a":[{"h":"integer","a":[1]}]}]}"#),
        // o-lookup-06
        (r#"($m?*) div 2"#, r#"{"h":"div","a":[{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]},{"h":"integer","a":[2]}]}"#, r#"{"h":"div","a":[{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]},{"h":"integer","a":[2]}]}"#),
        // o-lookup-07
        (r#"$m?* instance of xs:integer+"#, r#"{"h":"instance-of","a":[{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"+","a":[]}]}]}"#, r#"{"h":"instance-of","a":[{"h":"filter","a":[{"h":"variable","a":["m"]},{"h":"lookup-op","a":[{"h":"wildcard","a":[]}]}]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"+","a":[]}]}]}"#),
        // o-ops-01
        (r#"$x instance of xs:integer+ and $y"#, r#"{"h":"and","a":[{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"+","a":[]}]}]},{"h":"variable","a":["y"]}]}"#, r#"{"h":"and","a":[{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"+","a":[]}]}]},{"h":"variable","a":["y"]}]}"#),
        // o-ops-02
        (r#"$x instance of xs:integer* or $y"#, r#"{"h":"or","a":[{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"*","a":[]}]}]},{"h":"variable","a":["y"]}]}"#, r#"{"h":"or","a":[{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"*","a":[]}]}]},{"h":"variable","a":["y"]}]}"#),
        // o-ops-03
        (r#"$x instance of xs:integer? eq true()"#, r#"{"h":"eq","a":[{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"?","a":[]}]}]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"true","a":[]}]}"#, r#"{"h":"eq","a":[{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"?","a":[]}]}]},{"h":"call","ns":"fn","uri":"http://www.w3.org/2005/xpath-functions","name":"true","a":[]}]}"#),
        // o-ops-04
        (r#"$x instance of item()+ div 2"#, r#"{"h":"div","a":[{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"+","a":[]}]}]},{"h":"integer","a":[2]}]}"#, r#"{"h":"div","a":[{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"+","a":[]}]}]},{"h":"integer","a":[2]}]}"#),
        // o-ops-05
        (r#"$x instance of xs:integer* div 2"#, r#"{"h":"div","a":[{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"*","a":[]}]}]},{"h":"integer","a":[2]}]}"#, r#"{"h":"div","a":[{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"*","a":[]}]}]},{"h":"integer","a":[2]}]}"#),
        // o-ops-06
        (r#"$x instance of item()+ * 2"#, r#"{"h":"*","a":[{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"+","a":[]}]}]},{"h":"integer","a":[2]}]}"#, r#"{"h":"*","a":[{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"+","a":[]}]}]},{"h":"integer","a":[2]}]}"#),
        // o-ops-07
        (r#"$x instance of xs:integer* * 2"#, r#"{"h":"*","a":[{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"*","a":[]}]}]},{"h":"integer","a":[2]}]}"#, r#"{"h":"*","a":[{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"*","a":[]}]}]},{"h":"integer","a":[2]}]}"#),
        // o-ops-08
        (r#"$x instance of item()? to 2"#, r#"{"h":"to","a":[{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"?","a":[]}]}]},{"h":"integer","a":[2]}]}"#, r#"{"h":"to","a":[{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"?","a":[]}]}]},{"h":"integer","a":[2]}]}"#),
        // o-ops-09
        (r#"$x instance of item()* union $y"#, r#"{"h":"union","a":[{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"*","a":[]}]}]},{"h":"variable","a":["y"]}]}"#, r#"{"h":"union","a":[{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"*","a":[]}]}]},{"h":"variable","a":["y"]}]}"#),
        // o-ops-10
        (r#"$x treat as item()+ idiv 2"#, r#"{"h":"idiv","a":[{"h":"treat","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"+","a":[]}]}]},{"h":"integer","a":[2]}]}"#, r#"{"h":"idiv","a":[{"h":"treat","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"kind-test","a":[{"h":"item","a":[]}]},{"h":"+","a":[]}]}]},{"h":"integer","a":[2]}]}"#),
        // o-ops-11
        (r#"$x instance of xs:integer+ = 1"#, r#"{"h":"=","a":[{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"+","a":[]}]}]},{"h":"integer","a":[1]}]}"#, r#"{"h":"=","a":[{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"+","a":[]}]}]},{"h":"integer","a":[1]}]}"#),
        // o-ops-12
        (r#"$x instance of xs:integer+ otherwise 1"#, r#"{"h":"static-error","a":["XPST0003"]}"#, r#"{"h":"let","a":[[{"h":"binding","a":["Q{urn:cl-xml-vocabularies:implicit}value",{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"+","a":[]}]}]}]}],{"h":"if","a":[{"h":"call","ns":"","uri":"http://www.w3.org/2005/xpath-functions","name":"exists","a":[{"h":"variable","a":["Q{urn:cl-xml-vocabularies:implicit}value"]}]},{"h":"variable","a":["Q{urn:cl-xml-vocabularies:implicit}value"]},{"h":"integer","a":[1]}]}]}"#),
        // o-ops-13
        (r#"$x instance of xs:integer+ , 1"#, r#"{"h":"sequence","a":[{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"+","a":[]}]}]},{"h":"integer","a":[1]}]}"#, r#"{"h":"sequence","a":[{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"+","a":[]}]}]},{"h":"integer","a":[1]}]}"#),
        // o-ops-14
        (r#"($x instance of xs:integer+) and $y"#, r#"{"h":"and","a":[{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"+","a":[]}]}]},{"h":"variable","a":["y"]}]}"#, r#"{"h":"and","a":[{"h":"instance-of","a":[{"h":"variable","a":["x"]},{"h":"seq-type","a":[{"h":"atomic-type","a":[{"h":"literal","a":["xs"]},{"h":"literal","a":["integer"]}],"uri":"http://www.w3.org/2001/XMLSchema"},{"h":"+","a":[]}]}]},{"h":"variable","a":["y"]}]}"#),
    ]);
}
