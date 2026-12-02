//! plan-0030 S1 and S2: the generated grammar against the JSON it came
//! from, and the notes and overrides against the JSON's catalogues.

use std::collections::BTreeSet;
use weft_xquery_parser::json::{self, Json};
use weft_xquery_parser::gen::{generate, generate_40, generate_xpath_40, merge_extension, term_json};
use weft_xquery_parser::grammar40;
use weft_xquery_parser::grammar_xpath40;
use weft_xquery_parser::grammar31::{NOTES, NOTE_IMPLEMENTATIONS, OVERRIDES, PRODUCTIONS};
use weft_xquery_parser::notes;
use weft_xquery_parser::peg::Mode;
use weft_xquery_parser::recognize;

/// The 3.1 grammar the generator reads: the file with the update grammar
/// merged into it (gen::merge_extension, cl plan-0490).
fn grammar_text() -> String {
    let base = xdm::host::read_text(concat!(env!("CARGO_MANIFEST_DIR"), "/grammar/xquery-grammar-31.json")).expect("the grammar JSON");
    merge_extension(&base, &grammar_text_named("xquery-update-grammar.json"), true).expect("the update grammar merges")
}

fn grammar() -> Json {
    json::parse(&grammar_text()).expect("JSON")
}

#[test]
fn the_committed_table_is_the_generators_output() {
    let committed = xdm::host::read_text(concat!(env!("CARGO_MANIFEST_DIR"), "/src/grammar31.rs")).unwrap();
    assert!(generate(&grammar_text()).unwrap() == committed, "src/grammar31.rs is stale: cargo run -p weft-xquery-parser --example gen-grammar");
}

/// The 4.0 grammar the generator reads, the update grammar's 4.0
/// derivation merged into it (cl plan-0490).
fn grammar_40_text() -> String {
    let base = xdm::host::read_text(concat!(env!("CARGO_MANIFEST_DIR"), "/grammar/xquery-grammar-40.json")).expect("the 4.0 grammar JSON");
    merge_extension(&base, &grammar_text_named("xquery-update-grammar.json"), false).expect("the update grammar merges")
}

/// cl plan-0353: the 4.0 table is the generator's output too, never edited.
#[test]
fn the_committed_4_0_table_is_the_generators_output() {
    let committed = xdm::host::read_text(concat!(env!("CARGO_MANIFEST_DIR"), "/src/grammar40.rs")).unwrap();
    assert!(generate_40(&grammar_40_text(), &grammar_text()).unwrap() == committed, "src/grammar40.rs is stale: cargo run -p weft-xquery-parser --example gen-grammar");
}

/// cl plan-0353: ONE KEY PER NAME. Every 3.1 name keeps its grammar31.rs
/// index in the 4.0 table's keys; every name only the draft defines is
/// keyed after them; and the 4.0 table round-trips to its JSON, each
/// nonterminal by the name its key names.
#[test]
fn the_4_0_table_shares_the_3_1_keys_and_round_trips() {
    for (i, p) in PRODUCTIONS.iter().enumerate() {
        assert_eq!(grammar40::KEY_NAMES[i], p.name, "key {i}");
    }
    let g = json::parse(&grammar_40_text()).unwrap();
    let prods = g.get("productions").and_then(Json::as_arr).unwrap();
    assert_eq!(prods.len(), grammar40::PRODUCTIONS.len());
    let mut draft_only = 0;
    for ((j, p), k) in prods.iter().zip(grammar40::PRODUCTIONS.iter()).zip(grammar40::KEYS.iter()) {
        assert_eq!(j.get("name").and_then(Json::as_str), Some(p.name));
        assert_eq!(grammar40::KEY_NAMES[*k as usize], p.name);
        assert_eq!(j.get("term"), Some(&term_json(&p.term)), "{}", p.name);
        if (*k as usize) >= PRODUCTIONS.len() {
            draft_only += 1;
        }
    }
    assert_eq!(PRODUCTIONS.len() + draft_only, grammar40::KEY_COUNT);
    assert_eq!(grammar40::FIRST_DRAFT_KEY as usize, PRODUCTIONS.len());
}

fn grammar_text_named(name: &str) -> String {
    xdm::host::read_text(format!("{}/grammar/{name}", env!("CARGO_MANIFEST_DIR"))).expect("the grammar JSON")
}

/// cl plan-0360: the XPath mode's 4.0 table is the generator's output too,
/// never edited.
#[test]
fn the_committed_xpath_4_0_table_is_the_generators_output() {
    let committed = xdm::host::read_text(concat!(env!("CARGO_MANIFEST_DIR"), "/src/grammar_xpath40.rs")).unwrap();
    let fresh = generate_xpath_40(&grammar_text_named("xquery-grammar-xpath-31.json"), &grammar_text_named("xquery-grammar-xpath-40.json"), &grammar_text(), &grammar_40_text()).unwrap();
    assert!(fresh == committed, "src/grammar_xpath40.rs is stale: cargo run -p weft-xquery-parser --example gen-grammar");
}

/// cl plan-0360: ONE KEY PER NAME across every table. grammar40's keys are
/// the XPath table's first keys, name for name; every name only XPath
/// defines is keyed after them; and both XPath tables round-trip to their
/// JSON, each nonterminal by the name its key names.
#[test]
fn the_xpath_4_0_table_shares_the_xquery_keys_and_round_trips() {
    for (i, n) in grammar40::KEY_NAMES.iter().enumerate() {
        assert_eq!(grammar_xpath40::KEY_NAMES[i], *n, "key {i}");
    }
    assert_eq!(grammar_xpath40::FIRST_XPATH_KEY as usize, grammar40::KEY_COUNT);
    for (file, prods, keys) in [
        ("xquery-grammar-xpath-31.json", &grammar_xpath40::PRODUCTIONS_31[..], &grammar_xpath40::KEYS_31[..]),
        ("xquery-grammar-xpath-40.json", &grammar_xpath40::PRODUCTIONS_40[..], &grammar_xpath40::KEYS_40[..]),
    ] {
        let g = json::parse(&grammar_text_named(file)).unwrap();
        let js = g.get("productions").and_then(Json::as_arr).unwrap();
        assert_eq!(js.len(), prods.len(), "{file}");
        for ((j, p), k) in js.iter().zip(prods).zip(keys) {
            assert_eq!(j.get("name").and_then(Json::as_str), Some(p.name));
            assert_eq!(grammar_xpath40::KEY_NAMES[*k as usize], p.name);
            assert_eq!(j.get("term"), Some(&term_json(&p.term)), "{file} {}", p.name);
        }
    }
}

/// The round trip: every production, in order, by number, name, id and
/// right-hand side, and its term re-encoded to the JSON term it came from.
fn round_trip_differences(g: &Json) -> usize {
    let prods = g.get("productions").and_then(Json::as_arr).unwrap();
    let mut diff = prods.len().abs_diff(PRODUCTIONS.len());
    for (j, p) in prods.iter().zip(PRODUCTIONS.iter()) {
        let same = j.get("number").map(Json::to_text) == Some(p.number.to_string())
            && j.get("name").and_then(Json::as_str) == Some(p.name)
            && j.get("id").and_then(Json::as_str) == Some(p.id)
            && j.get("rhs").and_then(Json::as_str) == Some(p.rhs)
            && j.get("term") == Some(&term_json(&p.term))
            && (j.get("lexical") == Some(&Json::Bool(true))) == p.lexical;
        if !same {
            diff += 1;
        }
    }
    diff
}

#[test]
fn the_generated_rules_name_every_production_in_order() {
    let g = grammar();
    // 239 of the REC's, and since cl plan-0490 the update facility's twelve
    // and its level TransformWithExpr
    assert_eq!(PRODUCTIONS.len(), 252);
    assert_eq!(round_trip_differences(&g), 0);
    // two controls: the round trip cannot pass vacuously
    let Json::Obj(mut members) = g.clone() else { panic!() };
    for (k, v) in members.iter_mut() {
        if k == "productions" {
            let Json::Arr(ps) = v else { panic!() };
            ps.swap(10, 11);
        }
    }
    assert_eq!(round_trip_differences(&Json::Obj(members)), 2, "two productions out of order");
    let text = grammar_text().replacen("\"term\":[\"seq\",[\"lit\",\"xquery\"]", "\"term\":[\"seq\",[\"lit\",\"xqueri\"]", 1);
    assert_eq!(round_trip_differences(&json::parse(&text).unwrap()), 1, "one literal changed");
}

#[test]
fn every_note_in_the_catalogue_is_implemented_and_governs_what_the_json_says() {
    let catalogue: BTreeSet<&str> = NOTES.iter().map(|n| n.0).collect();
    let cl: BTreeSet<&str> = NOTE_IMPLEMENTATIONS.iter().map(|n| n.0).collect();
    let here: BTreeSet<&str> = notes::NOTES.iter().map(|n| n.anchor).collect();
    assert!(catalogue.is_subset(&here), "a catalogued note without an implementation: {:?}", catalogue.difference(&here).collect::<Vec<_>>());
    assert_eq!(cl, here, "the CL implementations and these name the same notes");
    for n in notes::NOTES {
        let attached: BTreeSet<&str> = PRODUCTIONS.iter().filter(|p| p.notes.contains(&n.anchor)).map(|p| p.name).collect();
        let claimed: BTreeSet<&str> = n.governs.iter().copied().collect();
        let cl_claimed: BTreeSet<&str> = NOTE_IMPLEMENTATIONS.iter().find(|x| x.0 == n.anchor).unwrap().1.iter().copied().collect();
        assert_eq!(claimed, cl_claimed, "{}: governs as the CL implementation says", n.anchor);
        if catalogue.contains(n.anchor) {
            assert_eq!(claimed, attached, "{}: governs what the grammar attaches it to", n.anchor);
            let count = NOTES.iter().find(|x| x.0 == n.anchor).unwrap().2;
            assert_eq!(claimed.len(), count, "{}: the catalogue's count", n.anchor);
        }
    }
}

#[test]
fn every_override_the_json_lists_has_a_disposition() {
    let json: BTreeSet<&str> = OVERRIDES.iter().copied().collect();
    let here: BTreeSet<&str> = notes::OVERRIDE_DISPOSITIONS.iter().map(|o| o.0).collect();
    assert_eq!(json, here);
    for (name, _) in notes::XPATH_MODE_OVERRIDES {
        assert!(PRODUCTIONS.iter().any(|p| p.name == *name), "{name} is a production");
    }
}

/// notes.lisp's NOTE-SELF-TEST: the REC's own discriminating examples,
/// each with the production it is parsed against and the outcome.
#[test]
fn the_recs_own_examples() {
    let cases: &[(&str, &str, &str, bool)] = &[
        ("parse-note-parens", "address (: this may be empty :)", "FunctionCall", false),
        ("parse-note-parens", "address (: this may be empty :)", "Expr", true),
        ("parse-note-parens", "for (: whom the bell :) $tolls in 3 return $tolls", "Expr", true),
        ("parse-note-comments", "(: commenting out a (: comment :) may be confusing, but often helpful :) 1", "Expr", true),
        ("parse-note-comments", "\"this is just a string :)\"", "Expr", true),
        ("parse-note-comments", "(: \"this is just a string :)\" :)", "Expr", false),
        ("parse-note-comments", "for (: set up loop :) $i in (1,2) return $i", "Expr", true),
        ("DefaultWhitespaceHandling", "foo- foo", "Expr", false),
        ("DefaultWhitespaceHandling", "foo -foo", "Expr", true),
        ("id-terminal-delimitation", "x instance of item()", "Expr", true),
        ("id-terminal-delimitation", "x instanceof item()", "Expr", false),
        ("id-terminal-delimitation", "1 to 2", "Expr", true),
        ("id-terminal-delimitation", "1 to2", "Expr", false),
        // the coordinator's ruling: the REC, not the CL reader (plan-0027 H1 (d))
        ("id-terminal-delimitation", "10div 3", "Expr", false),
        ("id-terminal-delimitation", "10 div 3", "Expr", true),
        // cl edefa221 (plan-0031 H3): the NameStartChar, not the NameChar, after a numeric literal
        ("id-terminal-delimitation", "10mod 3", "Expr", false),
        ("id-terminal-delimitation", "1.5eq 1.5", "Expr", false),
        ("id-terminal-delimitation", "10-3", "Expr", true),
        ("id-terminal-delimitation", "10idiv 3", "Expr", false),
        ("id-terminal-delimitation", "10mod 3", "Expr", false),
        ("id-terminal-delimitation", "child::div", "Expr", true),
        ("parse-note-occurrence-indicators", "4 treat as item() + - 5", "Expr", true),
        ("parse-note-occurrence-indicators", "4 treat as item() + 5", "Expr", false),
        ("parse-note-reserved-function-names", "element(foo)", "FunctionCall", false),
        ("parse-note-reserved-function-names", "element(foo)", "Expr", true),
        ("parse-note-reserved-function-names", "library:if(foo)", "FunctionCall", true),
        ("parse-note-leading-lone-slash", "5 * /", "Expr", true),
        ("parse-note-leading-lone-slash", "//a/b", "Expr", true),
        ("parse-note-leading-lone-slash", "(/) * 5", "Expr", true),
        ("parse-note-leading-lone-slash", "/ * 5", "Expr", false),
        ("parse-note-xml-version", "prefix : localname", "Expr", false),
        ("parse-note-xml-version", "prefix:localname", "Expr", true),
        ("parse-note-xml-version", "<?foo?>", "Expr", true),
        ("parse-note-xml-version", "<?xml?>", "Expr", false),
        ("parse-note-xml-version", "\"&#65;\"", "Expr", true),
        ("parse-note-xml-version", "\"&#65\"", "Expr", false),
        ("ws-explicit", "xquery version \"3.1\"; 1", "Module", true),
        ("ws-explicit", "<a> x </a>", "Expr", true),
        ("ws-explicit", "<p a=\"1\">text</p>", "Expr", true),
        ("CommonContent", "<a>{{x}}</a>", "Expr", true),
        ("SPAN", "(# p:x a #) {1}", "Expr", true),
        ("SPAN", "<!-- a - b -->", "Expr", true),
        ("SPAN", "<a><![CDATA[ a ]] b ]]></a>", "Expr", true),
        ("numbers", "2.5", "Expr", true),
        ("numbers", "1e2", "Expr", true),
        ("numbers", "(1 2)", "Expr", false),
    ];
    let mut bad = Vec::new();
    for (note, text, start, parses) in cases {
        let got = recognize(text, start, Mode::XQuery).is_ok();
        if got != *parses {
            bad.push(format!("{note}: {text:?} against {start}: expected {}", if *parses { "a parse" } else { "a refusal" }));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
