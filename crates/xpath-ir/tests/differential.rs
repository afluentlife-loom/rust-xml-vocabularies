//! S3 (plan-0012 H2): every exported case through the plan, judged by the
//! export's expectation with Swift's rules (src/judge.rs). The table is by
//! set; the not-yet cases are bucketed by cause. A ratchet, not a target:
//! PASS may not fall below the recorded floor, FAIL may not rise above
//! the recorded ceiling.
//!
//! Since plan-0055 S2 the export is VERSION 3 (plan-0049 R-R3): the hand
//! list *SETS* as EXPORT-ALL writes it — the universe's cases in those
//! sets, 3,725 of them, byte-identical to the Swift port's file (d70e80ee…)
//! — not the retired version-1 list (3,414, no environments). The 621 cases
//! that name an environment run in it, through the export's Suite as the
//! universe's do; none is skipped.
//!
//!   RIR_FAILURES=1 cargo test -p weft-xpath-ir --test differential -- --nocapture
//! prints every failure; RIR_NOTYET=1 every not-yet key.

use std::collections::BTreeMap;
use weft_xpath_ir::export::Export;
use weft_xpath_ir::ir::{Case, Expect};
use weft_xpath_ir::judge::{run_case_in, Suite, Verdict};

const EXPORT: &str = include_str!("data/qt3-cases.json");

/// Recorded at the last drain; raise with each bucket, never lower. 3,329
/// over version 1's 3,414 until plan-0055 S2, which met all 3,725.
const PASS_FLOOR: usize = 3725;
const FAIL_CEILING: usize = 0;

#[derive(Default)]
struct Row {
    exported: usize,
    decoded: usize,
    pass: usize,
    fail: usize,
    not_yet: usize,
}

fn export() -> Export {
    Export::parse(EXPORT).expect("the hand list is a version-3 export")
}

fn cases(export: &Export) -> Vec<Case> {
    export.cases.iter().map(|j| Case::decode(j).expect("S1: every case decodes")).collect()
}

#[test]
fn the_export_is_version_3() {
    let export = export();
    assert_eq!(export.version, 3);
    assert_eq!(export.cases.len(), 3725);
    let suite = Suite::of(&export).unwrap();
    assert_eq!((suite.envs.len(), suite.files.len()), (27, 7));
    let with_env = cases(&export).iter().filter(|c| c.v2.as_ref().is_some_and(|v| v.env.is_some())).count();
    assert_eq!(with_env, 621);
}

#[test]
fn the_differential() {
    std::panic::set_hook(Box::new(|_| {}));
    let export = export();
    let suite = Suite::of(&export).unwrap();
    let all = cases(&export);
    let mut by_set: BTreeMap<String, Row> = BTreeMap::new();
    let mut buckets: BTreeMap<(String, String), usize> = BTreeMap::new();
    let mut causes: BTreeMap<String, usize> = BTreeMap::new();
    let mut failures = Vec::new();
    let (mut pass, mut fail, mut not_yet) = (0, 0, 0);
    for c in &all {
        let row = by_set.entry(c.set.clone()).or_default();
        row.exported += 1;
        row.decoded += 1;
        // A kernel panic is a FAIL with its message: a crash is worse than
        // a not-yet, and it must not take the other cases with it.
        let verdict = std::panic::catch_unwind(|| run_case_in(&suite, c)).unwrap_or_else(|p| {
            let msg = p.downcast_ref::<String>().cloned().or_else(|| p.downcast_ref::<&str>().map(|s| s.to_string())).unwrap_or_default();
            Verdict::Fail(format!("panic: {msg}"))
        });
        match verdict {
            Verdict::Pass => {
                pass += 1;
                row.pass += 1
            }
            Verdict::Fail(why) => {
                fail += 1;
                row.fail += 1;
                failures.push(format!("{}: {why}", c.name));
            }
            Verdict::NotYet { bucket, key } => {
                not_yet += 1;
                row.not_yet += 1;
                *causes.entry(bucket.clone()).or_default() += 1;
                *buckets.entry((bucket, key)).or_default() += 1;
            }
        }
    }
    // PARITY: every case in exactly one of the three.
    assert_eq!(pass + fail + not_yet, all.len(), "parity");
    println!("\n==== plan-0012 differential (version 3): {} cases ====", all.len());
    println!("{:<48} {:>8} {:>8} {:>6} {:>6} {:>8}", "set", "exported", "decoded", "pass", "fail", "not-yet");
    for (set, r) in &by_set {
        println!("{:<48} {:>8} {:>8} {:>6} {:>6} {:>8}", set, r.exported, r.decoded, r.pass, r.fail, r.not_yet);
    }
    println!("{:<48} {:>8} {:>8} {:>6} {:>6} {:>8}", "TOTAL", all.len(), all.len(), pass, fail, not_yet);
    println!("pass {:.1}% of exported; fail {:.1}%; not-yet {:.1}%", pct(pass, all.len()), pct(fail, all.len()), pct(not_yet, all.len()));
    println!("not-yet by cause: {causes:?}");
    let mut ranked: Vec<_> = buckets.iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    let show = if std::env::var("RIR_NOTYET").is_ok() { ranked.len() } else { 25 };
    for ((b, k), n) in ranked.iter().take(show) {
        println!("  {n:>5}  {b}: {k}");
    }
    let shown = if std::env::var("RIR_FAILURES").is_ok() { failures.len() } else { 12 };
    for f in failures.iter().take(shown) {
        println!("  FAIL {f}");
    }
    assert!(pass >= PASS_FLOOR, "PASS {pass} fell below the floor {PASS_FLOOR}");
    assert!(fail <= FAIL_CEILING, "FAIL {fail} rose above the ceiling {FAIL_CEILING}");
}

fn pct(n: usize, d: usize) -> f64 {
    100.0 * n as f64 / d as f64
}

/// Falsification: a passing case given a deliberately wrong expectation
/// reads FAIL — a wrong value, a wrong error code, and an error where a
/// value is expected; and a case that needs its environment, run without
/// it, is not a pass.
#[test]
fn the_judge_sees_a_wrong_expectation() {
    let export = export();
    let suite = Suite::of(&export).unwrap();
    let all = cases(&export);
    let upper = all.iter().find(|c| c.name == "fn-upper-case-1").unwrap().clone();
    assert_eq!(run_case_in(&suite, &upper), Verdict::Pass);
    let mut wrong = upper.clone();
    wrong.expect = Some(Expect::StringValue("abc!d".into(), false));
    assert!(matches!(run_case_in(&suite, &wrong), Verdict::Fail(_)));
    let mut wrong = upper.clone();
    wrong.expect = Some(Expect::Error("FORG0001".into()));
    assert!(matches!(run_case_in(&suite, &wrong), Verdict::Fail(_)));
    // an error case given another code
    let xpst = all.iter().find(|c| matches!(&c.expect, Some(Expect::Error(code)) if code == "XPST0017")).unwrap().clone();
    assert_eq!(run_case_in(&suite, &xpst), Verdict::Pass, "{}", xpst.name);
    let mut wrong = xpst.clone();
    wrong.expect = Some(Expect::Error("XPTY0004".into()));
    assert!(matches!(run_case_in(&suite, &wrong), Verdict::Fail(_)));
    // and a value expected where the case raises
    wrong.expect = Some(Expect::True);
    assert!(matches!(run_case_in(&suite, &wrong), Verdict::Fail(_)));
    // the environments are read: the 621 cases that name one, each run
    // without it, and those that then stop passing counted
    let needed = all
        .iter()
        .filter(|c| c.v2.as_ref().is_some_and(|v| v.env.is_some()))
        .filter(|c| {
            let mut without = (*c).clone();
            without.v2.as_mut().unwrap().env = None;
            std::panic::catch_unwind(|| run_case_in(&suite, &without)).map_or(true, |v| v != Verdict::Pass)
        })
        .count();
    println!("cases that stop passing without their environment: {needed} of 621");
    assert_eq!(needed, NEED_THEIR_ENVIRONMENT);
}

/// Of the 621 cases naming an environment, those that do not pass without
/// it (plan-0055 S2, measured).
const NEED_THEIR_ENVIRONMENT: usize = 83;
