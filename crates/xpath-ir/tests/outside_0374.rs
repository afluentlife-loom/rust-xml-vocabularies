//! cl plan-0374 (David's decision 620): the cases OUTSIDE each universe —
//! every applicable case the CL engine judges on the XPath route and does not
//! pass, needing no schema — exported beside the universes by cl's EXPORT-ALL
//! (tests/data/qt3-outside-universe.json, qt4-outside-universe.json), each
//! with CL's verdict as "cl". The judge is the universe's: the W3C
//! expectation against this port, CL's verdict beside it (no frozen Saxon
//! answer exists in either corpus). A case this port passes is one where it
//! is right and CL is wrong; each is named here, and every named case must
//! still pass — a ratchet on them, not a target.
//!
//!   RIR_OUTSIDE=1 cargo test -p weft-xpath-ir --test outside_0374 -- --nocapture
//! prints every case's three-way row.

use weft_xpath_ir::export::Export;
use weft_xpath_ir::ir::Case;
use weft_xpath_ir::json::Json;
use weft_xpath_ir::judge::{run_case_in, Suite, Verdict};

fn three_way(file: &str) -> (usize, Vec<(String, String)>, [usize; 3]) {
    let text = xdm::host::read_text(format!("{}/tests/data/{file}", env!("CARGO_MANIFEST_DIR"))).expect(file);
    let export = Export::parse(&text).unwrap();
    let suite = Suite::of(&export).unwrap();
    let (mut beats, mut tally) = (Vec::new(), [0usize; 3]);
    for j in &export.cases {
        let get = |k: &str| j.get(k).and_then(Json::as_str).unwrap_or("?").to_string();
        let (set, name, cl) = (get("set"), get("name"), get("cl"));
        // a case outside the universe is one CL does not pass
        assert!(cl == "fail" || cl == "skip", "{set} {name}: cl {cl}");
        let v = match Case::decode(j) {
            Ok(c) => std::panic::catch_unwind(|| run_case_in(&suite, &c)).unwrap_or_else(|_| Verdict::Fail("panic".into())),
            Err(e) => weft_xpath_ir::judge::decode_not_yet(&e),
        };
        let port = match &v {
            Verdict::Pass => { tally[0] += 1; beats.push((set.clone(), name.clone())); "pass".to_string() }
            Verdict::Fail(why) => { tally[1] += 1; format!("fail {why}") }
            Verdict::NotYet { bucket, key } => { tally[2] += 1; format!("not-yet {bucket} {key}") }
        };
        if std::env::var_os("RIR_OUTSIDE").is_some() {
            println!("{set}\t{name}\tw3c-expect\tcl {cl}\tport {}", port.chars().take(120).collect::<String>());
        }
    }
    (export.cases.len(), beats, tally)
}

fn named(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter().map(|(s, n)| (s.to_string(), n.to_string())).collect()
}

/// cl 9069d3a3's export: 2 cases (app/Walmsley d1e74610, CL fail;
/// fn/transform fn-transform-43, CL skip); the 2,379 the CL XPath route never
/// judges are XQuery bodies, each in qt3-xquery-cases.json and passed by CL
/// there, counted by the exporter and not written. With the runtime XSLT
/// compiler (`xslt', PARKED by ADMISSION.md) this port passes
/// fn-transform-43, which CL skips; without it the case is not yet.
#[test]
fn qt3_outside_the_universe_three_way() {
    std::panic::set_hook(Box::new(|_| {}));
    let (cases, beats, tally) = three_way("qt3-outside-universe.json");
    assert_eq!(cases, 2);
    #[cfg(feature = "xslt")]
    assert_eq!(beats, named(&[("fn/transform", "fn-transform-43")]), "{tally:?}");
    #[cfg(not(feature = "xslt"))]
    assert_eq!(beats, named(&[]), "{tally:?}");
}

/// cl 9069d3a3's export: 157 cases, every one CL fail. This port beat CL on
/// 14 rows (13 cases: fn/matches holds two cases named caselessmatch20).
/// cl 515dc3fd's export (cl plan-0675): 138 cases. The 19 that left are cases
/// CL passes now, each in the qt4 universe: the 12 beats caselessmatch16
/// (cl plan-0503), caselessmatch18, -19 and both caselessmatch20 (cl
/// plan-0468), serialize-html-008, -009, trim-space-038, -039, -040,
/// cast-record-906 and castable-record-906 (cl plan-0429) — CL and this port
/// agree on them now — and 7 this port does not pass: fn-collation-UCA-002,
/// -011, -018 and fn-collation-802 (cl plan-0429; fn:collation#1 missing
/// here), fn-matches-71 and matches-40-010 (cl plan-0421),
/// fn-system-properties-supports-xinclude (cl plan-0542; fn:system-properties#0
/// missing here). This port carries no qt4 universe, so those 7 are judged
/// nowhere here now (cl plan-0675 F2). Every row of the 138 is as it was.
#[test]
fn qt4_outside_the_universe_three_way() {
    std::panic::set_hook(Box::new(|_| {}));
    let (cases, beats, tally) = three_way("qt4-outside-universe.json");
    assert_eq!(cases, 138);
    assert_eq!(
        beats,
        named(&[
            ("prod/DynamicFunctionCall", "DynamicFunctionCall-133"),
            ("prod/DynamicFunctionCall", "DynamicFunctionCall-R-133"),
        ]),
        "{tally:?}"
    );
}
