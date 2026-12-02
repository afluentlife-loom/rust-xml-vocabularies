//! cl plan-0573 (decision 959; cl plan-0534 R2): every row of the update
//! export ($QT4_XQUF_CASES, cl plan-0443; version 4) whose texts hold an
//! updating form of the XQuery Update Facility 3.0 — insert (XQUF 3.0
//! §5.1), delete (XQUF 3.0 §5.2), replace node and value of (XQUF 3.0
//! §5.3), rename (XQUF 3.0 §5.4), invoke updating and the updating
//! functions (XQUF 3.0 §5.5, XQUF 3.0 §2.3), copy modify and transform with
//! (XQUF 3.0 §5.6, XQUF 3.0 §5.7), fn:put (XQUF 3.0 §6.1) and the
//! revalidation declaration (XQUF 3.0 §4.1) — held to the CL oracle as the
//! replace-value and copy-modify rows are (tests/xquf_replace_value_0517.rs,
//! tests/xquf_copy_modify_0534.rs): its verdict beside CL's; each list the
//! port applied against `updates' BYTE FOR BYTE, and each after against
//! `after' (a strict or lax list, owed to CL, its list alone); each text's
//! parse, written as XQueryX, against the row's by canonical XML.
//!
//! One line per row to $XQUF_ORACLE_OUT when set (xquf_oracle's line, `upd'
//! a text holding a form). A RATCHET RUN behind `xquf' (ADMISSION.md's
//! xquf-eval row), skipped without the export: no compared list or
//! after-document differs, no updating text this reader writes differs
//! from CL's XQueryX, and the floors hold ([`FLOOR_PASSES`],
//! [`FLOOR_LISTS`], [`FLOOR_TEXTS`]: what the run measured when the
//! remaining forms landed, raised and never lowered).
//!
//!   QT4_XQUF_CASES=…/qt4-xquf-cases.json XQUF_ORACLE_OUT=oracle.tsv cargo test --offline --release -p weft-xforms --features xquf --test xquf_remaining_0573 -- --nocapture

mod xquf_oracle;

/// The floors (cl plan-0573): rows CL passes this port passes, rows with a
/// list whose lists and afters are CL's, texts whose XQueryX is CL's.
const FLOOR_PASSES: usize = 1298;
const FLOOR_LISTS: usize = 895;
const FLOOR_TEXTS: usize = 1720;

/// Does TEXT hold an updating form: `insert node(s)', `delete node(s)',
/// `replace node', `replace value of node', `rename node', `invoke
/// updating', `copy $', `transform with', `%updating', `updating function',
/// `put(' or `declare revalidation' (cl plan-0573 scripts/census.py's
/// words)?
fn holds_updating(text: &str) -> bool {
    let name_char = |c: char| c.is_alphanumeric() || c == '_' || c == '-';
    // the words WORDS in order at word boundaries, white space between
    let phrase = |words: &[&str]| {
        text.match_indices(words[0]).any(|(k, _)| {
            if text[..k].chars().next_back().is_some_and(name_char) {
                return false;
            }
            let mut rest = &text[k + words[0].len()..];
            for w in &words[1..] {
                let after = rest.trim_start();
                if after.len() == rest.len() && *w != "$" && *w != "(" {
                    return false;
                }
                if !after.starts_with(w) {
                    return false;
                }
                rest = &after[w.len()..];
            }
            matches!(words.last(), Some(&"$" | &"(")) || !rest.chars().next().is_some_and(name_char)
        })
    };
    phrase(&["insert", "node"])
        || phrase(&["insert", "nodes"])
        || phrase(&["delete", "node"])
        || phrase(&["delete", "nodes"])
        || phrase(&["replace", "node"])
        || phrase(&["replace", "value", "of", "node"])
        || phrase(&["rename", "node"])
        || phrase(&["invoke", "updating"])
        || phrase(&["copy", "$"])
        || phrase(&["transform", "with"])
        || text.contains("%updating")
        || phrase(&["updating", "function"])
        || phrase(&["put", "("])
        || phrase(&["declare", "revalidation"])
}

#[test]
fn the_updating_rows_are_cls() {
    let Some(lines) = xquf_oracle::run(holds_updating, "upd") else { return };
    let differs: Vec<&String> = lines.iter().filter(|l| l.differs).map(|l| &l.text).collect();
    let xqx_bad: Vec<&String> = lines.iter().filter(|l| l.xqueryx_differs).map(|l| &l.text).collect();
    let (passes, listed, texts) = xquf_oracle::floors(&lines);
    println!("XQUF updating rows: {}; lists or afters differing: {}; updating texts whose XQueryX differs: {}", lines.len(), differs.len(), xqx_bad.len());
    println!("XQUF updating floors: passes {passes} (floor {FLOOR_PASSES}), rows whose lists are CL's {listed} (floor {FLOOR_LISTS}), texts whose XQueryX is CL's {texts} (floor {FLOOR_TEXTS})");
    assert!(!lines.is_empty());
    assert!(differs.is_empty(), "lists or after-documents differ from CL's: {differs:#?}");
    assert!(xqx_bad.is_empty(), "XQueryX differs from CL's: {xqx_bad:#?}");
    assert!(passes >= FLOOR_PASSES, "{passes} rows CL passes pass, below the floor {FLOOR_PASSES}: a retreat into refusal");
    assert!(listed >= FLOOR_LISTS, "{listed} rows' lists are CL's, below the floor {FLOOR_LISTS}: a retreat into refusal");
    assert!(texts >= FLOOR_TEXTS, "{texts} texts' XQueryX are CL's, below the floor {FLOOR_TEXTS}: a retreat into refusal");
}
