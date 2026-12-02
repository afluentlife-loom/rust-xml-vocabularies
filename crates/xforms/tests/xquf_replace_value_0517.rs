//! cl plan-0517 (decision 849; cl plan-0491 R4): every row of the update
//! export ($QT4_XQUF_CASES, cl plan-0443; version 2, cl plan-0496) whose
//! texts hold `replace value of node', held to the CL oracle as Swift's
//! slice is (cl plan-0491's testReplaceValueRowsAgainstCL):
//!
//! - its verdict, beside CL's (the row's `verdict');
//! - each list the port applied against `updates' BYTE FOR BYTE — its form
//!   as the receiver writes it, each base named by SHA-256 of its canonical
//!   text, as cl pul-wire names it — and each after against `after' (the
//!   error's code, the bases' trees text for text);
//! - each text's parse, written as XQueryX (xquery_parser::xqueryx),
//!   against the row's `xqueryx' / `steps-xqueryx' by canonical XML.
//!
//! One line per row to $XQUF_ORACLE_OUT when set (tab-separated: name, set,
//! CL's verdict, this port's, the lists, each text's XQueryX — `rv' a text
//! holding the form, `other' a step or read-back without it). A RATCHET
//! RUN behind `xquf' (ADMISSION.md's xquf-eval row), skipped without the
//! export: no compared list or after-document differs, and no
//! replace-value text this reader writes differs from CL's XQueryX.
//!
//! THE FLOORS (cl plan-0534, decision 876; cl plan-0517 F4): a run that
//! differs from CL in nothing can still have retreated into refusal — a
//! row refused before its list compares no list, a text the reader
//! refuses is not counted as differing. So the run also holds three
//! floors, raised and never lowered: rows CL passes and this port passes
//! ([`FLOOR_PASSES`]), rows with a list whose every list and after are
//! CL's ([`FLOOR_LISTS`]), and texts whose XQueryX is CL's
//! ([`FLOOR_TEXTS`]) — plan-0517's 77, 65 and 150 on its 89 rows.
//!
//!   QT4_XQUF_CASES=…/qt4-xquf-cases.json XQUF_ORACLE_OUT=oracle.tsv cargo test --offline --release -p weft-xforms --features xquf --test xquf_replace_value_0517 -- --nocapture

mod xquf_oracle;

/// The floors (cl plan-0534, decision 876): at least this many rows CL
/// passes pass, rows with a list are CL's list for list, and texts are
/// CL's XQueryX.
const FLOOR_PASSES: usize = 77;
const FLOOR_LISTS: usize = 65;
const FLOOR_TEXTS: usize = 150;

/// Does TEXT hold `replace value of node' (any white space between)?
fn holds_replace_value(text: &str) -> bool {
    text.split_whitespace().collect::<Vec<_>>().join(" ").contains("replace value of node")
}

#[test]
fn the_replace_value_rows_are_cls() {
    let Some(lines) = xquf_oracle::run(holds_replace_value, "rv") else { return };
    let differs: Vec<&String> = lines.iter().filter(|l| l.differs).map(|l| &l.text).collect();
    let xqx_bad: Vec<&String> = lines.iter().filter(|l| l.xqueryx_differs).map(|l| &l.text).collect();
    let (passes, listed, texts) = xquf_oracle::floors(&lines);
    println!("XQUF replace-value rows: {}; lists or afters differing: {}; replace-value texts whose XQueryX differs: {}", lines.len(), differs.len(), xqx_bad.len());
    println!("XQUF replace-value floors: passes {passes} (floor {FLOOR_PASSES}), rows whose lists are CL's {listed} (floor {FLOOR_LISTS}), texts whose XQueryX is CL's {texts} (floor {FLOOR_TEXTS})");
    assert!(!lines.is_empty());
    assert!(differs.is_empty(), "lists or after-documents differ from CL's: {differs:#?}");
    assert!(xqx_bad.is_empty(), "XQueryX differs from CL's: {xqx_bad:#?}");
    assert!(passes >= FLOOR_PASSES, "{passes} rows CL passes pass, below the floor {FLOOR_PASSES}: a retreat into refusal");
    assert!(listed >= FLOOR_LISTS, "{listed} rows' lists are CL's, below the floor {FLOOR_LISTS}: a retreat into refusal");
    assert!(texts >= FLOOR_TEXTS, "{texts} texts' XQueryX are CL's, below the floor {FLOOR_TEXTS}: a retreat into refusal");
}
