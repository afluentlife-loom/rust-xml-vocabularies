//! cl plan-0649 (decision 1091): XPath 4.0's computed element constructor
//! (xpath-parse's COMPUTED-CONSTRUCTOR, cl PARSER::COMPUTED-CONSTRUCTOR):
//! its content's element is an enclosed expression's, so a COPY that
//! inherits its new parent's bindings (spec:xquery-40#id-computedElements “Computed Element Constructors”, as XQuery 3.1
//! §3.9.3.1 Computed Element Constructors) — CL's answers (cl plan-0631:
//! X40-Z-IN-Y in an XSLT 4.0 stylesheet; the others its 3.1 cells' answers,
//! the same constructors). ENCLOSED_0649_CELLS set prints every cell and
//! the IR xpath-parse writes for one constructor.

use std::sync::Arc;
use xpath_ffi::{Item, LanguageVersion, StaticContext, XPath, XPathError};

/// Each cell's name, its XPath 4.0 text and CL's answer.
const CELLS: &[(&str, &str, &str)] = &[
    ("X40-Z-IN-Y", "string(namespace-uri-for-prefix('', element {QName('b','y')} {element {QName('c','p:z')} {}}/*))", "= b"),
    ("X40-Z-IN-QY", "string(namespace-uri-for-prefix('q', element {QName('b','q:y')} {element {QName('c','p:z')} {}}/*))", "= b"),
    ("X40-ENC-COMPUTED-GRANDCHILD", "string-join(sort(in-scope-prefixes(element {QName('b','q:y')} { element #z { element #w {} } }//w)), ' ')", "= q xml"),
];

fn outcome(text: &str) -> String {
    let c = StaticContext::new();
    c.set_language_version(LanguageVersion::Xpath40);
    let r = XPath::compile(text.into(), Arc::clone(&c)).and_then(|x| x.evaluate(None, Vec::new()));
    match r {
        Ok(v) => format!(
            "= {}",
            v.iter()
                .map(|i| match i {
                    Item::String { value, .. } | Item::AnyUri { value } => value.clone(),
                    Item::Node { node } => node.string_value(),
                    other => format!("{other:?}"),
                })
                .collect::<Vec<_>>()
                .join(" ; ")
        ),
        Err(XPathError::Unsupported { message }) => format!("U {message}"),
        Err(e) => format!("! {}", e.code()),
    }
}

#[test]
fn cells() {
    if std::env::var("ENCLOSED_0649_CELLS").is_err() {
        eprintln!("skipped: ENCLOSED_0649_CELLS prints the cells (cl plan-0649's measurements)");
        return;
    }
    println!();
    for (name, text, want) in CELLS {
        let got = outcome(text);
        println!("CELL\t{name}\t4.0\t{}\tport {got}\tcl {want}", if got == *want { "AGREE" } else { "DIFFER" });
    }
    let ir = xpath_parse::parse_in("element #p {element #e {}}", xpath_parse::Generation::Xpath40);
    println!("IR\tX40-IR-COMPUTED\telement #p {{element #e {{}}}}\t{ir:?}");
}

/// THE PINS (decision 1091): every cell CL's answer.
#[test]
fn every_cell_is_the_cl_engines() {
    let wrong: Vec<String> = CELLS.iter().filter_map(|(name, text, want)| (outcome(text) != *want).then(|| format!("{name}: {}, not {want}", outcome(text)))).collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
