//! The XQuery run (plan-0032): every row of a version-4 export read from
//! its text, evaluated and judged.
//!
//!   cargo run --release -p weft-xpath-ir --example xquery -- [qt3-xquery-cases.json] [--failures] [--notyet] [--verdicts FILE] [--only SUBSTRING] [--as-31] [--quota steps=N,deadline=MS,memory=BYTES]
//!
//! The export defaults to $QT3_XQUERY_CASES. A qt4tests export (qt4-universe.json)
//! is read as XQuery 4.0, the language its cases are written in; --as-31
//! reads it as 3.1 instead, the band qt4-as-31 (cl plan-0346, decision 565).
//! The flag is the host's: a main module that declares `xquery version
//! "4.0"' is read and run under 4.0 whatever it says (Members::run_40, cl
//! plan-0368, decision 612), as the engine runs it. No text of the qt4tests
//! export declares a version — it is the XPath route's universe, whose
//! cases have no prolog — so qt4-as-31 measures the same thing after 612
//! as before it: the qt4 XPath universe's texts read and run by the 3.1
//! rules, every case's generation its host's (0 cases moved). Prints the totals, the table
//! by bucket (cases / pass / fail / not yet), the largest not-yet keys,
//! and with --failures every failure.

use std::collections::BTreeMap;
use weft_xpath_ir::export::Export;
use weft_xpath_ir::judge::Verdict;
use weft_xpath_ir::xquery::{run_all, XqSuite, BUCKETS};

// a memory ceiling reads the counting allocator's count (--quota memory=)
#[global_allocator]
static METER: xdm::metered::Counting = xdm::metered::Counting;

/// `--quota steps=N,deadline=MS,memory=BYTES' (any of them): every case
/// armed with it, as a host would arm its evaluations (cl plan-0458,
/// decision 734: the bands under plan-0445's figures); none by default.
fn quota_arg(args: &[String]) -> Option<weft_xpath_ir::ctx::Quota> {
    let i = args.iter().position(|a| a == "--quota")?;
    let mut q = weft_xpath_ir::ctx::Quota::default();
    for kv in args[i + 1].split(',') {
        let (k, v) = kv.split_once('=').expect("--quota key=value,...");
        let n: u64 = v.parse().expect("--quota: a number");
        match k {
            "steps" => q.steps = Some(n),
            "deadline" => q.deadline = Some(std::time::Duration::from_millis(n)),
            "memory" => q.memory = Some(n),
            other => panic!("--quota: no limit {other}"),
        }
    }
    Some(q)
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let path = args.get(1).filter(|a| !a.starts_with("--")).cloned().or_else(|| std::env::var("QT3_XQUERY_CASES").ok()).expect("an export path or $QT3_XQUERY_CASES");
    let flag = |f: &str| args.iter().any(|a| a == f);
    let value = |f: &str| args.iter().position(|a| a == f).map(|i| args[i + 1].clone());
    let text = std::fs::read_to_string(&path).expect("readable export");
    let export = Export::parse(&text).expect("an export");
    let mut xs = XqSuite::of(&export).expect("its environments and documents decode");
    if flag("--as-31") {
        xs.suite.xp40 = false;
    }
    std::panic::set_hook(Box::new(|_| {}));
    let quota = quota_arg(&args);
    weft_xpath_ir::ctx::set_case_quota(quota);
    let t = std::time::Instant::now();
    let rows = run_all(&xs, &export.cases, value("--only").as_deref());
    let secs = t.elapsed().as_secs_f64();
    let mut by: BTreeMap<&str, [usize; 4]> = BTreeMap::new();
    let mut keys: BTreeMap<String, usize> = BTreeMap::new();
    let (mut pass, mut fail, mut ny) = (0, 0, 0);
    let mut verdicts = String::new();
    for r in &rows {
        let e = by.entry(r.bucket).or_default();
        e[0] += 1;
        let (v, detail) = match &r.verdict {
            Verdict::Pass => {
                pass += 1;
                e[1] += 1;
                ("pass".to_string(), String::new())
            }
            Verdict::Fail(why) => {
                fail += 1;
                e[2] += 1;
                if flag("--failures") {
                    println!("FAIL {} [{}]: {}", r.name, r.bucket, why.chars().take(300).collect::<String>());
                }
                ("fail".to_string(), why.chars().take(200).collect())
            }
            Verdict::NotYet { bucket, key } => {
                ny += 1;
                e[3] += 1;
                *keys.entry(format!("{bucket}: {key}")).or_default() += 1;
                (format!("not-yet:{bucket}"), key.clone())
            }
        };
        match quota {
            None => verdicts.push_str(&format!("{}\t{}\t{}\t{}\t{}\n", r.set, r.name, v, r.bucket, detail.replace(['\t', '\n'], " "))),
            Some(_) => verdicts.push_str(&format!("{}\t{}\t{}\t{}\t{}\t{}\n", r.set, r.name, v, r.bucket, detail.replace(['\t', '\n'], " "), r.quota.unwrap_or(""))),
        }
    }
    let n = rows.len();
    println!("{path} (version {}): {n} cases; pass {pass} ({:.1}%), fail {fail}, not yet {ny} in {secs:.1}s", export.version, 100.0 * pass as f64 / n.max(1) as f64);
    if quota.is_some() {
        let mut refused: BTreeMap<&str, usize> = BTreeMap::new();
        for q in rows.iter().filter_map(|r| r.quota) {
            *refused.entry(q).or_default() += 1;
        }
        println!("refused by a quota: {refused:?}");
    }
    println!("| bucket | cases | pass | fail | not yet |\n|---|---:|---:|---:|---:|");
    for b in BUCKETS {
        let e = by.get(b).copied().unwrap_or_default();
        println!("| {b} | {} | {} | {} | {} |", e[0], e[1], e[2], e[3]);
    }
    let mut ranked: Vec<(&String, &usize)> = keys.iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    let show = if flag("--notyet") { ranked.len() } else { 30 };
    println!("not yet, largest keys ({} keys):", ranked.len());
    for (k, c) in ranked.iter().take(show) {
        println!("  {c:6}  {k}");
    }
    if let Some(f) = value("--verdicts") {
        std::fs::write(f, verdicts).expect("verdicts written");
    }
}
