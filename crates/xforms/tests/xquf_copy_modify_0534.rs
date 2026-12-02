//! cl plan-0534 (decision 877; cl plan-0516 R3, cl plan-0517 R2): every row
//! of the update export ($QT4_XQUF_CASES, cl plan-0443; version 2) whose
//! texts hold copy modify or transform with (XQUF 3.0 §5.6, XQUF 3.0 §5.7),
//! held to the CL oracle as Swift's are (cl plan-0516's
//! testCopyModifyRowsAgainstCL) and as the replace-value rows are here
//! (tests/xquf_replace_value_0517.rs): its verdict beside CL's; each list
//! the port applied — a modify clause's, its bases the copies' carried
//! trees — against `updates' BYTE FOR BYTE, and each after against `after';
//! each text's parse, written as XQueryX, against the row's by canonical
//! XML.
//!
//! One line per row to $XQUF_ORACLE_OUT when set (tab-separated: name, set,
//! CL's verdict, this port's, the lists, each text's XQueryX — `cm' a text
//! holding the form, `other' a step or read-back without it). A RATCHET RUN
//! behind `xquf' (ADMISSION.md's xquf-eval row), skipped without the
//! export: no compared list or after-document differs, no copy-modify text
//! this reader writes differs from CL's XQueryX, and the floors hold
//! ([`FLOOR_PASSES`], [`FLOOR_LISTS`], [`FLOOR_TEXTS`]: what the run
//! measured when copy modify landed, raised and never lowered).
//!
//!   QT4_XQUF_CASES=…/qt4-xquf-cases.json XQUF_ORACLE_OUT=oracle.tsv cargo test --offline --release -p weft-xforms --features xquf --test xquf_copy_modify_0534 -- --nocapture

mod xquf_oracle;

/// The floors (cl plan-0534): rows CL passes this port passes, rows with a
/// list whose lists and afters are CL's, texts whose XQueryX is CL's.
// 127 since cl plan-0536 (decision 898: id-transform-expr-052 passes)
const FLOOR_PASSES: usize = 127;
const FLOOR_LISTS: usize = 73;
const FLOOR_TEXTS: usize = 139;

/// Does TEXT hold copy modify (`copy $') or transform with (Swift's
/// holdsCopyModify: `\bcopy\s+\$|\btransform\s+with\b')?
fn holds_copy_modify(text: &str) -> bool {
    let name_char = |c: char| c.is_alphanumeric() || c == '_';
    // KEYWORD at a word boundary, white space, then NEXT (itself a whole word
    // unless it is `$')
    let followed = |keyword: &str, next: &str| {
        text.match_indices(keyword).any(|(k, _)| {
            let rest = &text[k + keyword.len()..];
            let after = rest.trim_start();
            !text[..k].chars().next_back().is_some_and(name_char)
                && after.len() < rest.len()
                && after.starts_with(next)
                && (next == "$" || !after[next.len()..].chars().next().is_some_and(name_char))
        })
    };
    followed("copy", "$") || followed("transform", "with")
}

#[test]
fn the_copy_modify_rows_are_cls() {
    let Some(lines) = xquf_oracle::run(holds_copy_modify, "cm") else { return };
    let differs: Vec<&String> = lines.iter().filter(|l| l.differs).map(|l| &l.text).collect();
    let xqx_bad: Vec<&String> = lines.iter().filter(|l| l.xqueryx_differs).map(|l| &l.text).collect();
    let (passes, listed, texts) = xquf_oracle::floors(&lines);
    println!("XQUF copy-modify rows: {}; lists or afters differing: {}; copy-modify texts whose XQueryX differs: {}", lines.len(), differs.len(), xqx_bad.len());
    println!("XQUF copy-modify floors: passes {passes} (floor {FLOOR_PASSES}), rows whose lists are CL's {listed} (floor {FLOOR_LISTS}), texts whose XQueryX is CL's {texts} (floor {FLOOR_TEXTS})");
    assert!(!lines.is_empty());
    assert!(differs.is_empty(), "lists or after-documents differ from CL's: {differs:#?}");
    assert!(xqx_bad.is_empty(), "XQueryX differs from CL's: {xqx_bad:#?}");
    assert!(passes >= FLOOR_PASSES, "{passes} rows CL passes pass, below the floor {FLOOR_PASSES}: a retreat into refusal");
    assert!(listed >= FLOOR_LISTS, "{listed} rows' lists are CL's, below the floor {FLOOR_LISTS}: a retreat into refusal");
    assert!(texts >= FLOOR_TEXTS, "{texts} texts' XQueryX are CL's, below the floor {FLOOR_TEXTS}: a retreat into refusal");
}
