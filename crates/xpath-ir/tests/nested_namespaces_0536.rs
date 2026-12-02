//! cl plan-0536 (decision 898; cl plan-0534 R1): a nested element
//! constructor's in-scope namespaces whatever the copy-namespaces mode, as
//! the CL engine reads XQuery 3.1 §3.9.4 In-scope Namespaces of a
//! Constructed Element — the enclosing direct constructors' declarations
//! its own — and XQuery 3.1 §3.9.1.3 Content: the mode (XQuery 3.1 §4.9
//! Copy-Namespaces Declaration) governs a node COPIED into a constructed
//! element, not a nested constructor's element. N1 is id-transform-expr-052's
//! constructor. NESTED_0536_CELLS set prints every cell's answer (the
//! record's measurements).

use weft_xpath_ir::ctx::Quota;
use weft_xpath_ir::xquery::evaluate_text_message_limited_with_binary as evaluate;

/// Each cell's name and its query (XQuery 3.1).
const CELLS: &[(&str, &str)] = &[
    ("N1 id-transform-expr-052's constructor", "declare copy-namespaces preserve, no-inherit; let $a := <x:a xmlns:x='http://www.example.com/a'><b/></x:a> return string-join(sort(in-scope-prefixes($a/b)), ' ')"),
    ("N2 the same, no-preserve", "declare copy-namespaces no-preserve, no-inherit; let $a := <x:a xmlns:x='http://www.example.com/a'><b/></x:a> return string-join(sort(in-scope-prefixes($a/b)), ' ')"),
    ("N3 the same, inherit", "declare copy-namespaces preserve, inherit; let $a := <x:a xmlns:x='http://www.example.com/a'><b/></x:a> return string-join(sort(in-scope-prefixes($a/b)), ' ')"),
    ("N4 a constructor in an enclosed expression", "declare copy-namespaces preserve, no-inherit; <a xmlns:x='u'>{string-join(sort(in-scope-prefixes(<b/>)), ' ')}</a>/string()"),
    ("N5 a prolog prefix on the parent's name", "declare namespace p = 'u'; let $a := <p:a><b/></p:a> return string-join(sort(in-scope-prefixes($a/b)), ' ')"),
    ("N6 a copy under no-inherit", "declare copy-namespaces preserve, no-inherit; let $e := <b/> return string-join(sort(in-scope-prefixes(<x:a xmlns:x='u'>{$e}</x:a>/b)), ' ')"),
    ("N7 a copy under inherit", "declare copy-namespaces preserve, inherit; let $e := <b/> return string-join(sort(in-scope-prefixes(<x:a xmlns:x='u'>{$e}</x:a>/b)), ' ')"),
    ("N8 a nested element's own declaration under no-preserve", "declare copy-namespaces no-preserve, inherit; let $a := <a><b xmlns:y='v'/></a> return string-join(sort(in-scope-prefixes($a/b)), ' ')"),
    ("N9 a deeper nesting under no-inherit", "declare copy-namespaces preserve, no-inherit; let $a := <x:a xmlns:x='u'><c xmlns:y='v'><b/></c></x:a> return string-join(sort(in-scope-prefixes($a/c/b)), ' ')"),
];

/// A cell's answer: the prefixes, or the error's code.
fn answer(text: &str) -> String {
    match evaluate(text, false, Quota::default()) {
        Ok(v) => format!("value {v}"),
        Err(e) => format!("error {}", e.split(|c: char| !c.is_ascii_alphanumeric()).next().unwrap_or("")),
    }
}

#[test]
fn cells() {
    if std::env::var("NESTED_0536_CELLS").is_err() {
        eprintln!("skipped: NESTED_0536_CELLS prints the cells (cl plan-0536's measurements)");
        return;
    }
    println!();
    for (name, text) in CELLS {
        println!("{name}\tin-scope-prefixes 3.1\t{}", answer(text));
    }
}

/// THE PINS (decision 898): every cell's answer the CL engine's (cl
/// plan-0536 S1, cold at c274428c).
const PINS: &[(&str, &str)] = &[
    ("N1", "value x xml"),
    ("N2", "value x xml"),
    ("N3", "value x xml"),
    ("N4", "value x xml"),
    ("N5", "value xml"),
    ("N6", "value xml"),
    ("N7", "value x xml"),
    ("N8", "value xml y"),
    ("N9", "value x xml y"),
];

#[test]
fn every_cell_is_the_cl_engines() {
    let mut wrong = Vec::new();
    for (cell, want) in PINS {
        let (_, text) = CELLS.iter().find(|(n, _)| n.split(' ').next() == Some(*cell)).expect("a cell");
        let got = answer(text);
        if got != *want {
            wrong.push(format!("{cell}: {got}, not {want}"));
        }
    }
    assert_eq!(PINS.len(), CELLS.len());
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
