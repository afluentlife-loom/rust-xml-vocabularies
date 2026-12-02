//! cl plan-0666 (decision 1160; cl plan-0675 F2, R2): the seven QT4 cases
//! that left tests/data/qt4-outside-universe.json when CL came to pass them
//! (cl plans 0429, 0421, 0542) — they went to the QT4 universe, which this
//! port does not carry, so after cl plan-0675's re-pin no test here judged
//! them. Their rows, CL 515dc3fd's qt4-universe.json's (re-serialised, every
//! member as it was; a6d70e95…, the export cl plan-0675 re-pinned from), are
//! tests/data/qt4-cl-passes-0666.json, judged as outside_0374.rs judges the
//! outside rows (the universe's judge, the W3C expectation): each at CL's
//! answer, or named with what it waits for.
//!
//!   fn-collation-UCA-002, -011, -018, fn-collation-802: fn:collation#1
//!     (F&O 4.0), every option written `key=value' as given (CL's cause:
//!     cl plan-0429, the option conventions' undescribed-key refusal not
//!     applied to fn:collation), now here.
//!   fn-matches-71: a back-reference to a group that captured nothing
//!     matches the zero-length string (F&O 3.1 §5.6.1; CL's cause: cl
//!     plan-0421, heddle's back-reference rule), now here.
//!   matches-40-010: that rule and F&O 4.0's negative lookahead assertion
//!     `(?!' (cl plan-0421), now here under a 4.0 static context.
//!   fn-system-properties-supports-xinclude: fn:system-properties#0 answers
//!     supports-xinclude true in CL since cl plan-0542 put an XInclude
//!     processor behind fn:doc's xinclude option (F&O 4.0); this port has
//!     neither, so the case stays not yet, by that name.

use weft_xpath_ir::export::Export;
use weft_xpath_ir::ir::Case;
use weft_xpath_ir::json::Json;
use weft_xpath_ir::judge::{run_case_in, Suite, Verdict};

#[test]
fn the_qt4_cases_cl_came_to_pass_are_judged_here() {
    let text = xdm::host::read_text(format!("{}/tests/data/qt4-cl-passes-0666.json", env!("CARGO_MANIFEST_DIR"))).expect("the cases");
    let export = Export::parse(&text).unwrap();
    let suite = Suite::of(&export).unwrap();
    let mut rows = Vec::new();
    for j in &export.cases {
        let name = j.get("name").and_then(Json::as_str).unwrap_or("?").to_string();
        let v = match Case::decode(j) {
            Ok(c) => run_case_in(&suite, &c),
            Err(e) => weft_xpath_ir::judge::decode_not_yet(&e),
        };
        let row = match v {
            Verdict::Pass => "pass".to_string(),
            Verdict::Fail(why) => format!("fail {why}"),
            Verdict::NotYet { bucket, key } => format!("not-yet {bucket} {key}"),
        };
        println!("QT4-0666 {name}\t{row}");
        rows.push((name, row));
    }
    let want = |name: &str| if name == "fn-system-properties-supports-xinclude" { "not-yet missing function fn:system-properties#0" } else { "pass" };
    let wrong: Vec<String> = rows.iter().filter(|(n, r)| r != want(n)).map(|(n, r)| format!("{n}: {r} (want {})", want(n))).collect();
    assert_eq!(rows.len(), 7);
    assert!(wrong.is_empty(), "{}", wrong.join("; "));
}
