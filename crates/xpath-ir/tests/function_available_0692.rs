//! cl plan-0692 (decision 1193; cl plan-0635 R2, cl plan-0619 gap 7):
//! function-available() at an XSLT 1.0 stylesheet under the browser profile
//! answers XSLT 1.0's function set — XSLT 1.0 §15's `the function library'
//! (XPath 1.0 §4's 27 core functions and XSLT 1.0's 9) — as CL's
//! FN::*FUNCTION-AVAILABLE-XSLT10-SET* answers it under its :browser
//! profile; off the profile, and at an effective version of 2.0 or more,
//! XSLT 3.0 §24.1.1's answer from the static context, unchanged.
//!
//! tests/data/function_available_0692.tsv is CL's table (cl
//! docs/investigations/plan-0692/instruments/fa-cells.lisp, a cold image):
//! WPT xml/xslt/functions.tentative.window.js's 177 names asked as the test
//! asks them, at 1.0 and 3.0, the profile off and on, and the edge cells;
//! each row CL's answer and route A's at the port's 88d246c (the base).
//! Under the profile at 1.0 route A answers CL's; every other row route A's
//! base answer (the two engines' static contexts are each their own).
//!
//! With FA_OUT set, `answers' writes every row's route A answer there.
#![cfg(feature = "xslt")]

use std::collections::HashMap;
use xdm::arena::TreeArena;
use xdm::rt::Item;
use weft_xpath_ir::ctx::{DocSource, Dyn};
use weft_xpath_ir::xslt::transform::{run, strip, Invocation};
use weft_xpath_ir::xslt::{compile_text, Resources};

const TABLE: &str = include_str!("data/function_available_0692.tsv");
const BASE: &str = "file:///cells/";

/// fa-cells.lisp's edge cells: a template body each.
const EDGES: &[(&str, &str)] = &[
    ("inner-version-2.0-abs", "<v xsl:version='2.0'><xsl:value-of select=\"function-available('abs')\"/></v>"),
    ("eqname-abs", "<xsl:value-of select=\"function-available('Q{http://www.w3.org/2005/xpath-functions}abs')\"/>"),
    ("prefixed-fn-abs", "<xsl:value-of select=\"function-available('fn:abs')\"/>"),
    ("prefixed-fn-concat", "<xsl:value-of select=\"function-available('fn:concat')\"/>"),
    ("exsl-node-set", "<xsl:value-of select=\"function-available('exsl:node-set')\"/>"),
    ("arity-concat-2", "<xsl:value-of select=\"function-available('concat', 2)\"/>"),
    ("arity-abs-1", "<xsl:value-of select=\"function-available('abs', 1)\"/>"),
    ("call-abs", "<xsl:value-of select='abs(-3)'/>"),
];

/// A row: (kind "name" or "edge", its name, version, profile on, CL's answer, route A's at the base).
struct Row {
    kind: &'static str,
    name: String,
    version: String,
    profile: bool,
    cl: String,
    base: String,
}

fn table() -> Vec<Row> {
    TABLE
        .lines()
        .filter(|l| !l.starts_with('#') && !l.is_empty())
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            if f[0] == "edge" {
                Row { kind: "edge", name: f[1].into(), version: f[2].into(), profile: f[3] == "on", cl: f[4].into(), base: f[5].into() }
            } else {
                Row { kind: "name", name: f[0].into(), version: f[1].into(), profile: f[2] == "on", cl: f[3].into(), base: f[4].into() }
            }
        })
        .collect()
}

struct Files<'a>(&'a HashMap<String, Vec<u8>>);

impl DocSource for Files<'_> {
    fn path_of(&self, uri: &str) -> Option<String> {
        uri.strip_prefix(BASE).map(str::to_string)
    }
    fn bytes(&self, path: &str) -> Option<&[u8]> {
        self.0.get(path).map(Vec::as_slice)
    }
}

impl Resources for Files<'_> {
    fn read(&self, uri: &str) -> Option<Vec<u8>> {
        self.0.get(uri.strip_prefix(BASE)?).cloned()
    }
}

/// BODY in a stylesheet of VERSION over <x/>, the profile on or off: the text result, or the error's code.
fn transform(version: &str, body: &str, profile: bool) -> Result<String, String> {
    let text = format!("<xsl:stylesheet xmlns:xsl='http://www.w3.org/1999/XSL/Transform' xmlns:exsl='http://exslt.org/common' xmlns:fn='http://www.w3.org/2005/xpath-functions' version='{version}'><xsl:output method='text'/><xsl:template match='/'>{body}</xsl:template></xsl:stylesheet>");
    let files: HashMap<String, Vec<u8>> = [("x.xml".to_string(), b"<x/>".to_vec())].into();
    let fs = Files(&files);
    let sheet = compile_text(&text, &format!("{BASE}fa.xsl"), &fs).map_err(|e| e.code)?;
    let arena = TreeArena::new();
    let mut d = Dyn::empty();
    d.arena = Some(&arena);
    d.docs = Some(&fs);
    d.xsl.browser_profile.set(profile);
    *d.xsl.sheet.borrow_mut() = Some(std::sync::Arc::clone(&sheet));
    let doc = d.document(&format!("{BASE}x.xml")).map_err(|e| e.code)?.expect("<x/>");
    let source = Some(Item::Node(strip(&sheet, doc, &d).root_ref()));
    let out = run(&sheet, &d, Invocation { source, ..Invocation::default() }).map_err(|e| e.code)?;
    weft_xpath_ir::serfn::serialize_document_checked(&out.tree.expect("a tree"), &out.params).map_err(|e| e.code)
}

/// Route A's answer to every row, in the table's order.
fn route_a(rows: &[Row]) -> Vec<String> {
    let mut by_set: HashMap<(String, bool), Vec<String>> = HashMap::new();
    for r in rows.iter().filter(|r| r.kind == "name") {
        by_set.entry((r.version.clone(), r.profile)).or_default().push(r.name.clone());
    }
    let mut answers: HashMap<(String, bool, String), String> = HashMap::new();
    for ((version, profile), names) in &by_set {
        let body: String = names.iter().map(|n| format!("<xsl:value-of select=\"function-available('{n}')\"/><xsl:text>&#10;</xsl:text>")).collect();
        let got = transform(version, &body, *profile).expect("the names' stylesheet runs");
        for (n, a) in names.iter().zip(got.lines()) {
            answers.insert((version.clone(), *profile, n.clone()), a.to_string());
        }
    }
    rows.iter()
        .map(|r| match r.kind {
            "name" => answers[&(r.version.clone(), r.profile, r.name.clone())].clone(),
            _ => {
                let body = EDGES.iter().find(|(id, _)| *id == r.name).expect("an edge cell").1;
                transform(&r.version, body, r.profile).unwrap_or_else(|code| format!("ERROR {code}"))
            }
        })
        .collect()
}

/// The rows of PART whose route A answer is not the row's expectation.
fn red(part: fn(&Row) -> bool, expect: fn(&Row) -> &str) -> (usize, Vec<String>) {
    let rows = table();
    let got = route_a(&rows);
    let mut n = 0;
    let mut red = Vec::new();
    for (r, a) in rows.iter().zip(&got).filter(|(r, _)| part(r)) {
        n += 1;
        if a != expect(r) {
            red.push(format!("{} {} {} profile {}: route A {a}, expected {}", r.kind, r.name, r.version, if r.profile { "on" } else { "off" }, expect(r)));
        }
    }
    (n, red)
}

#[test]
fn browser_profile_at_1_0_answers_xslt_1_0s_set() {
    let (n, red) = red(|r| r.profile && r.version == "1.0", |r| &r.cl);
    assert_eq!(n, 177 + EDGES.len());
    assert!(red.is_empty(), "{} of {n} rows RED:\n  {}", red.len(), red.join("\n  "));
}

#[test]
fn every_other_answer_is_the_bases() {
    let (n, red) = red(|r| !(r.profile && r.version == "1.0"), |r| &r.base);
    assert_eq!(n, 3 * (177 + EDGES.len()));
    assert!(red.is_empty(), "{} of {n} rows RED:\n  {}", red.len(), red.join("\n  "));
}

#[test]
fn answers() {
    let Some(out) = xdm::host::var("FA_OUT") else { return };
    let rows = table();
    let got = route_a(&rows);
    let text: String = rows.iter().zip(&got).map(|(r, a)| format!("{}\t{}\t{}\t{}\t{a}\n", r.kind, r.name, r.version, if r.profile { "on" } else { "off" })).collect();
    std::fs::write(out, text).expect("FA_OUT written");
}
