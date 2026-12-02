//! cl plan-0445 (decision 717(c); cl plan-0433 R4): the work an evaluation
//! may do — the host's [`Limits`], each reached a [`XPathError::Quota`]
//! (XPDY0130, led by its name), none by default; and the stack, held to
//! the evaluation thread's own. The PINS run in every tier, small enough
//! for a debug build. The CELLS are the record's measurements: each runs
//! alone, in a process of its own (QUOTA_0445_CELL=Q1 … under
//! /usr/bin/time -l, a release build), since at the base one of them
//! aborted its process and the others take seconds and gigabytes; unset,
//! they skip.

use xpath_ffi::{Item, Limits, StaticContext, XPath, XPathError};

/// Q1's work: 10^8 iterations of a trivial body (plan-0433's steps cell).
const Q1: &str = "count(for $i in 1 to 10000, $j in 1 to 10000 return $j[. mod 2 = 0])";
/// Q3's: a string of 10^8 characters built and measured.
const Q3: &str = "string-length(string-join((1 to 10000000) ! 'xxxxxxxxxx'))";
/// Q4's: a function item recursing DEPTH deep (QUOTA_0445_DEPTH, 10^6).
fn q4() -> String {
    let depth = std::env::var("QUOTA_0445_DEPTH").unwrap_or_else(|_| "1000000".into());
    format!("let $f := function($f, $n) {{ if ($n eq 0) then 0 else 1 + $f($f, $n - 1) }} return $f($f, {depth})")
}

fn run(text: &str) -> Result<Vec<Item>, XPathError> {
    XPath::compile(text.into(), StaticContext::new())?.evaluate(None, Vec::new())
}

fn limited(text: &str, limits: Limits) -> Result<Vec<Item>, XPathError> {
    XPath::compile(text.into(), StaticContext::new())?.evaluate_limited(None, Vec::new(), limits)
}

fn quota(r: &Result<Vec<Item>, XPathError>) -> Option<(&str, &str)> {
    match r {
        Err(XPathError::Quota { code, quota, .. }) => Some((code, quota)),
        _ => None,
    }
}

/// The cell's row: its label, its outcome and its wall time.
fn cell(label: &str, r: impl FnOnce() -> Result<Vec<Item>, XPathError>) -> Result<Vec<Item>, XPathError> {
    let t = xdm::host::elapsed();
    let r = r();
    let shown = match &r {
        Ok(v) => format!("value {:.80}", format!("{v:?}")),
        Err(e) => format!("error {} {:.200}", e.code(), format!("{e:?}")),
    };
    println!("Q {label}\t{shown}\t{} ms", xdm::host::elapsed().since(t).as_millis());
    r
}

#[test]
fn no_limit_unless_the_host_sets_one() {
    // 10^4 iterations: as the base answered, with none set
    let small = "count(for $i in 1 to 100, $j in 1 to 100 return $j[. mod 2 = 0])";
    assert!(matches!(run(small).unwrap().as_slice(), [Item::Integer { value: 5000, .. }]));
    assert!(matches!(limited(small, Limits::default()).unwrap().as_slice(), [Item::Integer { value: 5000, .. }]));
    // a budget it does not reach
    assert!(limited(small, Limits { steps: Some(1_000_000), ..Limits::default() }).is_ok());
}

#[test]
fn a_step_budget_is_refused_by_name() {
    let small = "count(for $i in 1 to 100, $j in 1 to 100 return $j[. mod 2 = 0])";
    let r = limited(small, Limits { steps: Some(1_000), ..Limits::default() });
    assert_eq!(quota(&r), Some(("XPDY0130", "quota-steps")), "{r:?}");
    // the static context's limits are every evaluation's
    let sc = StaticContext::new();
    sc.set_limits(Limits { steps: Some(1_000), ..Limits::default() });
    let x = XPath::compile(small.into(), sc).unwrap();
    assert_eq!(quota(&x.evaluate(None, Vec::new())).map(|q| q.1), Some("quota-steps"));
    // and an evaluation's own replace them
    assert!(x.evaluate_limited(None, Vec::new(), Limits::default()).is_ok());
}

#[test]
fn a_deadline_is_refused_by_name() {
    let t = xdm::host::elapsed();
    let r = limited(Q1, Limits { deadline_ms: Some(50), ..Limits::default() });
    assert_eq!(quota(&r), Some(("XPDY0130", "quota-deadline")), "{r:?}");
    assert!(xdm::host::elapsed().since(t).as_millis() < 5_000, "{:?}", xdm::host::elapsed().since(t));
}

#[test]
fn a_memory_ceiling_is_refused_by_name() {
    // a for clause steps once an item; the simple map of a constant is
    // folded, its string built in a step or two the ceiling reads after
    let r = limited("string-length(string-join(for $i in 1 to 2000000 return 'xxxxxxxxxx'))", Limits { memory_bytes: Some(16 << 20), ..Limits::default() });
    assert_eq!(quota(&r), Some(("XPDY0130", "quota-memory")), "{r:?}");
}

#[test]
#[cfg_attr(target_os = "wasi", ignore = "the caller's stack: no stack limit is set on wasm32-wasip1")]
#[cfg_attr(all(target_family = "wasm", target_os = "unknown"), ignore = "the caller's stack: no stack limit is set on a page, whose stack V8 sizes (cl plan-0559, tools/green.sh js)")]
fn a_recursion_past_the_stack_is_refused_and_the_host_lives() {
    let r = run(&q4());
    assert_eq!(quota(&r), Some(("XPDY0130", "quota-stack")), "{r:?}");
    assert!(matches!(run("1 + 1").unwrap().as_slice(), [Item::Integer { value: 2, .. }]));
}

#[test]
fn cells() {
    let Ok(which) = std::env::var("QUOTA_0445_CELL") else {
        eprintln!("skipped: QUOTA_0445_CELL names the cell (cl plan-0445's measurements)");
        return;
    };
    let none = Limits::default();
    let (label, text, limits) = match which.as_str() {
        "Q1" => ("Q1 steps", Q1.to_string(), none),
        "Q3" => ("Q3 memory", Q3.to_string(), none),
        "Q4" => ("Q4 stack", q4(), none),
        "Q1L" => ("Q1L steps 10^6", Q1.to_string(), Limits { steps: Some(1_000_000), ..none }),
        "Q2L" => ("Q2L deadline 100 ms", Q1.to_string(), Limits { deadline_ms: Some(100), ..none }),
        "Q3L" => ("Q3L memory 256 MB", Q3.to_string(), Limits { memory_bytes: Some(256 << 20), ..none }),
        other => panic!("no cell {other}"),
    };
    let r = cell(label, || limited(&text, limits));
    if which == "Q4" {
        println!("Q Q4 after\t{:?}", run("1 + 1").map(|v| format!("{v:?}")));
    }
    let _ = r;
}
